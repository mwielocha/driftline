//! Space stations in the style of the ISS, assembled procedurally from a
//! seed, so each station is a little different.
//!
//! A central node sits under a long lattice truss carrying solar array
//! wings and radiators. Pressurised modules grow from the node in a tree:
//! each module may end in another node, whose ports grow more modules,
//! docking ports (with latches), a cupola (glass viewports), an antenna or
//! a closed hatch, or a storage rack of cargo containers. Modules get windows, ridges, antennas and sometimes
//! their own small solar wings. Every part claims a box of space, and a part
//! that would hit another is left out, so nothing overlaps.
//!
//! How big and busy a station is follows its planet's population (`size`,
//! 0 to 1): the number of modules, the truss length, the solar wings, the
//! storage racks and the docking ports a station must have.
//!
//! The station's +Y is "out" (away from its planet); the main docking port
//! is there. Every docking port is listed (`DockPort`)
//! with room in front of it for a ship. The solar arrays turn to face the
//! star.

use crate::rng::Rng;
use crate::ship_model::lathe;
use crate::textures;
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// the fewest docking ports a station has
pub const MIN_PORTS: usize = 3;

/// The station's root entity.
#[derive(Component)]
pub struct StationRoot;

/// A solar wing that turns about `axis` (in its own frame) to face the star.
/// Its panels face its local +Z before turning.
#[derive(Component)]
pub struct SolarWing {
    pub base: Quat,
    pub axis: Vec3,
}

/// A light that flashes: on for `duty` of each `period` seconds.
#[derive(Component)]
pub struct Blink {
    pub period: f32,
    pub phase: f32,
    pub duty: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mat {
    White,
    Beige,
    Metal,
    Dark,
    Gold,
    Radiator,
    Glass,
    LitGlass,
    /// the small windows in rows along the modules, lit cool white
    Window,
    /// a docking port's doors, its seal, and its hazard paint
    Door,
    Rubber,
    /// a docking port's hatch, its face painted
    Hatch,
    Hazard,
    /// a cargo container, in one of the CONTAINER colours
    Container(u8),
}

pub const CONTAINER: [[f32; 3]; 7] = [
    [0.85, 0.40, 0.12],
    [0.14, 0.30, 0.58],
    [0.60, 0.13, 0.10],
    [0.20, 0.44, 0.24],
    [0.86, 0.68, 0.14],
    [0.55, 0.56, 0.58],
    [0.88, 0.88, 0.86],
];

/// A docking port, in the station's frame: the centre of its face, and the
/// way it faces. A docked ship's nose touches the face.
#[derive(Clone, Copy, Debug)]
pub struct DockPort {
    pub pos: Vec3,
    pub dir: Vec3,
}

/// A docking port's moving parts, spawned apart from the station's
/// meshes: where the port sits (its base, facing `dir`), its size, and
/// which port it is.
#[derive(Clone, Copy, Debug)]
pub struct GearSpec {
    pub at: Vec3,
    pub dir: Vec3,
    pub scale: f32,
    pub port: usize,
}

/// A docking port's gear: its clamps and floodlights (station.rs in the
/// game swings the clamps shut on a docked ship and lights the lamps as
/// the player comes near).
#[derive(Component)]
pub struct PortGear {
    pub port: usize,
    pub scale: f32,
}

/// A clamp: an arm in two, hinged at the port's rim and jointed in the
/// middle, ending in a point; `s` how far it has closed (0 wide open, 1
/// as far in as it goes: `clamp_pose`). Its pivot's rotation is `base`
/// then the shoulder's swing about its own Y; the elbow's, its bend.
#[derive(Component)]
pub struct Clamp {
    pub base: Quat,
    pub s: f32,
    pub elbow: Entity,
    /// the wrist the attachment turns on, to lie flat on the hull
    pub wrist: Entity,
}

/// a clamp's wrist, along its lower arm (`CLAMP_WRIST` from the elbow):
/// the attachment turns about its Y to lie flat on the hull
#[derive(Component)]
pub struct ClampWrist;
pub const CLAMP_WRIST: f32 = CLAMP_LOWER - 0.27;

/// a clamp's elbow joint
#[derive(Component)]
pub struct ClampElbow;

/// a clamp's two segments, m long; its hinge's distance out from the
/// port's axis (times the port's scale), and how far along it
pub const CLAMP_UPPER: f32 = 1.6;
pub const CLAMP_LOWER: f32 = 1.5;
pub const CLAMP_HINGE_R: f32 = 1.22;
pub const CLAMP_HINGE_Z: f32 = 1.2;
/// a clamp swung wide open, rad
pub const CLAMP_OPEN: f32 = 0.7;

/// A clamp `s` of the way closed: its shoulder's swing (out from the
/// axis positive) and its elbow's bend (in negative), rad.
pub fn clamp_pose(s: f32) -> (f32, f32) {
    (CLAMP_OPEN - 1.3 * s, -1.0 * s)
}

/// a port's lamp's glow, turned to the camera (station.rs in the game)
#[derive(Component)]
pub struct LampGlow;

/// A port's floodlight: a spot light by its rim, aimed out along its axis
/// and a little in (hidden until a ship comes near).
#[derive(Component)]
pub struct PortLamp;

/// a clear corridor in front of each docking port, for a ship to come in
/// along and sit in while docked, m
pub const SHIP_ROOM: f32 = 60.0;
pub const CORRIDOR_R: f32 = 4.4;

/// A solar wing's collision box, turning with the wing.
#[derive(Clone, Copy, Debug)]
pub struct WingShape {
    pub pos: Vec3,
    pub base: Quat,
    pub axis: Vec3,
    pub centre: Vec3,
    pub half: Vec3,
}

/// What a ship can bump into: boxes in the station's frame (the parts,
/// not the empty room reserved round them), the solar wings, and a sphere
/// round it all.
#[derive(Clone, Default, Debug)]
pub struct StationShape {
    pub radius: f32,
    pub boxes: Vec<(Vec3, Vec3)>,
    pub wings: Vec<WingShape>,
    /// where its owner's tag is sprayed: on a module's bare hull, out in
    /// the open (the patch's +Y out of the hull, its Z along it)
    pub tag: Option<Transform>,
}

/// a faction's tag on a station, m across
pub const TAG: f32 = 1.7;

/// How a solar wing is turned, with the star in direction `sun` (station
/// frame): its blankets face the star across its axis.
pub fn wing_rotation(base: Quat, axis: Vec3, sun: Vec3) -> Option<Quat> {
    let s = base.inverse() * sun;
    let across = s - axis * s.dot(axis);
    if across.length_squared() < 1e-6 {
        return None;
    }
    let mut across = across.normalize();
    // the blankets work from both sides: turn the shorter way
    if across.z < 0.0 {
        across = -across;
    }
    Some(base * Quat::from_rotation_arc(Vec3::Z, across))
}

/// a sphere at `p` of radius `r` against a box: the way out and how deep
pub fn sphere_box(p: Vec3, r: f32, min: Vec3, max: Vec3) -> Option<(Vec3, f32)> {
    let closest = p.clamp(min, max);
    let d = p - closest;
    let dist = d.length();
    if dist > r {
        return None;
    }
    if dist > 1e-4 {
        return Some((d / dist, r - dist));
    }
    // the centre is inside: out through the nearest face
    let to_min = p - min;
    let to_max = max - p;
    let faces = [
        (to_min.x, Vec3::NEG_X),
        (to_max.x, Vec3::X),
        (to_min.y, Vec3::NEG_Y),
        (to_max.y, Vec3::Y),
        (to_min.z, Vec3::NEG_Z),
        (to_max.z, Vec3::Z),
    ];
    let (depth, n) = faces.into_iter().min_by(|a, b| a.0.partial_cmp(&b.0).unwrap()).unwrap();
    Some((n, depth + r))
}

impl StationShape {
    /// A sphere at `p` (station frame) of radius `r` against the station,
    /// with the star in direction `sun`: the way out and how deep it is in.
    pub fn contact(&self, p: Vec3, r: f32, sun: Vec3) -> Option<(Vec3, f32)> {
        if p.length() > self.radius + r {
            return None;
        }
        let mut deepest: Option<(Vec3, f32)> = None;
        let mut take = |hit: Option<(Vec3, f32)>| {
            if let Some(h) = hit {
                if deepest.is_none_or(|d| h.1 > d.1) {
                    deepest = Some(h);
                }
            }
        };
        for &(min, max) in &self.boxes {
            take(sphere_box(p, r, min, max));
        }
        for w in &self.wings {
            let rot = wing_rotation(w.base, w.axis, sun).unwrap_or(w.base);
            let local = rot.inverse() * (p - w.pos);
            take(sphere_box(local, r, w.centre - w.half, w.centre + w.half).map(|(n, d)| (rot * n, d)));
        }
        deepest
    }
}

pub const AXES: [Vec3; 6] = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];

/// module radius
pub const MOD_R: f32 = 2.1;
/// node radius and length
pub const NODE_R: f32 = 2.3;
pub const NODE_L: f32 = 4.8;
/// how far below the core node the truss runs
pub const TRUSS_Y: f32 = 9.0;
/// half the truss cross-section (height, depth)
pub const TRUSS_HY: f32 = 1.6;
pub const TRUSS_HZ: f32 = 2.2;
/// truss solar wings: how far the blankets reach from the truss, their width
pub const WING_REACH: f32 = 32.0;
pub const BLANKET_W: f32 = 4.6;
/// size of a solar cell tile in metres (the texture holds 4 x 4 cells)
pub const CELL_TILE: f32 = 2.4;

#[derive(Clone, Copy)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn new(a: Vec3, b: Vec3) -> Self {
        Aabb {
            min: a.min(b),
            max: a.max(b),
        }
    }
    pub fn hits(&self, o: &Aabb) -> bool {
        self.min.cmplt(o.max).all() && o.min.cmplt(self.max).all()
    }
}

/// the box around a cylinder from `at` along axis `dir`, slightly shrunk at
/// its base so it may touch what it is attached to
pub fn cyl_box(at: Vec3, dir: Vec3, len: f32, r: f32) -> Aabb {
    let a = at + dir * 0.3;
    let b = at + dir * len;
    let side = Vec3::ONE - dir.abs();
    Aabb::new(a - side * r, b + side * r)
}

pub fn perp(dir: Vec3) -> impl Iterator<Item = Vec3> {
    AXES.into_iter().filter(move |a| a.dot(dir).abs() < 0.5)
}

