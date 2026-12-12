//! The player's ship: controls, Newtonian flight with time acceleration,
//! docking and hyperspace jumps.

use crate::galaxy::{self, Galaxy};
use crate::autopilot::{self, Autopilot, Phase};
use crate::modules::Kind;
use crate::docking::{self, Docking};
use crate::npc::Fleet;
use crate::ships::CLASSES;
use crate::world::{self, BodyKind, BodyVisual, StarLight, SystemEntity, SystemModel};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};

/// main engine and retro thrusters, m/s^2: the retros are the small
/// attitude thrusters firing forward, a tenth of the main engine, so to
/// slow down properly you turn round and burn the main engine
/// how far the engines can swivel off the nose, for the autopilot, rad
const GIMBAL: f64 = 0.14;
/// how fast the autopilot turns the ship when time runs faster than real
/// time (it then turns in game time), rad/s
const AP_SLEW: f64 = 1.0;
/// hitting a station faster than this (towards it) wrecks the ship, m/s;
/// at a free docking port, it docks at up to PORT_SPEED (faster, it is
/// wrecked) within PORT_REACH of the port's face, m
const CRASH_SPEED: f64 = 1.0;
/// the change of speed a tonne of fuel buys the engines and thrusters,
/// m/s (a burn across an AU at full thrust takes about a tonne)
const FUEL_DV: f64 = 4.0e6;
const PORT_SPEED: f64 = 4.0;
const PORT_REACH: f64 = 10.0;

/// Engage the autopilot to `target`. Time runs at the rate the player
/// set: the game only ever slows it down, never speeds it up.
pub fn engage_autopilot(ship: &mut Ship, target: usize) {
    ship.autopilot = Some(Autopilot::new(target));
    ship.docking = None;
}

/// Turn the nose towards `to` at the autopilot's game-time rate.
fn slew(ship: &mut Ship, to: DVec3, h: f64) {
    let fwd = ship.rot * DVec3::NEG_Z;
    let ang = fwd.angle_between(to);
    if ang > 1e-6 {
        let rate = AP_SLEW.min(ship.perf().turn_rate);
        let axis = fwd.cross(to).try_normalize().unwrap_or_else(|| fwd.any_orthonormal_vector());
        ship.rot = (DQuat::from_axis_angle(axis, ang.min(rate * h)) * ship.rot).normalize();
    }
    ship.spin = DVec3::ZERO;
}

/// A free port of station `st` (the first, if none is).
fn free_port(model: &SystemModel, st: usize) -> usize {
    model.dock(st).occupied.iter().position(|o| o.is_none()).unwrap_or(0)
}

/// The ship has been destroyed (by `by`): everything it was doing stops,
/// and the death screen shows until Continue (`recover`).
pub fn lost(ship: &mut Ship, by: &str) {
    ship.wrecked = Some(by.to_string());
    ship.hull = 0.0;
    ship.thrust = 0.0;
    ship.autopilot = None;
    ship.intercept = None;
    ship.docking = None;
    ship.hold = None;
    ship.face = false;
    ship.face_away = false;
    ship.reverse = None;
    ship.lock = None;
}


/// A new target calls off the navigation computer's orders that go by
/// the target (flying to it, intercepting or pursuing it, matching and
/// holding on it, facing it or away): they were for the old one. Docking,
/// which sets its own target, and turning round, which has none, go on.
pub fn target_changed(mut ship: ResMut<Ship>, model: Res<SystemModel>, mut msg: ResMut<Message>, mut last: Local<Option<(usize, Option<usize>, Option<u32>)>>) {
    let now = (model.index, ship.target, ship.target_ship);
    let was = last.replace(now);
    // (only a change within a system: a jump sets its own)
    let Some(was) = was.filter(|w| w.0 == now.0) else { return };
    if was == now {
        return;
    }
    let busy = ship.autopilot.is_some() || ship.intercept.is_some() || ship.hold.is_some() || ship.face || ship.face_away;
    if !busy {
        return;
    }
    ship.autopilot = None;
    ship.intercept = None;
    ship.hold = None;
    ship.face = false;
    ship.face_away = false;
    msg.show("Navigation computer: target changed, orders called off.");
}

/// The port of station `st` to dock at: the one whose line-up point is
/// nearest.
fn choose_port(model: &SystemModel, st: usize, ship: &Ship, t: f64) -> Option<usize> {
    // ports NPC ships hold are taken
    let dock = model.dock(st);
    // (and those with another ship close in front of them)
    (0..dock.ports.len()).filter(|&i| dock.occupied.get(i).is_none_or(|o| o.is_none()) && dock.near.get(i).is_none_or(|n| n.is_none_or(|n| n == crate::world::PLAYER_NEAR))).min_by(|&a, &b| {
        let reach = |i: usize| {
            let (face, dir) = model.port_frame(st, i, t);
            (face + dir * 50.0 - ship.pos).length()
        };
        reach(a).partial_cmp(&reach(b)).unwrap()
    })
}
/// turn rate the keys ask for, rad/s
/// mouse steering: rad per pixel of movement, and its highest turn rate
const MOUSE_TURN: f64 = 0.003;
const MOUSE_MAX_RATE: f64 = 2.0;
/// what the attitude thrusters can do, rad/s^2 per axis: a turn takes a
/// third of a second to build up or stop at full rate
/// how close and how slow you must be to dock, m and m/s
const DOCK_RANGE: f64 = 5_000.0;
const DOCK_SPEED: f64 = 150.0;
/// how fast the docking springs push a ship off, m/s
const UNDOCK_SPEED: f64 = 3.0;
/// credits to start with: for now, enough to buy any ship in the yard
/// the ship a new game starts in (ships.rs): the Sokol

const START_CREDITS: i64 = 100_000;
/// a jump ends in orbit round the star this many of its radii out (beyond
/// the ten within which the drive won't start)
const ARRIVAL_STAR_RADII: f64 = 15.0;
/// An Autopilot Mk2's intercept of a ship or container: which, what it is
/// doing, and (from how the target's speed changes) how hard the target
/// is accelerating, to warn if the ship can't catch it.
#[derive(Clone, Debug)]
pub struct Intercept {
    pub id: u32,
    pub status: &'static str,
    /// the target's speed when last looked at, and when; its acceleration
    /// (smoothed), m/s2
    last_v: DVec3,
    last_t: f64,
    pub target_accel: f64,
    /// the distance left, m, and about how long, s
    pub dist: f64,
    pub eta: f64,
    /// why it may not catch it
    pub warning: Option<String>,
    /// pursuing (shift+P): the distance to keep off it, m, for good (no
    /// holding station at the end); since when the gap has been opening
    /// while the ship burns, and whether the player has been told it is
    /// faster
    pub keep: Option<f64>,
    pub losing_since: Option<f64>,
    pub told: bool,
    /// how far off the target the ship is, m
    pub gap: f64,
}

impl Intercept {
    fn new(id: u32, tv: DVec3, t: f64, keep: Option<f64>) -> Intercept {
        Intercept { id, status: "turning", last_v: tv, last_t: t, target_accel: 0.0, dist: 0.0, eta: 0.0, warning: None, keep, losing_since: None, told: false, gap: 0.0 }
    }
}

/// Where a pursuit means to be: `keep` off the target at `tp`, on the line
/// from it to the ship at `pos`.
fn pursuit_point(pos: DVec3, tp: DVec3, keep: f64) -> DVec3 {
    tp + (pos - tp).normalize_or(DVec3::Z) * keep
}

/// intercepting, how far off the target it comes alongside, m
const ALONGSIDE: f64 = 400.0;
/// pursuing a ship further off than a lock reaches, it closes to this
/// share of the lock's reach
const PURSUE_LOCK: f64 = 0.9;

/// matching a target's speed, holding station takes over below this, m/s
const HOLD_RCS: f64 = 3.0;
pub const TIME_STEPS: &[f64] = &[1.0, 10.0, 100.0, 1_000.0, 10_000.0];

#[derive(Resource)]
pub struct SimClock {
    /// seconds of game time
    pub t: f64,
    pub accel: f64,
    /// what the player asked for (the actual rate may be capped)
    pub wanted: usize,
    /// the autopilot is what holds the rate down
    pub autopilot_cap: bool,
    /// missiles in flight hold the rate down
    pub missile_cap: bool,
    /// game time held still (the time bar's Pause)
    pub paused: bool,
    /// the fastest the rate may run here and now
    pub cap: f64,
}

#[derive(Resource)]
pub struct Ship {
    pub pos: DVec3,
    pub vel: DVec3,
    pub rot: DQuat,
    /// angular velocity in the ship's frame (x pitch, y yaw, z roll), rad/s
    pub spin: DVec3,
    /// what the attitude thrusters are doing this frame, -1..1 per axis
    pub torque: DVec3,
    pub docked: bool,
    /// the station (its body) docked at (or last docked at)
    pub station: usize,
    /// the station docking port the ship is attached to, while docked
    pub port: Option<usize>,
    /// navigation target: a body index of the current system
    pub target: Option<usize>,
    /// or another ship (an NPC's id), which then takes the place of `target`
    pub target_ship: Option<u32>,
    /// hyperspace destination: a system index
    pub jump_dest: Option<usize>,
    /// the jump drive warming up: for where, and when it will be ready
    /// (game time); and when it began
    pub jump_warm: Option<(usize, f64, f64)>,
    pub credits: i64,
    pub cargo: [u32; crate::market::N_GOODS],
    /// what the goods in the hold cost, cr, all told for each (what was
    /// mined or salvaged cost nothing)
    pub paid: [i64; crate::market::N_GOODS],
    pub fuel: f32,
    // this frame's controls
    pub thrust: f64,
    /// the thrusters pushing the ship by hand (A / D sideways, and W / S
    /// with the main engine off), in its own frame, -1..1 a axis
    pub push: DVec3,
    /// the main engine on (W burns it), or off (W and S on the thrusters,
    /// for fine control); on again on leaving a station
    pub engine_on: bool,
    pub match_velocity: bool,
    /// autopilot modes: holding station on the target (V: its speed
    /// matched, the offset from it kept), keeping the nose on it (T), and
    /// turning round (R: the way to face)
    pub hold: Option<DVec3>,
    /// holding station: the target's speed matched yet (until it is, the
    /// ship turns its tail into its relative motion and burns it off)
    pub hold_matched: bool,
    pub face: bool,
    /// F: keeping the tail on the target (the nose away from it)
    pub face_away: bool,
    pub reverse: Option<DVec3>,
    /// P: flying itself to a target
    pub autopilot: Option<Autopilot>,
    /// what Tab steps through
    pub filter: TargetFilter,
    /// P with a ship (or a container) targeted, on an Autopilot Mk2:
    /// intercepting it
    pub intercept: Option<Intercept>,
    /// L near a station (or the autopilot arriving): docking itself
    pub docking: Option<Docking>,
    /// what the attitude thrusters are pushing the ship with, in its own
    /// frame, -1..1 (for the thruster puffs)
    pub rcs: DVec3,
    /// the point defence's wish: roll this far (rad, about the ship's
    /// long axis) to bring a turret to bear on what its hull hides
    pub pds_roll: Option<f64>,
    /// which ship it is (ships.rs)
    pub class: usize,
    /// the modules fitted (modules.rs)
    pub fit: crate::modules::Fit,
    /// the drones out, as the targeting computer sees them: id (see
    /// `drone_id`), where, how fast, and the frame its view of it turns
    /// with (drone.rs, `Unit::view`)
    pub drones_out: Vec<(u32, DVec3, DVec3, Quat, f32)>,
    /// cargo containers drifting from wrecks, to be fetched by a drone
    pub crates: Vec<crate::weapons::CrateTrack>,
    /// the objects in space in this system (not saved: seen to every
    /// frame, objects.rs)
    pub objects: Vec<crate::objects::ObjTrack>,
    /// hits on objects this frame, for objects.rs to take off them: which,
    /// the share of its hull, and whether the player's
    pub object_hits: Vec<(u32, f32, bool)>,
    /// objects the player destroyed lately (for the missions; seen to
    /// every frame)
    pub objects_destroyed: Vec<u32>,
    /// work the drones finished at objects this frame (objects.rs and the
    /// missions see to it)
    pub object_done: Vec<(u32, crate::drone::Service)>,
    /// bumps into a station this frame, for collide.rs to take off the
    /// hull: how fast it struck, m/s, its change of speed, where, into what
    pub bumps: Vec<(f64, f64, DVec3, String)>,
    /// a scan going on (scan.rs): of which ship, begun and done when
    /// (game time)
    pub scan: Option<(u32, f64, f64)>,
    /// the station's customs: whether they have had their chance at the
    /// ship this approach, and a scan of it under way (done when)
    pub customs_rolled: bool,
    pub customs_due: Option<f64>,
    /// the system whose station's defence force is after the ship (its
    /// ports shut to it meanwhile)
    pub wanted: Option<usize>,
    /// the headlights on (every ship has them): 9, or the Flight window
    pub lights: bool,
    /// what is left of the hull, 0..1
    pub hull: f32,
    /// the missiles in the bays' tubes, by type (weapons.rs; None: an
    /// empty tube)
    pub bays: [[Option<u8>; crate::weapons::SLOTS]; crate::weapons::MAX_BAYS],
    /// the rounds left in each point defence turret's magazine (pds.rs)
    pub pds_ammo: [u32; 6],
    /// the ships it brought down lately, for the missions to see (not
    /// saved: seen to every frame)
    pub killed: Vec<u32>,
    /// the drones' loads brought aboard lately: system, rock, tonnes (the
    /// same: seen to every frame)
    pub mined: Vec<(usize, usize, u32)>,
    /// the missiles in flight, as the targeting computer sees them
    pub tracks: Vec<crate::weapons::Track>,
    /// the ship the missiles are locked on (an NPC's id), and how far the
    /// lock has got, real seconds
    pub lock: Option<u32>,
    pub lock_t: f32,
    /// destroyed, by what: the death screen shows the run's summary until
    /// Continue, which goes back to the start screen
    pub wrecked: Option<String>,
    /// how this run has gone
    pub run: RunStats,
    /// being fired on, and hit: for the warning on the HUD
    pub alarm: Alarm,
    /// each system's durability
    pub health: crate::systems::Health,
    /// where the player stands with each faction, -100 to 100
    pub standing: [f32; crate::factions::N_FACTIONS],
    /// a damaged main engine or thrusters cut out: real seconds till they
    /// come back
    pub engine_cut: f32,
    pub rcs_cut: f32,
}

