//! Ship classes: ten cargo ships in the
//! manner of real modern spacecraft (original designs). Each cargo ship is
//! a crew capsule at the nose (a blunt cone with a nose cap, windows and
//! thruster pods), a trunk (power comes from a fusion reactor: no solar
//! panels), then for the
//! bigger ones an open truss spine carrying shipping containers, and a
//! propulsion module: propellant tanks round the spine, a thrust plate and
//! a cluster of engine bells.
//!
//! The numbers also give what the game needs to know: how much cargo the
//! ship carries, how far ahead of its centre its docking probe reaches,
//! and the spheres it bumps into things with.

use std::sync::LazyLock;

/// a cargo container: across, and long, m
pub const CONTAINER_W: f32 = 1.25;
pub const CONTAINER_L: f32 = 3.0;
/// the gap between neighbouring containers, m
const CONTAINER_GAP: f32 = 0.05;
/// one rack layer along the spine, m: two containers deep
pub const LAYER: f32 = 6.6;
const DEEP: usize = 2;
/// tonnes a container carries, and the trunk
const CONTAINER_T: u32 = 1;
const TRUNK_T: u32 = 4;
/// the share of its price the shipyard gives for a ship in part exchange
const TRADE_IN: f64 = 0.8;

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
    /// in the manner of Soyuz: a round orbital module at the nose, then a
    /// bell-shaped descent module
    Soyuz,
    /// a big spherical command module with a row of windows at the front,
    /// on a narrow neck (a nod to the deep-space ships of 1960s film)
    Sphere,
}

impl CapsuleKind {
    /// its length along the ship, for a base radius `r`
    pub fn height(self, r: f32) -> f32 {
        self.shape_height(r) + self.bay_extra(r)
    }

    /// its length without the straight section the drone rides on
    fn shape_height(self, r: f32) -> f32 {
        match self {
            CapsuleKind::Blunt => 1.1 * r + 0.35,
            CapsuleKind::Tall => 1.45 * r + 0.6,
            CapsuleKind::Dome => 1.4 * r,
            CapsuleKind::Faceted => 1.0 * r + 0.3,
            CapsuleKind::Soyuz => 2.3 * r + 0.25,
            CapsuleKind::Sphere => 2.0 * r + 0.3,
        }
    }

    /// How much longer the capsule is made so the mining drone fits on a
    /// straight stretch of it: the cones and the Soyuz descent module get
    /// a cylindrical section before the heat shield; the domed module's
    /// cylinder is lengthened to clear its ring of windows; the sphere has
    /// room at its equator.
    pub fn bay_extra(self, r: f32) -> f32 {
        match self {
            CapsuleKind::Blunt | CapsuleKind::Tall | CapsuleKind::Faceted | CapsuleKind::Soyuz => DRONE_BAY,
            CapsuleKind::Dome => (DRONE_BAY + dome_ring_clear(r) - (0.8 * r - 0.05)).max(0.0),
            CapsuleKind::Sphere => 0.0,
        }
    }

    /// how far the heat shield starts before the capsule's end
    pub fn shield_inset(self) -> f32 {
        match self {
            CapsuleKind::Blunt | CapsuleKind::Faceted => 0.12,
            CapsuleKind::Tall | CapsuleKind::Soyuz => 0.1,
            CapsuleKind::Dome => 0.05,
            CapsuleKind::Sphere => 0.0,
        }
    }

    /// the trunk's radius behind it, as a share of the capsule's
    pub fn trunk_share(self) -> f32 {
        match self {
            CapsuleKind::Sphere => 0.42,
            CapsuleKind::Soyuz => 0.9,
            _ => 0.97,
        }
    }

    /// does it end in a heat shield (a capsule that comes home)?
    pub fn shielded(self) -> bool {
        self != CapsuleKind::Sphere
    }
}

/// the straight stretch of capsule the mining drone needs, m (its feet
/// span 2.8 m along the ship)
pub const DRONE_BAY: f32 = 3.3;

