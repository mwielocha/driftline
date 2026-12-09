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

/// A point defence turret from above, standing as a missile does in its
/// tube: the ring it turns on at the foot, the housing over it, and the
/// cluster of six barrels running up to the muzzle, clamped twice; its
/// mark as bands across the ring (in the mark's colour).
pub fn turret(mk: u8) -> Image {
    let mut c = Canvas::new(TUBE.0, TUBE.1);
    let (w, h) = (c.w as f32, c.h as f32);
    let cx = w / 2.0;
    // the ring, and the housing on it
    let (ry, rr) = (h - 22.0, 15.0);
    c.arc((cx, ry), rr, 0.0, std::f32::consts::TAU, GREEN);
    c.arc((cx, ry), rr - 5.0, 0.0, std::f32::consts::TAU, FAINT);
    let (hw, top) = (9.0, ry - 22.0);
    c.line((cx - hw, ry + 4.0), (cx - hw, top), GREEN);
    c.line((cx + hw, ry + 4.0), (cx + hw, top), GREEN);
    c.line((cx - hw, top), (cx + hw, top), GREEN);
    // the barrels: the cluster's outline (wider for more barrels), and
    // inside it the half seen from above: two for a Mk1's four, three for
    // a Mk2's six, four for a Mk3's eight
    let seen = 1 + mk.clamp(1, 4) as usize;
    let (bw, muzzle) = (3.0 + seen as f32 * 1.2, 8.0);
    c.line((cx - bw, top), (cx - bw, muzzle), GREEN);
    c.line((cx + bw, top), (cx + bw, muzzle), GREEN);
    for k in 0..seen {
        let x = -bw + 2.0 * bw * (k as f32 + 1.0) / (seen as f32 + 1.0);
        c.line((cx + x, top - 2.0), (cx + x, muzzle + 2.0), FAINT);
    }
    // the clamps, and the muzzle ring
    for y in [top - 14.0, muzzle + 26.0] {
        c.line((cx - bw - 2.0, y), (cx + bw + 2.0, y), GREEN);
    }
    c.line((cx - bw - 2.0, muzzle), (cx + bw + 2.0, muzzle), GREEN);
    c.line((cx - bw - 2.0, muzzle - 3.0), (cx + bw + 2.0, muzzle - 3.0), GREEN);
    // its mark
    let col = crate::modules::trim(crate::modules::Kind::Pds, mk).map(|v| (v * 255.0) as u8);
    for k in 0..mk.min(3) {
        let y = ry + 5.0 + k as f32 * 4.0;
        c.line((cx - 8.0, y), (cx + 8.0, y), [col[0], col[1], col[2], 255]);
    }
    c.image()
}