pub fn empty_mesh() -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, Vec::<[f32; 3]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, Vec::<[f32; 3]>::new())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, Vec::<[f32; 2]>::new())
        .with_inserted_indices(Indices::U32(Vec::new()))
}

/// a box from `a` to `b` (a beam), `t` thick
pub fn beam(a: Vec3, b: Vec3, t: f32) -> (Mesh, Transform) {
    let d = b - a;
    (
        Mesh::from(Cuboid::new(t, d.length(), t)),
        Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize())),
    )
}

/// a thin solar blanket, `w` x `l` in its XY plane, its cells tiled at
/// their real size
pub fn blanket(w: f32, l: f32) -> Mesh {
    let mut m = Mesh::from(Cuboid::new(w, l, 0.06));
    if let Some(VertexAttributeValues::Float32x2(uv)) = m.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        for t in uv.iter_mut() {
            t[0] *= w / CELL_TILE;
            t[1] *= l / CELL_TILE;
        }
    }
    m
}

pub struct Wing {
    pub pos: Vec3,
    pub base: Quat,
    pub axis: Vec3,
    pub panels: Mesh,
    pub frame: Mesh,
}

pub struct LightSpec {
    pub pos: Vec3,
    pub color: [f32; 3],
    pub size: f32,
    pub blink: Option<Blink>,
}

/// A module's hull, for a faction's tag: where it is, and what is on its
/// skin already (angles round it, and how far along, of windows,
/// antennas, wings; a panel strip runs its length)
pub struct Hull {
    pub at: Vec3,
    pub dir: Vec3,
    pub len: f32,
    pub taken: Vec<(f32, f32)>,
    pub strip: Option<f32>,
    /// the angles round it of its rows of small windows
    pub rows: Vec<f32>,
}

pub struct Builder {
    pub rng: Rng,
    pub hulls: Vec<Hull>,
    pub parts: HashMap<Mat, Mesh>,
    /// (tests: each part as added, to find parts that overlap)
    #[cfg(test)]
    pub pieces: Vec<(Mat, Mesh)>,
    pub claimed: Vec<Aabb>,
    /// the parts themselves, for collisions
    pub solids: Vec<Aabb>,
    pub wing_shapes: Vec<WingShape>,
    pub wings: Vec<Wing>,
    pub lights: Vec<LightSpec>,
    pub modules: u32,
    pub max_modules: u32,
    /// share of modules in the beige finish
    pub beige: f64,
    /// 0 (a small outpost) to 1 (a big city in orbit)
    pub size: f32,
    pub ports: Vec<DockPort>,
    pub gear: Vec<GearSpec>,
    pub min_ports: usize,
    /// the truss's half length
    pub truss_half: f32,
    pub racks: u32,
    pub min_racks: u32,
    /// free ports not used yet: (where, facing); closed with hatches at the end
    pub spare: Vec<(Vec3, Vec3)>,
}

impl Builder {
    pub fn f(&mut self, lo: f32, hi: f32) -> f32 {
        self.rng.range(lo as f64, hi as f64) as f32
    }
    pub fn chance(&mut self, p: f64) -> bool {
        self.rng.f64() < p
    }

    pub fn add(&mut self, m: Mat, mesh: Mesh, t: Transform) {
        let mesh = mesh.transformed_by(t);
        #[cfg(test)]
        self.pieces.push((m, mesh.clone()));
        let _ = self.parts.entry(m).or_insert_with(empty_mesh).merge(&mesh);
    }
    pub fn add_beam(&mut self, m: Mat, a: Vec3, b: Vec3, t: f32) {
        let (mesh, tr) = beam(a, b, t);
        self.add(m, mesh, tr);
    }

    /// claim `b` for a part, whether free or not
    pub fn claim_always(&mut self, b: Aabb) {
        self.claimed.push(b);
        self.solids.push(b);
    }

    pub fn fits(&self, b: &Aabb) -> bool {
        !self.claimed.iter().any(|c| c.hits(b))
    }
    /// claim `b` if it is free
    /// claim `b` for a part (solid) if it is free
    pub fn claim(&mut self, b: Aabb) -> bool {
        if self.fits(&b) {
            self.claimed.push(b);
            self.solids.push(b);
            true
        } else {
            false
        }
    }

    pub fn light(&mut self, pos: Vec3, color: [f32; 3], size: f32, blink: Option<Blink>) {
        self.lights.push(LightSpec { pos, color, size, blink });
    }

    // ---- the truss ----

    pub fn truss(&mut self) {
        let half = (30.0 + 42.0 * self.size + self.f(0.0, 8.0)).round();
        self.truss_half = half;
        let y = -TRUSS_Y;
        self.claim_always(Aabb::new(
            Vec3::new(-half, y - TRUSS_HY, -TRUSS_HZ),
            Vec3::new(half, y + TRUSS_HY, TRUSS_HZ),
        ));
        // four longerons, and frames and diagonals every 5 m
        for (sy, sz) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            let o = Vec3::new(0.0, y + sy * TRUSS_HY, sz * TRUSS_HZ);
            self.add_beam(Mat::Metal, o - Vec3::X * half, o + Vec3::X * half, 0.32);
        }
        let n = (half * 2.0 / 5.0).round() as i32;
        let step = half * 2.0 / n as f32;
        let corner = |x: f32, sy: f32, sz: f32| Vec3::new(x, y + sy * TRUSS_HY, sz * TRUSS_HZ);
        for i in 0..=n {
            let x = -half + i as f32 * step;
            let c = [corner(x, -1.0, -1.0), corner(x, -1.0, 1.0), corner(x, 1.0, 1.0), corner(x, 1.0, -1.0)];
            for k in 0..4 {
                self.add_beam(Mat::Metal, c[k], c[(k + 1) % 4], 0.22);
            }
            if i < n {
                let x2 = x + step;
                // a diagonal across each face, zigzagging along the truss
                let faces = [((1.0, -1.0), (1.0, 1.0)), ((-1.0, -1.0), (-1.0, 1.0)), ((-1.0, 1.0), (1.0, 1.0)), ((-1.0, -1.0), (1.0, -1.0))];
                for (e0, e1) in faces {
                    let (e0, e1) = if i % 2 == 0 { (e0, e1) } else { (e1, e0) };
                    self.add_beam(Mat::Metal, corner(x, e0.0, e0.1), corner(x2, e1.0, e1.1), 0.16);
                }
            }
        }
        // the centre segment (clear of the longerons through it: their
        // faces flush with its own flickered), and the strut up to the
        // core node
        self.add(
            Mat::White,
            Mesh::from(Cuboid::new(7.0, (TRUSS_HY + 0.3) * 2.0, (TRUSS_HZ + 0.3) * 2.0)),
            Transform::from_xyz(0.0, y, 0.0),
        );
        self.add_beam(Mat::Metal, Vec3::new(0.0, y + TRUSS_HY, 0.0), Vec3::new(0.0, -NODE_R + 0.2, 0.0), 1.3);
        self.claim_always(Aabb::new(Vec3::new(-0.8, y, -0.8), Vec3::new(0.8, -NODE_R, 0.8)));

        // navigation lights at the ends: red to port (-X), green to starboard
        self.light(Vec3::new(-half - 0.4, y, 0.0), [1.8, 0.1, 0.06], 0.35, Some(Blink { period: 1.6, phase: 0.0, duty: 0.15 }));
        self.light(Vec3::new(half + 0.4, y, 0.0), [0.1, 1.8, 0.2], 0.35, Some(Blink { period: 1.6, phase: 0.0, duty: 0.15 }));

