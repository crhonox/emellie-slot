//! A PICO-8 cart's: the cart PICO-8 saves a game as, drawn from the player's picture of one
//! (assets/pico8_cart.png, 160 by 205): the grey cart with PICO-8 and WWW.PICO-8.COM along its
//! top, the label's window under them in a thin white frame, and the dark band at its foot
//! reading PICO-8 CARTRIDGE. The cart's shape is the picture's; the game's label covers the whole
//! of its face, the picture's grey, writing and band under it. A game with no label is the
//! picture's cart whole, its title in the window, as `framed_face` draws it.
//!
//! The picture is pixel art, so the face is its shape at twice its size, 320 by 410, the label
//! covering it. The corners are cut, three pixels at three of them and ten across the bottom
//! right.

use std::sync::OnceLock;

use crate::cart::{Board, CartFace, Spec};
use crate::silhouette::{depth_map, Detail};

const ART_PNG: &[u8] = include_bytes!("../../assets/pico8_cart.png");

/// The picture's size, in its own pixels.
const ART_W: u32 = 160;
const ART_H: u32 = 205;

/// How many of the face's pixels each of the picture's takes across and down.
const SCALE: u32 = 2;

/// The face's size in pixels.
pub const P8_W: u32 = ART_W * SCALE;
pub const P8_H: u32 = ART_H * SCALE;

/// How thick the cart stands, as a share of its width.
pub const THICK: f32 = 0.12;

/// How big the cart stands on the shelf, as a share of its own size: about as tall as the DS
/// card.
pub const SHELF_SCALE: f32 = 0.66;

/// The label, in the picture's pixels: the whole face.
const LABEL: (u32, u32, u32, u32) = (0, 0, ART_W, ART_H);

/// The picture's window, in its own pixels, clear in the picture though the cart is solid there.
const WINDOW: (u32, u32, u32, u32) = (16, 24, 128, 128);

/// The outline, in the picture's pixels, clockwise from the top left.
const OUTLINE_PX: &[(f32, f32)] = &[
    (3.0, 0.0),
    (157.0, 0.0),
    (160.0, 3.0),
    (160.0, 194.0),
    (149.0, 205.0),
    (3.0, 205.0),
    (0.0, 202.0),
    (0.0, 3.0),
];

/// The outline in drawing units, 240 across as every cart's drawing is, and the drawing's size.
pub(crate) fn outline() -> (Vec<(f32, f32)>, (f32, f32)) {
    let k = 240.0 / ART_W as f32;
    let points = OUTLINE_PX.iter().map(|&(x, y)| (x * k, y * k)).collect();
    (points, (240.0, ART_H as f32 * k))
}

/// The label's place, in the face's pixels.
pub(crate) fn label_rect() -> (u32, u32, u32, u32) {
    let (x, y, w, h) = LABEL;
    (x * SCALE, y * SCALE, w * SCALE, h * SCALE)
}

/// The window's place, in the face's pixels: 256 by 256, PICO-8's 128 by 128 at twice the size.
pub(crate) fn window_rect() -> (u32, u32, u32, u32) {
    let (x, y, w, h) = WINDOW;
    (x * SCALE, y * SCALE, w * SCALE, h * SCALE)
}

/// The picture at the face's size, each of its pixels a square of the face's, each solid or
/// clear: the picture's plastic is a shade short of solid (252 to 254), its clear corners a shade
/// over clear (1 or 3), as pixel art each is one or the other.
fn art() -> &'static [u8] {
    static ART: OnceLock<Vec<u8>> = OnceLock::new();
    ART.get_or_init(|| {
        let Some((rgba, w, h)) = crate::art::decode_bytes(ART_PNG) else {
            return vec![0; (P8_W * P8_H * 4) as usize];
        };
        let mut out = vec![0u8; (P8_W * P8_H * 4) as usize];
        for y in 0..P8_H {
            for x in 0..P8_W {
                let (sx, sy) = ((x / SCALE).min(w - 1), (y / SCALE).min(h - 1));
                let from = ((sy * w + sx) * 4) as usize;
                let to = ((y * P8_W + x) * 4) as usize;
                out[to..to + 4].copy_from_slice(&rgba[from..from + 4]);
                out[to + 3] = if rgba[from + 3] >= 128 { 255 } else { 0 };
            }
        }
        out
    })
}

/// The cart's cover: the picture's, its window counted in.
fn mask() -> &'static [u8] {
    static MASK: OnceLock<Vec<u8>> = OnceLock::new();
    MASK.get_or_init(|| {
        let (lx, ly, lw, lh) = window_rect();
        art()
            .chunks_exact(4)
            .enumerate()
            .map(|(i, px)| {
                let (x, y) = (i as u32 % P8_W, i as u32 / P8_W);
                match x >= lx && x < lx + lw && y >= ly && y < ly + lh {
                    true => 255,
                    false => px[3],
                }
            })
            .collect()
    })
}

fn depth() -> &'static [u8] {
    static DEPTH: OnceLock<Vec<u8>> = OnceLock::new();
    DEPTH.get_or_init(|| depth_map(mask(), P8_W as usize, P8_H as usize))
}

fn detail() -> &'static Detail {
    static DETAIL: OnceLock<Detail> = OnceLock::new();
    DETAIL.get_or_init(|| Detail::blank(P8_W, P8_H))
}

