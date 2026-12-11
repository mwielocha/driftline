//! NPC ships: freighters plying routes between neighbouring systems.
//!
//! Every system has a fleet that grows with its population (two ships for
//! an outpost, up to fourteen for a big world). Each ship docks at a station,
//! spends a while unloading and loading (minutes, not hours), picks its next
//! route (a neighbouring system in jump range, carrying the good that pays
//! best there, its hold mostly full), undocks, burns clear of the planet
//! and jumps; in the next system it flies in to the station and docks. When
//! the docking ports are all taken it waits near the station for one to
//! free up.
//!
//! Warships patrol instead: each has a round of systems within its jump
//! drive's reach; in each it flies to the station, docks only if it needs
//! fuel for the next jump (else it turns and burns away), and jumps on to
//! the next system of its round, and round again. Fired on, or seeing the
//! player fire on any ship within 100 km, it hunts the player: it closes
//! in (intercepting as the Autopilot Mk2 does), turns its nose on the
//! player and fires everything it has: missiles, turrets, its railgun.
//!
//! Each ship has its own loadout (`Arms`): its engines' and its jump
//! drive's marks (its reach), missile bays, turrets and, now and then, a
//! railgun.
//!
//! Ships away from the player are kept as a timetable (`Leg`): docked until,
//! leaving (to jump at), approaching (to dock at). Ships in the player's
//! system fly for real (`Live`), with the same autopilot and docking
//! computer as the player's ship, and show their models, containers and
//! all. Jumping in or out of a system turns one into the other.

use crate::autopilot::{self, Autopilot};
use crate::docking::{self, Docking};
use crate::galaxy::{self, Economy, Galaxy};
use crate::market;
use crate::player::{Ship, ShipCamera, SimClock};
use crate::rng::Rng;
use crate::ship_model::{self, Drives};
use crate::ships::{CLASSES, Perf};
use crate::world::{BodyKind, SystemEntity, SystemModel};
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;

/// how long a ship stays docked, s
/// a miner's time on its rock, and its whole trip off-screen, s (game)
const MINE_MIN: f64 = 20.0 * 60.0;
const MINE_MAX: f64 = 40.0 * 60.0;
const MINE_TRIP: f64 = 90.0 * 60.0;
/// a raider's wait by a star, s (game)
const LURK_MIN: f64 = 60.0 * 60.0;
const LURK_MAX: f64 = 3.0 * 60.0 * 60.0;
/// the chance a ship jumping into a system with raiders lying in wait is
/// caught (off-screen)
const AMBUSH: f64 = 0.5;
/// how long a ship stays docked, s (a while: it has come a long way in
/// from the jump point by the star)
const STAY_MIN: f64 = 40.0 * 60.0;
const STAY_MAX: f64 = 100.0 * 60.0;
/// the traffic: this many times the ships a station's size alone gives
/// (they spend most of their time crossing the system from the jump point)
const TRAFFIC_K: f64 = 3.0;
/// a ship fired on fights back (and warships hunt) this long, s
pub const ALERT_SECS: f64 = 600.0;
/// how long the timetable allows to leave a system, s
const LEAVE_TIME: f64 = 40.0 * 60.0;
/// Ships jump in this many radii of the station's planet out from it.
const ARRIVAL_RADII: f64 = 30.0;
/// How long a ship takes to fly in, s, from `dist` metres out with a main
/// engine of `accel` m/s^2, docking included: measured by flying ships of
/// every size, empty and full, in for real (within some 8%).
fn come_secs(dist: f64, accel: f64) -> f64 {
    2.45 * (dist / accel.max(0.1)).sqrt()
}

/// and how far out a ship is with `secs` of that left to go
fn come_dist(secs: f64, accel: f64) -> f64 {
    (secs.max(0.0) / 2.45).powi(2) * accel
}

impl Npc {
    /// a smuggler: the raiders' factions' ships, and one independent in
    /// twelve, carry contraband
    pub fn smuggler(&self) -> bool {
        self.faction.is_some_and(|f| crate::factions::FACTIONS[f as usize].raids) || (self.faction.is_none() && self.id % 12 == 5)
    }

    /// fuel a jump of `ly` takes it, laden as it is, t
    fn jump_fuel(&self, ly: f64) -> f32 {
        let mass = CLASSES[self.class].mass(self.cargo.iter().sum()) + self.fuel as f64;
        crate::ships::jump_fuel(ly, mass) as f32
    }

    /// its main engine, laden as it is, m/s^2 (by its engines' mark)
    fn accel(&self) -> f64 {
        CLASSES[self.class].perf(self.cargo.iter().sum()).main * engine_k(self.arms.engines)
    }

    /// how it flies, laden as it is, with its engines
    fn perf(&self) -> Perf {
        let mut p = CLASSES[self.class].perf(self.cargo.iter().sum());
        // (damaged engines push less; wrecked, barely: it limps)
        let e = self.health.of(crate::modules::Kind::Engines, 0) as f64;
        let k = engine_k(self.arms.engines) * (0.1 + 0.9 * e);
        p.main *= k;
        p.retro *= k;
        let r = self.health.of(crate::modules::Kind::Thrusters, 0) as f64;
        p.ang *= 0.1 + 0.9 * r;
        p.rcs *= 0.1 + 0.9 * r;
        p
    }

    /// how far its jump drive reaches, ly
    pub fn reach(&self) -> f64 {
        galaxy::drive_range(self.arms.drive)
    }

    /// how long its jump drive takes to warm up, s
    pub fn warmup(&self) -> f64 {
        crate::modules::drive_warmup(self.arms.drive)
    }

    pub fn is_warship(&self) -> bool {
        CLASSES[self.class].spec().role == crate::ships::Role::Military
    }

    /// how much firepower it carries (jettison.rs)
    pub fn threat(&self) -> f64 {
        let a = &self.arms;
        crate::jettison::threat(&a.turrets, a.bays as u32, a.missiles.len() as u32, a.railgun)
    }

    /// a patrol that hasn't the fuel for its next jump and a margin
    fn needs_fuel(&self, sys: usize, ports: &[Port]) -> bool {
        let Some(p) = &self.patrol else { return false };
        let to = p.next();
        let ly = ports[sys].near.iter().find(|n| n.0 == to).map_or(0.0, |n| n.1);
        self.fuel < self.jump_fuel(ly) + 0.5 || self.fuel < tank(self.class) * 0.4
    }

    /// it has jumped from `from` to `to`: the fuel it burnt, and (on
    /// patrol) on round its route
    fn jumped(&mut self, from: usize, to: usize, ports: &[Port]) {
        let ly = ports[from].near.iter().find(|n| n.0 == to).map_or(0.0, |n| n.1);
        self.fuel = (self.fuel - self.jump_fuel(ly)).max(0.0);
        if let Some(p) = &mut self.patrol {
            if p.route.get((p.at + 1) % p.route.len()) == Some(&to) {
                p.at = (p.at + 1) % p.route.len();
            } else if let Some(k) = p.route.iter().position(|&s| s == to) {
                p.at = k;
            }
        }
    }
}

/// the engines' push, by their mark, against Mk1s
fn engine_k(mk: u8) -> f64 {
    [1.0, 1.3, 1.65][(mk.clamp(1, 3) - 1) as usize]
}

/// an NPC's fuel tank, t
/// a ship of class `class`'s tank, t
fn tank(class: usize) -> f32 {
    CLASSES[class].fuel_cap
}

/// A warship's patrol: the systems of its round (each in reach of the
/// last, and of the first from the last), and which it is at.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Patrol {
    pub route: Vec<usize>,
    pub at: usize,
}

impl Patrol {
    /// the next system of the round
    pub fn next(&self) -> usize {
        self.route[(self.at + 1) % self.route.len()]
    }
}
/// waiting for a port, the timetable looks again after this long, s
const RETRY: f64 = 10.0 * 60.0;
/// backing out of a port, s
const UNDOCK_SECS: f64 = 25.0;

/// Where a ship is in its timetable.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub enum Leg {
    /// docked at `sys`'s station until `until`
    Docked { sys: usize, until: f64 },
    /// leaving `sys` for `to`, jumping at `jump_at`
    Leaving { sys: usize, to: usize, jump_at: f64 },
    /// arrived in `sys`, docking at `dock_at`
    Approaching { sys: usize, dock_at: f64 },
    /// a raider lying in wait in `sys` until `until`: by its star (for
    /// ships jumping in), or (`station`) a safe way off its station (for
    /// ships leaving it)
    Lurking { sys: usize, until: f64, station: bool },
    /// a warship of a defence force, guarding object `obj` in `sys` until
    /// `until` (then it stands down, gone)
    Guarding { sys: usize, obj: u32, until: f64 },
    /// destroyed: gone for good
    Lost,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Npc {
    pub id: u32,
    pub name: String,
    pub class: usize,
    pub cargo: [u32; market::N_GOODS],
    pub leg: Leg,
    /// what is left of its hull, 0..1
    pub hull: f32,
    pub arms: Arms,
    /// fired on: until when it fights back (game time), and when it may
    /// fire its next missile
    pub alert_until: f64,
    /// each system's durability
    pub health: crate::systems::Health,
    pub next_fire: f64,
    /// its railgun charged again at (game time)
    pub next_rail: f64,
    /// fuel in its tank, t
    pub fuel: f32,
    /// a warship's round
    pub patrol: Option<Patrol>,
    /// the faction it flies for (None: its own), and its home system (whose
    /// station it belongs to)
    pub faction: Option<u8>,
    pub home: usize,
    /// a miner: it works the asteroids of its home system, and brings the
    /// ore to its station
    pub miner: bool,
    /// a raider: it flies scavenger runs from its haven (its faction raids)
    pub raider: bool,
    /// the bounty on it, paid to whoever brings it down, cr (0: none)
    pub bounty: i64,
    rng: Rng,
    /// scanned by the player since it last docked: its cargo and where it
    /// is bound known
    #[serde(default)]
    pub scanned: bool,
    /// one of a station's defence force: it keeps by its station, and goes
    /// back to it after a hunt
    #[serde(default)]
    pub post: bool,
}

/// What a ship carries to fight with, in its external slots: missile
/// bays (and the missiles in them, by mark) and point defence turrets.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Arms {
    pub bays: u8,
    /// its point defence turrets' marks
    pub turrets: Vec<u8>,
    pub missiles: Vec<u8>,
    /// its railgun's mark (0: none)
    pub railgun: u8,
    /// its engines' and its jump drive's marks
    pub engines: u8,
    pub drive: u8,
    /// drones aboard, to fetch the cargo of what it brings down
    pub drones: u8,
    /// its signal jammer's mark (0: none): scans of it fail the more
    #[serde(default)]
    pub jammer: u8,
}

impl Arms {
    /// what sits in its external slots: bays, then turrets, then the
    /// railgun
    pub fn slots(&self) -> crate::modules::Slots {
        crate::modules::Slots::standard(0, self.bays as usize, &self.turrets, self.railgun)
    }