        // solar wings near the ends, one or two a side
        let per_side = (1.0 + self.size * 2.4 + self.f(0.0, 0.6)).floor().min(((half - 1.0) / 14.0).floor()) as i32;
        for s in [-1.0f32, 1.0] {
            for k in 0..per_side {
                let x = s * (half - 7.0 - 14.0 * k as f32);
                self.truss_wing(Vec3::new(x, y, 0.0));
            }
        }
        // radiators hanging under the truss, either side of the centre
        let rx = self.f(9.0, 12.0);
        let panels = self.rng.int(2, 4);
        let pairs = 1 + (self.size * 2.5) as i32;
        for k in 0..pairs {
            for s in [-1.0f32, 1.0] {
                self.radiator(Vec3::new(s * (rx + 6.0 * k as f32), y - TRUSS_HY, 0.0), panels as usize);
            }
        }
        // a few antennas on the truss
        for _ in 0..self.rng.int(1, 3) {
            let x = self.f(-half + 3.0, half - 3.0);
            let up = if self.chance(0.5) { Vec3::Z } else { Vec3::NEG_Z };
            let at = Vec3::new(x, y, up.z * TRUSS_HZ);
            self.antenna(at, up);
        }
    }

    /// A pair of long blankets either side of a mast, turning about the
    /// truss (X).
    pub fn truss_wing(&mut self, pos: Vec3) {
        self.claimed.push(Aabb::new(
            pos - Vec3::new(BLANKET_W + 1.0, WING_REACH + 1.0, WING_REACH + 1.0),
            pos + Vec3::new(BLANKET_W + 1.0, WING_REACH + 1.0, WING_REACH + 1.0),
        ));
        let mut panels = empty_mesh();
        let mut frame = empty_mesh();
        let len = WING_REACH - 2.4;
        for s in [-1.0f32, 1.0] {
            let mid = s * (2.4 + len * 0.5);
            for x in [-(BLANKET_W * 0.5 + 0.25), BLANKET_W * 0.5 + 0.25] {
                let _ = panels.merge(&blanket(BLANKET_W, len).translated_by(Vec3::new(x, mid, 0.0)));
                // a box at the blanket's tip, and one at its root
                for yy in [s * 2.2, s * (WING_REACH + 0.2)] {
                    let _ = frame.merge(&Mesh::from(Cuboid::new(BLANKET_W, 0.4, 0.5)).translated_by(Vec3::new(x, yy, 0.0)));
                }
            }
            let (m, t) = beam(Vec3::ZERO, Vec3::new(0.0, s * (WING_REACH + 0.2), 0.0), 0.3);
            let _ = frame.merge(&m.transformed_by(t));
        }
        let _ = frame.merge(&Mesh::from(Cuboid::new(1.4, 1.8, 1.8)));
        self.wing_shapes.push(WingShape {
            pos,
            base: Quat::IDENTITY,
            axis: Vec3::X,
            centre: Vec3::ZERO,
            half: Vec3::new(BLANKET_W + 0.8, WING_REACH + 0.5, 0.5),
        });
        self.wings.push(Wing {
            pos,
            base: Quat::IDENTITY,
            axis: Vec3::X,
            panels,
            frame,
        });
    }

    pub fn radiator(&mut self, top: Vec3, panels: usize) {
        let (w, h, gap) = (3.6, 4.2, 0.35);
        let depth = panels as f32 * (h + gap) + 0.5;
        if !self.claim(Aabb::new(top - Vec3::new(w * 0.5 + 0.3, depth, 0.4), top + Vec3::new(w * 0.5 + 0.3, 0.0, 0.4))) {
            return;
        }
        // (the mast's end short of the last panel's edge, not flush with it)
        self.add_beam(Mat::Metal, top, top - Vec3::Y * (depth - 0.05), 0.25);
        for i in 0..panels {
            let c = top - Vec3::Y * (0.5 + gap + h * 0.5 + i as f32 * (h + gap));
            self.add(Mat::Radiator, Mesh::from(Cuboid::new(w, h, 0.1)), Transform::from_translation(c));
        }
    }

    // ---- pressurised parts ----

    pub fn node(&mut self, at: Vec3, dir: Vec3, hull: Mat) -> Vec3 {
        let h = NODE_L * 0.5;
        let prof = [(1.3, 0.0), (1.3, 0.2), (NODE_R - 0.3, 0.3), (NODE_R, 0.6), (NODE_R, NODE_L - 0.6), (NODE_R - 0.3, NODE_L - 0.3), (1.3, NODE_L - 0.2), (1.3, NODE_L), (0.0, NODE_L)];
        self.add(hull, lathe(&prof, 40), Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Z, dir)));
        at + dir * h
    }

    /// A module from `at` along `dir`; grows on from its end.
    pub fn grow(&mut self, at: Vec3, dir: Vec3, depth: u32) {
        if depth == 0 || self.modules >= self.max_modules {
            self.end_fitting(at, dir);
            return;
        }
        let hull = if self.chance(self.beige) { Mat::Beige } else { Mat::White };
        let mut len = self.f(7.0, 14.0);
        if !self.claim(cyl_box(at, dir, len, MOD_R + 0.15)) {
            len = 5.0;
            if !self.claim(cyl_box(at, dir, len, MOD_R + 0.15)) {
                self.end_fitting(at, dir);
                return;
            }
        }
        self.modules += 1;
        self.module(at, dir, len, hull);
        let end = at + dir * len;
        if depth > 1 && self.chance(0.6) && self.claim(cyl_box(end, dir, NODE_L, NODE_R + 0.1)) {
            let hull = if self.chance(0.5) { hull } else { Mat::White };
            let c = self.node(end, dir, hull);
            let mut ports = vec![(c + dir * NODE_L * 0.5, dir)];
            ports.extend(perp(dir).map(|p| (c + p * NODE_R, p)));
            for (pa, pd) in ports {
                self.port(pa, pd, depth - 1);
            }
        } else {
            self.end_fitting(end, dir);
        }
    }

    /// what goes on a free port of a node
    pub fn port(&mut self, at: Vec3, dir: Vec3, depth: u32) {
        let r = self.rng.f64();
        let done = if r < 0.48 {
            self.grow(at, dir, depth);
            true
        } else if r < 0.63 {
            self.storage(at, dir)
        } else if r < 0.75 {
            self.docking_port(at, dir, 1.0, false)
        } else if r < 0.82 && dir.y > -0.5 {
            self.cupola(at, dir)
        } else if r < 0.88 {
            self.antenna(at, dir)
        } else {
            false
        };
        if !done {
            self.spare.push((at, dir));
        }
    }

    pub fn end_fitting(&mut self, at: Vec3, dir: Vec3) {
        let r = self.rng.f64();
        let done = if r < 0.4 {
            self.docking_port(at, dir, 1.0, false)
        } else if r < 0.65 {
            self.storage(at, dir)
        } else {
            false
        };
        if !done {
            self.spare.push((at, dir));
        }
    }

    /// A storage rack: cargo containers stacked round a spine in frames,
    /// two by two or three by three, a few layers long, some slots empty.
    pub fn storage(&mut self, at: Vec3, dir: Vec3) -> bool {
        let big = self.chance(0.25 + 0.5 * self.size as f64);
        let (cw, cl, gap) = (2.5, 6.1, 0.5);
        let half = if big { cw * 1.5 + 0.15 } else { cw + 0.1 };
        let layers = self.rng.int(2, if big { 5 } else { 4 }) as usize;
        let start = 1.6;
        let len = start + layers as f32 * (cl + gap);
        if !self.claim(cyl_box(at, dir, len + 0.3, half + 0.3)) {
            return false;
        }
        self.racks += 1;
        let q = Quat::from_rotation_arc(Vec3::Z, dir);
        let t = Transform::from_translation(at).with_rotation(q);
        // the adapter from the port, and the spine
        // (its end a hair short of the first containers' faces)
        self.add(Mat::Metal, lathe(&[(1.0, 0.0), (1.0, 0.8), (0.6, start - 0.05), (0.0, start - 0.05)], 24), t);
        self.add_beam(Mat::Metal, at + dir * 0.05, at + dir * len, 0.7);
        // (a big rack's middle, round the spine: a solid core its length,
        // not a hollow shaft to see down)
        if big {
            let (z0, z1) = (start - gap * 0.5, len + 0.05);
            self.add(Mat::Metal, Mesh::from(Cuboid::new(cw - 0.3, cw - 0.3, z1 - z0)), t.mul_transform(Transform::from_xyz(0.0, 0.0, (z0 + z1) * 0.5)));
        }
        let slots: Vec<(f32, f32)> = if big {
            let o = [-cw - 0.05, 0.0, cw + 0.05];
            o.iter().flat_map(|&a| o.iter().map(move |&b| (a, b))).filter(|&(a, b)| a != 0.0 || b != 0.0).collect()
        } else {
            let o = [-(cw * 0.5 + 0.05), cw * 0.5 + 0.05];
            o.iter().flat_map(|&a| o.iter().map(move |&b| (a, b))).collect()
        };
        // a rack mostly in one or two colours, with odd ones in between
        let main = self.rng.int(0, CONTAINER.len() as i64 - 1) as u8;
        let second = self.rng.int(0, CONTAINER.len() as i64 - 1) as u8;
        let corner = |x: f32, y: f32, z: f32| t.transform_point(Vec3::new(x, y, z));
        for l in 0..=layers {
            let z = start + l as f32 * (cl + gap) - gap * 0.5;
            // a square frame between layers
            let c = [corner(-half, -half, z), corner(half, -half, z), corner(half, half, z), corner(-half, half, z)];
            for k in 0..4 {
                self.add_beam(Mat::Metal, c[k], c[(k + 1) % 4], 0.22);
            }
            if l == layers {
                break;
            }
            for &(a, b) in &slots {
                if self.chance(0.12) {
                    continue;
                }
                let r = self.rng.f64();
                let colour = if r < 0.55 { main } else if r < 0.85 { second } else { self.rng.int(0, CONTAINER.len() as i64 - 1) as u8 };
                let local = Transform::from_xyz(a, b, z + gap * 0.5 + cl * 0.5);
                self.add(Mat::Container(colour), Mesh::from(Cuboid::new(cw, cw, cl)), t.mul_transform(local));
            }
        }
        // corner rails the length of the rack
        for (x, y) in [(-half, -half), (half, -half), (half, half), (-half, half)] {
            let z0 = start - gap * 0.5;
            self.add_beam(Mat::Metal, corner(x, y, z0), corner(x, y, len - gap * 0.5), 0.2);
        }
        true
    }

    pub fn hatch(&mut self, at: Vec3, dir: Vec3) {
        self.add(
            Mat::Dark,
            Mesh::from(Cylinder::new(1.0, 0.16)),
            Transform::from_translation(at + dir * 0.06).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)),
        );
    }

    pub fn module(&mut self, at: Vec3, dir: Vec3, len: f32, hull: Mat) {
        let q = Quat::from_rotation_arc(Vec3::Z, dir);
        let t = Transform::from_translation(at).with_rotation(q);
        let prof = [(1.25, 0.0), (1.25, 0.35), (MOD_R, 0.85), (MOD_R, len - 0.85), (1.25, len - 0.35), (1.25, len)];
        self.add(hull, lathe(&prof, 40), t);
        // ridges round the hull
        let ridges = 2 + (len / 4.0) as usize;
        for i in 0..ridges {
            let z = 0.85 + (len - 1.95) * i as f32 / (ridges - 1) as f32;
            self.add(Mat::Dark, lathe(&[(MOD_R + 0.05, z), (MOD_R + 0.05, z + 0.25)], 40), t);
        }
        let mut hull_spot = Hull { at, dir, len, taken: Vec::new(), strip: None, rows: Vec::new() };
        // the module's frame: round its axis, angle 0 along its local X
        let local_x = q * Vec3::X;
        let local_y = q * Vec3::Y;
        let angle_of = |v: Vec3| v.dot(local_y).atan2(v.dot(local_x));
        // a lengthwise strip of a darker panel, sometimes
        if self.chance(0.5) {
            let a = self.f(0.0, TAU);
            hull_spot.strip = Some(a);
            let local = Transform::from_translation(Vec3::new(a.cos(), a.sin(), 0.0) * (MOD_R + 0.02) + Vec3::Z * len * 0.5)
                .with_rotation(Quat::from_rotation_z(a - FRAC_PI_2));
            self.add(Mat::Gold, Mesh::from(Cuboid::new(1.4, 0.06, len - 2.4)), t.mul_transform(local));
        }
        // windows, some lit from inside
        for _ in 0..self.rng.int(0, 3) {
            let a = self.f(0.0, TAU);
            let z = self.f(1.4, len - 1.4);
            let n = Vec3::new(a.cos(), a.sin(), 0.0);
            hull_spot.taken.push((a, z));
            let rot = Quat::from_rotation_arc(Vec3::Y, n);
            let glass = if self.chance(0.6) { Mat::LitGlass } else { Mat::Glass };
            let frame = Transform::from_translation(n * MOD_R + Vec3::Z * z).with_rotation(rot);
            self.add(Mat::Dark, Mesh::from(Cylinder::new(0.42, 0.08)), t.mul_transform(frame));
            let pane = Transform::from_translation(n * (MOD_R + 0.04) + Vec3::Z * z).with_rotation(rot);
            self.add(glass, Mesh::from(Cylinder::new(0.3, 0.06)), t.mul_transform(pane));
        }
        // antennas out to the side
        let sides: Vec<Vec3> = perp(dir).collect();
        if self.chance(0.45) {
            let p = *self.rng.pick(&sides);
            let z = self.f(1.5, len - 1.5);
            hull_spot.taken.push((angle_of(p), z));
            self.antenna(at + dir * z + p * MOD_R, p);
        }
        // a pair of small solar wings
        if len > 7.5 && self.chance(0.35) {
            let p = *self.rng.pick(&sides);
            let reach = self.f(7.0, 11.0);
            hull_spot.taken.push((angle_of(p), len * 0.5));
            hull_spot.taken.push((angle_of(-p), len * 0.5));
            for s in [p, -p] {
                let root = at + dir * (len * 0.5) + s * MOD_R;
                let sweep = 1.9;
                let side = Vec3::ONE - s.abs();
                let b = Aabb::new(root + s * 0.2 - side * sweep, root + s * (reach + 0.6) + side * sweep);
                if self.claim(b) {
                    self.module_wing(root, s, reach);
                }
            }
        }
        // bands of small windows along it, a row or two each, lit in runs
        // (decks with people in them), dark between; clear of what is on
        // the hull already
        let bands = self.rng.int(1, 3);
        for _ in 0..bands {
            let a0 = self.f(0.0, TAU);
            if hull_spot.strip.is_some_and(|s| {
                let d = (a0 - s).rem_euclid(TAU);
                d.min(TAU - d) < 0.6
            }) {
                continue;
            }
            let rows = if self.chance(0.6) { 2 } else { 1 };
            let busy = self.f(0.35, 0.85) as f64;
            for r in 0..rows {
                let a = a0 + r as f32 * 0.17;
                hull_spot.rows.push(a);
                let n = Vec3::new(a.cos(), a.sin(), 0.0);
                let rot = Quat::from_rotation_z(a - FRAC_PI_2);
                let mut lit = self.chance(busy);
                let mut z = 1.2;
                while z < len - 1.2 {
                    let near = hull_spot.taken.iter().any(|&(ta, tz)| {
                        let d = (a - ta).rem_euclid(TAU);
                        d.min(TAU - d) * MOD_R < 0.7 && (z - tz).abs() < 0.9
                    });
                    if !near {
                        if self.chance(0.22) {
                            lit = self.chance(busy);
                        }
                        let frame = Transform::from_translation(n * MOD_R + Vec3::Z * z).with_rotation(rot);
                        self.add(Mat::Dark, Mesh::from(Cuboid::new(0.26, 0.04, 0.34)), t.mul_transform(frame));
                        let pane = Transform::from_translation(n * (MOD_R + 0.016) + Vec3::Z * z).with_rotation(rot);
                        self.add(if lit { Mat::Window } else { Mat::Glass }, Mesh::from(Cuboid::new(0.17, 0.02, 0.24)), t.mul_transform(pane));
                    }
                    z += 0.5;
                }
            }
        }
        self.hulls.push(hull_spot);
    }

    /// A small wing from a module's side, turning about its own length.
    pub fn module_wing(&mut self, root: Vec3, out: Vec3, reach: f32) {
        let w = 3.2;
        let mut panels = empty_mesh();
        let _ = panels.merge(&blanket(w, reach - 0.8).translated_by(Vec3::new(0.0, 0.8 + (reach - 0.8) * 0.5, 0.0)));
        let mut frame = empty_mesh();
        let (m, t) = beam(Vec3::ZERO, Vec3::Y * (reach + 0.1), 0.18);
        let _ = frame.merge(&m.transformed_by(t));
        let _ = frame.merge(&Mesh::from(Cuboid::new(0.6, 0.8, 0.6)).translated_by(Vec3::Y * 0.4));
        self.wing_shapes.push(WingShape {
            pos: root,
            base: Quat::from_rotation_arc(Vec3::Y, out),
            axis: Vec3::Y,
            centre: Vec3::Y * (reach * 0.5 + 0.2),
            half: Vec3::new(1.8, reach * 0.5 + 0.4, 0.4),
        });
        self.wings.push(Wing {
            pos: root,
            base: Quat::from_rotation_arc(Vec3::Y, out),
            axis: Vec3::Y,
            panels,
            frame,
        });
    }

    /// A docking port: a tunnel, a flange, a small round airlock door in
    /// a rubber seal (its name lettered round the flange: `port_gear`) in its middle (the port's number
    /// sprayed on them, and its clamps and floodlights: `GearSpec`), and
    /// four lamp housings round it.
    pub fn docking_port(&mut self, at: Vec3, dir: Vec3, scale: f32, _main: bool) -> bool {
        // the port, and the corridor a ship comes in along, kept clear
        let corridor = cyl_box(at, dir, 1.9 * scale + SHIP_ROOM, CORRIDOR_R);
        if !self.fits(&corridor) {
            return false;
        }
        self.claimed.push(corridor);
        self.solids.push(cyl_box(at, dir, 1.9 * scale, 1.15 * scale));
        self.gear.push(GearSpec { at, dir, scale, port: self.ports.len() });
        self.ports.push(DockPort { pos: at + dir * 1.32 * scale, dir });
        let t = Transform::from_translation(at)
            .with_rotation(Quat::from_rotation_arc(Vec3::Z, dir))
            .with_scale(Vec3::splat(scale));
        self.add(Mat::Gold, lathe(&[(0.8, 0.0), (0.8, 0.9)], 32), t);
        // the flange, its face sunk round the doors
        self.add(Mat::Metal, lathe(&[(0.8, 0.9), (1.1, 0.9), (1.1, 1.25), (0.9, 1.3), (0.72, 1.3), (0.72, 1.22), (0.0, 1.22)], 32), t);
        // the airlock: a round hatch in a dark frame, its face painted
        // (`textures::hatch`), a boss in its middle; a rubber seal round it
        // standing proud of the face
        let on_face = |z: f32| t.mul_transform(Transform::from_xyz(0.0, 0.0, z).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
        self.add(Mat::Dark, Mesh::from(Cylinder::new(0.47, 0.05)), on_face(1.235));
        self.add(Mat::Door, Mesh::from(Cylinder::new(0.45, 0.05)), on_face(1.26));
        self.add(Mat::Hatch, Mesh::from(Circle::new(0.45)), t.mul_transform(Transform::from_xyz(0.0, 0.0, 1.2865)));
        self.add(Mat::Door, Sphere::new(0.06).mesh().uv(16, 8).scaled_by(Vec3::new(1.0, 1.0, 0.5)), t.mul_transform(Transform::from_xyz(0.0, 0.0, 1.29)));
        self.add(Mat::Rubber, Mesh::from(Torus::new(0.47, 0.56)), on_face(1.26));
        // the lamp housings, one each side, between the clamps
        for k in 0..4 {
            let a = k as f32 * FRAC_PI_2;
            let local = Transform::from_translation(Vec3::new(a.cos() * 1.3, a.sin() * 1.3, 1.05)).with_rotation(Quat::from_rotation_z(a));
            self.add(Mat::Dark, Mesh::from(Cuboid::new(0.3, 0.34, 0.36)), t.mul_transform(local));
            let lens = Transform::from_translation(Vec3::new(a.cos() * 1.3, a.sin() * 1.3, 1.235)).with_rotation(Quat::from_rotation_z(a));
            self.add(Mat::Glass, Mesh::from(Cuboid::new(0.22, 0.26, 0.02)), t.mul_transform(lens));
        }
        true
    }

    /// A cupola: a six-sided dome of windows, with a round one on top.
    pub fn cupola(&mut self, at: Vec3, dir: Vec3) -> bool {
        if !self.claim(cyl_box(at, dir, 1.9, 1.7)) {
            return false;
        }
        let t = Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Z, dir));
        let (r0, z0, r1, z1) = (1.35, 0.55, 0.75, 1.45);
        self.add(Mat::White, lathe(&[(1.45, 0.0), (1.45, 0.5), (r0, z0), (r1, z1), (0.0, 1.5)], 6), t);
        let slope = Vec2::new(r1 - r0, z1 - z0);
        let len = slope.length();
        let (nr, nz) = (slope.y / len, -slope.x / len);
        let lit = self.chance(0.5);
        for j in 0..6 {
            let a = (j as f32 + 0.5) / 6.0 * TAU;
            let (s, c) = a.sin_cos();
            let mid_r = (r0 + r1) * 0.5 * (PI / 6.0).cos() + 0.02;
            let n = Vec3::new(nr * c, nr * s, nz);
            let up = Vec3::new(slope.x / len * c, slope.x / len * s, slope.y / len);
            let rot = Quat::from_mat3(&Mat3::from_cols(n.cross(up), n, up));
            let local = Transform::from_translation(Vec3::new(mid_r * c, mid_r * s, (z0 + z1) * 0.5)).with_rotation(rot);
            self.add(if lit { Mat::LitGlass } else { Mat::Glass }, Mesh::from(Cuboid::new(0.62, 0.04, len * 0.75)), t.mul_transform(local));
        }
        let top = Transform::from_xyz(0.0, 0.0, 1.52).with_rotation(Quat::from_rotation_arc(Vec3::Y, Vec3::Z));
        self.add(Mat::Glass, Mesh::from(Cylinder::new(0.5, 0.04)), t.mul_transform(top));
        true
    }

    /// An antenna standing out from `at` along `dir`: a whip, or a dish on a
    /// boom. False if there is no room.
    pub fn antenna(&mut self, at: Vec3, dir: Vec3) -> bool {
        if self.chance(0.5) {
            let len = self.f(3.0, 7.0);
            if !self.claim(cyl_box(at, dir, len, 0.3)) {
                return false;
            }
            // (their feet sunk a little into the hull: flush with it, and
            // with each other, they flickered)
            self.add_beam(Mat::Metal, at + dir * 0.1, at + dir * len, 0.07);
            self.add_beam(Mat::Dark, at - dir * 0.05, at + dir * 0.5, 0.3);
        } else {
            let boom = self.f(1.5, 3.0);
            let r = self.f(0.7, 1.3);
            if !self.claim(cyl_box(at, dir, boom + r, r + 0.3)) {
                return false;
            }
            self.add_beam(Mat::Metal, at - dir * 0.05, at + dir * boom, 0.14);
            // the dish faces a random way across the boom
            let side: Vec<Vec3> = perp(dir).collect();
            let face = (*self.rng.pick(&side) + dir).normalize();
            let prof: Vec<(f32, f32)> = (0..=6).map(|i| {
                let x = i as f32 / 6.0;
                (x * r, x * x * r * 0.35)
            }).collect();
            self.add(
                Mat::White,
                lathe(&prof, 24),
                Transform::from_translation(at + dir * boom).with_rotation(Quat::from_rotation_arc(Vec3::Z, face)),
            );
        }
        true
    }

    pub fn build(seed: u64, size: f32) -> Self {
        let mut rng = Rng::new(seed ^ 0x57A7_1011);
        let max_modules = (5.0 + 30.0 * size + rng.range(0.0, 4.0) as f32) as u32;
        let beige = rng.range(0.0, 0.6);
        let mut b = Builder {
            rng,
            hulls: Vec::new(),
            parts: HashMap::new(),
            #[cfg(test)]
            pieces: Vec::new(),
            claimed: Vec::new(),
            solids: Vec::new(),
            wing_shapes: Vec::new(),
            wings: Vec::new(),
            lights: Vec::new(),
            modules: 0,
            max_modules,
            beige,
            size,
            ports: Vec::new(),
            gear: Vec::new(),
            min_ports: (1 + (size * 5.0).round() as usize).max(MIN_PORTS),
            truss_half: 0.0,
            racks: 0,
            min_racks: 1 + (size * 5.0).round() as u32,
            spare: Vec::new(),
        };
        b.truss();
        // the core node, along Z, and the main docking port on top (+Y)
        b.claim_always(cyl_box(Vec3::new(0.0, 0.0, -NODE_L * 0.5), Vec3::Z, NODE_L, NODE_R + 0.1));
        b.node(Vec3::new(0.0, 0.0, -NODE_L * 0.5), Vec3::Z, Mat::White);
        let up = Vec3::Y * NODE_R;
        b.claim_always(cyl_box(up, Vec3::Y, 3.0, 1.6));
        b.add(Mat::White, lathe(&[(1.5, 0.0), (1.5, 3.0)], 32), Transform::from_translation(up).with_rotation(Quat::from_rotation_arc(Vec3::Z, Vec3::Y)));
        b.docking_port(up + Vec3::Y * 3.0, Vec3::Y, 1.6, true);
        // the spine fore and aft, and branches to the sides
        let depth = 2 + (size * 3.0).round() as i64;
        for d in [Vec3::Z, Vec3::NEG_Z] {
            let depth = b.rng.int(depth, depth + 1) as u32;
            b.grow(d * NODE_L * 0.5, d, depth);
        }
        for d in [Vec3::X, Vec3::NEG_X] {
            if b.chance(0.35 + 0.5 * size as f64) {
                b.grow(d * NODE_R, d, 1 + (size * 3.0).round() as u32);
            } else {
                b.port(d * NODE_R, d, 1);
            }
        }
        // Every station needs its docking ports and storage: use free
        // ports for any that are missing (the ones furthest out first, as
        // they have the most room), and close the rest with hatches.
        b.spare.sort_by(|x, y| y.0.length().partial_cmp(&x.0.length()).unwrap());
        let mut left = Vec::new();
        for (at, dir) in std::mem::take(&mut b.spare) {
            let used = (b.ports.len() < b.min_ports && b.docking_port(at, dir, 1.0, false))
                || (b.racks < b.min_racks && b.storage(at, dir));
            if !used {
                left.push((at, dir));
            }
        }
        // still short: ports on the truss, at its ends and along its
        // underside (out of the way of all that grows from the core)
        let half = b.truss_half;
        let y = -TRUSS_Y;
        let spots = [
            (Vec3::new(half, y, 0.0), Vec3::X),
            (Vec3::new(-half, y, 0.0), Vec3::NEG_X),
            (Vec3::new(half * 0.6, y - TRUSS_HY, 0.0), Vec3::NEG_Y),
            (Vec3::new(-half * 0.6, y - TRUSS_HY, 0.0), Vec3::NEG_Y),
            (Vec3::new(half * 0.3, y - TRUSS_HY, 0.0), Vec3::NEG_Y),
            (Vec3::new(-half * 0.3, y - TRUSS_HY, 0.0), Vec3::NEG_Y),
        ];
        for (at, dir) in spots {
            if b.ports.len() >= b.min_ports {
                break;
            }
            b.docking_port(at, dir, 1.0, false);
        }
        for (at, dir) in left {
            b.hatch(at, dir);
        }
        b
    }

    pub fn shape(&self) -> StationShape {
        let mut radius: f32 = 0.0;
        for s in &self.solids {
            radius = radius.max(s.min.abs().max(s.max.abs()).length());
        }
        for w in &self.wing_shapes {
            radius = radius.max(w.pos.length() + w.centre.length() + w.half.length());
        }
        StationShape {
            radius: radius + 1.0,
            boxes: self.solids.iter().map(|b| (b.min, b.max)).collect(),
            wings: self.wing_shapes.clone(),
            tag: self.tag_spot(),
        }
    }

    /// The best bit of bare hull for a tag: on a module, clear of its
    /// windows, antennas, wings and panel strip, nothing in front of it,
    /// facing out from the station's middle.
    pub fn tag_spot(&self) -> Option<Transform> {
        let mut best: Option<(f32, Transform)> = None;
        for h in self.hulls.iter().filter(|h| h.len >= TAG + 2.0) {
            let q = Quat::from_rotation_arc(Vec3::Z, h.dir);
            let z = h.len * 0.5;
            let mid = h.at + h.dir * z;
            for k in 0..24 {
                let a = k as f32 / 24.0 * TAU;
                let gap = |b: f32| {
                    let d = (a - b).rem_euclid(TAU);
                    d.min(TAU - d) * MOD_R
                };
                let mut clear = h.taken.iter().map(|&(ta, tz)| gap(ta).hypot(z - tz)).fold(4.0f32, f32::min);
                if let Some(s) = h.strip {
                    clear = clear.min(gap(s));
                }
                for &r in &h.rows {
                    clear = clear.min(gap(r) + 0.6);
                }
                if clear < TAG * 0.5 + 0.5 {
                    continue;
                }
                let n = q * Vec3::new(a.cos(), a.sin(), 0.0);
                let open = (1..8).all(|i| {
                    let p = mid + n * (MOD_R + 0.5 * i as f32);
                    !self.solids.iter().any(|b| p.cmpgt(b.min).all() && p.cmplt(b.max).all())
                });
                if !open {
                    continue;
                }
                let score = clear + 3.0 * n.dot(mid.normalize_or(n));
                if best.as_ref().is_none_or(|b| score > b.0) {
                    let t = Transform::from_translation(mid).with_rotation(q * Quat::from_rotation_z(a - FRAC_PI_2));
                    best = Some((score, t));
                }
            }
        }
        best.map(|b| b.1)
    }
}

