//! A port's "cart": the Retroid Pocket 5, drawn from a straight-on picture of one
//! (assets/pocket.png, 1108 by 449), the port's art on its screen. The screen is clear in the
//! picture but for a shadow round its edge, so the art fills it and the handheld round it stays
//! the picture's own.
//!
//! The handheld is 199.2 by 78.5 mm and 15.6 mm thick (Retroid's figures). The picture is a
//! little taller than that for its width, so it is drawn to the real size, not to its own: its
//! width and height each scaled on their own.

use std::sync::OnceLock;

use crate::cart::{Board, CartFace, Spec};
use crate::silhouette::{depth_map, Detail};

const ART_PNG: &[u8] = include_bytes!("../../assets/pocket.png");

/// The picture's size, in its own pixels.
const ART_W: u32 = 1108;
const ART_H: u32 = 449;

/// The handheld's size, in millimetres.
const MM_W: f32 = 199.2;
const MM_H: f32 = 78.5;

/// The face's size in pixels: 2 to the millimetre.
pub const POCKET_W: u32 = 398;
pub const POCKET_H: u32 = 157;

/// How thick it is, as a share of its width: 15.6 mm on its 199.2.
pub const THICK: f32 = 15.6 / MM_W;

/// How big it stands on the shelf, as a share of its own size.
pub const SHELF_SCALE: f32 = 1.0;

/// The screen, in the picture's pixels: 16 by 9, where the port's art goes.
const SCREEN: (u32, u32, u32, u32) = (214, 39, 680, 382);

/// The outline, in the picture's pixels, traced round the picture 5 of its pixels inside its
/// soft edge, where the plastic is solid at the face's size too, and
/// within 3 of them of the trace, smooth enough that no dent turns a side's sample outward, as a side takes its colour from just inside it. Clockwise
/// from the middle of the left grip.
const OUTLINE_PX: &[(f32, f32)] = &[
    (6.5, 224.5),
    (0.5, 217.5),
    (6.5, 211.5),
    (14.5, 125.5),
    (27.5, 84.5),
    (43.5, 63.5),
    (39.5, 48.5),
    (69.5, 28.5),
    (99.5, 18.5),
    (182.5, 6.5),
    (206.5, 6.5),
    (214.5, 18.5),
    (576.5, 18.5),
    (598.5, 14.5),
    (894.5, 18.5),
    (904.5, 3.5),
    (1014.5, 19.5),
    (1051.5, 34.5),
    (1071.5, 49.5),
    (1066.5, 64.5),
    (1081.5, 87.5),
    (1091.5, 117.5),
    (1101.5, 213.5),
    (1107.5, 219.5),
    (1107.5, 243.5),
    (1101.5, 249.5),
    (1092.5, 338.5),
    (1075.5, 386.5),
    (1045.5, 415.5),
    (1001.5, 433.5),
    (926.5, 442.5),
    (920.5, 448.5),
    (192.5, 448.5),
    (186.5, 442.5),
    (100.5, 431.5),
    (72.5, 419.5),
    (48.5, 402.5),
    (34.5, 383.5),
    (16.5, 332.5),
    (7.5, 276.5),
];

/// The outline in drawing units, 240 across as every cart's drawing is, and the drawing's size,
/// the handheld's own proportions.
pub(crate) fn outline() -> (Vec<(f32, f32)>, (f32, f32)) {
    let h = 240.0 * MM_H / MM_W;
    let (kx, ky) = (240.0 / ART_W as f32, h / ART_H as f32);
    let points = OUTLINE_PX.iter().map(|&(x, y)| (x * kx, y * ky)).collect();
    (points, (240.0, h))
}

fn sx(x: u32) -> u32 {
    (x * POCKET_W + ART_W / 2) / ART_W
}

fn sy(y: u32) -> u32 {
    (y * POCKET_H + ART_H / 2) / ART_H
}

/// The screen, in the face's pixels: where the art goes.
pub(crate) fn label_rect() -> (u32, u32, u32, u32) {
    let (x, y, w, h) = SCREEN;
    (sx(x), sy(y), sx(x + w) - sx(x), sy(y + h) - sy(y))
}