    /// Some ships are armed: about two in five carry missile bays, about
    /// half point defence, as many as their external slots hold. From a
    /// generator of its own (by the ship's id), so the traffic is as it was.
    fn for_ship(id: u32, class: usize) -> Arms {
        let mut rng = Rng::new((id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA2_35);
        let mut slots = CLASSES[class].external_slots() as i64;
        let mut a = Arms { engines: 1, drive: 1, ..default() };
        // its engines and jump drive: mostly its class's and Mk1s; better
        // now and then, warships' better still
        let stock = CLASSES[class].spec().stock_engines;
        let r = rng.f64();
        a.engines = (stock as i64 + if r < 0.15 { -1 } else if r > 0.8 { 1 } else { 0 }).clamp(1, 3) as u8;
        let r = rng.f64();
        a.drive = if r < 0.7 { 1 } else if r < 0.95 { 2 } else { 3 };
        // a jammer now and then: warships more often, and better ones (its
        // own draw, the rest of its fit as it was)
        let mut jr = Rng::new((id as u64).wrapping_mul(0xD1B5_4A32_D192_ED03) ^ 0x7A33);
        let military = CLASSES[class].spec().role == crate::ships::Role::Military;
        let (p, best) = if military { (0.35, 3) } else { (0.15, 2) };
        if jr.f64() < p {
            a.jammer = jr.int(1, best) as u8;
        }
        if CLASSES[class].spec().role == crate::ships::Role::Military {
            // a warship: always armed; a railgun more often than not, half
            // its ports bays, the rest turrets, better ones; its racks full
            // of better missiles; a longer reach
            a.drive = if rng.f64() < 0.5 { 2 } else { 3 };
            if rng.f64() < 0.65 {
                let r = rng.f64();
                a.railgun = if r < 0.4 { 1 } else if r < 0.8 { 2 } else { 3 };
                slots -= 1;
            }
            a.bays = (slots / 2).max(1) as u8;
            for _ in 0..(slots - a.bays as i64).max(0) {
                a.turrets.push(if rng.f64() < 0.5 { 2 } else { 3 });
            }
            for _ in 0..a.bays as usize * crate::weapons::NPC_TUBES {
                a.missiles.push(if rng.f64() < 0.5 { 1 } else { 2 });
            }
            return a;
        }
        // a freighter: armed or not; once in a while, a railgun
        if slots > 1 && rng.f64() < 0.04 {
            a.railgun = 1;
            slots -= 1;
        }
        if rng.f64() < 0.4 {
            a.bays = rng.int(1, (slots / 2).max(1)) as u8;
        }
        let left = slots - a.bays as i64;
        if left > 0 && rng.f64() < 0.5 {
            for _ in 0..rng.int(1, left.min(2)) {
                let r = rng.f64();
                a.turrets.push(if r < 0.6 { 1 } else if r < 0.9 { 2 } else { 3 });
            }
        }
        for _ in 0..a.bays as usize * crate::weapons::NPC_TUBES {
            let r = rng.f64();
            a.missiles.push(if r < 0.6 { 0 } else if r < 0.9 { 1 } else { 2 });
        }
        a
    }

    /// A raider's: the best engines and a long-reaching drive, a drone in
    /// one slot, a turret in another, the rest missile bays full of good
    /// missiles.
    fn raider(id: u32, class: usize) -> Arms {
        let mut rng = Rng::new((id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x4A_1D);
        let slots = CLASSES[class].external_slots() as i64;
        let mut a = Arms { engines: 3, drive: if rng.f64() < 0.5 { 2 } else { 3 }, drones: 1, ..default() };
        a.turrets.push(if rng.f64() < 0.5 { 2 } else { 3 });
        a.bays = (slots - 2).max(1) as u8;
        for _ in 0..a.bays as usize * crate::weapons::NPC_TUBES {
            a.missiles.push(if rng.f64() < 0.4 { 1 } else { 2 });
        }
        a
    }

    /// how its model shows them, on a ship of class `class` (with its
    /// class's engines)
    pub fn marks(&self, class: usize) -> ship_model::Marks {
        let n = crate::weapons::NPC_TUBES;
        let mut loaded = [[0u8; crate::weapons::SLOTS]; 6];
        for (k, &m) in self.missiles.iter().enumerate().take(6 * n) {
            loaded[k / n][k % n] = m + 1;
        }
        let _ = class;
        ship_model::Marks { engines: self.engines, slots: self.slots(), loaded, ..ship_model::Marks::STANDARD }
    }
}

/// What a ship flying in the player's system is doing.
#[derive(Clone, Copy, Debug)]
enum Mode {
    /// unloading at `unload_at`, loading and planning at `load_at`, leaving
    /// at `until`
    Docked { port: usize, unload_at: f64, load_at: f64, until: f64 },
    Undocking { port: usize, until: f64 },
    /// burning clear, out along `out` while near the station
    Departing { to: usize, out: DVec3 },
    Arriving(Autopilot),
    Waiting,
    Docking(Docking),
    /// a warship hunting the player: closing in, then its nose on the
    /// player, firing
    Hunting,
    /// a miner flying out to its rock (the body), the autopilot into orbit
    /// round it
    Prospecting(Autopilot),
    /// a miner at work, turning with its rock: `off` from the rock's
    /// middle in the rock's own frame, easing down to `want` (hovering
    /// over a spot on the surface), its drones at work, until `until`
    Mining { rock: usize, off: DVec3, want: DVec3, since: f64, until: f64 },
    /// a raider lying in wait by the star, `off` from where jumps end,
    /// until `until`
    Lurking { off: DVec3, until: f64 },
    /// a raider watching a station from a safe way off: `off` from it (in
    /// the station's frame, moving with it), until `until`
    Watching { off: DVec3, until: f64 },
    /// a raider after a ship of the traffic, `prey` (its wait, to go back
    /// to after: by the star, or off the station)
    Raiding { prey: u32, off: DVec3, until: f64, station: bool },
    /// a raider holding while its drone fetches the containers near (its
    /// wait; since when; the drone done)
    Salvaging { off: DVec3, until: f64, since: f64, done: bool, station: bool },
    /// a ship of the traffic caught by raiders as it jumped in: running
    /// for it, until it can jump on to its station's planet
    Fleeing { until: f64 },
    /// a warship guarding an object in space: `off` from it, moving with
    /// it, until `until`
    Guarding { obj: u32, off: DVec3, until: f64 },
    /// just out of a jump at the jump point: coasting with it, taking a
    /// navigation fix, until `until`; then what it came for (`then`)
    Fixing { until: f64, then: Then },
    /// a raider on its way in from the jump point to lie in wait off the
    /// station (until `until`, once there)
    Heading { ap: Autopilot, until: f64 },
}

/// What a ship just out of a jump does once its fix is taken: in to the
/// station to dock; (a raider) lie in wait there at the jump point, or go
/// in to lie in wait off the station; each wait until `until`.
#[derive(Clone, Copy, Debug)]
enum Then {
    Dock,
    Lurk { until: f64 },
    Watch { until: f64 },
}

/// a ship out of a jump takes a navigation fix this long before it burns
/// in to its station, s (a while at the jump point for anyone waiting)
const FIX_SECS: (f64, f64) = (15.0 * 60.0, 30.0 * 60.0);

/// a distress call is heard this far off, m (ten million km: a run there
/// still worth making)
const DISTRESS_RANGE: f64 = 1.0e10;
/// others' fights are reported this near the player, m
pub const NEWS_RANGE: f64 = 100_000.0;

/// raiders see a ship this far off, m
const RAID_SEE: f64 = 60_000.0;
/// raiders off a station: how far off they wait, m, and they fall on a
/// ship leaving once it is this far from the station, m, and within this
/// of them, m
/// (in the sensors' reach of the station, to watch its traffic: seen
/// from it too)
const WATCH_OFF: (f64, f64) = (60_000.0, 90_000.0);
const WATCH_SAFE: f64 = 150_000.0;
const WATCH_SEE: f64 = 3_000_000.0;
/// a raider's drone fetches the containers this near it, m
pub const SALVAGE_RANGE: f64 = 20_000.0;
/// a ship caught by raiders takes this long to see it and start its
/// drive warming up, to jump out of it, s
const FLEE_REACT: f64 = 3.0;
/// a raider gives up on salvage after this long, s
const SALVAGE_SECS: f64 = 900.0;

struct Live {
    idx: usize,
    pos: DVec3,
    vel: DVec3,
    rot: DQuat,
    mode: Mode,
    thrust: f64,
    rcs: DVec3,
    /// angular velocity (world frame), rad/s, and the thrusters' push on it
    spin: DVec3,
    torque: DVec3,
    to: usize,
    entity: Entity,
    shown: usize,
    /// dodging a missile: the way it burns
    evade: Option<DVec3>,
    /// a missile near: the way it turns its nose, for its turrets
    face: Option<DVec3>,
    /// its jump drive warming up: when it will be ready (game time)
    warm: Option<f64>,
}

/// a system's market and size, for planning routes
struct Port {
    economy: Economy,
    seed: u64,
    /// docking ports the timetable assumes
    ports: usize,
    /// the systems within the longest jump drive's reach, and how far, ly
    near: Vec<(usize, f64)>,
    /// how far from the station ships jump in, m
    arrival: f64,
    /// it has a station (to dock at, trade with)
    has_station: bool,
    /// what its rocks yield (its miners bring it home)
    ore: Option<usize>,
    /// whose its station is (what is outlawed there)
    owner: Option<u8>,
    /// how many times over what a ship unloads or loads here counts in the
    /// station's stock: the traffic comes from the jump point by the star,
    /// so less often than when it jumped in by the planet, and this keeps
    /// the market's pace as it was
    deliver: f64,
}

/// What each delivery to a station counts for (Port::deliver): a ship's
/// round there now (a long way in from the jump point, a longer stay) over
/// what it was (in from 30 planet radii out, a few minutes docked), shared
/// among the traffic's TRAFFIC_K times as many ships. `planet_r` and
/// `orbit_r`: the station's planet's radius and its distance from the
/// star, m.
fn delivery_k(planet_r: f64, orbit_r: f64) -> f64 {
    // (a typical ship of the traffic's push, m/s2)
    const A: f64 = 28.0;
    let was = 6.5 * 60.0 + LEAVE_TIME + come_secs(planet_r * ARRIVAL_RADII, A);
    let now = (STAY_MIN + STAY_MAX) * 0.5 + LEAVE_TIME + come_secs(orbit_r, A);
    (now / (was * TRAFFIC_K)).max(1.0)
}

impl Port {
    /// how long `npc` takes to come in from the arrival point, s
    fn come_secs(&self, npc: &Npc) -> f64 {
        come_secs(self.arrival, npc.accel())
    }
}

#[derive(Resource)]
pub struct Fleet {
    pub npcs: Vec<Npc>,
    live: Vec<Live>,
    ports: Vec<Port>,
    /// the system flown for real, and the game time it has been run to
    system: usize,
    run_to: f64,
    /// where the player is (system frame), how fast, and when: the hunters
    /// close on it
    player: (DVec3, DVec3, f64),
    /// the player's ship out in space (not docked, not wrecked): how far
    /// its hull reaches from its middle, m (for the ships keeping clear)
    player_r: Option<f64>,
    /// news for the message log (warships taking up the hunt)
    pub news: Vec<String>,
    /// the player's standing with each faction (the raiders weigh it up
    /// before they come for it), and the packs that let it pass lately
    /// (their first raider's id, until when)
    pub standing: [f32; crate::factions::N_FACTIONS],
    spared: Vec<(u32, f64)>,
    /// goods the ships flying in the player's system have unloaded at its
    /// station (positive) or loaded there (negative), not yet put to the
    /// station's stock
    pub traded: [i64; market::N_GOODS],
    /// the pirates the player has a bounty on: they don't fall on it
    /// unprovoked (they know it hunts them, and keep their heads down)
    pub quarry: Vec<u32>,
    /// ships of the traffic letting their cargo go (jettison.rs puts it
    /// adrift), and why
    pub jettisons: Vec<(u32, crate::jettison::Why)>,
    /// raiders come for the player unprovoked (not since provoked by it):
    /// they break off if it lets its cargo go
    raiding_player: Vec<u32>,
    /// ships that have let all their cargo go (firing on them after costs
    /// standing)
    gave_up: Vec<u32>,
    /// the ships under attack that have weighed up letting their cargo go:
    /// at which stages (bits: 0 attacked, 1 hull under half, 2 under a
    /// quarter, 3 caught running)
    weighed: Vec<(u32, u8)>,
}

impl Leg {
    /// the system the ship is in (usize::MAX: lost)
    pub fn sys(&self) -> usize {
        match *self {
            Leg::Docked { sys, .. } | Leg::Leaving { sys, .. } | Leg::Approaching { sys, .. } => sys,
            Leg::Lurking { sys, .. } => sys,
            Leg::Guarding { sys, .. } => sys,
            Leg::Lost => usize::MAX,
        }
    }
}

/// Choose where `npc` goes next from `sys`, and load its hold with what
/// pays best there: one of the best few runs, so not every ship takes the
/// same one. None if there is nowhere to go.
fn plan(npc: &mut Npc, sys: usize, ports: &[Port]) -> Option<usize> {
    let here = market::prices(ports[sys].economy, ports[sys].seed);
    let mut best: Vec<(i64, usize, usize)> = Vec::new();
    for &(to, ly) in &ports[sys].near {
        if ly > npc.reach() || !ports[to].has_station {
            continue;
        }
        let there = market::prices(ports[to].economy, ports[to].seed);
        for g in 0..market::N_GOODS {
            // contraband: only a smuggler carries it, from where it is
            // legal, and best to where it is outlawed (dear there)
            let mut sell = market::sell_price(there[g]);
            if g >= market::CONTRABAND {
                if !npc.smuggler() || market::illegal(ports[sys].owner, g) {
                    continue;
                }
                if market::illegal(ports[to].owner, g) {
                    sell = (sell as f64 * market::SMUGGLE_K) as i64;
                }
            }
            best.push((sell - here[g], to, g));
        }
    }
    if best.is_empty() {
        return None;
    }
    best.sort_by(|a, b| b.0.cmp(&a.0));
    let pick = npc.rng.int(0, (best.len() as i64 - 1).min(2)) as usize;
    let (profit, to, good) = best[pick];
    let cap = CLASSES[npc.class].capacity as f64;
    // a full hold for a paying run; a part load otherwise
    let fill = if profit > 0 { npc.rng.range(0.6, 1.0) } else { npc.rng.range(0.1, 0.4) };
    npc.cargo = [0; market::N_GOODS];
    npc.cargo[good] = (cap * fill).round().max(1.0) as u32;
    Some(to)
}

/// the station the traffic flies to (the system's first): the traffic
/// flies only in systems that have one
fn hub(model: &SystemModel) -> usize {
    model.hub.expect("the traffic flies only where there is a station")
}

/// a hunter closes to this far from the player before turning its nose on
/// it, m (inside its turrets' reach)
const HUNT_CLOSE: f64 = 3_000.0;
/// warships this near a ship fired on (or the player firing) take up the
/// hunt, m
const PATROL_RANGE: f64 = 100_000.0;

/// What a ship does on arriving at the station: a patrol fuelled for its
/// next jump turns and burns away for it; anything else waits for a port.
fn arrived(l: &mut Live, npc: &mut Npc, model: &SystemModel, ports: &[Port], t: f64) -> Mode {
    if npc.patrol.is_some() && !npc.needs_fuel(model.index, ports) {
        l.to = npc.patrol.as_ref().unwrap().next();
        let (sp, _, _) = model.station_frame(hub(model), t);
        return Mode::Departing { to: l.to, out: (l.pos - sp).normalize_or(DVec3::X) };
    }
    Mode::Waiting
}

/// A miner `rel` from its rock's middle at game time `t` (system frame),
/// setting to work: where it is in the rock's own frame, and where it is
/// to hover, straight down from there: over the surface under it, by a
/// twentieth of the rock's radius (clear of the lumps round the spot) and
/// some.
fn hover_over(model: &SystemModel, rock: usize, rel: DVec3, t: f64) -> (DVec3, DVec3) {
    let b = &model.bodies[rock];
    let local = crate::world::rock_rotation(model, rock, t).inverse().as_dquat() * rel;
    let dir = local.normalize_or(DVec3::Y);
    let (spot, _) = crate::world::asteroid_ground(b.seed, dir.as_vec3());
    (local, dir * (spot.length() as f64 * b.radius * 1.05 + 400.0))
}

/// how fast a miner closes in to its hover, m/s
const MINER_EASE: f64 = 60.0;

/// A raider arriving in `sys` on its run: lying in wait by the star, or,
/// at a big station (three ports or more), as often off the station.
fn lurk(npc: &mut Npc, sys: usize, ports: &[Port], at: f64) -> Leg {
    let station = ports[sys].ports >= 3 && npc.rng.f64() < 0.5;
    Leg::Lurking { sys, until: at + npc.rng.range(LURK_MIN, LURK_MAX), station }
}

/// A rock for a miner to work at game time `t`: one of the two of the
/// system's asteroids with ore nearest its station (a miner works the
/// rocks near home, not those an AU off).
fn pick_rock(model: &SystemModel, t: f64, rng: &mut Rng) -> Option<usize> {
    let sp = model.station_frame(hub(model), t).0;
    let mut rocks: Vec<(usize, f64)> = (0..model.bodies.len())
        .filter(|&i| model.bodies[i].kind == BodyKind::Asteroid && model.bodies[i].ore.is_some())
        .map(|i| (i, (model.state(i, t).0 - sp).length()))
        .collect();
    rocks.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    // (no further than three times the nearest is)
    let near = rocks.first().map_or(0.0, |r| r.1 * 3.0);
    rocks.retain(|r| r.1 <= near);
    rocks.truncate(2);
    (!rocks.is_empty()).then(|| rocks[rng.int(0, rocks.len() as i64 - 1) as usize].0)
}

/// Where `npc` goes next from `sys`: a patrol, the next system of its
/// round (refuelled, docked); a freighter, where its load pays (`plan`).
fn next_stop(npc: &mut Npc, sys: usize, ports: &[Port]) -> Option<usize> {
    if npc.raider {
        // a raider, fuelled, its hold emptied (the loot sold): off on a
        // run to a system near with a station, ships coming and going
        npc.cargo = [0; market::N_GOODS];
        npc.fuel = tank(npc.class);
        let options: Vec<usize> = ports[sys].near.iter().filter(|n| n.0 != npc.home && n.1 <= npc.reach() && ports[n.0].has_station).map(|n| n.0).collect();
        return (!options.is_empty()).then(|| options[npc.rng.int(0, options.len() as i64 - 1) as usize]);
    }
    match &npc.patrol {
        Some(p) => {
            npc.cargo = [0; market::N_GOODS];
            npc.fuel = tank(npc.class);
            Some(p.next())
        }
        None => plan(npc, sys, ports),
    }
}

/// The fleets of all systems, from the galaxy's seed.
pub fn generate(galaxy: &Galaxy) -> Fleet {
    let mut rng = Rng::new(galaxy::GALAXY_SEED ^ 0xF1EE7);
    let mut ports = Vec::new();
    let mut npcs = Vec::new();
    // the classes the traffic is drawn from: freighters by size, and the
    // warships
    let cargo_classes: Vec<usize> = (0..CLASSES.len()).filter(|&c| CLASSES[c].spec().role == crate::ships::Role::Cargo).collect();
    let navy: Vec<usize> = (0..CLASSES.len()).filter(|&c| CLASSES[c].spec().role == crate::ships::Role::Military).collect();
    for (i, sys) in galaxy.systems.iter().enumerate() {
        let info = galaxy::generate_system(sys);
        // (a system with no station sees no ships of its own, and none
        // come to it)
        let hub = info.hub();
        let size = hub.map_or(0.0, |h| h.size());
        ports.push(Port {
            economy: hub.map_or(Economy::Mining, |h| h.economy),
            seed: hub.map_or(0, |h| h.seed),
            ports: hub.map_or(0, |_| 1 + (size * 5.0).round() as usize),
            near: galaxy::neighbours(&galaxy.systems, i, galaxy::drive_range(3)).into_iter().map(|n| (n.0, sys.pos.distance(galaxy.systems[n.0].pos))).collect(),
            // (from the jump point by the star, out to the station's planet)
            arrival: info.planets.get(hub.map_or(0, |h| h.planet)).map_or(1e10, |p| p.orbit_radius),
            deliver: info.planets.get(hub.map_or(0, |h| h.planet)).map_or(1.0, |p| delivery_k(p.radius, p.orbit_radius)),
            has_station: hub.is_some(),
            ore: info.asteroids.iter().find_map(|a| a.ore),
            owner: hub.and_then(crate::factions::station_owner),
        });
        let count = if hub.is_some() { ((2.0 + (size * 12.0).round() as f64) * TRAFFIC_K) as usize } else { 0 };
        for _ in 0..count {
            // bigger worlds see bigger ships; now and then a warship
            let hi = (2.0 + size * (cargo_classes.len() - 2) as f32).round() as i64;
            let mut class = cargo_classes[rng.int((hi - 5).max(0), hi.min(cargo_classes.len() as i64 - 1)) as usize];
            let warship = !navy.is_empty() && rng.f64() < 0.12;
            if warship {
                class = navy[rng.int(0, navy.len() as i64 - 1) as usize];
            }
            let id = npcs.len() as u32;
            let faction = crate::factions::ship_owner(warship, false, rng.f64());
            let prefix = match (warship, faction) {
                (true, Some(crate::factions::PIRATES)) => "Raider",
                (true, _) => "CNS",
                _ => rng.pick(&["MV", "SS", "CV", "MS"]),
            };
            let name = format!("{prefix} {}", galaxy::make_name(&mut rng));
            npcs.push(Npc {
                id,
                name,
                class,
                cargo: [0; market::N_GOODS],
                leg: Leg::Docked { sys: i, until: rng.range(0.0, STAY_MAX) },
                hull: 1.0,
                arms: Arms::for_ship(id, class),
                alert_until: 0.0,
                health: crate::systems::Health::default(),
                next_fire: 0.0,
                next_rail: 0.0,
                fuel: tank(class),
                patrol: None,
                faction,
                home: i,
                miner: false,
                raider: false,
                bounty: 0,
                rng: Rng::new(rng.next_u64()),
                scanned: false,
                post: false,
            });
            // a merchant house's freighters fly its own quick drives, some
            // of them (by the ship's id, so the rest is as it was)
            let n = npcs.last_mut().unwrap();
            let roll = ((id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f64 / (1u64 << 24) as f64;
            if !n.is_warship() && roll < 0.4 {
                match n.faction {
                    Some(2) => n.arms.drive = 4,
                    Some(3) => n.arms.drive = 5,
                    _ => {}
                }
            }
        }
        // the miners: a few in a system with a station and rocks worth
        // working, small haulers flying for a mining corporation
        let rocks = info.asteroids.iter().chain(info.planets.iter().flat_map(|p| p.moons.iter())).filter(|s| s.asteroid && s.ore.is_some()).count();
        if hub.is_some() && rocks > 0 {
            let haulers: Vec<usize> = ["Mule", "Dart", "Tanker", "Mayak"].iter().filter_map(|n| CLASSES.iter().position(|c| c.name == *n)).collect();
            for _ in 0..rng.int(1, 3) {
                let id = npcs.len() as u32;
                let class = haulers[rng.int(0, haulers.len() as i64 - 1) as usize];
                npcs.push(Npc {
                    id,
                    name: format!("MX {}", galaxy::make_name(&mut rng)),
                    class,
                    cargo: [0; market::N_GOODS],
                    leg: Leg::Docked { sys: i, until: rng.range(0.0, STAY_MAX) },
                    hull: 1.0,
                    arms: Arms::for_ship(id, class),
                    alert_until: 0.0,
                    health: crate::systems::Health::default(),
                    next_fire: 0.0,
                    next_rail: 0.0,
                    fuel: tank(class),
                    patrol: None,
                    faction: crate::factions::ship_owner(false, true, rng.f64()),
                    home: i,
                    miner: true,
                    raider: false,
                    bounty: 0,
                    rng: Rng::new(rng.next_u64()),
                    scanned: false,
                    post: false,
                });
            }
        }
        // a raiding faction's haven: its raiders, fast attack ships (patrol
        // boats and gunboats), armed, each with a drone
        let owner = hub.and_then(crate::factions::station_owner);
        if let Some(f) = owner.filter(|&f| crate::factions::FACTIONS[f as usize].raids) {
            let fast: Vec<usize> = ["Kestrel", "Lancer"].iter().filter_map(|n| CLASSES.iter().position(|c| c.name == *n)).collect();
            for _ in 0..rng.int(3, 5) {
                let id = npcs.len() as u32;
                let class = fast[rng.int(0, fast.len() as i64 - 1) as usize];
                npcs.push(Npc {
                    id,
                    name: format!("Raider {}", galaxy::make_name(&mut rng)),
                    class,
                    cargo: [0; market::N_GOODS],
                    leg: Leg::Docked { sys: i, until: rng.range(0.0, STAY_MAX) },
                    hull: 1.0,
                    arms: Arms::raider(id, class),
                    alert_until: 0.0,
                    health: crate::systems::Health::default(),
                    next_fire: 0.0,
                    next_rail: 0.0,
                    fuel: tank(class),
                    patrol: None,
                    faction: Some(f),
                    home: i,
                    miner: false,
                    raider: true,
                    // (some wanted: a bounty on them, 2,000 to 15,000 cr)
                    bounty: if rng.f64() < 0.4 { rng.int(4, 30) * 500 } else { 0 },
                    rng: Rng::new(rng.next_u64()),
                    scanned: false,
                    post: false,
                });
            }
        }
    }
    // the warships' rounds: from home, a few jumps on, each to a system
    // not yet on it, as far as its drive reaches; then back the way it
    // came (so the round closes, whatever the map)
    for npc in npcs.iter_mut().filter(|n| n.is_warship() && !n.raider) {
        let home = npc.leg.sys();
        let mut route = vec![home];
        let hops = npc.rng.int(3, 5) as usize;
        for _ in 0..hops {
            let here = *route.last().unwrap();
            let options: Vec<usize> = ports[here].near.iter().filter(|n| n.1 <= npc.reach() && ports[n.0].has_station && !route.contains(&n.0)).map(|n| n.0).collect();
            if options.is_empty() {
                break;
            }
            route.push(options[npc.rng.int(0, options.len() as i64 - 1) as usize]);
        }
        // (none to go to: a round of one, home)
        let back: Vec<usize> = if route.len() > 2 { route[1..route.len() - 1].iter().rev().copied().collect() } else { Vec::new() };
        route.extend(back);
        npc.fuel = tank(npc.class) * npc.rng.range(0.5, 1.0) as f32;
        npc.patrol = Some(Patrol { route, at: 0 });
    }
    // spread them out: some have already left, some are on their way in
    for npc in npcs.iter_mut() {
        let sys = npc.leg.sys();
        let r = npc.rng.f64();
        if npc.raider {
            // (at home, to start)
        } else if npc.miner {
            // (some out at their rocks, on their way back, laden)
            if r < 0.5 {
                npc.leg = Leg::Approaching { sys, dock_at: npc.rng.range(0.0, MINE_TRIP) };
                if let Some(g) = ports[sys].ore {
                    npc.cargo[g] = CLASSES[npc.class].capacity;
                }
            }
        } else if r < 0.3 {
            if let Some(to) = next_stop(npc, sys, &ports) {
                let jump_at = npc.rng.range(0.0, LEAVE_TIME);
                npc.leg = Leg::Leaving { sys, to, jump_at };
            }
        } else if r < 0.6 {
            // on its way in, with a load from a neighbour
            if let (Some(&(from, _)), None) = (ports[sys].near.first(), &npc.patrol) {
                plan(npc, from, &ports);
            }
            let come = ports[sys].come_secs(npc);
            npc.leg = Leg::Approaching { sys, dock_at: npc.rng.range(0.0, come) };
        }
    }
    // the stations' defence forces: gunships of the station's faction,
    // keeping by it, more and heavier the bigger it is (none at the
    // smallest, nor at an independent one)
    let mut navy_by_size = navy.clone();
    navy_by_size.sort_by(|&a, &b| CLASSES[a].dry_t.partial_cmp(&CLASSES[b].dry_t).unwrap());
    for (i, sys) in galaxy.systems.iter().enumerate() {
        let info = galaxy::generate_system(sys);
        let Some(hub) = info.hub() else { continue };
        let Some(owner) = crate::factions::station_owner(hub) else { continue };
        let size = hub.size();
        let n = if size < 0.25 {
            0
        } else if size < 0.5 {
            rng.int(1, 2)
        } else if size < 0.75 {
            rng.int(2, 3)
        } else {
            rng.int(3, 5)
        };
        // (the lighter classes for the smaller stations)
        let top = ((size * navy_by_size.len() as f32).ceil() as usize).clamp(1, navy_by_size.len());
        for _ in 0..n {
            let id = npcs.len() as u32;
            let class = navy_by_size[rng.int(0, top as i64 - 1) as usize];
            npcs.push(Npc {
                id,
                name: format!("SDF {}", galaxy::make_name(&mut rng)),
                class,
                cargo: [0; market::N_GOODS],
                leg: Leg::Guarding { sys: i, obj: STATION_POST, until: f64::INFINITY },
                hull: 1.0,
                arms: Arms::for_ship(id, class),
                alert_until: 0.0,
                health: crate::systems::Health::default(),
                next_fire: 0.0,
                next_rail: 0.0,
                fuel: tank(class),
                patrol: None,
                faction: Some(owner),
                home: i,
                miner: false,
                raider: false,
                bounty: 0,
                rng: Rng::new(rng.next_u64()),
                scanned: false,
                post: true,
            });
        }
    }
    // every ship's registration after its name: its faction's tag (IND
    // for an independent) and a number, so ships of a name tell apart
    for n in npcs.iter_mut() {
        n.name = format!("{} {}", n.name, registration(n.id, n.faction));
    }
    // the cargo traffic at the start of time somewhere on its round: most
    // on the long way in from the jump point, the rest docked (not every
    // ship at once crowding its station)
    let mut spread = Rng::new(0x5EED_7A5F);
    for n in npcs.iter_mut().filter(|n| !n.raider && !n.post && !n.miner && !n.is_warship()) {
        let Leg::Docked { sys, .. } = n.leg else { continue };
        let come = ports[sys].come_secs(n);
        let stay = (STAY_MIN + STAY_MAX) * 0.5;
        if spread.f64() < come / (come + stay) {
            n.leg = Leg::Approaching { sys, dock_at: spread.range(0.0, come) };
        }
    }
    Fleet { npcs, live: Vec::new(), ports, system: usize::MAX, run_to: 0.0, player: (DVec3::ZERO, DVec3::ZERO, 0.0), player_r: None, news: Vec::new(), traded: [0; market::N_GOODS], standing: [0.0; crate::factions::N_FACTIONS], spared: Vec::new(), quarry: Vec::new(), jettisons: Vec::new(), raiding_player: Vec::new(), gave_up: Vec::new(), weighed: Vec::new() }
}

/// How likely raiders of a faction the player stands at `s` with are to
/// come for it: even at 0, always at -20 or worse, never at +20 or better.
pub fn raid_chance(s: f32) -> f64 {
    ((20.0 - s as f64) / 40.0).clamp(0.0, 1.0)
}

/// A ship's registration: its faction's tag and a four-figure number,
/// from its id ("LFL-4821").
pub fn registration(id: u32, faction: Option<u8>) -> String {
    let tag = faction.map_or("IND", |f| crate::factions::FACTIONS[f as usize].tag);
    let n = 1000 + (id as u64).wrapping_mul(2_654_435_761) % 9000;
    format!("{tag}-{n:04}")
}

impl Fleet {
    /// Run the timetable of the ships away from the player to time `t`.
    /// Ships in the player's system are left alone: those fly for real.
    fn run_timetable(&mut self, t: f64) {
        let Fleet { npcs, ports, system, .. } = self;
        let mut docked = vec![0usize; ports.len()];
        for n in npcs.iter() {
            if let Leg::Docked { sys, .. } = n.leg {
                docked[sys] += 1;
            }
        }
        let mut arrivals: Vec<(usize, usize, f64)> = Vec::new();
        let mut departures: Vec<(usize, usize, f64)> = Vec::new();
        for (k, npc) in npcs.iter_mut().enumerate() {
            for _ in 0..8 {
                if npc.leg.sys() == *system {
                    break;
                }
                match npc.leg {
                    // a miner: out to its rocks, and back with a load
                    Leg::Docked { sys, until } if t >= until && npc.miner => {
                        docked[sys] -= 1;
                        // (the trip out and back: home laden with the rocks' ore)
                        npc.cargo = [0; market::N_GOODS];
                        if let Some(g) = ports[sys].ore {
                            npc.cargo[g] = CLASSES[npc.class].capacity;
                        }
                        npc.leg = Leg::Approaching { sys, dock_at: until + MINE_TRIP * npc.rng.range(0.8, 1.2) };
                    }
                    Leg::Docked { sys, until } if t >= until => match next_stop(npc, sys, ports) {
                        Some(to) => {
                            docked[sys] -= 1;
                            let jump_at = until + LEAVE_TIME * npc.rng.range(0.7, 1.3);
                            npc.leg = Leg::Leaving { sys, to, jump_at };
                            // (prey, perhaps, for raiders off the station)
                            if !npc.is_warship() && !npc.raider {
                                departures.push((k, sys, until));
                            }
                        }
                        None => npc.leg = Leg::Docked { sys, until: until + STAY_MAX },
                    },
                    Leg::Leaving { sys, to, jump_at } if t >= jump_at => {
                        npc.jumped(sys, to, ports);
                        if npc.raider && to != npc.home {
                            // there: to lie in wait by its star
                            npc.leg = lurk(npc, to, ports, jump_at);
                        } else {
                            let dock_at = jump_at + ports[to].come_secs(npc) * npc.rng.range(0.9, 1.1);
                            npc.leg = Leg::Approaching { sys: to, dock_at };
                            // (prey, perhaps, for raiders waiting there)
                            if !npc.is_warship() && to != *system {
                                arrivals.push((k, to, jump_at));
                            }
                        }
                    }
                    Leg::Guarding { until, .. } if t >= until => {
                        // its watch over: stood down (back to its base,
                        // out of the game)
                        npc.leg = Leg::Lost;
                    }
                    Leg::Lurking { sys, until, .. } if t >= until => {
                        // the wait over: home
                        let home = npc.home;
                        npc.leg = Leg::Leaving { sys, to: home, jump_at: until + LEAVE_TIME * 0.2 };
                    }
                    Leg::Approaching { sys, dock_at } if t >= dock_at && npc.patrol.is_some() && !npc.needs_fuel(sys, ports) => {
                        // a patrol, fuelled: at the station, it turns and
                        // burns away for the next system of its round
                        let to = npc.patrol.as_ref().unwrap().next();
                        npc.leg = Leg::Leaving { sys, to, jump_at: dock_at + LEAVE_TIME * npc.rng.range(0.4, 0.7) };
                    }
                    Leg::Approaching { sys, dock_at } if t >= dock_at => {
                        if docked[sys] < ports[sys].ports {
                            docked[sys] += 1;
                            let stay = npc.rng.range(STAY_MIN, STAY_MAX);
                            npc.cargo = [0; market::N_GOODS];
                            // (its hull mended in port)
                            npc.hull = 1.0;
                            npc.leg = Leg::Docked { sys, until: dock_at + stay };
                            // (docked: what it carries and where it goes next
                            // unknown again)
                            npc.scanned = false;
                        } else {
                            // all ports taken: wait for one
                            npc.leg = Leg::Approaching { sys, dock_at: dock_at + RETRY };
                        }
                    }
                    _ => break,
                }
            }
        }
        // the ambushes: a ship jumping into a system where raiders lie in
        // wait (not of its own faction) may be caught: plundered of what
        // the raider's hold takes, its hull holed; the raider off home
        // with the loot
        // (those by the star catch ships jumping in; those off the station,
        // ships leaving it)
        let prey = arrivals.into_iter().map(|a| (a, false)).chain(departures.into_iter().map(|d| (d, true)));
        for ((v, sys, at), leaving) in prey {
            let lurker = (0..npcs.len()).find(|&r| {
                npcs[r].raider && npcs[r].faction != npcs[v].faction && matches!(npcs[r].leg, Leg::Lurking { sys: s, until, station } if s == sys && until > at && station == leaving)
            });
            let Some(r) = lurker else { continue };
            // (a ship with a quick drive is off again before most can close:
            // the quicker, the likelier it gets away)
            if npcs[r].rng.f64() >= AMBUSH * (npcs[v].warmup() / 20.0).sqrt() {
                continue;
            }
            let room = CLASSES[npcs[r].class].capacity;
            let mut took = 0;
            for g in 0..market::N_GOODS {
                let n = npcs[v].cargo[g].min(room.saturating_sub(took));
                npcs[v].cargo[g] -= n;
                npcs[r].cargo[g] += n;
                took += n;
            }
            npcs[v].hull = (npcs[v].hull - 0.25).max(0.3);
            let home = npcs[r].home;
            npcs[r].leg = Leg::Leaving { sys, to: home, jump_at: at + LEAVE_TIME * 0.3 };
        }
    }

    /// The ships flying in the player's system go back to the timetable
    /// (the player is leaving it); their entities go with the system's.
    pub fn leave_system(&mut self, model: &SystemModel, t: f64) {
        let sys = self.system;
        let sp = model.station_frame(hub(model), t).0;
        for l in std::mem::take(&mut self.live) {
            let npc = &mut self.npcs[l.idx];
            npc.leg = match l.mode {
                Mode::Docked { until, .. } => Leg::Docked { sys, until },
                Mode::Lurking { until, .. } => Leg::Lurking { sys, until, station: false },
                Mode::Watching { until, .. } | Mode::Heading { until, .. } | Mode::Fixing { then: Then::Watch { until }, .. } => Leg::Lurking { sys, until, station: true },
                Mode::Fixing { then: Then::Lurk { until }, .. } => Leg::Lurking { sys, until, station: false },
                Mode::Raiding { until, station, .. } | Mode::Salvaging { until, station, .. } => Leg::Lurking { sys, until, station },
                Mode::Guarding { obj, until, .. } => Leg::Guarding { sys, obj, until },
                Mode::Undocking { .. } | Mode::Departing { .. } => Leg::Leaving { sys, to: l.to, jump_at: t + LEAVE_TIME * 0.3 },
                // the rest of its way in, from where it is
                _ => Leg::Approaching { sys, dock_at: t + come_secs((l.pos - sp).length(), npc.accel()) },
            };
        }
        self.system = usize::MAX;
        // (the fights here over, the cargo adrift gone with the system)
        self.jettisons.clear();
        self.raiding_player.clear();
        self.gave_up.clear();
        self.weighed.clear();
    }
}

/// An NPC ship's model root.
#[derive(Component)]
pub struct NpcModel(pub u32);

/// An NPC ship's name label.
#[derive(Component)]
pub struct NpcLabel(pub u32);

fn spawn_model(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    npc: &Npc,
) -> (Entity, usize) {
    let shown = CLASSES[npc.class].containers_loaded(npc.cargo.iter().sum());
    let root = commands
        .spawn((Transform::default(), Visibility::default(), NpcModel(npc.id), Drives::default(), SystemEntity))
        .id();
    ship_model::build_ship(commands, root, meshes, materials, images, npc.class, shown, npc.arms.marks(npc.class));
    if let Some(f) = npc.faction {
        crate::factions::ship_decal(commands, root, meshes, materials, images, npc.class, f);
    }
    (root, shown)
}

/// The ports the player holds: docked at, and docking at.
pub type Held = [Option<usize>; 2];

pub fn held(ship: &Ship, model: &SystemModel) -> Held {
    // (the ports of the station the traffic uses)
    let at_hub = |st: usize| Some(st) == model.hub;
    [if ship.docked && at_hub(ship.station) { ship.port } else { None }, ship.docking.filter(|d| at_hub(d.station)).map(|d| d.port)]
}

/// a port nobody holds, NPC or player, no other ship hangs about in
/// front of, and ship `me` (`r` m round, at `near`) can fly in to without
/// passing another (`obstacles`); the nearest
#[allow(clippy::too_many_arguments)]
fn free_port(model: &SystemModel, held: Held, near: DVec3, t: f64, me: u32, r: f64, obstacles: &[Obstacle]) -> Option<usize> {
    (0..model.dock(hub(model)).ports.len())
        .filter(|&i| model.dock(hub(model)).free_for(i, me))
        .filter(|&i| path_clear(model, i, near, me, r, obstacles, t))
        .filter(|&i| !held.contains(&Some(i)))
        .min_by(|&a, &b| {
            let d = |i: usize| {
                let (face, dir) = model.port_frame(hub(model), i, t);
                (face + dir * 50.0 - near).length()
            };
            d(a).partial_cmp(&d(b)).unwrap()
        })
}

/// Bring ship `i` of the fleet to life in the player's system, where its
/// timetable has it.
#[allow(clippy::too_many_arguments)]
fn go_live(fleet: &mut Fleet, i: usize, model: &mut SystemModel, held: Held, t: f64) {
    let (sp, sv, _) = model.station_frame(hub(model), t);
    let planet = model.bodies[hub(model)].orbit.unwrap().parent;
    let (pp, pv) = model.state(planet, t);
    let pr = model.bodies[planet].radius;
    let npc = &mut fleet.npcs[i];
    let mut rng = Rng::new(npc.rng.next_u64());
    let nose = CLASSES[npc.class].nose;
    let accel = npc.accel();
    let (pos, vel, rot, mode, to) = match npc.leg {
        // (never in a system)
        Leg::Lost => return,
        Leg::Docked { until, .. } => match free_port(model, held, sp, t, npc.id, 0.0, &[]) {
            Some(port) => {
                let (p, v, q) = model.docked_pose(hub(model), port, t, nose);
                model.dock_mut(hub(model)).occupied[port] = Some(npc.id);
                let stay = (until - t).max(60.0);
                // the timetable unloaded it on arrival; loading still to do
                let mode = Mode::Docked { port, unload_at: -1.0, load_at: t + stay * 0.4, until: t + stay };
                (p, v, q, mode, model.index)
            }
            None => {
                let p = sp + random_dir(&mut rng) * (model.dock(hub(model)).shape.radius as f64 + 1_500.0);
                (p, sv, DQuat::IDENTITY, Mode::Waiting, model.index)
            }
        },
        Leg::Leaving { to, jump_at, .. } => {
            // somewhere on its way out, burning away from the planet
            let f = (1.0 - (jump_at - t) / LEAVE_TIME).clamp(0.0, 1.0);
            let dir = ((sp - pp).normalize() + random_dir(&mut rng) * 0.4).normalize();
            let p = pp + dir * ((sp - pp).length() + f * pr * 1.5);
            let v = pv + dir * f * 3_000.0;
            (p, v, DQuat::from_rotation_arc(DVec3::NEG_Z, dir), Mode::Departing { to, out: dir }, to)
        }
        Leg::Guarding { obj, until, .. } => {
            // by its object (or its station), a few km off, moving with it
            let off = if obj == STATION_POST { post_off(npc.id) } else { random_dir(&mut rng) * rng.range(1_500.0, 4_000.0) };
            match post_position(model, obj, t) {
                Some((op, ov)) => (op + off, ov, DQuat::from_rotation_arc(DVec3::NEG_Z, (-off).normalize()), Mode::Guarding { obj, off, until }, npc.home),
                None => return,
            }
        }
        Leg::Lurking { until, station: true, .. } => {
            // a safe way off the station, facing it
            let off = random_dir(&mut rng) * rng.range(WATCH_OFF.0, WATCH_OFF.1);
            (sp + off, sv, DQuat::from_rotation_arc(DVec3::NEG_Z, (-off).normalize()), Mode::Watching { off, until }, npc.home)
        }
        Leg::Lurking { until, .. } => {
            // by the star, a few km from where jumps end, facing the star
            let off = random_dir(&mut rng) * rng.range(2_000.0, 6_000.0);
            let (p, v) = crate::player::arrival_point(model, t);
            (p + off, v, DQuat::from_rotation_arc(DVec3::NEG_Z, (-p).normalize_or(DVec3::X)), Mode::Lurking { off, until }, npc.home)
        }
        Leg::Approaching { dock_at, .. } => {
            // come out of its jump round the jump point, by the star, and
            // on its way in from there to the station: as far along as the
            // time it has left puts it (at the jump point, just arrived),
            // its speed the jump point's out there, the station's near in
            let (jp, jv) = crate::player::arrival_spot(model, t, npc.rng.next_u64());
            let full = (jp - sp).length();
            let d = come_dist(dock_at - t, accel).clamp(5_000.0, full);
            // (the timetable's way in a little off the true one: within a
            // hundredth of it, at the jump point)
            let d = if d >= full * 0.99 { full } else { d };
            let k = d / full.max(1.0);
            let p = sp + (jp - sp) * k;
            let v = pv.lerp(jv, k);
            let rot = DQuat::from_rotation_arc(DVec3::NEG_Z, (sp - p).normalize());
            // (just out of its jump: a fix first, coasting where it came out)
            let mode = if d >= full - 1.0 { Mode::Fixing { until: t + rng.range(FIX_SECS.0, FIX_SECS.1), then: Then::Dock } } else { Mode::Arriving(Autopilot::new(hub(model))) };
            (p, v, rot, mode, model.index)
        }
    };
    // its model comes with `spawn_models`
    fleet.live.push(Live { idx: i, pos, vel, rot, mode, thrust: 0.0, rcs: DVec3::ZERO, spin: DVec3::ZERO, torque: DVec3::ZERO, to, entity: Entity::PLACEHOLDER, shown: 0, evade: None, face: None, warm: None });
}

/// Bring the ships in the player's system to life (the player has just
/// arrived, or the game has started).
#[allow(clippy::too_many_arguments)]
pub fn enter_system(
    fleet: &mut Fleet,
    model: &mut SystemModel,
    ship: &Ship,
    t: f64,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    fleet.run_timetable(t);
    fleet.system = model.index;
    fleet.run_to = t;
    // docked ones first, so they get the ports
    // (none fly where there is no station)
    let mut here: Vec<usize> = (0..fleet.npcs.len()).filter(|&i| model.hub.is_some() && fleet.npcs[i].leg.sys() == model.index).collect();
    here.sort_by_key(|&i| !matches!(fleet.npcs[i].leg, Leg::Docked { .. }));
    let held = held(ship, model);
    for i in here {
        go_live(fleet, i, model, held, t);
    }
    spawn_models(fleet, ship.pos, false, commands, meshes, materials, images);
}

/// Models for the live ships that have none yet, and new ones for those
/// whose load has changed.
/// A ship's model is built when it comes this near the player, m, and
/// dropped when it goes this far: further off it is far smaller than a
/// pixel (and can't be targeted or labelled), and at high time
/// acceleration ships come and go so often that building every one's
/// model, hundreds of parts each, took most of the frame.
const MODEL_NEAR: f64 = 150_000.0;
const MODEL_FAR: f64 = 200_000.0;

fn spawn_models(
    fleet: &mut Fleet,
    player: DVec3,
    fast: bool,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    let Fleet { npcs, live, .. } = fleet;
    for l in live.iter_mut() {
        let npc = &npcs[l.idx];
        let d = (l.pos - player).length();
        if l.entity == Entity::PLACEHOLDER {
            if d < MODEL_NEAR {
                (l.entity, l.shown) = spawn_model(commands, meshes, materials, images, npc);
            }
            continue;
        }
        if d > MODEL_FAR {
            commands.entity(l.entity).despawn();
            l.entity = Entity::PLACEHOLDER;
            continue;
        }
        // (the containers aboard shown again as the load changes: not
        // while time runs fast, every ship at the station loading and
        // unloading at once; they catch up when it slows)
        let shown = CLASSES[npc.class].containers_loaded(npc.cargo.iter().sum());
        if shown != l.shown && !fast {
            l.shown = shown;
            commands.entity(l.entity).despawn_related::<Children>();
            ship_model::build_ship(commands, l.entity, meshes, materials, images, npc.class, shown, npc.arms.marks(npc.class));
            if let Some(f) = npc.faction {
                crate::factions::ship_decal(commands, l.entity, meshes, materials, images, npc.class, f);
            }
        }
    }
}

fn random_dir(rng: &mut Rng) -> DVec3 {
    loop {
        let v = DVec3::new(rng.range(-1.0, 1.0), rng.range(-0.3, 0.3), rng.range(-1.0, 1.0));
        if v.length_squared() > 0.01 && v.length_squared() <= 1.0 {
            return v.normalize();
        }
    }
}

/// Turn the ship's nose (-Z) towards `to` on its attitude thrusters, as
/// the player's ship turns: the spin builds up and dies down at the
/// angular acceleration its mass allows, so a laden freighter swings round
/// slowly and takes a while to stop.
fn turn(l: &mut Live, to: DVec3, p: Perf, h: f64) {
    let fwd = l.rot * DVec3::NEG_Z;
    let ang = fwd.angle_between(to);
    let want = if ang > 1e-4 && ang.is_finite() {
        let axis = fwd.cross(to).try_normalize().unwrap_or_else(|| fwd.any_orthonormal_vector());
        // fast as allowed, slowing in time to stop on it (and not past it
        // within the step)
        axis * p.turn_rate.min((2.0 * p.ang * ang).sqrt() * 0.8).min(ang / h)
    } else {
        DVec3::ZERO
    };
    let step = p.ang * h;
    let push = (want - l.spin).clamp_length_max(step);
    l.spin += push;
    l.torque = l.rot.inverse() * push / step.max(1e-9);
    if l.spin.length_squared() > 0.0 {
        l.rot = (DQuat::from_scaled_axis(l.spin * h) * l.rot).normalize();
    }
}

/// Start the fleet with the game: the starting system's ships come alive.
#[allow(clippy::too_many_arguments)]
pub fn setup(
    mut commands: Commands,
    galaxy: Res<Galaxy>,
    mut model: ResMut<SystemModel>,
    ship: Res<Ship>,
    clock: Res<SimClock>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    pending: Option<Res<crate::savegame::PendingLoad>>,
) {
    let mut fleet = generate(&galaxy);
    // a saved game: its traffic, as it was
    if let Some(p) = &pending {
        fleet.npcs = p.0.npcs.clone();
        fleet.run_to = p.0.t;
    }
    enter_system(&mut fleet, &mut model, &ship, clock.t, &mut commands, &mut meshes, &mut materials, &mut images);
    commands.insert_resource(fleet);
}

/// the longest step, s: short near the station, where the docking computer
/// works to the metre
fn step_for(mode: &Mode) -> f64 {
    match mode {
        Mode::Docked { .. } | Mode::Mining { .. } | Mode::Lurking { .. } | Mode::Watching { .. } | Mode::Guarding { .. } | Mode::Fixing { .. } => 30.0,
        Mode::Raiding { .. } | Mode::Fleeing { .. } => 0.25,
        Mode::Salvaging { .. } => 1.0,
        Mode::Docking(_) | Mode::Undocking { .. } | Mode::Waiting => 0.1,
        Mode::Hunting => 0.25,
        _ => 1.0,
    }
}

/// Within this distance of the station the player can see the ships round
/// it, and they dock, undock and hold station for real, in tenth-of-a-second
/// steps; further off (where time can run faster than x100) those
/// manoeuvres are done at a stroke: at x10000 a single ship working to the
/// tenth of a second took thousands of steps a frame.
const WATCH_RANGE: f64 = 200_000.0;

/// Fly one ship from `t0` to `t1`. Returns true when it has jumped away.
/// `watched`: the player is near enough the station to see it.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn fly(l: &mut Live, npc: &mut Npc, model: &mut SystemModel, held: Held, ports: &[Port], traded: &mut [i64; market::N_GOODS], player: (DVec3, DVec3, f64), others: &[(u32, DVec3, DVec3)], obstacles: &[Obstacle], watched: bool, t0: f64, t1: f64) -> bool {
    let class = &CLASSES[npc.class];
    let station = hub(model);
    let mut t = t0;
    // a budget of steps, so a burst of time warp can't stall the game
    for _ in 0..4_000 {
        if t >= t1 {
            break;
        }
        if !watched {
            // nobody to see the fine work at the station: do it at once
            match l.mode {
                Mode::Docking(d) => {
                    // latched
                    let (p, v, q) = model.docked_pose(hub(model), d.port, t, class.nose);
                    (l.pos, l.vel, l.rot) = (p, v, q);
                    l.spin = DVec3::ZERO;
                    let stay = npc.rng.range(STAY_MIN, STAY_MAX);
                    npc.scanned = false;
                    l.mode = Mode::Docked { port: d.port, unload_at: t + stay * 0.3, load_at: t + stay * 0.35, until: t + stay };
                    continue;
                }
                Mode::Undocking { port, .. } => {
                    // backed out clear of the port
                    let (face, dir) = model.port_frame(hub(model), port, t);
                    let (_, sv, _) = model.station_frame(hub(model), t);
                    l.pos = face + dir * (class.nose + 60.0);
                    l.vel = sv + dir * 3.0;
                    l.spin = DVec3::ZERO;
                    model.dock_mut(hub(model)).occupied[port] = None;
                    l.mode = if npc.is_warship() && npc.alert_until > t {
                        Mode::Hunting
                    } else if let Some(rock) = npc.miner.then(|| pick_rock(model, t, &mut npc.rng)).flatten() {
                        Mode::Prospecting(Autopilot::new(rock))
                    } else {
                        Mode::Departing { to: l.to, out: dir }
                    };
                    continue;
                }
                Mode::Arriving(_) if (l.pos - model.station_frame(hub(model), t).0).length() < 20_000.0 => {
                    // arrived: holding beside the station (what the
                    // autopilot hands over to, after settling); a patrol
                    // with fuel enough turns and burns away
                    l.vel = model.station_frame(hub(model), t).1;
                    l.mode = arrived(l, npc, model, ports, t);
                    continue;
                }
                Mode::Waiting => {
                    // holding beside the station until a port frees up
                    let (sp0, _, _) = model.station_frame(hub(model), t);
                    let (sp1, sv1, _) = model.station_frame(hub(model), t1);
                    l.pos += sp1 - sp0;
                    l.vel = sv1;
                    l.spin = DVec3::ZERO;
                    t = t1;
                    if let Some(port) = free_port(model, held, l.pos, t, npc.id, hull_reach(npc.class), obstacles) {
                        model.dock_mut(hub(model)).occupied[port] = Some(npc.id);
                        l.mode = Mode::Docking(Docking::new(hub(model), port));
                    }
                    continue;
                }
                _ => {}
            }
        }
        // a warship roused, out in space (or about to dock): it hunts
        if npc.is_warship() && npc.alert_until > t && matches!(l.mode, Mode::Arriving(_) | Mode::Fixing { .. } | Mode::Heading { .. } | Mode::Departing { .. } | Mode::Waiting | Mode::Docking(_) | Mode::Lurking { .. } | Mode::Watching { .. } | Mode::Guarding { .. }) {
            if let Mode::Docking(d) = l.mode {
                model.dock_mut(hub(model)).occupied[d.port] = None;
            }
            l.mode = Mode::Hunting;
        }
        // a freighter (or miner) fired on, out in space: it runs for it,
        // burning clear to jump out to the nearest system, its drive
        // warming up as soon as it can
        if !npc.is_warship() && npc.alert_until > t && matches!(l.mode, Mode::Arriving(_) | Mode::Fixing { .. } | Mode::Waiting | Mode::Prospecting(_) | Mode::Mining { .. }) {
            let to = if l.to != model.index { Some(l.to) } else { ports[model.index].near.iter().find(|n| n.1 <= npc.reach()).map(|n| n.0) };
            if let Some(to) = to {
                l.to = to;
                let planet = model.bodies[station].orbit.unwrap().parent;
                let out = (l.pos - model.state(planet, t).0).normalize_or(DVec3::X);
                l.mode = Mode::Departing { to, out };
                l.warm = None;
            }
        }
        // a missile coming: docking is off (it holds, and tries again)
        if let (true, Mode::Docking(d)) = (l.evade.is_some() || l.face.is_some(), l.mode) {
            model.dock_mut(hub(model)).occupied[d.port] = None;
            l.mode = Mode::Waiting;
        }
        let dodging = (l.evade.is_some() || l.face.is_some()) && matches!(l.mode, Mode::Arriving(_) | Mode::Departing { .. } | Mode::Waiting | Mode::Hunting | Mode::Fleeing { .. } | Mode::Raiding { .. });
        let h = if dodging {
            // dodging a missile: short steps
            0.1
        } else if !watched && matches!(l.mode, Mode::Arriving(_) | Mode::Heading { .. } | Mode::Departing { .. } | Mode::Prospecting(_)) {
            // unwatched, out in open space: steps in which it moves a
            // twentieth of its distance from the station (within a second
            // and five minutes), shrinking as it closes in; at x10000
            // dozens of ships can be flying in
            // (a miner: from its rock)
            let toward = if let Mode::Prospecting(ap) = l.mode { ap.target } else { station };
            let (sp, sv) = model.state(toward, t);
            let d = (l.pos - sp).length();
            let v = (l.vel - sv).length().max(100.0);
            (0.05 * d / v).clamp(1.0, 300.0)
        } else {
            step_for(&l.mode)
        }
        .min(t1 - t);
        let tp = t;
        t += h;
        l.thrust = 0.0;
        l.rcs = DVec3::ZERO;
        l.torque = DVec3::ZERO;
        let p = npc.perf();
        let mut a = model.gravity(l.pos, tp);
        match l.mode {
            Mode::Docked { port, unload_at, load_at, until } => {
                let (p, v, q) = model.docked_pose(hub(model), port, t, class.nose);
                (l.pos, l.vel, l.rot) = (p, v, q);
                l.spin = DVec3::ZERO;
                if npc.is_warship() && npc.alert_until > t {
                    // a warship roused: out of its port, to hunt
                    let (_, dir) = model.port_frame(hub(model), port, t);
                    l.vel = v + dir * 2.0;
                    l.mode = Mode::Undocking { port, until: t + UNDOCK_SECS };
                    continue;
                }
                if unload_at >= 0.0 && t >= unload_at {
                    for g in 0..market::N_GOODS {
                        traded[g] += npc.cargo[g] as i64;
                    }
                    npc.cargo = [0; market::N_GOODS];
                    npc.scanned = false;
                    l.mode = Mode::Docked { port, unload_at: -1.0, load_at, until };
                } else if load_at >= 0.0 && t >= load_at {
                    // load for the next run (a miner: none; it is off to
                    // its rocks)
                    l.to = if npc.miner { model.index } else { next_stop(npc, model.index, ports).unwrap_or(model.index) };
                    for g in 0..market::N_GOODS {
                        traded[g] -= npc.cargo[g] as i64;
                    }
                    npc.scanned = false;
                    l.mode = Mode::Docked { port, unload_at: -1.0, load_at: -1.0, until };
                } else if t >= until {
                    let (_, dir) = model.port_frame(hub(model), port, t);
                    l.vel = v + dir * 2.0;
                    l.mode = Mode::Undocking { port, until: t + UNDOCK_SECS };
                }
                continue;
            }
            Mode::Undocking { port, until } => {
                // backing out down the corridor, then free of the port
                let (_, sv, _) = model.station_frame(hub(model), tp);
                let (_, dir) = model.port_frame(hub(model), port, tp);
                let want = sv + dir * 3.0;
                turn(l, l.rot * DVec3::NEG_Z, p, h);
                let push = ((want - l.vel) / 2.0).clamp_length_max(p.rcs);
                a += push;
                l.rcs = l.rot.inverse() * crate::ships::thrust_share(push, p.rcs);
                if t >= until {
                    model.dock_mut(hub(model)).occupied[port] = None;
                    l.mode = if npc.is_warship() && npc.alert_until > t {
                        Mode::Hunting
                    } else if let Some(rock) = npc.miner.then(|| pick_rock(model, t, &mut npc.rng)).flatten() {
                        Mode::Prospecting(Autopilot::new(rock))
                    } else {
                        Mode::Departing { to: l.to, out: dir }
                    };
                }
            }
            Mode::Departing { to, out } => {
                let (sp, _, _) = model.station_frame(hub(model), tp);
                let planet = model.bodies[station].orbit.unwrap().parent;
                let (pp, _) = model.state(planet, tp);
                // out along the port's axis near the station, then away from
                // the planet
                let near = (l.pos - sp).length() < 2_000.0;
                let dir = if near { out } else { (l.pos - pp).normalize() };
                turn(l, dir, p, h);
                let fwd = l.rot * DVec3::NEG_Z;
                if fwd.angle_between(dir) < 0.2 {
                    // gently while near the station
                    let k = if near { 0.1 } else { 1.0 };
                    a += fwd * p.main * k;
                    l.thrust = k;
                }
                // clear of everything: jump (its own planet first, the
                // nearest; only past that is the rest worth checking)
                let clear = (pp - l.pos).length() > model.bodies[planet].radius * 3.0
                    && model.bodies.iter().enumerate().all(|(i, b)| {
                    let limit = match b.kind {
                        BodyKind::Star => model.standoff(i) * 10.0,
                        BodyKind::Planet => b.radius * 3.0,
                        BodyKind::Moon | BodyKind::Asteroid => b.radius * 2.0,
                        BodyKind::Station => 50_000.0,
                    };
                    (model.state(i, tp).0 - l.pos).length() > limit
                });
                // clear: its drive warms up, and then it jumps
                if clear && l.warm.is_none() {
                    l.warm = Some(t + npc.warmup());
                }
                if clear && l.warm.is_some_and(|w| t >= w) {
                    l.warm = None;
                    npc.jumped(model.index, to, ports);
                    npc.leg = if npc.raider && to != npc.home {
                        // a raider off on its run: to lie in wait there
                        lurk(npc, to, ports, t)
                    } else {
                        Leg::Approaching { sys: to, dock_at: t + ports[to].come_secs(npc) * npc.rng.range(0.9, 1.1) }
                    };
                    return true;
                }
            }
            Mode::Fixing { until, then } => {
                // coasting with the jump point, its nose turning in
                let (sp, _, _) = model.station_frame(station, tp);
                turn(l, (sp - l.pos).normalize_or(DVec3::NEG_Z), p, h);
                if t >= until {
                    l.mode = match then {
                        Then::Dock => Mode::Arriving(Autopilot::new(station)),
                        // (lying in wait where it is, by the jump point)
                        Then::Lurk { until } => Mode::Lurking { off: l.pos - crate::player::arrival_point(model, t).0, until: until.max(t + LURK_MIN) },
                        Then::Watch { until } => Mode::Heading { ap: Autopilot::new(station), until },
                    };
                }
            }
            Mode::Heading { mut ap, until } => {
                // in to the station as the traffic flies, then a safe way
                // off it, lying in wait (for as long as it meant to, from
                // when it gets there)
                let (sp, _, _) = model.station_frame(station, tp);
                if (l.pos - sp).length() < WATCH_OFF.1 {
                    l.mode = Mode::Watching { off: l.pos - sp, until: until.max(t + LURK_MIN) };
                } else {
                    let cmd = autopilot::command(model, &ap, l.pos, l.vel, tp, crate::player::flip_secs(p), p.main);
                    ap.braking = cmd.braking;
                    let want = cmd.accel.length();
                    let to = if want > 0.05 && cmd.aim != DVec3::ZERO { cmd.aim } else { l.rot * DVec3::NEG_Z };
                    turn(l, to, p, h);
                    let fwd = l.rot * DVec3::NEG_Z;
                    if want > 1e-6 && cmd.accel.dot(fwd) > 0.14f64.cos() * want {
                        a += cmd.accel.clamp_length_max(p.main);
                        l.thrust = (want / p.main).min(1.0);
                    }
                    l.mode = Mode::Heading { ap, until };
                }
            }
            Mode::Arriving(mut ap) => {
                let cmd = autopilot::command(model, &ap, l.pos, l.vel, tp, crate::player::flip_secs(p), p.main);
                ap.braking = cmd.braking;
                let want = cmd.accel.length();
                let to = if want > 0.05 && cmd.aim != DVec3::ZERO { cmd.aim } else { l.rot * DVec3::NEG_Z };
                turn(l, to, p, h);
                let fwd = l.rot * DVec3::NEG_Z;
                if want > 1e-6 && cmd.accel.dot(fwd) > 0.14f64.cos() * want {
                    a += cmd.accel.clamp_length_max(p.main);
                    l.thrust = (want / p.main).min(1.0);
                }
                l.mode = Mode::Arriving(ap);
                if cmd.done {
                    l.mode = arrived(l, npc, model, ports, t);
                }
            }
            Mode::Prospecting(mut ap) => {
                // out to its rock, as the autopilot flies (into orbit)
                let cmd = autopilot::command(model, &ap, l.pos, l.vel, tp, crate::player::flip_secs(p), p.main);
                ap.braking = cmd.braking;
                let want = cmd.accel.length();
                let to = if want > 0.05 && cmd.aim != DVec3::ZERO { cmd.aim } else { l.rot * DVec3::NEG_Z };
                turn(l, to, p, h);
                let fwd = l.rot * DVec3::NEG_Z;
                if want > 1e-6 && cmd.accel.dot(fwd) > 0.14f64.cos() * want {
                    a += cmd.accel.clamp_length_max(p.main);
                    l.thrust = (want / p.main).min(1.0);
                }
                l.mode = Mode::Prospecting(ap);
                // there (a rock's pull is too slight to settle into orbit
                // by): on station off it, to work
                let (rp, rv) = model.state(ap.target, tp);
                let rr = model.bodies[ap.target].radius;
                let off = l.pos - rp;
                if cmd.done || ap.phase == autopilot::Phase::Orbit || (off.length() < rr * 4.0 + 20_000.0 && (l.vel - rv).length() < 2_000.0) {
                    l.vel = rv;
                    let (off, want) = hover_over(model, ap.target, off, tp);
                    l.mode = Mode::Mining { rock: ap.target, off, want, since: t, until: t + npc.rng.range(MINE_MIN, MINE_MAX) };
                }
            }
            Mode::Mining { rock, mut off, want, since, until } => {
                // easing straight down to hover over its spot, then held
                // there, turning with the rock, facing it, its drones at
                // work (where it was at the step's start: the step carries
                // it on)
                let (rp, rv) = model.state(rock, tp);
                let gap = (want - off).length();
                off += (want - off).clamp_length_max((MINER_EASE + 0.02 * gap) * h);
                l.mode = Mode::Mining { rock, off, want, since, until };
                // its hold filling as its drones bring the ore aboard
                if let Some(g) = model.bodies[rock].ore {
                    let share = ((t - since) / (until - since).max(1.0)).clamp(0.0, 1.0);
                    let want_t = (CLASSES[npc.class].capacity as f64 * share).floor() as u32;
                    if npc.cargo[g] < want_t {
                        npc.cargo = [0; market::N_GOODS];
                        npc.cargo[g] = want_t;
                    }
                }
                let rel = crate::world::rock_rotation(model, rock, tp).as_dquat() * off;
                l.pos = rp + rel;
                l.vel = rv + crate::world::rock_omega(model, rock).cross(rel);
                l.spin = DVec3::ZERO;
                turn(l, (-rel).normalize_or(DVec3::NEG_Z), p, h);
                a = DVec3::ZERO;
                if t >= until {
                    // a hold full of what the rock is made of, and home
                    if let Some(g) = model.bodies[rock].ore {
                        npc.cargo = [0; market::N_GOODS];
                        npc.cargo[g] = CLASSES[npc.class].capacity;
                    }
                    l.mode = Mode::Arriving(Autopilot::new(station));
                }
            }
            Mode::Raiding { prey, off, until, station: watching } => {
                // after its prey, as a warship hunts: closing in, then its
                // nose on it, keeping its distance; the prey gone, its
                // drone out for what it dropped
                match others.iter().find(|o| o.0 == prey) {
                    Some(&(_, pp, pv)) => {
                        let r = pp - l.pos;
                        let d = r.length();
                        let u = l.vel - pv;
                        if d > HUNT_CLOSE {
                            let plan = autopilot::plan(r, u, p.main * 0.8, HUNT_CLOSE * 0.7);
                            turn(l, plan.aim, p, h);
                            let fwd = l.rot * DVec3::NEG_Z;
                            if fwd.dot(plan.aim) > 0.97 {
                                a += fwd * p.main.min(plan.dv / h);
                                l.thrust = 1.0;
                            }
                        } else {
                            turn(l, r.normalize_or(DVec3::NEG_Z), p, h);
                            let keep = r.normalize() * ((d - HUNT_CLOSE * 0.6) / 20.0);
                            let push = ((pv - l.vel) / 3.0 + keep).clamp_length_max(p.rcs.max(p.main * 0.25));
                            a += push;
                            l.rcs = l.rot.inverse() * push / p.rcs.max(1e-6);
                        }
                    }
                    None => l.mode = Mode::Salvaging { off, until, since: t, done: false, station: watching },
                }
            }
            Mode::Salvaging { off, until, since, done, station: watching } => {
                // drifting with the wreckage while its drone works; done (or
                // tired of it), home with what it has, or back to its wait
                a = DVec3::ZERO;
                if done || t > since + SALVAGE_SECS {
                    let loaded = npc.cargo.iter().sum::<u32>() > 0;
                    l.mode = if loaded || t >= until {
                        l.to = npc.home;
                        let (at, _) = crate::player::arrival_point(model, tp);
                        Mode::Departing { to: npc.home, out: (l.pos - at).normalize_or(DVec3::X) }
                    } else if watching {
                        Mode::Watching { off, until }
                    } else {
                        Mode::Lurking { off, until }
                    };
                }
            }
            Mode::Fleeing { until } => {
                // running from the raiders (away from where jumps end), all
                // it has; in time, a jump on to its station's planet
                let (at, _) = crate::player::arrival_point(model, tp);
                let away = (l.pos - at).normalize_or(DVec3::X);
                turn(l, away, p, h);
                let fwd = l.rot * DVec3::NEG_Z;
                if fwd.dot(away) > 0.9 {
                    a += fwd * p.main;
                    l.thrust = 1.0;
                }
                if t >= until {
                    let (sp, _, _) = model.station_frame(station, tp);
                    let planet = model.bodies[station].orbit.unwrap().parent;
                    let (_, pv) = model.state(planet, tp);
                    let arrival = model.bodies[planet].radius * ARRIVAL_RADII;
                    let mut rng = Rng::new(npc.rng.next_u64());
                    l.pos = sp + random_dir(&mut rng) * (arrival * 0.5).max(5_000.0);
                    l.vel = pv;
                    l.rot = DQuat::from_rotation_arc(DVec3::NEG_Z, (sp - l.pos).normalize());
                    l.mode = Mode::Arriving(Autopilot::new(station));
                    continue;
                }
            }
            Mode::Watching { off, until } => {
                // holding a safe way off the station, moving with it,
                // facing it; the wait over, home
                let (sp, sv, _) = model.station_frame(station, tp);
                l.pos = sp + off;
                l.vel = sv;
                l.spin = DVec3::ZERO;
                turn(l, (-off).normalize_or(DVec3::NEG_Z), p, h);
                a = DVec3::ZERO;
                if t >= until {
                    l.to = npc.home;
                    let planet = model.bodies[station].orbit.unwrap().parent;
                    l.mode = Mode::Departing { to: npc.home, out: (l.pos - model.state(planet, tp).0).normalize_or(DVec3::X) };
                }
            }
            Mode::Guarding { obj, off, until } => {
                // holding by its object (or its station), moving with it,
                // facing it (flying back to its place first, if away from
                // it); the object gone or the watch over, it stands down
                match post_position(model, obj, tp).filter(|_| t < until) {
                    Some((op, ov)) => {
                        let err = op + off - l.pos;
                        let d = err.length();
                        if d < 30.0 {
                            l.pos = op + off;
                            l.vel = ov;
                            l.spin = DVec3::ZERO;
                            turn(l, (-off).normalize_or(DVec3::NEG_Z), p, h);
                        } else {
                            // (on its way back: as fast as it can, easing in)
                            let speed = (d / 8.0).min(400.0);
                            l.vel = ov + err / d * speed;
                            turn(l, err / d, p, h);
                            l.thrust = 0.5;
                        }
                        a = DVec3::ZERO;
                    }
                    None => {
                        l.to = npc.home;
                        let planet = model.bodies[station].orbit.unwrap().parent;
                        l.mode = Mode::Departing { to: npc.home, out: (l.pos - model.state(planet, tp).0).normalize_or(DVec3::X) };
                    }
                }
            }
            Mode::Lurking { off, until } => {
                // holding by where jumps end, facing the star; the wait
                // over, home
                let (at, v) = crate::player::arrival_point(model, tp);
                l.pos = at + off;
                l.vel = v;
                l.spin = DVec3::ZERO;
                turn(l, (-l.pos).normalize_or(DVec3::NEG_Z), p, h);
                a = DVec3::ZERO;
                if t >= until {
                    l.to = npc.home;
                    l.mode = Mode::Departing { to: npc.home, out: (l.pos - at).normalize_or(DVec3::X) };
                }
            }
            Mode::Hunting => {
                // where the player is now (from where it was last seen)
                let (pp, pv) = (player.0 + player.1 * (tp - player.2), player.1);
                let r = pp - l.pos;
                let d = r.length();
                let u = l.vel - pv;
                if d > HUNT_CLOSE {
                    // closing in, as the Autopilot Mk2 intercepts
                    let plan = autopilot::plan(r, u, p.main * 0.8, HUNT_CLOSE * 0.7);
                    turn(l, plan.aim, p, h);
                    let fwd = l.rot * DVec3::NEG_Z;
                    if fwd.dot(plan.aim) > 0.97 {
                        a += fwd * p.main.min(plan.dv / h);
                        l.thrust = 1.0;
                    }
                } else {
                    // in close: its nose on the player, led for a railgun
                    // slug, keeping its distance on its thrusters
                    let lead = pp + (pv - l.vel) * (d / crate::railgun::SLUG_SPEED);
                    turn(l, (lead - l.pos).normalize_or(r.normalize()), p, h);
                    let keep = r.normalize() * ((d - HUNT_CLOSE * 0.6) / 20.0);
                    let push = ((pv - l.vel) / 3.0 + keep).clamp_length_max(p.rcs.max(p.main * 0.25));
                    a += push;
                    l.rcs = l.rot.inverse() * push / p.rcs.max(1e-6);
                }
                if t > npc.alert_until {
                    // the hunt is over: on its way again (a station's
                    // defence back to its post)
                    l.mode = if npc.post {
                        Mode::Guarding { obj: STATION_POST, off: post_off(npc.id), until: f64::INFINITY }
                    } else if l.to != model.index {
                        let planet = model.bodies[station].orbit.unwrap().parent;
                        Mode::Departing { to: l.to, out: (l.pos - model.state(planet, t).0).normalize_or(DVec3::X) }
                    } else {
                        Mode::Arriving(Autopilot::new(station))
                    };
                }
            }
            Mode::Waiting => {
                // hold station, and take the first port to free up
                let (_, sv, _) = model.station_frame(hub(model), tp);
                turn(l, l.rot * DVec3::NEG_Z, p, h);
                let push = ((sv - l.vel) / 2.0).clamp_length_max(p.rcs);
                a += push;
                l.rcs = l.rot.inverse() * crate::ships::thrust_share(push, p.rcs);
                if let Some(port) = free_port(model, held, l.pos, t, npc.id, hull_reach(npc.class), obstacles) {
                    model.dock_mut(hub(model)).occupied[port] = Some(npc.id);
                    l.mode = Mode::Docking(Docking::new(hub(model), port));
                }
            }
            Mode::Docking(mut d) => {
                let fwd = l.rot * DVec3::NEG_Z;
                let cmd = docking::command(model, &d, l.pos, l.vel, fwd, tp, class.nose, p.rcs);
                turn(l, cmd.aim, p, h);
                a += cmd.accel;
                l.rcs = l.rot.inverse() * crate::ships::thrust_share(cmd.accel, p.rcs);
                d.phase = cmd.phase;
                l.mode = Mode::Docking(d);
                if cmd.latched {
                    let stay = npc.rng.range(STAY_MIN, STAY_MAX);
                    npc.scanned = false;
                    l.mode = Mode::Docked { port: d.port, unload_at: t + stay * 0.3, load_at: t + stay * 0.35, until: t + stay };
                    continue;
                }
            }
        }
        // dodging a missile: turn across its path and burn hard, whatever
        // it was doing (it takes that up again after)
        if let Some(dir) = l.face.filter(|_| dodging) {
            // turning to bring its turrets to bear: no burn
            turn(l, dir, p, h);
            a = model.gravity(l.pos, tp);
            l.thrust = 0.0;
        } else if let Some(dir) = l.evade.filter(|_| dodging) {
            turn(l, dir, p, h);
            a = model.gravity(l.pos, tp) + dir * p.main * 0.8;
            l.thrust = 0.8;
        }
        // keeping clear of the other ships (and the player's), out in
        // space and in short steps (not docked, nor coming in or backing
        // out of a port: the ports keep those apart)
        let r_me = hull_reach(npc.class);
        if h <= 1.0 && !matches!(l.mode, Mode::Docked { .. } | Mode::Docking(_) | Mode::Undocking { .. }) {
            if let Some(dir) = avoid(npc.id, l.pos, l.vel, r_me, obstacles, tp) {
                let k = p.main.max(p.rcs) * 0.6;
                a += dir * k;
                l.rcs = l.rot.inverse() * dir;
            }
        }
        // docking, and another ship come into its way in: it gives the port
        // up and holds off, to try again
        if let Mode::Docking(d) = l.mode {
            if !path_clear(model, d.port, l.pos, npc.id, r_me, obstacles, tp) {
                model.dock_mut(hub(model)).occupied[d.port] = None;
                l.mode = Mode::Waiting;
            }
        }
        l.vel += a * h;
        l.pos += l.vel * h;
    }
    // the timetable follows what it does
    let sys = model.index;
    npc.leg = match l.mode {
        Mode::Docked { until, .. } => Leg::Docked { sys, until },
        Mode::Lurking { until, .. } => Leg::Lurking { sys, until, station: false },
        Mode::Watching { until, .. } | Mode::Heading { until, .. } | Mode::Fixing { then: Then::Watch { until }, .. } => Leg::Lurking { sys, until, station: true },
        Mode::Fixing { then: Then::Lurk { until }, .. } => Leg::Lurking { sys, until, station: false },
        Mode::Raiding { until, station, .. } | Mode::Salvaging { until, station, .. } => Leg::Lurking { sys, until, station },
        Mode::Undocking { .. } | Mode::Departing { .. } => Leg::Leaving { sys, to: l.to, jump_at: t1 + LEAVE_TIME * 0.3 },
        _ => Leg::Approaching { sys, dock_at: t1 + come_secs((l.pos - model.station_frame(hub(model), t1).0).length(), npc.accel()) },
    };
    false
}

impl Fleet {
    /// Run everything to game time `t_end`: the timetable, and the ships in
    /// the player's system, flown for real (those jumping in appear at the
    /// arrival point). Returns the models of the ships that jumped away.
    fn advance(&mut self, model: &mut SystemModel, held: Held, watched: bool, t_end: f64) -> Vec<Entity> {
        let mut gone = Vec::new();
        if self.system != model.index {
            return gone;
        }
        self.run_timetable(t_end);
        for i in 0..self.npcs.len() {
            if model.hub.is_some() && self.npcs[i].leg.sys() == model.index && !self.live.iter().any(|l| l.idx == i) {
                // just jumped in
                if let Leg::Approaching { .. } = self.npcs[i].leg {
                    let come = self.ports[model.index].come_secs(&self.npcs[i]);
                    self.npcs[i].leg = Leg::Approaching { sys: model.index, dock_at: t_end + come };
                }
                let prey = matches!(self.npcs[i].leg, Leg::Approaching { .. }) && !self.npcs[i].is_warship() && !self.npcs[i].raider;
                // (where it is at the step's start: the step flies it on
                // from there with the rest)
                let t_live = self.run_to.clamp(t_end - 3600.0, t_end);
                go_live(self, i, model, held, t_live);
                // a raider come to lie in wait: out of its jump at the jump
                // point too, a fix taken, then to its wait (there, or off
                // the station)
                if let Leg::Lurking { until, station, .. } = self.npcs[i].leg {
                    if let Some(l) = self.live.iter_mut().find(|l| l.idx == i) {
                        let seed = self.npcs[i].rng.next_u64();
                        let (p, v) = crate::player::arrival_spot(model, t_live, seed);
                        let fix = Rng::new(seed).range(FIX_SECS.0, FIX_SECS.1);
                        l.pos = p;
                        l.vel = v;
                        l.mode = Mode::Fixing { until: t_live + fix, then: if station { Then::Watch { until } } else { Then::Lurk { until } } };
                    }
                }
                // a ship with a bounty on it (the player's): said so
                let id = self.npcs[i].id;
                if self.quarry.contains(&id) {
                    self.news.push(format!("BOUNTY: {} has jumped into the system.", self.npcs[i].name));
                }
                if prey {
                    self.ambush(i, model, t_end);
                }
            }
        }
        let t0 = self.run_to;
        self.run_to = t_end;
        if t_end <= t0 {
            return gone;
        }
        // (the ships where they were at the step's start: then)
        self.raiders_watch(model, t0);
        self.watchers_watch(model, t0);
        self.run_lighter();
        // guards: the player come near what they guard, they come for it
        for l in self.live.iter() {
            let n = &mut self.npcs[l.idx];
            if matches!(l.mode, Mode::Guarding { obj, .. } if obj != STATION_POST) && n.alert_until < t0 && (l.pos - self.player.0).length() < GUARD_RANGE {
                n.alert_until = t0 + ALERT_SECS;
                n.next_fire = n.next_fire.max(t0 + 4.0);
                self.news.push(format!("WARNING: {} is coming for you!", n.name));
            }
        }
        // (where each ship flying here is, for the raiders after one)
        let others: Vec<(u32, DVec3, DVec3)> = self.live.iter().map(|l| (self.npcs[l.idx].id, l.pos, l.vel)).collect();
        // (and those a ship keeps clear of: all out in space, the
        // player's too; not those docked)
        let mut obstacles: Vec<Obstacle> = self.live.iter().filter(|l| !matches!(l.mode, Mode::Docked { .. })).map(|l| Obstacle { id: self.npcs[l.idx].id, pos: l.pos, vel: l.vel, r: hull_reach(self.npcs[l.idx].class), at: t0 }).collect();
        if let Some(r) = self.player_r {
            obstacles.push(Obstacle { id: crate::world::PLAYER_NEAR, pos: self.player.0, vel: self.player.1, r, at: self.player.2 });
        }
        let Fleet { npcs, live, ports, traded, player, .. } = self;
        let mut k = 0;
        while k < live.len() {
            let l = &mut live[k];
            if fly(l, &mut npcs[l.idx], model, held, ports, traded, *player, &others, &obstacles, watched, t0, t_end) {
                gone.push(live.remove(k).entity);
            } else {
                k += 1;
            }
        }
        gone
    }
}

/// A ship flying in the player's system, as collisions see it: where it
/// is and how it moves, its class (its hull's spheres) and mass, t;
/// `fixed`: docked, held by the station; `at_port`: docked, docking or
/// backing out (the ports keep those apart).
pub struct Body {
    pub id: u32,
    pub pos: DVec3,
    pub vel: DVec3,
    pub rot: DQuat,
    pub class: usize,
    pub mass: f64,
    pub fixed: bool,
    pub at_port: bool,
}

/// A ship another keeps clear of: where it was at time `at`, how it moves,
/// how far its hull reaches from its middle.
#[derive(Clone, Copy)]
struct Obstacle {
    id: u32,
    pos: DVec3,
    vel: DVec3,
    r: f64,
    at: f64,
}

impl Obstacle {
    fn at(&self, t: f64) -> DVec3 {
        self.pos + self.vel * (t - self.at)
    }
}

/// how far a ship's hull reaches from its middle, m
pub fn hull_reach(class: usize) -> f64 {
    CLASSES[class].spheres.iter().map(|&(z, r)| z.abs() + r as f64).fold(0.0, f64::max)
}

/// ships keep at least this much clear of each other's hulls, m; they
/// look this far ahead, s, at those within this range, m
const AVOID_MARGIN: f64 = 40.0;
const AVOID_HORIZON: f64 = 40.0;
const AVOID_RANGE: f64 = 4_000.0;

/// The way ship `me` (at `pos`, moving at `vel`, `r` m round) should push
/// to keep clear of the others (strength up to 1), if any comes too close
/// in the next `AVOID_HORIZON` seconds.
fn avoid(me: u32, pos: DVec3, vel: DVec3, r: f64, obstacles: &[Obstacle], t: f64) -> Option<DVec3> {
    let mut push = DVec3::ZERO;
    for o in obstacles.iter().filter(|o| o.id != me) {
        let rel = o.at(t) - pos;
        if rel.length() > AVOID_RANGE {
            continue;
        }
        // where it will be, against this ship, when they pass closest
        let u = o.vel - vel;
        let uu = u.length_squared();
        let tc = if uu > 1e-6 { (-rel.dot(u) / uu).clamp(0.0, AVOID_HORIZON) } else { 0.0 };
        let miss = rel + u * tc;
        let margin = r + o.r + AVOID_MARGIN;
        let m = miss.length();
        if m >= margin {
            continue;
        }
        // away from it then: the harder the closer and the sooner
        let away = if m > 1e-3 { -miss / m } else { u.any_orthogonal_vector().normalize_or(DVec3::X) };
        push += away * (1.0 - m / margin).max(0.1) * (1.0 - tc / AVOID_HORIZON).max(0.25);
    }
    (push.length_squared() > 1e-9).then(|| push.clamp_length_max(1.0))
}

/// how far the line-up point for docking is out in front of a port, m
const LINE_UP: f64 = 150.0;

/// Whether ship `me` (`r` m round, at `from`) can fly in to port `port`
/// of the hub without passing another ship: from where it is to the point
/// out in front of the port, and in from there.
fn path_clear(model: &SystemModel, port: usize, from: DVec3, me: u32, r: f64, obstacles: &[Obstacle], t: f64) -> bool {
    let (face, dir) = model.port_frame(hub(model), port, t);
    let line_up = face + dir * LINE_UP;
    // (the distance from a segment, and how far along it)
    let seg = |p: DVec3, a: DVec3, b: DVec3| {
        let ab = b - a;
        let k = if ab.length_squared() > 1e-9 { ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
        ((p - (a + ab * k)).length(), k)
    };
    obstacles.iter().filter(|o| o.id != me).all(|o| {
        let p = o.at(t);
        // (one beside or behind it, not in its way, it keeps clear of as
        // it flies: `avoid`)
        let (d1, k1) = seg(p, from, line_up);
        // (close in, the corridors of the ports side by side are narrow:
        // the margin less there)
        let (d2, _) = seg(p, line_up, face);
        (d1 > r + o.r + 20.0 || k1 <= 0.0) && d2 > (r + o.r) * 0.6 + 5.0
    })
}

/// what a station's defence force guards (in place of an object's id)
pub const STATION_POST: u32 = u32::MAX - 3;

/// Where what a guard keeps by is: an object, or (`STATION_POST`) the
/// system's station.
fn post_position(model: &SystemModel, obj: u32, t: f64) -> Option<(DVec3, DVec3)> {
    if obj == STATION_POST {
        model.hub.map(|h| {
            let (p, v, _) = model.station_frame(h, t);
            (p, v)
        })
    } else {
        crate::objects::position(model, obj, t)
    }
}

/// where a station's defender keeps, from the station: its own place, by
/// its id, 2.5 to 4.5 km off
fn post_off(id: u32) -> DVec3 {
    let mut rng = Rng::new((id as u64).wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0x5D5F);
    random_dir(&mut rng) * rng.range(2_500.0, 4_500.0)
}

/// a defence force comes for the player this near, m
const GUARD_RANGE: f64 = 12_000.0;

impl Fleet {
    /// Post a defence force of `n` warships of faction `owner` round
    /// object `obj` in system `sys`, until `until`: of the navy's classes,
    /// armed as warships are (each its own way). Put in the game at once if
    /// the player is in that system.
    #[allow(clippy::too_many_arguments)]
    pub fn post_guards(&mut self, model: &mut SystemModel, sys: usize, obj: u32, owner: u8, n: u8, until: f64, t: f64, seed: u64) -> usize {
        let mut rng = Rng::new(seed);
        let navy: Vec<usize> = (0..CLASSES.len()).filter(|&c| CLASSES[c].spec().role == crate::ships::Role::Military).collect();
        if navy.is_empty() {
            return 0;
        }
        for _ in 0..n {
            let id = self.npcs.len() as u32;
            let class = navy[rng.int(0, navy.len() as i64 - 1) as usize];
            self.npcs.push(Npc {
                id,
                name: format!("CNS {}", galaxy::make_name(&mut rng)),
                class,
                cargo: [0; market::N_GOODS],
                leg: Leg::Guarding { sys, obj, until },
                hull: 1.0,
                arms: Arms::for_ship(id, class),
                alert_until: 0.0,
                health: crate::systems::Health::default(),
                next_fire: 0.0,
                next_rail: 0.0,
                fuel: tank(class),
                patrol: None,
                faction: Some(owner),
                home: sys,
                miner: false,
                raider: false,
                bounty: 0,
                rng: Rng::new(rng.next_u64()),
                scanned: false,
                post: false,
            });
            // (ships fly only in systems with a station)
            if self.system == sys && model.hub.is_some() {
                let i = self.npcs.len() - 1;
                go_live(self, i, model, [None, None], t);
            }
        }
        n as usize
    }
}

impl Fleet {
    /// Ship `id`, attacked unprovoked by firepower `attacker`, weighs up
    /// letting all its cargo go (once at each `stage`: 0 attacked, 1 its
    /// hull under half, 2 under a quarter): the more outgunned, the
    /// likelier. (Only the traffic, with cargo aboard, and not again once
    /// it has.)
    pub fn weigh_up(&mut self, id: u32, attacker: f64, stage: u8) {
        let Some(n) = self.npcs.get_mut(id as usize).filter(|n| n.id == id) else { return };
        if n.is_warship() || n.raider || n.cargo.iter().sum::<u32>() == 0 || self.gave_up.contains(&id) || self.jettisons.iter().any(|j| j.0 == id) {
            return;
        }
        let k = match self.weighed.iter().position(|w| w.0 == id) {
            Some(k) => k,
            None => {
                self.weighed.push((id, 0));
                self.weighed.len() - 1
            }
        };
        if self.weighed[k].1 & (1 << stage) != 0 {
            return;
        }
        self.weighed[k].1 |= 1 << stage;
        let own = n.threat();
        if n.rng.f64() < crate::jettison::give_up_chance(attacker, own) {
            self.jettisons.push((id, crate::jettison::Why::Threat));
        }
    }

    /// Ships of the traffic running from raiders that have caught up with
    /// them: now and then one lets its cargo go, to run the lighter (once
    /// a chase).
    fn run_lighter(&mut self) {
        let chases: Vec<(u32, f64)> = self
            .live
            .iter()
            .filter_map(|l| match l.mode {
                Mode::Raiding { prey, .. } => self.live_ship(prey).filter(|p| matches!(p.mode, Mode::Departing { .. } | Mode::Fleeing { .. })).map(|p| (prey, (p.pos - l.pos).length())),
                _ => None,
            })
            .collect();
        for (prey, d) in chases {
            if d > HUNT_CLOSE * 1.5 {
                continue;
            }
            let Some(n) = self.npcs.get_mut(prey as usize).filter(|n| n.id == prey) else { continue };
            if n.cargo.iter().sum::<u32>() == 0 || self.gave_up.contains(&prey) || self.jettisons.iter().any(|j| j.0 == prey) {
                continue;
            }
            let k = match self.weighed.iter().position(|w| w.0 == prey) {
                Some(k) => k,
                None => {
                    self.weighed.push((prey, 0));
                    self.weighed.len() - 1
                }
            };
            if self.weighed[k].1 & 8 != 0 {
                continue;
            }
            self.weighed[k].1 |= 8;
            if n.rng.f64() < RUN_LIGHTER {
                self.jettisons.push((prey, crate::jettison::Why::Lighten));
            }
        }
    }

    /// Ship `id` has let all its cargo go: the raiders after it break off
    /// and go for the cargo (their drones fetch it). Their names.
    pub fn gave_up(&mut self, id: u32, t: f64) -> Vec<String> {
        if !self.gave_up.contains(&id) {
            self.gave_up.push(id);
        }
        let mut names = Vec::new();
        for l in self.live.iter_mut() {
            if let Mode::Raiding { prey, off, until, station } = l.mode {
                if prey == id {
                    l.mode = Mode::Salvaging { off, until, since: t, done: false, station };
                    names.push(self.npcs[l.idx].name.clone());
                }
            }
        }
        names
    }

    /// The player has let all its cargo go: the raiders that came for it
    /// unprovoked break off (it gave them no cause to fight on), and go
    /// for the cargo; a while before they come for it again. Their names.
    pub fn player_gave_up(&mut self, t: f64, sp: Option<DVec3>) -> Vec<String> {
        let mut names = Vec::new();
        for id in std::mem::take(&mut self.raiding_player) {
            let Some(k) = self.live.iter().position(|l| self.npcs[l.idx].id == id) else { continue };
            let n = &mut self.npcs[self.live[k].idx];
            if n.alert_until < t {
                continue;
            }
            n.alert_until = t;
            names.push(n.name.clone());
            let l = &mut self.live[k];
            if matches!(l.mode, Mode::Hunting) {
                // (back to watching the station after, from about here)
                let off = sp.map_or(DVec3::X * WATCH_OFF.0, |sp| l.pos - sp);
                l.mode = Mode::Salvaging { off, until: t + 3600.0, since: t, done: false, station: true };
            }
            self.spared.push((id, t + ALERT_SECS * 3.0));
        }
        names
    }

    /// The player has provoked ship `id` (locked on it, or fired on it):
    /// if it was raiding the player, it is no longer unprovoked.
    pub fn provoked(&mut self, id: u32) {
        self.raiding_player.retain(|&r| r != id);
    }

    /// whether ship `id` had let all its cargo go (asked once: it is
    /// forgotten, the player told, its owners the colder for being fired on)
    pub fn take_given_up(&mut self, id: u32) -> bool {
        let had = self.gave_up.contains(&id);
        self.gave_up.retain(|&g| g != id);
        had
    }
}

/// of the ships running from raiders that have caught up, the share that
/// let their cargo go to run the lighter
const RUN_LIGHTER: f64 = 0.5;

/// sensor range for ships: they can be targeted, and are labelled, within
/// this distance, m
pub const SENSOR_RANGE: f64 = 300_000.0;

impl Fleet {
    fn live_ship(&self, id: u32) -> Option<&Live> {
        self.live.iter().find(|l| self.npcs[l.idx].id == id)
    }

    /// Where a ship flying in the player's system is: position, velocity,
    /// attitude.
    pub fn state(&self, id: u32) -> Option<(DVec3, DVec3, DQuat)> {
        self.live_ship(id).map(|l| (l.pos, l.vel, l.rot))
    }

    /// The ships flying in the player's system, for collisions.
    pub fn bodies(&self) -> Vec<Body> {
        self.live
            .iter()
            .map(|l| {
                let n = &self.npcs[l.idx];
                let at_port = matches!(l.mode, Mode::Docked { .. } | Mode::Docking(_) | Mode::Undocking { .. });
                Body { id: n.id, pos: l.pos, vel: l.vel, rot: l.rot, class: n.class, mass: CLASSES[n.class].mass(n.cargo.iter().sum()), fixed: matches!(l.mode, Mode::Docked { .. }), at_port }
            })
            .collect()
    }

    /// Ship `id` moved `dp` and its velocity changed by `dv` (a bump).
    pub fn nudge(&mut self, id: u32, dp: DVec3, dv: DVec3) {
        if let Some(k) = self.live.iter().position(|l| self.npcs[l.idx].id == id) {
            let l = &mut self.live[k];
            if !matches!(l.mode, Mode::Docked { .. }) {
                l.pos += dp;
                l.vel += dv;
            }
        }
    }

    /// the ships in the player's system: id and position
    pub fn positions(&self) -> impl Iterator<Item = (u32, DVec3)> + '_ {
        self.live.iter().map(|l| (self.npcs[l.idx].id, l.pos))
    }

    pub fn npc(&self, id: u32) -> Option<&Npc> {
        self.npcs.get(id as usize).filter(|n| n.id == id)
    }

    /// Whether the pack whose first raider is `key` (of faction `f`) comes
    /// for the player: it weighs up the player's standing with it, once
    /// (a pack that lets it pass leaves it be a while).
    fn will_raid(&mut self, key: u32, f: Option<u8>, t: f64) -> bool {
        self.spared.retain(|s| s.1 > t);
        if self.spared.iter().any(|s| s.0 == key) {
            return false;
        }
        let s = f.map_or(-100.0, |f| self.standing[f as usize]);
        if crate::systems::roll() < raid_chance(s) {
            return true;
        }
        self.spared.push((key, t + ALERT_SECS * 3.0));
        let name = self.npcs.get(key as usize).map_or(String::new(), |n| n.name.clone());
        self.news.push(format!("{name} ({}) lets you pass: your standing with them ({s:+.0}) holds them off.", crate::factions::name(f)));
        false
    }

    /// Raiders lying in wait here see the player near: the pack of them
    /// (of its faction, waiting here) comes for it, unless the player's
    /// standing with it holds it off.
    fn raiders_watch(&mut self, model: &SystemModel, t: f64) {
        let (pp, _, _) = self.player;
        let _ = model;
        let seen: Vec<(u32, Option<u8>)> = self
            .live
            .iter()
            .filter(|l| matches!(l.mode, Mode::Lurking { .. }) && (l.pos - pp).length() < RAID_SEE && self.npcs[l.idx].alert_until < t && !self.quarry.contains(&self.npcs[l.idx].id))
            .map(|l| (self.npcs[l.idx].id, self.npcs[l.idx].faction))
            .collect();
        let mut packs: Vec<(u32, Option<u8>)> = Vec::new();
        for (id, f) in seen {
            if !packs.iter().any(|p| p.1 == f) {
                packs.push((id, f));
            }
        }
        for (key, f) in packs {
            if !self.will_raid(key, f, t) {
                continue;
            }
            let mut names = Vec::new();
            for l in self.live.iter().filter(|l| matches!(l.mode, Mode::Lurking { .. })) {
                let n = &mut self.npcs[l.idx];
                if n.raider && n.faction == f && n.alert_until < t && !self.quarry.contains(&n.id) {
                    n.next_fire = n.next_fire.max(t + 4.0);
                    n.alert_until = t + ALERT_SECS;
                    names.push(n.name.clone());
                    self.raiding_player.push(n.id);
                }
            }
            if let Some(first) = names.first() {
                let more = if names.len() > 1 { format!(" and {} more", names.len() - 1) } else { String::new() };
                self.news.push(format!("RAIDERS: {first}{more} ({}) coming for you!", crate::factions::name(f)));
            }
        }
    }

    /// Raiders off the station: a ship leaving it (a freighter or miner, or
    /// the player), once a safe way from the station and within their
    /// sight, and the pack falls on it (its drive can't warm up till it is
    /// clear of the planet: it has to run for it).
    fn watchers_watch(&mut self, model: &SystemModel, t: f64) {
        let Some(st) = model.hub else { return };
        // (where the station was when the ships were where they are: it
        // moves fast, with its planet round the star)
        let (sp, _, _) = model.station_frame(st, t);
        let watchers: Vec<(usize, DVec3, Option<u8>)> = (0..self.live.len())
            .filter(|&k| matches!(self.live[k].mode, Mode::Watching { .. }))
            .map(|k| (k, self.live[k].pos, self.npcs[self.live[k].idx].faction))
            .collect();
        if watchers.is_empty() {
            return;
        }
        // the player, out past the station's reach
        let (pp, _, _) = self.player;
        if (pp - sp).length() > WATCH_SAFE {
            let near = watchers.iter().find(|w| (w.1 - pp).length() < WATCH_SEE && self.npcs[self.live[w.0].idx].alert_until < t && !self.quarry.contains(&self.npcs[self.live[w.0].idx].id)).map(|w| (self.npcs[self.live[w.0].idx].id, w.2));
            if let Some((_, f)) = near.filter(|&(key, f)| self.will_raid(key, f, t)) {
                let mut names = Vec::new();
                for &(k, _, wf) in &watchers {
                    let n = &mut self.npcs[self.live[k].idx];
                    if wf == f && n.alert_until < t && !self.quarry.contains(&n.id) {
                        n.next_fire = n.next_fire.max(t + 4.0);
                        n.alert_until = t + ALERT_SECS;
                        names.push(n.name.clone());
                        self.raiding_player.push(n.id);
                    }
                }
                if let Some(first) = names.first() {
                    let more = if names.len() > 1 { format!(" and {} more", names.len() - 1) } else { String::new() };
                    self.news.push(format!("RAIDERS: {first}{more} ({}) coming for you!", crate::factions::name(f)));
                }
                return;
            }
        }
        // a ship of the traffic burning out to jump
        for &(_, wp, f) in &watchers {
            let prey = (0..self.live.len())
                .filter(|&k| {
                    let n = &self.npcs[self.live[k].idx];
                    matches!(self.live[k].mode, Mode::Departing { .. }) && !n.is_warship() && !n.raider && n.faction != f
                })
                .filter(|&k| (self.live[k].pos - sp).length() > WATCH_SAFE && (self.live[k].pos - wp).length() < WATCH_SEE)
                .min_by(|&a, &b| (self.live[a].pos - wp).length().total_cmp(&(self.live[b].pos - wp).length()));
            let Some(k) = prey else { continue };
            let id = self.npcs[self.live[k].idx].id;
            let mut pack = 0.0;
            for w in 0..self.live.len() {
                if let Mode::Watching { off, until } = self.live[w].mode {
                    if self.npcs[self.live[w].idx].faction == f {
                        self.live[w].mode = Mode::Raiding { prey: id, off, until, station: true };
                        pack += self.npcs[self.live[w].idx].threat();
                    }
                }
            }
            self.weigh_up(id, pack, 0);
            // (a call heard within reach of a run to it)
            if (self.live[k].pos - self.player.0).length() < DISTRESS_RANGE {
                self.news.push(format!("DISTRESS: {} attacked by raiders off {}!", self.npcs[self.live[k].idx].name, model.bodies[st].name));
            }
            return;
        }
    }

    /// A ship of the traffic jumping in where raiders lie in wait (not of
    /// its own faction): now and then it drops out by the star, among
    /// them, and they fall on it.
    fn ambush(&mut self, i: usize, model: &SystemModel, t: f64) {
        let faction = self.npcs[i].faction;
        let pack: Vec<usize> = (0..self.live.len())
            .filter(|&k| matches!(self.live[k].mode, Mode::Lurking { .. }) && self.npcs[self.live[k].idx].faction != faction)
            .collect();
        if pack.is_empty() || self.npcs[i].rng.f64() >= AMBUSH {
            return;
        }
        let id = self.npcs[i].id;
        let Some(l) = self.live.iter_mut().find(|l| l.idx == i) else { return };
        let (p, v) = crate::player::arrival_point(model, t);
        let mut rng = Rng::new(self.npcs[i].rng.next_u64());
        l.pos = p + random_dir(&mut rng) * rng.range(15_000.0, 30_000.0);
        l.vel = v;
        // (its drive warming up at once: its way out)
        l.mode = Mode::Fleeing { until: t + FLEE_REACT + self.npcs[i].warmup() };
        let raider_faction = self.npcs[self.live[pack[0]].idx].faction;
        let mut might = 0.0;
        for &k in &pack {
            if self.npcs[self.live[k].idx].faction == raider_faction {
                if let Mode::Lurking { off, until } = self.live[k].mode {
                    self.live[k].mode = Mode::Raiding { prey: id, off, until, station: false };
                    might += self.npcs[self.live[k].idx].threat();
                }
            }
        }
        self.weigh_up(id, might, 0);
        if self.live.iter().find(|l| l.idx == i).is_some_and(|l| (l.pos - self.player.0).length() < DISTRESS_RANGE) {
            self.news.push(format!("DISTRESS: {} ambushed by raiders by the star!", self.npcs[i].name));
        }
    }

    /// the raider `id` is after a ship of the traffic: which
    pub fn prey_of(&self, id: u32) -> Option<u32> {
        self.live_ship(id).and_then(|l| match l.mode {
            Mode::Raiding { prey, .. } => Some(prey),
            _ => None,
        })
    }

    /// The raiders here: id, where, and whether lying in wait (true) or
    /// salvaging (false); the others left out.
    pub fn raiders_here(&self) -> Vec<(u32, DVec3, bool)> {
        self.live
            .iter()
            .filter_map(|l| match l.mode {
                Mode::Lurking { .. } | Mode::Watching { .. } => Some((self.npcs[l.idx].id, l.pos, true)),
                Mode::Salvaging { done: false, .. } => Some((self.npcs[l.idx].id, l.pos, false)),
                _ => None,
            })
            .collect()
    }

    /// raider `id` sets its drone to fetching the containers near
    pub fn start_salvage(&mut self, id: u32, t: f64) {
        if let Some(l) = self.live.iter_mut().find(|l| self.npcs[l.idx].id == id) {
            match l.mode {
                Mode::Lurking { off, until } => l.mode = Mode::Salvaging { off, until, since: t, done: false, station: false },
                Mode::Watching { off, until } => l.mode = Mode::Salvaging { off, until, since: t, done: false, station: true },
                _ => {}
            }
        }
    }

    /// raider `id`'s drone has fetched all there was (at game time `t`;
    /// the wreckage given a few seconds to come apart first)
    pub fn salvage_done(&mut self, id: u32, t: f64) {
        if let Some(l) = self.live.iter_mut().find(|l| self.npcs[l.idx].id == id) {
            if let Mode::Salvaging { off, until, since, station, .. } = l.mode {
                if t > since + 5.0 {
                    l.mode = Mode::Salvaging { off, until, since, done: true, station };
                }
            }
        }
    }

    /// `n` t of good `g` into ship `id`'s hold (what it has room for)
    pub fn give_cargo(&mut self, id: u32, g: usize, n: u32) {
        if let Some(npc) = self.npc_mut(id) {
            let room = CLASSES[npc.class].capacity.saturating_sub(npc.cargo.iter().sum());
            npc.cargo[g] += n.min(room);
        }
    }

    /// The miners in the player's system hovering at their rocks, ready to
    /// work: id, where it is, the rock, when it will be done.
    pub fn miners_at_work(&self, model: &SystemModel) -> Vec<(u32, DVec3, usize, f64)> {
        self.live
            .iter()
            .filter_map(|l| match l.mode {
                Mode::Mining { rock, off, want, until, .. } if rock < model.bodies.len() && (off - want).length() < 50.0 => Some((self.npcs[l.idx].id, l.pos, rock, until)),
                _ => None,
            })
            .collect()
    }

    pub fn is_docked(&self, id: u32) -> bool {
        self.live_ship(id).is_some_and(|l| matches!(l.mode, Mode::Docked { .. }))
    }

    /// What a ship in the player's system is doing, and where it is bound
    /// (a system index, or None for the station here).
    pub fn activity(&self, id: u32) -> Option<(String, Option<usize>)> {
        let l = self.live_ship(id)?;
        let bound = if l.to != self.system { Some(l.to) } else { None };
        Some(match l.mode {
            Mode::Docked { port, unload_at, load_at, .. } => {
                let what = if unload_at >= 0.0 {
                    "unloading"
                } else if load_at >= 0.0 {
                    "waiting for cargo"
                } else {
                    "loaded, about to leave"
                };
                (format!("docked at port {}, {what}", port + 1), bound)
            }
            Mode::Undocking { port, .. } => (format!("undocking from port {}", port + 1), bound),
            Mode::Departing { .. } => ("leaving, burning out to jump".into(), bound),
            Mode::Arriving(ap) => (if ap.braking { "inbound, braking" } else { "inbound" }.into(), None),
            Mode::Fixing { .. } => ("just jumped in: taking a navigation fix".into(), None),
            Mode::Heading { .. } => ("heading in to the station".into(), None),
            Mode::Waiting => ("holding: no free docking port".into(), None),
            Mode::Docking(d) => (format!("docking at port {}: {}", d.port + 1, d.status()), None),
            Mode::Hunting => ("HUNTING YOU".into(), None),
            Mode::Prospecting(_) => ("flying out to its rock, to mine".into(), None),
            Mode::Mining { .. } => ("mining, its drones at work".into(), None),
            Mode::Lurking { .. } => ("lying in wait by the star".into(), Some(self.npcs[l.idx].home)),
            Mode::Watching { .. } => ("lying in wait off the station".into(), Some(self.npcs[l.idx].home)),
            Mode::Raiding { prey, .. } => (format!("attacking {}", self.npc(prey).map_or("a ship", |n| n.name.as_str())), None),
            Mode::Salvaging { .. } => ("its drone out, fetching the cargo".into(), None),
            Mode::Fleeing { .. } => ("RUNNING FROM RAIDERS".into(), None),
            Mode::Guarding { obj, .. } if obj == STATION_POST => ("on guard by the station".into(), None),
            Mode::Guarding { obj, .. } => (format!("guarding {}", crate::objects::name(obj)), None),
        })
    }

    /// The station's defence force (those of it flying here) comes for
    /// the player, for `why`: whether there is one.
    pub fn rouse_defence(&mut self, t: f64, why: &str) -> bool {
        let mut any = false;
        let Fleet { npcs, live, news, .. } = self;
        for l in live.iter() {
            let n = &mut npcs[l.idx];
            if !n.post {
                continue;
            }
            if n.alert_until < t {
                n.next_fire = n.next_fire.max(t + 4.0);
            }
            n.alert_until = t + ALERT_SECS;
            any = true;
        }
        if any {
            news.push(format!("WARNING: {why} The station's defence force is coming for you!"));
        }
        any
    }

    /// the station's defence force after the player already
    pub fn defence_roused(&self, t: f64) -> bool {
        self.live.iter().any(|l| self.npcs[l.idx].post && self.npcs[l.idx].alert_until > t)
    }

    /// the station's defence force flying here, any of it
    pub fn defence_here(&self) -> bool {
        self.live.iter().any(|l| self.npcs[l.idx].post)
    }

    /// Ship `id` has been fired on (or locked on) by the player: the
    /// warships of its own faction flying within `PATROL_RANGE` of it (it
    /// among them) take up the hunt; the others' leave it be (a pirate's
    /// pack rallies to it, the police don't).
    /// Ship `id` is just out of a jump, at the jump point.
    pub fn just_jumped_in(&self, id: u32) -> bool {
        self.live_ship(id).is_some_and(|l| matches!(l.mode, Mode::Fixing { .. }))
    }

    pub fn deliver_k(&self, sys: usize) -> f64 {
        self.ports.get(sys).map_or(1.0, |p| p.deliver)
    }

    pub fn rouse_patrols(&mut self, id: u32, t: f64) {
        let Some(at) = self.state(id).map(|s| s.0) else { return };
        let Some(faction) = self.npc(id).map(|n| n.faction) else { return };
        let Fleet { npcs, live, news, .. } = self;
        for l in live.iter_mut() {
            let n = &mut npcs[l.idx];
            if n.id != id && (!n.is_warship() || n.faction != faction || (l.pos - at).length() > PATROL_RANGE) {
                continue;
            }
            let was = n.alert_until > t;
            n.alert_until = t + ALERT_SECS;
            if !was {
                n.next_fire = n.next_fire.max(t + 4.0);
                news.push(format!("WARNING: {} is coming for you!", n.name));
            }
            // (it turns to the hunt as it flies: `fly`)
            let _ = &l.mode;
        }
    }

    /// Take `share` (0..1) off ship `id`'s hull: what is left, or None if
    /// it is not flying here.
    pub fn damage(&mut self, id: u32, share: f32) -> Option<f32> {
        self.live_ship(id)?;
        let n = self.npcs.get_mut(id as usize)?;
        n.hull = (n.hull - share).max(0.0);
        // (what would read 0% is nothing left)
        if n.hull < crate::weapons::HULL_GONE {
            n.hull = 0.0;
        }
        Some(n.hull)
    }

    pub fn npc_mut(&mut self, id: u32) -> Option<&mut Npc> {
        self.npcs.get_mut(id as usize).filter(|n| n.id == id)
    }

    /// Ship `id` dodges (along `dir`), or stops dodging.
    pub fn set_evade(&mut self, id: u32, dir: Option<DVec3>) {
        if let Some(k) = self.live.iter().position(|l| self.npcs[l.idx].id == id) {
            self.live[k].evade = dir;
        }
    }

    /// Ship `id` turns its nose on `dir` (for its turrets), or stops.
    pub fn set_face(&mut self, id: u32, dir: Option<DVec3>) {
        if let Some(k) = self.live.iter().position(|l| self.npcs[l.idx].id == id) {
            self.live[k].face = dir;
        }
    }

    /// the ships flying here: id, position, velocity, attitude, docked
    pub fn live_states(&self) -> impl Iterator<Item = (u32, DVec3, DVec3, DQuat, bool)> + '_ {
        self.live.iter().map(|l| (self.npcs[l.idx].id, l.pos, l.vel, l.rot, matches!(l.mode, Mode::Docked { .. })))
    }

    /// The player's ship is gone: nobody is after it any more (the
    /// warships hunting it break off and go about their business).
    pub fn stand_down(&mut self) {
        for n in self.npcs.iter_mut() {
            n.alert_until = 0.0;
        }
    }

    /// Ship `id` is destroyed: it leaves the traffic for good (its docking
    /// port freed). Its model, if it has one, and what it was: where, how
    /// fast, its attitude, its class and the tonnes aboard.
    pub fn destroy(&mut self, id: u32, model: &mut SystemModel) -> Option<(Entity, DVec3, DVec3, DQuat, usize, [u32; market::N_GOODS])> {
        let k = self.live.iter().position(|l| self.npcs[l.idx].id == id)?;
        let l = self.live.remove(k);
        for o in model.dock_mut(hub(model)).occupied.iter_mut() {
            if *o == Some(id) {
                *o = None;
            }
        }
        let n = &mut self.npcs[l.idx];
        n.leg = Leg::Lost;
        n.hull = 0.0;
        let cargo = std::mem::replace(&mut n.cargo, [0; market::N_GOODS]);
        Some((l.entity, l.pos, l.vel, l.rot, n.class, cargo))
    }

    /// (dev) Three raiders set lying in wait here: by the star, or (`station`)
    /// off the station.
    pub fn dev_raiders(&mut self, model: &mut SystemModel, t: f64, station: bool) {
        let pick: Vec<usize> = (0..self.npcs.len()).filter(|&i| self.npcs[i].raider && !self.live.iter().any(|l| l.idx == i)).take(3).collect();
        for i in pick {
            self.npcs[i].leg = Leg::Lurking { sys: model.index, until: t + 12.0 * 3600.0, station };
            go_live(self, i, model, [None, None], t);
        }
    }

    /// (dev) The nearest freighter to `at` caught by the raiders here.
    pub fn dev_ambush(&mut self, model: &SystemModel, at: DVec3, t: f64) {
        let Some(k) = (0..self.live.len())
            .filter(|&k| !self.npcs[self.live[k].idx].is_warship() && !self.npcs[self.live[k].idx].raider)
            .min_by(|&a, &b| (self.live[a].pos - at).length().total_cmp(&(self.live[b].pos - at).length()))
        else {
            return;
        };
        let i = self.live[k].idx;
        // (laden, and sure to be caught)
        let cap = CLASSES[self.npcs[i].class].capacity;
        self.npcs[i].cargo[0] = cap;
        for _ in 0..20 {
            if !matches!(self.live[k].mode, Mode::Fleeing { .. }) {
                self.ambush(i, model, t);
            }
        }
    }

    /// (dev) The nearest miner to `at` set to work at once, hovering at
    /// the rock nearest its station; where it is, and the rock.
    pub fn dev_mine(&mut self, model: &mut SystemModel, at: DVec3, t: f64) -> Option<(DVec3, usize)> {
        let k = (0..self.live.len()).filter(|&k| self.npcs[self.live[k].idx].miner).min_by(|&a, &b| (self.live[a].pos - at).length().partial_cmp(&(self.live[b].pos - at).length()).unwrap())?;
        let rock = pick_rock(model, t, &mut Rng::new(1))?;
        let (rp, _) = model.state(rock, t);
        let sp = model.station_frame(hub(model), t).0;
        let (_, want) = hover_over(model, rock, sp - rp, t);
        let l = &mut self.live[k];
        if let Mode::Docked { port, .. } | Mode::Undocking { port, .. } = l.mode {
            model.dock_mut(hub(model)).occupied[port] = None;
        }
        l.pos = rp + crate::world::rock_rotation(model, rock, t).as_dquat() * want;
        l.mode = Mode::Mining { rock, off: want, want, since: t, until: t + 3600.0 };
        Some((l.pos, rock))
    }

    /// for testing: ship `id` holds `dist` m off the station, out of its
    /// port

    pub fn dev_hold_off(&mut self, id: u32, model: &mut SystemModel, t: f64, dist: f64) {
        let (sp, sv, _) = model.station_frame(hub(model), t);
        for o in model.dock_mut(hub(model)).occupied.iter_mut() {
            if *o == Some(id) {
                *o = None;
            }
        }
        if let Some(k) = self.live.iter().position(|l| self.npcs[l.idx].id == id) {
            let l = &mut self.live[k];
            l.pos = sp + DVec3::new(0.3, 0.9, 0.2).normalize() * dist;
            l.vel = sv;
            l.mode = Mode::Waiting;
        }
    }

    /// for testing: the docked ships leave now
    pub fn dev_hurry(&mut self, t: f64) {
        for l in self.live.iter_mut() {
            if let Mode::Docked { port, .. } = l.mode {
                l.mode = Mode::Docked { port, unload_at: -1.0, load_at: t, until: t + 1.0 };
            }
        }
    }

    /// for testing: the arriving ships are at the station
    pub fn dev_bring_in(&mut self, model: &SystemModel, t: f64) {
        let (sp, sv, _) = model.station_frame(hub(model), t);
        let mut k = 0.0;
        for l in self.live.iter_mut() {
            if let Mode::Arriving(_) = l.mode {
                k += 1.0;
                let dir = DVec3::new((k * 2.1f64).cos(), 0.2, (k * 2.1f64).sin()).normalize();
                l.pos = sp + dir * (model.dock(hub(model)).shape.radius as f64 + 600.0 + 150.0 * k);
                l.vel = sv;
                l.rot = DQuat::from_rotation_arc(DVec3::NEG_Z, -dir);
                l.mode = Mode::Waiting;
            }
        }
    }
}

/// Run the fleet up to the game time; models come and go with the ships.
#[allow(clippy::too_many_arguments)]
/// how far out in front of a port, and how far off its line, a ship out
/// in space keeps others from docking there, m
const PORT_CLEAR_OUT: f64 = 400.0;
const PORT_CLEAR_SIDE: f64 = 80.0;

/// Mark the ports with a ship close in front of them (out in space, not
/// docked or docking: those hold their own ports), the nearest such ship
/// each, so no other ship goes to dock there meanwhile.
fn crowd_ports(model: &mut SystemModel, fleet: &Fleet, ship: &Ship, t: f64) {
    let mut loose: Vec<(u32, DVec3)> = fleet.live.iter().filter(|l| !matches!(l.mode, Mode::Docked { .. } | Mode::Docking(_))).map(|l| (fleet.npcs[l.idx].id, l.pos)).collect();
    if !ship.docked && ship.docking.is_none() && ship.wrecked.is_none() {
        loose.push((crate::world::PLAYER_NEAR, ship.pos));
    }
    for k in 0..model.stations.len() {
        let st = model.stations[k];
        let n = model.docks.get(k).map_or(0, |d| d.ports.len());
        let mut near = vec![None; n];
        // (only a station with a ship about it)
        let sp = model.station_frame(st, t).0;
        if loose.iter().any(|(_, p)| (*p - sp).length() < 5_000.0) {
            for (i, slot) in near.iter_mut().enumerate() {
                let (face, dir) = model.port_frame(st, i, t);
                let mut best = f64::MAX;
                for &(id, p) in &loose {
                    let rel = p - face;
                    let out = rel.dot(dir);
                    let off = (rel - dir * out).length();
                    if (-20.0..PORT_CLEAR_OUT).contains(&out) && off < PORT_CLEAR_SIDE && rel.length() < best {
                        best = rel.length();
                        *slot = Some(id);
                    }
                }
            }
        }
        if let Some(d) = model.docks.get_mut(k) {
            d.near = near;
        }
    }
}

pub fn simulate(
    mut commands: Commands,
    mut fleet: ResMut<Fleet>,
    mut model: ResMut<SystemModel>,
    mut ship: ResMut<Ship>,
    clock: Res<SimClock>,
    mut msg: ResMut<crate::player::Message>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut stocks: ResMut<crate::market::Stocks>,
) {
    let targeted = ship.target_ship.filter(|&id| fleet.state(id).is_some());
    fleet.player = (ship.pos, ship.vel, clock.t);
    fleet.player_r = (!ship.docked && ship.wrecked.is_none()).then(|| hull_reach(ship.class));
    fleet.standing = ship.standing;
    for news in std::mem::take(&mut fleet.news) {
        msg.show(news);
    }
    // (and time slow enough to see it: docked, any rate may be picked,
    // and at x1000 a tenth-of-a-second docking took thousands of steps a
    // frame, each ship looking out for every other)
    let watched = clock.accel <= 100.0 && model.hub.is_some_and(|h| (model.station_frame(h, clock.t).0 - ship.pos).length() < WATCH_RANGE);
    let held = held(&ship, &model);
    crowd_ports(&mut model, &fleet, &ship, clock.t);
    for e in fleet.advance(&mut model, held, watched, clock.t) {
        if e != Entity::PLACEHOLDER {
            commands.entity(e).despawn();
        }
    }
    // what they unloaded and loaded goes in and out of the station's stock
    let k = fleet.deliver_k(model.index);
    let traded = std::mem::take(&mut fleet.traded).map(|n| (n as f64 * k).round() as i64);
    if traded != [0; market::N_GOODS] {
        if let Some(h) = model.hub {
            stocks.change(market::stock_key(model.index, 0), crate::market::usual_stock_at(&model, h), clock.t, traded);
        }
    }
    spawn_models(&mut fleet, ship.pos, clock.accel > 100.0, &mut commands, &mut meshes, &mut materials, &mut images);
    // a targeted ship that has jumped out
    if let Some(id) = targeted {
        if fleet.state(id).is_none() {
            ship.target_ship = None;
            let name = fleet.npc(id).map_or(String::new(), |n| n.name.clone());
            msg.show(format!("{name} has jumped out of the system."));
        }
    }
}

/// Put the ships flying in the player's system where they are, relative to
/// the player (the floating origin), with their engines going; and label
/// those within a few tens of km.
#[allow(clippy::type_complexity)]
pub fn place(
    mut commands: Commands,
    fleet: Res<Fleet>,
    ship: Res<Ship>,
    mut models: Query<(&NpcModel, &mut Transform, &mut Drives)>,
    mut labels: Query<(Entity, &NpcLabel, &mut Text, &mut Node, &mut TextColor)>,
    camera: Single<(&Camera, &GlobalTransform), With<ShipCamera>>,
    hud: Single<Entity, With<crate::hud::HudRoot>>,
) {
    let by_id: std::collections::HashMap<u32, &Live> = fleet.live.iter().map(|l| (fleet.npcs[l.idx].id, l)).collect();
    for (m, mut t, mut d) in models.iter_mut() {
        if let Some(l) = by_id.get(&m.0) {
            t.translation = (l.pos - ship.pos).as_vec3();
            t.rotation = l.rot.as_quat();
            *d = Drives { thrust: l.thrust as f32, torque: l.torque.as_vec3(), rcs: l.rcs.as_vec3() };
        }
    }
    // labels: one per live ship, shown when near and in view
    let (cam, cam_gt) = *camera;
    let mut have = std::collections::HashSet::new();
    for (e, lab, mut text, mut node, mut color) in labels.iter_mut() {
        let Some(l) = by_id.get(&lab.0) else {
            commands.entity(e).despawn();
            continue;
        };
        have.insert(lab.0);
        let rel = l.pos - ship.pos;
        let d = rel.length();
        // from the camera, which is off the ship in the outside views
        let from_cam = rel - cam_gt.translation().as_dvec3();
        let targeted = ship.target_ship == Some(lab.0);
        // docked ships crowd round the station's label: those only up
        // close, or targeted
        let range = if targeted {
            f64::INFINITY
        } else if matches!(l.mode, Mode::Docked { .. }) {
            400.0
        } else {
            SENSOR_RANGE
        };
        color.0 = if targeted { Color::srgb(1.0, 0.8, 0.4) } else { Color::srgb(0.75, 0.85, 1.0) };
        let p = crate::camera::to_viewport(cam, cam_gt, rel.as_vec3());
        match p {
            Ok(v) if from_cam.length().min(d) < range && from_cam.as_vec3().dot(cam_gt.forward().as_vec3()) > 0.0 => {
                let npc = &fleet.npcs[l.idx];
                let c = &CLASSES[npc.class];
                node.display = Display::Flex;
                node.left = Val::Px(v.x + 10.0);
                node.top = Val::Px(v.y + 6.0);
                text.0 = format!("{} ({})  {}", npc.name, c.name, crate::hud::fmt_dist(d));
            }
            _ => node.display = Display::None,
        }
    }
    for l in &fleet.live {
        let id = fleet.npcs[l.idx].id;
        if !have.contains(&id) {
            let e = commands
                .spawn((
                    Text::new(""),
                    TextFont::from_font_size(12.0),
                    TextColor(Color::srgb(0.75, 0.85, 1.0)),
                    Node { position_type: PositionType::Absolute, display: Display::None, ..default() },
                    NpcLabel(id),
                ))
                .id();
            commands.entity(*hud).add_child(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ship on a collision course is pushed aside; one passing wide is
    /// left alone.
    #[test]
    fn ships_keep_clear() {
        let o = |pos: DVec3, vel: DVec3| Obstacle { id: 1, pos, vel, r: 10.0, at: 0.0 };
        // coming straight at it from 1 km, a little off its line
        let head_on = [o(DVec3::new(5.0, 0.0, -1000.0), DVec3::new(0.0, 0.0, 50.0))];
        let push = avoid(0, DVec3::ZERO, DVec3::ZERO, 10.0, &head_on, 0.0).expect("a push");
        assert!(push.x < 0.0, "{push:?}");
        // passing 500 m off
        let wide = [o(DVec3::new(500.0, 0.0, -1000.0), DVec3::new(0.0, 0.0, 50.0))];
        assert!(avoid(0, DVec3::ZERO, DVec3::ZERO, 10.0, &wide, 0.0).is_none());
        // itself: no
        assert!(avoid(1, DVec3::ZERO, DVec3::ZERO, 10.0, &head_on, 0.0).is_none());
    }

    /// (lists the stations' defence forces, near the start first)
    #[test]
    #[ignore]
    fn dump_defence() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let fleet = generate(&g);
        let info = galaxy::generate_system(&g.systems[g.start]);
        println!("start {} station size {:?} owner {:?}", g.start, info.hub().map(|h| h.size()), info.hub().and_then(crate::factions::station_owner));
        for (j, _) in galaxy::neighbours(&g.systems, g.start, 12.0).into_iter().take(8) {
            let n = fleet.npcs.iter().filter(|n| n.post && n.home == j).count();
            println!("system {j} ({}): {n} defenders", g.systems[j].name);
        }
    }

    /// The bigger stations keep defence forces of their own faction's
    /// warships, on guard by them for good; the smallest none.
    #[test]
    fn stations_keep_defence_forces() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let fleet = generate(&g);
        let posts: Vec<&Npc> = fleet.npcs.iter().filter(|n| n.post).collect();
        assert!(posts.len() > 10, "{}", posts.len());
        for n in &posts {
            assert!(n.is_warship() && n.patrol.is_none());
            let Leg::Guarding { sys, obj, until } = n.leg else { panic!("{}: {:?}", n.name, n.leg) };
            assert_eq!(obj, STATION_POST);
            assert!(until.is_infinite());
            let info = galaxy::generate_system(&g.systems[sys]);
            let hub = info.hub().expect("a station to guard");
            assert_eq!(n.faction, crate::factions::station_owner(hub));
            assert!(hub.size() >= 0.25);
        }
        // a week on, still there
        let mut fleet = fleet;
        fleet.run_timetable(7.0 * 86_400.0);
        assert!(fleet.npcs.iter().filter(|n| n.post).all(|n| matches!(n.leg, Leg::Guarding { .. })));
    }

    /// A ship sitting on the way in to a port shuts it; one behind the
    /// ship coming in does not.
    #[test]
    fn a_blocked_way_in_shuts_a_port() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let mut model = SystemModel::new(&g, g.start);
        let st = model.info.hub().unwrap().clone();
        let (ports, shape) = crate::station::layout(st.seed, st.size());
        let h = model.hub.unwrap();
        model.dock_mut(h).occupied = vec![None; ports.len()];
        model.dock_mut(h).ports = ports;
        model.dock_mut(h).shape = shape;
        let (face, dir) = model.port_frame(h, 0, 0.0);
        let from = face + dir * 2000.0;
        let at = |p: DVec3| [Obstacle { id: 9, pos: p, vel: DVec3::ZERO, r: 10.0, at: 0.0 }];
        assert!(path_clear(&model, 0, from, 1, 10.0, &[], 0.0));
        assert!(!path_clear(&model, 0, from, 1, 10.0, &at(face + dir * 800.0), 0.0));
        assert!(!path_clear(&model, 0, from, 1, 10.0, &at(face + dir * 60.0), 0.0));
        assert!(path_clear(&model, 0, from, 1, 10.0, &at(face + dir * 2500.0), 0.0));
    }

    /// A ship hanging close in front of a port keeps the traffic from
    /// docking there (and the player's ship from docking at another's).
    #[test]
    fn ports_in_use_are_left_alone() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let mut model = SystemModel::new(&g, g.start);
        let st = model.info.hub().unwrap().clone();
        let (ports, shape) = crate::station::layout(st.seed, st.size());
        let h = model.hub.unwrap();
        let n = ports.len();
        model.dock_mut(h).occupied = vec![None; n];
        model.dock_mut(h).ports = ports;
        model.dock_mut(h).shape = shape;
        let fleet = generate(&g);
        let mut ship = crate::player::new_ship(&g, &model, 0.0);
        ship.docked = false;
        // the player 150 m out in front of the port the traffic would take
        let (face, dir) = model.port_frame(h, 0, 0.0);
        let want = free_port(&model, [None, None], face + dir * 1000.0, 0.0, 7, 0.0, &[]).unwrap();
        let (face, dir) = model.port_frame(h, want, 0.0);
        ship.pos = face + dir * 150.0;
        crowd_ports(&mut model, &fleet, &ship, 0.0);
        assert_eq!(model.dock(h).near[want], Some(crate::world::PLAYER_NEAR));
        let other = free_port(&model, [None, None], face + dir * 1000.0, 0.0, 7, 0.0, &[]);
        assert!(other.is_some_and(|p| p != want), "{other:?}");
        // gone far off: free again
        ship.pos = face + dir * 3000.0;
        crowd_ports(&mut model, &fleet, &ship, 0.0);
        assert_eq!(model.dock(h).near[want], None);
    }

    /// The timetable's flight in from the arrival point matches the real
    /// one (flown with the autopilot and docking computer, as when the
    /// player is far away): ships of every size, empty and full.
    #[test]
    fn timetable_matches_arrivals() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let sys = g.start;
        let mut model = SystemModel::new(&g, sys);
        let st = model.info.hub().unwrap().clone();
        let (ports, shape) = crate::station::layout(st.seed, st.size());
        let h = model.hub.unwrap();
        model.dock_mut(h).occupied = vec![None; ports.len()];
        model.dock_mut(h).ports = ports;
        model.dock_mut(h).shape = shape;
        for (class, full) in [(0, false), (6, true), (12, true)] {
            let mut fleet = generate(&g);
            fleet.system = sys;
            let h = hub(&model);
            model.dock_mut(h).occupied = vec![None; model.dock(h).ports.len()];
            let i = 0;
            fleet.npcs[i].class = class;
            fleet.npcs[i].cargo = [0; market::N_GOODS];
            if full {
                fleet.npcs[i].cargo[0] = CLASSES[class].capacity;
            }
            let expect = fleet.ports[sys].come_secs(&fleet.npcs[i]);
            fleet.npcs[i].leg = Leg::Approaching { sys, dock_at: expect };
            go_live(&mut fleet, i, &mut model, [None, None], 0.0);
            let Fleet { npcs, live, ports, traded, .. } = &mut fleet;
            let mut t = 0.0;
            while t < 14.0 * 86_400.0 && !matches!(live[0].mode, Mode::Docked { .. }) {
                fly(&mut live[0], &mut npcs[i], &mut model, [None, None], ports, traded, (DVec3::ZERO, DVec3::ZERO, 0.0), &[], &[], false, t, t + 60.0);
                t += 60.0;
            }
            let err = (t - expect).abs() / expect;
            assert!(err < 0.15, "class {class} full {full}: took {:.0} min, timetable {:.0} min", t / 60.0, expect / 60.0);
        }
    }

