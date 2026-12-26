//! Core packs: the emulator cores on their own, newer than the ones Emellie Slot's release
//! brought, fetched from the UPDATE screen.
//!
//! A pack is every core built from this repository's pins and patches (`cores/`), numbered by
//! `cores/pack.ini`. They all hang on one GitHub release, tagged `cores`, with a small
//! `cores-<handheld>.ini` beside them naming the newest: its number, its zip, its SHA-256 and
//! the oldest Emellie Slot whose options it understands. That file is at a fixed address, so a
//! check costs none of the API's 60 asks an hour. The release is a pre-release, which keeps it
//! from ever being GitHub's latest one, where Emellie Slot looks for its own updates.
//!
//! An install fetches the zip into `.cores-update/`, checks it, unpacks it, copies the cores in
//! use to `System/cores.old/` and renames each new one over its old. Each file is whole at every
//! moment, and `System/cores.ini`, which says what pack is installed, is written last: one cut
//! short is offered again. Emellie Slot then leaves, and is started again with no core of the
//! old ones still loaded. Nothing outside `System/` is touched.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use crate::label_sync::Http;
use crate::update::{
    fetch_to, http, on_a30, parse_sha, repo, sha256_file, system_holding, CardTools, Fail, Tools,
    Version,
};

/// The tag of the one release every pack hangs on.
pub const RELEASE_TAG: &str = "cores";

/// Where on the card a pack is fetched and unpacked.
pub const DIR: &str = ".cores-update";

/// What says which pack is installed, in `System/`, and in a pack's own `System/`.
pub const INI: &str = "cores.ini";

/// Where in `System/` the cores a pack replaced are kept, to be put back by hand.
pub const KEPT: &str = "cores.old";

/// The end of a libretro core's file name.
const CORE_END: &str = "_libretro.so";

/// DSperate, the one core of a pack that is a program of its own.
const DSPERATE: &str = "dsperate/dsperate";

/// A pack's licences, build stamps and patches, in `System/`.
const LICENCES: &str = "licenses/cores";

/// A core pack, as `cores-<handheld>.ini` names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pack {
    pub number: u32,
    /// The oldest Emellie Slot that sets this pack's options as it spells them.
    pub min_app: Version,
    pub zip_url: String,
    pub zip_size: u64,
    pub sha256: String,
}

fn download_url(file: &str) -> String {
    format!(
        "https://github.com/{}/releases/download/{RELEASE_TAG}/{file}",
        repo()
    )
}

/// The address of the file naming the newest pack for this handheld.
pub fn manifest_url() -> String {
    download_url(if on_a30() {
        "cores-a30.ini"
    } else {
        "cores-h700.ini"
    })
}

/// The pack a `cores-<handheld>.ini` names: None where it lacks any of it, or its zip is not
/// the plain name of a file.
pub fn parse_manifest(text: &str) -> Option<Pack> {
    let ini = omega_store::ini::parse(text);
    let zip = ini.get("zip")?;
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_');
    if zip.is_empty() || !zip.chars().all(plain) {
        return None;
    }
    Some(Pack {
        number: ini.get("pack")?.parse().ok()?,
        min_app: Version::parse(ini.get("min_app")?)?,
        zip_url: download_url(zip),
        zip_size: ini.get("size").and_then(|s| s.parse().ok()).unwrap_or(0),
        sha256: parse_sha(ini.get("sha256")?)?,
    })
}

/// The number of the pack installed in `root`'s `System/`: 0 where nothing says, as on a card
/// made before there were packs, so any pack is newer.
pub fn installed_pack(root: &Path) -> u32 {
    pack_number(&root.join("System").join(INI)).unwrap_or(0)
}

fn pack_number(ini: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(ini).ok()?;
    omega_store::ini::parse(&text).get("pack")?.parse().ok()
}