/// Its owner's tag, sprayed small on one of the station `root`'s modules.
pub fn decal(commands: &mut Commands, root: Entity, shape: &StationShape, owner: Option<u8>, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) {
    if let (Some(f), Some(at)) = (owner, shape.tag) {
        crate::decals::station_decal(commands, root, meshes, materials, images, f, at, MOD_R + 0.08, TAG);
    }
}

/// Build the station from `seed` under a new root entity (at the origin,
/// +Y out), with its ports and shape: the one in the system, or a model of
/// it for the station screen.
pub fn build(
    commands: &mut Commands,
    seed: u64,
    size: f32,
    shipyard: bool,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> (Entity, Vec<DockPort>, StationShape) {
    let b = Builder::build(seed, size);
    let ports = b.ports.clone();
    let mut shape = b.shape();
    let surface = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], metallic: f32, rough: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(rgb[0], rgb[1], rgb[2]),
            metallic,
            perceptual_roughness: rough,
            double_sided: true,
            cull_mode: None,
            ..default()
        })
    };
    let ribs = images.add(textures::container_ribs());
    let plates = images.add(textures::hull_plates());
    let mut mats: HashMap<Mat, Handle<StandardMaterial>> = HashMap::new();
    let mut keys: Vec<Mat> = b.parts.keys().copied().collect();
    keys.push(Mat::Metal);
    for m in keys {
        let h = match m {
            // (the hulls plated: a tile 4 m square, some three round a
            // module)
            Mat::White | Mat::Beige => materials.add(StandardMaterial {
                base_color: if m == Mat::White { Color::srgb(0.3, 0.31, 0.34) } else { Color::srgb(0.33, 0.3, 0.25) },
                base_color_texture: Some(plates.clone()),
                uv_transform: bevy::math::Affine2::from_scale(Vec2::new(3.0, 0.25)),
                metallic: 0.25,
                perceptual_roughness: 0.55,
                double_sided: true,
                cull_mode: None,
                ..default()
            }),
            Mat::Metal => surface(materials, [0.62, 0.63, 0.66], 0.7, 0.4),
            Mat::Dark => surface(materials, [0.16, 0.16, 0.18], 0.3, 0.6),
            Mat::Gold => surface(materials, [0.85, 0.66, 0.3], 0.9, 0.35),
            Mat::Radiator => surface(materials, [0.95, 0.95, 0.96], 0.0, 0.8),
            Mat::Glass => materials.add(StandardMaterial {
                base_color: Color::srgb(0.03, 0.05, 0.08),
                perceptual_roughness: 0.05,
                reflectance: 1.0,
                double_sided: true,
                cull_mode: None,
                ..default()
            }),
            Mat::LitGlass => materials.add(StandardMaterial {
                base_color: Color::srgb(0.9, 0.75, 0.5),
                emissive: LinearRgba::rgb(5.0, 3.6, 1.8),
                perceptual_roughness: 0.1,
                double_sided: true,
                cull_mode: None,
                ..default()
            }),
            Mat::Window => materials.add(StandardMaterial {
                base_color: Color::srgb(0.85, 0.9, 1.0),
                emissive: LinearRgba::rgb(4.0, 4.4, 5.2),
                perceptual_roughness: 0.1,
                double_sided: true,
                cull_mode: None,
                ..default()
            }),
            Mat::Rubber => surface(materials, [0.05, 0.05, 0.055], 0.0, 0.95),
            Mat::Hatch => materials.add(StandardMaterial {
                base_color_texture: Some(images.add(textures::hatch())),
                metallic: 0.35,
                perceptual_roughness: 0.5,
                ..default()
            }),
            Mat::Door => surface(materials, [0.38, 0.4, 0.43], 0.55, 0.45),
            Mat::Hazard => surface(materials, [0.9, 0.62, 0.08], 0.2, 0.6),
            Mat::Container(i) => {
                let c = CONTAINER[i as usize];
                materials.add(StandardMaterial {
                    base_color: Color::srgb(c[0], c[1], c[2]),
                    base_color_texture: Some(ribs.clone()),
                    metallic: 0.2,
                    perceptual_roughness: 0.6,
                    double_sided: true,
                    cull_mode: None,
                    ..default()
                })
            }
        };
        mats.insert(m, h);
    }
    let solar = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(textures::solar_cells())),
        metallic: 0.0,
        perceptual_roughness: 0.4,
        double_sided: true,
        cull_mode: None,
        ..default()
    });

    let root = commands.spawn((Transform::default(), Visibility::default())).id();
    let mut children = Vec::new();
    for (m, mesh) in b.parts {
        children.push(
            commands
                .spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(mats[&m].clone()), Transform::default(), NotShadowCaster))
                .id(),
        );
    }
    for w in b.wings {
        let frame = commands
            .spawn((Mesh3d(meshes.add(w.frame)), MeshMaterial3d(mats[&Mat::Metal].clone()), Transform::default(), NotShadowCaster))
            .id();
        let wing = commands
            .spawn((
                Mesh3d(meshes.add(w.panels)),
                MeshMaterial3d(solar.clone()),
                Transform::from_translation(w.pos).with_rotation(w.base),
                NotShadowCaster,
                SolarWing { base: w.base, axis: w.axis },
            ))
            .add_child(frame)
            .id();
        children.push(wing);
    }
    let bulb = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
    for l in b.lights {
        let mat = materials.add(StandardMaterial {
            base_color: Color::linear_rgb(l.color[0], l.color[1], l.color[2]),
            unlit: true,
            ..default()
        });
        let mut e = commands.spawn((
            Mesh3d(bulb.clone()),
            MeshMaterial3d(mat),
            Transform::from_translation(l.pos).with_scale(Vec3::splat(l.size)),
            Visibility::default(),
            NotShadowCaster,
        ));
        if let Some(bl) = l.blink {
            e.insert(bl);
        }
        children.push(e.id());
    }
    for g in &b.gear {
        children.push(port_gear(commands, g, meshes, materials, images));
    }
    if shipyard {
        add_shipyard(commands, &mut children, &mut shape, &ports, &mats, meshes, materials, images, seed);
    }
    commands.entity(root).add_children(&children);
    (root, ports, shape)
}

