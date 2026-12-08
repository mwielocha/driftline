//! Ship classes, each built from modules (original designs in the manner
//! of real spacecraft): a crew cabin at the nose, a container rod behind
//! it, and an engine section at the stern.
//!
//! - The **cabin** is round, of one of several kinds (`Cabin`), and long
//!   enough for its upgrade ports: rows of three round its port section
//!   (starboard, port and keel; the top is left for the railgun and the
//!   antennas), as many as the class has external slots.
//! - The **rod** is a spar of segments, each a container long; each
//!   carries `racks` containers round it (a pair, a cross, a ring or a
//!   grid). Every container carries `CONTAINER_T`; the class's `load`
//!   sets how many containers, and they how many segments.
//! - The **engine section** holds the propellant tanks round its core and
//!   the thrust frame, and its engines are what the ship has fitted
//!   (ship_model.rs): each of its `clusters` one bell for Mk1 engines, two
//!   for Mk2, three for Mk3.
//!
//! Everything about a class's look comes from its `ShipSpec`, which is
//! here to be tinkered with; the numbers the game needs (its hold, its
//! length, its mass, how it flies, how far ahead its docking probe
//! reaches, the spheres it bumps into things with) are worked out from it.

use std::sync::LazyLock;

/// a cargo container: across, and long, m
pub const CONTAINER_W: f32 = 1.25;
pub const CONTAINER_L: f32 = 3.0;
/// the gap between neighbouring containers, m
const CONTAINER_GAP: f32 = 0.05;
/// one rod segment, m: a container long, with room for its collar
pub const SEGMENT: f32 = CONTAINER_L + 0.6;
/// tonnes a container carries (every one the same), and the cabin's own
/// hold
pub const CONTAINER_T: u32 = 2;
/// a capsule's own hold, t: a freighter's none (it carries all in its
/// containers); a warship's (it has no racks) by the capsule's size
fn cabin_t(s: &ShipSpec) -> u32 {
    if s.role == Role::Cargo { 0 } else { (1.5 * s.cabin_r * s.cabin_r).round() as u32 }
}
/// the share of its price the shipyard gives for a ship in part exchange
const TRADE_IN: f64 = 0.8;
/// along the cabin's port section: a row of ports every this many m (a
/// missile rack is 3.2 m long), with this much to spare at either end
pub const PORT_PITCH: f32 = 3.6;
const PORT_MARGIN: f32 = 0.5;
/// the most external slots a ship has
pub const MAX_PORTS: usize = 6;

/// The crew cabin's kind. All round: balls, domes and drums.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cabin {
    /// in the manner of Soyuz: a round orbital module at the nose, then the
    /// bell-shaped descent module widening to the port section
    Soyuz,
    /// a long pill: a drum with a domed nose, portholes round it
    Pill,
    /// two balls on a short neck, the second running into the port section
    TwinBall,
    /// a big ball (a command sphere with a row of windows across its
    /// front), the port section behind it on a narrower drum
    Sphere,
    /// a warship's: a long drum under a pointed (ogive) nose, slit windows,
    /// armour bands
    Ogive,
}

impl Cabin {
    /// from the nose to where the port section starts, for a radius `r`
    pub fn nose_len(self, r: f32) -> f32 {
        match self {
            Cabin::Soyuz => 2.25 * r + 0.25,
            Cabin::Pill => 0.9 * r,
            Cabin::TwinBall => 2.25 * r + 0.25,
            Cabin::Sphere => 1.44 * r,
            Cabin::Ogive => 1.7 * r,
        }
    }

    /// the port section's radius
    pub fn section_r(self, r: f32) -> f32 {
        match self {
            Cabin::TwinBall => 0.85 * r,
            Cabin::Sphere => 0.9 * r,
            _ => r,
        }
    }

    /// the widest the nose gets
    pub fn nose_r(self, r: f32) -> f32 {
        match self {
            Cabin::TwinBall => 0.85 * r,
            _ => r,
        }
    }
}

