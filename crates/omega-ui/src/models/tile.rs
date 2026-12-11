//! A PICO-8 cart's: an app's icon tile as the 3DS HOME Menu shows it, drawn here rather than
//! from a picture. A rounded square of light plastic, lighter at the top than at its foot with a
//! grey rim round its edge, and the game's square picture set in a rounded well in its middle,
//! a shadow round the well's edge.
//!
//! A tile has no size of its own; it stands about as big as the DS card, and as thick as a
//! chunky button, so it shows an edge as it turns.

use std::sync::OnceLock;

use crate::cart::{Board, CartFace, Spec};
use crate::silhouette::{depth_map, Detail};

/// The face's size in pixels: square.
pub const TILE_W: u32 = 252;
pub const TILE_H: u32 = TILE_W;

/// How thick the tile is, as a share of its width.
pub const THICK: f32 = 0.1;

/// How big the tile stands on the shelf, as a share of its own size.
pub const SHELF_SCALE: f32 = 1.0;

/// How round the tile's corners are, in the face's pixels.
const RADIUS: f32 = 40.0;

/// How wide the plastic round the well is, in the face's pixels.
const FRAME: u32 = 22;

/// How round the well's corners are, in the face's pixels.
const WELL_RADIUS: f32 = 22.0;

/// How far in from the tile's edge its grey rim reaches, and the shadow from the well's.
const RIM_PX: f32 = 2.5;
const WELL_SHADOW_PX: f32 = 4.0;

/// The plastic at the tile's top and at its foot, its rim, and the well's shadow.
const TOP: [f32; 3] = [252.0, 252.0, 252.0];
const FOOT: [f32; 3] = [212.0, 214.0, 220.0];
const RIM: [f32; 3] = [150.0, 152.0, 160.0];
const SHADOW: [f32; 3] = [140.0, 142.0, 150.0];

/// How many cuts each round corner of the outline is drawn in.
const CORNER_CUTS: usize = 6;