/// A railgun from above, muzzle up, as a missile stands in its tube: the
/// pedestal's ring at the foot, the housing and the breech over it, and
/// its one barrel running up, a rail barrel: more to it with each mark
/// (clamps along it; a Mk2's capacitor banks beside the breech and fins
/// on the barrel; a Mk3's augmenter rails down its sides); its mark as
/// bands across the housing.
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
    let mk = mk.clamp(1, 4);
    // the pedestal's ring, the housing on it and the breech behind
    let ry = h - 26.0;
    c.arc((cx, ry), 15.0, 0.0, std::f32::consts::TAU, FAINT);
    rect(&mut c, cx - 11.0, ry - 14.0, cx + 11.0, ry + 10.0, GREEN);
    rect(&mut c, cx - 8.0, ry + 10.0, cx + 8.0, h - 4.0, GREEN);
    // Mk2 on: the capacitor banks beside the breech
    if mk >= 2 {
        for s in [-1.0f32, 1.0] {
            rect(&mut c, cx + s * 12.0, ry + 2.0, cx + s * 17.0, h - 8.0, FAINT);
        }
    }
    // the barrel: a rail barrel out of the housing to the muzzle shroud,
    // the bore's slot down its middle
    let (top, bw) = (14.0, 5.0);
    c.line((cx - bw, ry - 14.0), (cx - bw, top), GREEN);
    c.line((cx + bw, ry - 14.0), (cx + bw, top), GREEN);
    c.line((cx, ry - 16.0), (cx, top + 2.0), FAINT);
    rect(&mut c, cx - bw - 2.0, 5.0, cx + bw + 2.0, top, GREEN);
    // its clamps: two, four, six
    let n = [2, 4, 6, 6][(mk - 1) as usize];
    for k in 0..n {
        let y = top + 6.0 + (ry - 22.0 - top) * k as f32 / (n - 1) as f32;
        c.line((cx - bw - 2.0, y), (cx + bw + 2.0, y), GREEN);
    }
    // Mk3: the augmenter rails down its sides
    if mk >= 3 {
        for s in [-1.0f32, 1.0] {
            c.line((cx + s * (bw + 4.0), ry - 16.0), (cx + s * (bw + 4.0), top + 4.0), FAINT);
        }
    }
    // its mark
    let col = crate::modules::trim(crate::modules::Kind::Railgun, mk).map(|v| (v * 255.0) as u8);
    for k in 0..mk.min(3) {
        let y = ry - 4.0 + k as f32 * 4.0;
        c.line((cx - 9.0, y), (cx - 4.0, y), [col[0], col[1], col[2], 255]);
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

/// the flight stick's gate and its knob, px on screen
pub const STICK_GATE: u32 = 120;
pub const STICK_KNOB: u32 = 36;

/// The flight stick's gate from above: the plate it stands in, the
/// rubber boot's rings, a cross for the stick's travel with ticks along
/// it, and the travel's limit.
pub fn stick_gate() -> Image {
    let n = STICK_GATE;
    let mut c = Canvas::new(n, n);
    let s = (n * 2) as f32;
    let m = s * 0.5;
    let tau = std::f32::consts::TAU;
    // the plate: a square with its corners cut, screws in the corners
    let k = s * 0.04;
    let e = s - k;
    let cut = s * 0.12;
    let plate = [(k + cut, k), (e - cut, k), (e, k + cut), (e, e - cut), (e - cut, e), (k + cut, e), (k, e - cut), (k, k + cut)];
    for i in 0..plate.len() {
        c.line(plate[i], plate[(i + 1) % plate.len()], FAINT);
    }
    for (x, y) in [(0.16, 0.16), (0.84, 0.16), (0.16, 0.84), (0.84, 0.84)] {
        c.arc((x * s, y * s), s * 0.025, 0.0, tau, FAINT);
    }
    // the travel's limit, and the boot's folds inside it
    c.arc((m, m), s * 0.4, 0.0, tau, GREEN);
    for r in [0.3, 0.22] {
        c.arc((m, m), s * r, 0.0, tau, FAINT);
    }
    // the cross, ticks along it
    for (a, b) in [((m, m - s * 0.4), (m, m + s * 0.4)), ((m - s * 0.4, m), (m + s * 0.4, m))] {
        c.line(a, b, FAINT);
    }
    for i in [-3.0f32, -2.0, -1.0, 1.0, 2.0, 3.0] {
        let d = i * s * 0.1;
        c.line((m + d, m - s * 0.015), (m + d, m + s * 0.015), FAINT);
        c.line((m - s * 0.015, m + d), (m + s * 0.015, m + d), FAINT);
    }
    // arrowheads at the ends of the cross: the way the ship goes
    for (dx, dy) in [(0.0f32, -1.0f32), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)] {
        let tip = (m + dx * s * 0.47, m + dy * s * 0.47);
        let back = |sx: f32| (tip.0 - dx * s * 0.04 + dy * sx * s * 0.03, tip.1 - dy * s * 0.04 + dx * sx * s * 0.03);
        c.line(tip, back(1.0), GREEN);
        c.line(tip, back(-1.0), GREEN);
    }
    c.image()
}

/// The stick's grip from above: the round top, a ring round it, the
/// trigger guard's curve and a thumb button.
pub fn stick_knob() -> Image {
    let n = STICK_KNOB;
    let mut c = Canvas::new(n, n);
    let s = (n * 2) as f32;
    let m = s * 0.5;
    let tau = std::f32::consts::TAU;
    c.arc((m, m), s * 0.44, 0.0, tau, GREEN);
    c.arc((m, m), s * 0.3, 0.0, tau, GREEN);
    c.arc((m, m - s * 0.12), s * 0.08, 0.0, tau, GREEN);
    c.arc((m, m), s * 0.38, 0.3, std::f32::consts::PI - 0.3, FAINT);
    c.image()
}

/// the thrust lever's slot and its handle, px on screen
pub const LEVER_W: u32 = 44;
pub const LEVER_H: u32 = STICK_GATE;
pub const HANDLE: (u32, u32) = (40, 16);

