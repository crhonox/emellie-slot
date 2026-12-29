use std::collections::HashMap;

use omega_gfx::{Canvas, Filter};
use omega_store::{Core, Platform};
use omega_zero::video_mode::{
    parse_grid, parse_picture, picture_rect, pixellated, pixellates, placed, screen_on, VideoMode,
};

fn keys(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn an_overlays_picture_is_read_as_retroarch_says_it() {
    let square = Canvas::SQUARE;
    let k = keys(&[("x", "40"), ("y", "61"), ("w", "640"), ("h", "576")]);
    assert_eq!(parse_picture(&k, square), Some([40.0, 61.0, 640.0, 576.0]));
    // off the canvas, or not all there, it is not used
    let off = keys(&[("x", "100"), ("y", "61"), ("w", "640"), ("h", "576")]);
    assert_eq!(parse_picture(&off, square), None);
    assert_eq!(
        parse_picture(&keys(&[("x", "0"), ("y", "0")]), square),
        None
    );
}

#[test]
fn a_game_boy_under_its_overlay_fills_the_overlays_window_sharply() {
    let rect = [40.0, 61.0, 640.0, 576.0];
    for platform in [Platform::Gb, Platform::Gbc] {
        let s = placed(Canvas::SQUARE, platform, rect, 0);
        assert_eq!(s.view.filter, Filter::Sharp);
        // the picture is the Game Boy's own window, so the overlay is checked against it
        let shown = picture_rect(platform, s.view);
        for (a, b) in shown.iter().zip(rect) {
            assert!((a - b).abs() < 0.01, "{shown:?}");
        }
        assert!(!s.bands.is_empty());
    }
}

#[test]
fn a_console_under_its_overlay_fills_it_with_its_whole_frame() {
    let rect = [0.0, 90.0, 720.0, 540.0];
    let s = placed(Canvas::SQUARE, Platform::Snes, rect, 0);
    assert_eq!(s.view.rect, rect);
    assert_eq!(picture_rect(Platform::Snes, s.view), rect);
}

#[test]
fn an_overlays_grid_is_read_in_hundredths_and_draws_through_the_grid_filter() {
    assert_eq!(parse_grid(&keys(&[("grid", "0.35")])), 35);
    assert_eq!(parse_grid(&keys(&[("grid", "2")])), 100);
    assert_eq!(parse_grid(&keys(&[("grid", "-1")])), 0);
    assert_eq!(parse_grid(&keys(&[("grid", "dark")])), 0);
    assert_eq!(parse_grid(&keys(&[])), 0);
    let rect = [40.0, 61.0, 640.0, 576.0];
    let s = placed(Canvas::SQUARE, Platform::Gbc, rect, 35);
    assert_eq!(s.view.filter, Filter::Grid(35));
    assert_eq!(s.still, s.view);
}

#[test]
fn only_an_original_game_boy_game_on_gambatte_is_pixellated() {
    for platform in Platform::ALL {
        for core in Core::ALL {
            let want = platform == Platform::Gb && core == Core::Gambatte;
            assert_eq!(pixellates(platform, core), want, "{platform:?} {core:?}");
        }
    }
}

#[test]
fn a_pixellated_game_boy_loses_the_lcd_mask_but_not_an_overlays_grid() {
    for c in Canvas::ALL {
        for mode in [VideoMode::Actual, VideoMode::Stretch] {
            let plain = screen_on(c, Platform::Gb, mode);
            let s = pixellated(plain.clone(), false);
            assert_eq!(s.view.filter, Filter::Pixellate, "{c:?} {mode:?}");
            assert_eq!(s.still.filter, Filter::Pixellate, "{c:?} {mode:?}");
            assert_eq!(
                (s.view.rect, s.view.uv),
                (plain.view.rect, plain.view.uv),
                "it moved"
            );
        }
    }
    let rect = [40.0, 61.0, 640.0, 576.0];
    let grid = pixellated(placed(Canvas::SQUARE, Platform::Gb, rect, 35), false);
    assert_eq!(grid.view.filter, Filter::Grid(35));
}

#[test]
fn a_weak_gpu_pixellates_at_a_whole_scale_alone() {
    let on = |mode| pixellated(screen_on(Canvas::FOUR_THREE, Platform::Gb, mode), true);
    assert_eq!(on(VideoMode::Actual).view.filter, Filter::Pixellate);
    assert_eq!(on(VideoMode::Stretch).view.filter, Filter::Sharp);
}