/// How the containers sit round each rod segment, seen down the rod: a
/// pair either side; a cross; or a square grid with its middle left for
/// the rod (n x n, less the middle m x m).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Racks {
    None,
    Pair,
    Cross,
    Grid(usize, usize),
}

impl Racks {
    /// the containers' places round a segment (across the rod, x and y)
    pub fn places(self, rod_r: f32) -> Vec<(f32, f32)> {
        let d = rod_r + CONTAINER_W * 0.5 + 0.15;
        match self {
            Racks::None => vec![],
            Racks::Pair => vec![(d, 0.0), (-d, 0.0)],
            Racks::Cross => {
                // (far enough out that neighbours' corners clear)
                let d = d.max(CONTAINER_W + CONTAINER_GAP);
                vec![(d, 0.0), (0.0, d), (-d, 0.0), (0.0, -d)]
            }
            Racks::Grid(n, m) => {
                let pitch = CONTAINER_W + CONTAINER_GAP;
                let at = |i: usize| (i as f32 - (n as f32 - 1.0) * 0.5) * pitch;
                let hole = |i: usize| m > 0 && i >= (n - m) / 2 && i < (n - m) / 2 + m;
                (0..n).flat_map(|i| (0..n).map(move |j| (i, j))).filter(|&(i, j)| !(hole(i) && hole(j))).map(|(i, j)| (at(i), at(j))).collect()
            }
        }
    }
}

/// What a ship is for: hauling, or fighting (more ports for weapons, an
/// armoured hull, stronger engines; the traffic's are always armed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Cargo,
    /// (warships carry no cargo containers: their rods are bare)
    Military,
}

/// A ship class's build: everything its model and its figures come from.
#[derive(Clone, Debug)]
pub struct ShipSpec {
    pub cabin: Cabin,
    /// the cabin's radius, m
    pub cabin_r: f32,
    /// its upgrade ports: external slots for drones, missile bays, point
    /// defence and the railgun (at most `MAX_PORTS`)
    pub ports: usize,
    /// the most it carries, t: the cabin's hold, and the rest in
    /// containers of `CONTAINER_T` each, as many as that takes; the rod
    /// as long as it takes to carry them (`segments()`)
    pub load: u32,
    /// a rod with no containers (a warship's): its bare segments
    pub segments: usize,
    pub racks: Racks,
    pub rod_r: f32,
    /// propellant tanks round the engine section's core, spheres or drums
    pub tanks: usize,
    pub spherical: bool,
    /// engine clusters at the stern (each of one to three bells, by the
    /// engines' mark)
    pub clusters: usize,
    /// radiator panels off the engine section
    pub radiators: bool,
    /// straight antennas sticking out of the cabin and the engine section
    pub antennas: usize,
    /// the hull's colour, and the bands and trim
    pub paint: [f32; 3],
    pub accent: [f32; 3],
    pub role: Role,
    /// how much stronger than a freighter's its hull is
    pub armour: f64,
    /// the engines the traffic's ships of the class have (their mark)
    pub stock_engines: u8,
}

/// Where a ship's parts lie along it (z, nose first, from -length/2).
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub length: f32,
    pub nose: f32,
    /// the cabin's port section: from, to
    pub ports_from: f32,
    pub ports_to: f32,
    /// the cabin's end (the rod starts there)
    pub capsule_end: f32,
    pub trunk_end: f32,
    /// the rod's end, and the engine section's
    pub spine_end: f32,
    pub prop_end: f32,
    pub tank_r: f32,
    pub core_r: f32,
    /// one Mk1 engine's bell (the largest), and the clusters' ring
    pub bell_r: f32,
    pub bell_len: f32,
    pub cluster_ring: f32,
    /// half the widest part's width
    pub half_width: f32,
}

impl ShipSpec {
    /// containers round each rod segment
    pub fn per_segment(&self) -> usize {
        self.racks.places(self.rod_r).len()
    }

    /// containers it carries: as many as its load takes, every segment
    /// of the rod full (none left with gaps in its racks)
    pub fn containers(&self) -> usize {
        match self.per_segment() {
            0 => 0,
            n => (self.load.div_ceil(CONTAINER_T) as usize).div_ceil(n) * n,
        }
    }