/// Where drone `id` is and how it moves, while it is out.
pub fn drone_state(ship: &Ship, id: u32) -> Option<(DVec3, DVec3)> {
    ship.drones_out.iter().find(|d| d.0 == id).map(|d| (d.1, d.2))
}

/// the drones' ids among the things that can be targeted: the last
/// few
pub const DRONE_ID: u32 = u32::MAX;

/// drone `i`'s id
pub fn drone_id(i: usize) -> u32 {
    DRONE_ID - i as u32
}

pub fn is_drone(id: u32) -> bool {
    id > DRONE_ID - 8
}

/// which drone id `id` is
pub fn drone_index(id: u32) -> usize {
    (DRONE_ID - id) as usize
}

impl Ship {
    /// how far its jump drive reaches, ly (a Mk1's, with none fitted)
    pub fn jump_range(&self) -> f64 {
        galaxy::drive_range(self.fit.mk(Kind::JumpDrive))
    }

    /// pump fuel from the hold into the tank, as much as it takes (whole
    /// tonnes, the last topping it up): what it said
    pub fn refuel_from_hold(&mut self) -> String {
        let cap = self.fuel_cap();
        let room = cap - self.fuel;
        let have = self.cargo[crate::market::FUEL];
        if have == 0 {
            return "No fuel in the hold.".into();
        }
        if !self.fit.has(Kind::FuelPump) {
            return "No fuel pump fitted: the fuel in the hold can't reach the tank (shipyard, Systems).".into();
        }
        if room < 0.05 {
            return "The tank is full.".into();
        }
        let n = (room.ceil() as u32).min(have);
        self.take_out(crate::market::FUEL, n);
        self.fuel = (self.fuel + n as f32).min(cap);
        format!("{n} t of fuel pumped from the hold into the tank: {:.1} / {cap:.0} t.", self.fuel)
    }

    /// `n` t of good `g` bought into the hold for `cost` cr
    pub fn bought(&mut self, g: usize, n: u32, cost: i64) {
        self.cargo[g] += n;
        self.paid[g] += cost;
    }

    /// `n` t of good `g` out of the hold (sold, or used): what they cost,
    /// cr (their share of what all of it cost)
    pub fn take_out(&mut self, g: usize, n: u32) -> i64 {
        let have = self.cargo[g];
        let n = n.min(have);
        let cost = if have == 0 { 0 } else { (self.paid[g] as f64 * n as f64 / have as f64).round() as i64 };
        self.cargo[g] -= n;
        self.paid[g] = if self.cargo[g] == 0 { 0 } else { self.paid[g] - cost };
        cost
    }

    /// what a tonne of good `g` in the hold cost, on average, cr
    pub fn paid_per_t(&self, g: usize) -> Option<f64> {
        (self.cargo[g] > 0).then(|| self.paid[g] as f64 / self.cargo[g] as f64)
    }

    /// what it has fitted, as systems
    pub fn fitted(&self) -> crate::systems::Fitted {
        crate::systems::Fitted::of_fit(&self.fit)
    }

    /// what its tanks hold, t
    pub fn fuel_cap(&self) -> f32 {
        CLASSES[self.class].fuel_cap + self.fit.extra_fuel()
    }

    /// Its mass as it is, t: the hull, what is fitted outside, the cargo
    /// and the fuel in its tanks.
    pub fn mass(&self) -> f64 {
        CLASSES[self.class].dry_t + self.fit.mass() + self.cargo_used() as f64 + self.fuel as f64
    }

    /// fuel a jump of `ly` takes, laden as it is, t
    pub fn jump_fuel(&self, ly: f64) -> f32 {
        crate::ships::jump_fuel(ly, self.mass()) as f32
    }

    /// how far the fuel in the tank takes it, ly
    pub fn fuel_reach(&self) -> f64 {
        self.fuel as f64 / crate::ships::jump_fuel(1.0, self.mass())
    }

    pub fn cargo_used(&self) -> u32 {
        self.cargo.iter().sum()
    }

    /// how the ship flies, laden as it is
    pub fn perf(&self) -> crate::ships::Perf {
        let mut p = self.fit.apply(CLASSES[self.class].perf_at(self.mass()));
        // damaged engines and thrusters push less (wrecked or cut out,
        // not at all)
        let (e, r) = (self.health.of(Kind::Engines, 0), self.health.of(Kind::Thrusters, 0));
        // (and with the tank dry, none at all)
        let dry = self.fuel <= 0.0;
        let k = |h: f32, cut: f32| if h <= 0.0 || cut > 0.0 || dry { 0.0 } else { 0.5 + 0.5 * h as f64 };
        let (ke, kr) = (k(e, self.engine_cut), k(r, self.rcs_cut));
        p.main *= ke;
        p.retro *= ke;
        p.rcs *= kr;
        p.ang *= kr.max(0.02);
        p.turn_rate *= kr.max(0.05);
        p
    }

    /// seconds a turn round takes, for the autopilot's planning
    pub fn flip_secs(&self) -> f64 {
        flip_secs(self.perf())
    }

    /// tonnes the ship's hold takes
    pub fn capacity(&self) -> u32 {
        CLASSES[self.class].capacity
    }
}

/// A message shown for a few seconds of real time.
#[derive(Resource, Default)]
pub struct Message {
    /// the latest messages, oldest first, how many times each came in a
    /// row, and whether it is about a mission (shown blue)
    pub log: std::collections::VecDeque<(String, u32, bool)>,
    /// seconds the latest stays highlighted
    pub remaining: f32,
}

/// how many messages the log keeps
pub const MESSAGE_LOG: usize = 50;

/// the colour of the messages about missions: bright blue
pub const MISSION_BLUE: Color = Color::srgb(0.4, 0.75, 1.0);

impl Message {
    pub fn show(&mut self, text: impl Into<String>) {
        self.push(text.into(), false);
    }

    /// a message about a mission (blue in the log)
    pub fn mission(&mut self, text: impl Into<String>) {
        self.push(text.into(), true);
    }

    fn push(&mut self, text: String, mission: bool) {
        // (dev: with DRIFTLINE_MSGS set, every message on stderr too)
        if std::env::var_os("DRIFTLINE_MSGS").is_some() {
            eprintln!("msg: {}", text.replace('\n', " "));
        }
        match self.log.back_mut() {
            Some((last, n, _)) if *last == text => *n += 1,
            _ => {
                self.log.push_back((text, 1, mission));
                if self.log.len() > MESSAGE_LOG {
                    self.log.pop_front();
                }
            }
        }
        self.remaining = 4.0;
    }
}

#[derive(Component)]
pub struct ShipCamera;

/// Being fired on: when last (game time), by what, and when last hit;
/// whether it is news (the first shot after a quiet spell, for the HUD to
/// drop time to x1).
#[derive(Clone, Debug)]
pub struct Alarm {
    pub shot_t: f64,
    pub hit_t: f64,
    pub by: String,
    pub fresh: bool,
}

impl Default for Alarm {
    fn default() -> Self {
        Alarm { shot_t: f64::NEG_INFINITY, hit_t: f64::NEG_INFINITY, by: String::new(), fresh: false }
    }
}

/// game seconds of quiet before a shot is news again
const ALARM_QUIET: f64 = 30.0;

impl Ship {
    /// Fired on at game time `t`, by `by` (a railgun slug, a missile,
    /// gunfire).
    pub fn fired_on(&mut self, t: f64, by: impl Into<String>) {
        if t - self.alarm.shot_t > ALARM_QUIET {
            self.alarm.fresh = true;
        }
        self.alarm.shot_t = t;
        self.alarm.by = by.into();
    }

    /// Hit at game time `t`.
    pub fn hit(&mut self, t: f64, by: &str) {
        self.fired_on(t, by);
        self.alarm.hit_t = t;
    }
}

/// How a run has gone, for the summary when it ends: ships shot down,
/// light years jumped, and the credits and game time it began with.
#[derive(Clone, Copy, Default, Debug, serde::Serialize, serde::Deserialize)]
pub struct RunStats {
    pub kills: u32,
    pub ly: f64,
    pub start_credits: i64,
    pub start_t: f64,
}

