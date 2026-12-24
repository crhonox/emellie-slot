use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;

use libloading::Library;

use super::ring::Ring;
use super::sink::{AudioError, AudioSink};

const SND_PCM_STREAM_PLAYBACK: c_int = 0;
const SND_PCM_FORMAT_S16_LE: c_int = 2;
const SND_PCM_ACCESS_RW_INTERLEAVED: c_int = 3;
const CHANNELS: c_uint = 2;

const LATENCY_US: c_uint = 40_000;

/// The Miyoo A30's queue, longer: its slow cores leave the output thread waiting past 40 ms at
/// times, and each time the output ran dry and had to be opened again, a cut of 150 ms or more.
const A30_LATENCY_US: c_uint = 90_000;

/// How far the output thread stands ahead of everything else, as a nice value: it sleeps nearly
/// always, and the sound cuts when it wakes late.
const NICE: c_int = -19;

extern "C" {
    fn setpriority(which: c_int, who: c_uint, prio: c_int) -> c_int;
}

/// Puts the calling thread ahead of the rest. Linux keeps a nice value for each thread, and
/// `setpriority` for process 0 sets the caller's.
fn stand_ahead() {
    // SAFETY: setpriority only sets the calling thread's nice value; a refusal answers -1, and
    // the thread then runs as it would have
    if unsafe { setpriority(0, 0, NICE) } < 0 {
        let e = std::io::Error::last_os_error();
        eprintln!("omega-zero: audio: the output thread keeps its ordinary priority: {e}");
    }
}

fn latency_us() -> c_uint {
    if crate::update::on_a30() {
        A30_LATENCY_US
    } else {
        LATENCY_US
    }
}

const PERIOD_FRAMES: usize = 512;

const DEVICES: [&str; 4] = ["plug:default", "default", "plughw:0,0", "hw:0,0"];

/// Tries at opening the output again after it went wrong, a pause between each, before the
/// sound is given up on.
const REOPEN_TRIES: u32 = 20;
const REOPEN_PAUSE: std::time::Duration = std::time::Duration::from_millis(50);

/// Output faults logged one by one before only one in a hundred is, so a run of them cannot fill
/// the log.
const FAULTS_LOGGED: u32 = 200;