    /// A few hours of traffic at the starting station: ships dock, load,
    /// leave and jump, others jump in and dock, and no port is ever held
    /// by two ships.
    #[test]
    fn patrols_go_round() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let mut fleet = generate(&g);
        let warships: Vec<usize> = (0..fleet.npcs.len()).filter(|&i| fleet.npcs[i].is_warship() && !fleet.npcs[i].raider && !fleet.npcs[i].post).collect();
        assert!(!warships.is_empty());
        for &i in &warships {
            let n = &fleet.npcs[i];
            let p = n.patrol.as_ref().expect("a warship patrols");
            assert!(n.cargo.iter().sum::<u32>() == 0 && CLASSES[n.class].spec().containers() == 0);
            for k in 0..p.route.len() {
                let (a, b) = (p.route[k], p.route[(k + 1) % p.route.len()]);
                if a != b {
                    let ly = g.systems[a].pos.distance(g.systems[b].pos);
                    assert!(ly <= n.reach() + 1e-6, "{}: {a} to {b} is {ly} ly, reach {}", n.name, n.reach());
                }
            }
        }
        // a day of the timetable: patrols keep moving, and never run dry
        for k in 1..=96 {
            fleet.run_timetable(k as f64 * 900.0);
        }
        for &i in &warships {
            assert!(fleet.npcs[i].fuel >= 0.0);
        }
        let moved = warships.iter().filter(|&&i| fleet.npcs[i].patrol.as_ref().unwrap().at != 0).count();
        assert!(moved * 2 > warships.len(), "{moved} of {} moved on", warships.len());
    }

    /// Raiders: some havens in the galaxy, each with a few fast attack
    /// ships of a raiding faction, armed, a drone each, on no patrol; and
    /// no patrol flies for a raiding faction.
    #[test]
    fn raiders_from_havens() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let fleet = generate(&g);
        let raiders: Vec<&Npc> = fleet.npcs.iter().filter(|n| n.raider).collect();
        assert!(raiders.len() >= 6, "{} raiders", raiders.len());
        for r in &raiders {
            assert!(r.faction.is_some_and(|f| crate::factions::FACTIONS[f as usize].raids));
            assert!(matches!(CLASSES[r.class].name, "Kestrel" | "Lancer"), "{}", CLASSES[r.class].name);
            assert!(r.arms.drones >= 1 && r.arms.bays >= 1 && !r.arms.missiles.is_empty());
            assert!(r.patrol.is_none());
        }
        assert!(fleet.npcs.iter().filter(|n| n.patrol.is_some()).all(|n| n.faction.is_none_or(|f| !crate::factions::FACTIONS[f as usize].raids)));
    }

    /// Raiders off-screen: they go out to lie in wait by other systems'
    /// stars, and some come home with what they took from ships jumping
    /// in.
    #[test]
    fn raiders_raid() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let mut fleet = generate(&g);
        let (mut lurked, mut watched, mut looted) = (false, false, false);
        let mut t = 0.0;
        while t < 48.0 * 3600.0 && !(lurked && watched && looted) {
            t += 600.0;
            fleet.run_timetable(t);
            for n in fleet.npcs.iter().filter(|n| n.raider) {
                lurked |= matches!(n.leg, Leg::Lurking { sys, station: false, .. } if sys != n.home);
                watched |= matches!(n.leg, Leg::Lurking { sys, station: true, .. } if sys != n.home);
                looted |= n.cargo.iter().sum::<u32>() > 0;
            }
        }
        assert!(lurked, "no raider went out to a star");
        assert!(watched, "no raider went out to watch a station");
        assert!(looted, "no raider took anything");
    }

    /// A ship caught by raiders by the star runs, its drive warming up,
    /// and once warm jumps on to its station's planet (no missiles here:
    /// nobody fires).
    #[test]
    fn caught_ships_jump_clear() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let mut model = SystemModel::new(&g, g.start);
        let st = model.info.hub().unwrap().clone();
        let (ports, shape) = crate::station::layout(st.seed, st.size());
        let h = model.hub.unwrap();
        model.dock_mut(h).occupied = vec![None; ports.len()];
        model.dock_mut(h).ports = ports;
        model.dock_mut(h).shape = shape;
        let mut fleet = generate(&g);
        let held: Held = [None, None];
        fleet.run_timetable(0.0);
        fleet.system = model.index;
        let here: Vec<usize> = (0..fleet.npcs.len()).filter(|&i| fleet.npcs[i].leg.sys() == model.index).collect();
        for i in here {
            go_live(&mut fleet, i, &mut model, held, 0.0);
        }
        fleet.dev_raiders(&mut model, 0.0, false);
        fleet.dev_ambush(&model, crate::player::arrival_point(&model, 0.0).0, 0.0);
        let Some(k) = fleet.live.iter().position(|l| matches!(l.mode, Mode::Fleeing { .. })) else { panic!("nobody caught") };
        let id = fleet.npcs[fleet.live[k].idx].id;
        let warm = fleet.npcs[fleet.live[k].idx].warmup();
        let mut t = 0.0;
        let mut clear = false;
        while t < warm + 10.0 {
            t += 0.5;
            fleet.advance(&mut model, held, true, t);
            if let Some(l) = fleet.live_ship(id) {
                if matches!(l.mode, Mode::Arriving(_)) {
                    clear = true;
                    break;
                }
            }
        }
        assert!(clear, "it never jumped clear (its drive {warm} s)");
        assert!(t >= warm, "it jumped before its drive was warm");
    }

    /// Raiders off the station fall on a ship leaving it, once it is a
    /// safe way off.
    /// A raider jumping into the player's system comes out at the jump
    /// point like any ship, takes its fix (a bounty on it: the player told),
    /// and only then goes to its wait; one to watch the station flies in to
    /// it and lies in wait off it.
    #[test]
    fn raiders_come_through_the_jump_point() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let mut model = SystemModel::new(&g, g.start);
        let st = model.info.hub().unwrap().clone();
        let (ports, shape) = crate::station::layout(st.seed, st.size());
        let h = model.hub.unwrap();
        model.dock_mut(h).occupied = vec![None; ports.len()];
        model.dock_mut(h).ports = ports;
        model.dock_mut(h).shape = shape;
        let mut fleet = generate(&g);
        let held: Held = [None, None];
        fleet.run_timetable(0.0);
        fleet.system = model.index;
        fleet.player = (DVec3::new(1e13, 0.0, 0.0), DVec3::ZERO, 0.0);
        let r = (0..fleet.npcs.len()).find(|&i| fleet.npcs[i].raider && fleet.npcs[i].home != model.index).expect("a raider");
        let id = fleet.npcs[r].id;
        fleet.quarry = vec![id];
        let from = fleet.npcs[r].home;
        fleet.npcs[r].leg = Leg::Leaving { sys: from, to: model.index, jump_at: 10.0 };
        // (its wait to be off the station, whatever lurk() picks)
        let mut t = 0.0;
        let mut fixing = false;
        while t < 120.0 {
            t += 5.0;
            fleet.advance(&mut model, held, false, t);
            if let Some(l) = fleet.live.iter_mut().find(|l| l.idx == r) {
                if let Mode::Fixing { until, then: Then::Lurk { until: u } } = l.mode {
                    l.mode = Mode::Fixing { until, then: Then::Watch { until: u } };
                }
                fixing = matches!(l.mode, Mode::Fixing { .. });
                let (jp, _) = crate::player::arrival_point(&model, t);
                assert!((l.pos - jp).length() < crate::player::JUMP_SPREAD.1 + 50_000.0, "out at the jump point");
                break;
            }
        }
        assert!(fixing, "taking a fix");
        assert!(fleet.news.iter().any(|n| n.contains("BOUNTY")), "the bounty told");
        // (some days on, however far its station is): in, and lying in wait off the station
        while t < 4.0 * 86_400.0 {
            t += 60.0;
            fleet.advance(&mut model, held, false, t);
            if fleet.live.iter().any(|l| l.idx == r && matches!(l.mode, Mode::Watching { .. })) {
                break;
            }
        }
        let l = fleet.live.iter().find(|l| l.idx == r).expect("still here");
        assert!(matches!(l.mode, Mode::Watching { .. }), "watching: {:?}", l.mode);
    }

    #[test]
    fn watchers_fall_on_leavers() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let mut model = SystemModel::new(&g, g.start);
        let st = model.info.hub().unwrap().clone();
        let (ports, shape) = crate::station::layout(st.seed, st.size());
        let h = model.hub.unwrap();
        model.dock_mut(h).occupied = vec![None; ports.len()];
        model.dock_mut(h).ports = ports;
        model.dock_mut(h).shape = shape;
        let mut fleet = generate(&g);
        let held: Held = [None, None];
        fleet.run_timetable(0.0);
        fleet.system = model.index;
        // (the player far off)
        fleet.player = (DVec3::new(1e13, 0.0, 0.0), DVec3::ZERO, 0.0);
        let here: Vec<usize> = (0..fleet.npcs.len()).filter(|&i| fleet.npcs[i].leg.sys() == model.index).collect();
        for i in here {
            go_live(&mut fleet, i, &mut model, held, 0.0);
        }
        fleet.dev_raiders(&mut model, 0.0, true);
        assert!(fleet.live.iter().any(|l| matches!(l.mode, Mode::Watching { .. })));
        let mut t = 0.0;
        let mut hit = None;
        while t < 12.0 * 3600.0 && hit.is_none() {
            t += 5.0;
            fleet.advance(&mut model, held, false, t);
            hit = fleet.live.iter().find_map(|l| match l.mode {
                Mode::Raiding { prey, station: true, .. } => Some(prey),
                _ => None,
            });
        }
        let prey = hit.expect("no ship leaving was attacked");
        let l = fleet.live_ship(prey).expect("the prey flying");
        let sp = model.station_frame(h, t).0;
        assert!((l.pos - sp).length() > WATCH_SAFE * 0.9, "attacked too near the station: {:.0} km", (l.pos - sp).length() / 1000.0);
    }

    /// Cargo let go: the outgunned traffic likely lets it go (once a
    /// stage), warships never; the raiders after a ship that let it all go
    /// break off for the cargo; those come for the player unprovoked break
    /// off when it lets its cargo go, those it provoked don't.
    #[test]
    fn letting_the_cargo_go() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let mut model = SystemModel::new(&g, g.start);
        let st = model.info.hub().unwrap().clone();
        let (ports, shape) = crate::station::layout(st.seed, st.size());
        let h = model.hub.unwrap();
        model.dock_mut(h).occupied = vec![None; ports.len()];
        model.dock_mut(h).ports = ports;
        model.dock_mut(h).shape = shape;
        let mut fleet = generate(&g);
        let held: Held = [None, None];
        fleet.run_timetable(0.0);
        fleet.system = model.index;
        fleet.player = (DVec3::new(1e13, 0.0, 0.0), DVec3::ZERO, 0.0);
        // outgunned, laden: mostly let it go; not again at the same stage
        let traders: Vec<u32> = fleet.npcs.iter().filter(|n| !n.is_warship() && !n.raider).take(40).map(|n| n.id).collect();
        for &id in &traders {
            fleet.npc_mut(id).unwrap().cargo[0] = 10;
            fleet.weigh_up(id, 1000.0, 0);
        }
        let gave = fleet.jettisons.len();
        assert!(gave >= 30, "only {gave} of 40 let their cargo go");
        fleet.jettisons.clear();
        for &id in &traders {
            fleet.weigh_up(id, 1000.0, 0);
        }
        assert!(fleet.jettisons.is_empty(), "weighed up twice at one stage");
        let warship = fleet.npcs.iter().find(|n| n.is_warship()).unwrap().id;
        fleet.npc_mut(warship).unwrap().cargo[0] = 10;
        fleet.weigh_up(warship, 1000.0, 0);
        assert!(fleet.jettisons.is_empty(), "a warship let its cargo go");
        // a raid: the prey lets its cargo go, the raiders go for it
        let here: Vec<usize> = (0..fleet.npcs.len()).filter(|&i| fleet.npcs[i].leg.sys() == model.index).collect();
        for i in here {
            go_live(&mut fleet, i, &mut model, held, 0.0);
        }
        fleet.dev_raiders(&mut model, 0.0, true);
        let mut t = 0.0;
        let mut hit = None;
        while t < 12.0 * 3600.0 && hit.is_none() {
            t += 5.0;
            fleet.advance(&mut model, held, false, t);
            hit = fleet.live.iter().find_map(|l| match l.mode {
                Mode::Raiding { prey, .. } => Some(prey),
                _ => None,
            });
        }
        let prey = hit.expect("no raid");
        let names = fleet.gave_up(prey, t);
        assert!(!names.is_empty());
        assert!(!fleet.live.iter().any(|l| matches!(l.mode, Mode::Raiding { prey: p, .. } if p == prey)), "still after it");
        assert!(fleet.live.iter().any(|l| matches!(l.mode, Mode::Salvaging { done: false, .. })), "none after the cargo");
        assert!(fleet.take_given_up(prey) && !fleet.take_given_up(prey));
        // raiders come for the player: one provoked fights on
        let raiders: Vec<u32> = fleet.live.iter().filter(|l| fleet.npcs[l.idx].raider).map(|l| fleet.npcs[l.idx].id).take(2).collect();
        assert_eq!(raiders.len(), 2);
        for &r in &raiders {
            fleet.npc_mut(r).unwrap().alert_until = t + ALERT_SECS;
            fleet.raiding_player.push(r);
            let k = fleet.live.iter().position(|l| fleet.npcs[l.idx].id == r).unwrap();
            fleet.live[k].mode = Mode::Hunting;
        }
        fleet.provoked(raiders[1]);
        let off = fleet.player_gave_up(t, Some(model.station_frame(h, t).0));
        assert_eq!(off.len(), 1);
        assert!(fleet.npc(raiders[0]).unwrap().alert_until <= t);
        assert!(matches!(fleet.live_ship(raiders[0]).unwrap().mode, Mode::Salvaging { .. }));
        assert!(fleet.npc(raiders[1]).unwrap().alert_until > t, "the provoked one broke off");
    }

    /// Miners: in systems with a station and rocks, flying for a mining
    /// corporation (or for themselves); in the starting system, one gets
    /// out to a rock and works it, and one comes home with ore.
    #[test]
    fn miners_mine() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let fleet = generate(&g);
        let miners: Vec<&Npc> = fleet.npcs.iter().filter(|n| n.miner).collect();
        assert!(miners.len() > 20, "{} miners", miners.len());
        assert!(miners.iter().all(|n| matches!(n.faction, None | Some(0) | Some(1))));
        // live, in the starting system
        let mut model = SystemModel::new(&g, g.start);
        if pick_rock(&model, 0.0, &mut Rng::new(1)).is_none() {
            return;
        }
        let st = model.info.hub().unwrap().clone();
        let (ports, shape) = crate::station::layout(st.seed, st.size());
        let h = model.hub.unwrap();
        model.dock_mut(h).occupied = vec![None; ports.len()];
        model.dock_mut(h).ports = ports;
        model.dock_mut(h).shape = shape;
        let mut fleet = generate(&g);
        let held: Held = [None, None];
        fleet.run_timetable(0.0);
        fleet.system = model.index;
        let here: Vec<usize> = (0..fleet.npcs.len()).filter(|&i| fleet.npcs[i].leg.sys() == model.index).collect();
        for i in here {
            go_live(&mut fleet, i, &mut model, held, 0.0);
        }
        let (mut mined, mut laden) = (false, false);
        let mut t = 0.0;
        // (however far its rocks lie: days, in some systems)
        while t < 6.0 * 86_400.0 && !(mined && laden) {
            t += 30.0;
            fleet.advance(&mut model, held, false, t);
            for l in &fleet.live {
                let n = &fleet.npcs[l.idx];
                mined |= n.miner && matches!(l.mode, Mode::Mining { .. });
                laden |= n.miner && matches!(l.mode, Mode::Arriving(_)) && n.cargo.iter().sum::<u32>() > 0;
            }
        }
        let here = fleet.npcs.iter().filter(|n| n.miner && n.leg.sys() == model.index).count();
        assert!(mined, "no miner got to work ({here} miners here)");
        assert!(laden, "no miner came home with ore");
    }

    #[test]
    fn traffic_flows() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let mut model = SystemModel::new(&g, g.start);
        let st = model.info.hub().unwrap().clone();
        let (ports, shape) = crate::station::layout(st.seed, st.size());
        let h = model.hub.unwrap();
        model.dock_mut(h).occupied = vec![None; ports.len()];
        model.dock_mut(h).ports = ports;
        model.dock_mut(h).shape = shape;
        let mut fleet = generate(&g);
        let held: Held = [Some(0), None];
        fleet.run_timetable(0.0);
        fleet.system = model.index;
        let here: Vec<usize> = (0..fleet.npcs.len()).filter(|&i| fleet.npcs[i].leg.sys() == model.index).collect();
        for i in here {
            go_live(&mut fleet, i, &mut model, held, 0.0);
        }
        let (mut left, mut docked, mut arrived) = (0, 0, 0);
        let was_docked = |f: &Fleet| -> Vec<u32> {
            f.live.iter().filter(|l| matches!(l.mode, Mode::Docked { .. })).map(|l| f.npcs[l.idx].id).collect()
        };
        let mut before = was_docked(&fleet);
        let mut seen: std::collections::HashSet<u32> = fleet.live.iter().map(|l| fleet.npcs[l.idx].id).collect();
        let mut t = 0.0;
        while t < 8.0 * 3600.0 {
            t += 10.0;
            left += fleet.advance(&mut model, held, true, t).len();
            let now = was_docked(&fleet);
            docked += now.iter().filter(|id| !before.contains(id)).count();
            before = now;
            for l in &fleet.live {
                if seen.insert(fleet.npcs[l.idx].id) {
                    arrived += 1;
                }
            }
            // one ship per port, and never the player's
            let mut ports: Vec<usize> = fleet
                .live
                .iter()
                .filter_map(|l| match l.mode {
                    Mode::Docked { port, .. } | Mode::Undocking { port, .. } => Some(port),
                    Mode::Docking(d) => Some(d.port),
                    _ => None,
                })
                .collect();
            assert!(!ports.contains(&0), "t={t}: an NPC took the player's port");
            ports.sort();
            let n = ports.len();
            ports.dedup();
            assert_eq!(n, ports.len(), "t={t}: two ships on one port");
        }
        for l in &fleet.live {
            eprintln!("  {} {:?} d={:.0}", fleet.npcs[l.idx].name, format!("{:?}", l.mode).chars().take(40).collect::<String>(), (l.pos - model.station_frame(hub(&model), t).0).length());
        }
        let waiting = fleet.live.iter().filter(|l| matches!(l.mode, Mode::Waiting)).count();
        eprintln!("8 h: {left} left, {arrived} jumped in, {docked} docked, {waiting} waiting, {} here", fleet.live.len());
        assert!(left >= 2 && arrived >= 2 && docked >= 2);
    }

    #[test]
    #[ignore]
    fn dump_arrivals() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let f = generate(&g);
        let mut v: Vec<f64> = f.ports.iter().filter(|p| p.has_station).map(|p| come_secs(p.arrival, 10.0) / 3600.0).collect();
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = v.len();
        println!("systems {n} hours at 1 g: min {:.1} median {:.1} p90 {:.1} max {:.1}", v[0], v[n / 2], v[n * 9 / 10], v[n - 1]);
        let near: Vec<usize> = f.ports.iter().map(|p| p.near.len()).collect();
        println!("near avg {}", near.iter().sum::<usize>() as f64 / near.len() as f64);
    }
}

