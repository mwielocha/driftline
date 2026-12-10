//! Ship classes, each built of modules, nose to stern (original designs in
//! the manner of real spacecraft), slim all the way (the hull's radius
//! `cabin_r`, a couple of metres even for the biggest):
//!
//! 1. the **cabin**, the ship's brains: short, antennas out to its sides,
//!    the docking gear at its nose (one of six designs, `Cabin`);
//! 2. the **retro** ring: very short, the retro thrusters, as the fitted
//!    thrusters' mark;
//! 3. the **body**: as long as the class is built (`body_len`); the longer,
//!    the more external slots along it (rows of three), and on a ship with
//!    no containers its hold (`hold_t`);
//! 4. the **side thrusters** ring: short, the attitude thruster blocks, as
//!    the fitted thrusters' mark;
//! 5. a freighter's **container rod**: segments a container long, each
//!    carrying two (on the sides), four (and top and bottom) or eight (a
//!    ring) containers (`Racks`); as many segments as its load takes;
//! 6. the **reactor**: short;
//! 7. the **fuel tanks**, round a core: as many as the tank holds
//!    (`tanks`, `TANK_T` each);
//! 8. the **engine**: one, as fitted (ship_model.rs).
//!
//! Six designs of each module (`design` numbers 0 to 5), mixed into the
//! classes. Every module has its mass: the fixed ones a fixed mass (by the
//! hull's size), the body, the rod and the tanks by their size
//! (`dry_mass`); what is fitted adds its own (modules.rs).

use std::sync::LazyLock;

/// a cargo container: across, and long, m
pub const CONTAINER_W: f32 = 1.25;
pub const CONTAINER_L: f32 = 3.0;
/// one rod segment, m: a container long, with room for its collar
pub const SEGMENT: f32 = CONTAINER_L + 0.6;
/// tonnes a container carries (every one the same)
pub const CONTAINER_T: u32 = 6;
/// tonnes of fuel a tank holds
pub const TANK_T: f32 = 2.5;
/// fuel a jump burns, t per ly, for a ship of `REF_MASS` t
pub const FUEL_PER_LY: f64 = 0.45;
/// the mass the fuel figures are for, t (a courier, laden): heavier
/// ships burn more, lighter ones less, for a jump and under way alike
pub const REF_MASS: f64 = 30.0;

/// how much more fuel a ship of `mass_t` burns than one of `REF_MASS`
/// (not quite in proportion: bigger ships' engines are better made)
pub fn fuel_mass_k(mass_t: f64) -> f64 {
    (mass_t.max(1.0) / REF_MASS).powf(0.75)
}

/// fuel a jump of `ly` burns for a ship of `mass_t`, t
pub fn jump_fuel(ly: f64, mass_t: f64) -> f64 {
    ly * FUEL_PER_LY * fuel_mass_k(mass_t)
}

/// the standard engines' thrust, the side push and the thrusters' torque,
/// per (dry tonne)^0.8 (and the torque per metre of length): what gives a
/// Skiff 3 g, 0.25 g sideways and some 3.5 rad/s^2 empty
const THRUST_K: f64 = 52.0;
const SIDE_K: f64 = 4.35;
const TORQUE_K: f64 = 7.8;

/// the share of its price the shipyard gives for a ship in part exchange
const TRADE_IN: f64 = 0.8;
/// along the body: a row of ports every this many m (a missile rack is
/// 3.2 m long), with this much to spare at either end
pub const PORT_PITCH: f32 = 3.6;
const PORT_MARGIN: f32 = 0.5;
/// the most external slots a ship has
pub const MAX_PORTS: usize = 6;
/// the short modules' lengths, m (for a hull radius of 1.5; they grow with
/// it): the retro ring, the side thrusters' ring, the reactor
const RETRO_LEN: f32 = 0.7;
const SIDE_LEN: f32 = 1.1;
const REACTOR_LEN: f32 = 1.5;
/// a ring of tanks' length, m (for a hull radius of 1.5)
const TANK_LEN: f32 = 2.1;
/// the engine section's length, and the joints' between the sections, m
/// (for a hull radius of 1.5); a joint's radius, of the hull's
const ENGINE_LEN: f32 = 1.0;
const JOINT: f32 = 0.4;
pub const JOINT_R: f32 = 0.78;
/// every other body section a little thicker (its ports turned up 45
/// degrees), so a gun behind another sits clear of it
pub const STEP: f32 = 1.12;

