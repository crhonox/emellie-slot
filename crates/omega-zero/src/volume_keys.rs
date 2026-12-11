//! VOL+ and VOL- while a port plays, `omega-zero --volume-keys CARD`: `System/ports.sh` runs it
//! beside the port and stops it after. A port plays straight to the sound card, past omega-zero's
//! own volume, so the keys step the card's `lineout volume` instead, as spruceOS does, from the
//! level omega-zero was at and in its steps; each step is kept in the card's state, so omega-zero
//! comes back at it. ports.sh gives the control back the level it had.
//!
//! `System/pico8.sh` runs it as `--volume-keys CARD --menu-quits PID --power-off FILE`, a game
//! that has none of the handheld's own keys: PICO-8, process PID. With MENU held a second the
//! helper ends it, and itself, as MENU held leaves DSperate; with POWER held two seconds it writes
//! FILE and ends it, and launch_frontend.sh switches the handheld off, as after DSperate; SELECT
//! with up or down steps the panel's light through `System/brightness.sh`, as in DSperate. The
//! volume keys step the sound card to the loudness omega-zero plays that level at (its gain, the
//! level's square, in the card's 1.5 dB steps), where for a port they step it by percent.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use omega_input::Btn;
use omega_store::{read_app_state, write_app_state, AppState, VOLUME_MAX};

use crate::app::VOLUME_STEP;
use crate::input::evdev::{code_to_btn, decode, pick_devices, Hat, EVENT_BYTES, EV_ABS, EV_KEY};
use omega_input::RawEvent;

/// The sound card's own volume on the H700 handhelds.
pub const CONTROL: &str = "lineout volume";

const GPIO: &str = "/sys/kernel/debug/gpio";

/// How long MENU is held to leave, with `--menu-quits`: as long as it is in DSperate.
pub const MENU_HOLD: Duration = Duration::from_secs(1);

/// How long POWER is held to switch the handheld off, with a game: as long as in DSperate.
pub const POWER_HOLD: Duration = Duration::from_secs(2);

/// The highest step of the sound card's own volume, 1.5 dB apart, the highest none down.
pub const LINEOUT_TOP: u8 = 31;
const LINEOUT_STEP_DB: f32 = 1.5;

/// The game the helper looks after, `--menu-quits PID`, and the file it writes, `--power-off
/// FILE`, when POWER held ends the game to switch the handheld off.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Game {
    pub pid: u32,
    pub power_off: Option<PathBuf>,
}

/// A key the helper hears: a press of a volume key; MENU, POWER or SELECT going down or up; up
/// (true) or down pressed on the d-pad.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Key {
    Volume(Btn),
    Menu(bool),
    Power(bool),
    Select(bool),
    Dpad(bool),
}

/// The level after `key`, a volume key, in omega-zero's steps.
pub fn stepped(level: u8, key: Btn) -> u8 {
    match key {
        Btn::VolUp => level.saturating_add(VOLUME_STEP).min(VOLUME_MAX),
        Btn::VolDown => level.saturating_sub(VOLUME_STEP),
        _ => level,
    }
}

/// The level `state` plays at, through the headphones or the speaker: none when muted.
pub fn level_of(state: &AppState, headphones: bool) -> u8 {
    match headphones {
        true if state.muted_hp => 0,
        true => state.volume_hp,
        false if state.muted => 0,
        false => state.volume,
    }
}

/// `state` at `level` through the headphones or the speaker, unmuted, as a key leaves it.
pub fn set_level(state: &mut AppState, headphones: bool, level: u8) {
    if headphones {
        state.volume_hp = level;
        state.muted_hp = false;
    } else {
        state.volume = level;
        state.muted = false;
    }
}

fn headphones() -> bool {
    std::fs::read_to_string(GPIO).is_ok_and(|g| omega_power::headphones_in(&g))
}

