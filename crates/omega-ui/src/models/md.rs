//! The Mega Drive cart, as the Genesis's: drawn from a straight-on photo of one
//! (assets/md_cart.png, 412 by 264), its black plastic with the rolled sides, the slot cut in its
//! left side, and the recess its label sits in, clear in the picture but for the shadow along
//! its sides and foot, so the game's label fills it and the plastic stays the picture's own. The
//! label is drawn whole, to the recess's shape: none of its title or foot is cut off.
//!
//! The cart is 107 by 70 mm and 15 mm thick; its outline is the photo's, the top corners a little
//! round, the foot's rounder, and the slot on the left.

use std::sync::OnceLock;

use crate::cart::{Board, CartFace, Spec};
use crate::silhouette::{depth_map, Detail};

const ART_PNG: &[u8] = include_bytes!("../../assets/md_cart.png");

/// The picture's size, in its own pixels.
const ART_W: u32 = 412;
const ART_H: u32 = 264;

/// The face's size in pixels: about 2.75 to the millimetre, as the SNES carts are drawn, and an
/// even number across.
pub const MD_W: u32 = 296;
pub const MD_H: u32 = (MD_W * ART_H + ART_W / 2) / ART_W;

/// How thick the cart is, as a share of its width: 15 mm on its 107.
pub const THICK: f32 = 15.0 / 107.0;

/// How big the cart stands on the shelf, as a share of its own size.
pub const SHELF_SCALE: f32 = 1.0;

/// The recess the label sits in, in the picture's pixels: open at the top of the cart, down to
/// a little over its foot.
const WELL: (u32, u32, u32, u32) = (71, 1, 272, 239);

/// The cart's outline, in the picture's pixels, clockwise from the top left: its round corners,
/// and the slot in its left side. It runs a pixel or two inside the photo's soft edge, where the
/// plastic is solid, as a side takes its colour from just inside it.
const OUTLINE_PX: &[(f32, f32)] = &[
    (5.0, 0.0),
    (405.0, 0.0),
    (408.0, 2.0),
    (409.0, 7.0),
    (409.0, 252.0),
    (407.0, 257.0),
    (402.0, 260.0),
    (395.0, 262.0),
    (15.0, 262.0),
    (7.0, 259.0),
    (3.0, 255.0),
    (2.0, 250.0),
    (2.0, 164.0),
    (21.0, 164.0),
    (21.0, 144.0),
    (2.0, 144.0),
    (2.0, 7.0),
    (3.0, 3.0),
];

/// The outline in drawing units, 240 across as every cart's drawing is, and the drawing's size.
pub(crate) fn outline() -> (Vec<(f32, f32)>, (f32, f32)) {
    let k = 240.0 / ART_W as f32;
    let points = OUTLINE_PX.iter().map(|&(x, y)| (x * k, y * k)).collect();
    (points, (240.0, ART_H as f32 * k))
}

fn sx(x: u32) -> u32 {
    (x * MD_W + ART_W / 2) / ART_W
}

fn sy(y: u32) -> u32 {
    (y * MD_H + ART_H / 2) / ART_H
}

/// The recess, in the face's pixels: where a label goes.
pub(crate) fn label_rect() -> (u32, u32, u32, u32) {
    let (x, y, w, h) = WELL;
    (sx(x), sy(y), sx(x + w) - sx(x), sy(y + h) - sy(y))
}

/// The picture at the face's size.
fn art() -> &'static [u8] {
    static ART: OnceLock<Vec<u8>> = OnceLock::new();
    ART.get_or_init(|| {
        crate::art::decode_bytes(ART_PNG)
            .map(|(rgba, w, h)| crate::art::resample(&rgba, w, h, MD_W, MD_H))
            .unwrap_or_else(|| vec![0; (MD_W * MD_H * 4) as usize])
    })
}

/// The cart's cover: the picture's, the recess counted in, so the label is part of the cart.
fn mask() -> &'static [u8] {
    static MASK: OnceLock<Vec<u8>> = OnceLock::new();
    MASK.get_or_init(|| {
        let (lx, ly, lw, lh) = label_rect();
        art()
            .chunks_exact(4)
            .enumerate()
            .map(|(i, px)| {
                let (x, y) = (i as u32 % MD_W, i as u32 / MD_W);
                let well = x >= lx && x < lx + lw && y >= ly && y < ly + lh;
                if well {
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
    DEPTH.get_or_init(|| depth_map(mask(), MD_W as usize, MD_H as usize))
}

fn detail() -> &'static Detail {
    static DETAIL: OnceLock<Detail> = OnceLock::new();
    DETAIL.get_or_init(|| Detail::blank(MD_W, MD_H))
}

/// How the cart's face is laid out. A clear shell would show its board, across its foot.
pub(crate) fn spec() -> Spec {
    let label = label_rect();
    Spec {
        w: MD_W,
        h: MD_H,
        label,
        label_round: 0,
        mask: mask(),
        depth: depth(),
        detail: detail(),
        max_h: (label.3 - 2 * crate::cart::PAD) as f32,
        rim: 0,
        board: Board {
            x: (0.2, 0.8),
            top: 0.25,
            pins: (0.22, 0.78),
            contacts_from: 0.88,
            traces_from: 0.78,
        },
    }
}

/// The cart's face: `label`, the art the recess shows, `label_rect()`'s size, with the picture
/// laid over it.
pub(crate) fn face(label: &[u8]) -> CartFace {
    let (lx, ly, lw, lh) = label_rect();
    let mut rgba = vec![0u8; (MD_W * MD_H * 4) as usize];
    for y in 0..lh {
        let from = (y * lw * 4) as usize;
        let to = (((ly + y) * MD_W + lx) * 4) as usize;
        rgba[to..to + (lw * 4) as usize].copy_from_slice(&label[from..from + (lw * 4) as usize]);
    }
    for (d, s) in rgba.chunks_exact_mut(4).zip(art().chunks_exact(4)) {
        let a = s[3] as u32;
        if a == 0 {
            continue;
        }
        // the picture over the label: its plastic opaque, the recess's shadow part of the way
        let under = d[3] as u32 * (255 - a) / 255;
        let out = a + under;
        for c in 0..3 {
            d[c] = ((s[c] as u32 * a + d[c] as u32 * under + out / 2) / out) as u8;
        }
        d[3] = out as u8;
    }
    CartFace {
        rgba,
        w: MD_W,
        h: MD_H,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_decodes_at_the_face_size() {
        assert_eq!(art().len(), (MD_W * MD_H * 4) as usize);
        // the recess's middle shows what is under it, the plastic at the side does not
        let at = |x: u32, y: u32| art()[((y * MD_W + x) * 4 + 3) as usize];
        let (lx, ly, lw, lh) = label_rect();
        assert!(at(lx + lw / 2, ly + lh / 2) < 64);
        assert_eq!(at(MD_W - 8, MD_H / 2), 255);
    }

    #[test]
    fn the_recess_takes_the_middle_of_the_cart() {
        let (lx, ly, lw, lh) = label_rect();
        assert!(lx > MD_W / 6 && lx + lw <= MD_W * 5 / 6, "{lx} {lw}");
        assert!(ly < 4 && ly + lh > MD_H * 8 / 10, "{ly} {lh}");
    }

    #[test]
    fn the_outline_spans_the_drawing() {
        let (points, (w, h)) = outline();
        assert_eq!(w, 240.0);
        assert!((h - 153.8).abs() < 0.1, "{h}");
        assert!(points.iter().all(|&(x, y)| x <= w + 0.01 && y <= h + 0.01));
    }
}