/// The picture at the face's size.
fn art() -> &'static [u8] {
    static ART: OnceLock<Vec<u8>> = OnceLock::new();
    ART.get_or_init(|| {
        crate::art::decode_bytes(ART_PNG)
            .map(|(rgba, w, h)| crate::art::resample(&rgba, w, h, POCKET_W, POCKET_H))
            .unwrap_or_else(|| vec![0; (POCKET_W * POCKET_H * 4) as usize])
    })
}

/// The handheld's cover: the picture's, the screen counted in.
fn mask() -> &'static [u8] {
    static MASK: OnceLock<Vec<u8>> = OnceLock::new();
    MASK.get_or_init(|| {
        let (lx, ly, lw, lh) = label_rect();
        art()
            .chunks_exact(4)
            .enumerate()
            .map(|(i, px)| {
                let (x, y) = (i as u32 % POCKET_W, i as u32 / POCKET_W);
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
    DEPTH.get_or_init(|| depth_map(mask(), POCKET_W as usize, POCKET_H as usize))
}

fn detail() -> &'static Detail {
    static DETAIL: OnceLock<Detail> = OnceLock::new();
    DETAIL.get_or_init(|| Detail::blank(POCKET_W, POCKET_H))
}

/// How the face is laid out. A clear shell would show a board behind the screen.
pub(crate) fn spec() -> Spec {
    let label = label_rect();
    Spec {
        w: POCKET_W,
        h: POCKET_H,
        label,
        label_round: 0,
        mask: mask(),
        depth: depth(),
        detail: detail(),
        max_h: (label.3 - 2 * crate::cart::PAD) as f32,
        rim: 0,
        board: Board {
            x: (0.25, 0.75),
            top: 0.15,
            pins: (0.3, 0.7),
            contacts_from: 0.9,
            traces_from: 0.8,
        },
    }
}

/// The face: `label`, the art the screen shows, `label_rect()`'s size, with the picture laid
/// over it.
pub(crate) fn face(label: &[u8]) -> CartFace {
    let (lx, ly, lw, lh) = label_rect();
    let mut rgba = vec![0u8; (POCKET_W * POCKET_H * 4) as usize];
    for y in 0..lh {
        let from = (y * lw * 4) as usize;
        let to = (((ly + y) * POCKET_W + lx) * 4) as usize;
        rgba[to..to + (lw * 4) as usize].copy_from_slice(&label[from..from + (lw * 4) as usize]);
    }
    for (d, s) in rgba.chunks_exact_mut(4).zip(art().chunks_exact(4)) {
        let a = s[3] as u32;
        if a == 0 {
            continue;
        }
        // the picture over the art: the handheld opaque, the screen's shadow part of the way
        let under = d[3] as u32 * (255 - a) / 255;
        let out = a + under;
        for c in 0..3 {
            d[c] = ((s[c] as u32 * a + d[c] as u32 * under + out / 2) / out) as u8;
        }
        d[3] = out as u8;
    }
    CartFace {
        rgba,
        w: POCKET_W,
        h: POCKET_H,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_face_has_the_handhelds_own_proportions() {
        let real = MM_W / MM_H;
        let face = POCKET_W as f32 / POCKET_H as f32;
        assert!((face - real).abs() < 0.02, "{face} {real}");
        assert_eq!(art().len(), (POCKET_W * POCKET_H * 4) as usize);
    }

    #[test]
    fn the_screen_is_clear_and_sixteen_by_nine() {
        let at = |x: u32, y: u32| art()[((y * POCKET_W + x) * 4 + 3) as usize];
        let (lx, ly, lw, lh) = label_rect();
        assert!(at(lx + lw / 2, ly + lh / 2) < 64);
        assert_eq!(at(20, POCKET_H / 2), 255);
        let ratio = (SCREEN.2 as f32 / SCREEN.3 as f32) / (16.0 / 9.0);
        assert!((ratio - 1.0).abs() < 0.01, "{ratio}");
    }

    #[test]
    fn the_outline_spans_the_drawing() {
        let (points, (w, h)) = outline();
        assert_eq!(w, 240.0);
        assert!((h - 94.58).abs() < 0.05, "{h}");
        assert!(points.iter().all(|&(x, y)| x <= w + 0.01 && y <= h + 0.01));
    }
}