    /// the rod's segments: as many as its containers fill; a warship's
    /// spine, as long as built
    pub fn segments(&self) -> usize {
        match self.per_segment() {
            0 => self.segments,
            n => self.containers() / n,
        }
    }

    /// rows of ports along the port section
    pub fn port_rows(&self) -> usize {
        self.ports.clamp(1, MAX_PORTS).div_ceil(3)
    }

    /// The order the racks fill in, as (segment, place): from the front
    /// segment back, each close to the rod first, each container followed
    /// by the one opposite it, so the load stays balanced.
    pub fn fill_order(&self) -> Vec<(usize, usize)> {
        let places = self.racks.places(self.rod_r);
        let mut half: Vec<usize> = (0..places.len()).filter(|&i| (places[i].0, places[i].1) > (-places[i].0, -places[i].1)).collect();
        let key = |i: usize| {
            let (x, y) = places[i];
            (x.abs().max(y.abs()), y.atan2(x))
        };
        half.sort_by(|&a, &b| key(a).partial_cmp(&key(b)).unwrap());
        let opposite = |i: usize| {
            let (x, y) = places[i];
            places.iter().position(|p| (p.0 + x).abs() < 1e-3 && (p.1 + y).abs() < 1e-3).unwrap()
        };
        let row: Vec<usize> = half.iter().flat_map(|&i| [i, opposite(i)]).collect();
        (0..self.segments()).flat_map(|s| row.iter().map(move |&k| (s, k))).take(self.containers()).collect()
    }

    /// half the racks' width, m (the rod's, with none)
    pub fn rack_half(&self) -> f32 {
        self.racks.places(self.rod_r).iter().map(|&(x, y)| x.abs().max(y.abs())).fold(0.0, f32::max) + if self.per_segment() > 0 { CONTAINER_W * 0.5 } else { self.rod_r }
    }

    /// segment `s`'s middle along the ship
    pub fn segment_z(&self, s: usize) -> f32 {
        self.layout().capsule_end + 0.2 + SEGMENT * (s as f32 + 0.5)
    }