/// How far inside the rounded box `x0, y0` to `x1, y1` with corners `r` round the point `px, py`
/// is: less than nothing inside it, more than nothing outside.
fn round_box_distance(px: f32, py: f32, (x0, y0, x1, y1): (f32, f32, f32, f32), r: f32) -> f32 {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (hx, hy) = ((x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
    let (qx, qy) = ((px - cx).abs() - hx, (py - cy).abs() - hy);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// How much of the pixel `x, y` a rounded box covers, 0 to 1.
fn coverage(x: u32, y: u32, rect: (f32, f32, f32, f32), r: f32) -> f32 {
    (0.5 - round_box_distance(x as f32 + 0.5, y as f32 + 0.5, rect, r)).clamp(0.0, 1.0)
}

fn tile_rect() -> (f32, f32, f32, f32) {
    (0.0, 0.0, TILE_W as f32, TILE_H as f32)
}

fn well_rect() -> (f32, f32, f32, f32) {
    let (x, y, w, h) = label_rect();
    (x as f32, y as f32, (x + w) as f32, (y + h) as f32)
}

/// The outline in drawing units, 240 across as every cart's drawing is, clockwise from the top
/// left: a square with its four corners round, and the drawing's size.
pub(crate) fn outline() -> (Vec<(f32, f32)>, (f32, f32)) {
    let k = 240.0 / TILE_W as f32;
    let (w, r) = (240.0, RADIUS * k);
    let corners = [
        ((w - r, r), -90.0f32),
        ((w - r, w - r), 0.0),
        ((r, w - r), 90.0),
        ((r, r), 180.0),
    ];
    let mut points = Vec::with_capacity(4 * (CORNER_CUTS + 1));
    for ((cx, cy), from) in corners {
        for i in 0..=CORNER_CUTS {
            let a = (from + 90.0 * i as f32 / CORNER_CUTS as f32).to_radians();
            points.push((cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    (points, (w, w))
}

/// The well, in the face's pixels: where the game's picture goes, square.
pub(crate) fn label_rect() -> (u32, u32, u32, u32) {
    (FRAME, FRAME, TILE_W - 2 * FRAME, TILE_H - 2 * FRAME)
}

/// The tile's cover.
fn mask() -> &'static [u8] {
    static MASK: OnceLock<Vec<u8>> = OnceLock::new();
    MASK.get_or_init(|| {
        (0..TILE_W * TILE_H)
            .map(|i| {
                let c = coverage(i % TILE_W, i / TILE_W, tile_rect(), RADIUS);
                (c * 255.0).round() as u8
            })
            .collect()
    })
}

fn depth() -> &'static [u8] {
    static DEPTH: OnceLock<Vec<u8>> = OnceLock::new();
    DEPTH.get_or_init(|| depth_map(mask(), TILE_W as usize, TILE_H as usize))
}

fn detail() -> &'static Detail {
    static DETAIL: OnceLock<Detail> = OnceLock::new();
    DETAIL.get_or_init(|| Detail::blank(TILE_W, TILE_H))
}

/// How the tile is laid out. A clear one would show a board low in it.
pub(crate) fn spec() -> Spec {
    let label = label_rect();
    Spec {
        w: TILE_W,
        h: TILE_H,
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

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t)
}

/// The plastic at `x, y`: lighter at the top, its rim grey, darker towards the well's edge.
fn plastic(x: u32, y: u32) -> [f32; 3] {
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let mut c = mix(TOP, FOOT, py / TILE_H as f32);
    let in_from_edge = -round_box_distance(px, py, tile_rect(), RADIUS);
    if in_from_edge < RIM_PX {
        c = mix(c, RIM, (1.0 - in_from_edge / RIM_PX).clamp(0.0, 1.0));
    }
    let out_from_well = round_box_distance(px, py, well_rect(), WELL_RADIUS);
    if out_from_well < WELL_SHADOW_PX {
        let t = (1.0 - out_from_well / WELL_SHADOW_PX).clamp(0.0, 1.0);
        c = mix(c, SHADOW, t * t);
    }
    c
}

/// The face: `label`, the game's picture, `label_rect()`'s size, in the tile's rounded well.
pub(crate) fn face(label: &[u8]) -> CartFace {
    let (lx, ly, lw, lh) = label_rect();
    let mut rgba = vec![0u8; (TILE_W * TILE_H * 4) as usize];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i as u32 % TILE_W, i as u32 / TILE_W);
        let cover = mask()[i];
        if cover == 0 {
            continue;
        }
        let mut c = plastic(x, y);
        let well = coverage(x, y, well_rect(), WELL_RADIUS);
        if well > 0.0 && x >= lx && x < lx + lw && y >= ly && y < ly + lh {
            let at = (((y - ly) * lw + (x - lx)) * 4) as usize;
            let a = well * label[at + 3] as f32 / 255.0;
            c = mix(c, [0, 1, 2].map(|k| label[at + k] as f32), a);
        }
        px[0] = c[0].round() as u8;
        px[1] = c[1].round() as u8;
        px[2] = c[2].round() as u8;
        px[3] = cover;
    }
    CartFace {
        rgba,
        w: TILE_W,
        h: TILE_H,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_game_shows_square_in_the_middle_of_the_tile() {
        let (lx, ly, lw, lh) = label_rect();
        assert_eq!(lw, lh);
        assert_eq!(lx + lw / 2, TILE_W / 2);
        assert_eq!(ly + lh / 2, TILE_H / 2);
    }

    #[test]
    fn the_corners_are_clear_and_the_plastic_solid() {
        let at = |x: u32, y: u32| mask()[(y * TILE_W + x) as usize];
        assert_eq!(at(0, 0), 0);
        assert_eq!(at(TILE_W - 1, TILE_H - 1), 0);
        assert_eq!(at(4, TILE_H / 2), 255);
        assert_eq!(at(TILE_W / 2, 3), 255);
    }

    #[test]
    fn the_label_fills_the_well_and_the_plastic_stays_its_own() {
        let (_, _, lw, lh) = label_rect();
        let red: Vec<u8> = [255, 0, 0, 255].repeat((lw * lh) as usize);
        let face = face(&red);
        let at = |x: u32, y: u32| &face.rgba[((y * TILE_W + x) * 4) as usize..][..4];
        assert_eq!(at(TILE_W / 2, TILE_H / 2), &[255, 0, 0, 255]);
        let side = at(FRAME / 2, TILE_H / 2);
        assert!(
            side[0] == side[1] || side[1].abs_diff(side[0]) < 12,
            "{side:?}"
        );
        assert_eq!(side[3], 255);
    }

    #[test]
    fn the_outline_spans_the_drawing() {
        let (points, (w, h)) = outline();
        assert_eq!((w, h), (240.0, 240.0));
        assert_eq!(points.len(), 4 * (CORNER_CUTS + 1));
        assert!(points
            .iter()
            .all(|&(x, y)| (-0.01..=w + 0.01).contains(&x) && (-0.01..=h + 0.01).contains(&y)));
    }
}