/// The sound card's step that plays as loud as omega-zero plays `level` with the card at its
/// top: omega-zero's gain, the level's square, in the card's steps. None at 0, the lowest above.
pub fn lineout_step(level: u8) -> u8 {
    if level == 0 {
        return 0;
    }
    let db = 20.0 * crate::audio::volume::gain(level).log10();
    (LINEOUT_TOP as f32 + db / LINEOUT_STEP_DB)
        .round()
        .clamp(1.0, LINEOUT_TOP as f32) as u8
}

/// What `level` sets the card's volume to: its step, as loud as omega-zero, with a game; a
/// percentage of the card's range for a port.
fn setting(level: u8, loudness: bool) -> String {
    match loudness {
        true => lineout_step(level).to_string(),
        false => format!("{level}%"),
    }
}

fn apply(level: u8, loudness: bool) -> String {
    let value = setting(level, loudness);
    let set = Command::new("amixer")
        .args(["-q", "sset", CONTROL, &value])
        .status();
    if !set.is_ok_and(|s| s.success()) {
        eprintln!("omega-zero: volume keys: amixer could not set {CONTROL} to {value}");
    }
    value
}

/// The panel's light a step up or down, as SELECT with up or down steps it in DSperate.
fn step_light(root: &Path, up: bool) {
    let way = if up { "up" } else { "down" };
    let ran = Command::new("sh")
        .arg(root.join("System/brightness.sh"))
        .arg(way)
        .env("OMEGA_ROOT", root)
        .status();
    eprintln!("omega-zero: volume keys: SELECT+{way}, brightness.sh {ran:?}");
}

/// Ends the game, process `pid`.
fn end(pid: u32) {
    let _ = Command::new("kill").arg(pid.to_string()).status();
}

