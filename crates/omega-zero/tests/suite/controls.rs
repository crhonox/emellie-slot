use crate::common;

use omega_input::{Action, Btn, Millis, RawEvent};
use omega_store::Platform;
use omega_zero::app::Phase;
use omega_zero::screens::controls::ControlsView;
use omega_zero::session::Session;

fn on_shelf() -> (tempfile::TempDir, Session) {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    let (s, _motor) = common::session_with_platform(d.path());
    assert!(
        matches!(s.app().phase(), Phase::Shelf),
        "not on the shelf: {:?}",
        s.app().phase()
    );
    (d, s)
}

fn feed(s: &mut Session, at: Millis, events: &[RawEvent]) {
    s.feed(events.iter().copied(), at);
}

fn tap_select(s: &mut Session, at: Millis) {
    feed(s, at, &[RawEvent::Down(Btn::Select)]);
    feed(s, at + 80, &[RawEvent::Up(Btn::Select)]);
    feed(s, at + 200, &[]);
}

#[test]
fn a_select_tap_on_the_shelf_opens_controls_and_another_closes_it() {
    let (_d, mut s) = on_shelf();
    tap_select(&mut s, 1_000);
    assert!(
        matches!(s.app().phase(), Phase::Controls),
        "a SELECT tap left {:?}",
        s.app().phase()
    );
    tap_select(&mut s, 2_000);
    assert!(
        matches!(s.app().phase(), Phase::Shelf),
        "a second SELECT tap left {:?}",
        s.app().phase()
    );
}

#[test]
fn b_closes_controls() {
    let (_d, mut s) = on_shelf();
    tap_select(&mut s, 1_000);
    assert!(matches!(s.app().phase(), Phase::Controls));
    s.app_mut().apply(Action::GbaDown(Btn::B));
    assert!(matches!(s.app().phase(), Phase::Shelf));
}

#[test]
fn a_select_held_for_the_game_opens_nothing() {
    let (_d, mut s) = on_shelf();
    feed(&mut s, 1_000, &[RawEvent::Down(Btn::Select)]);
    feed(&mut s, 1_700, &[]);
    feed(&mut s, 1_800, &[RawEvent::Up(Btn::Select)]);
    feed(&mut s, 2_000, &[]);
    assert!(
        matches!(s.app().phase(), Phase::Shelf),
        "a held SELECT left {:?}",
        s.app().phase()
    );
}

#[test]
fn a_select_chord_opens_nothing() {
    let (_d, mut s) = on_shelf();
    let before = s.app().brightness();
    feed(&mut s, 1_000, &[RawEvent::Down(Btn::Select)]);
    feed(&mut s, 1_050, &[RawEvent::Down(Btn::Up)]);
    feed(&mut s, 1_100, &[RawEvent::Up(Btn::Up)]);
    feed(&mut s, 1_150, &[RawEvent::Up(Btn::Select)]);
    feed(&mut s, 1_400, &[]);
    assert_ne!(s.app().brightness(), before, "the chord did not fire");
    assert!(
        matches!(s.app().phase(), Phase::Shelf),
        "SELECT+Up left {:?}",
        s.app().phase()
    );
}

#[test]
fn a_select_tap_in_a_game_opens_nothing() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = common::app_playing_in(d.path(), "Emerald");
    a.apply(Action::GbaDown(Btn::Select));
    a.apply(Action::SelectTap);
    assert!(
        matches!(a.phase(), Phase::Playing { .. }),
        "a SELECT tap left the game for {:?}",
        a.phase()
    );
}

/// The shelf's lines for a system with a core to pick, the GBA's and the SNES's.
const SHELF_WITH_CORES: [(&str, &str); 10] = [
    ("A", "PLAY"),
    ("HOLD A", "CLEAN START"),
    ("X", "CORE"),
    ("Y", "FAVOURITE"),
    ("MENU", "ADD TO"),
    ("START", "SETTINGS"),
    ("SELECT", "CONTROLS"),
    ("◀▶", "BROWSE"),
    ("▲▼", "LETTER"),
    ("L1 R1", "SHELF"),
];