/// The newest pack, through `http`; None while none has been published.
pub fn check(http: &mut dyn Http) -> Result<Option<Pack>, Fail> {
    match http.get(&manifest_url()) {
        Some((200, body)) => parse_manifest(&String::from_utf8_lossy(&body))
            .map(Some)
            .ok_or(Fail::Unreachable),
        Some((404, _)) => Ok(None),
        _ => Err(Fail::Unreachable),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreNews {
    /// The newest pack, whatever its number; None while none has been published.
    Checked(Option<Pack>),
    /// So many bytes of so many have come down.
    Progress(u64, u64),
    Verifying,
    Installing,
    /// The pack is in `System/`: Emellie Slot leaves, to be started again on it.
    Ready(u32),
    Failed(Fail),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreJob {
    Check,
    Install(Pack),
    Stop,
}

pub trait CoreJobs: Send {
    fn ask(&mut self, job: CoreJob);
    fn news(&mut self) -> Vec<CoreNews>;
}

/// The cores in an unpacked pack's `system`, each as its path in there: its libretro cores, and
/// DSperate where it has it. Anything else in a pack is no core, and is not installed.
fn cores_in(system: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut cores = Vec::new();
    for entry in std::fs::read_dir(system)? {
        let name = entry?.file_name();
        if name.to_str().is_some_and(|n| n.ends_with(CORE_END)) {
            cores.push(PathBuf::from(name));
        }
    }
    if system.join(DSPERATE).is_file() {
        cores.push(PathBuf::from(DSPERATE));
    }
    cores.sort();
    Ok(cores)
}

/// Copies `file` of the folder `from` to the same place in the folder `to`.
fn copy_across(file: &Path, from: &Path, to: &Path) -> std::io::Result<()> {
    let into = to.join(file);
    if let Some(dir) = into.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::copy(from.join(file), into).map(|_| ())
}

/// Puts the unpacked pack `new`, a `System/`, in place in the card's `system`: the cores in use
/// copied aside, the new ones renamed over them once they are on the card, then their licences,
/// and last the file that says what pack this is.
fn put_in(new: &Path, system: &Path) -> std::io::Result<()> {
    let cores = cores_in(new)?;
    if cores.is_empty() {
        return Err(std::io::Error::other("the pack holds no core"));
    }
    let ini = std::fs::read(new.join(INI))?;

    let kept = system.join(KEPT);
    let _ = std::fs::remove_dir_all(&kept);
    for file in cores.iter().map(PathBuf::as_path).chain([Path::new(INI)]) {
        if system.join(file).is_file() {
            copy_across(file, system, &kept)?;
        }
    }

    // on the card before any takes an old one's place
    for core in &cores {
        std::fs::File::open(new.join(core))?.sync_all()?;
    }
    for core in &cores {
        let to = system.join(core);
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::rename(new.join(core), to)?;
    }

    let licences = system.join(LICENCES);
    if new.join(LICENCES).is_dir() {
        let _ = std::fs::remove_dir_all(&licences);
        std::fs::create_dir_all(system.join("licenses"))?;
        std::fs::rename(new.join(LICENCES), &licences)?;
    }
    omega_store::atomic_write(&system.join(INI), &ini)
}

/// Fetches `pack` into `root`'s `.cores-update/`, checks it and puts it in place in `System/`,
/// telling how it goes. The cores in use are untouched until the whole pack is checked and
/// unpacked.
pub fn install(
    root: &Path,
    pack: &Pack,
    tools: &mut dyn Tools,
    stop: &AtomicBool,
    tell: &mut dyn FnMut(CoreNews),
) -> Result<(), Fail> {
    let dir = root.join(DIR);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|_| Fail::Download)?;
    let done = fetch_and_put_in(root, &dir, pack, tools, stop, tell);
    let _ = std::fs::remove_dir_all(&dir);
    done
}

fn fetch_and_put_in(
    root: &Path,
    dir: &Path,
    pack: &Pack,
    tools: &mut dyn Tools,
    stop: &AtomicBool,
    tell: &mut dyn FnMut(CoreNews),
) -> Result<(), Fail> {
    let zip = dir.join("cores.zip");
    let told = &mut |got, total| tell(CoreNews::Progress(got, total));
    fetch_to(tools, &pack.zip_url, &zip, pack.zip_size, stop, told)?;

    tell(CoreNews::Verifying);
    if sha256_file(&zip).ok().as_deref() != Some(pack.sha256.as_str()) {
        return Err(Fail::Corrupt);
    }

    tell(CoreNews::Installing);
    let into = dir.join("unpacked");
    if !tools.unpack(&zip, &into) {
        return Err(Fail::Unpack);
    }
    let new = system_holding(&into, INI).ok_or(Fail::Unpack)?;
    // a pack whose own number is another would be offered again for ever
    if pack_number(&new.join(INI)) != Some(pack.number) {
        return Err(Fail::Unpack);
    }
    put_in(&new, &root.join("System")).map_err(|e| {
        eprintln!(
            "omega-zero: cores: pack {} could not be put in: {e}",
            pack.number
        );
        Fail::Unpack
    })
}

/// Checks and installs on a thread of its own, one job at a time.
pub struct CoreWorker {
    jobs: Sender<CoreJob>,
    news: Receiver<CoreNews>,
    stop: Arc<AtomicBool>,
}

impl CoreWorker {
    pub fn spawn(root: PathBuf) -> CoreWorker {
        let (jobs, rx) = channel::<CoreJob>();
        let (tx, news) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let _ = std::thread::Builder::new()
            .name("omega-core-update".into())
            .spawn(move || {
                for job in rx {
                    stopping.store(false, Ordering::Relaxed);
                    let said = match job {
                        CoreJob::Check => match check(http().as_mut()) {
                            Ok(pack) => CoreNews::Checked(pack),
                            Err(fail) => CoreNews::Failed(fail),
                        },
                        CoreJob::Install(pack) => {
                            let mut tools = CardTools { root: root.clone() };
                            let mut tell = |n| {
                                let _ = tx.send(n);
                            };
                            match install(&root, &pack, &mut tools, &stopping, &mut tell) {
                                Ok(()) => CoreNews::Ready(pack.number),
                                Err(fail) => CoreNews::Failed(fail),
                            }
                        }
                        CoreJob::Stop => continue,
                    };
                    let _ = tx.send(said);
                }
            });
        CoreWorker { jobs, news, stop }
    }
}

impl CoreJobs for CoreWorker {
    fn ask(&mut self, job: CoreJob) {
        match job {
            CoreJob::Stop => self.stop.store(true, Ordering::Relaxed),
            job => {
                let _ = self.jobs.send(job);
            }
        }
    }

    fn news(&mut self) -> Vec<CoreNews> {
        self.news.try_iter().collect()
    }
}

/// No core packs: a build off the handheld, or the tests, unless they hand their own.
#[derive(Default)]
pub struct NoCoreJobs;

impl CoreJobs for NoCoreJobs {
    fn ask(&mut self, _job: CoreJob) {}

    fn news(&mut self) -> Vec<CoreNews> {
        Vec::new()
    }
}

/// Where a core pack stands, as the UPDATE screen shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoreState {
    /// Not asked yet this boot.
    Unknown,
    Checking,
    /// The newest pack is the one installed, or older, or none has been published.
    UpToDate,
    Available(Pack),
    /// A newer pack, for an Emellie Slot newer than this one.
    NeedsApp(Pack),
    Downloading {
        got: u64,
        total: u64,
        pack: Pack,
    },
    Verifying(Pack),
    Installing(Pack),
    /// In `System/`: Emellie Slot leaves, to be started again on it.
    Ready(u32),
    Failed {
        fail: Fail,
        /// The pack a failed install was of, to try again.
        pack: Option<Pack>,
    },
}

pub struct CoreUpdates {
    jobs: Box<dyn CoreJobs>,
    state: CoreState,
    /// The number of the pack installed, 0 when nothing says.
    installed: u32,
    /// The Emellie Slot running, which a pack may be too new for.
    app: Version,
}

impl CoreUpdates {
    pub fn new(jobs: Box<dyn CoreJobs>, installed: u32, app: Version) -> Self {
        CoreUpdates {
            jobs,
            state: CoreState::Unknown,
            installed,
            app,
        }
    }

    pub fn none() -> Self {
        CoreUpdates::new(Box::new(NoCoreJobs), 0, Version::current())
    }

    pub fn state(&self) -> &CoreState {
        &self.state
    }

    pub fn installed(&self) -> u32 {
        self.installed
    }

    /// The pack A installs: a newer one found, or one whose install failed.
    pub fn installable(&self) -> Option<&Pack> {
        match &self.state {
            CoreState::Available(p) | CoreState::Failed { pack: Some(p), .. } => Some(p),
            _ => None,
        }
    }

    /// A check or an install is under way.
    pub fn busy(&self) -> bool {
        matches!(self.state, CoreState::Checking) || self.installing()
    }

    pub fn installing(&self) -> bool {
        matches!(
            self.state,
            CoreState::Downloading { .. } | CoreState::Verifying(_) | CoreState::Installing(_)
        )
    }

    pub fn ready(&self) -> bool {
        matches!(self.state, CoreState::Ready(_))
    }

    pub fn check(&mut self) {
        if self.busy() || self.ready() {
            return;
        }
        self.state = CoreState::Checking;
        self.jobs.ask(CoreJob::Check);
    }

    /// Installs the pack found, or the one whose install failed.
    pub fn install(&mut self) {
        let Some(pack) = self.installable().cloned() else {
            return;
        };
        self.state = CoreState::Downloading {
            got: 0,
            total: pack.zip_size,
            pack: pack.clone(),
        };
        self.jobs.ask(CoreJob::Install(pack));
    }

    /// The pack the state is about, newer than the one installed.
    pub fn pack(&self) -> Option<&Pack> {
        match &self.state {
            CoreState::Available(p)
            | CoreState::NeedsApp(p)
            | CoreState::Verifying(p)
            | CoreState::Installing(p)
            | CoreState::Downloading { pack: p, .. }
            | CoreState::Failed { pack: Some(p), .. } => Some(p),
            _ => None,
        }
    }

    pub fn tick(&mut self) {
        for news in self.jobs.news() {
            let pack = self.pack().cloned();
            self.state = match (news, pack) {
                (CoreNews::Checked(Some(p)), _) if p.number > self.installed => {
                    if p.min_app > self.app {
                        CoreState::NeedsApp(p)
                    } else {
                        CoreState::Available(p)
                    }
                }
                (CoreNews::Checked(_), _) => CoreState::UpToDate,
                (CoreNews::Progress(got, total), Some(pack)) => {
                    CoreState::Downloading { got, total, pack }
                }
                (CoreNews::Verifying, Some(pack)) => CoreState::Verifying(pack),
                (CoreNews::Installing, Some(pack)) => CoreState::Installing(pack),
                (CoreNews::Progress(..) | CoreNews::Verifying | CoreNews::Installing, None) => {
                    continue
                }
                (CoreNews::Ready(number), _) => CoreState::Ready(number),
                (CoreNews::Failed(Fail::Stopped), Some(pack)) => CoreState::Available(pack),
                (CoreNews::Failed(Fail::Stopped), None) => CoreState::Unknown,
                (CoreNews::Failed(fail), pack) => CoreState::Failed { fail, pack },
            };
        }
    }
}

/// The core packs for the handheld: a worker on a card, none in a host build's window.
pub fn core_updates(root: &Path) -> CoreUpdates {
    let jobs: Box<dyn CoreJobs> = if cfg!(feature = "device") {
        Box::new(CoreWorker::spawn(root.to_path_buf()))
    } else {
        Box::new(NoCoreJobs)
    };
    CoreUpdates::new(jobs, installed_pack(root), Version::current())
}