/// Every ship of the traffic coming into sensor range says so in the
/// messages: its name, and what it is. (Those already in range on
/// arriving in a system, or at the start, are taken as seen; one docked
/// is only seen once it leaves its port; one must go a little past the
/// range again before it can come in anew.)
pub fn contacts(model: Res<SystemModel>, fleet: Res<Fleet>, ship: Res<Ship>, mut clock: ResMut<SimClock>, mut msg: ResMut<crate::player::Message>, mut seen: Local<(usize, bool, std::collections::HashSet<u32>, std::collections::HashSet<u32>)>) {
    let fresh = seen.0 != model.index || !seen.1;
    if fresh {
        seen.0 = model.index;
        seen.1 = true;
        seen.2.clear();
        seen.3.clear();
    }
    // (a ship gone from the system forgotten: back, it is told again)
    let here: std::collections::HashSet<u32> = fleet.live_states().map(|s| s.0).collect();
    seen.2.retain(|id| here.contains(id));
    // (a jump-in told once a fix: forgotten once its fix is taken)
    seen.3.retain(|&id| fleet.just_jumped_in(id));
    for (id, p, _, _, docked) in fleet.live_states() {
        let d = (p - ship.pos).length();
        if d > SENSOR_RANGE * 1.05 {
            seen.2.remove(&id);
            continue;
        }
        if docked || d > SENSOR_RANGE || fresh {
            if fresh {
                seen.2.insert(id);
                if fleet.just_jumped_in(id) {
                    seen.3.insert(id);
                }
            }
            continue;
        }
        let Some(n) = fleet.npc(id) else { continue };
        let c = &CLASSES[n.class];
        let owner = n.faction.map_or("independent".to_string(), |f| crate::factions::FACTIONS[f as usize].name.to_string());
        // (one just out of a jump, by the player waiting at the jump
        // point: time back to x1, so it isn't missed; whether it was seen
        // here before or not)
        if fleet.just_jumped_in(id) {
            seen.2.insert(id);
            if seen.3.insert(id) {
                clock.wanted = 0;
                let yours = if fleet.quarry.contains(&id) { " YOUR BOUNTY" } else { "" };
                msg.show(format!("JUMP-IN{yours}: {} ({}, {}, {}) has come out of a jump, {} off.", n.name, c.name, c.kind, owner, crate::hud::fmt_dist(d)));
            }
        } else if seen.2.insert(id) {
            msg.show(format!("In range: {} ({}, {}, {}), {}.", n.name, c.name, c.kind, owner, crate::hud::fmt_dist(d)));
        }
    }
}

