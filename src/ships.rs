//! Ship classes: the old Apollo-style capsule, and ten cargo ships in the
//! manner of real modern spacecraft (original designs). Each cargo ship is
//! a crew capsule at the nose (a blunt cone with a nose cap, windows and
//! thruster pods), a trunk with body-mounted solar cells, then for the
//! bigger ones an open truss spine carrying shipping containers, and a
//! propulsion module: propellant tanks round the spine, a thrust plate and
//! a cluster of engine bells.
//!
//! The numbers also give what the game needs to know: how much cargo the
//! ship carries, how far ahead of its centre its docking probe reaches,
//! and the spheres it bumps into things with.

use std::sync::LazyLock;

/// a shipping container: across, and long, m
pub const CONTAINER_W: f32 = 2.5;
pub const CONTAINER_L: f32 = 6.1;
/// one rack layer along the spine, m
pub const LAYER: f32 = 6.6;
/// tonnes a container carries, and the trunk
const CONTAINER_T: u32 = 8;
const TRUNK_T: u32 = 4;

/// The crew capsule's style.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapsuleKind {
    /// a blunt, gently sloping cone under a nose cap, windows in its side
    Blunt,
    /// a taller, steeper cone with a docking tunnel on top
    Tall,
    /// a cylindrical crew module with a domed nose and a ring of windows
    Dome,
    /// an eight-sided frustum of flat panels
    Faceted,
}

impl CapsuleKind {
    /// its length along the ship, for a base radius `r`
    pub fn height(self, r: f32) -> f32 {
        match self {
            CapsuleKind::Blunt => 1.1 * r + 0.35,
            CapsuleKind::Tall => 1.45 * r + 0.6,
            CapsuleKind::Dome => 1.4 * r,
            CapsuleKind::Faceted => 1.0 * r + 0.3,
        }
    }
}

/// A cargo ship's design.
#[derive(Clone, Debug)]
pub struct Freighter {
    /// the crew capsule's base radius, m (the trunk matches it)
    pub capsule_r: f32,
    pub capsule: CapsuleKind,
    pub trunk_len: f32,
    /// rack layers along the spine (0: no spine, cargo in the trunk)
    pub layers: usize,
    /// each layer a ring of eight containers round the spine (else 2 x 2)
    pub ring: bool,
    /// propellant tanks round the spine, spheres or cylinders
    pub tanks: usize,
    pub spherical: bool,
    pub engines: usize,
    pub radiators: bool,
    pub paint: [f32; 3],
    pub accent: [f32; 3],
}

/// Where a freighter's parts lie along it (z, nose first, from -length/2).
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub length: f32,
    pub nose: f32,
    pub capsule_end: f32,
    pub trunk_end: f32,
    pub spine_end: f32,
    pub prop_end: f32,
    pub tank_r: f32,
    pub bell_r: f32,
    pub bell_len: f32,
    /// half the widest part's width
    pub half_width: f32,
}

impl Freighter {
    pub fn containers(&self) -> usize {
        self.layers * self.per_layer()
    }

    pub fn per_layer(&self) -> usize {
        if self.ring { 8 } else { 4 }
    }

    /// The order racks are filled in, as (layer, slot): from the front
    /// layer back, each layer opposite sides in turn, so the load stays
    /// balanced. Slots are numbered as `slot_offsets` lists them.
    pub fn fill_order(&self) -> Vec<(usize, usize)> {
        // slots: 2 x 2 as (-,-) (-,+) (+,-) (+,+); the ring as the 3 x 3
        // grid without its middle, row by row
        let order: &[usize] = if self.ring { &[1, 6, 3, 4, 0, 7, 2, 5] } else { &[0, 3, 1, 2] };
        (0..self.layers).flat_map(|l| order.iter().map(move |&s| (l, s))).collect()
    }

    /// The racks' slots across the spine (x, y), m.
    pub fn slot_offsets(&self) -> Vec<(f32, f32)> {
        if self.ring {
            let o = [-(CONTAINER_W + 0.05), 0.0, CONTAINER_W + 0.05];
            o.iter().flat_map(|&a| o.iter().map(move |&b| (a, b))).filter(|&(a, b)| a != 0.0 || b != 0.0).collect()
        } else {
            let o = [-(CONTAINER_W * 0.5 + 0.05), CONTAINER_W * 0.5 + 0.05];
            o.iter().flat_map(|&a| o.iter().map(move |&b| (a, b))).collect()
        }
    }