/// A new ship for a new run, docked at the start system's station at
/// game time `t`: a Sokol, armed (the start screen refits it).
pub fn new_ship(_galaxy: &Galaxy, model: &SystemModel, t: f64) -> Ship {
    // a new game starts in a Sokol, armed: a missile bay of Mk3s, two
    // point defence turrets, and an autopilot, a targeting computer and a
    // jump drive
    let class = crate::ships::start_class();
    // (the start system has a station)
    // (the start system has a station; a saved game is saved docked)
    let home = model.hub.or(model.stations.first().copied()).expect("a station to start at");
    let port = free_port(model, home);
    let (pos, vel, rot) = model.docked_pose(home, port, t, CLASSES[class].nose);
    let mut fit = crate::modules::Fit::default();
    {
        use crate::modules::Kind;
        for k in [Kind::Autopilot, Kind::Targeting, Kind::JumpDrive] {
            fit.set(k, 1);
        }
        fit.set(Kind::MissileBay, 1);
        fit.set(Kind::Pds, 2);
    }
    let mut bays = [[None; crate::weapons::SLOTS]; crate::weapons::MAX_BAYS];
    bays[0] = [Some(2); crate::weapons::SLOTS];
    // (no jump destination until the player picks one)
    let dest = None;
    Ship {
        pos,
        vel,
        rot,
        spin: DVec3::ZERO,
        torque: DVec3::ZERO,
        docked: true,
        station: home,
        port: Some(port),
        target: Some(home),
        target_ship: None,
        jump_dest: dest,
        jump_warm: None,
        credits: START_CREDITS,
        cargo: [0; crate::market::N_GOODS],
        paid: [0; crate::market::N_GOODS],
        fuel: CLASSES[crate::ships::start_class()].fuel_cap,
        thrust: 0.0,
        push: DVec3::ZERO,
        engine_on: true,
        match_velocity: false,
        hold: None,
        filter: TargetFilter::All,
        intercept: None,
        hold_matched: false,
        face_away: false,
        face: false,
        reverse: None,
        autopilot: None,
        docking: None,
        rcs: DVec3::ZERO,
        pds_roll: None,
        class,
        fit,
        drones_out: Vec::new(),
        crates: Vec::new(),
        objects: Vec::new(),
        object_hits: Vec::new(),
        objects_destroyed: Vec::new(),
        object_done: Vec::new(),
        bumps: Vec::new(),
        scan: None,
        customs_rolled: false,
        customs_due: None,
        wanted: None,
        lights: false,
        hull: 1.0,
        bays,
        pds_ammo: [crate::pds::MAGAZINE; 6],
        killed: Vec::new(),
        mined: Vec::new(),
        tracks: Vec::new(),
        lock: None,
        lock_t: 0.0,
        wrecked: None,
        run: RunStats { start_credits: START_CREDITS, start_t: t, ..default() },
        alarm: Alarm::default(),
        health: crate::systems::Health::default(),
        standing: crate::factions::start_standing(),
        engine_cut: 0.0,
        rcs_cut: 0.0,
    }
}

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut world_mats: ResMut<Assets<world::WorldMaterial>>,
    mut atmo_mats: ResMut<Assets<world::AtmosphereMaterial>>,
    mut images: ResMut<Assets<Image>>,
    pending: Option<Res<crate::savegame::PendingLoad>>,
    chosen: Option<Res<crate::start::Chosen>>,
) {
    let galaxy = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
    // a saved game: its system, its time, its ship (docked where it was);
    // a new one, where its loadout starts
    let home = chosen.as_ref().map_or(galaxy.start, |c| crate::start::home(&galaxy, c.0));
    let (index, t) = pending.as_ref().map_or((home, 0.0), |p| (p.0.system, p.0.t));
    let mut model = SystemModel::new(&galaxy, index);
    world::spawn_system_visuals(&mut commands, &mut model, &mut meshes, &mut materials, &mut world_mats, &mut atmo_mats, &mut images);
    let mut ship = new_ship(&galaxy, &model, t);
    if let Some(p) = &pending {
        crate::savegame::restore_ship(&mut ship, &p.0.ship);
    }
    commands.insert_resource(ship);
    commands.insert_resource(model);
    commands.insert_resource(galaxy);
    commands.insert_resource(SimClock {
        t,
        accel: 1.0,
        wanted: 0,
        autopilot_cap: false,
        missile_cap: false,
        paused: false,
        cap: 1.0,
    });
    let mut msg = Message::default();
    msg.show("Docked in your Sokol: a bay of Wyvern Mk3s, two point defence turrets, navigation computer, targeting computer, jump drive. O: station screen, L: undock, F1: help.");
    commands.insert_resource(msg);
}

