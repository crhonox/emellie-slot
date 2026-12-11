//! What the buttons the systems disagree about do, through the session as the handheld drives
//! it: a PlayStation game is handed L2 and R2 and fast-forwards on SELECT+R2; a Mega Drive game
//! is handed L2 alone and fast-forwards on R2; a SNES game fast-forwards on R2 as a GBA game
//! does, its L2 nobody's.

use crate::common;

use std::time::{Duration, Instant};

use omega_input::{Btn, Keys, Millis, RawEvent};
use omega_retro::ButtonMask;
use omega_store::{write_app_state, AppState, Platform};
use omega_ui::CornerBadge;
use omega_zero::app::Phase;
use omega_zero::session::Session;
use tempfile::TempDir;

/// A card with one game of `platform` on it, `stem`, its file as the shelf finds it.
pub fn root_with(platform: Platform, stem: &str) -> TempDir {
    root_with_games(platform, &[stem])
}

/// A card with the games `stems` of `platform` on it. With two or more the handheld boots onto
/// the shelf; a card with one game puts it straight in.
pub fn root_with_games(platform: Platform, stems: &[&str]) -> TempDir {
    let d = common::tmp_root_with_carts(&[]);
    let dir = d.path().join("Games").join(platform.dir_name());
    std::fs::create_dir_all(&dir).expect("the system's folder");
    for stem in stems {
        let rom = dir.join(format!("{stem}.{}", platform.extensions()[0]));
        std::fs::write(rom, vec![0u8; 0x8000]).expect("write the game");
    }
    d
}