/// The volume keys until killed; with `game`, until MENU is held [`MENU_HOLD`] or POWER
/// [`POWER_HOLD`], which end the game too.
pub fn run(root: &Path, game: Option<Game>) {
    let mut state = read_app_state(root);
    let loudness = game.is_some();
    let mut level = level_of(&state, headphones());
    let nodes = pick_devices(Path::new("/dev/input"), Path::new("/sys/class/input"));
    let value = apply(level, loudness);
    eprintln!("omega-zero: volume keys: {CONTROL} {value} (level {level}), listening on {nodes:?}");
    let (keys, pressed) = mpsc::channel();
    for node in nodes {
        let keys = keys.clone();
        let game = game.is_some();
        std::thread::spawn(move || {
            let Ok(mut file) = std::fs::File::open(&node) else {
                return;
            };
            let mut hat = Hat::default();
            let mut packet = [0u8; EVENT_BYTES];
            while file.read_exact(&mut packet).is_ok() {
                let Some(ev) = decode(&packet) else {
                    continue;
                };
                let key = match ev.kind {
                    // a press, and the repeats of one held; the others going down and up
                    EV_KEY => match code_to_btn(ev.code) {
                        Some(key @ (Btn::VolUp | Btn::VolDown)) if ev.value != 0 => {
                            Key::Volume(key)
                        }
                        Some(Btn::Menu) if game && ev.value != 2 => Key::Menu(ev.value == 1),
                        Some(Btn::Power) if game && ev.value != 2 => Key::Power(ev.value == 1),
                        Some(Btn::Select) if game && ev.value != 2 => Key::Select(ev.value == 1),
                        _ => continue,
                    },
                    EV_ABS if game => {
                        let up = hat
                            .feed_as(ev, false)
                            .into_iter()
                            .find_map(|raw| match raw {
                                RawEvent::Down(Btn::Up) => Some(true),
                                RawEvent::Down(Btn::Down) => Some(false),
                                _ => None,
                            });
                        match up {
                            Some(up) => Key::Dpad(up),
                            None => continue,
                        }
                    }
                    _ => continue,
                };
                if keys.send(key).is_err() {
                    return;
                }
            }
        });
    }
    drop(keys);
    let mut menu_down: Option<Instant> = None;
    let mut power_down: Option<Instant> = None;
    let mut select = false;
    loop {
        let due = [
            menu_down.map(|t| t + MENU_HOLD),
            power_down.map(|t| t + POWER_HOLD),
        ]
        .into_iter()
        .flatten()
        .min();
        let key = match due {
            Some(due) => {
                let left = due.saturating_duration_since(Instant::now());
                match pressed.recv_timeout(left) {
                    Ok(key) => key,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let Some(game) = &game else { return };
                        let now = Instant::now();
                        if power_down.is_some_and(|t| now >= t + POWER_HOLD) {
                            eprintln!(
                                "omega-zero: volume keys: POWER held, ending {} to switch off",
                                game.pid
                            );
                            if let Some(flag) = &game.power_off {
                                if let Err(e) = std::fs::write(flag, b"") {
                                    eprintln!("omega-zero: volume keys: {}: {e}", flag.display());
                                }
                            }
                        } else {
                            eprintln!("omega-zero: volume keys: MENU held, ending {}", game.pid);
                        }
                        end(game.pid);
                        return;
                    }
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
            None => match pressed.recv() {
                Ok(key) => key,
                Err(_) => return,
            },
        };
        let key = match key {
            Key::Menu(true) => {
                menu_down.get_or_insert_with(Instant::now);
                continue;
            }
            Key::Menu(false) => {
                menu_down = None;
                continue;
            }
            Key::Power(true) => {
                power_down.get_or_insert_with(Instant::now);
                continue;
            }
            Key::Power(false) => {
                power_down = None;
                continue;
            }
            Key::Select(down) => {
                select = down;
                continue;
            }
            Key::Dpad(up) => {
                if select {
                    step_light(root, up);
                }
                continue;
            }
            Key::Volume(key) => key,
        };
        let phones = headphones();
        level = stepped(level_of(&state, phones), key);
        let value = apply(level, loudness);
        eprintln!(
            "omega-zero: volume keys: {key:?} -> level {level}, {CONTROL} {value} ({})",
            if phones { "headphones" } else { "speaker" }
        );
        set_level(&mut state, phones, level);
        if let Err(e) = write_app_state(root, &state) {
            eprintln!("omega-zero: volume keys: state: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_step_as_omega_zero_does_within_its_range() {
        assert_eq!(stepped(60, Btn::VolUp), 65);
        assert_eq!(stepped(60, Btn::VolDown), 55);
        assert_eq!(stepped(98, Btn::VolUp), VOLUME_MAX);
        assert_eq!(stepped(3, Btn::VolDown), 0);
        assert_eq!(stepped(60, Btn::A), 60);
    }

    #[test]
    fn the_level_is_the_speakers_or_the_headphones_and_none_muted() {
        let mut state = AppState {
            volume: 40,
            volume_hp: 20,
            ..AppState::default()
        };
        assert_eq!(level_of(&state, false), 40);
        assert_eq!(level_of(&state, true), 20);
        state.muted = true;
        assert_eq!(level_of(&state, false), 0);
        assert_eq!(level_of(&state, true), 20);
    }

    /// With a game, a level plays as loud as omega-zero plays it with the card at its top: full
    /// at 100, about 9 dB down at 60, the card's lowest step at the lowest level, none at 0.
    #[test]
    fn a_games_level_is_as_loud_as_omega_zeros() {
        assert_eq!(lineout_step(100), LINEOUT_TOP);
        assert_eq!(lineout_step(60), 25);
        assert_eq!(lineout_step(5), 1);
        assert_eq!(lineout_step(0), 0);
        let steps: Vec<u8> = (0..=100).step_by(5).map(lineout_step).collect();
        assert!(steps.windows(2).all(|w| w[0] <= w[1]), "{steps:?}");
        assert_eq!(setting(60, true), "25");
        assert_eq!(setting(60, false), "60%");
    }

    #[test]
    fn a_key_unmutes_what_it_sets_and_leaves_the_other() {
        let mut state = AppState {
            volume: 40,
            volume_hp: 20,
            muted: true,
            muted_hp: true,
            ..AppState::default()
        };
        set_level(&mut state, false, 5);
        assert_eq!((state.volume, state.muted), (5, false));
        assert_eq!((state.volume_hp, state.muted_hp), (20, true));
    }
}