/// on the domed module, from the top of its cylinder to clear of its
/// ring of windows, m
pub fn dome_ring_clear(r: f32) -> f32 {
    0.6 * r / 2.0 + 0.15
}

/// Where the mining drone rides on a capsule: along the ship (z), how far
/// out, and round the axis (radians from +X).
#[derive(Clone, Copy, Debug)]
pub struct Bay {
    pub z: f32,
    pub radius: f32,
    pub angle: f32,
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
    /// the spine a tube ringed with vertebrae, not an open truss
    pub vertebrae: bool,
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
    /// how much the capsule was lengthened for the drone
    pub bay_extra: f32,
}

impl Freighter {
    pub fn containers(&self) -> usize {
        self.layers * self.per_layer()
    }

    pub fn per_layer(&self) -> usize {
        self.slot_offsets().len()
    }

    /// containers across the spine, each way: a grid of this many, less
    /// the middle 2 x 2 the spine runs through
    fn grid(&self) -> usize {
        if self.ring { 6 } else { 4 }
    }

    /// The order the racks fill in, as (layer, slot): from the front layer
    /// back, each layer front row first, close to the spine first, each
    /// container followed by the one opposite it, so the load stays
    /// balanced. Slots are numbered as `slot_offsets` lists them.
    pub fn fill_order(&self) -> Vec<(usize, usize)> {
        let slots = self.slot_offsets();
        // the front row's slots (the rows behind repeat them)
        let per_row = slots.len() / DEEP;
        // one of each opposite pair, inner ones first, round the spine
        let mut half: Vec<usize> = (0..per_row).filter(|&i| (slots[i].0, slots[i].1) > (-slots[i].0, -slots[i].1)).collect();
        let key = |i: usize| {
            let (x, y, _) = slots[i];
            (x.abs().max(y.abs()), y.atan2(x))
        };
        half.sort_by(|&a, &b| key(a).partial_cmp(&key(b)).unwrap());
        let opposite = |i: usize| {
            let (x, y, z) = slots[i];
            slots[..per_row].iter().position(|s| (s.0 + x).abs() < 1e-3 && (s.1 + y).abs() < 1e-3 && (s.2 - z).abs() < 1e-3).unwrap()
        };
        let row: Vec<usize> = half.iter().flat_map(|&i| [i, opposite(i)]).collect();
        (0..self.layers)
            .flat_map(|l| (0..DEEP).flat_map(move |d| (0..per_row).map(move |k| (l, d, k))))
            .map(|(l, d, k)| (l, d * per_row + row[k]))
            .collect()
    }

    /// The racks' slots in a layer: across the spine (x, y) and along it
    /// from the layer's middle (z), m; row by row, front row first.
    pub fn slot_offsets(&self) -> Vec<(f32, f32, f32)> {
        let n = self.grid();
        let pitch = CONTAINER_W + CONTAINER_GAP;
        let at = |i: usize| (i as f32 - (n as f32 - 1.0) * 0.5) * pitch;
        let mid = |i: usize| i == n / 2 - 1 || i == n / 2;
        (0..DEEP)
            .flat_map(|d| {
                let z = (d as f32 - (DEEP as f32 - 1.0) * 0.5) * (CONTAINER_L + 0.3);
                (0..n).flat_map(move |i| (0..n).map(move |j| (i, j))).filter(move |&(i, j)| !(mid(i) && mid(j))).map(move |(i, j)| (at(i), at(j), z))
            })
            .collect()
    }

    /// Where the mining drone rides: the middle of the capsule's straight
    /// section (on a flat panel of the faceted one), or the sphere's
    /// equator.
    pub fn drone_bay(&self) -> Bay {
        let lay = self.layout();
        let r = self.capsule_r;
        let k = self.capsule;
        let end = lay.capsule_end - k.shield_inset();
        match k {
            CapsuleKind::Sphere => Bay { z: lay.nose + r, radius: r, angle: 0.0 },
            CapsuleKind::Dome => {
                let top = lay.nose + 0.6 * r + dome_ring_clear(r);
                Bay { z: (top + end) * 0.5, radius: r, angle: 0.0 }
            }
            CapsuleKind::Faceted => {
                let eighth = std::f32::consts::PI / 8.0;
                Bay { z: end - DRONE_BAY * 0.5, radius: r * eighth.cos(), angle: eighth }
            }
            _ => Bay { z: end - DRONE_BAY * 0.5, radius: r, angle: 0.0 },
        }
    }

