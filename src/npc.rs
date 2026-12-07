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
//! Ships away from the player are kept as a timetable (`Leg`): docked until,
//! leaving (to jump at), approaching (to dock at). Ships in the player's
//! system fly for real (`Live`), with the same autopilot and docking
//! computer as the player's ship, and show their models, containers and
//! all. Jumping in or out of a system turns one into the other.

use crate::autopilot::{self, Autopilot};
use crate::docking::{self, Docking};
use crate::galaxy::{self, Economy, Galaxy, JUMP_RANGE};
use crate::market;
use crate::player::{Ship, ShipCamera, SimClock};
use crate::rng::Rng;
use crate::ship_model::{self, Drives};
use crate::ships::{CLASSES, Perf};
use crate::world::{BodyKind, SystemEntity, SystemModel};
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;

/// how long a ship stays docked, s
const STAY_MIN: f64 = 3.0 * 60.0;
const STAY_MAX: f64 = 10.0 * 60.0;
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
    /// its main engine, laden as it is, m/s^2
    fn accel(&self) -> f64 {
        CLASSES[self.class].perf(self.cargo.iter().sum()).main
    }
}
/// waiting for a port, the timetable looks again after this long, s
const RETRY: f64 = 10.0 * 60.0;
/// backing out of a port, s
const UNDOCK_SECS: f64 = 25.0;

/// Where a ship is in its timetable.
#[derive(Clone, Copy, Debug)]
pub enum Leg {
    /// docked at `sys`'s station until `until`
    Docked { sys: usize, until: f64 },
    /// leaving `sys` for `to`, jumping at `jump_at`
    Leaving { sys: usize, to: usize, jump_at: f64 },
    /// arrived in `sys`, docking at `dock_at`
    Approaching { sys: usize, dock_at: f64 },
    /// destroyed: gone for good
    Lost,
}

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
    pub next_fire: f64,
    rng: Rng,
}

/// What a ship carries to fight with, in its external slots: missile
/// bays (and the missiles in them, by mark) and point defence turrets.
#[derive(Clone, Debug, Default)]
pub struct Arms {
    pub bays: u8,
    /// its point defence turrets' marks
    pub turrets: Vec<u8>,
    pub missiles: Vec<u8>,
}