#[cfg(test)]
mod arrivals_probe {
    use super::*;
    #[test]
    #[ignore]
    fn probe() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let mut fleet = generate(&g);
        let n = fleet.npcs.len();
        let mut count = vec![0usize; g.systems.len()];
        let mut was: Vec<Leg> = fleet.npcs.iter().map(|n| n.leg).collect();
        let mut t = 0.0;
        while t < 3.0 * 86_400.0 {
            t += 600.0;
            fleet.run_timetable(t);
            for i in 0..n {
                if let Leg::Approaching { sys, .. } = fleet.npcs[i].leg {
                    if !matches!(was[i], Leg::Approaching { .. }) { count[sys] += 1; }
                }
                was[i] = fleet.npcs[i].leg;
            }
        }
        let with: Vec<usize> = (0..g.systems.len()).filter(|&s| fleet.ports[s].has_station).collect();
        let mut c: Vec<usize> = with.iter().map(|&s| count[s]).collect();
        c.sort();
        println!("ships {n}, stations {}, arrivals in 3 days: min {} median {} max {}; start {} = {}", with.len(), c[0], c[c.len()/2], c[c.len()-1], g.start, count[g.start]);
        let ph = g.systems.iter().position(|s| s.name == "Phekabar").unwrap();
        println!("Phekabar {} station {}", count[ph], fleet.ports[ph].has_station);
    }
}
