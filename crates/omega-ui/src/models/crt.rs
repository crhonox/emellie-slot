//! A PICO-8 cart's: a 14-inch computer CRT, PICO-8's square picture on its 4:3 glass with dark
//! glass either side, as it shows on such a monitor. Drawn from a picture of one, its front
//! straightened out of a three-quarter view (assets/crt.png, 843 by 947): the beige case, the
//! brown bezel, the curved glass, the power light, and the base it stands on. The square the
//! game shows in is clear in the picture but for the glass's reflections, which stay over the
//! game as glare.
//!
//! A 14-inch monitor of the kind is about 360 mm wide, 370 tall with its base and 400 deep (the
//! Hitachi 14MVX is 358 by 372 by 403, Apple's Multiple Scan 14 366 by 378 by 386). The picture
//! is drawn to that size, its width and height each scaled on their own.

use std::sync::OnceLock;

use crate::cart::{Board, CartFace, Spec};
use crate::silhouette::{depth_map, Detail};

const ART_PNG: &[u8] = include_bytes!("../../assets/crt.png");

/// The picture's size, in its own pixels.
const ART_W: u32 = 843;
const ART_H: u32 = 947;

/// The monitor's size, in millimetres.
const MM_W: f32 = 360.0;
const MM_H: f32 = 370.0;
const MM_DEEP: f32 = 400.0;

/// The face's size in pixels: three to every four millimetres.
pub const CRT_W: u32 = 270;
pub const CRT_H: u32 = 278;

/// How deep it is, as a share of its width: 400 mm on its 360.
pub const THICK: f32 = MM_DEEP / MM_W;

/// How big it stands on the shelf, as a share of its own size.
pub const SHELF_SCALE: f32 = 1.0;

/// The square the game shows in, in the picture's pixels: square once the picture is drawn to
/// the monitor's size, in the middle of the glass, a little short of its top and foot.
const SCREEN: (u32, u32, u32, u32) = (200, 119, 543, 593);

/// The outline, in the picture's pixels, clockwise from the top left: the case's square front
/// and the base narrowing under it, 7 of the picture's pixels inside its soft edge, where the
/// case is solid at the face's size too.
const OUTLINE_PX: &[(f32, f32)] = &[
    (10.0, 7.0),
    (833.0, 7.0),
    (836.0, 10.0),
    (836.0, 869.0),
    (805.0, 886.0),
    (775.0, 934.0),
    (68.0, 934.0),
    (38.0, 886.0),
    (7.0, 869.0),
    (7.0, 10.0),
];

/// The outline in drawing units, 240 across as every cart's drawing is, and the drawing's size,
/// the monitor's own proportions.
pub(crate) fn outline() -> (Vec<(f32, f32)>, (f32, f32)) {
    let h = 240.0 * MM_H / MM_W;
    let (kx, ky) = (240.0 / ART_W as f32, h / ART_H as f32);
    let points = OUTLINE_PX.iter().map(|&(x, y)| (x * kx, y * ky)).collect();
    (points, (240.0, h))
}

fn sx(x: u32) -> u32 {
    (x * CRT_W + ART_W / 2) / ART_W
}

fn sy(y: u32) -> u32 {
    (y * CRT_H + ART_H / 2) / ART_H
}

/// The square, in the face's pixels: where the game's label goes.
pub(crate) fn label_rect() -> (u32, u32, u32, u32) {
    let (x, y, w, h) = SCREEN;
    (sx(x), sy(y), sx(x + w) - sx(x), sy(y + h) - sy(y))
}

/// The picture at the face's size.
fn art() -> &'static [u8] {
    static ART: OnceLock<Vec<u8>> = OnceLock::new();
    ART.get_or_init(|| {
        crate::art::decode_bytes(ART_PNG)
            .map(|(rgba, w, h)| crate::art::resample(&rgba, w, h, CRT_W, CRT_H))
            .unwrap_or_else(|| vec![0; (CRT_W * CRT_H * 4) as usize])
    })
}

/// The monitor's cover: the picture's, the square counted in.
fn mask() -> &'static [u8] {
    static MASK: OnceLock<Vec<u8>> = OnceLock::new();
    MASK.get_or_init(|| {
        let (lx, ly, lw, lh) = label_rect();
        art()
            .chunks_exact(4)
            .enumerate()
            .map(|(i, px)| {
                let (x, y) = (i as u32 % CRT_W, i as u32 / CRT_W);
                let screen = x >= lx && x < lx + lw && y >= ly && y < ly + lh;
                if screen {
                    255
                } else {
                    px[3]
                }
            })
            .collect()
    })
}

fn depth() -> &'static [u8] {
    static DEPTH: OnceLock<Vec<u8>> = OnceLock::new();
    DEPTH.get_or_init(|| depth_map(mask(), CRT_W as usize, CRT_H as usize))
}

fn detail() -> &'static Detail {
    static DETAIL: OnceLock<Detail> = OnceLock::new();
    DETAIL.get_or_init(|| Detail::blank(CRT_W, CRT_H))
}

/// How the face is laid out. A clear case would show a board low in it.
pub(crate) fn spec() -> Spec {
    let label = label_rect();
    Spec {
        w: CRT_W,
        h: CRT_H,
        label,
        label_round: 0,
        mask: mask(),
        depth: depth(),
        detail: detail(),
        max_h: (label.3 - 2 * crate::cart::PAD) as f32,
        rim: 0,
        board: Board {
            x: (0.15, 0.85),
            top: 0.7,
            pins: (0.2, 0.8),
            contacts_from: 0.9,
            traces_from: 0.8,
        },
    }
}

/// The face: `label`, the game's picture, `label_rect()`'s size, with the monitor laid over it,
/// its glass's reflections over the game.
pub(crate) fn face(label: &[u8]) -> CartFace {
    let (lx, ly, lw, lh) = label_rect();
    let mut rgba = vec![0u8; (CRT_W * CRT_H * 4) as usize];
    for y in 0..lh {
        let from = (y * lw * 4) as usize;
        let to = (((ly + y) * CRT_W + lx) * 4) as usize;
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
        w: CRT_W,
        h: CRT_H,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_face_has_the_monitors_own_proportions() {
        let real = MM_W / MM_H;
        let face = CRT_W as f32 / CRT_H as f32;
        assert!((face - real).abs() < 0.01, "{face} {real}");
        assert_eq!(art().len(), (CRT_W * CRT_H * 4) as usize);
    }

    #[test]
    fn the_game_shows_square_in_the_middle_of_the_glass() {
        let (lx, ly, lw, lh) = label_rect();
        assert!(lw.abs_diff(lh) <= 1, "{lw} by {lh}");
        let middle = lx + lw / 2;
        assert!(middle.abs_diff(CRT_W * 151 / 270) <= 2, "{middle}");
        let at = |x: u32, y: u32| art()[((y * CRT_W + x) * 4 + 3) as usize];
        // the glass over the game lets most of it through; the case beside it does not
        assert!(at(lx + lw * 3 / 4, ly + lh / 2) < 128);
        assert_eq!(at(4, CRT_H / 2), 255);
    }

    #[test]
    fn the_outline_spans_the_drawing() {
        let (points, (w, h)) = outline();
        assert_eq!(w, 240.0);
        assert!((h - 246.67).abs() < 0.05, "{h}");
        assert!(points.iter().all(|&(x, y)| x <= w + 0.01 && y <= h + 0.01));
    }
}