/// The cabin's design: six, the nose up to the hull's full radius.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cabin {
    /// in the manner of Soyuz: a round orbital module at the nose, then the
    /// bell-shaped descent module widening to the hull
    Soyuz,
    /// a rounded dome with a ring of windows
    Dome,
    /// a pointed ogive, slit windows
    Ogive,
    /// two small balls on a neck
    TwinBall,
    /// a long rounded nose (half an ellipsoid)
    Bullet,
    /// a slender ogive with a small ball at its tip
    Spindle,
}

impl Cabin {
    /// the cabin's length, nose to hull, for a radius `r`
    pub fn nose_len(self, r: f32) -> f32 {
        match self {
            Cabin::Soyuz => 2.1 * r,
            Cabin::Dome => 1.3 * r,
            Cabin::Ogive => 1.9 * r,
            Cabin::TwinBall => 1.72 * r,
            Cabin::Bullet => 1.6 * r,
            Cabin::Spindle => 1.85 * r,
        }
    }

    /// the hull's radius behind it
    pub fn section_r(self, r: f32) -> f32 {
        r
    }

    /// the widest the cabin gets
    pub fn nose_r(self, r: f32) -> f32 {
        r
    }
}

/// How the containers sit round each rod segment, seen down the rod: two
/// on the sides; four (sides, top and bottom); eight (a ring); a wider
/// ring of twelve; a ring of eight inside a ring of fourteen; or none.
/// (The wide rings' containers face out from the rod.)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Racks {
    None,
    Pair,
    Cross,
    Ring,
    Wide,
    Double,
}

/// the radius of a ring of `n` containers facing out, side by side with a
/// little room between them
fn ring_radius(n: usize) -> f32 {
    CONTAINER_W * 0.5 + (CONTAINER_W + 0.12) / (2.0 * (std::f32::consts::PI / n as f32).sin())
}

/// `n` places evenly round a ring of radius `d` (snapped, so opposite
/// places match exactly)
fn ring(n: usize, d: f32) -> Vec<(f32, f32)> {
    let snap = |v: f32| (v * 1e4).round() / 1e4;
    (0..n)
        .map(|k| {
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            (snap(a.cos() * d), snap(a.sin() * d))
        })
        .collect()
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
                let d = d.max(CONTAINER_W + 0.05);
                vec![(d, 0.0), (0.0, d), (-d, 0.0), (0.0, -d)]
            }
            Racks::Ring => ring(8, Racks::ring8(d)),
            Racks::Wide => ring(12, ring_radius(12).max(d)),
            Racks::Double => {
                let inner = Racks::ring8(d);
                let mut v = ring(8, inner);
                v.extend(ring(14, ring_radius(14).max(inner + CONTAINER_W + 0.3)));
                v
            }
        }
    }

    /// a ring of eight's radius: far enough out that neighbours clear
    fn ring8(d: f32) -> f32 {
        d.max((CONTAINER_W + 0.1) / (std::f32::consts::PI / 8.0).sin() * 0.5 + 0.1)
    }

    /// how a container at (x, y) is turned round the rod: those of the
    /// wide rings to face out from it, the rest square
    pub fn turn(self, x: f32, y: f32) -> f32 {
        let wide = match self {
            Racks::Wide => true,
            Racks::Double => x.hypot(y) > Racks::ring8(0.0) + 0.6,
            _ => false,
        };
        if wide { y.atan2(x) } else { 0.0 }
    }
}

/// What a ship is for: hauling (with a container rod, or a courier's
/// hold), or fighting (an armoured hull, stronger engines; the traffic's
/// are always armed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Cargo,
    Military,
}