/// Turning (real time), thrust, targets, time acceleration and the cursor.
pub fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    time: Res<Time>,
    model: Res<SystemModel>,
    mut ship: ResMut<Ship>,
    mut clock: ResMut<SimClock>,
    mut cursor: Single<&mut CursorOptions>,
    view: Res<crate::camera::View>,
    mut msg: ResMut<Message>,
    map: Res<crate::map::MapState>,
    fleet: Res<Fleet>,
    (missions, cargo): (Option<Res<crate::missions::MissionScreen>>, Res<crate::cargo_screen::CargoScreen>),
    stick: Res<crate::hud::Stick>,
    mut ramp: Local<DVec3>,
    station: Res<crate::station_ui::StationScreen>,
) {
    let dt = time.delta_secs();
    // (the missions screen or the map up, the arrow keys are theirs)
    // (and the ship screen's list of slots)
    let arrows = !missions.is_some_and(|m| m.open) && !cargo.open && !map.open && !station.ship_shown(&map);
    if ship.wrecked.is_some() {
        return;
    }
    // on the map, the right button moves the map, not the ship
    let steer_mouse = !map.open;
    if mouse.just_pressed(MouseButton::Right) && steer_mouse {
        cursor.visible = false;
        cursor.grab_mode = CursorGrabMode::Locked;
    }
    if mouse.just_released(MouseButton::Right) {
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
    }

    // ] / [ up and down the rates, pause the step under x1 (x0): ] out of
    // it to x1, [ at x1 into it
    if keys.just_pressed(KeyCode::BracketRight) {
        if clock.paused {
            clock.paused = false;
            clock.wanted = 0;
        } else if clock.wanted + 1 < TIME_STEPS.len() {
            clock.wanted += 1;
        }
    }
    if keys.just_pressed(KeyCode::BracketLeft) && !clock.paused {
        if clock.wanted > 0 {
            clock.wanted -= 1;
        } else {
            clock.paused = true;
        }
    }
    // Tab: the next target out, nearest first, among the bodies and the
    // ships in sensor range, of the sort the filter takes; shift+Tab back
    // in; ctrl+Tab steps the filter on
    if keys.just_pressed(KeyCode::Tab) {
        let back = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        if keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight) {
            let k = TargetFilter::ALL.iter().position(|&f| f == ship.filter).unwrap_or(0);
            let n = TargetFilter::ALL.len();
            ship.filter = TargetFilter::ALL[if back { (k + n - 1) % n } else { (k + 1) % n }];
            msg.show(format!("Targeting: {} (Tab steps through them)", ship.filter.name().to_lowercase()));
        } else {
            cycle_target(&mut ship, &model, &fleet, clock.t, back, &mut msg);
        }
    }
    // H: the nearest hostile ship in sensor range
    if keys.just_pressed(KeyCode::KeyH) {
        let t = clock.t;
        let near = targets_in_range(&ship, &model, &fleet, t).into_iter().find(|e| TargetFilter::Hostile.takes(e.1, &model, &fleet, t));
        match near {
            Some((_, Err(id))) => select_ship(&mut ship, &fleet, id, &mut msg),
            _ => msg.show("No hostile ship in range."),
        }
    }

    // shift+P: pursuing the target ship, keeping the distance it is at
    // (or closing to within a lock's reach)
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if keys.just_pressed(KeyCode::KeyP) && shift {
        if ship.intercept.as_ref().is_some_and(|ic| ic.keep.is_some()) {
            ship.intercept = None;
            msg.show("Navigation computer: pursuit off.");
        } else if !ship.fit.has(Kind::Autopilot) {
            msg.show("No navigation computer fitted: a shipyard can fit one (Upgrades).");
        } else if ship.docked {
            msg.show("Undock first (L).");
        } else if ship.fit.mk(Kind::Autopilot) < 2 {
            msg.show("Pursuing ships needs a Navigation computer Mk2 (a shipyard, Upgrades).");
        } else if let Some(id) = ship.target_ship.filter(|&id| !crate::weapons::is_missile(id) && !is_drone(id) && !crate::weapons::is_crate(id)) {
            if let Some((tp, tv)) = target_state(&model, &fleet, &ship, clock.t) {
                // (further off than a lock reaches: closing in to within
                // it, so the targeting computer can lock on)
                let keep = (tp - ship.pos).length().min(crate::weapons::LOCK_RANGE * PURSUE_LOCK).max(ALONGSIDE);
                ship.intercept = Some(Intercept::new(id, tv, clock.t, Some(keep)));
                ship.autopilot = None;
                ship.hold = None;
                ship.face = false;
                ship.face_away = false;
                msg.show(format!("Navigation computer: pursuing the target, keeping {} off it.", crate::hud::fmt_dist(keep)));
            }
        } else {
            msg.show("Target a ship to pursue.");
        }
    } else if keys.just_pressed(KeyCode::KeyP) {
        if ship.intercept.take().is_some() {
            msg.show("Navigation computer: intercept off.");
        } else if ship.autopilot.take().is_some() {
            msg.show("Navigation computer off.");
        } else if !ship.fit.has(Kind::Autopilot) {
            msg.show("No navigation computer fitted: a shipyard can fit one (Upgrades).");
        } else if ship.docked {
            msg.show("Undock first (L).");
        } else if let Some(id) = ship.target_ship.filter(|&id| !crate::weapons::is_missile(id) && !is_drone(id)) {
            if ship.fit.mk(Kind::Autopilot) < 2 {
                msg.show("Intercepting ships needs a Navigation computer Mk2 (a shipyard, Upgrades). The Mk1 flies to planets and stations.");
            } else if let Some((_, tv)) = target_state(&model, &fleet, &ship, clock.t) {
                ship.intercept = Some(Intercept::new(id, tv, clock.t, None));
                ship.hold = None;
                ship.face = false;
                ship.face_away = false;
                msg.show("Navigation computer: intercepting the target.");
            }
        } else if ship.target_ship.is_some() {
            msg.show("The navigation computer can't fly to that.");
        } else if let Some(target) = ship.target {
            engage_autopilot(&mut ship, target);
            msg.show(format!("Navigation computer: flying to {}.", model.bodies[target].name));
        } else {
            msg.show("Select a target first.");
        }
    }

    // the autopilot's other orders: T face the target, V match its speed
    // and hold station on it, R turn round; shift+K targets the locked ship
    if keys.just_pressed(KeyCode::KeyK) && (keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight)) {
        match ship.lock {
            Some(id) if fleet.state(id).is_some() => select_ship(&mut ship, &fleet, id, &mut msg),
            _ => msg.show("No lock to target."),
        }
    }
    for (key, order) in [(KeyCode::KeyT, 0), (KeyCode::KeyV, 1), (KeyCode::KeyR, 2), (KeyCode::KeyF, 3)] {
        if !keys.just_pressed(key) {
            continue;
        }
        if !ship.fit.has(Kind::Autopilot) {
            msg.show("No navigation computer fitted: a shipyard can fit one (Upgrades).");
            continue;
        }
        if ship.docked {
            msg.show("Undock first (L).");
            continue;
        }
        let tgt = target_state(&model, &fleet, &ship, clock.t);
        match order {
            0 => {
                ship.face = !ship.face && tgt.is_some();
                ship.face_away = false;
                ship.reverse = None;
                msg.show(if ship.face { "Navigation computer: turning to face the target." } else if tgt.is_none() { "Select a target first." } else { "Navigation computer: turn called off." });
            }
            1 => {
                if ship.hold.take().is_some() {
                    msg.show("Navigation computer: holding off.");
                } else if let Some((tp, _)) = tgt {
                    ship.hold = Some(ship.pos - tp);
                    ship.hold_matched = false;
                    ship.autopilot = None;
                    msg.show("Navigation computer: matching the target's speed, then holding station on it.");
                } else {
                    msg.show("Select a target first.");
                }
            }
            2 => {
                ship.reverse = Some(ship.rot * DVec3::Z);
                ship.face = false;
                ship.face_away = false;
                msg.show("Navigation computer: turning round.");
            }
            _ => {
                ship.face_away = !ship.face_away && tgt.is_some();
                ship.face = false;
                ship.reverse = None;
                msg.show(if ship.face_away { "Navigation computer: turning away from the target." } else if tgt.is_none() { "Select a target first." } else { "Navigation computer: turn called off." });
            }
        }
    }

    // 0: the main engine off (W and S on the thrusters) or on
    if keys.just_pressed(KeyCode::Digit0) {
        switch_engine(&mut ship, &mut msg);
    }
    ship.push = DVec3::ZERO;
    if ship.docked {
        ship.thrust = 0.0;
        ship.match_velocity = false;
        ship.hold = None;
        ship.intercept = None;
        ship.face = false;
        ship.face_away = false;
        ship.reverse = None;
        ship.spin = DVec3::ZERO;
        ship.torque = DVec3::ZERO;
        return;
    }

    // Turning, with attitude thrusters: the controls ask for a turn rate
    // (pitch, yaw, roll in the ship's own frame); the thrusters push the
    // actual rate towards it at a limited angular acceleration. With no
    // input they null the spin, so the ship eases to a stop.
    let mut want = DVec3::ZERO;
    let perf = ship.perf();
    let axis_key = |neg: bool, pos: bool| (pos as i32 - neg as i32) as f64 * perf.turn_rate;
    let arrow = |k: KeyCode| arrows && keys.pressed(k);
    want.x = axis_key(arrow(KeyCode::ArrowUp), arrow(KeyCode::ArrowDown));
    want.y = axis_key(arrow(KeyCode::ArrowRight), arrow(KeyCode::ArrowLeft));
    want.z = axis_key(keys.pressed(KeyCode::KeyE), keys.pressed(KeyCode::KeyQ));
    // (and the Thrusters window's yoke: turned right, the ship rolls right)
    want.z = (want.z - stick.roll as f64 * perf.turn_rate).clamp(-perf.turn_rate, perf.turn_rate);
    // (rolled by hand: the point defence's roll waits)
    let hand_roll = want.z != 0.0;
    if mouse.pressed(MouseButton::Right) && steer_mouse && dt > 0.0 {
        let m = DVec3::new(-motion.delta.y as f64, -motion.delta.x as f64, 0.0) * MOUSE_TURN / dt as f64;
        want += m.clamp_length_max(MOUSE_MAX_RATE);
    }
    // looking back, the controls move the view the way they do looking
    // forward: yaw already does (the tail swings opposite to the nose,
    // and the view faces the other way), pitch and roll are flipped
    if view.looking_back() {
        want.x = -want.x;
        want.z = -want.z;
    }

    // flying by hand switches the autopilot off: turning, its facing and
    // turning round; the engine, everything
    let turning = want != DVec3::ZERO;
    let burning = [KeyCode::KeyW, KeyCode::KeyS, KeyCode::KeyA, KeyCode::KeyD, KeyCode::KeyZ, KeyCode::KeyX].iter().any(|k| keys.pressed(*k)) || stick.at != Vec2::ZERO || stick.lever != 0.0;
    let manual = turning || burning;
    if manual && ship.autopilot.take().is_some() {
        msg.show("Navigation computer off.");
    }
    if manual && ship.intercept.take().is_some() {
        msg.show("Navigation computer: intercept off.");
    }
    if manual && (ship.face || ship.face_away || ship.reverse.is_some()) {
        ship.face = false;
        ship.face_away = false;
        ship.reverse = None;
        msg.show("Navigation computer: facing off.");
    }
    if burning && ship.hold.take().is_some() {
        msg.show("Navigation computer: holding off.");
    }
    if manual && ship.docking.take().is_some() {
        msg.show("Docking cancelled.");
    }
    // the autopilot points the nose where it wants to thrust (in real time
    // at x1; faster, it turns the ship in the physics steps)
    if let Some(ap) = ship.autopilot {
        let cmd = autopilot::command(&model, &ap, ship.pos, ship.vel, clock.t, ship.flip_secs(), perf.main);
        if clock.accel <= 1.0 && cmd.accel.length() > 0.05 && cmd.aim != DVec3::ZERO {
            want = aim(&ship, cmd.aim);
        }
    }
    // docking, the nose turns into the port
    if let Some(d) = ship.docking {
        let fwd = ship.rot * DVec3::NEG_Z;
        let cmd = docking::command(&model, &d, ship.pos, ship.vel, fwd, clock.t, CLASSES[ship.class].nose, ship.perf().rcs);
        if clock.accel <= 1.0 {
            want = aim(&ship, cmd.aim);
        }
    }

    // intercepting: watching how hard the target accelerates (to warn
    // if it can't be caught), and the nose turned the way to burn
    if let Some(mut ic) = ship.intercept.clone() {
        let target = if ship.target_ship == Some(ic.id) { target_state(&model, &fleet, &ship, clock.t) } else { None };
        match target {
            None => {
                ship.intercept = None;
                msg.show("Navigation computer: intercept off: the target is lost.");
            }
            Some((tp, tv)) => {
                let dt = clock.t - ic.last_t;
                if dt > 0.05 {
                    let acc = (tv - ic.last_v).length() / dt;
                    let k = (dt / 2.0).min(1.0);
                    ic.target_accel += (acc - ic.target_accel) * k;
                    ic.last_v = tv;
                    ic.last_t = clock.t;
                }
                let p = match ic.keep {
                    Some(keep) => crate::autopilot::plan(pursuit_point(ship.pos, tp, keep) - ship.pos, ship.vel - tv, perf.main * 0.8, 0.0),
                    None => crate::autopilot::plan(tp - ship.pos, ship.vel - tv, perf.main * 0.8, ALONGSIDE),
                };
                ic.dist = p.dist;
                ic.eta = p.eta;
                ic.gap = (tp - ship.pos).length();
                // pursuing: the gap opening (past a tenth more than kept)
                // for 10 s on end, the autopilot trying all the while to
                // close it: it is faster
                let mut losing = None;
                if let Some(keep) = ic.keep {
                    let d = tp - ship.pos;
                    let opening = (tv - ship.vel).dot(d.normalize_or(DVec3::Z));
                    if d.length() > keep * 1.1 + 200.0 && opening > 1.0 {
                        let since = *ic.losing_since.get_or_insert(clock.t);
                        if clock.t - since > 10.0 {
                            losing = Some(opening);
                        }
                    } else {
                        ic.losing_since = None;
                    }
                }
                ic.warning = if let Some(opening) = losing {
                    Some(format!("IT'S FASTER: pulling away at {opening:.0} m/s"))
                } else if ic.target_accel > perf.main * 0.85 {
                    Some(format!("CAN'T CATCH IT: it accelerates at {:.1} g, the ship at {:.1} g", ic.target_accel / 9.81, perf.main / 9.81))
                } else if (tp - ship.pos).length() > crate::npc::SENSOR_RANGE * 0.9 {
                    Some("about to lose it: near the edge of sensor range".to_string())
                } else {
                    None
                };
                // pursuing, and it is the faster: the player told, once
                // (again only after it has been caught up with)
                if ic.keep.is_some() {
                    let faster = losing.is_some() || ic.target_accel > perf.main * 0.85;
                    if faster && !ic.told {
                        ic.told = true;
                        let name = fleet.npc(ic.id).map_or("The target".to_string(), |n| n.name.clone());
                        msg.show(match losing {
                            Some(opening) => format!("PURSUIT: {name} is faster than you: pulling away at {opening:.0} m/s."),
                            None => format!("PURSUIT: {name} is faster than you: it accelerates at {:.1} g, the ship at {:.1} g.", ic.target_accel / 9.81, perf.main / 9.81),
                        });
                    } else if !faster && ic.losing_since.is_none() {
                        ic.told = false;
                    }
                }
                if clock.accel <= 1.0 && p.dv > HOLD_RCS {
                    want = aim(&ship, p.aim);
                }
                ship.intercept = Some(ic);
            }
        }
    }
    // matching the target's speed: the tail turned into the relative
    // motion, to burn it off (the physics steps burn once lined up)
    if let (Some(_), false) = (ship.hold, ship.hold_matched) {
        if let Some((_, tv)) = target_state(&model, &fleet, &ship, clock.t) {
            let dv = ship.vel - tv;
            if dv.length() > HOLD_RCS && clock.accel <= 1.0 {
                want = aim(&ship, -dv.normalize());
            }
        }
    }
    // turning to face the target (or away from it): the nose (or the
    // tail) brought round onto it, then let go, the ship's turning
    // stopped (a command, done once, as turning round is)
    if ship.face || ship.face_away {
        match target_state(&model, &fleet, &ship, clock.t) {
            Some((tp, _)) => {
                let to = (tp - ship.pos).normalize_or_zero();
                if to != DVec3::ZERO {
                    let to = if ship.face_away { -to } else { to };
                    want = aim(&ship, to);
                    if (ship.rot * DVec3::NEG_Z).angle_between(to) < 0.03 && ship.spin.length() < 0.05 {
                        msg.show(if ship.face { "Navigation computer: facing the target." } else { "Navigation computer: facing away from the target." });
                        ship.face = false;
                        ship.face_away = false;
                    }
                }
            }
            None => {
                ship.face = false;
                ship.face_away = false;
            }
        }
    }
    // turning round: until the nose is on the way it faced from
    if let Some(to) = ship.reverse {
        want = aim(&ship, to);
        if (ship.rot * DVec3::NEG_Z).angle_between(to) < 0.03 && ship.spin.length() < 0.05 {
            ship.reverse = None;
            msg.show("Navigation computer: turned round.");
        }
    }

    // no roll by hand: the point defence's, to bring a turret round to
    // what the hull hides from them all (easing in as it lines up; the
    // nose left where the rest has it)
    if !hand_roll
        && let Some(r) = ship.pds_roll
    {
        want.z = (r * 2.0).clamp(-perf.turn_rate, perf.turn_rate);
    }

    let dt = dt as f64;
    let step = perf.ang * dt;
    let d = want - ship.spin;
    let push = d.clamp(DVec3::splat(-step), DVec3::splat(step));
    ship.spin += push;
    ship.torque = if step > 0.0 { push / step } else { DVec3::ZERO };
    let spin = ship.spin;
    if spin.length_squared() > 0.0 {
        ship.rot = (ship.rot * DQuat::from_scaled_axis(spin * dt)).normalize();
    }

    if ship.autopilot.is_some() || ship.docking.is_some() {
        // the autopilot and the docking computer thrust in the physics steps
        ship.match_velocity = false;
        return;
    }
    // W / S: the main engine (or, with it off, the thrusters fore and aft)
    let ahead = keys.pressed(KeyCode::KeyW) as i32 - keys.pressed(KeyCode::KeyS) as i32;
    // the thrusters on the keys, each pushing the ship away from its
    // side: D the right one (the ship goes left, as the forward view has
    // it), A the left one (right); Z the bottom one (up), X the top one
    // (down); W and S fore and aft with the main engine off. Held, they
    // build up to full thrust (`KEY_RAMP`); let go, they stop.
    let key = |k: KeyCode| keys.pressed(k) as i32 as f64;
    let want = DVec3::new(key(KeyCode::KeyA) - key(KeyCode::KeyD), key(KeyCode::KeyZ) - key(KeyCode::KeyX), if ship.engine_on { 0.0 } else { -ahead as f64 });
    let step = dt / KEY_RAMP;
    let follow = |r: f64, w: f64| if w == 0.0 || r * w < 0.0 { 0.0 } else { r + (w - r).clamp(-step, step) };
    *ramp = DVec3::new(follow(ramp.x, want.x), follow(ramp.y, want.y), follow(ramp.z, want.z));
    // and the Thrusters window's stick, the way it is pushed; its lever,
    // the thrusters fore and aft
    ship.push.x = (ramp.x + stick.at.x as f64).clamp(-1.0, 1.0);
    ship.push.y = (ramp.y + stick.at.y as f64).clamp(-1.0, 1.0);
    ship.push.z = (ramp.z - stick.lever as f64).clamp(-1.0, 1.0);
    ship.thrust = if ship.engine_on { ahead as f64 } else { 0.0 };
    ship.match_velocity = false;
}

/// seconds a thruster held on the keys takes to build up to full thrust
const KEY_RAMP: f64 = 1.2;

/// seconds a ship flying like `p` takes to turn round
pub fn flip_secs(p: crate::ships::Perf) -> f64 {
    (std::f64::consts::PI / p.turn_rate.min(AP_SLEW)).max(2.0 * (std::f64::consts::PI / p.ang).sqrt()) + 0.5
}

/// The turn rate (ship frame) that swings the nose onto direction `to`,
/// braking in time to stop on it.
fn aim(ship: &Ship, to: DVec3) -> DVec3 {
    let fwd = ship.rot * DVec3::NEG_Z;
    let angle = fwd.angle_between(to);
    if angle <= 1e-4 || !angle.is_finite() {
        return DVec3::ZERO;
    }
    // (straight behind: over the top, about the ship's own pitch axis)
    let axis = fwd.cross(to).try_normalize().unwrap_or(ship.rot * DVec3::X);
    let p = ship.perf();
    let rate = (p.turn_rate * 1.5).min((2.0 * p.ang * angle).sqrt() * 0.8);
    ship.rot.inverse() * axis * rate
}

