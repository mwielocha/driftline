//! Wireframe pictures for the HUD's windows: lines drawn into an image,
//! in the windows' green, two pixels wide at twice the size shown.

use bevy::prelude::*;

pub const GREEN: [u8; 4] = [140, 255, 166, 255];
pub const FAINT: [u8; 4] = [70, 140, 90, 255];

/// An image being drawn in.
pub struct Canvas {
    pub w: u32,
    pub h: u32,
    px: Vec<u8>,
}

impl Canvas {
    /// `w` x `h` on screen (drawn at twice that)
    pub fn new(w: u32, h: u32) -> Canvas {
        Canvas { w: w * 2, h: h * 2, px: vec![0; (w * h * 16) as usize] }
    }

    fn plot(&mut self, x: i32, y: i32, c: [u8; 4]) {
        for dx in 0..2 {
            for dy in 0..2 {
                let (x, y) = (x + dx, y + dy);
                if x >= 0 && y >= 0 && (x as u32) < self.w && (y as u32) < self.h {
                    let i = ((y as u32 * self.w + x as u32) * 4) as usize;
                    self.px[i..i + 4].copy_from_slice(&c);
                }
            }
        }
    }

    /// a line, in the drawn image's pixels
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), c: [u8; 4]) {
        let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) as i32).max(1);
        for i in 0..=n {
            let t = i as f32 / n as f32;
            self.plot((a.0 + (b.0 - a.0) * t).round() as i32, (a.1 + (b.1 - a.1) * t).round() as i32, c);
        }
    }

    /// a circle's arc from `a0` to `a1` (rad; 0 is +x, y down)
    pub fn arc(&mut self, centre: (f32, f32), r: f32, a0: f32, a1: f32, c: [u8; 4]) {
        let n = 32;
        let at = |k: i32| {
            let a = a0 + (a1 - a0) * k as f32 / n as f32;
            (centre.0 + r * a.cos(), centre.1 + r * a.sin())
        };
        for k in 0..n {
            self.line(at(k), at(k + 1), c);
        }
    }

    /// the pixels, RGBA, row by row
    pub fn pixels(&self) -> &[u8] {
        &self.px
    }

    pub fn image(self) -> Image {
        use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
        Image::new(Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 }, TextureDimension::D2, self.px, TextureFormat::Rgba8UnormSrgb, bevy::asset::RenderAssetUsages::default())
    }
}

/// size of a missile tube's picture (and a turret's, beside them), px on
/// screen
pub const TUBE: (u32, u32) = (20, 61);

/// size of a point defence turret's picture, px on screen: side on, wide
pub const TURRET: (u32, u32) = (76, 46);