/// What each button does on a GBA game's shelf and in one, as `App::apply` and the gestures do
/// it, in the words CONTROLS draws: trimmed to flow.html's grid, each column's actions as many
/// letters as it has room for.
#[test]
fn controls_says_what_the_shelf_and_a_gba_game_do_with_each_button() {
    let view = ControlsView::new(Platform::Gba);
    assert_eq!(view, ControlsView::default());
    assert_eq!(view.title, "CONTROLS");
    let names: Vec<_> = view.groups.iter().map(|g| g.name).collect();
    assert_eq!(names, ["SHELF", "IN GAME"]);
    assert_eq!(view.groups[0].lines, SHELF_WITH_CORES);
    assert_eq!(
        view.groups[1].lines,
        [
            ("X Y", "B A"),
            ("L2", "A"),
            ("R2", "FAST FORWARD"),
            ("R2 ×2", "LATCH FAST FWD"),
            ("MENU ×2", "SAVE STATES"),
            ("HOLD MENU", "EJECT"),
            ("SELECT+MENU", "LINK"),
            ("SELECT+▲▼", "BRIGHTNESS"),
            ("SELECT+◀▶", "SUNLIGHT"),
            ("SELECT+Y", "COLOUR"),
            ("SELECT+R1", "SCREENSHOT"),
            ("VOL+ VOL-", "MUTE"),
            ("HOLD POWER", "POWER MENU"),
        ]
    );
}

#[test]
fn a_game_boy_has_a_core_to_pick_and_plays_l1_and_r1_as_b_and_a() {
    for platform in [Platform::Gb, Platform::Gbc] {
        let view = ControlsView::new(platform);
        assert_eq!(view.groups[0].lines, SHELF_WITH_CORES, "{platform:?}");
        let game = &view.groups[1].lines;
        for line in [
            ("X Y", "B A"),
            ("L1 R1", "B A"),
            ("SELECT+MENU", "LINK"),
            ("SELECT+Y", "COLOUR"),
        ] {
            assert!(game.contains(&line), "{platform:?} has no {line:?}");
        }
        for line in [("L1 R1", "PICTURE SIZE")] {
            assert!(!game.contains(&line), "{platform:?} still has {line:?}");
        }
    }
}

#[test]
fn a_mega_drive_game_plays_l1_x_and_r1_as_a_b_and_c_and_l2_as_b() {
    let game = &ControlsView::new(Platform::Md).groups[1].lines;
    for line in [
        ("Y B A", "A B C"),
        ("L1 X R1", "A B C"),
        ("L2", "B"),
        ("R2", "FAST FORWARD"),
    ] {
        assert!(game.contains(&line), "no {line:?}");
    }
}

#[test]
fn a_snes_game_fast_forwards_but_neither_links_nor_corrects_colour() {
    let view = ControlsView::new(Platform::Snes);
    assert_eq!(view.groups[0].lines, SHELF_WITH_CORES);
    assert_eq!(
        view.groups[1].lines,
        [
            ("R2", "FAST FORWARD"),
            ("R2 ×2", "LATCH FAST FWD"),
            ("MENU ×2", "SAVE STATES"),
            ("HOLD MENU", "EJECT"),
            ("SELECT+▲▼", "BRIGHTNESS"),
            ("SELECT+◀▶", "SUNLIGHT"),
            ("SELECT+R1", "SCREENSHOT"),
            ("VOL+ VOL-", "MUTE"),
            ("HOLD POWER", "POWER MENU"),
        ]
    );
}

#[test]
fn a_playstation_game_fast_forwards_on_select_r2_and_swaps_discs() {
    // on a pad with no stick: one with a stick says what it does first
    let view = ControlsView::for_pad(Platform::Ps1, omega_power::PadLayout::NoStick);
    assert!(!view.groups[0].lines.contains(&("X", "CORE")));
    assert_eq!(
        view.groups[1].lines,
        [
            ("SELECT+R2", "FAST FORWARD"),
            ("SELECT+R2 ×2", "LATCH FAST FWD"),
            ("MENU ×2", "SAVE STATES"),
            ("HOLD MENU", "EJECT"),
            ("SELECT+MENU", "DISC"),
            ("SELECT+▲▼", "BRIGHTNESS"),
            ("SELECT+◀▶", "SUNLIGHT"),
            ("SELECT+R1", "SCREENSHOT"),
            ("VOL+ VOL-", "MUTE"),
            ("HOLD POWER", "POWER MENU"),
        ]
    );
}