/// Where the target is and how it moves: a body, or a ship in the system.
pub fn target_state(model: &SystemModel, fleet: &Fleet, ship: &Ship, t: f64) -> Option<(DVec3, DVec3)> {
    match ship.target_ship {
        Some(id) if is_drone(id) => drone_state(ship, id),
        Some(id) if crate::weapons::is_crate(id) => ship.crates.iter().find(|c| c.id == id).map(|c| (c.pos, c.vel)),
        Some(id) if crate::weapons::is_missile(id) => ship.tracks.iter().find(|m| m.id == id).map(|m| (m.pos, m.vel)),
        Some(id) if crate::objects::is_object(id) => ship.objects.iter().find(|o| o.id == id).map(|o| (o.pos, o.vel)),
        Some(id) => fleet.state(id).map(|(p, v, _)| (p, v)),
        None => ship.target.map(|i| model.state(i, t)),
    }
}

/// what Tab steps through: (distance, body or ship)
fn targets_in_range(ship: &Ship, model: &SystemModel, fleet: &Fleet, t: f64) -> Vec<(f64, Result<usize, u32>)> {
    let mut list: Vec<(f64, Result<usize, u32>)> = (0..model.bodies.len())
        .map(|i| {
            let d = (model.state(i, t).0 - ship.pos).length();
            let d = if model.bodies[i].kind == BodyKind::Station { d } else { d - model.bodies[i].radius };
            (d.max(0.0), Ok(i))
        })
        .collect();
    // the drones out, and containers adrift
    list.extend(ship.drones_out.iter().map(|d| ((d.1 - ship.pos).length(), Err(d.0))));
    list.extend(ship.crates.iter().map(|c| ((c.pos - ship.pos).length(), Err(c.id))).filter(|(d, _)| *d <= crate::npc::SENSOR_RANGE));
    // missiles in flight
    list.extend(ship.tracks.iter().map(|m| ((m.pos - ship.pos).length(), Err(m.id))));
    // objects in space
    // (charted, as the bodies are: at any distance)
    list.extend(ship.objects.iter().map(|o| ((o.pos - ship.pos).length(), Err(o.id))));
    list.extend(
        fleet
            .positions()
            .map(|(id, p)| ((p - ship.pos).length(), Err(id)))
            .filter(|(d, _)| *d <= crate::npc::SENSOR_RANGE),
    );
    list.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    list
}

/// What Tab steps through: everything, or one sort of thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TargetFilter {
    #[default]
    All,
    Ships,
    /// ships fighting the player, or hunting it
    Hostile,
    /// ships that aren't
    Neutral,
    Stations,
    /// planets, moons, asteroids, the star
    Bodies,
    Containers,
    /// satellites, communication arrays, telescopes
    Objects,
}

impl TargetFilter {
    pub const ALL: [TargetFilter; 8] = [TargetFilter::All, TargetFilter::Ships, TargetFilter::Hostile, TargetFilter::Neutral, TargetFilter::Stations, TargetFilter::Bodies, TargetFilter::Containers, TargetFilter::Objects];

    pub fn name(self) -> &'static str {
        match self {
            TargetFilter::All => "All",
            TargetFilter::Ships => "Ships",
            TargetFilter::Hostile => "Hostile",
            TargetFilter::Neutral => "Neutral",
            TargetFilter::Stations => "Stations",
            TargetFilter::Bodies => "Bodies",
            TargetFilter::Containers => "Cargo",
            TargetFilter::Objects => "Objects",
        }
    }

    /// does it take in this (a body, or a ship / drone / container /
    /// missile by its id)?
    pub fn takes(self, e: Result<usize, u32>, model: &SystemModel, fleet: &Fleet, t: f64) -> bool {
        let ship = |id: u32| !is_drone(id) && !crate::weapons::is_crate(id) && !crate::weapons::is_missile(id) && !crate::objects::is_object(id);
        let hostile = |id: u32| fleet.npc(id).is_some_and(|n| n.alert_until > t);
        match (self, e) {
            (TargetFilter::All, _) => true,
            (TargetFilter::Ships, Err(id)) => ship(id),
            (TargetFilter::Hostile, Err(id)) => ship(id) && hostile(id),
            (TargetFilter::Neutral, Err(id)) => ship(id) && !hostile(id),
            (TargetFilter::Stations, Ok(i)) => model.bodies[i].kind == BodyKind::Station,
            (TargetFilter::Bodies, Ok(i)) => model.bodies[i].kind != BodyKind::Station,
            (TargetFilter::Containers, Err(id)) => crate::weapons::is_crate(id),
            (TargetFilter::Objects, Err(id)) => crate::objects::is_object(id),
            _ => false,
        }
    }
}

fn cycle_target(ship: &mut Ship, model: &SystemModel, fleet: &Fleet, t: f64, back: bool, msg: &mut Message) {
    let filter = ship.filter;
    let mut list = targets_in_range(ship, model, fleet, t);
    list.retain(|e| filter.takes(e.1, model, fleet, t));
    if list.is_empty() {
        msg.show(format!("Nothing in range to target ({}).", filter.name().to_lowercase()));
        return;
    }
    let cur: Option<Result<usize, u32>> = match (ship.target_ship, ship.target) {
        (Some(id), _) => Some(Err(id)),
        (None, Some(i)) => Some(Ok(i)),
        _ => None,
    };
    let at = cur.and_then(|c| list.iter().position(|e| e.1 == c));
    let n = list.len();
    let next = match (at, back) {
        (Some(k), false) => (k + 1) % n,
        (Some(k), true) => (k + n - 1) % n,
        (None, _) => 0,
    };
    match list[next].1 {
        Ok(i) => {
            ship.target = Some(i);
            ship.target_ship = None;
            msg.show(format!("Target: {}", model.bodies[i].name));
        }
        Err(id) => {
            select_ship(ship, fleet, id, msg);
        }
    }
}

/// Make NPC ship `id` the target.
pub fn select_ship(ship: &mut Ship, fleet: &Fleet, id: u32, msg: &mut Message) {
    if ship.target_ship == Some(id) {
        return;
    }
    ship.target_ship = Some(id);
    if is_drone(id) {
        msg.show(format!("Target: your drone {}", drone_index(id) + 1));
    } else if let Some(c) = ship.crates.iter().find(|c| c.id == id) {
        msg.show(format!("Target: a cargo {} ({} t of {})", if c.small { "crate" } else { "container" }, c.tons, crate::market::GOODS[c.good].to_lowercase()));
    } else if let Some(m) = ship.tracks.iter().find(|m| m.id == id) {
        msg.show(format!("Target: {} torpedo", crate::weapons::MISSILES[m.kind].name));
    } else if let Some(o) = ship.objects.iter().find(|o| o.id == id) {
        msg.show(format!("Target: {}, a {} ({})", o.name, o.kind.name(), crate::factions::FACTIONS[o.owner as usize].tag));
    } else if let Some(n) = fleet.npc(id) {
        msg.show(format!("Target: {} ({})", n.name, CLASSES[n.class].name));
    }
}

/// The body that speeds and directions of travel are measured against:
/// the target, or else the nearest body (relative to its size).
pub fn velocity_frame(model: &SystemModel, ship: &Ship, t: f64) -> usize {
    ship.target.unwrap_or_else(|| {
        (0..model.bodies.len())
            .min_by(|&a, &b| {
                let da = (model.state(a, t).0 - ship.pos).length() / model.bodies[a].radius;
                let db = (model.state(b, t).0 - ship.pos).length() / model.bodies[b].radius;
                da.partial_cmp(&db).unwrap()
            })
            .unwrap_or(0)
    })
}

/// Lower the time acceleration near stations and planets.
fn time_cap(model: &SystemModel, ship: &Ship, t: f64) -> f64 {
    let mut cap = *TIME_STEPS.last().unwrap();
    for (i, b) in model.bodies.iter().enumerate() {
        let d = (model.state(i, t).0 - ship.pos).length();
        match b.kind {
            BodyKind::Station if d < 20_000.0 => cap = cap.min(10.0),
            BodyKind::Station if d < 200_000.0 => cap = cap.min(100.0),
            _ if d < b.radius * 1.05 => cap = cap.min(10.0),
            _ if d < b.radius * 1.3 => cap = cap.min(100.0),
            _ if d < b.radius * 2.0 => cap = cap.min(1_000.0),
            _ => {}
        }
    }
    cap
}