    pub fn layout(&self) -> Layout {
        let r = self.cabin_r;
        let nose_len = self.cabin.nose_len(r);
        let sr = self.cabin.section_r(r);
        let ports_len = self.port_rows() as f32 * PORT_PITCH + 2.0 * PORT_MARGIN;
        let aft_len = 0.55 * sr;
        let rod = if self.segments() > 0 { self.segments() as f32 * SEGMENT + 0.4 } else { 0.8 };
        let tank_r = if self.spherical { r * 0.5 } else { r * 0.38 };
        let core_r = if self.tanks == 0 { r * 0.85 } else { r * 0.45 };
        let prop = if self.tanks == 0 {
            2.4
        } else if self.spherical {
            tank_r * 2.0 + 1.4
        } else {
            5.6
        };
        let bell_r = match self.clusters {
            0 | 1 => r * 0.6,
            2 => r * 0.42,
            3 => r * 0.36,
            4 => r * 0.32,
            _ => r * 0.26,
        };
        let bell_len = bell_r * 2.3;
        let cluster_ring = if self.clusters <= 1 { 0.0 } else { (core_r * 0.9).max(bell_r * 1.2 / (std::f32::consts::PI / self.clusters as f32).sin()) };
        let length = nose_len + ports_len + aft_len + rod + prop + bell_len;
        let nose = -length * 0.5;
        let ports_from = nose + nose_len;
        let ports_to = ports_from + ports_len;
        let capsule_end = ports_to + aft_len;
        let spine_end = capsule_end + rod;
        let prop_end = spine_end + prop;
        let tanks = if self.tanks > 0 { core_r + 0.25 + tank_r * 2.0 } else { 0.0 };
        Layout {
            length,
            nose,
            ports_from,
            ports_to,
            capsule_end,
            trunk_end: capsule_end,
            spine_end,
            prop_end,
            tank_r,
            core_r,
            bell_r,
            bell_len,
            cluster_ring,
            half_width: self.cabin.nose_r(r).max(sr).max(self.rack_half() + 0.1).max(tanks).max(cluster_ring + bell_r),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Design {
    Modular(ShipSpec),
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
    pub fn spec(&self) -> &ShipSpec {
        let Design::Modular(s) = &self.design;
        s
    }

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

    /// what the shipyard asks for it, cr: by its hold and its size, and
    /// for a warship its armour and ports, rounded to a hundred
    pub fn price(&self) -> i64 {
        let s = self.spec();
        let mut raw = 1_500.0 + self.capacity as f64 * 180.0 + self.dry_t * 40.0;
        if s.role == Role::Military {
            raw += s.ports as f64 * 4_000.0 + (s.armour - 1.0) * self.dry_t * 60.0;
        }
        ((raw / 100.0).round() * 100.0) as i64
    }

    /// what the shipyard gives for it in part exchange, cr
    pub fn trade_in(&self) -> i64 {
        ((self.price() as f64 * TRADE_IN / 100.0).round() * 100.0) as i64
    }

    /// External slots (its cabin's ports), for drones, missile bays,
    /// point defence and the railgun.
    pub fn external_slots(&self) -> usize {
        self.spec().ports.min(MAX_PORTS)
    }

    /// How much the hull stands, in warhead points: a hit takes this
    /// share of its integrity off, warhead over strength. Bigger ships
    /// are stronger, but not in proportion to their mass; warships are
    /// armoured.
    pub fn hull_strength(&self) -> f64 {
        12.0 * self.dry_t.sqrt() * self.spec().armour
    }

    /// tonnes, with `cargo_t` aboard
    pub fn mass(&self, cargo_t: u32) -> f64 {
        self.dry_t + cargo_t as f64
    }

    /// How many containers ride on the rod with `tonnes` aboard: one for
    /// every `CONTAINER_T` (part full counts), so any cargo shows; the cabin's 4 t is the last to
    /// fill, once the racks are full.
    pub fn containers_loaded(&self, tonnes: u32) -> usize {
        (tonnes.div_ceil(CONTAINER_T) as usize).min(self.spec().containers())
    }
}

fn class(name: &'static str, kind: &'static str, s: ShipSpec) -> ShipClass {
    let lay = s.layout();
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
    // build, scaled up), from about 20 t for an 11 m runner; armour adds
    // to it. Bigger ships have bigger engines and thrusters, but not quite
    // in proportion: empty, the smallest pulls 3 g, the biggest a bit under
    // 1.5 g, and turns five times more slowly. Warships' engines and
    // thrusters are stronger for their size.
    // (by the hull less its port section, a light frame the ports hang on,
    // so a ship's figures don't swing with its ports)
    let hull = (lay.length - (lay.ports_to - lay.ports_from) * 0.6) as f64;
    let k = ((hull - 11.0) / 40.0).clamp(0.0, 1.0);
    let armour_t = 1.0 + (s.armour - 1.0) * 0.35;
    let dry_t = (20.0 * (hull / 11.0).powi(2) * armour_t).round();
    let punch = if s.role == Role::Military { 1.35 } else { 1.0 };
    let main = (30.0 - 16.0 * k) * punch;
    let empty = Perf {
        main,
        retro: main * 0.1,
        rcs: (2.5 - 1.3 * k) * punch,
        ang: 3.5 * (1.0 - 0.8 * k) * punch,
        turn_rate: 1.2,
    };
    ShipClass {
        name,
        kind,
        dry_t,
        empty,
        capacity: cabin_t(&s) + s.containers() as u32 * CONTAINER_T,
        nose: (lay.length * 0.5 + probe) as f64,
        spheres,
        length: lay.length,
        design: Design::Modular(s),
    }
}

/// The classes, smallest hold first (the traffic picks by size). Each a
/// `ShipSpec`: change its cabin, its rod, its engine section or its paint
/// here and its model and figures follow.
pub static CLASSES: LazyLock<Vec<ShipClass>> = LazyLock::new(|| {
    // hull colours that look right in space: whites, greys, olive and
    // sage greens, a sandy beige, a pale blue-grey
    let white = [0.88, 0.88, 0.87];
    let ivory = [0.86, 0.84, 0.78];
    let grey = [0.62, 0.64, 0.66];
    let olive = [0.5, 0.55, 0.45];
    let sage = [0.62, 0.68, 0.6];
    let sand = [0.74, 0.7, 0.6];
    let blue_grey = [0.58, 0.64, 0.7];
    let navy_grey = [0.42, 0.45, 0.48];
    let field = [0.36, 0.4, 0.34];
    let base = ShipSpec {
        cabin: Cabin::Pill,
        cabin_r: 1.8,
        ports: 3,
        load: 4,
        segments: 0,
        racks: Racks::None,
        rod_r: 0.35,
        tanks: 0,
        spherical: false,
        clusters: 1,
        radiators: false,
        antennas: 2,
        paint: white,
        accent: [0.12, 0.12, 0.14],
        role: Role::Cargo,
        armour: 1.0,
        stock_engines: 1,
    };
    let military = ShipSpec { role: Role::Military, cabin: Cabin::Ogive, ports: 4, antennas: 4, paint: navy_grey, accent: [0.15, 0.16, 0.17], stock_engines: 2, ..base.clone() };
    let mut classes = vec![
        // ---- cargo
        class("Skiff", "light cargo runner", ShipSpec { cabin: Cabin::Pill, cabin_r: 1.6, racks: Racks::Pair, ..base.clone() }),
        class("Sokol", "courier", ShipSpec { cabin: Cabin::Soyuz, cabin_r: 1.6, racks: Racks::Pair, paint: olive, accent: [0.85, 0.85, 0.82], antennas: 3, ..base.clone() }),
        class("Mule", "small freighter", ShipSpec { cabin: Cabin::Pill, cabin_r: 1.8, ports: 4, load: 12, racks: Racks::Cross, tanks: 2, accent: [0.85, 0.45, 0.12], ..base.clone() }),
        class("Mayak", "small freighter", ShipSpec { cabin: Cabin::Soyuz, cabin_r: 1.8, ports: 4, load: 28, racks: Racks::Grid(3, 1), tanks: 4, spherical: true, clusters: 2, paint: olive, accent: [0.85, 0.85, 0.82], ..base.clone() }),
        class("Dart", "fast courier", ShipSpec { cabin: Cabin::Ogive, cabin_r: 1.7, ports: 4, load: 12, racks: Racks::Grid(3, 1), rod_r: 0.4, tanks: 4, clusters: 2, paint: grey, accent: [0.75, 0.2, 0.1], stock_engines: 2, ..base.clone() }),
        class("Drayman", "freighter", ShipSpec { cabin: Cabin::TwinBall, cabin_r: 2.0, ports: 5, load: 36, racks: Racks::Grid(3, 1), rod_r: 0.45, tanks: 2, paint: sage, ..base.clone() }),
        class("Tanker", "long-range freighter", ShipSpec { cabin: Cabin::Pill, cabin_r: 2.1, ports: 4, load: 20, racks: Racks::Grid(3, 1), rod_r: 0.45, tanks: 6, spherical: true, clusters: 2, accent: [0.8, 0.55, 0.1], ..base.clone() }),
        class("Odyssey", "deep-space freighter", ShipSpec { cabin: Cabin::Sphere, cabin_r: 3.2, ports: 5, load: 52, racks: Racks::Grid(3, 1), rod_r: 0.5, clusters: 3, radiators: true, antennas: 4, accent: [0.2, 0.2, 0.22], ..base.clone() }),
        class("Carrack", "medium freighter", ShipSpec { cabin: Cabin::Soyuz, cabin_r: 2.2, ports: 5, load: 64, racks: Racks::Grid(4, 2), rod_r: 0.55, tanks: 4, clusters: 2, radiators: true, paint: ivory, stock_engines: 2, ..base.clone() }),
        class("Barge", "bulk carrier", ShipSpec { cabin: Cabin::Pill, cabin_r: 2.4, ports: 5, load: 100, racks: Racks::Grid(5, 1), rod_r: 0.55, tanks: 4, spherical: true, clusters: 3, paint: sand, accent: [0.3, 0.28, 0.24], ..base.clone() }),
        class("Hauler", "heavy freighter", ShipSpec { cabin: Cabin::TwinBall, cabin_r: 2.5, ports: 6, load: 148, racks: Racks::Grid(5, 1), rod_r: 0.55, tanks: 4, clusters: 3, radiators: true, antennas: 3, paint: blue_grey, accent: [0.15, 0.3, 0.6], stock_engines: 2, ..base.clone() }),
        class("Leviathan", "bulk carrier", ShipSpec { cabin: Cabin::Soyuz, cabin_r: 2.7, ports: 6, load: 228, racks: Racks::Grid(6, 2), rod_r: 0.6, tanks: 6, spherical: true, clusters: 4, radiators: true, antennas: 4, paint: grey, stock_engines: 2, ..base.clone() }),
        class("Colossus", "super freighter", ShipSpec { cabin: Cabin::Pill, cabin_r: 3.0, ports: 6, load: 324, racks: Racks::Grid(6, 2), rod_r: 0.6, tanks: 6, clusters: 6, radiators: true, antennas: 4, accent: [0.6, 0.12, 0.1], stock_engines: 3, ..base.clone() }),
        // ---- warships
        class("Kestrel", "patrol boat", ShipSpec { cabin_r: 1.5, tanks: 2, clusters: 2, armour: 1.6, ..military.clone() }),
        class("Lancer", "gunboat", ShipSpec { cabin_r: 1.9, ports: 6, segments: 1, racks: Racks::None, tanks: 4, clusters: 2, armour: 2.0, paint: field, ..military.clone() }),
        class("Vanguard", "frigate", ShipSpec { cabin_r: 2.3, ports: 6, segments: 2, racks: Racks::None, rod_r: 0.45, tanks: 4, spherical: true, clusters: 3, armour: 2.4, radiators: true, antennas: 5, stock_engines: 3, ..military.clone() }),
        class("Dominion", "cruiser", ShipSpec { cabin_r: 3.0, ports: 6, segments: 4, racks: Racks::None, rod_r: 0.6, tanks: 6, clusters: 4, armour: 3.0, radiators: true, antennas: 6, paint: grey, stock_engines: 3, ..military.clone() }),
    ];
    // smallest first: the traffic picks by size
    classes.sort_by_key(|c| c.capacity);
    classes
});

/// the class a new game starts in
pub fn start_class() -> usize {
    CLASSES.iter().position(|c| c.name == "Sokol").unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every rack place is filled once, and the load stays balanced: each
    /// container is followed by the one opposite it; and none sits on the
    /// rod or on another.
    #[test]
    fn racks_fill_balanced() {
        for c in CLASSES.iter() {
            let s = c.spec();
            let order = s.fill_order();
            assert_eq!(order.len(), s.containers(), "{}", c.name);
            let set: std::collections::HashSet<_> = order.iter().collect();
            assert_eq!(set.len(), order.len(), "{}", c.name);
            let places = s.racks.places(s.rod_r);
            for pair in order.chunks(2) {
                let (a, b) = (places[pair[0].1], places[pair[1].1]);
                assert!((a.0 + b.0).abs() < 1e-3 && (a.1 + b.1).abs() < 1e-3, "{}", c.name);
            }
            for (i, a) in places.iter().enumerate() {
                assert!(a.0.abs().max(a.1.abs()) - CONTAINER_W * 0.5 >= s.rod_r * 0.7, "{}: on the rod", c.name);
                for b in &places[i + 1..] {
                    assert!((a.0 - b.0).abs().max((a.1 - b.1).abs()) >= CONTAINER_W, "{}: containers overlap", c.name);
                }
            }
        }
    }

    /// Each class's ports fit its port section, and warships have more.
    #[test]
    fn ports_fit() {
        for c in CLASSES.iter() {
            let s = c.spec();
            assert!((1..=MAX_PORTS).contains(&s.ports), "{}", c.name);
            if s.role == Role::Military {
                assert!(s.ports >= 4 && s.armour > 1.0, "{}", c.name);
            }
        }
    }
}