/// The thrust lever's quadrant from the side: the slot it runs in, ticks
/// along it, the detent in the middle, arrows for ahead and astern.
pub fn lever_gate() -> Image {
    let (w, h) = (LEVER_W, LEVER_H);
    let mut c = Canvas::new(w, h);
    let (sw, sh) = ((w * 2) as f32, (h * 2) as f32);
    let m = sw * 0.5;
    let k = sw * 0.08;
    // the plate
    for (a, b) in [((k, k), (sw - k, k)), ((sw - k, k), (sw - k, sh - k)), ((sw - k, sh - k), (k, sh - k)), ((k, sh - k), (k, k))] {
        c.line(a, b, FAINT);
    }
    // the slot, its travel 0.4 of the height either way
    let (top, bot) = (sh * 0.1, sh * 0.9);
    for x in [m - sw * 0.06, m + sw * 0.06] {
        c.line((x, top), (x, bot), GREEN);
    }
    c.line((m - sw * 0.06, top), (m + sw * 0.06, top), GREEN);
    c.line((m - sw * 0.06, bot), (m + sw * 0.06, bot), GREEN);
    // ticks, and the detent at the middle
    for i in -4..=4 {
        let y = sh * 0.5 + i as f32 * sh * 0.1;
        let l = if i == 0 { sw * 0.3 } else { sw * 0.16 };
        c.line((m - sw * 0.1 - l, y), (m - sw * 0.1, y), if i == 0 { GREEN } else { FAINT });
        c.line((m + sw * 0.1, y), (m + sw * 0.1 + l, y), if i == 0 { GREEN } else { FAINT });
    }
    // ahead at the top, astern at the foot
    let arrow = |c: &mut Canvas, y: f32, d: f32| {
        c.line((m, y), (m - sw * 0.1, y + d * sw * 0.1), GREEN);
        c.line((m, y), (m + sw * 0.1, y + d * sw * 0.1), GREEN);
    };
    arrow(&mut c, sh * 0.035, 1.0);
    arrow(&mut c, sh * 0.965, -1.0);
    c.image()
}

/// The thrust lever's handle from the side: a grip across the slot, its
/// ends rounded.
pub fn lever_handle() -> Image {
    let (w, h) = HANDLE;
    let mut c = Canvas::new(w, h);
    let (sw, sh) = ((w * 2) as f32, (h * 2) as f32);
    let r = sh * 0.4;
    let pi = std::f32::consts::PI;
    c.line((r + 2.0, sh * 0.1), (sw - r - 2.0, sh * 0.1), GREEN);
    c.line((r + 2.0, sh * 0.9), (sw - r - 2.0, sh * 0.9), GREEN);
    c.arc((r + 2.0, sh * 0.5), r, pi * 0.5, pi * 1.5, GREEN);
    c.arc((sw - r - 2.0, sh * 0.5), r, -pi * 0.5, pi * 0.5, GREEN);
    c.line((sw * 0.5, sh * 0.25), (sw * 0.5, sh * 0.75), GREEN);
    c.image()
}

/// the roll control's face and its yoke, px on screen; where the yoke's
/// hub sits on the face (a share of its height)
pub const ROLL_W: u32 = 100;
pub const ROLL_H: u32 = STICK_GATE;
pub const YOKE: (u32, u32) = (84, 44);
pub const YOKE_AT: f32 = 0.62;

