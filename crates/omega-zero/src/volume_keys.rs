//! VOL+ and VOL- while a port plays, `omega-zero --volume-keys CARD`: `System/ports.sh` runs it
//! beside the port and stops it after. A port plays straight to the sound card, past omega-zero's
//! own volume, so the keys step the card's `lineout volume` instead, as spruceOS does, from the
//! level omega-zero was at and in its steps; each step is kept in the card's state, so omega-zero
//! comes back at it. ports.sh gives the control back the level it had.
//!
//! `System/pico8.sh` runs it as `--volume-keys CARD --menu-quits PID`: PICO-8 has no way back
//! of its own, so with MENU held a second the helper ends PICO-8, process PID, and itself, as MENU
//! held leaves DSperate.

use std::io::Read;
use std::path::Path;
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use omega_input::Btn;
use omega_store::{read_app_state, write_app_state, AppState, VOLUME_MAX};

use crate::app::VOLUME_STEP;
use crate::input::evdev::{code_to_btn, decode, pick_devices, EVENT_BYTES, EV_KEY};

/// The sound card's own volume on the H700 handhelds.
pub const CONTROL: &str = "lineout volume";

const GPIO: &str = "/sys/kernel/debug/gpio";

/// How long MENU is held to leave, with `--menu-quits`: as long as it is in DSperate.
pub const MENU_HOLD: Duration = Duration::from_secs(1);

/// A key the helper hears: a press of a volume key, or MENU going down or up.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Key {
    Volume(Btn),
    Menu(bool),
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

fn apply(level: u8) {
    let set = Command::new("amixer")
        .args(["-q", "sset", CONTROL, &format!("{level}%")])
        .status();
    if !set.is_ok_and(|s| s.success()) {
        eprintln!("omega-zero: volume keys: amixer could not set {CONTROL} to {level}%");
    }
}

/// The volume keys until killed; with `menu_quits`, until MENU is held [`MENU_HOLD`], which
/// ends that process too.
pub fn run(root: &Path, menu_quits: Option<u32>) {
    let mut state = read_app_state(root);
    let mut level = level_of(&state, headphones());
    let nodes = pick_devices(Path::new("/dev/input"), Path::new("/sys/class/input"));
    eprintln!("omega-zero: volume keys: {CONTROL} {level}%, listening on {nodes:?}");
    apply(level);
    let (keys, pressed) = mpsc::channel();
    for node in nodes {
        let keys = keys.clone();
        std::thread::spawn(move || {
            let Ok(mut file) = std::fs::File::open(&node) else {
                return;
            };
            let mut packet = [0u8; EVENT_BYTES];
            while file.read_exact(&mut packet).is_ok() {
                let Some(ev) = decode(&packet).filter(|ev| ev.kind == EV_KEY) else {
                    continue;
                };
                // a press, and the repeats of one held; MENU's going down and up
                let key = match code_to_btn(ev.code) {
                    Some(key @ (Btn::VolUp | Btn::VolDown)) if ev.value != 0 => Key::Volume(key),
                    Some(Btn::Menu) if menu_quits.is_some() && ev.value != 2 => {
                        Key::Menu(ev.value == 1)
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
    loop {
        let key = match menu_down {
            Some(down) => {
                let left = (down + MENU_HOLD).saturating_duration_since(Instant::now());
                match pressed.recv_timeout(left) {
                    Ok(key) => key,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(pid) = menu_quits {
                            eprintln!("omega-zero: volume keys: MENU held, ending {pid}");
                            let _ = Command::new("kill").arg(pid.to_string()).status();
                        }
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
            Key::Volume(key) => key,
        };
        let phones = headphones();
        level = stepped(level_of(&state, phones), key);
        eprintln!(
            "omega-zero: volume keys: {key:?} -> {CONTROL} {level}% ({})",
            if phones { "headphones" } else { "speaker" }
        );
        apply(level);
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