/// Advance game time: gravity, thrust and collisions, in sub-steps.
pub fn physics(
    time: Res<Time>,
    model: Res<SystemModel>,
    mut ship: ResMut<Ship>,
    mut clock: ResMut<SimClock>,
    mut msg: ResMut<Message>,
    fleet: Res<Fleet>,
    missiles: Res<crate::weapons::Missiles>,
    guns: Res<crate::pds::Guns>,
    rail: Res<crate::railgun::Rail>,
    mut was_fighting: Local<bool>,
) {
    // (docked, held by the station: any rate)
    let cap = if ship.docked { *TIME_STEPS.last().unwrap() } else { time_cap(&model, &ship, clock.t) };
    // shooting breaking out anywhere in the system (missiles, gunfire,
    // slugs where there were none): time back to x1, once, so it isn't
    // missed; any rate may be picked again after
    let fighting = missiles.near(ship.pos, f64::INFINITY) || guns.near(ship.pos, f64::INFINITY) || rail.near(ship.pos, f64::INFINITY);
    if fighting && !*was_fighting {
        clock.wanted = 0;
    }
    *was_fighting = fighting;
    clock.missile_cap = false;
    // (the autopilot steers and thrusts in the physics steps, which stay
    // short whatever the rate, so it needs no limit of its own)
    clock.autopilot_cap = false;
    clock.cap = cap;
    clock.accel = if clock.paused { 0.0 } else { TIME_STEPS[clock.wanted].min(cap) };

    let span = (time.delta_secs() as f64).min(0.1) * clock.accel;
    if span <= 0.0 {
        return;
    }
    // the load doesn't change in flight
    let perf = ship.perf();
    let steps = (span / 1.0).ceil().clamp(1.0, 4000.0) as usize;
    let h = span / steps as f64;
    // (time dropped to x1 mid-frame: the rest of the frame's steps not
    // taken, so what it was dropped for is seen at x1)
    let mut halt = false;
    for _ in 0..steps {
        if halt {
            break;
        }
        clock.t += h;
        let t = clock.t;
        if ship.docked {
            // held by the docking latches, moving with the station
            let (p, v, q) = model.docked_pose(ship.station, ship.port.unwrap_or(0), t, CLASSES[ship.class].nose);
            ship.pos = p;
            ship.vel = v;
            ship.rot = q;
            continue;
        }
        let gravity = model.gravity(ship.pos, t);
        let mut a = gravity;
        let mut steered = false;
        ship.rcs = DVec3::ZERO;
        if let Some(mut d) = ship.docking {
            // the docking computer moves the ship with the attitude
            // thrusters, whichever way it points
            let fwd = ship.rot * DVec3::NEG_Z;
            let cmd = docking::command(&model, &d, ship.pos, ship.vel, fwd, t - h, CLASSES[ship.class].nose, perf.rcs);
            if clock.accel > 1.0 {
                slew(&mut ship, cmd.aim, h);
            }
            a += cmd.accel;
            ship.rcs = ship.rot.inverse() * crate::ships::thrust_share(cmd.accel, perf.rcs);
            ship.thrust = 0.0;
            steered = true;
            d.phase = cmd.phase;
            ship.docking = Some(d);
            if cmd.latched {
                let name = model.bodies[d.station].name.clone();
                ship.docking = None;
                ship.docked = true;
                ship.station = d.station;
                ship.port = Some(d.port);
                ship.target = Some(d.station);
                ship.target_ship = None;
                ship.rcs = DVec3::ZERO;
                clock.wanted = 0;
                msg.show(format!("Docked at {name}, port {} of {}.", d.port + 1, model.dock(d.station).ports.len()));
                continue;
            }
        }
        // a body the course runs into all the same (the autopilot's way
        // round it not enough), near enough that any nearer there would be
        // no steering round it by hand: the autopilot gives up, time back
        // to x1, the player told
        if let Some(ap) = ship.autopilot.filter(|ap| ap.phase == Phase::Approach) {
            if let Some((b, above)) = autopilot::impact(&model, ap.target, t - h, ship.pos, ship.vel, model.state(ap.target, t - h).0, perf.main) {
                ship.autopilot = None;
                ship.thrust = 0.0;
                clock.wanted = 0;
                clock.accel = 1.0;
                msg.show(format!("COURSE BLOCKED: {} dead ahead, {}. Cannot plot a way round. Navigation computer disengaging, you have the helm (time x1).", model.bodies[b].name, crate::hud::fmt_dist(above)));
            }
        }
        let forward = ship.rot * DVec3::NEG_Z;
        if let Some(mut ap) = ship.autopilot {
            // Thrust once the nose points the way wanted, the engines
            // gimballing the last few degrees: the main engine forwards, the
            // retros for small corrections.
            // (the ship's position is still the one from the start of the step)
            let cmd = autopilot::command(&model, &ap, ship.pos, ship.vel, t - h, ship.flip_secs(), perf.main);
            // turning round to brake: time to x1, once, to see it (any
            // rate may be picked again after)
            if cmd.braking && !ap.braking && ap.phase == Phase::Approach && clock.wanted > 0 {
                clock.wanted = 0;
                clock.accel = 1.0;
                halt = true;
                msg.show(format!("Navigation computer: turning round to brake for {} (time x1).", model.bodies[ap.target].name));
            }
            ap.braking = cmd.braking;
            ap.detour = cmd.detour;
            let forward = if clock.accel > 1.0 && cmd.accel.length() > 0.05 && cmd.aim != DVec3::ZERO {
                slew(&mut ship, cmd.aim, h);
                ship.rot * DVec3::NEG_Z
            } else {
                forward
            };
            let want = cmd.accel.length();
            let along = cmd.accel.dot(forward);
            let gimbal = GIMBAL.cos() * want;
            // leaving a station, first slide clear of it on the thrusters
            // if it stands between the ship and where it is going
            let near_st = model.nearest_station(ship.pos, t - h);
            let clear_of_station = if let Some(st) = near_st.filter(|&st| ap.target != st) {
                // (at the start of the step, as the ship's position is)
                let (sp, sv, _) = model.station_frame(st, t - h);
                let rel = ship.pos - sp;
                let to = (model.state(ap.target, t - h).0 - ship.pos).normalize_or_zero();
                let side = rel - to * rel.dot(to);
                let bound = model.dock(st).shape.radius as f64 + 40.0;
                let blocked = rel.dot(to) < 0.0 && side.length() < bound;
                if blocked || rel.length() < model.dock(st).shape.radius as f64 + 15.0 {
                    let away = if blocked {
                        side.try_normalize().unwrap_or_else(|| to.any_orthonormal_vector())
                    } else {
                        rel.normalize_or_zero()
                    };
                    let push = ((away * 25.0 - (ship.vel - sv)) / 1.5).clamp_length_max(perf.rcs);
                    a += push;
                    ship.rcs = ship.rot.inverse() * crate::ships::thrust_share(push, perf.rcs);
                    false
                } else {
                    true
                }
            } else {
                true
            };
            ship.thrust = if !clear_of_station {
                0.0
            } else if ap.phase == Phase::Orbit {
                // into orbit without turning: the engine (or the retros)
                // along the nose, the thrusters sideways
                let main = if along > 0.0 { along.min(perf.main) } else { -(-along).min(perf.retro) };
                let side = (cmd.accel - forward * along).clamp_length_max(perf.rcs);
                a += forward * main + side;
                ship.rcs = ship.rot.inverse() * crate::ships::thrust_share(side, perf.rcs);
                if along > 0.0 { main / perf.main.max(1e-6) } else { main / perf.retro.max(1e-6) }
            } else if want > 1e-6 && along > gimbal {
                a += cmd.accel * (perf.main / want).min(1.0);
                want.min(perf.main) / perf.main
            } else if want > 1e-6 && along < -gimbal && want < perf.retro * 2.0 {
                a += cmd.accel * (perf.retro / want).min(1.0);
                -want.min(perf.retro) / perf.retro
            } else {
                0.0
            };
            steered = true;
            let to_target = model.state(ap.target, t).0 - ship.pos;
            ap.status = match ap.phase {
                _ if !clear_of_station => "clearing the station",
                Phase::Approach if ap.detour.is_some() => "going round",
                Phase::Orbit => "entering orbit",
                _ if ship.thrust == 0.0 && want > 0.05 => "turning",
                _ if ship.thrust == 0.0 => "coasting",
                _ if cmd.accel.dot(to_target) > 0.0 => "accelerating",
                _ => "braking",
            };
            ship.autopilot = Some(ap);
            if cmd.done {
                let name = model.bodies[ap.target].name.clone();
                match (ap.phase, model.bodies[ap.target].kind) {
                    (Phase::Approach, BodyKind::Station) => {
                        ship.autopilot = None;
                        ship.thrust = 0.0;
                        clock.wanted = 0;
                        match choose_port(&model, ap.target, &ship, t) {
                            _ if crate::factions::refuses(&ship, &model, ap.target).is_some() => {
                                msg.show(crate::factions::refuses(&ship, &model, ap.target).unwrap_or_default());
                            }
                            Some(port) => {
                                ship.docking = Some(Docking::new(ap.target, port));
                                msg.show(format!("Navigation computer: at {name}, docking at port {}.", port + 1));
                            }
                            None => msg.show(format!("Navigation computer: no free docking port at {name}. Navigation computer off.")),
                        }
                    }
                    (Phase::Approach, _) => {
                        ap.phase = Phase::Orbit;
                        ship.autopilot = Some(ap);
                    }
                    (Phase::Orbit, _) => {
                        ship.autopilot = None;
                        ship.thrust = 0.0;
                        clock.wanted = 0;
                        // (going round facing away from it, as it arrived)
                        if ship.target == Some(ap.target) && ship.target_ship.is_none() {
                            ship.face = false;
                            ship.face_away = true;
                        }
                        msg.show(format!("Navigation computer: in orbit round {name}, facing away from it (time x1)."));
                    }
                }
            }
        }
        // facing (or away from) the target, time sped up: the nose kept
        // on it step by step (in orbit, it goes round faster than the ship
        // turns in real time)
        if !steered && (ship.face || ship.face_away) && clock.accel > 1.0 {
            if let Some((tp, _)) = target_state(&model, &fleet, &ship, t) {
                let to = (tp - ship.pos).normalize_or_zero();
                if to != DVec3::ZERO {
                    let to = if ship.face_away { -to } else { to };
                    slew(&mut ship, to, h);
                }
            }
        }
        if steered {
            // the autopilot has thrust already
        } else if ship.thrust > 0.0 && ship.hold.is_none() && ship.intercept.is_none() {
            a += forward * perf.main * ship.thrust;
        } else if ship.thrust < 0.0 {
            a += forward * perf.retro * ship.thrust;
        }
        // the thrusters by hand: sideways, and fore and aft with the
        // engine off
        if !steered && ship.push != DVec3::ZERO {
            let push = ship.push;
            a += ship.rot * push * perf.rcs;
            ship.rcs += push;
        }
        // holding station on the target: its speed matched, and the
        // offset from it kept (a critically damped pull, the thrusters and
        // engine together pushing any way, as hard as the engine can)
        if let Some(mut ic) = ship.intercept.clone() {
            // intercepting: burning the way the plan says (the nose turned
            // to it, the main engine once lined up; the thrusters and
            // engine together the last few m/s), coming alongside, and
            // there holding station
            match target_state(&model, &fleet, &ship, t).filter(|_| ship.target_ship == Some(ic.id)) {
                Some((tp, tv)) => {
                    let u = ship.vel - tv;
                    let goal = ic.keep.map(|keep| pursuit_point(ship.pos, tp, keep));
                    let mut p = match goal {
                        Some(g) => crate::autopilot::plan(g - ship.pos, u, perf.main * 0.8, 0.0),
                        None => crate::autopilot::plan(tp - ship.pos, u, perf.main * 0.8, ALONGSIDE),
                    };
                    // a body in the way, or on the course: for a point off
                    // its edge instead, keeping the speed for the whole way
                    // (no braking there)
                    let detour = crate::autopilot::avoid(&model, t, ship.pos, ship.vel, tp);
                    if let Some((_, w, cv)) = detour {
                        let past = (tp - w).length();
                        p = crate::autopilot::plan(w - ship.pos, ship.vel - cv, perf.main * 0.8, -past);
                    }
                    if let (Some(g), None, true) = (goal, detour, p.dv <= HOLD_RCS * 3.0) {
                        // pursuing, near where it should be: kept there (a
                        // critically damped pull, as holding station)
                        const TAU: f64 = 4.0;
                        let dp = ship.pos - g;
                        let want = -u * (2.0 / TAU) - dp / (TAU * TAU);
                        let push = want.clamp_length_max(perf.main.min(u.length() / h + dp.length() / (h * h)));
                        a += push;
                        ship.rcs = ship.rot.inverse() * crate::ships::thrust_share(push, perf.rcs);
                        ship.thrust = 0.0;
                        ic.status = "on station";
                    } else if goal.is_none() && detour.is_none() && p.dist <= 0.0 && u.length() < HOLD_RCS {
                        ship.intercept = None;
                        ship.hold = Some(ship.pos - tp);
                        ship.hold_matched = true;
                        ship.thrust = 0.0;
                        clock.wanted = 0;
                        msg.show("Navigation computer: alongside the target, holding station (time x1).");
                    } else if p.dv <= HOLD_RCS {
                        // (the small change left, to the speed planned, on
                        // the thrusters: anything more, it turns and burns)
                        let push = p.aim * perf.rcs.max(0.5).min(p.dv / h);
                        a += push;
                        ship.rcs = ship.rot.inverse() * crate::ships::thrust_share(push, perf.rcs);
                        ship.thrust = 0.0;
                        ic.status = "closing";
                    } else {
                        if clock.accel > 1.0 {
                            slew(&mut ship, p.aim, h);
                        }
                        let fwd = ship.rot * DVec3::NEG_Z;
                        if fwd.dot(p.aim) > 0.985 {
                            a += fwd * perf.main.min(p.dv / h);
                            ship.thrust = 1.0;
                            ic.status = if detour.is_some() { "steering round" } else if p.braking { "braking" } else { "burning" };
                        } else {
                            ship.thrust = 0.0;
                            ic.status = if p.braking { "turning to brake" } else { "turning" };
                        }
                    }
                    if ship.intercept.is_some() {
                        ship.intercept = Some(ic);
                    }
                }
                None => ship.intercept = None,
            }
        } else if let (Some(_), false) = (ship.hold, ship.hold_matched) {
            // matching its speed first: the main engine, the nose turned
            // into it (the tail into the relative motion), burning once
            // lined up; the thrusters the last few m/s. Matched, the
            // station to hold is where the ship is then.
            match target_state(&model, &fleet, &ship, t) {
                Some((tp, tv)) => {
                    let dv = ship.vel - tv;
                    let need = -dv;
                    // (near enough: holding station follows the rest, even
                    // of a target manoeuvring harder than the ship can)
                    if dv.length() < HOLD_RCS {
                        ship.hold_matched = true;
                        ship.hold = Some(ship.pos - tp);
                        ship.thrust = 0.0;
                        msg.show("Navigation computer: speed matched, holding station.");
                    } else {
                        if clock.accel > 1.0 {
                            slew(&mut ship, need.normalize(), h);
                        }
                        let fwd = ship.rot * DVec3::NEG_Z;
                        if fwd.dot(need.normalize()) > 0.985 {
                            a += fwd * perf.main.min(dv.length() / h);
                            ship.thrust = 1.0;
                        } else {
                            ship.thrust = 0.0;
                        }
                    }
                }
                None => ship.hold = None,
            }
        } else if let Some(off) = ship.hold {
            match target_state(&model, &fleet, &ship, t) {
                Some((tp, tv)) => {
                    const TAU: f64 = 4.0;
                    let dv = ship.vel - tv;
                    let dp = ship.pos - (tp + off);
                    let want = -dv * (2.0 / TAU) - dp / (TAU * TAU);
                    // (and no faster than it can do in this step; the
                    // thrusters seen puffing)
                    let push = want.clamp_length_max(perf.main.min(dv.length() / h + dp.length() / (h * h)));
                    a += push;
                    ship.rcs = ship.rot.inverse() * crate::ships::thrust_share(push, perf.rcs);
                }
                None => ship.hold = None,
            }
        }
        // fuel: the engine and the thrusters burn it for all they push
        // (and turn), a little at a time; dry, they can't push at all
        // (Ship::perf)
        let pushed = (a - gravity).length() + ship.torque.length().min(perf.ang) / perf.ang.max(1e-6) * perf.rcs;
        if pushed > 0.0 && ship.fuel > 0.0 {
            ship.fuel = (ship.fuel - (pushed * h * ship.fit.fuel_k() * crate::ships::fuel_mass_k(ship.mass()) / FUEL_DV) as f32).max(0.0);
            if ship.fuel <= 0.0 {
                msg.show("Out of fuel: the engine and thrusters are dead. Pump fuel from the hold (Ship screen, I).");
                // (time back to x1, so it isn't missed)
                clock.wanted = 0;
            }
        }
        ship.vel += a * h;
        let v = ship.vel;
        ship.pos += v * h;

        // the station is solid: a bump stops the ship, a hit wrecks it
        let closing_in = matches!(ship.docking, Some(d) if d.phase == docking::Phase::CloseIn);
        // (a wreck already: its pieces fly on)
        let whole = ship.wrecked.is_none();
        if let Some(st) = model.nearest_station(ship.pos, t).filter(|_| !closing_in && whole) {
            let (sp, sv, sq) = model.station_frame(st, t);
            if (ship.pos - sp).length() < model.dock(st).shape.radius as f64 + 12.0 {
                let sun = model.sun_at_station(st, t);
                for &(z, r) in &CLASSES[ship.class].spheres {
                    let at = ship.pos + ship.rot * DVec3::new(0.0, 0.0, z);
                    let local = (sq.inverse() * (at - sp)).as_vec3();
                    let Some((n, depth)) = model.dock(st).shape.contact(local, r, sun) else {
                        continue;
                    };
                    let n = sq * n.as_dvec3();
                    let rel = ship.vel - sv;
                    let into = -rel.dot(n);
                    // at a free port's mouth, coming in: a slow one docks
                    let dock = model.dock(st);
                    // (a station that refuses the player: its ports shut)
                    let open = crate::factions::refuses(&ship, &model, st).is_none();
                    let port = (0..dock.ports.len()).filter(|&i| open && dock.occupied.get(i).is_none_or(|o| o.is_none())).find(|&i| (model.port_frame(st, i, t).0 - at).length() < PORT_REACH);
                    let name = model.bodies[st].name.clone();
                    if let (Some(i), true) = (port, into > 0.05 && into <= PORT_SPEED) {
                        ship.docked = true;
                        ship.station = st;
                        ship.port = Some(i);
                        ship.docking = None;
                        ship.autopilot = None;
                        ship.intercept = None;
                        ship.hold = None;
                        ship.thrust = 0.0;
                        ship.target = Some(st);
                        ship.target_ship = None;
                        ship.rcs = DVec3::ZERO;
                        clock.wanted = 0;
                        msg.show(format!("Docked at {name}, port {} of {}.", i + 1, dock.ports.len()));
                    } else {
                        // into the station: a touch stops it; faster, it
                        // bounces off and the hull takes it (collide.rs)
                        ship.pos += n * depth as f64;
                        if into > CRASH_SPEED {
                            let dv = into * (1.0 + crate::collide::BOUNCE);
                            ship.vel += n * dv;
                            ship.bumps.push((into, dv, at, name));
                        } else if into > 0.0 {
                            ship.vel += n * into;
                        }
                    }
                    break;
                }
            }
        }
        if ship.docked {
            break;
        }

        for (i, b) in model.bodies.iter().enumerate() {
            if b.kind == BodyKind::Station {
                continue;
            }
            if whole && crate::world::inside(&model, i, ship.pos, t) {
                // into a world: wrecked on it, coming to rest with it
                let name = b.name.clone();
                lost(&mut ship, &format!("a crash into {name}"));
                ship.vel = model.state(i, t).1;
                break;
            }
        }
        if ship.docked {
            break;
        }
    }
}