/// The roll control's face: a scale on an arc over the yoke, a tick each
/// 15 degrees out to 60 either way, the upright bolder; curved arrows at
/// its ends for rolling left and right; a plate round it.
pub fn roll_gate() -> Image {
    let (w, h) = (ROLL_W, ROLL_H);
    let mut c = Canvas::new(w, h);
    let (sw, sh) = ((w * 2) as f32, (h * 2) as f32);
    let k = sw * 0.04;
    let cut = sw * 0.1;
    let plate = [(k + cut, k), (sw - k - cut, k), (sw - k, k + cut), (sw - k, sh - k - cut), (sw - k - cut, sh - k), (k + cut, sh - k), (k, sh - k - cut), (k, k + cut)];
    for i in 0..plate.len() {
        c.line(plate[i], plate[(i + 1) % plate.len()], FAINT);
    }
    // the scale: an arc round the yoke's hub, above it
    let (cx, cy) = (sw * 0.5, sh * YOKE_AT);
    let r = sw * 0.42;
    let up = -std::f32::consts::FRAC_PI_2;
    let deg = std::f32::consts::PI / 180.0;
    c.arc((cx, cy), r, up - 60.0 * deg, up + 60.0 * deg, GREEN);
    for i in -4i32..=4 {
        let a = up + i as f32 * 15.0 * deg;
        let (inner, col) = if i == 0 { (r * 0.78, GREEN) } else if i.abs() == 4 { (r * 0.84, GREEN) } else { (r * 0.9, FAINT) };
        c.line((cx + inner * a.cos(), cy + inner * a.sin()), (cx + r * a.cos(), cy + r * a.sin()), col);
    }
    // a pointer at the top, fixed: the yoke's upright against it
    c.line((cx, cy - r - sw * 0.02), (cx - sw * 0.03, cy - r - sw * 0.07), GREEN);
    c.line((cx, cy - r - sw * 0.02), (cx + sw * 0.03, cy - r - sw * 0.07), GREEN);
    c.line((cx - sw * 0.03, cy - r - sw * 0.07), (cx + sw * 0.03, cy - r - sw * 0.07), GREEN);
    // curved arrows past the scale's ends: roll left, roll right
    for s in [-1.0f32, 1.0] {
        let a0 = up + s * 66.0 * deg;
        let a1 = up + s * 84.0 * deg;
        let ra = r * 1.0;
        c.arc((cx, cy), ra, a0.min(a1), a0.max(a1), GREEN);
        let tip = (cx + ra * a1.cos(), cy + ra * a1.sin());
        // the head, pointing along the arc
        let along = (-(a1).sin() * s, a1.cos() * s);
        let out = (a1.cos(), a1.sin());
        let l = sw * 0.05;
        c.line(tip, (tip.0 - along.0 * l + out.0 * l * 0.6, tip.1 - along.1 * l + out.1 * l * 0.6), GREEN);
        c.line(tip, (tip.0 - along.0 * l - out.0 * l * 0.6, tip.1 - along.1 * l - out.1 * l * 0.6), GREEN);
    }
    c.image()
}

/// The yoke from behind, as a pilot holds it: a bar across with a grip
/// rising at each end, the hub in the middle on its column, an upright
/// mark on the hub to read the roll by.
pub fn roll_yoke() -> Image {
    let (w, h) = YOKE;
    let mut c = Canvas::new(w, h);
    let (sw, sh) = ((w * 2) as f32, (h * 2) as f32);
    let (cx, cy) = (sw * 0.5, sh * 0.5);
    let tau = std::f32::consts::TAU;
    // the bar across, two lines
    let (x0, x1) = (sw * 0.16, sw * 0.84);
    c.line((x0, cy - sh * 0.06), (x1, cy - sh * 0.06), GREEN);
    c.line((x0, cy + sh * 0.06), (x1, cy + sh * 0.06), GREEN);
    // the grips: rounded uprights at the ends, rising and falling past
    // the bar
    for x in [sw * 0.1, sw * 0.9] {
        let (gw, top, bot) = (sw * 0.06, sh * 0.12, sh * 0.88);
        c.line((x - gw, top + gw), (x - gw, bot - gw), GREEN);
        c.line((x + gw, top + gw), (x + gw, bot - gw), GREEN);
        c.arc((x, top + gw), gw, std::f32::consts::PI, tau, GREEN);
        c.arc((x, bot - gw), gw, 0.0, std::f32::consts::PI, GREEN);
        // the thumb switch on its top
        c.arc((x, top + gw * 2.2), gw * 0.45, 0.0, tau, FAINT);
    }
    // the hub, and the mark on it
    c.arc((cx, cy), sh * 0.2, 0.0, tau, GREEN);
    c.arc((cx, cy), sh * 0.1, 0.0, tau, FAINT);
    c.line((cx, cy - sh * 0.2), (cx, cy - sh * 0.42), GREEN);
    c.image()
}

/// A small ring: where the ship is turning, on the stick's gate.
pub fn turn_ring() -> Image {
    let n = 14;
    let mut c = Canvas::new(n, n);
    let s = (n * 2) as f32;
    c.arc((s * 0.5, s * 0.5), s * 0.4, 0.0, std::f32::consts::TAU, [255, 200, 90, 255]);
    c.line((s * 0.5, s * 0.2), (s * 0.5, s * 0.8), [255, 200, 90, 255]);
    c.line((s * 0.2, s * 0.5), (s * 0.8, s * 0.5), [255, 200, 90, 255]);
    c.image()
}