/// A point defence turret side on: the base plate bolted to the hull at
/// the foot, the housing tapering up from it with the bearing ring on top,
/// the ball it turns in, and the cluster of barrels out to the right, at
/// right angles (as it fires across the ship): their outline, the half
/// seen (two for a Mk1's four, three for a Mk2's six, four for a Mk3's
/// eight), clamped twice, the muzzle ring at their ends; its mark as bands
/// down the housing (in the mark's colour).
pub fn turret(mk: u8) -> Image {
    let mut c = Canvas::new(TURRET.0, TURRET.1);
    let (w, h) = (c.w as f32, c.h as f32);
    // the base plate, its bolts, and the housing over it
    let foot = h - 8.0;
    let (bx0, bx1) = (10.0, 70.0);
    c.line((bx0, foot), (bx1, foot), GREEN);
    c.line((bx0, foot), (bx0, foot - 4.0), GREEN);
    c.line((bx1, foot), (bx1, foot - 4.0), GREEN);
    for x in [16.0, 64.0] {
        c.line((x, foot - 2.0), (x, foot - 4.0), FAINT);
    }
    let top = foot - 30.0;
    c.line((bx0 + 6.0, foot - 4.0), (bx0 + 14.0, top), GREEN);
    c.line((bx1 - 6.0, foot - 4.0), (bx1 - 14.0, top), GREEN);
    c.line((bx0 + 14.0, top), (bx1 - 14.0, top), GREEN);
    // a panel in its face
    c.line((30.0, foot - 10.0), (50.0, foot - 10.0), FAINT);
    c.line((30.0, foot - 22.0), (50.0, foot - 22.0), FAINT);
    c.line((30.0, foot - 10.0), (30.0, foot - 22.0), FAINT);
    c.line((50.0, foot - 10.0), (50.0, foot - 22.0), FAINT);
    // the ball on its bearing ring
    let (cx, cy, r) = (40.0, top - 18.0, 20.0);
    c.arc((cx, cy), r, 0.0, std::f32::consts::TAU, GREEN);
    c.arc((cx, cy), r - 6.0, std::f32::consts::PI * 0.6, std::f32::consts::PI * 1.4, FAINT);
    c.line((cx - 16.0, top - 2.0), (cx + 16.0, top - 2.0), GREEN);
    // the barrels, out to the right
    let seen = 1 + mk.clamp(1, 4) as usize;
    let half = 3.0 + seen as f32 * 2.2;
    let (x0, x1) = (cx + r - 2.0, w - 8.0);
    c.line((x0, cy - half), (x1, cy - half), GREEN);
    c.line((x0, cy + half), (x1, cy + half), GREEN);
    for k in 0..seen {
        let y = cy - half + 2.0 * half * (k as f32 + 1.0) / (seen as f32 + 1.0);
        c.line((x0 + 2.0, y), (x1 - 2.0, y), FAINT);
    }
    // the clamps, and the muzzle ring
    for x in [x0 + 18.0, x1 - 26.0] {
        c.line((x, cy - half - 3.0), (x, cy + half + 3.0), GREEN);
    }
    c.line((x1, cy - half - 3.0), (x1, cy + half + 3.0), GREEN);
    c.line((x1 - 4.0, cy - half - 3.0), (x1 - 4.0, cy + half + 3.0), GREEN);
    // its mark
    let col = crate::modules::trim(crate::modules::Kind::Pds, mk).map(|v| (v * 255.0) as u8);
    for k in 0..mk.min(3) {
        let x = 56.0 + k as f32 * 5.0;
        c.line((x, foot - 8.0), (x - 2.0, foot - 24.0), [col[0], col[1], col[2], 255]);
    }
    c.image()
}

/// A railgun from above, muzzle up, as a missile stands in its tube: the
/// pedestal's ring at the foot, the cradle and the breech over it, the
/// barrel running up (its jacket, the fume extractor's bulge halfway, the
/// muzzle brake at the top); its mark as bands across the jacket.
pub fn railgun(mk: u8) -> Image {
    let mut c = Canvas::new(TUBE.0, TUBE.1);
    let (w, h) = (c.w as f32, c.h as f32);
    let cx = w / 2.0;
    let rect = |c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, col: [u8; 4]| {
        c.line((x0, y0), (x1, y0), col);
        c.line((x1, y0), (x1, y1), col);
        c.line((x1, y1), (x0, y1), col);
        c.line((x0, y1), (x0, y0), col);
    };
    // the pedestal's ring, the cradle on it and the breech behind
    let ry = h - 26.0;
    c.arc((cx, ry), 15.0, 0.0, std::f32::consts::TAU, FAINT);
    rect(&mut c, cx - 11.0, ry - 14.0, cx + 11.0, ry + 10.0, GREEN);
    rect(&mut c, cx - 8.0, ry + 10.0, cx + 8.0, h - 4.0, GREEN);
    // the barrels (one for a Mk1, two for a Mk2, three for a Mk3): each
    // a jacket out of the housing, then the tube, tapering, its fume
    // extractor, and its muzzle brake with slots
    let n = mk.clamp(1, 3) as usize;
    let gap = 9.0f32;
    let jt = ry - 34.0;
    let top = 18.0;
    for b in 0..n {
        let x = cx + (b as f32 - (n - 1) as f32 * 0.5) * gap;
        c.line((x - 3.5, ry - 14.0), (x - 3.5, jt), GREEN);
        c.line((x + 3.5, ry - 14.0), (x + 3.5, jt), GREEN);
        c.line((x - 2.5, jt), (x - 2.0, top), GREEN);
        c.line((x + 2.5, jt), (x + 2.0, top), GREEN);
        let fy = (jt + top) * 0.5 + 6.0;
        rect(&mut c, x - 3.5, fy - 6.0, x + 3.5, fy + 6.0, FAINT);
        rect(&mut c, x - 4.0, 6.0, x + 4.0, top, GREEN);
        c.line((x - 4.0, 12.0), (x + 4.0, 12.0), FAINT);
    }
    if n > 1 {
        let y = (jt + top) * 0.5 - 8.0;
        c.line((cx - gap * (n - 1) as f32 * 0.5 - 4.0, y), (cx + gap * (n - 1) as f32 * 0.5 + 4.0, y), FAINT);
    }
    // its mark
    let col = crate::modules::trim(crate::modules::Kind::Railgun, mk).map(|v| (v * 255.0) as u8);
    for k in 0..mk.min(3) {
        let y = ry - 20.0 - k as f32 * 4.0;
        c.line((cx - 5.0, y), (cx + 5.0, y), [col[0], col[1], col[2], 255]);
    }
    c.image()
}