    /// half the racks' width, m
    pub fn rack_half(&self) -> f32 {
        self.grid() as f32 * 0.5 * (CONTAINER_W + CONTAINER_GAP)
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
        } else {
            self.rack_half() + 0.1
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
            bay_extra: self.capsule.bay_extra(r),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Design {
    Freighter(Freighter),
}

#[derive(Clone, Debug)]
pub struct ShipClass {
    pub name: &'static str,
    /// what sort of ship it is, e.g. "bulk carrier"
    pub kind: &'static str,
    pub design: Design,
    /// tonnes of cargo
    pub capacity: u32,
    /// from the ship's centre to the tip of its docking probe, m
    pub nose: f64,
    /// spheres along its length (z, radius), for collisions
    pub spheres: Vec<(f64, f32)>,
    pub length: f32,
    /// tonnes empty
    pub dry_t: f64,
    /// what the engines and thrusters do for the ship empty; the forces are
    /// fixed, so with cargo aboard it all goes in proportion slower
    empty: Perf,
}

/// How a ship flies: its accelerations at its present mass.
#[derive(Clone, Copy, Debug)]
pub struct Perf {
    /// main engine, and retro thrusters, m/s^2
    pub main: f64,
    pub retro: f64,
    /// the attitude thrusters' push sideways (docking), m/s^2
    pub rcs: f64,
    /// angular acceleration, rad/s^2, and the turn rate the pilot allows
    pub ang: f64,
    pub turn_rate: f64,
}

/// The turn rate a pilot allows with angular acceleration `ang`: what the
/// thrusters can stop in a third of a radian, up to 1.2 rad/s (times
/// `limit_k`: better thrusters, a higher limit).
pub fn turn_rate(ang: f64, limit_k: f64) -> f64 {
    (2.0 * ang * 0.35).sqrt().min(1.2 * limit_k)
}

impl ShipClass {
    /// How the ship flies with `cargo_t` tonnes aboard. Force over mass:
    /// thrust and the thrusters' torque are fixed, the mass (and with it the
    /// moment of inertia, the cargo riding along the ship) grows with the
    /// load. The turn rate allowed is what the thrusters can stop in a
    /// third of a radian.
    pub fn perf(&self, cargo_t: u32) -> Perf {
        let k = self.dry_t / (self.dry_t + cargo_t as f64);
        let ang = self.empty.ang * k;
        Perf {
            main: self.empty.main * k,
            retro: self.empty.retro * k,
            rcs: self.empty.rcs * k,
            ang,
            turn_rate: turn_rate(ang, 1.0),
        }
    }

    /// what the shipyard asks for it, cr: by its hold and its size,
    /// rounded to a hundred
    pub fn price(&self) -> i64 {
        let raw = 1_500.0 + self.capacity as f64 * 180.0 + self.dry_t * 40.0;
        ((raw / 100.0).round() * 100.0) as i64
    }

    /// what the shipyard gives for it in part exchange, cr
    pub fn trade_in(&self) -> i64 {
        ((self.price() as f64 * TRADE_IN / 100.0).round() * 100.0) as i64
    }

    /// External slots, for the mining drone, missile bays and point
    /// defence: three on the smallest ships, up to six on the biggest.
    pub fn external_slots(&self) -> usize {
        match self.dry_t {
            m if m < 40.0 => 3,
            m if m < 100.0 => 4,
            m if m < 180.0 => 5,
            _ => 6,
        }
    }

    /// How much the hull stands, in warhead points: a hit takes this
    /// share of its integrity off, warhead over strength. Bigger ships
    /// are stronger, but not in proportion to their mass.
    pub fn hull_strength(&self) -> f64 {
        12.0 * self.dry_t.sqrt()
    }

    /// tonnes, with `cargo_t` aboard
    pub fn mass(&self, cargo_t: u32) -> f64 {
        self.dry_t + cargo_t as f64
    }

    /// How many containers ride on the spine with `tonnes` aboard: one for
    /// every tonne, so any cargo shows; the trunk's 4 t is the last to
    /// fill, once the racks are full.
    pub fn containers_loaded(&self, tonnes: u32) -> usize {
        match &self.design {
            Design::Freighter(f) => (tonnes.div_ceil(CONTAINER_T) as usize).min(f.containers()),
        }
    }
}

fn freighter(name: &'static str, kind: &'static str, f: Freighter) -> ShipClass {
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
    // Empty mass grows with the square of the length (a hull of the same
    // build, scaled up), from about 20 t for an 11 m runner. Bigger ships
    // have bigger engines and thrusters, but not quite in proportion: empty,
    // the smallest pulls 3 g, the biggest a bit under 1.5 g, and turns
    // five times more slowly.
    // (by the hull as it was before the capsules grew a section for the
    // mining drone: a light pressure shell, so masses and performance stay
    // as they were)
    let hull = (lay.length - lay.bay_extra) as f64;
    let s = ((hull - 11.0) / 40.0).clamp(0.0, 1.0);
    let dry_t = (20.0 * (hull / 11.0).powi(2)).round();
    let main = 30.0 - 16.0 * s;
    let empty = Perf {
        main,
        retro: main * 0.1,
        rcs: 2.5 - 1.3 * s,
        ang: 3.5 * (1.0 - 0.8 * s),
        turn_rate: 1.2,
    };
    ShipClass {
        name,
        kind,
        dry_t,
        empty,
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
        vertebrae: false,
    };
    let olive = [0.5, 0.55, 0.45];
    let classes = vec![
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
        // Soyuz-like: orbital module, descent module, a service module
        freighter("Sokol", "courier", Freighter { capsule: CapsuleKind::Soyuz, capsule_r: 1.6, trunk_len: 3.0, paint: olive, accent: [0.85, 0.85, 0.82], ..base.clone() }),
        freighter("Mayak", "small freighter", Freighter { capsule: CapsuleKind::Soyuz, capsule_r: 1.8, trunk_len: 3.2, layers: 1, tanks: 4, spherical: true, engines: 2, paint: olive, accent: [0.85, 0.85, 0.82], ..base.clone() }),
        // a big sphere on a long ringed spine, the engines far astern
        freighter("Odyssey", "deep-space freighter", Freighter { capsule: CapsuleKind::Sphere, capsule_r: 3.2, trunk_len: 2.0, layers: 4, tanks: 0, engines: 3, radiators: true, vertebrae: true, accent: [0.2, 0.2, 0.22], ..base.clone() }),
    ];
    // smallest first: the NPC fleets pick by size
    let mut classes = classes;
    classes.sort_by_key(|c| c.capacity);
    classes
});


#[cfg(test)]
mod tests {
    use super::*;

    /// Every rack slot is filled once, and the load stays balanced: each
    /// container is followed by the one opposite it.
    #[test]
    fn racks_fill_balanced() {
        for c in CLASSES.iter() {
            let Design::Freighter(f) = &c.design;
            let order = f.fill_order();
            assert_eq!(order.len(), f.containers(), "{}", c.name);
            let set: std::collections::HashSet<_> = order.iter().collect();
            assert_eq!(set.len(), order.len(), "{}", c.name);
            let slots = f.slot_offsets();
            for pair in order.chunks(2) {
                let (a, b) = (slots[pair[0].1], slots[pair[1].1]);
                assert!((a.0 + b.0).abs() < 1e-3 && (a.1 + b.1).abs() < 1e-3, "{}", c.name);
            }
        }
    }
}