/// A flat ring in the XY plane facing +Z, `r0` to `r1`, its texture
/// running round it clockwise as seen from in front (from the top), the
/// texture's top at the outer edge.
fn ring_strip(r0: f32, r1: f32, segs: usize) -> Mesh {
    let mut pos = Vec::new();
    let mut uv = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    for i in 0..=segs {
        let u = i as f32 / segs as f32;
        let a = FRAC_PI_2 - u * TAU;
        let (sn, cs) = a.sin_cos();
        pos.push([cs * r1, sn * r1, 0.0]);
        uv.push([u, 0.0]);
        pos.push([cs * r0, sn * r0, 0.0]);
        uv.push([u, 1.0]);
    }
    for i in 0..segs as u32 {
        let (o0, i0, o1, i1) = (2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 3);
        idx.extend([o0, i0, o1, o1, i0, i1]);
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

/// A docking port's gear, its own entity at the port's base (its Z out
/// along the port): four jointed clamps hinged round the rim between the lamps,
/// swung open; four floodlights, off; and the port's number sprayed on
/// its doors.
pub fn port_gear(commands: &mut Commands, g: &GearSpec, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) -> Entity {
    let s = g.scale;
    let paint = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], metallic: f32| {
        materials.add(StandardMaterial { base_color: Color::srgb(rgb[0], rgb[1], rgb[2]), metallic, perceptual_roughness: 0.5, ..default() })
    };
    let dark = paint(materials, [0.13, 0.13, 0.15], 0.5);
    let steel = paint(materials, [0.55, 0.56, 0.6], 0.8);
    let root = commands
        .spawn((
            Transform::from_translation(g.at).with_rotation(Quat::from_rotation_arc(Vec3::Z, g.dir)),
            Visibility::default(),
            PortGear { port: g.port, scale: s },
        ))
        .id();
    // the clamps: each in dark grey, an upper arm from a knuckle at the
    // rim to a joint in its middle, and a lower arm on to a sharp point;
    // the frame X out from the axis, Y round it, Z along it
    let grey = paint(materials, [0.22, 0.23, 0.25], 0.6);
    let upper = meshes.add(Cuboid::new(0.2, 0.28, CLAMP_UPPER).mesh().build().translated_by(Vec3::Z * CLAMP_UPPER * 0.5));
    let lower = meshes.add(Cuboid::new(0.17, 0.24, CLAMP_LOWER - 0.35).mesh().build().translated_by(Vec3::Z * (CLAMP_LOWER - 0.35) * 0.5));
    // (the wrist the attachment swivels on)
    let point = meshes.add(Cylinder::new(0.09, 0.3).mesh().build().translated_by(Vec3::Z * (CLAMP_LOWER - 0.27)));
    let knuckle = meshes.add(Cylinder::new(0.18, 0.38));
    let joint = meshes.add(Cylinder::new(0.15, 0.34));
    // the arms' detail, in their frames (X out from the axis, Y round it,
    // Z along the arm): on the upper arm a hydraulic ram along its outer
    // face (the cylinder from a lug by the knuckle, its rod into a lug by
    // the elbow), stiffeners down its sides, a hose, and bolted caps on
    // the knuckle; on the lower arm stiffeners, a rubber grip pad on its
    // inner face near the point, and a hazard band of yellow and black
    let rubber = paint(materials, [0.04, 0.04, 0.045], 0.0);
    let yellow = paint(materials, [0.88, 0.66, 0.1], 0.2);
    let hose = paint(materials, [0.08, 0.08, 0.09], 0.2);
    let bx = |meshes: &mut Assets<Mesh>, size: Vec3, at: Vec3| meshes.add(Cuboid::new(size.x, size.y, size.z).mesh().build().translated_by(at));
    let cyl_z = |meshes: &mut Assets<Mesh>, r: f32, len: f32, at: Vec3| meshes.add(Cylinder::new(r, len).mesh().build().rotated_by(Quat::from_rotation_x(FRAC_PI_2)).translated_by(at));
    let cyl_y = |meshes: &mut Assets<Mesh>, r: f32, len: f32, at: Vec3| meshes.add(Cylinder::new(r, len).mesh().build().translated_by(at));
    let mut upper_detail: Vec<(Handle<Mesh>, Handle<StandardMaterial>)> = vec![
        // the ram: its lugs, cylinder and rod
        (bx(meshes, Vec3::new(0.1, 0.12, 0.14), Vec3::new(0.14, 0.0, 0.22)), steel.clone()),
        (bx(meshes, Vec3::new(0.1, 0.12, 0.14), Vec3::new(0.14, 0.0, CLAMP_UPPER - 0.22)), steel.clone()),
        (cyl_z(meshes, 0.065, 0.75, Vec3::new(0.2, 0.0, 0.62)), dark.clone()),
        (cyl_z(meshes, 0.07, 0.05, Vec3::new(0.2, 0.0, 0.98)), steel.clone()),
        (cyl_z(meshes, 0.03, 0.5, Vec3::new(0.2, 0.0, 1.22)), steel.clone()),
        // the hose, along the inner face
        (cyl_z(meshes, 0.025, CLAMP_UPPER - 0.3, Vec3::new(-0.12, 0.08, CLAMP_UPPER * 0.5)), hose.clone()),
    ];
    for sy in [-1.0f32, 1.0] {
        upper_detail.push((bx(meshes, Vec3::new(0.24, 0.03, CLAMP_UPPER - 0.3), Vec3::new(0.0, sy * 0.155, CLAMP_UPPER * 0.5)), grey.clone()));
        upper_detail.push((cyl_y(meshes, 0.12, 0.03, Vec3::new(0.0, sy * 0.205, 0.0)), dark.clone()));
        for k in 0..4 {
            let a = k as f32 * FRAC_PI_2 + 0.4;
            upper_detail.push((cyl_y(meshes, 0.018, 0.02, Vec3::new(a.cos() * 0.085, sy * 0.225, a.sin() * 0.085)), steel.clone()));
        }
    }
    let lz = CLAMP_LOWER - 0.35;
    // the attachment, on its wrist (in the wrist's frame, Z on along the
    // arm): a yoke to a shoe plate, a thick rubber pad on its face to bear
    // on the hull, bolts round it
    let wz = CLAMP_WRIST;
    let bolt = |meshes: &mut Assets<Mesh>, x: f32, y: f32| meshes.add(Cylinder::new(0.02, 0.02).mesh().build().rotated_by(Quat::from_rotation_x(FRAC_PI_2)).translated_by(Vec3::new(x, y, CLAMP_LOWER - 0.155 - wz)));
    let mut shoe: Vec<(Handle<Mesh>, Handle<StandardMaterial>)> = vec![
        (bx(meshes, Vec3::new(0.14, 0.05, 0.16), Vec3::new(0.0, 0.12, CLAMP_LOWER - 0.22 - wz)), steel.clone()),
        (bx(meshes, Vec3::new(0.14, 0.05, 0.16), Vec3::new(0.0, -0.12, CLAMP_LOWER - 0.22 - wz)), steel.clone()),
        (bx(meshes, Vec3::new(0.46, 0.4, 0.07), Vec3::new(0.0, 0.0, CLAMP_LOWER - 0.11 - wz)), grey.clone()),
        (bx(meshes, Vec3::new(0.42, 0.36, 0.06), Vec3::new(0.0, 0.0, CLAMP_LOWER - 0.045 - wz)), rubber.clone()),
    ];
    for (x, y) in [(-0.19f32, -0.16f32), (0.19, -0.16), (-0.19, 0.16), (0.19, 0.16)] {
        shoe.push((bolt(meshes, x, y), steel.clone()));
    }
    let mut lower_detail: Vec<(Handle<Mesh>, Handle<StandardMaterial>)> = vec![
        (cyl_y(meshes, 0.1, 0.38, Vec3::new(0.0, 0.0, 0.0)), dark.clone()),
    ];
    for sy in [-1.0f32, 1.0] {
        lower_detail.push((bx(meshes, Vec3::new(0.2, 0.025, lz - 0.25), Vec3::new(0.0, sy * 0.13, lz * 0.5 + 0.05)), grey.clone()));
    }
    for k in 0..4 {
        let m = if k % 2 == 0 { yellow.clone() } else { dark.clone() };
        lower_detail.push((bx(meshes, Vec3::new(0.18, 0.25, 0.07), Vec3::new(0.0, 0.0, lz - 0.62 + k as f32 * 0.07)), m));
    }
    let mut kids = Vec::new();
    let (sh, el) = clamp_pose(0.0);
    for k in 0..4 {
        let a = (k as f32 + 0.5) * FRAC_PI_2;
        let base = Quat::from_rotation_z(a);
        let at = Vec3::new(a.cos(), a.sin(), 0.0) * CLAMP_HINGE_R * s + Vec3::Z * CLAMP_HINGE_Z * s;
        let wrist = commands
            .spawn((Transform::from_xyz(0.0, 0.0, wz), Visibility::default(), ClampWrist))
            .with_children(|w| {
                for m in &shoe {
                    w.spawn((Mesh3d(m.0.clone()), MeshMaterial3d(m.1.clone()), NotShadowCaster));
                }
            })
            .id();
        let elbow = commands
            .spawn((Transform::from_xyz(0.0, 0.0, CLAMP_UPPER).with_rotation(Quat::from_rotation_y(el)), Visibility::default(), ClampElbow))
            .with_children(|e| {
                e.spawn((Mesh3d(joint.clone()), MeshMaterial3d(steel.clone()), NotShadowCaster));
                e.spawn((Mesh3d(lower.clone()), MeshMaterial3d(grey.clone()), NotShadowCaster));
                e.spawn((Mesh3d(point.clone()), MeshMaterial3d(dark.clone()), NotShadowCaster));
                for m in &lower_detail {
                    e.spawn((Mesh3d(m.0.clone()), MeshMaterial3d(m.1.clone()), NotShadowCaster));
                }
            })
            .add_child(wrist)
            .id();
        let pivot = commands
            .spawn((
                Transform::from_translation(at).with_rotation(base * Quat::from_rotation_y(sh)),
                Visibility::default(),
                Clamp { base, s: 0.0, elbow, wrist },
                NotShadowCaster,
            ))
            .with_children(|p| {
                p.spawn((Mesh3d(upper.clone()), MeshMaterial3d(grey.clone()), NotShadowCaster));
                for m in &upper_detail {
                    p.spawn((Mesh3d(m.0.clone()), MeshMaterial3d(m.1.clone()), NotShadowCaster));
                }
                // (the knuckle's axis round the port: the cylinder's Y)
                p.spawn((Mesh3d(knuckle.clone()), MeshMaterial3d(steel.clone()), NotShadowCaster));
            })
            .add_child(elbow)
            .id();
        kids.push(pivot);
    }
    // the floodlights, by the lamp housings, aimed some 12 m out and in to
    // the axis
    let lit = materials.add(StandardMaterial { base_color: Color::WHITE, emissive: LinearRgba::rgb(30.0, 28.0, 24.0), unlit: true, ..default() });
    let lens = meshes.add(Cuboid::new(0.22, 0.26, 0.02));
    let halo_mesh = meshes.add(Rectangle::new(0.9 * s, 0.9 * s));
    let halo_mat = materials.add(StandardMaterial { base_color: Color::srgb(1.6, 1.48, 1.2), base_color_texture: Some(crate::ship_model::halo_image(images)), unlit: true, alpha_mode: AlphaMode::Add, double_sided: true, cull_mode: None, ..default() });
    for k in 0..4 {
        let a = k as f32 * FRAC_PI_2;
        let at = Vec3::new(a.cos(), a.sin(), 0.0) * 1.3 * s + Vec3::Z * 1.26 * s;
        let aim = Vec3::Z * (1.32 * s + 12.0);
        let lamp = commands
            .spawn((
                SpotLight { intensity: 0.0, range: 250.0, outer_angle: 0.32, inner_angle: 0.18, shadow_maps_enabled: false, color: Color::srgb(1.0, 0.95, 0.85), ..default() },
                Transform::from_translation(at).looking_at(aim, Vec3::new(a.cos(), a.sin(), 0.0)),
                Visibility::Hidden,
                PortLamp,
            ))
            .id();
        // (its lens lit with it: a child, facing back along the beam)
        let glow = commands
            .spawn((Mesh3d(lens.clone()), MeshMaterial3d(lit.clone()), Transform::from_scale(Vec3::splat(s)), NotShadowCaster))
            .id();
        // (and a soft halo round it, as the headlamp's, turned to the
        // camera)
        let halo = commands
            .spawn((Mesh3d(halo_mesh.clone()), MeshMaterial3d(halo_mat.clone()), Transform::from_xyz(0.0, 0.0, -0.05 * s), NotShadowCaster, bevy::light::NotShadowReceiver, LampGlow))
            .id();
        commands.entity(lamp).add_children(&[glow, halo]);
        kids.push(lamp);
    }
    // its name sprayed round the flange, outside the seal: DOCKING PORT
    // and its number, three times round
    let label = images.add(crate::factions::port_label(g.port + 1));
    let paint = materials.add(StandardMaterial {
        // (spray paint: matt, a touch lit so it reads in the port's shadow)
        base_color: Color::srgb(0.95, 0.93, 0.85),
        base_color_texture: Some(label.clone()),
        alpha_mode: AlphaMode::Blend,
        emissive: LinearRgba::rgb(0.2, 0.2, 0.18),
        emissive_texture: Some(label),
        perceptual_roughness: 0.9,
        cull_mode: None,
        ..default()
    });
    kids.push(commands.spawn((Mesh3d(meshes.add(ring_strip(0.745 * s, 0.885 * s, 96))), MeshMaterial3d(paint), Transform::from_xyz(0.0, 0.0, 1.303 * s), NotShadowCaster)).id());
    commands.entity(root).add_children(&kids);
    root
}

/// A shipyard, for a big station: a dock out on a boom from the station
/// (on the side its docking ports face least), built as a tunnel of big
/// eight-sided ring frames, each a double band of armoured segments, tied
/// together by spines along its top and bottom; a header block on the
/// front ring with a red light strip across it, point defence turrets on
/// the front ring's flanks, floodlights; and in it a ship under
/// construction: one of the ship classes (by the station's seed), built
/// as the ship models are. Solid, as the station is.
#[allow(clippy::too_many_arguments)]
pub fn add_shipyard(
    commands: &mut Commands,
    children: &mut Vec<Entity>,
    shape: &mut StationShape,
    ports: &[DockPort],
    mats: &HashMap<Mat, Handle<StandardMaterial>>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    seed: u64,
) {
    let r = shape.radius;
    // the side the ports face least
    let dir = *AXES
        .iter()
        .min_by(|a, b| {
            let worst = |d: &Vec3| ports.iter().map(|p| p.dir.dot(*d)).fold(-1.0f32, f32::max);
            worst(a).partial_cmp(&worst(b)).unwrap()
        })
        .unwrap();
    // the ship being built: one of the classes that fits a dock of this
    // station's size
    let mut rng = crate::rng::Rng::new(seed ^ 0x5419_7A2D);
    let fits: Vec<usize> = (0..crate::ships::CLASSES.len()).filter(|&c| crate::ships::CLASSES[c].length <= (r * 1.1).max(30.0)).collect();
    let class = if fits.is_empty() { 0 } else { fits[rng.int(0, fits.len() as i64 - 1) as usize] };
    let c = &crate::ships::CLASSES[class];
    let lay = c.spec().layout();
    let len = c.length * 1.2 + 8.0;
    let inner = lay.half_width * 1.25 + 3.0;
    let band = (inner * 0.07).max(0.6);
    let outer = inner + band;
    // how far the station reaches that way (its solid parts), so the boom
    // only spans the gap
    let reach = shape
        .boxes
        .iter()
        .map(|(a, b)| {
            let mut m = f32::MIN;
            for x in [a.x, b.x] {
                for y in [a.y, b.y] {
                    for z in [a.z, b.z] {
                        m = m.max(Vec3::new(x, y, z).dot(dir));
                    }
                }
            }
            m
        })
        .fold(10.0f32, f32::max);
    const GAP: f32 = 10.0;
    // off the end of the main truss, it carries on its line (the truss
    // runs below the core)
    let base = if dir.x.abs() > 0.5 { Vec3::new(0.0, -TRUSS_Y, 0.0) } else { Vec3::ZERO };
    // the cage lies across that line, its top to the station, held there
    // by a short truss down onto the middle of its top: its frame's Y to
    // the station, its Z (the ship's line) across
    let top = outer * 1.1 + 1.0;
    let centre = base + dir * (reach + GAP + top);
    let across = if dir.x.abs() > 0.5 { Vec3::Z } else { Vec3::X };
    let up = -dir;
    let q = Quat::from_mat3(&Mat3::from_cols(up.cross(across), up, across));
    let white = mats[&Mat::White].clone();
    let metal = mats[&Mat::Metal].clone();
    let red = materials.add(StandardMaterial { base_color: Color::srgb(0.8, 0.1, 0.08), emissive: LinearRgba::rgb(6.0, 0.6, 0.4), ..default() });
    let lamp = materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.9, 0.7), emissive: LinearRgba::rgb(6.0, 5.0, 3.0), ..default() });
    let mut put = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, at: Vec3, rot: Quat| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), Transform::from_translation(centre + q * at).with_rotation(q * rot), NotShadowCaster)).id();
        children.push(e);
        e
    };
    let beam_to = |commands: &mut Commands, put: &mut dyn FnMut(&mut Commands, Mesh, &Handle<StandardMaterial>, Vec3, Quat) -> Entity, a: Vec3, b: Vec3, t: f32| {
        let d = b - a;
        put(commands, Mesh::from(Cuboid::new(t, d.length(), t)), &metal, (a + b) * 0.5, Quat::from_rotation_arc(Vec3::Y, d.normalize()));
    };
    // the frames: eight-sided rings, slim, open at the bottom (the
    // segment under the ship left out), the station's white
    let side = 2.0 * outer * (std::f32::consts::PI / 8.0).tan();
    let n_rings = ((len / 10.0).round() as usize).clamp(4, 8);
    let mid = (inner + outer) * 0.5;
    for k in 0..n_rings {
        let z = -len * 0.5 + len * k as f32 / (n_rings - 1) as f32;
        for s in 0..8 {
            if s == 6 {
                continue;
            }
            let ang = s as f32 / 8.0 * TAU;
            let out = Vec3::new(ang.cos(), ang.sin(), 0.0);
            put(commands, Mesh::from(Cuboid::new(band, side * 1.02, band * 1.4)), &white, out * mid + Vec3::Z * z, Quat::from_rotation_z(ang));
        }
    }
    // longerons tying the rings: along the top, and down each flank to
    // the open bottom's edges
    for s in [1usize, 2, 5, 6] {
        // (the corners between segments: the top's two, and the open
        // bottom's edges)
        let ang = (s as f32 + 0.5) / 8.0 * TAU;
        let at = Vec3::new(ang.cos(), ang.sin(), 0.0) * (outer / (std::f32::consts::PI / 8.0).cos());
        put(commands, Mesh::from(Cuboid::new(band * 0.6, band * 0.6, len)), &metal, at, Quat::IDENTITY);
    }
    // the mouth, away from the station: a header block across its top, a
    // red light strip along it, turrets on its flanks
    let mouth = len * 0.5;
    put(commands, Mesh::from(Cuboid::new(inner * 0.9, band * 2.4, band * 2.4)), &white, Vec3::new(0.0, outer + band * 1.2, mouth), Quat::IDENTITY);
    put(commands, Mesh::from(Cuboid::new(inner * 0.8, band * 0.5, 0.1)), &red, Vec3::new(0.0, outer + band * 1.2, mouth + band * 1.21), Quat::IDENTITY);
    // floodlights on the frames, looking in
    for k in [1usize, 3, 4] {
        let ang = (k as f32 + 0.5) / 8.0 * TAU;
        let at = Vec3::new(ang.cos(), ang.sin(), 0.0) * (inner - 0.3);
        for z in [-len * 0.25, len * 0.25] {
            put(commands, Mesh::from(Cuboid::new(0.8, 0.8, 0.6)), &lamp, at + Vec3::Z * z, Quat::IDENTITY);
        }
    }
    // the mount on the middle of its top, and the truss from it to the
    // station, as the station's own
    put(commands, Mesh::from(Cuboid::new(TRUSS_HY * 3.0, 1.6, TRUSS_HZ * 3.0)), &white, Vec3::Y * (top - 0.8), Quat::IDENTITY);
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let foot = Vec3::new(x * TRUSS_HY * 1.3, top - 1.6, z * TRUSS_HZ * 1.3);
        let ang = if x < 0.0 { 3.0 } else { 1.0 } / 8.0 * TAU;
        let ring = Vec3::new(ang.cos(), ang.sin(), 0.0) * mid + Vec3::Z * z * len * 0.25;
        beam_to(commands, &mut put, foot, ring, 0.35);
    }
    let (t0, t1) = (top, top + GAP + 1.5);
    let corner = |y: f32, sa: f32, sb: f32| Vec3::new(sa * TRUSS_HY, y, sb * TRUSS_HZ);
    for (sa, sb) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
        beam_to(commands, &mut put, corner(t0, sa, sb), corner(t1, sa, sb), 0.32);
    }
    let n = ((t1 - t0) / 5.0).round().max(1.0) as i32;
    let step = (t1 - t0) / n as f32;
    for i in 0..=n {
        let z = t0 + i as f32 * step;
        let c = [corner(z, -1.0, -1.0), corner(z, -1.0, 1.0), corner(z, 1.0, 1.0), corner(z, 1.0, -1.0)];
        for k in 0..4 {
            beam_to(commands, &mut put, c[k], c[(k + 1) % 4], 0.22);
        }
        if i < n {
            let faces = [((1.0, -1.0), (1.0, 1.0)), ((-1.0, -1.0), (-1.0, 1.0)), ((-1.0, 1.0), (1.0, 1.0)), ((-1.0, -1.0), (1.0, -1.0))];
            for (e0, e1) in faces {
                let (e0, e1) = if i % 2 == 0 { (e0, e1) } else { (e1, e0) };
                beam_to(commands, &mut put, corner(z, e0.0, e0.1), corner(z + step, e1.0, e1.1), 0.16);
            }
        }
    }
    // turrets on the mouth's flanks, on their mounts
    for x in [-1.0f32, 1.0] {
        let at = Vec3::new(x * (outer + 0.3), outer * 0.3, mouth);
        let out = Vec3::new(x, 0.0, 0.0);
        let mount = commands.spawn((Transform::from_translation(centre + q * (at + out * crate::ship_model::TURRET_RISE * 0.5)).with_rotation(q * Quat::from_rotation_arc(Vec3::Y, out)), Visibility::Inherited)).id();
        children.push(mount);
        crate::ship_model::build_turret_mount(commands, mount, meshes, materials);
        let head = commands.spawn((Transform::from_translation(centre + q * (at + out * (crate::ship_model::TURRET_RISE * 1.5))).with_rotation(q * Quat::from_rotation_arc(Vec3::NEG_Z, (out + Vec3::Z * 0.6).normalize())), Visibility::Inherited)).id();
        children.push(head);
        crate::ship_model::build_turret(commands, head, meshes, materials, 3);
    }
    // the ship under construction, its nose to the mouth
    let hull = commands.spawn((Transform::from_translation(centre).with_rotation(q * Quat::from_rotation_y(std::f32::consts::PI)), Visibility::Inherited)).id();
    children.push(hull);
    crate::ship_model::build_ship(commands, hull, meshes, materials, images, class, c.spec().containers() / 3, crate::ship_model::Marks::STANDARD);
    // solid: the dock's frame (the ship inside it), the truss
    let half = (q * Vec3::new(outer + 2.0, outer + band * 3.0, len * 0.5 + 4.0)).abs();
    shape.boxes.push((centre - half, centre + half));
    let a = centre + q * Vec3::Y * t0;
    let b = centre + q * Vec3::Y * t1;
    shape.boxes.push((a.min(b) - Vec3::splat(TRUSS_HZ + 0.5), a.max(b) + Vec3::splat(TRUSS_HZ + 0.5)));
    shape.radius = shape.radius.max(centre.length() + half.length());
}