/// size of a drone's picture, px on screen
pub const POD: (u32, u32) = (30, 30);

/// A drone, side on: the capsule (a cone over a rounded heat shield, a
/// little engine bell under it), its flat docking plate on top, its
/// thruster pods on its sides and its antennas out sideways.
pub fn pod() -> Image {
    let mut c = Canvas::new(POD.0, POD.1);
    let (w, h) = (c.w as f32, c.h as f32);
    let cx = w * 0.5;
    // the capsule: the cone, the shield, the bell
    let (base, top) = (h * 0.5, h * 0.3);
    let (rb, rt) = (w * 0.17, w * 0.05);
    c.line((cx - rb, base), (cx - rt, top), GREEN);
    c.line((cx + rb, base), (cx + rt, top), GREEN);
    c.line((cx - rt, top), (cx + rt, top), GREEN);
    c.arc((cx, base - rb * 0.6), rb * 1.17, 0.54, std::f32::consts::PI - 0.54, GREEN);
    c.line((cx - 3.0, base + rb * 0.58), (cx - 5.0, base + rb * 0.58 + 6.0), FAINT);
    c.line((cx + 3.0, base + rb * 0.58), (cx + 5.0, base + rb * 0.58 + 6.0), FAINT);
    // the flat top, its docking plate
    let plate = top - 3.0;
    c.line((cx - rt - 3.0, plate), (cx + rt + 3.0, plate), GREEN);
    c.line((cx - rt, top), (cx - rt, plate), FAINT);
    c.line((cx + rt, top), (cx + rt, plate), FAINT);
    // the thruster pods on its sides
    let pod_y = (top + base) * 0.5 + 4.0;
    for side in [-1.0f32, 1.0] {
        let x = cx + side * (rb * 0.75 + 4.0);
        c.line((x - 2.5, pod_y - 3.0), (x + 2.5, pod_y - 3.0), GREEN);
        c.line((x - 2.5, pod_y + 3.0), (x + 2.5, pod_y + 3.0), GREEN);
        c.line((x - 2.5, pod_y - 3.0), (x - 2.5, pod_y + 3.0), GREEN);
        c.line((x + 2.5, pod_y - 3.0), (x + 2.5, pod_y + 3.0), GREEN);
    }
    // the antennas straight out to the sides
    let ant_y = top + (base - top) * 0.35;
    c.line((cx - rb * 0.55, ant_y), (2.0, ant_y), FAINT);
    c.line((cx + rb * 0.55, ant_y), (w - 2.0, ant_y), FAINT);
    c.image()
}

pub const WARNING: (u32, u32) = (18, 16);

/// A warning sign: a triangle with a "!" in it, in white (tinted where it
/// is shown).
pub fn warning() -> Image {
    let mut c = Canvas::new(WARNING.0, WARNING.1);
    let (w, h) = (c.w as f32, c.h as f32);
    let white = [255, 255, 255, 255];
    let (top, left, right) = ((w * 0.5, 2.0), (2.0, h - 3.0), (w - 3.0, h - 3.0));
    // (twice over, a pixel in, for a bolder line)
    for d in [0.0f32, 1.5] {
        c.line((top.0, top.1 + d * 1.6), (left.0 + d, left.1 - d), white);
        c.line((top.0, top.1 + d * 1.6), (right.0 - d, right.1 - d), white);
        c.line((left.0 + d, left.1 - d), (right.0 - d, right.1 - d), white);
    }
    // the "!": a bar and a dot
    for dx in [-1.0f32, 0.0, 1.0] {
        c.line((w * 0.5 + dx, h * 0.34), (w * 0.5 + dx, h * 0.66), white);
    }
    for dx in [-1.0f32, 0.0, 1.0] {
        c.line((w * 0.5 + dx, h * 0.75), (w * 0.5 + dx, h * 0.8), white);
    }
    c.image()
}