    pub fn layout(&self) -> Layout {
        let r = self.capsule_r;
        let capsule_h = self.capsule.height(r);
        let spine = if self.layers > 0 { self.layers as f32 * LAYER + 1.0 } else { 0.0 };
        let tank_r = if self.spherical { r * 0.55 } else { r * 0.42 };
        let prop = if self.tanks == 0 {
            // a compact service section
            2.2
        } else if self.spherical {
            tank_r * 2.0 + 1.6
        } else {
            6.6
        };
        let bell_r = match self.engines {
            1 => r * 0.62,
            2 | 3 => r * 0.4,
            4 => r * 0.36,
            _ => r * 0.27,
        };
        let bell_len = bell_r * 2.2;
        let length = capsule_h + self.trunk_len + spine + prop + bell_len;
        let nose = -length * 0.5;
        let capsule_end = nose + capsule_h;
        let trunk_end = capsule_end + self.trunk_len;
        let spine_end = trunk_end + spine;
        let prop_end = spine_end + prop;
        let rack = if self.layers == 0 {
            0.0
        } else if self.ring {
            CONTAINER_W * 1.5 + 0.2
        } else {
            CONTAINER_W + 0.15
        };
        let tanks = if self.tanks > 0 { 0.9 + tank_r * 2.0 } else { 0.0 };
        Layout {
            length,
            nose,
            capsule_end,
            trunk_end,
            spine_end,
            prop_end,
            tank_r,
            bell_r,
            bell_len,
            half_width: r.max(rack).max(tanks),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Design {
    Capsule,
    Freighter(Freighter),
}

#[derive(Clone, Debug)]
pub struct ShipClass {
    pub name: &'static str,
    pub role: &'static str,
    pub design: Design,
    /// tonnes of cargo
    pub capacity: u32,
    /// from the ship's centre to the tip of its docking probe, m
    pub nose: f64,
    /// spheres along its length (z, radius), for collisions
    pub spheres: Vec<(f64, f32)>,
    pub length: f32,
}

impl ShipClass {
    /// How many containers ride on the spine with `tonnes` aboard: the
    /// trunk fills first, then a container for every 8 t or part of it.
    pub fn containers_loaded(&self, tonnes: u32) -> usize {
        match &self.design {
            Design::Capsule => 0,
            Design::Freighter(f) => (tonnes.saturating_sub(TRUNK_T).div_ceil(CONTAINER_T) as usize).min(f.containers()),
        }
    }
}

fn freighter(name: &'static str, role: &'static str, f: Freighter) -> ShipClass {
    let lay = f.layout();
    let probe = 0.5;
    let r = lay.half_width * 1.05;
    let n = ((lay.length / (r * 1.4)).ceil() as usize).max(2);
    let spheres = (0..n)
        .map(|k| {
            let z = lay.nose + r * 0.8 + (lay.length - r * 1.6) * k as f32 / (n - 1) as f32;
            (z as f64, r)
        })
        .collect();
    ShipClass {
        name,
        role,
        capacity: TRUNK_T + f.containers() as u32 * CONTAINER_T,
        nose: (lay.length * 0.5 + probe) as f64,
        spheres,
        length: lay.length,
        design: Design::Freighter(f),
    }
}

pub static CLASSES: LazyLock<Vec<ShipClass>> = LazyLock::new(|| {
    let white = [0.88, 0.88, 0.87];
    let grey = [0.62, 0.64, 0.66];
    let base = Freighter {
        capsule_r: 2.0,
        capsule: CapsuleKind::Blunt,
        trunk_len: 3.0,
        layers: 0,
        ring: false,
        tanks: 0,
        spherical: false,
        engines: 1,
        radiators: false,
        paint: white,
        accent: [0.1, 0.1, 0.12],
    };
    vec![
        ShipClass {
            name: "Capsule",
            role: "command and service module",
            design: Design::Capsule,
            capacity: 20,
            nose: 4.3,
            spheres: vec![(-3.3, 1.0), (0.0, 2.1), (3.0, 2.05), (6.6, 1.4)],
            length: 12.6,
        },
        freighter("Skiff", "light cargo runner", Freighter { capsule: CapsuleKind::Blunt, capsule_r: 1.9, trunk_len: 3.4, ..base.clone() }),
        freighter("Mule", "small freighter", Freighter { capsule: CapsuleKind::Tall, layers: 1, tanks: 2, ..base.clone() }),
        freighter("Dart", "fast courier", Freighter { capsule: CapsuleKind::Faceted, capsule_r: 1.9, layers: 1, tanks: 4, engines: 4, accent: [0.75, 0.2, 0.1], ..base.clone() }),
        freighter("Drayman", "freighter", Freighter { capsule: CapsuleKind::Dome, capsule_r: 2.1, layers: 2, tanks: 2, engines: 3, ..base.clone() }),
        freighter("Tanker", "long-range freighter", Freighter { capsule: CapsuleKind::Blunt, capsule_r: 2.1, layers: 1, tanks: 6, spherical: true, engines: 3, accent: [0.8, 0.55, 0.1], ..base.clone() }),
        freighter("Carrack", "medium freighter", Freighter { capsule: CapsuleKind::Faceted, capsule_r: 2.2, layers: 3, tanks: 4, engines: 3, radiators: true, ..base.clone() }),
        freighter("Barge", "bulk carrier", Freighter { capsule: CapsuleKind::Tall, capsule_r: 2.4, layers: 2, ring: true, tanks: 4, spherical: true, engines: 4, paint: grey, ..base.clone() }),
        freighter("Hauler", "heavy freighter", Freighter { capsule: CapsuleKind::Dome, capsule_r: 2.5, trunk_len: 3.5, layers: 3, ring: true, tanks: 4, engines: 4, radiators: true, accent: [0.15, 0.3, 0.6], ..base.clone() }),
        freighter("Leviathan", "bulk carrier", Freighter { capsule: CapsuleKind::Faceted, capsule_r: 2.7, trunk_len: 4.0, layers: 4, ring: true, tanks: 6, spherical: true, engines: 6, radiators: true, paint: grey, ..base.clone() }),
        freighter("Colossus", "super freighter", Freighter { capsule: CapsuleKind::Dome, capsule_r: 3.0, trunk_len: 4.5, layers: 5, ring: true, tanks: 6, engines: 6, radiators: true, accent: [0.6, 0.12, 0.1], ..base.clone() }),
    ]
});