/// A ship class's build: everything its model and its figures come from.
#[derive(Clone, Debug)]
pub struct ShipSpec {
    pub cabin: Cabin,
    /// the hull's radius, m (slim: some 1.3 to 2)
    pub cabin_r: f32,
    /// the designs of the other modules, 0 to 5
    pub retro: u8,
    pub body: u8,
    pub side: u8,
    pub rod: u8,
    pub reactor: u8,
    pub tank_design: u8,
    /// the body's length, m: its external slots (rows of three along it)
    /// and, with no containers, its hold
    pub body_len: f32,
    /// its external slots, for drones, missile bays, point defence and the
    /// railgun (from the body's length, at most `MAX_PORTS`)
    pub ports: usize,
    /// a freighter's most load, t: in containers of `CONTAINER_T`, as many
    /// as that takes, every rod segment full
    pub load: u32,
    pub racks: Racks,
    pub rod_r: f32,
    /// fuel tanks round the core (`TANK_T` each)
    pub tanks: usize,
    /// straight antennas sticking out from the cabin's sides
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
    /// the cabin's end; the retro ring's start and end
    pub cabin_end: f32,
    pub retro_from: f32,
    pub retro_end: f32,
    /// the joints between the sections: how long, how thick
    pub joint: f32,
    pub joint_r: f32,
    /// the side thrusters' ring's start
    pub side_from: f32,
    /// the fuel section's start and end, and the engine section's start
    pub tanks_from: f32,
    pub tanks_end: f32,
    pub engine_from: f32,
    /// the body (its ports along it): from, to
    pub ports_from: f32,
    pub ports_to: f32,
    /// the side thrusters' ring's end (the rod starts there)
    pub capsule_end: f32,
    pub trunk_end: f32,
    /// the rod's end (the reactor's start), the reactor's end, the engine
    /// section's end (the bell's mount)
    pub spine_end: f32,
    pub reactor_end: f32,
    pub prop_end: f32,
    pub tank_r: f32,
    pub core_r: f32,
    /// a Mk1 engine's bell
    pub bell_r: f32,
    pub bell_len: f32,
    /// (one engine: on the axis)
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
    /// of the rod full
    pub fn containers(&self) -> usize {
        match self.per_segment() {
            0 => 0,
            n => (self.load.div_ceil(CONTAINER_T) as usize).div_ceil(n) * n,
        }
    }

    /// the rod's segments (none without containers)
    pub fn segments(&self) -> usize {
        match self.per_segment() {
            0 => 0,
            n => self.containers() / n,
        }
    }

    /// a ship with no containers: what its body holds, t (by its length
    /// and girth; a warship's less, its armour taking room)
    pub fn hold_t(&self) -> u32 {
        if self.per_segment() > 0 {
            return 0;
        }
        let k = if self.role == Role::Military { 0.35 } else { 0.85 };
        (self.body_len * self.cabin_r * self.cabin_r * k).round().max(2.0) as u32
    }

    /// tonnes of cargo it carries
    pub fn capacity(&self) -> u32 {
        self.containers() as u32 * CONTAINER_T + self.hold_t()
    }

    /// fuel its tanks hold, t
    pub fn fuel_capacity(&self) -> f32 {
        self.tanks as f32 * TANK_T
    }

    /// tanks in each ring round the core: every ring full, the tanks
    /// evenly round it
    pub fn tanks_per_ring(&self) -> usize {
        let t = self.tanks.max(1);
        if t % 6 == 0 && t >= 12 {
            6
        } else if t % 4 == 0 {
            4
        } else if t % 2 == 0 {
            2
        } else {
            t
        }
    }

    /// the body's sections: one a row of ports long, every other one a
    /// little thicker (`STEP`)
    pub fn body_rows(&self) -> usize {
        (((self.body_len - 2.0 * PORT_MARGIN) / PORT_PITCH).floor() as usize).max(1)
    }

    /// body section `k`: where it starts and ends along the ship, and its
    /// radius
    pub fn body_seg(&self, k: usize) -> (f32, f32, f32) {
        let lay = self.layout();
        let n = self.body_rows();
        let len = (self.body_len - (n - 1) as f32 * lay.joint) / n as f32;
        let a = lay.ports_from + k as f32 * (len + lay.joint);
        (a, a + len, self.cabin_r * if k % 2 == 1 { STEP } else { 1.0 })
    }

    /// Its mass empty, t, with a Mk1 engine and thrusters and nothing
    /// fitted outside: the fixed modules a fixed mass each (by the hull's
    /// size), the body by its length (armoured, heavier), the rod by its
    /// segments, the tanks each.
    pub fn dry_mass(&self) -> f64 {
        let s = (self.cabin_r as f64 / 1.5).powi(2);
        let cabin = 5.0 * s;
        let rings = (0.8 + 1.2) * s;
        let reactor = 3.0 * s;
        let body = self.body_len as f64 * 1.4 * s * (1.0 + (self.armour - 1.0) * 0.5);
        let rod = self.segments() as f64 * 0.5 + self.containers() as f64 * 0.12;
        let tanks = self.tanks as f64 * 0.7;
        let engine = 2.5;
        (cabin + rings + reactor + body + rod + tanks + engine).round()
    }