/// How the cart is laid out. A clear one would show a board low in it.
pub(crate) fn spec() -> Spec {
    let label = label_rect();
    Spec {
        w: P8_W,
        h: P8_H,
        label,
        label_round: 0,
        mask: mask(),
        depth: depth(),
        detail: detail(),
        max_h: (label.3 - 2 * crate::cart::PAD) as f32,
        rim: 0,
        board: Board {
            x: (0.12, 0.88),
            top: 0.78,
            pins: (0.15, 0.85),
            contacts_from: 0.92,
            traces_from: 0.84,
        },
    }
}

/// [`spec`] with the window for its label: what a title is drawn in for a game with no label.
pub(crate) fn window_spec() -> Spec {
    let window = window_rect();
    Spec {
        label: window,
        max_h: (window.3 - 2 * crate::cart::PAD) as f32,
        ..spec()
    }
}

/// The face of a game with no label: `label`, `window_rect()`'s size, in the window, the picture's
/// cart laid over it, its white frame over the label's outermost pixels.
pub(crate) fn framed_face(label: &[u8]) -> CartFace {
    let (lx, ly, lw, lh) = window_rect();
    let mut rgba = vec![0u8; (P8_W * P8_H * 4) as usize];
    for y in 0..lh {
        let from = (y * lw * 4) as usize;
        let to = (((ly + y) * P8_W + lx) * 4) as usize;
        rgba[to..to + (lw * 4) as usize].copy_from_slice(&label[from..from + (lw * 4) as usize]);
    }
    for (d, s) in rgba.chunks_exact_mut(4).zip(art().chunks_exact(4)) {
        let a = s[3] as u32;
        if a == 0 {
            continue;
        }
        let under = d[3] as u32 * (255 - a) / 255;
        let out = a + under;
        for c in 0..3 {
            d[c] = ((s[c] as u32 * a + d[c] as u32 * under + out / 2) / out) as u8;
        }
        d[3] = out as u8;
    }
    CartFace {
        rgba,
        w: P8_W,
        h: P8_H,
    }
}

/// The face: `label`, the game's, `label_rect()`'s size, cut to the cart's shape.
pub(crate) fn face(label: &[u8]) -> CartFace {
    let mut rgba = label[..(P8_W * P8_H * 4) as usize].to_vec();
    for (d, &m) in rgba.chunks_exact_mut(4).zip(mask()) {
        d[3] = (d[3] as u32 * m as u32 / 255) as u8;
    }
    CartFace {
        rgba,
        w: P8_W,
        h: P8_H,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_decodes_at_twice_its_size() {
        assert_eq!(art().len(), (P8_W * P8_H * 4) as usize);
        let at = |x: u32, y: u32| art()[((y * P8_W + x) * 4 + 3) as usize];
        // the window is clear, the grey beside it is not, nor the band at the foot
        assert_eq!(at(P8_W / 2, 48 + 128), 0);
        assert_eq!(at(8, P8_H / 2), 255);
        assert_eq!(at(P8_W / 2, 180 * SCALE), 255);
        // the corners are cut
        assert_eq!(at(0, 0), 0);
        assert_eq!(at(P8_W - 1, P8_H - 1), 0);
    }

    #[test]
    fn the_label_covers_the_whole_face() {
        assert_eq!(label_rect(), (0, 0, P8_W, P8_H));
    }

    #[test]
    fn the_label_shows_over_all_the_face_but_the_cut_corners() {
        let red: Vec<u8> = [255, 0, 0, 255].repeat((P8_W * P8_H) as usize);
        let face = face(&red);
        let at = |x: u32, y: u32| &face.rgba[((y * P8_W + x) * 4) as usize..][..4];
        // the window, the grey beside it and the band at the foot all show the label
        assert_eq!(at(P8_W / 2, 48 + 128), &[255, 0, 0, 255]);
        assert_eq!(at(8, P8_H / 2), &[255, 0, 0, 255]);
        assert_eq!(at(P8_W / 2, 180 * SCALE), &[255, 0, 0, 255]);
        assert_eq!(at(P8_W / 2, 4), &[255, 0, 0, 255]);
        // the corners stay cut
        assert_eq!(at(0, 0)[3], 0);
        assert_eq!(at(P8_W - 1, P8_H - 1)[3], 0);
    }

    #[test]
    fn with_no_label_the_title_shows_through_the_window_only() {
        assert_eq!(window_rect(), (32, 48, 256, 256));
        let (_, _, lw, lh) = window_rect();
        let red: Vec<u8> = [255, 0, 0, 255].repeat((lw * lh) as usize);
        let face = framed_face(&red);
        let at = |x: u32, y: u32| &face.rgba[((y * P8_W + x) * 4) as usize..][..4];
        // in the window, the title's; beside it and in the band at the foot, the cart's own
        assert_eq!(at(P8_W / 2, 48 + 128), &[255, 0, 0, 255]);
        assert_ne!(at(8, P8_H / 2)[..3], [255, 0, 0]);
        assert_ne!(at(P8_W / 2, 180 * SCALE)[..3], [255, 0, 0]);
        // the window's white frame lies over the title's outermost pixels
        assert!(at(P8_W / 2, 48)[..3].iter().all(|&c| c > 200));
        assert_eq!(window_spec().label, window_rect());
    }

    #[test]
    fn the_outline_spans_the_drawing() {
        let (points, (w, h)) = outline();
        assert_eq!(w, 240.0);
        assert!((h - 307.5).abs() < 0.01, "{h}");
        assert!(points.iter().all(|&(x, y)| x <= w + 0.01 && y <= h + 0.01));
    }
}