#[test]
fn every_systems_controls_are_in_letters_the_label_font_has() {
    for platform in Platform::ALL {
        let view = ControlsView::new(platform);
        for (keys, does) in view.groups.iter().flat_map(|g| g.lines.iter()) {
            assert!(
                omega_ui::text::label_font().is_some_and(|font| format!("{keys}  {does}")
                    .chars()
                    .all(|c| c == ' ' || font.lookup_glyph_index(c) != 0)),
                "{platform:?}'s {keys} {does} has a character the label font has no glyph for"
            );
        }
    }
}

#[test]
fn controls_speaks_for_the_shelf_it_was_opened_on() {
    let d = crate::keys::root_with_games(Platform::Ps1, &["Ridge Racer", "Wipeout"]);
    let (mut s, _motor) = common::session_with_platform(d.path());
    tap_select(&mut s, 1_000);
    assert!(matches!(s.app().phase(), Phase::Controls));
    assert_eq!(
        s.app().controls_view(),
        Some(ControlsView::new(Platform::Ps1))
    );
}

#[test]
fn a_ds_game_is_worked_as_its_own_emulator_binds_it_on_each_pad() {
    use omega_power::PadLayout;
    let game = |pad| {
        ControlsView::for_pad(Platform::Nds, pad).groups[1]
            .lines
            .clone()
    };
    let none = game(PadLayout::NoStick);
    assert!(none.contains(&("MENU+Y", "✚ MOVES STYLUS")), "{none:?}");
    assert!(none.contains(&("R2", "TOUCH")), "{none:?}");
    let two = game(PadLayout::TwoSticks);
    assert!(two.contains(&("R STICK", "MOVE STYLUS")), "{two:?}");
    assert!(two.contains(&("L STICK", "D-PAD")), "{two:?}");
    assert!(game(PadLayout::OneStick).contains(&("STICK", "MOVE STYLUS")));
    for pad in [
        PadLayout::NoStick,
        PadLayout::OneStick,
        PadLayout::TwoSticks,
    ] {
        let lines = game(pad);
        for line in [
            ("MENU+START", "PAUSE MENU"),
            ("HOLD MENU", "BACK TO SHELF"),
            ("MENU+SELECT", "BACK TO SHELF"),
            ("L2", "SWAP SCREENS"),
            ("MENU+R1", "FAST FORWARD"),
            ("VOL+ VOL-", "VOLUME"),
            ("SELECT+▲▼", "BRIGHTNESS"),
        ] {
            assert!(lines.contains(&line), "{pad:?} has no {line:?}");
        }
        let shelf = &ControlsView::for_pad(Platform::Nds, pad).groups[0].lines;
        assert!(shelf.contains(&("X", "RESET KEYS")), "{pad:?}: {shelf:?}");
        // omega-zero's own in-game controls are not there while DSperate runs the game
        for gone in [
            ("HOLD MENU", "EJECT"),
            ("SELECT+R1", "SAVE STATE"),
            ("VOL+ VOL-", "MUTE"),
        ] {
            assert!(!lines.contains(&gone), "{pad:?} still says {gone:?}");
        }
    }
}

#[test]
fn a_playstation_game_on_a_pad_with_sticks_says_the_left_one_is_the_d_pad_or_analog() {
    use omega_power::PadLayout;
    let line = ("L STICK", "D-PAD / ANALOG");
    for pad in [PadLayout::OneStick, PadLayout::TwoSticks] {
        assert!(ControlsView::for_pad(Platform::Ps1, pad).groups[1]
            .lines
            .contains(&line));
        assert!(!ControlsView::for_pad(Platform::Snes, pad).groups[1]
            .lines
            .contains(&line));
    }
    assert!(
        !ControlsView::for_pad(Platform::Ps1, PadLayout::NoStick).groups[1]
            .lines
            .contains(&line)
    );
}