#[cfg(test)]
mod overlap_probe {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    fn tris(m: &Mesh) -> Vec<[Vec3; 3]> {
        let Some(VertexAttributeValues::Float32x3(p)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else { return vec![] };
        let idx: Vec<usize> = match m.indices() {
            Some(i) => i.iter().collect(),
            None => (0..p.len()).collect(),
        };
        idx.chunks(3).filter(|c| c.len() == 3).map(|c| [Vec3::from(p[c[0]]), Vec3::from(p[c[1]]), Vec3::from(p[c[2]])]).collect()
    }

    /// (dev) parts of a station whose faces lie in one plane, overlapping:
    /// they flicker through each other
    #[test]
    #[ignore]
    fn coplanar() {
        let g = game_core::galaxy::generate_galaxy(game_core::galaxy::GALAXY_SEED);
        let want = std::env::var("STATION").unwrap_or("Barkas Outpost".into());
        let all: Vec<_> = g.systems.iter().flat_map(|s| game_core::galaxy::generate_system(s).stations).filter(|s| want == "ALL" || s.name == want).collect();
        let mut kinds: HashMap<(Mat, Mat), usize> = HashMap::new();
        for st in &all {
        let b = Builder::build(st.seed, st.size());
        let mut planes: HashMap<(i32, i32, i32, i32), Vec<(usize, Vec3, Vec3)>> = HashMap::new();
        for (k, (_, m)) in b.pieces.iter().enumerate() {
            for t in tris(m) {
                let n = (t[1] - t[0]).cross(t[2] - t[0]);
                if n.length() < 1e-5 {
                    continue;
                }
                let n = n.normalize();
                let n = if n.x < -1e-4 || (n.x.abs() < 1e-4 && (n.y < -1e-4 || (n.y.abs() < 1e-4 && n.z < 0.0))) { -n } else { n };
                let d = n.dot(t[0]);
                let key = ((n.x * 200.0).round() as i32, (n.y * 200.0).round() as i32, (n.z * 200.0).round() as i32, (d * 50.0).round() as i32);
                let lo = t[0].min(t[1]).min(t[2]);
                let hi = t[0].max(t[1]).max(t[2]);
                planes.entry(key).or_default().push((k, lo, hi));
            }
        }
        let mut seen = std::collections::HashSet::new();
        for (_, list) in planes {
            for i in 0..list.len() {
                for j in i + 1..list.len() {
                    let (a, b2) = (&list[i], &list[j]);
                    if a.0 == b2.0 {
                        continue;
                    }
                    let lo = a.1.max(b2.1);
                    let hi = a.2.min(b2.2);
                    let ext = hi - lo;
                    // overlapping in the plane: two of the three extents positive
                    let pos = [ext.x, ext.y, ext.z].iter().filter(|&&e| e > 0.01).count();
                    if pos >= 2 && ext.min_element() > -0.001 && b.pieces[a.0].0 != b.pieces[b2.0].0 && seen.insert((a.0.min(b2.0), a.0.max(b2.0))) {
                        if want != "ALL" {
                            let bb = |k: usize| { let m = &b.pieces[k].1; let Some(VertexAttributeValues::Float32x3(p)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else { return (Vec3::ZERO, Vec3::ZERO, 0) }; let (mut lo, mut hi) = (Vec3::splat(1e9), Vec3::splat(-1e9)); for v in p { lo = lo.min(Vec3::from(*v)); hi = hi.max(Vec3::from(*v)); } (lo, hi, p.len()) };
                            eprintln!("parts {} {:?} {:.2?} and {} {:?} {:.2?} at {:.2?}", a.0, b.pieces[a.0].0, bb(a.0), b2.0, b.pieces[b2.0].0, bb(b2.0), (lo + hi) * 0.5);
                        }
                        let (m0, m1) = (b.pieces[a.0].0, b.pieces[b2.0].0);
                        *kinds.entry((m0, m1)).or_default() += 1;
                        if want == "ALL" && kinds[&(m0, m1)] == 1 {
                            eprintln!("first {:?}/{:?} at {} {:.2?}", m0, m1, st.name, (lo + hi) * 0.5);
                        }
                    }
                }
            }
        }
        }
        eprintln!("stations {} kinds {:?}", all.len(), kinds);
    }
}

#[cfg(test)]
mod port_count {
    use super::*;

    /// every station in the galaxy has at least MIN_PORTS docking ports
    #[test]
    fn every_station_has_enough_ports() {
        let g = game_core::galaxy::generate_galaxy(game_core::galaxy::GALAXY_SEED);
        let mut hist: HashMap<usize, usize> = HashMap::new();
        let mut short = Vec::new();
        for s in &g.systems {
            for st in game_core::galaxy::generate_system(s).stations {
                let n = Builder::build(st.seed, st.size()).ports.len();
                *hist.entry(n).or_default() += 1;
                if n < MIN_PORTS {
                    short.push((st.name.clone(), n, st.size()));
                }
            }
        }
        let mut h: Vec<_> = hist.into_iter().collect();
        h.sort();
        eprintln!("ports: {h:?}");
        assert!(short.is_empty(), "{} stations short: {:?}", short.len(), &short[..short.len().min(10)]);
    }
}