/// L: dock at the nearest port of the station, or undock.
pub fn docking(
    keys: Res<ButtonInput<KeyCode>>,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    mut ship: ResMut<Ship>,
    mut msg: ResMut<Message>,
    drones: Res<crate::drone::Drones>,
) {
    if !keys.just_pressed(KeyCode::KeyL) {
        return;
    }
    if !ship.docked && ship.docking.is_none() && drones.any_out() {
        msg.show("Wait for the drones to come back aboard before docking (or make them inactive).");
        return;
    }
    let t = clock.t;
    if ship.docked {
        undock(&model, t, &mut ship, &mut msg);
        return;
    }
    if ship.docking.take().is_some() {
        msg.show("Docking cancelled.");
        return;
    }
    // the station targeted, or else the nearest
    let st = ship.target.filter(|&i| ship.target_ship.is_none() && model.bodies[i].kind == BodyKind::Station).or_else(|| model.nearest_station(ship.pos, t));
    let Some(st) = st else {
        msg.show("There is no station in this system.");
        return;
    };
    let (sp, sv, _) = model.station_frame(st, t);
    let name = model.bodies[st].name.clone();
    let d = (sp - ship.pos).length();
    let s = (sv - ship.vel).length();
    if d > DOCK_RANGE {
        msg.show(format!("Too far from {name} to dock ({:.1} km).", d / 1000.0));
    } else if s > DOCK_SPEED {
        msg.show(format!("Too fast to dock ({s:.0} m/s). Hold V to match speed."));
    } else if model.dock(st).ports.is_empty() {
        msg.show(format!("{name} has no free docking port."));
    } else if let Some(why) = crate::factions::refuses(&ship, &model, st) {
        msg.show(why);
    } else if let Some(port) = choose_port(&model, st, &ship, t) {
        ship.autopilot = None;
        ship.docking = Some(Docking::new(st, port));
        ship.target = Some(st);
        ship.target_ship = None;
        msg.show(format!("Docking at {name}, port {} (L again to cancel).", port + 1));
    } else {
        msg.show(format!("No free docking port at {name}: all {} are taken. Wait for one to free up.", model.dock(st).ports.len()));
    }
}

/// The latches let go and springs push the ship gently back off its port.
pub fn undock(model: &SystemModel, t: f64, ship: &mut Ship, msg: &mut Message) {
    let (_, sv, q) = model.station_frame(ship.station, t);
    let port = model.dock(ship.station).ports[ship.port.unwrap_or(0)];
    ship.docked = false;
    ship.port = None;
    ship.engine_on = true;
    ship.vel = sv + q * port.dir.as_dvec3() * UNDOCK_SPEED;
    ship.spin = DVec3::ZERO;
    msg.show(format!("Undocked from {}.", model.bodies[ship.station].name));
}

/// N: next destination in range; J: jump there.
#[allow(clippy::too_many_arguments)]
pub fn hyperspace(
    keys: Res<ButtonInput<KeyCode>>,
    galaxy: Res<Galaxy>,
    mut model: ResMut<SystemModel>,
    mut clock: ResMut<SimClock>,
    mut ship: ResMut<Ship>,
    mut msg: ResMut<Message>,
    mut seq: ResMut<crate::jump_fx::JumpSeq>,
    mut fleet: ResMut<crate::npc::Fleet>,
    mut commands: Commands,
    old: Query<Entity, With<SystemEntity>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut world_mats: ResMut<Assets<world::WorldMaterial>>,
    mut atmo_mats: ResMut<Assets<world::AtmosphereMaterial>>,
    mut images: ResMut<Assets<Image>>,
    drones: Res<crate::drone::Drones>,
) {
    // the fall is complete: jump, and cut to the new system, where the
    // star rushes in
    if let Some(dest) = seq.ready() {
        fleet.leave_system(&model, clock.t);
        let new = jump(&galaxy, &model, dest, &mut ship, &mut clock, &mut msg, &mut commands, &old, &mut meshes, &mut materials, &mut world_mats, &mut atmo_mats, &mut images);
        *model = new;
        crate::npc::enter_system(&mut fleet, &mut model, &ship, clock.t, &mut commands, &mut meshes, &mut materials, &mut images);
        seq.stage = crate::jump_fx::Stage::Arrive;
        seq.t = 0.0;
        return;
    }
    let near = galaxy::neighbours(&galaxy.systems, model.index, ship.jump_range());
    if keys.just_pressed(KeyCode::KeyN) && !near.is_empty() {
        let cur = near.iter().position(|n| Some(n.0) == ship.jump_dest);
        ship.jump_dest = Some(near[cur.map_or(0, |c| (c + 1) % near.len())].0);
    }
    if seq.busy() {
        return;
    }
    let t = clock.t;
    // warming up: J again calls it off; warm, the jump goes (if it still
    // can: the checks again)
    if let Some((dest, ready, _)) = ship.jump_warm {
        if keys.just_pressed(KeyCode::KeyJ) {
            ship.jump_warm = None;
            msg.show("Jump called off: the drive winds down.");
            return;
        }
        if t < ready {
            return;
        }
        // warm: the jump goes if the ship still can (no longer clear, it is
        // called off: a drive can't be held warm)
        ship.jump_warm = None;
        if let Err(why) = can_reach(&galaxy, &model, &ship, dest).and_then(|_| clear_to_jump(&model, &ship, &drones, t)) {
            msg.show(format!("Jump called off: {why}"));
            return;
        }
        ship.autopilot = None;
        ship.docking = None;
        clock.wanted = 0;
        seq.stage = crate::jump_fx::Stage::Collapse(dest);
        seq.t = 0.0;
        msg.show(format!("Jump drive engaged: {}.", galaxy.systems[dest].name));
        return;
    }
    if !keys.just_pressed(KeyCode::KeyJ) {
        return;
    }
    let Some(dest) = ship.jump_dest else {
        msg.show("No destination in range.");
        return;
    };
    // (only clear: out of port, its drones aboard, clear of everything, so
    // a ship can't warm up in safety and slip away)
    if let Err(why) = jump_ready(&galaxy, &model, &ship, &drones, dest, t) {
        msg.show(why);
        return;
    }
    // a damaged drive may not wind up
    let h = ship.health.of(Kind::JumpDrive, 0);
    if crate::systems::fails(h, crate::systems::roll()) {
        msg.show(if h <= 0.0 { "The jump drive is wrecked: it won't wind up.".to_string() } else { format!("The jump drive failed to wind up ({:.0}%): try again.", h * 100.0) });
        return;
    }
    // the drive warms up; the jump comes when it is ready
    let warm = crate::modules::drive_warmup(ship.fit.mk(Kind::JumpDrive));
    ship.jump_warm = Some((dest, t + warm, t));
    msg.show(format!("Jump drive warming up: {} in {warm:.0} s (J again to call it off).", galaxy.systems[dest].name));
}

/// Whether the ship can jump to `dest` now, or why not.
/// Whether the ship can start its drive warming up for `dest` now: the
/// drive can take it there, and it is clear to jump.
pub fn jump_ready(galaxy: &Galaxy, model: &SystemModel, ship: &Ship, drones: &crate::drone::Drones, dest: usize, t: f64) -> Result<(), String> {
    can_reach(galaxy, model, ship, dest).and_then(|_| clear_to_jump(model, ship, drones, t))
}

/// Whether the drive can take the ship to `dest` at all (fitted, in
/// range, the fuel for it), or why not.
fn can_reach(galaxy: &Galaxy, model: &SystemModel, ship: &Ship, dest: usize) -> Result<(), String> {
    if !ship.fit.has(Kind::JumpDrive) {
        return Err("No jump drive fitted: a shipyard can fit one (Upgrades).".into());
    }
    let ly = galaxy.systems[dest].pos.distance(galaxy.systems[model.index].pos);
    if ly > ship.jump_range() {
        return Err(format!("{} is out of the drive's range.", galaxy.systems[dest].name));
    }
    let fuel = ship.jump_fuel(ly);
    if fuel > ship.fuel {
        return Err(format!("Not enough fuel ({fuel:.1} t needed)."));
    }
    Ok(())
}