impl Arms {
    /// Some ships are armed: about two in five carry missile bays, about
    /// half point defence, as many as their external slots hold. From a
    /// generator of its own (by the ship's id), so the traffic is as it was.
    fn for_ship(id: u32, class: usize) -> Arms {
        let mut rng = Rng::new((id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA2_35);
        let slots = CLASSES[class].external_slots() as i64;
        let mut a = Arms::default();
        if CLASSES[class].spec().role == crate::ships::Role::Military {
            // a warship: always armed, half its ports bays, the rest
            // turrets, better ones; its racks full of better missiles
            a.bays = (slots / 2).max(1) as u8;
            for _ in 0..(slots - a.bays as i64).max(0) {
                a.turrets.push(if rng.f64() < 0.5 { 2 } else { 3 });
            }
            for _ in 0..a.bays as usize * crate::weapons::SLOTS {
                a.missiles.push(if rng.f64() < 0.5 { 1 } else { 2 });
            }
            return a;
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
        for _ in 0..a.bays as usize * crate::weapons::SLOTS {
            let r = rng.f64();
            a.missiles.push(if r < 0.6 { 0 } else if r < 0.9 { 1 } else { 2 });
        }
        a
    }

    /// how its model shows them, on a ship of class `class` (with its
    /// class's engines)
    pub fn marks(&self, class: usize) -> ship_model::Marks {
        let mut loaded = [[0u8; 6]; 6];
        for (k, &m) in self.missiles.iter().enumerate().take(36) {
            loaded[k / 6][k % 6] = m + 1;
        }
        let mut pds_mk = [1u8; 6];
        for (k, &m) in self.turrets.iter().enumerate().take(6) {
            pds_mk[k] = m.clamp(1, 3);
        }
        ship_model::Marks { engines: CLASSES[class].spec().stock_engines, bays: self.bays, pds: self.turrets.len() as u8, loaded, pds_mk, ..ship_model::Marks::STANDARD }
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
}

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
}

/// a system's market and size, for planning routes
struct Port {
    economy: Economy,
    seed: u64,
    /// docking ports the timetable assumes
    ports: usize,
    near: Vec<usize>,
    /// how far from the station ships jump in, m
    arrival: f64,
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
    /// goods the ships flying in the player's system have unloaded at its
    /// station (positive) or loaded there (negative), not yet put to the
    /// station's stock
    pub traded: [i64; market::N_GOODS],
}

impl Leg {
    /// the system the ship is in
    fn sys(&self) -> usize {
        match *self {
            Leg::Docked { sys, .. } | Leg::Leaving { sys, .. } | Leg::Approaching { sys, .. } => sys,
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
    for &to in &ports[sys].near {
        let there = market::prices(ports[to].economy, ports[to].seed);
        for g in 0..market::N_GOODS {
            best.push((market::sell_price(there[g]) - here[g], to, g));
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
        let size = info.station.size();
        ports.push(Port {
            economy: info.station.economy,
            seed: info.station.seed,
            ports: 1 + (size * 5.0).round() as usize,
            near: galaxy::neighbours(&galaxy.systems, i, JUMP_RANGE).into_iter().map(|n| n.0).collect(),
            arrival: info.planets[info.station.planet].radius * ARRIVAL_RADII,
        });
        let count = 2 + (size * 12.0).round() as usize;
        for _ in 0..count {
            // bigger worlds see bigger ships; now and then a warship
            let hi = (2.0 + size * (cargo_classes.len() - 2) as f32).round() as i64;
            let mut class = cargo_classes[rng.int((hi - 5).max(0), hi.min(cargo_classes.len() as i64 - 1)) as usize];
            let warship = !navy.is_empty() && rng.f64() < 0.12;
            if warship {
                class = navy[rng.int(0, navy.len() as i64 - 1) as usize];
            }
            let id = npcs.len() as u32;
            let prefix = if warship { "CNS" } else { rng.pick(&["MV", "SS", "CV", "MS"]) };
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
                next_fire: 0.0,
                rng: Rng::new(rng.next_u64()),
            });
        }
    }
    // spread them out: some have already left, some are on their way in
    for npc in npcs.iter_mut() {
        let sys = npc.leg.sys();
        let r = npc.rng.f64();
        if r < 0.3 {
            if let Some(to) = plan(npc, sys, &ports) {
                let jump_at = npc.rng.range(0.0, LEAVE_TIME);
                npc.leg = Leg::Leaving { sys, to, jump_at };
            }
        } else if r < 0.6 {
            // on its way in, with a load from a neighbour
            if let Some(&from) = ports[sys].near.first() {
                plan(npc, from, &ports);
            }
            let come = ports[sys].come_secs(npc);
            npc.leg = Leg::Approaching { sys, dock_at: npc.rng.range(0.0, come) };
        }
    }
    Fleet { npcs, live: Vec::new(), ports, system: usize::MAX, run_to: 0.0, traded: [0; market::N_GOODS] }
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
        for npc in npcs.iter_mut() {
            for _ in 0..8 {
                if npc.leg.sys() == *system {
                    break;
                }
                match npc.leg {
                    Leg::Docked { sys, until } if t >= until => match plan(npc, sys, ports) {
                        Some(to) => {
                            docked[sys] -= 1;
                            let jump_at = until + LEAVE_TIME * npc.rng.range(0.7, 1.3);
                            npc.leg = Leg::Leaving { sys, to, jump_at };
                        }
                        None => npc.leg = Leg::Docked { sys, until: until + STAY_MAX },
                    },
                    Leg::Leaving { to, jump_at, .. } if t >= jump_at => {
                        let dock_at = jump_at + ports[to].come_secs(npc) * npc.rng.range(0.9, 1.1);
                        npc.leg = Leg::Approaching { sys: to, dock_at };
                    }
                    Leg::Approaching { sys, dock_at } if t >= dock_at => {
                        if docked[sys] < ports[sys].ports {
                            docked[sys] += 1;
                            let stay = npc.rng.range(STAY_MIN, STAY_MAX);
                            npc.cargo = [0; market::N_GOODS];
                            npc.leg = Leg::Docked { sys, until: dock_at + stay };
                        } else {
                            // all ports taken: wait for one
                            npc.leg = Leg::Approaching { sys, dock_at: dock_at + RETRY };
                        }
                    }
                    _ => break,
                }
            }
        }
    }

    /// The ships flying in the player's system go back to the timetable
    /// (the player is leaving it); their entities go with the system's.
    pub fn leave_system(&mut self, model: &SystemModel, t: f64) {
        let sys = self.system;
        let sp = model.station_frame(t).0;
        for l in std::mem::take(&mut self.live) {
            let npc = &mut self.npcs[l.idx];
            npc.leg = match l.mode {
                Mode::Docked { until, .. } => Leg::Docked { sys, until },
                Mode::Undocking { .. } | Mode::Departing { .. } => Leg::Leaving { sys, to: l.to, jump_at: t + LEAVE_TIME * 0.3 },
                // the rest of its way in, from where it is
                _ => Leg::Approaching { sys, dock_at: t + come_secs((l.pos - sp).length(), npc.accel()) },
            };
        }
        self.system = usize::MAX;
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
    (root, shown)
}

/// The ports the player holds: docked at, and docking at.
pub type Held = [Option<usize>; 2];

pub fn held(ship: &Ship) -> Held {
    [if ship.docked { ship.port } else { None }, ship.docking.map(|d| d.port)]
}

/// a port nobody holds, NPC or player; the nearest to `near`
fn free_port(model: &SystemModel, held: Held, near: DVec3, t: f64) -> Option<usize> {
    (0..model.ports.len())
        .filter(|&i| model.occupied.get(i).is_some_and(|o| o.is_none()))
        .filter(|&i| !held.contains(&Some(i)))
        .min_by(|&a, &b| {
            let d = |i: usize| {
                let (face, dir) = model.port_frame(i, t);
                (face + dir * 50.0 - near).length()
            };
            d(a).partial_cmp(&d(b)).unwrap()
        })
}

/// Bring ship `i` of the fleet to life in the player's system, where its
/// timetable has it.
#[allow(clippy::too_many_arguments)]
fn go_live(fleet: &mut Fleet, i: usize, model: &mut SystemModel, held: Held, t: f64) {
    let (sp, sv, _) = model.station_frame(t);
    let planet = model.bodies[model.station].orbit.unwrap().parent;
    let (pp, pv) = model.state(planet, t);
    let pr = model.bodies[planet].radius;
    let npc = &mut fleet.npcs[i];
    let mut rng = Rng::new(npc.rng.next_u64());
    let nose = CLASSES[npc.class].nose;
    // ships come in from where the jump drops them, some 30 planet radii out
    let dir = random_dir(&mut rng);
    let arrival_dist = pr * ARRIVAL_RADII;
    let accel = npc.accel();
    let (pos, vel, rot, mode, to) = match npc.leg {
        // (never in a system)
        Leg::Lost => return,
        Leg::Docked { until, .. } => match free_port(model, held, sp, t) {
            Some(port) => {
                let (p, v, q) = model.docked_pose(port, t, nose);
                model.occupied[port] = Some(npc.id);
                let stay = (until - t).max(60.0);
                // the timetable unloaded it on arrival; loading still to do
                let mode = Mode::Docked { port, unload_at: -1.0, load_at: t + stay * 0.4, until: t + stay };
                (p, v, q, mode, model.index)
            }
            None => {
                let p = sp + random_dir(&mut rng) * (model.shape.radius as f64 + 1_500.0);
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
        Leg::Approaching { dock_at, .. } => {
            // as far out as the time it has left would put it (no further
            // than the arrival point)
            let d = come_dist(dock_at - t, accel).clamp(5_000.0, arrival_dist);
            let p = sp + dir * d;
            let rot = DQuat::from_rotation_arc(DVec3::NEG_Z, (sp - p).normalize());
            (p, pv, rot, Mode::Arriving(Autopilot::new(model.station)), model.index)
        }
    };
    // its model comes with `spawn_models`
    fleet.live.push(Live { idx: i, pos, vel, rot, mode, thrust: 0.0, rcs: DVec3::ZERO, spin: DVec3::ZERO, torque: DVec3::ZERO, to, entity: Entity::PLACEHOLDER, shown: 0, evade: None, face: None });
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
    let mut here: Vec<usize> = (0..fleet.npcs.len()).filter(|&i| fleet.npcs[i].leg.sys() == model.index).collect();
    here.sort_by_key(|&i| !matches!(fleet.npcs[i].leg, Leg::Docked { .. }));
    for i in here {
        go_live(fleet, i, model, held(ship), t);
    }
    spawn_models(fleet, ship.pos, commands, meshes, materials, images);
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
        let shown = CLASSES[npc.class].containers_loaded(npc.cargo.iter().sum());
        if shown != l.shown {
            l.shown = shown;
            commands.entity(l.entity).despawn_related::<Children>();
            ship_model::build_ship(commands, l.entity, meshes, materials, images, npc.class, shown, npc.arms.marks(npc.class));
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
) {
    let mut fleet = generate(&galaxy);
    enter_system(&mut fleet, &mut model, &ship, clock.t, &mut commands, &mut meshes, &mut materials, &mut images);
    commands.insert_resource(fleet);
}

/// the longest step, s: short near the station, where the docking computer
/// works to the metre
fn step_for(mode: &Mode) -> f64 {
    match mode {
        Mode::Docked { .. } => 30.0,
        Mode::Docking(_) | Mode::Undocking { .. } | Mode::Waiting => 0.1,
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
fn fly(l: &mut Live, npc: &mut Npc, model: &mut SystemModel, held: Held, ports: &[Port], traded: &mut [i64; market::N_GOODS], watched: bool, t0: f64, t1: f64) -> bool {
    let class = &CLASSES[npc.class];
    let station = model.station;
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
                    let (p, v, q) = model.docked_pose(d.port, t, class.nose);
                    (l.pos, l.vel, l.rot) = (p, v, q);
                    l.spin = DVec3::ZERO;
                    let stay = npc.rng.range(STAY_MIN, STAY_MAX);
                    l.mode = Mode::Docked { port: d.port, unload_at: t + stay * 0.3, load_at: t + stay * 0.7, until: t + stay };
                    continue;
                }
                Mode::Undocking { port, .. } => {
                    // backed out clear of the port
                    let (face, dir) = model.port_frame(port, t);
                    let (_, sv, _) = model.station_frame(t);
                    l.pos = face + dir * (class.nose + 60.0);
                    l.vel = sv + dir * 3.0;
                    l.spin = DVec3::ZERO;
                    model.occupied[port] = None;
                    l.mode = Mode::Departing { to: l.to, out: dir };
                    continue;
                }
                Mode::Arriving(_) if (l.pos - model.station_frame(t).0).length() < 20_000.0 => {
                    // arrived: holding beside the station (what the
                    // autopilot hands over to, after settling)
                    l.vel = model.station_frame(t).1;
                    l.mode = Mode::Waiting;
                    continue;
                }
                Mode::Waiting => {
                    // holding beside the station until a port frees up
                    let (sp0, _, _) = model.station_frame(t);
                    let (sp1, sv1, _) = model.station_frame(t1);
                    l.pos += sp1 - sp0;
                    l.vel = sv1;
                    l.spin = DVec3::ZERO;
                    t = t1;
                    if let Some(port) = free_port(model, held, l.pos, t) {
                        model.occupied[port] = Some(npc.id);
                        l.mode = Mode::Docking(Docking::new(port));
                    }
                    continue;
                }
                _ => {}
            }
        }
        // a missile coming: docking is off (it holds, and tries again)
        if let (true, Mode::Docking(d)) = (l.evade.is_some() || l.face.is_some(), l.mode) {
            model.occupied[d.port] = None;
            l.mode = Mode::Waiting;
        }
        let dodging = (l.evade.is_some() || l.face.is_some()) && matches!(l.mode, Mode::Arriving(_) | Mode::Departing { .. } | Mode::Waiting);
        let h = if dodging {
            // dodging a missile: short steps
            0.1
        } else if !watched && matches!(l.mode, Mode::Arriving(_) | Mode::Departing { .. }) {
            // unwatched, out in open space: steps in which it moves a
            // twentieth of its distance from the station (within a second
            // and five minutes), shrinking as it closes in; at x10000
            // dozens of ships can be flying in
            let (sp, sv) = model.state(station, t);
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
        let p = class.perf(npc.cargo.iter().sum());
        let mut a = model.gravity(l.pos, tp);
        match l.mode {
            Mode::Docked { port, unload_at, load_at, until } => {
                let (p, v, q) = model.docked_pose(port, t, class.nose);
                (l.pos, l.vel, l.rot) = (p, v, q);
                l.spin = DVec3::ZERO;
                if unload_at >= 0.0 && t >= unload_at {
                    for g in 0..market::N_GOODS {
                        traded[g] += npc.cargo[g] as i64;
                    }
                    npc.cargo = [0; market::N_GOODS];
                    l.mode = Mode::Docked { port, unload_at: -1.0, load_at, until };
                } else if load_at >= 0.0 && t >= load_at {
                    // load for the next run
                    l.to = plan(npc, model.index, ports).unwrap_or(model.index);
                    for g in 0..market::N_GOODS {
                        traded[g] -= npc.cargo[g] as i64;
                    }
                    l.mode = Mode::Docked { port, unload_at: -1.0, load_at: -1.0, until };
                } else if t >= until {
                    let (_, dir) = model.port_frame(port, t);
                    l.vel = v + dir * 2.0;
                    l.mode = Mode::Undocking { port, until: t + UNDOCK_SECS };
                }
                continue;
            }
            Mode::Undocking { port, until } => {
                // backing out down the corridor, then free of the port
                let (_, sv, _) = model.station_frame(tp);
                let (_, dir) = model.port_frame(port, tp);
                let want = sv + dir * 3.0;
                turn(l, l.rot * DVec3::NEG_Z, p, h);
                let push = ((want - l.vel) / 2.0).clamp_length_max(p.rcs);
                a += push;
                l.rcs = l.rot.inverse() * push / p.rcs;
                if t >= until {
                    model.occupied[port] = None;
                    l.mode = Mode::Departing { to: l.to, out: dir };
                }
            }
            Mode::Departing { to, out } => {
                let (sp, _, _) = model.station_frame(tp);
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
                if clear {
                    let dock_at = t + ports[to].come_secs(npc) * npc.rng.range(0.9, 1.1);
                    npc.leg = Leg::Approaching { sys: to, dock_at };
                    return true;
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
                    l.mode = Mode::Waiting;
                }
            }
            Mode::Waiting => {
                // hold station, and take the first port to free up
                let (_, sv, _) = model.station_frame(tp);
                turn(l, l.rot * DVec3::NEG_Z, p, h);
                let push = ((sv - l.vel) / 2.0).clamp_length_max(p.rcs);
                a += push;
                l.rcs = l.rot.inverse() * push / p.rcs;
                if let Some(port) = free_port(model, held, l.pos, t) {
                    model.occupied[port] = Some(npc.id);
                    l.mode = Mode::Docking(Docking::new(port));
                }
            }
            Mode::Docking(mut d) => {
                let fwd = l.rot * DVec3::NEG_Z;
                let cmd = docking::command(model, &d, l.pos, l.vel, fwd, tp, class.nose, p.rcs);
                turn(l, cmd.aim, p, h);
                a += cmd.accel;
                l.rcs = l.rot.inverse() * cmd.accel / p.rcs;
                d.phase = cmd.phase;
                l.mode = Mode::Docking(d);
                if cmd.latched {
                    let stay = npc.rng.range(STAY_MIN, STAY_MAX);
                    l.mode = Mode::Docked { port: d.port, unload_at: t + stay * 0.3, load_at: t + stay * 0.7, until: t + stay };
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
        l.vel += a * h;
        l.pos += l.vel * h;
    }
    // the timetable follows what it does
    let sys = model.index;
    npc.leg = match l.mode {
        Mode::Docked { until, .. } => Leg::Docked { sys, until },
        Mode::Undocking { .. } | Mode::Departing { .. } => Leg::Leaving { sys, to: l.to, jump_at: t1 + LEAVE_TIME * 0.3 },
        _ => Leg::Approaching { sys, dock_at: t1 + come_secs((l.pos - model.station_frame(t1).0).length(), npc.accel()) },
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
            if self.npcs[i].leg.sys() == model.index && !self.live.iter().any(|l| l.idx == i) {
                // just jumped in
                if let Leg::Approaching { .. } = self.npcs[i].leg {
                    let come = self.ports[model.index].come_secs(&self.npcs[i]);
                    self.npcs[i].leg = Leg::Approaching { sys: model.index, dock_at: t_end + come };
                }
                go_live(self, i, model, held, t_end);
            }
        }
        let t0 = self.run_to;
        self.run_to = t_end;
        if t_end <= t0 {
            return gone;
        }
        let Fleet { npcs, live, ports, traded, .. } = self;
        let mut k = 0;
        while k < live.len() {
            let l = &mut live[k];
            if fly(l, &mut npcs[l.idx], model, held, ports, traded, watched, t0, t_end) {
                gone.push(live.remove(k).entity);
            } else {
                k += 1;
            }
        }
        gone
    }
}

/// sensor range for ships: they can be targeted, and are labelled, within
/// this distance, m
pub const SENSOR_RANGE: f64 = 100_000.0;

impl Fleet {
    fn live_ship(&self, id: u32) -> Option<&Live> {
        self.live.iter().find(|l| self.npcs[l.idx].id == id)
    }

    /// Where a ship flying in the player's system is: position, velocity,
    /// attitude.
    pub fn state(&self, id: u32) -> Option<(DVec3, DVec3, DQuat)> {
        self.live_ship(id).map(|l| (l.pos, l.vel, l.rot))
    }

    /// the ships in the player's system: id and position
    pub fn positions(&self) -> impl Iterator<Item = (u32, DVec3)> + '_ {
        self.live.iter().map(|l| (self.npcs[l.idx].id, l.pos))
    }

    pub fn npc(&self, id: u32) -> Option<&Npc> {
        self.npcs.get(id as usize).filter(|n| n.id == id)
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
            Mode::Waiting => ("holding: no free docking port".into(), None),
            Mode::Docking(d) => (format!("docking at port {}: {}", d.port + 1, d.status()), None),
        })
    }

    /// Take `share` (0..1) off ship `id`'s hull: what is left, or None if
    /// it is not flying here.
    pub fn damage(&mut self, id: u32, share: f32) -> Option<f32> {
        self.live_ship(id)?;
        let n = self.npcs.get_mut(id as usize)?;
        n.hull = (n.hull - share).max(0.0);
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

    /// Ship `id` is destroyed: it leaves the traffic for good (its docking
    /// port freed). Its model, if it has one, and what it was: where, how
    /// fast, its attitude, its class and the tonnes aboard.
    pub fn destroy(&mut self, id: u32, model: &mut SystemModel) -> Option<(Entity, DVec3, DVec3, DQuat, usize, [u32; market::N_GOODS])> {
        let k = self.live.iter().position(|l| self.npcs[l.idx].id == id)?;
        let l = self.live.remove(k);
        for o in model.occupied.iter_mut() {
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

    /// for testing: ship `id` holds `dist` m off the station, out of its
    /// port
    pub fn dev_hold_off(&mut self, id: u32, model: &mut SystemModel, t: f64, dist: f64) {
        let (sp, sv, _) = model.station_frame(t);
        for o in model.occupied.iter_mut() {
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
        let (sp, sv, _) = model.station_frame(t);
        let mut k = 0.0;
        for l in self.live.iter_mut() {
            if let Mode::Arriving(_) = l.mode {
                k += 1.0;
                let dir = DVec3::new((k * 2.1f64).cos(), 0.2, (k * 2.1f64).sin()).normalize();
                l.pos = sp + dir * (model.shape.radius as f64 + 600.0 + 150.0 * k);
                l.vel = sv;
                l.rot = DQuat::from_rotation_arc(DVec3::NEG_Z, -dir);
                l.mode = Mode::Waiting;
            }
        }
    }
}

/// Run the fleet up to the game time; models come and go with the ships.
#[allow(clippy::too_many_arguments)]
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
    let watched = (model.station_frame(clock.t).0 - ship.pos).length() < WATCH_RANGE;
    for e in fleet.advance(&mut model, held(&ship), watched, clock.t) {
        if e != Entity::PLACEHOLDER {
            commands.entity(e).despawn();
        }
    }
    // what they unloaded and loaded goes in and out of the station's stock
    let traded = std::mem::take(&mut fleet.traded);
    if traded != [0; market::N_GOODS] {
        stocks.change(model.index, crate::market::usual_stock_at(&model), clock.t, traded);
    }
    spawn_models(&mut fleet, ship.pos, &mut commands, &mut meshes, &mut materials, &mut images);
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
        let p = cam.world_to_viewport(cam_gt, rel.as_vec3());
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

    /// The timetable's flight in from the arrival point matches the real
    /// one (flown with the autopilot and docking computer, as when the
    /// player is far away): ships of every size, empty and full.
    #[test]
    fn timetable_matches_arrivals() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let sys = g.start;
        let mut model = SystemModel::new(&g, sys);
        let (ports, shape) = crate::station::layout(model.info.station.seed, model.info.station.size());
        model.occupied = vec![None; ports.len()];
        model.ports = ports;
        model.shape = shape;
        for (class, full) in [(0, false), (6, true), (12, true)] {
            let mut fleet = generate(&g);
            fleet.system = sys;
            model.occupied = vec![None; model.ports.len()];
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
            while t < 12.0 * 3600.0 && !matches!(live[0].mode, Mode::Docked { .. }) {
                fly(&mut live[0], &mut npcs[i], &mut model, [None, None], ports, traded, false, t, t + 60.0);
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
    fn traffic_flows() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let mut model = SystemModel::new(&g, g.start);
        let (ports, shape) = crate::station::layout(model.info.station.seed, model.info.station.size());
        model.occupied = vec![None; ports.len()];
        model.ports = ports;
        model.shape = shape;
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
            eprintln!("  {} {:?} d={:.0}", fleet.npcs[l.idx].name, format!("{:?}", l.mode).chars().take(40).collect::<String>(), (l.pos - model.station_frame(t).0).length());
        }
        let waiting = fleet.live.iter().filter(|l| matches!(l.mode, Mode::Waiting)).count();
        eprintln!("8 h: {left} left, {arrived} jumped in, {docked} docked, {waiting} waiting, {} here", fleet.live.len());
        assert!(left >= 2 && arrived >= 2 && docked >= 2);
    }
}