    /// The order the racks fill in, as (segment, place): from the front
    /// segment back, each container followed by the one opposite it, so
    /// the load stays balanced.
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
        let g = r / 1.5;
        let j = JOINT * g;
        let cabin_len = self.cabin.nose_len(r);
        let retro = RETRO_LEN * g;
        let side = SIDE_LEN * g;
        let rod = if self.segments() > 0 { self.segments() as f32 * SEGMENT + 0.4 } else { j };
        let reactor = REACTOR_LEN * g;
        let rings = self.tanks.div_ceil(self.tanks_per_ring()).max(1);
        let tank_r = r * 0.3;
        let core_r = r * 0.6;
        let tanks_len = rings as f32 * TANK_LEN * g;
        let engine = ENGINE_LEN * g;
        let bell_r = r * 0.62;
        let bell_len = bell_r * 2.2;
        let length = cabin_len + 2.0 * j + retro + self.body_len + j + side + rod + reactor + j + tanks_len + j + engine + bell_len;
        let nose = -length * 0.5;
        let cabin_end = nose + cabin_len;
        let retro_from = cabin_end + j;
        let retro_end = retro_from + retro;
        let ports_from = retro_end + j;
        let ports_to = ports_from + self.body_len;
        let side_from = ports_to + j;
        let capsule_end = side_from + side;
        let spine_end = capsule_end + rod;
        let reactor_end = spine_end + reactor;
        let tanks_from = reactor_end + j;
        let tanks_end = tanks_from + tanks_len;
        let engine_from = tanks_end + j;
        let prop_end = engine_from + engine;
        // (the tanks half sunk in the fuel section's core)
        let tanks = core_r + tank_r * 1.75;
        let body = if self.body_rows() > 1 { r * STEP } else { r };
        Layout {
            length,
            nose,
            cabin_end,
            retro_from,
            retro_end,
            joint: j,
            joint_r: r * JOINT_R,
            side_from,
            tanks_from,
            tanks_end,
            engine_from,
            ports_from,
            ports_to,
            capsule_end,
            trunk_end: capsule_end,
            spine_end,
            reactor_end,
            prop_end,
            tank_r,
            core_r,
            bell_r,
            bell_len,
            cluster_ring: 0.0,
            half_width: body.max(self.rack_half() + 0.1).max(tanks),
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
    /// tonnes empty (its modules', a Mk1 engine, nothing fitted outside)
    pub dry_t: f64,
    /// fuel its tanks hold, t
    pub fuel_cap: f32,
    /// its standard engines' and thrusters' forces: the main engine's
    /// thrust and the side push, kN (t m/s^2), and the thrusters' torque,
    /// kN m; how the ship flies is these against its mass as it is
    pub thrust: f64,
    pub side: f64,
    pub torque: f64,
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

    /// How the ship flies with `cargo_t` tonnes aboard (and nothing else
    /// added to its dry mass).
    pub fn perf(&self, cargo_t: u32) -> Perf {
        self.perf_at(self.dry_t + cargo_t as f64)
    }

    /// How the ship flies at a total mass of `mass_t` (hull, fittings,
    /// cargo, fuel): force over mass. The engine's thrust and the side
    /// push over the mass; the thrusters' torque over the moment of
    /// inertia, the mass spread along the ship's length (a rod's,
    /// m L^2 / 12): a heavier ship turns slower, a longer one slower still.
    pub fn perf_at(&self, mass_t: f64) -> Perf {
        let m = mass_t.max(1.0);
        let l = self.length as f64;
        let ang = self.torque / (m * l * l / 12.0);
        let main = self.thrust / m;
        Perf { main, retro: main * 0.1, rcs: self.side / m, ang, turn_rate: turn_rate(ang, 1.0) }
    }


    /// what the shipyard asks for it, cr: by its hold and its size, and
    /// for a warship its armour and ports, rounded to a hundred
    pub fn price(&self) -> i64 {
        let s = self.spec();
        let mut raw = 1_500.0 + self.capacity as f64 * 180.0 + self.dry_t * 40.0 + self.fuel_cap as f64 * 300.0;
        if s.role == Role::Military {
            raw += s.ports as f64 * 4_000.0 + (s.armour - 1.0) * self.dry_t * 60.0;
        }
        ((raw / 100.0).round() * 100.0) as i64
    }

    /// what the shipyard gives for it in part exchange, cr
    pub fn trade_in(&self) -> i64 {
        ((self.price() as f64 * TRADE_IN / 100.0).round() * 100.0) as i64
    }

    /// External slots (the body's ports), for drones, missile bays, point
    /// defence and the railgun.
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
    /// every `CONTAINER_T` (part full counts), so any cargo shows.
    pub fn containers_loaded(&self, tonnes: u32) -> usize {
        (tonnes.div_ceil(CONTAINER_T) as usize).min(self.spec().containers())
    }
}

fn class(name: &'static str, kind: &'static str, mut s: ShipSpec) -> ShipClass {
    // its slots: rows of three along the body, as many as it is long
    s.ports = (s.body_rows() * 3).min(MAX_PORTS);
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
    // Bigger ships have bigger engines and thrusters, but not in
    // proportion to their mass (to the 0.8 power): empty, a Skiff pulls
    // 3 g and a Colossus some 2; and the thrusters' torque grows with the
    // length they act along, while the inertia grows with its square, so
    // a big ship turns far more slowly, and slower still laden. Warships'
    // engines and thrusters are stronger for their size.
    let dry = s.dry_mass();
    let punch = if s.role == Role::Military { 1.35 } else { 1.0 };
    let size = dry.powf(0.8);
    let thrust = THRUST_K * size * punch;
    let side = SIDE_K * size * punch;
    let torque = TORQUE_K * size * lay.length as f64 * punch;
    ShipClass {
        name,
        kind,
        dry_t: s.dry_mass(),
        fuel_cap: s.fuel_capacity(),
        thrust,
        side,
        torque,
        capacity: s.capacity(),
        nose: (lay.length * 0.5 + probe) as f64,
        spheres,
        length: lay.length,
        design: Design::Modular(s),
    }
}

/// The classes, in a fixed order, about smallest hold first (the traffic
/// picks by size). Each a
/// `ShipSpec`, its modules mixed and matched: change one here and its
/// model and figures follow.
pub static CLASSES: LazyLock<Vec<ShipClass>> = LazyLock::new(|| {
    // hull colours that look right in space: whites, greys, olive and
    // sage greens, a sandy beige, a pale blue-grey
    let white = [0.88, 0.88, 0.87];
    let ivory = [0.86, 0.84, 0.78];
    let grey = [0.62, 0.64, 0.66];
    let olive = [0.55, 0.58, 0.42];
    let sage = [0.66, 0.72, 0.64];
    let sand = [0.78, 0.72, 0.58];
    let blue_grey = [0.6, 0.66, 0.74];
    let navy_grey = [0.42, 0.45, 0.5];
    let field = [0.42, 0.47, 0.4];
    let base = ShipSpec {
        cabin: Cabin::Soyuz,
        cabin_r: 1.4,
        retro: 0,
        body: 0,
        side: 0,
        rod: 0,
        reactor: 0,
        tank_design: 0,
        body_len: 4.2,
        ports: 3,
        load: 0,
        racks: Racks::None,
        rod_r: 0.35,
        tanks: 2,
        antennas: 2,
        paint: white,
        accent: [0.75, 0.42, 0.12],
        role: Role::Cargo,
        armour: 1.0,
        stock_engines: 1,
    };
    let military = ShipSpec { role: Role::Military, cabin: Cabin::Ogive, paint: navy_grey, accent: [0.15, 0.16, 0.17], stock_engines: 2, antennas: 2, ..base.clone() };
    let freighter = |racks: Racks, load: u32| ShipSpec { racks, load, ..base.clone() };
    let mut classes = vec![
        // ---- couriers and runners: no rod, a hold in the body
        // (a stubby body, one row of ports: the entry-level craft)
        class("Skiff", "light cargo runner", ShipSpec { cabin: Cabin::Dome, cabin_r: 1.3, retro: 1, body: 1, side: 1, reactor: 1, tank_design: 0, body_len: 2.6, ..base.clone() }),
        class("Sokol", "courier", ShipSpec { cabin: Cabin::Soyuz, cabin_r: 1.4, retro: 0, body: 0, side: 0, reactor: 0, tank_design: 1, paint: olive, accent: [0.85, 0.85, 0.82], antennas: 3, ..base.clone() }),
        class("Wren", "scout", ShipSpec { cabin: Cabin::Ogive, cabin_r: 1.25, retro: 2, body: 2, side: 2, reactor: 2, tank_design: 4, paint: grey, accent: [0.2, 0.55, 0.85], tanks: 4, stock_engines: 2, ..base.clone() }),
        class("Albatross", "long-range courier", ShipSpec { cabin: Cabin::TwinBall, cabin_r: 1.5, retro: 3, body: 3, side: 3, reactor: 3, tank_design: 5, body_len: 8.4, paint: sand, accent: [0.3, 0.28, 0.24], tanks: 12, antennas: 3, ..base.clone() }),
        // ---- freighters: a container rod, all the load in containers
        class("Mule", "small freighter", ShipSpec { cabin: Cabin::Spindle, retro: 4, body: 4, side: 4, rod: 1, reactor: 4, tank_design: 2, accent: [0.85, 0.45, 0.12], ..freighter(Racks::Pair, 12) }),
        class("Dart", "fast courier", ShipSpec { cabin: Cabin::Bullet, retro: 5, body: 5, side: 5, rod: 2, reactor: 5, tank_design: 3, paint: grey, accent: [0.75, 0.2, 0.1], stock_engines: 2, tanks: 4, ..freighter(Racks::Pair, 12) }),
        class("Tanker", "long-range freighter", ShipSpec { cabin: Cabin::Dome, retro: 1, body: 2, side: 1, rod: 3, reactor: 2, tank_design: 5, cabin_r: 1.5, tanks: 12, accent: [0.8, 0.55, 0.1], ..freighter(Racks::Cross, 24) }),
        class("Mayak", "small freighter", ShipSpec { cabin: Cabin::Soyuz, retro: 0, body: 0, side: 0, rod: 0, reactor: 1, tank_design: 1, cabin_r: 1.5, tanks: 4, paint: olive, accent: [0.85, 0.85, 0.82], ..freighter(Racks::Pair, 36) }),
        class("Drayman", "freighter", ShipSpec { cabin: Cabin::TwinBall, retro: 3, body: 3, side: 3, rod: 4, reactor: 3, tank_design: 0, cabin_r: 1.5, tanks: 4, paint: sage, ..freighter(Racks::Ring, 48) }),
        class("Ox", "hauler", ShipSpec { cabin: Cabin::Spindle, retro: 4, body: 1, side: 4, rod: 5, reactor: 0, tank_design: 2, cabin_r: 1.5, tanks: 4, paint: sand, accent: [0.45, 0.3, 0.15], ..freighter(Racks::Ring, 48) }),
        class("Odyssey", "deep-space freighter", ShipSpec { cabin: Cabin::Dome, retro: 2, body: 0, side: 2, rod: 0, reactor: 5, tank_design: 1, cabin_r: 1.6, tanks: 8, antennas: 3, accent: [0.2, 0.2, 0.22], ..freighter(Racks::Cross, 72) }),
        class("Carrack", "medium freighter", ShipSpec { cabin: Cabin::Soyuz, retro: 5, body: 4, side: 5, rod: 1, reactor: 4, tank_design: 3, cabin_r: 1.6, tanks: 8, body_len: 10.8, paint: ivory, ..freighter(Racks::Ring, 96) }),
        class("Barge", "bulk carrier", ShipSpec { cabin: Cabin::Bullet, retro: 1, body: 5, side: 1, rod: 4, reactor: 2, tank_design: 0, cabin_r: 1.6, tanks: 8, body_len: 10.8, paint: sand, accent: [0.3, 0.28, 0.24], ..freighter(Racks::Wide, 144) }),
        class("Hauler", "heavy freighter", ShipSpec { cabin: Cabin::Ogive, retro: 3, body: 3, side: 3, rod: 2, reactor: 3, tank_design: 4, cabin_r: 1.6, tanks: 12, body_len: 10.8, antennas: 3, paint: blue_grey, accent: [0.15, 0.3, 0.6], stock_engines: 2, ..freighter(Racks::Wide, 216) }),
        class("Leviathan", "bulk carrier", ShipSpec { cabin: Cabin::TwinBall, retro: 0, body: 2, side: 0, rod: 3, reactor: 5, tank_design: 5, cabin_r: 1.7, tanks: 12, body_len: 10.8, paint: grey, stock_engines: 2, ..freighter(Racks::Double, 264) }),
        class("Colossus", "super freighter", ShipSpec { cabin: Cabin::Dome, retro: 4, body: 4, side: 4, rod: 5, reactor: 1, tank_design: 2, cabin_r: 1.7, tanks: 12, body_len: 10.8, antennas: 3, accent: [0.6, 0.12, 0.1], stock_engines: 3, ..freighter(Racks::Double, 396) }),
        // ---- warships: no rod, an armoured body, a small hold in it
        class("Kestrel", "patrol boat", ShipSpec { cabin: Cabin::Ogive, retro: 2, body: 2, side: 2, reactor: 3, tank_design: 4, cabin_r: 1.35, body_len: 8.4, tanks: 4, armour: 1.6, ..military.clone() }),
        class("Lancer", "gunboat", ShipSpec { cabin: Cabin::Bullet, retro: 5, body: 3, side: 5, reactor: 5, tank_design: 3, cabin_r: 1.5, body_len: 8.4, tanks: 4, armour: 2.0, paint: field, ..military.clone() }),
        class("Vanguard", "frigate", ShipSpec { cabin: Cabin::Ogive, retro: 3, body: 5, side: 3, reactor: 2, tank_design: 0, cabin_r: 1.7, body_len: 14.4, tanks: 8, armour: 2.4, antennas: 3, stock_engines: 3, ..military.clone() }),
        class("Dominion", "cruiser", ShipSpec { cabin: Cabin::Spindle, retro: 4, body: 5, side: 4, reactor: 4, tank_design: 2, cabin_r: 1.8, body_len: 18.4, tanks: 12, armour: 3.0, antennas: 3, paint: grey, stock_engines: 3, ..military.clone() }),
    ];
    // smallest first, as they were when the order was pinned (a saved
    // game keeps its class by its place in this list: a hold made bigger
    // must not renumber them)
    const ORDER: [&str; 20] = [
        "Skiff", "Wren", "Sokol", "Kestrel", "Lancer", "Albatross", "Mule", "Dart", "Vanguard", "Dominion", "Tanker", "Mayak", "Drayman", "Ox", "Odyssey", "Carrack", "Barge", "Hauler", "Leviathan", "Colossus",
    ];
    assert_eq!(classes.len(), ORDER.len());
    classes.sort_by_key(|c| ORDER.iter().position(|&n| n == c.name).expect("a class missing from ORDER"));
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
                    // (turned ones: by their distance apart)
                    let turned = s.racks.turn(a.0, a.1) != 0.0 || s.racks.turn(b.0, b.1) != 0.0;
                    let apart = if turned { (a.0 - b.0).hypot(a.1 - b.1) } else { (a.0 - b.0).abs().max((a.1 - b.1).abs()) };
                    assert!(apart >= CONTAINER_W, "{}: containers overlap", c.name);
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

    /// (prints the classes' figures, to look at)
    #[test]
    #[ignore]
    fn dump_classes() {
        for (i, c) in CLASSES.iter().enumerate() {
            let s = c.spec();
            let (e, f) = (c.perf_at(c.dry_t + c.fuel_cap as f64), c.perf_at(c.dry_t + c.fuel_cap as f64 + c.capacity as f64));
            println!("{i:2} {:10} cap {:3} t  dry {:4.0} t  len {:5.1} m  empty {:4.2} g {:4.2} rad/s2 {:3.0} deg/s  full {:4.2} g {:4.2} rad/s2 {:3.0} deg/s", c.name, c.capacity, c.dry_t, c.length, e.main / 9.81, e.ang, e.turn_rate.to_degrees(), f.main / 9.81, f.ang, f.turn_rate.to_degrees());
            let _ = s;
        }
    }
}

/// What share of thrusters pushing `rcs` m/s² at full an acceleration
/// `accel` takes (each way; none with no push left: a dry tank, the
/// thrusters wrecked).
pub fn thrust_share(accel: bevy::math::DVec3, rcs: f64) -> bevy::math::DVec3 {
    if rcs > 1e-9 && accel.is_finite() { accel / rcs } else { bevy::math::DVec3::ZERO }
}