/// Whether the ship is clear to jump this moment (undocked, its drones
/// aboard, clear of everything), or what holds it.
fn clear_to_jump(model: &SystemModel, ship: &Ship, drones: &crate::drone::Drones, t: f64) -> Result<(), String> {
    if drones.any_out() {
        return Err("Wait for the drones to come back aboard before jumping (or make them inactive).".into());
    }
    if ship.docked {
        return Err("Launch first (L).".into());
    }
    for (i, b) in model.bodies.iter().enumerate() {
        let limit = match b.kind {
            BodyKind::Star => model.standoff(i) * 10.0,
            BodyKind::Planet => b.radius * 3.0,
            BodyKind::Moon | BodyKind::Asteroid => b.radius * 2.0,
            BodyKind::Station => 50_000.0,
        };
        if (model.state(i, t).0 - ship.pos).length() < limit {
            return Err(format!("Too close to {} to jump.", b.name));
        }
    }
    Ok(())
}

/// Jump to system `dest`: pay the fuel, load the system, and arrive near
/// its inhabited planet, facing it.
#[allow(clippy::too_many_arguments)]
/// Where a jump into system `model` ends at game time `t` (the jump
/// point: every ship's jump into the system ends round it), and how fast
/// it leaves a ship going. (The raiders lie in wait here.)
pub fn arrival_point(model: &SystemModel, t: f64) -> (DVec3, DVec3) {
    let mut parent = model.hub.and_then(|h| model.bodies[h].orbit).map_or(1.min(model.bodies.len() - 1), |o| o.parent);
    // (the planet going round the star: a moon's planet)
    while let Some(o) = model.bodies[parent].orbit {
        if o.parent >= model.bodies.len() || model.bodies[o.parent].kind == BodyKind::Star {
            break;
        }
        parent = o.parent;
    }
    // the jump point: on the station's planet's own orbit, 60 degrees ahead
    // of it (where the star's pull and the planet's balance): it goes
    // round the star with the planet, so a ship come out of a jump there
    // stays there, coasting (waiting for the traffic coming in, with no
    // fuel spent), and the way in to the station is the same length
    // always, never past the star
    let (pp, pv) = model.state(parent, t);
    let (pp, pv) = if pp.length() < 1.0 {
        // (no planet to go by: a point well out from the star)
        let r = model.standoff(0) * ARRIVAL_STAR_RADII;
        (DVec3::X * r, DVec3::NEG_Z * (model.info.central_mu() / r).sqrt())
    } else {
        (pp, pv)
    };
    let n = pp.cross(pv).normalize_or(DVec3::Y);
    let q = DQuat::from_axis_angle(n, std::f64::consts::FRAC_PI_3);
    (q * pp, q * pv)
}

/// Ships come out of a jump within this of the jump point, m: any two
/// there within the sensors' reach of each other.
pub const JUMP_SPREAD: (f64, f64) = (20_000.0, 140_000.0);

/// Where a ship comes out of a jump (`seed` picking where, round the jump
/// point), and how fast: the jump point's speed.
pub fn arrival_spot(model: &SystemModel, t: f64, seed: u64) -> (DVec3, DVec3) {
    let (p, v) = arrival_point(model, t);
    let mut rng = crate::rng::Rng::new(seed);
    let dir = loop {
        let d = DVec3::new(rng.range(-1.0, 1.0), rng.range(-0.3, 0.3), rng.range(-1.0, 1.0));
        if d.length_squared() > 0.01 && d.length_squared() <= 1.0 {
            break d.normalize();
        }
    };
    // (round the point at the same distance from the star, ahead of it,
    // behind or off its plane, never in or out: a ship there goes round
    // with it, keeping its place by it; in or out, it would drift off)
    let r = p.length();
    let radial = p / r.max(1.0);
    let side = (dir - radial * dir.dot(radial)).normalize_or(v.normalize_or(DVec3::Z));
    let at = (p + side * rng.range(JUMP_SPREAD.0, JUMP_SPREAD.1)).normalize() * r;
    // (going round the star as the point does, about the same axis)
    let n = p.cross(v).normalize_or(DVec3::Y);
    let w = v.length() / r.max(1.0);
    (at, n.cross(at) * w)
}

fn jump(
    galaxy: &Galaxy,
    model: &SystemModel,
    dest: usize,
    ship: &mut Ship,
    clock: &mut SimClock,
    msg: &mut Message,
    commands: &mut Commands,
    old: &Query<Entity, With<SystemEntity>>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    world_mats: &mut Assets<world::WorldMaterial>,
    atmo_mats: &mut Assets<world::AtmosphereMaterial>,
    images: &mut Assets<Image>,
) -> SystemModel {
    let t = clock.t;
    let ly = galaxy.systems[dest].pos.distance(galaxy.systems[model.index].pos);
    ship.fuel = (ship.fuel - ship.jump_fuel(ly)).max(0.0);
    ship.run.ly += ly;
    let new = world::load_system(commands, galaxy, dest, old, meshes, materials, world_mats, atmo_mats, images);
    let (pos, vel) = arrival_spot(&new, t, t.to_bits() ^ dest as u64);
    let out = pos.normalize_or(DVec3::X);
    ship.pos = pos;
    ship.vel = vel;
    ship.rot = DQuat::from_rotation_arc(DVec3::NEG_Z, -out);
    ship.spin = DVec3::ZERO;
    ship.autopilot = None;
    ship.docking = None;
    ship.target_ship = None;
    // arriving somewhere new, time runs at its normal rate again
    clock.wanted = 0;
    clock.accel = 1.0;
    ship.target = new.hub;
    ship.target_ship = None;
    // (no next destination until the player picks one)
    ship.jump_dest = None;
    msg.show(format!("Arrived in {}, at its jump point.", galaxy.systems[dest].name));
    new
}

/// Floating origin: put every visual at its position relative to the ship.
pub fn place_visuals(
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    ship: Res<Ship>,
    mut bodies: Query<
        (&BodyVisual, &mut Transform, &mut Visibility, Has<world::PointStar>),
        (Without<ShipCamera>, Without<StarLight>),
    >,
    mut lights: Query<(&StarLight, &mut Transform, &mut DirectionalLight), (Without<BodyVisual>, Without<ShipCamera>)>,
    mut ambient: ResMut<GlobalAmbientLight>,
    seq: Res<crate::jump_fx::JumpSeq>,
) {
    // just after a jump the star is drawn further off, rushing in
    let star_far = seq.star_distance_factor();
    let t = clock.t;
    for (bv, mut tr, mut vis, point) in bodies.iter_mut() {
        if bv.0 >= model.bodies.len() {
            continue;
        }
        let (p, _) = model.state(bv.0, t);
        let rel = if model.bodies[bv.0].kind == BodyKind::Star { (p - ship.pos) * star_far } else { p - ship.pos };
        tr.translation = rel.as_vec3();
        if point {
            // a neutron star: never smaller than a bright point
            tr.scale = Vec3::splat((model.bodies[bv.0].radius as f32).max(rel.length() as f32 * world::POINT_STAR));
        }
        if model.bodies[bv.0].kind == BodyKind::Station {
            *vis = Visibility::Inherited;
            tr.rotation = model.station_frame(bv.0, t).2.as_quat();
        }
    }
    // starlight: each star's from where it is, coloured as it is, the
    // daylight shared between them by how much of each reaches the ship
    let stars: Vec<(DVec3, &crate::galaxy::StarInfo)> = model
        .stars()
        .map(|i| (model.state(i, t).0, model.star_info(i)))
        .collect();
    let flux: Vec<f64> = stars.iter().map(|(p, s)| s.lum as f64 / (p - ship.pos).length_squared().max(1.0)).collect();
    let total: f64 = flux.iter().sum::<f64>().max(1e-300);
    for (sl, mut tr, mut light) in lights.iter_mut() {
        let Some((p, s)) = stars.get(sl.0) else {
            light.illuminance = 0.0;
            continue;
        };
        let dir = (ship.pos - *p).normalize_or_zero().as_vec3();
        if dir != Vec3::ZERO {
            *tr = Transform::default().looking_to(dir, Vec3::Y);
        }
        let share = (flux[sl.0] / total) as f32;
        light.illuminance = world::DAYLIGHT * world::star_brightness(s.lum) * share;
        light.color = world::light_colour(s.color);
    }
    // the shadows a little lit by the main star's colour
    let c = model.info.star.color;
    let want = Color::srgb(0.6 + 0.4 * c[0], 0.6 + 0.4 * c[1], 0.6 + 0.4 * c[2]);
    if ambient.color != want {
        ambient.color = want;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ship come out of a jump coasts along with the jump point (it is on
    /// a free orbit of the star): six hours on, under gravity alone (the
    /// planets nudging it a little), it is still well within the sensors'
    /// reach of it; and every arrival is.
    #[test]
    fn arrivals_stay_with_the_jump_point() {
        let g = crate::galaxy::generate_galaxy(crate::galaxy::GALAXY_SEED);
        // (single stars and binaries both: a binary's planets far enough
        // out that the pair pulls as one)
        let binary = |i: &usize| crate::galaxy::generate_system(&g.systems[*i]).companion.is_some();
        let picks: Vec<usize> = [g.start, (g.start + 7) % g.systems.len(), (g.start + 31) % g.systems.len()].into_iter().chain((0..g.systems.len()).filter(binary).take(4)).collect();
        for sys in picks {
            let model = SystemModel::new(&g, sys);
            for seed in 0..20u64 {
                let (p, _) = arrival_spot(&model, 1000.0, seed);
                let (jp, _) = arrival_point(&model, 1000.0);
                assert!((p - jp).length() <= JUMP_SPREAD.1 + 1.0);
            }
            let (mut p, mut v) = arrival_spot(&model, 0.0, 3);
            let h = 5.0;
            let mut t = 0.0;
            while t < 6.0 * 3600.0 {
                v += model.gravity(p, t) * h;
                p += v * h;
                t += h;
            }
            let (jp, _) = arrival_point(&model, t);
            assert!((p - jp).length() < crate::npc::SENSOR_RANGE, "system {sys}: {:.0} km off after a day", (p - jp).length() / 1000.0);
        }
    }

    /// For now the player starts able to buy any ship outright.
    /// What the hold cost: bought at two prices, sold in part at the
    /// average; mined goods cost nothing; emptied, nothing.
    #[test]
    fn hold_keeps_what_it_cost() {
        let g = crate::galaxy::generate_galaxy(crate::galaxy::GALAXY_SEED);
        let model = SystemModel::new(&g, g.start);
        let mut ship = new_ship(&g, &model, 0.0);
        ship.cargo = [0; crate::market::N_GOODS];
        ship.paid = [0; crate::market::N_GOODS];
        ship.bought(0, 2, 20);
        ship.bought(0, 2, 40);
        assert_eq!(ship.paid_per_t(0), Some(15.0));
        assert_eq!(ship.take_out(0, 1), 15);
        assert_eq!(ship.paid[0], 45);
        ship.bought(3, 2, 0);
        assert_eq!(ship.take_out(3, 1), 0);
        ship.take_out(0, 3);
        assert_eq!((ship.cargo[0], ship.paid[0]), (0, 0));
    }

    #[test]
    fn can_afford_any_ship() {
        assert_eq!(CLASSES[crate::ships::start_class()].name, "Sokol");
        assert_eq!(CLASSES[crate::ships::start_class()].external_slots(), 3);
        let dearest = CLASSES.iter().map(|c| c.price()).max().unwrap();
        assert!(START_CREDITS >= dearest, "{START_CREDITS} < {dearest}");
    }
}

/// The main engine off (W and S on the thrusters) or on: 0, or a click
/// on the engines in the Systems window.
pub fn switch_engine(ship: &mut Ship, msg: &mut Message) {
    if ship.docked {
        msg.show("The main engine comes on when you undock.");
    } else {
        ship.engine_on = !ship.engine_on;
        msg.show(if ship.engine_on { "Main engine on." } else { "Main engine off: W and S push on the thrusters." });
    }
}

/// The headlights on or off: 9, or a click on them in the Systems window.
pub fn switch_lights(ship: &mut Ship, msg: &mut Message) {
    ship.lights = !ship.lights;
    msg.show(if ship.lights { "Headlights on." } else { "Headlights off." });
}