/// A session playing `stem`, of `platform`, on the mock core, with the game drawn.
fn playing(d: &TempDir, platform: Platform, stem: &str) -> (Session, Millis) {
    write_app_state(
        d.path(),
        &AppState {
            cart: Some(stem.into()),
            cart_platform: Some(platform),
            clock_set: true,
            utc_offset_min: 0,
            ..Default::default()
        },
    )
    .expect("write omega-zero.state");
    let mut s = Session::boot(d.path().to_path_buf());
    let mut now: Millis = 0;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !(matches!(s.app().phase(), Phase::Playing { .. }) && s.game_visible()) {
        assert!(Instant::now() < deadline, "the game never came up");
        step(&mut s, &mut now, None);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(s.app().platform(), platform);
    (s, now)
}

fn step(s: &mut Session, now: &mut Millis, ev: Option<RawEvent>) {
    *now += 16;
    s.feed(ev, *now);
    s.update(1.0 / 60.0);
}

fn held(s: &Session) -> u16 {
    s.emu().expect("a game has a core").input().0
}

#[test]
fn each_system_says_what_its_buttons_do() {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let mut a = common::boot(d.path());
    let keys = |a: &mut omega_zero::app::App, p: Platform| {
        a.set_platform(p);
        a.keys()
    };
    for p in [Platform::Gba, Platform::Gb, Platform::Gbc] {
        assert_eq!(
            keys(&mut a, p),
            Keys {
                game_l2: true,
                ..Keys::HANDHELD
            },
            "{p:?}"
        );
    }
    assert_eq!(
        keys(&mut a, Platform::Snes),
        Keys {
            game_l2_r2: false,
            game_l2: false,
            colour: false,
        }
    );
    assert_eq!(
        keys(&mut a, Platform::Md),
        Keys {
            game_l2_r2: false,
            game_l2: true,
            colour: false,
        }
    );
    assert_eq!(
        keys(&mut a, Platform::Ps1),
        Keys {
            game_l2_r2: true,
            game_l2: false,
            colour: false,
        }
    );
}

#[test]
fn a_playstation_game_is_handed_l2_and_r2() {
    let d = root_with(Platform::Ps1, "Ridge Racer");
    let (mut s, mut now) = playing(&d, Platform::Ps1, "Ridge Racer");

    step(&mut s, &mut now, Some(RawEvent::Down(Btn::L2)));
    for _ in 0..30 {
        step(&mut s, &mut now, None);
    }
    assert_ne!(held(&s) & ButtonMask::L2, 0, "L2 never reached the game");
    step(&mut s, &mut now, Some(RawEvent::Up(Btn::L2)));
    assert_eq!(held(&s) & ButtonMask::L2, 0, "the game was left holding L2");

    step(&mut s, &mut now, Some(RawEvent::Down(Btn::R2)));
    assert_ne!(held(&s) & ButtonMask::R2, 0, "R2 never reached the game");
    assert_eq!(s.app().ff_badge(), None, "R2 alone fast-forwarded");
    step(&mut s, &mut now, Some(RawEvent::Up(Btn::R2)));
    assert_eq!(held(&s) & ButtonMask::R2, 0, "the game was left holding R2");
}

#[test]
fn select_and_r2_fast_forward_a_playstation_game() {
    let d = root_with(Platform::Ps1, "Ridge Racer");
    let (mut s, mut now) = playing(&d, Platform::Ps1, "Ridge Racer");

    step(&mut s, &mut now, Some(RawEvent::Down(Btn::Select)));
    step(&mut s, &mut now, Some(RawEvent::Down(Btn::R2)));
    assert!(
        matches!(s.app().ff_badge(), Some(CornerBadge::FastForward { .. })),
        "SELECT+R2 did not fast-forward: {:?}",
        s.app().ff_badge()
    );
    assert_eq!(
        held(&s) & (ButtonMask::R2 | ButtonMask::SELECT),
        0,
        "the chord reached the game"
    );
    step(&mut s, &mut now, Some(RawEvent::Up(Btn::R2)));
    step(&mut s, &mut now, Some(RawEvent::Up(Btn::Select)));
    assert_eq!(s.app().ff_badge(), None, "the fast forward outlived R2");
}

#[test]
fn a_snes_game_fast_forwards_on_r2_and_l2_does_nothing() {
    let d = root_with(Platform::Snes, "Super Metroid");
    let (mut s, mut now) = playing(&d, Platform::Snes, "Super Metroid");

    step(&mut s, &mut now, Some(RawEvent::Down(Btn::R2)));
    assert!(s.app().ff_badge().is_some(), "R2 did not fast-forward");
    assert_eq!(held(&s) & ButtonMask::R2, 0, "R2 reached the game");
    step(&mut s, &mut now, Some(RawEvent::Up(Btn::R2)));
    assert_eq!(s.app().ff_badge(), None);

    step(&mut s, &mut now, Some(RawEvent::Down(Btn::L2)));
    for _ in 0..30 {
        step(&mut s, &mut now, None);
    }
    assert_eq!(held(&s) & ButtonMask::L2, 0, "L2 reached the game");
    step(&mut s, &mut now, Some(RawEvent::Up(Btn::L2)));
}

#[test]
fn a_mega_drive_game_is_handed_l2_and_fast_forwards_on_r2() {
    let d = root_with(Platform::Md, "Sonic");
    let (mut s, mut now) = playing(&d, Platform::Md, "Sonic");

    step(&mut s, &mut now, Some(RawEvent::Down(Btn::L2)));
    assert_ne!(held(&s) & ButtonMask::L2, 0, "L2 never reached the game");
    assert_eq!(s.app().ff_badge(), None, "L2 fast-forwarded");
    step(&mut s, &mut now, Some(RawEvent::Up(Btn::L2)));
    assert_eq!(held(&s) & ButtonMask::L2, 0, "the game was left holding L2");

    step(&mut s, &mut now, Some(RawEvent::Down(Btn::R2)));
    assert!(s.app().ff_badge().is_some(), "R2 did not fast-forward");
    assert_eq!(held(&s) & ButtonMask::R2, 0, "R2 reached the game");
    step(&mut s, &mut now, Some(RawEvent::Up(Btn::R2)));
}

#[test]
fn a_gba_game_is_handed_l2_but_not_r2() {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let (mut s, mut now) = playing(&d, Platform::Gba, "Emerald");
    step(&mut s, &mut now, Some(RawEvent::Down(Btn::R2)));
    assert!(s.app().ff_badge().is_some(), "R2 did not fast-forward");
    step(&mut s, &mut now, Some(RawEvent::Down(Btn::L2)));
    assert_eq!(held(&s) & ButtonMask::R2, 0, "R2 reached the game");
    assert_ne!(held(&s) & ButtonMask::L2, 0, "L2 never reached the game");
}