type PcmOpen = unsafe extern "C" fn(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int;
type PcmSetParams =
    unsafe extern "C" fn(*mut c_void, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int;
/// snd_pcm_writei: frames in and out are a C long (snd_pcm_uframes_t, snd_pcm_sframes_t), 32 bits
/// on the Miyoo A30, where a 64-bit result would be read half from a register C never set.
type PcmWritei = unsafe extern "C" fn(*mut c_void, *const c_void, c_ulong) -> c_long;
type PcmDrop = unsafe extern "C" fn(*mut c_void) -> c_int;
type PcmClose = unsafe extern "C" fn(*mut c_void) -> c_int;
type StrError = unsafe extern "C" fn(c_int) -> *const c_char;

struct Alsa {
    open: PcmOpen,
    set_params: PcmSetParams,
    writei: PcmWritei,
    drop: PcmDrop,
    close: PcmClose,
    strerror: StrError,
    _lib: Library,
}

impl Alsa {
    fn load() -> Result<Self, AudioError> {
        let lib = unsafe { Library::new("libasound.so.2") }
            .or_else(|_| unsafe { Library::new("libasound.so") })
            .map_err(|e| AudioError::Device(format!("libasound: {e}")))?;
        macro_rules! get {
            ($name:literal) => {
                *lib.get(concat!($name, "\0").as_bytes())
                    .map_err(|e| AudioError::Device(format!("{}: {e}", $name)))?
            };
        }
        unsafe {
            Ok(Alsa {
                open: get!("snd_pcm_open"),
                set_params: get!("snd_pcm_set_params"),
                writei: get!("snd_pcm_writei"),
                drop: get!("snd_pcm_drop"),
                close: get!("snd_pcm_close"),
                strerror: get!("snd_strerror"),
                _lib: lib,
            })
        }
    }

    fn message(&self, err: c_int) -> String {
        let text = unsafe { (self.strerror)(err) };
        match text.is_null() {
            true => format!("error {err}"),
            false => unsafe { CStr::from_ptr(text) }
                .to_string_lossy()
                .into_owned(),
        }
    }

    /// The first of DEVICES that opens at `rate`, and its name.
    fn open_pcm(&self, rate: u32) -> Result<(*mut c_void, &'static str), AudioError> {
        let mut last = AudioError::NoDevice;
        for name in DEVICES {
            let Ok(cname) = CString::new(name) else {
                continue;
            };
            let mut pcm: *mut c_void = std::ptr::null_mut();
            let err = unsafe { (self.open)(&mut pcm, cname.as_ptr(), SND_PCM_STREAM_PLAYBACK, 0) };
            if err < 0 || pcm.is_null() {
                last = AudioError::Device(format!("{name}: {}", self.message(err)));
                continue;
            }
            let err = unsafe {
                (self.set_params)(
                    pcm,
                    SND_PCM_FORMAT_S16_LE,
                    SND_PCM_ACCESS_RW_INTERLEAVED,
                    CHANNELS,
                    rate,
                    1,
                    latency_us(),
                )
            };
            if err < 0 {
                unsafe { (self.close)(pcm) };
                last = AudioError::Config(format!("{name}: {}", self.message(err)));
                continue;
            }
            return Ok((pcm, name));
        }
        Err(last)
    }
}

pub struct AlsaSink {
    ring: Arc<Ring>,
    device: Option<Device>,
}

struct Device {
    stop: Arc<AtomicBool>,
    join: JoinHandle<()>,
}

impl AlsaSink {
    pub fn new() -> Self {
        AlsaSink {
            ring: Arc::new(Ring::new(0)),
            device: None,
        }
    }

    fn close(&mut self) {
        if let Some(d) = self.device.take() {
            d.stop.store(true, Ordering::Relaxed);
            let _ = d.join.join();
        }
    }
}

impl Default for AlsaSink {
    fn default() -> Self {
        AlsaSink::new()
    }
}

impl Drop for AlsaSink {
    fn drop(&mut self) {
        self.close();
    }
}

impl AudioSink for AlsaSink {
    fn open(&mut self, sample_rate: u32) -> Result<(), AudioError> {
        self.close();
        let ring = self.ring.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let (ready_tx, ready_rx) = mpsc::channel();
        let join = std::thread::Builder::new()
            .name("omega-audio".into())
            .spawn(move || match play(&ring, sample_rate) {
                Ok(mut device) => {
                    stand_ahead();
                    let _ = ready_tx.send(Ok(()));
                    device.run(&ring, &flag);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            })
            .map_err(|e| AudioError::Device(e.to_string()))?;
        match ready_rx.recv() {
            Ok(Ok(())) => {
                self.device = Some(Device { stop, join });
                Ok(())
            }
            Ok(Err(e)) => {
                let _ = join.join();
                Err(e)
            }
            Err(_) => {
                let _ = join.join();
                Err(AudioError::Device("output thread stopped".into()))
            }
        }
    }

    fn ring(&self) -> Arc<Ring> {
        self.ring.clone()
    }
}

struct Playback {
    alsa: Alsa,
    pcm: *mut c_void,
    rate: u32,
    /// Times the output went wrong (an underrun, mostly) and was opened again.
    faults: u32,
}

/// The system clock's time of day, as a30.sh's `date` stamps its own log.
fn wall_clock() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() % 86_400);
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

fn play(ring: &Arc<Ring>, sample_rate: u32) -> Result<Playback, AudioError> {
    let alsa = Alsa::load()?;
    let (pcm, name) = alsa.open_pcm(sample_rate)?;
    eprintln!(
        "omega-zero: audio {name} at {sample_rate} Hz, {} ms queue",
        latency_us() / 1000
    );
    ring.reopen(sample_rate);
    Ok(Playback {
        alsa,
        pcm,
        rate: sample_rate,
        faults: 0,
    })
}

impl Playback {
    /// The output went wrong mid-write: it is closed and opened afresh, as starting the game
    /// again would, rather than recovered in place. A recovery in place is suspected of leaving the
    /// A30's codec playing every sample a byte out, loud noise at any volume but none, until the
    /// output was opened again (2026-12, through headphones). Only the output: the game, and
    /// the samples queued for it, go on as they were. False when it would not open again.
    fn reopen(&mut self, err: c_long, stop: &AtomicBool) -> bool {
        let began = std::time::Instant::now();
        self.faults += 1;
        unsafe {
            (self.alsa.drop)(self.pcm);
            (self.alsa.close)(self.pcm);
        }
        self.pcm = std::ptr::null_mut();
        for _ in 0..REOPEN_TRIES {
            if stop.load(Ordering::Relaxed) {
                return false;
            }
            match self.alsa.open_pcm(self.rate) {
                Ok((pcm, _)) => {
                    self.pcm = pcm;
                    // said once it is open, with what the cut cost
                    if self.faults <= FAULTS_LOGGED || self.faults.is_multiple_of(100) {
                        eprintln!(
                            "omega-zero: audio: {} output fault {} ({}), opened again in {} ms",
                            wall_clock(),
                            self.faults,
                            self.alsa.message(err as c_int),
                            began.elapsed().as_millis()
                        );
                    }
                    return true;
                }
                Err(e) => {
                    eprintln!("omega-zero: audio: opening the output again: {e}");
                    std::thread::sleep(REOPEN_PAUSE);
                }
            }
        }
        eprintln!("omega-zero: audio: the output would not open again, no sound");
        false
    }

    fn run(&mut self, ring: &Ring, stop: &AtomicBool) {
        let mut buf = vec![0i16; PERIOD_FRAMES * CHANNELS as usize];
        while !stop.load(Ordering::Relaxed) {
            ring.fill(&mut buf);
            let mut written = 0;
            while written < PERIOD_FRAMES {
                let at = written * CHANNELS as usize;
                let frames = unsafe {
                    (self.alsa.writei)(
                        self.pcm,
                        buf[at..].as_ptr() as *const c_void,
                        (PERIOD_FRAMES - written) as c_ulong,
                    )
                };
                if frames < 0 {
                    if !self.reopen(frames, stop) {
                        return;
                    }
                    // what was left of the period goes into the new output
                    continue;
                }
                written += frames as usize;
            }
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        if self.pcm.is_null() {
            return;
        }
        unsafe {
            (self.alsa.drop)(self.pcm);
            (self.alsa.close)(self.pcm);
        }
    }
}
