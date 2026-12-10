//! Missiles: homing missiles fired from a missile bay (modules.rs), at a
//! ship locked with the targeting computer.
//!
//! Three types, each dearer than the last: better accuracy, a stronger
//! engine and more fuel, a bigger warhead. A missile is thrown clear of
//! the bay sideways, then lights its engine and flies itself: each step
//! it works out when, burning flat out, it would meet the target (going
//! on as it is), and points its thrust there, so it hits at full speed.
//! It aims a little off the target's middle, more so the less accurate it
//! is, so cheap ones miss more often. A hit takes the warhead over the
//! hull's strength off the target's hull; at nothing it breaks up: a
//! white blast, then its capsule, engines and spine tumbling apart, and
//! some of its containers if it carried any.
//!
//! All in game time, sub-stepped; while missiles fly, time runs at most
//! ten times faster.

use crate::player::{Message, ShipCamera, SimClock, Ship};
use crate::rng::Rng;
use crate::ship_model::{Glow, MainPlume, RcsPuff};
use crate::ships::{CLASSES, Design};
use crate::world::{BodyKind, SystemEntity, SystemModel};
use bevy::light::NotShadowCaster;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;

pub const N_MISSILES: usize = 3;
/// tubes in a bay, and the most bays a ship carries
pub const SLOTS: usize = 8;
pub const MAX_BAYS: usize = 6;
/// real seconds a lock takes
pub const LOCK_SECS: f32 = 2.0;
/// a lock is kept within this range, m
pub const LOCK_RANGE: f64 = crate::npc::SENSOR_RANGE;
/// thrown clear of the bay this fast, for this long before the engine
/// lights, m/s and s
const EJECT_SPEED: f64 = 12.0;
const EJECT_SECS: f64 = 1.5;
/// how fast a missile's nose turns to its course, rad/s
const TURN_RATE: f64 = 3.0;
/// sub-step, s
const STEP: f64 = 0.02;
/// its target gone this long, it blows itself up, s
const COAST_SECS: f64 = 5.0;
/// missiles' ids among the things that can be targeted (ships have
/// theirs from 0, the drone the very last)
pub const MISSILE_IDS: u32 = 0xF000_0000;

pub fn is_missile(id: u32) -> bool {
    (MISSILE_IDS..crate::player::DRONE_ID - 16).contains(&id)
}

/// cargo containers' ids among the things that can be targeted
pub const CRATE_IDS: u32 = 0xE000_0000;

pub fn is_crate(id: u32) -> bool {
    (CRATE_IDS..MISSILE_IDS).contains(&id)
}

/// Cargo adrift (from a wreck, or jettisoned): a container off a
/// freighter's racks (up to `CONTAINER_T` t) or a small ship's 1 t crate,
/// of one good, to be fetched by a drone.
#[derive(Component)]
pub struct Crate {
    pub id: u32,
    pub good: usize,
    pub tons: u32,
    /// a small ship's crate (not a container)
    pub small: bool,
}

/// A container as the targeting computer sees it.
#[derive(Clone, Debug)]
pub struct CrateTrack {
    pub id: u32,
    pub pos: DVec3,
    pub vel: DVec3,
    /// its attitude (long along its Z)
    pub rot: DQuat,
    pub good: usize,
    pub tons: u32,
    pub small: bool,
}

/// A drone has hold of this piece: it stops tumbling.
/// A container a drone has taken hold of (which drone): carried in its
/// legs, no longer drifting (drone.rs places it).
#[derive(Component)]
pub struct HeldBy(pub usize);

pub fn hold_still(d: &mut Debris) {
    d.spin = DVec3::ZERO;
}

/// A container let go of: adrift from `pos` at `vel` (game time `t`),
/// lying as `rot`, still.
pub fn set_adrift(d: &mut Debris, pos: DVec3, vel: DVec3, rot: DQuat, t: f64) {
    d.pos = pos;
    d.vel = vel;
    d.rot = rot;
    d.t = t;
    d.spin = DVec3::ZERO;
}

/// For testing: a container to put this far ahead of the ship.
#[derive(Resource, Default)]
pub struct DevCrate(pub Option<f64>);

/// For testing: a ship to bring down, as if the player had (a raider
/// after another ship, when set to u32::MAX).
#[derive(Resource, Default)]
pub struct DevKill(pub Option<u32>);

#[allow(clippy::too_many_arguments)]
pub fn dev_kill(mut fx: Fx, clock: Res<SimClock>, mut ship: ResMut<Ship>, mut fleet: ResMut<crate::npc::Fleet>, mut model: ResMut<SystemModel>, mut msg: ResMut<Message>, mut req: ResMut<DevKill>) {
    let Some(id) = req.0.take() else { return };
    let id = if id == u32::MAX {
        match fleet.positions().map(|p| p.0).find(|&i| fleet.prey_of(i).is_some()) {
            Some(i) => i,
            None => return,
        }
    } else {
        id
    };
    let mut rng = Rng::new(7);
    let at = fleet.state(id).map_or(DVec3::ZERO, |s| s.0);
    hit_npc(&mut fx, &mut fleet, &mut model, &mut ship, &mut msg, &mut rng, id, 1e6, at, clock.t, Side::Player, false);
}

/// For testing: put a container ahead of the ship, drifting with it.
pub fn dev_crate(mut fx: Fx, clock: Res<SimClock>, ship: Res<Ship>, mut req: ResMut<DevCrate>, mut made: Local<u32>) {
    let Some(d) = req.0.take() else { return };
    // (each its own, a little to the side of the last)
    *made += 1;
    let pos = ship.pos + ship.rot * DVec3::new((*made as f64 - 1.0) * 30.0, 0.0, -d);
    let e = fx
        .commands
        .spawn((
            Transform::default(),
            Visibility::Inherited,
            Debris { pos, t: clock.t, vel: ship.vel, rot: ship.rot, spin: DVec3::new(0.05, 0.1, 0.02), radius: 2.0 },
            SystemEntity,
            Crate { id: CRATE_IDS + *made, good: 1, tons: crate::ships::CONTAINER_T, small: false },
        ))
        .id();
    let Fx { commands, meshes, materials, images, .. } = &mut fx;
    crate::ship_model::build_container(commands, e, meshes, materials, images, 2);
}

/// Keep the ship's list of the containers adrift.
pub fn track_crates(clock: Res<SimClock>, mut ship: ResMut<Ship>, crates: Query<(&Debris, &Crate)>) {
    ship.crates = crates.iter().map(|(d, c)| CrateTrack { id: c.id, pos: d.pos + d.vel * (clock.t - d.t), vel: d.vel, rot: d.rot, good: c.good, tons: c.tons, small: c.small }).collect();
    if ship.target_ship.is_some_and(|id| is_crate(id) && !ship.crates.iter().any(|c| c.id == id)) {
        ship.target_ship = None;
    }
}

/// Where a missile of type `kind` aims, on a target `size` long: off its
/// middle, any way, by up to (1 - accuracy) x SPREAD of its length.
fn aim_off(rng: &mut Rng, kind: usize, size: f64) -> DVec3 {
    let dir = loop {
        let v = DVec3::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
        if v.length_squared() <= 1.0 && v.length_squared() > 1e-4 {
            break v.normalize();
        }
    };
    dir * size * (1.0 - MISSILES[kind].accuracy) * SPREAD * rng.f64()
}
/// a missile within this share of its target's length of its middle hits
const HIT_SHARE: f64 = 0.3;
/// how far off the middle a missile aims, at most, for no accuracy, in
/// target lengths
const SPREAD: f64 = 2.5;

pub struct MissileType {
    pub name: &'static str,
    /// cr each; the yard buys them back for half
    pub price: i64,
    /// m/s^2
    pub accel: f64,
    /// seconds of burn
    pub burn: f64,
    /// 0..1: how near the target's middle it aims
    pub accuracy: f64,
    /// warhead points: a hit takes this over the hull's strength off it
    pub warhead: f64,
    pub colour: [f32; 3],
    pub about: &'static str,
}

impl MissileType {
    /// how much speed its fuel gives, m/s
    pub fn delta_v(&self) -> f64 {
        self.accel * self.burn
    }

    /// The share of shots that hit a ship that holds its course: it aims
    /// up to (1 - accuracy) x SPREAD of the target's length off its
    /// middle, any way, and hits when its path passes within HIT_SHARE of
    /// it (only the miss across its path counts).
    pub fn hit_chance(&self) -> f64 {
        let r = HIT_SHARE / ((1.0 - self.accuracy) * SPREAD);
        let n = 400;
        (0..n)
            .map(|i| {
                let x = r / ((i as f64 + 0.5) / n as f64);
                if x >= 1.0 { 1.0 } else { 1.0 - (1.0 - x * x).sqrt() }
            })
            .sum::<f64>()
            / n as f64
    }
}

pub const MISSILES: [MissileType; N_MISSILES] = [
    MissileType {
        name: "Wyvern Mk1",
        price: 600,
        accel: 50.0,
        burn: 60.0,
        accuracy: 0.5,
        warhead: 30.0,
        colour: [0.75, 0.78, 0.8],
        about: "A light missile: a small engine, a minute of fuel, a small\nwarhead, and guidance that often misses. Cheap enough to fire\nin pairs.",
    },
    MissileType {
        name: "Wyvern Mk2",
        price: 1_800,
        accel: 100.0,
        burn: 90.0,
        accuracy: 0.7,
        warhead: 45.0,
        colour: [0.95, 0.7, 0.2],
        about: "A medium missile: twice the thrust, half as much fuel again,\na bigger warhead and better guidance: it hits more often\nthan not.",
    },
    MissileType {
        name: "Wyvern Mk3",
        price: 4_500,
        accel: 180.0,
        burn: 120.0,
        accuracy: 0.85,
        warhead: 65.0,
        colour: [0.9, 0.25, 0.2],
        about: "A heavy missile: a strong engine burning two minutes, the\nbiggest warhead and guidance that rarely misses a ship\nholding its course.",
    },
];

/// A missile in flight as the targeting computer sees it (kept on the
/// ship, as the drone is, so targeting needs nothing more).
#[derive(Clone, Debug)]
pub struct Track {
    pub id: u32,
    pub kind: usize,
    pub pos: DVec3,
    pub vel: DVec3,
    pub rot: DQuat,
    /// seconds of burn left
    pub fuel: f64,
    /// the ship it is after, and who fired it
    pub target: Side,
    pub owner: Side,
    pub misses: u32,
}

/// Who fired, or who is aimed at: the player, or a ship of the traffic.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Side {
    Player,
    Npc(u32),
}

/// One missile in flight.
struct Missile {
    kind: usize,
    /// the ship it is after, and who fired it
    target: Side,
    owner: Side,
    pos: DVec3,
    vel: DVec3,
    /// its nose is its -Z, as a ship's
    rot: DQuat,
    /// seconds of burn left
    fuel: f64,
    launched: f64,
    /// where on the target it aims, in the target's own frame, m
    aim: DVec3,
    /// its target gone: when it blows itself up
    coast_until: Option<f64>,
    /// the nearest it has come to its target on this pass, m, and the
    /// passes it has missed on (it comes round again, aiming afresh)
    nearest: f64,
    misses: u32,
    /// the target's length, to aim off its middle by
    size: f64,
    rng: Rng,
    /// its id among the things that can be targeted
    id: u32,
    /// what it is doing, for its flames: burning, and how it is turning
    /// (its own frame)
    burning: bool,
    turning: Vec3,
    entity: Entity,
    /// its warhead against its type's, by the bay it left (a faction's
    /// rack primes it bigger)
    punch: f64,
}

/// The soonest time `T` a missile accelerating flat out at `a`, in a
/// fixed direction, meets a point `rel` from it closing at `vrel`:
/// |rel + vrel T| = a T^2 / 2. (The later roots overshoot and come back,
/// braking: not what a missile wants.)
fn intercept_time(rel: DVec3, vrel: DVec3, a: f64) -> f64 {
    let g = |t: f64| 0.5 * a * t * t - (rel + vrel * t).length();
    // closing fast, the root can sit in a narrow window round the moment
    // of nearest approach, which a coarse search would step over: look
    // there first
    let nearest = if vrel.length_squared() > 0.0 { -rel.dot(vrel) / vrel.length_squared() } else { 0.0 };
    let (mut lo, mut hi) = if nearest > 0.0 && g(nearest) >= 0.0 {
        (0.0, nearest)
    } else {
        (0.0, 0.05)
    };
    while g(hi) < 0.0 && hi < 1.0e6 {
        lo = hi;
        hi *= 1.15;
    }
    for _ in 0..30 {
        let mid = 0.5 * (lo + hi);
        if g(mid) < 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

/// What happened to a missile in a stretch of flight.
#[derive(Debug, PartialEq)]
enum Event {
    Flying,
    /// hit, at this point (system frame)
    Hit(DVec3),
    /// blew itself up
    Spent,
}

/// The target's state at a time: position, velocity, attitude.
type TargetAt<'a> = &'a dyn Fn(f64) -> Option<(DVec3, DVec3, DQuat)>;

impl Missile {
    /// Fly from `t0` to `t1`: guidance, thrust, gravity, and whether it
    /// hits (the target's length `size`).
    fn fly(&mut self, target: TargetAt, gravity: &dyn Fn(DVec3, f64) -> DVec3, size: f64, t0: f64, t1: f64) -> Event {
        let ty = &MISSILES[self.kind];
        let mut t = t0;
        while t < t1 {
            let h = STEP.min(t1 - t);
            let tgt = target(t);
            let p0 = self.pos;
            self.burning = false;
            self.turning = Vec3::ZERO;
            let mut a = gravity(self.pos, t);
            if t - self.launched > EJECT_SECS && self.fuel > 0.0 && self.coast_until.is_none() {
                if let Some((tp, tv, tq)) = tgt {
                    // the time it meets the aim point, burning flat out
                    // all the way: |rel + vrel T| = a T^2 / 2
                    let rel = tp + tq * self.aim - self.pos;
                    let vrel = tv - self.vel;
                    let tt = intercept_time(rel, vrel, ty.accel);
                    let want = (rel + vrel * tt).normalize_or(self.rot * DVec3::NEG_Z);
                    // turn the nose there, at its turning rate
                    let nose = self.rot * DVec3::NEG_Z;
                    let angle = nose.angle_between(want);
                    if angle > 1e-6 {
                        let axis = nose.cross(want).try_normalize().unwrap_or_else(|| nose.any_orthonormal_vector());
                        let step = angle.min(TURN_RATE * h);
                        self.rot = DQuat::from_axis_angle(axis, step) * self.rot;
                        self.turning = (self.rot.inverse() * axis).as_vec3() * (angle / 0.3).min(1.0) as f32;
                    }
                    // its engine swivels and its fins steer it: the push
                    // goes where it wants, the nose following
                    a += want * ty.accel;
                    self.fuel -= h;
                    self.burning = true;
                } else {
                    // the target is gone: on it goes a little, then blows
                    self.coast_until = Some(t + COAST_SECS);
                }
            }
            self.vel += a * h;
            self.pos += self.vel * h;
            t += h;
            // out of fuel: it blows itself up
            if self.fuel <= 0.0 {
                return Event::Spent;
            }
            // a hit: the nearest point of this step's path to the target's
            // middle (both move), within HIT_SHARE of its length
            if let (Some((q0, ..)), Some((q1, ..))) = (target(t - h), target(t)) {
                let (r0, r1) = (p0 - q0, self.pos - q1);
                let d = r1 - r0;
                let s = if d.length_squared() > 0.0 { (-r0.dot(d) / d.length_squared()).clamp(0.0, 1.0) } else { 1.0 };
                let near = r0 + d * s;
                self.nearest = self.nearest.min(near.length());
                if near.length() < size * HIT_SHARE {
                    return Event::Hit(q0.lerp(q1, s) + near);
                }
                // gone past, and getting further: it has missed. It comes
                // round for another try, aiming afresh
                if self.nearest < 2_000.0 && r1.length() > self.nearest + 300.0 {
                    self.misses += 1;
                    self.nearest = f64::INFINITY;
                    self.aim = aim_off(&mut self.rng, self.kind, self.size);
                }
            }
            if self.coast_until.is_some_and(|c| t >= c) {
                return Event::Spent;
            }
        }
        Event::Flying
    }
}

/// The missiles in flight.
#[derive(Resource)]
pub struct Missiles {
    list: Vec<Missile>,
    /// the game time they have been flown to, and in which system
    flown_to: f64,
    system: usize,
    rng: Rng,
    /// real seconds since the last launch
    since_fire: f32,
    next_id: u32,
    /// the player's missiles ordered to fire, in the order given, each
    /// waiting its turn and then arming for its bay's delay: bay, tube, at
    /// whom, when it goes (game time)
    pub pending: Vec<(usize, usize, u32, f64)>,
    /// the bay Enter fires from next
    next_bay: usize,
    /// which bays are armed: only those fire (none, to begin with)
    pub armed: [bool; MAX_BAYS],
}

/// how long a missile takes to arm and release after the order to fire,
/// s (game time), by its bay's model (4: Aegis's Warden; 5: Vanguard's
/// Hammer)
pub fn bay_delay(mk: u8) -> f64 {
    match crate::modules::bay_mark(mk) {
        2 => 0.35,
        3 => 0.15,
        4 => 0.1,
        5 => 0.3,
        _ => 0.6,
    }
}

/// a missile's warhead, against its type's, by the model of the bay it
/// left
pub fn bay_punch(mk: u8) -> f64 {
    match crate::modules::bay_mark(mk) {
        2 => 1.1,
        3 => 1.2,
        4 => 1.3,
        5 => 1.5,
        _ => 1.0,
    }
}

impl Default for Missiles {
    fn default() -> Self {
        Missiles { list: Vec::new(), flown_to: 0.0, system: usize::MAX, rng: Rng::new(0x3155_11E5), since_fire: 10.0, next_id: 0, pending: Vec::new(), next_bay: 0, armed: [false; MAX_BAYS] }
    }
}

impl Missiles {
    /// any in flight (time is held down while they are)
    pub fn flying(&self) -> bool {
        !self.list.is_empty()
    }

    /// a missile in the player's fight: after it, or its own, or within
    /// `range` of `at` (a fight between others far off is theirs)
    pub fn near(&self, at: DVec3, range: f64) -> bool {
        self.list.iter().any(|m| m.target == Side::Player || m.owner == Side::Player || (m.pos - at).length() < range)
    }

    pub fn count(&self) -> usize {
        self.list.len()
    }


    /// arm or disarm bay `b`: what it said
    pub fn toggle_bay(&mut self, b: usize) -> String {
        let Some(a) = self.armed.get_mut(b) else { return String::new() };
        *a = !*a;
        if *a { format!("Bay {} armed.", b + 1) } else { format!("Bay {} disarmed.", b + 1) }
    }
}

/// has missile bays or point defence: something to lock on for
pub fn armed(ship: &Ship) -> bool {
    bays(ship) > 0 || ship.fit.has(crate::modules::Kind::Pds)
}

/// how many bays the ship has
pub fn bays(ship: &Ship) -> usize {
    (ship.fit.mk(crate::modules::Kind::MissileBay) as usize).min(MAX_BAYS)
}

/// how many tubes bay `b` has (0: no such bay)
pub fn tubes_of(ship: &Ship, b: usize) -> usize {
    ship.fit.marks(crate::modules::Kind::MissileBay).get(b).map_or(0, |&m| crate::modules::bay_tubes(m))
}

/// how many missiles the bays hold, all told
pub fn capacity(ship: &Ship) -> usize {
    (0..bays(ship)).map(|b| tubes_of(ship, b)).sum()
}

/// missiles of type `k` aboard
pub fn count(ship: &Ship, k: usize) -> usize {
    ship.bays.iter().flatten().filter(|s| **s == Some(k as u8)).count()
}

/// missiles aboard, all types
pub fn total(ship: &Ship) -> usize {
    ship.bays.iter().flatten().filter(|s| s.is_some()).count()
}

/// Buy one missile of type `k` into the first empty tube: the message to
/// show.
pub fn buy_missile(ship: &mut Ship, k: usize) -> String {
    let ty = &MISSILES[k];
    let n = bays(ship);
    let free = (0..n).flat_map(|b| (0..tubes_of(ship, b)).map(move |s| (b, s))).find(|&(b, s)| ship.bays[b][s].is_none());
    if n == 0 {
        "Missiles need a missile bay to go in.".into()
    } else if ship.credits < ty.price {
        format!("Not enough credits: a {} costs {} cr.", ty.name, ty.price)
    } else if let Some((b, s)) = free {
        ship.credits -= ty.price;
        ship.bays[b][s] = Some(k as u8);
        format!("{} loaded in bay {}, tube {}, for {} cr.", ty.name, b + 1, s + 1, ty.price)
    } else {
        format!("The bays are full: {} tubes.", capacity(ship))
    }
}

/// Sell one missile of type `k` back (the last loaded), for half.
pub fn sell_missile(ship: &mut Ship, k: usize) -> String {
    let ty = &MISSILES[k];
    let last = (0..MAX_BAYS).flat_map(|b| (0..SLOTS).map(move |s| (b, s))).filter(|&(b, s)| ship.bays[b][s] == Some(k as u8)).last();
    match last {
        None => format!("No {} missiles aboard.", ty.name),
        Some((b, s)) => {
            ship.bays[b][s] = None;
            ship.credits += ty.price / 2;
            format!("{} sold back for {} cr.", ty.name, ty.price / 2)
        }
    }
}

/// A missile slot clicked in the Weapon control window: fire it.
#[derive(Resource, Default)]
pub struct FireRequest(pub Option<(usize, usize)>);

/// A missile's model, and its flames.
#[derive(Component)]
pub struct MissileModel;
#[derive(Component)]
pub struct MissilePlume(Entity);
/// an attitude puff: its owner and which way it pushes the nose
#[derive(Component)]
pub struct MissilePuff(Entity, Vec3);

/// A white blast: where, when it went off (real seconds), how big, how
/// long it lasts.
#[derive(Component)]
pub struct Blast {
    pos: DVec3,
    /// it moves with what blew up (everything here races round the star),
    /// from game time `at`
    vel: DVec3,
    at: f64,
    t0: f32,
    size: f32,
    secs: f32,
    material: Handle<StandardMaterial>,
    /// its colour (white for most), and how bright
    colour: [f32; 3],
    /// a ring, not a ball: its axis
    ring: Option<Vec3>,
}

/// A piece of wreckage drifting and tumbling.
#[derive(Component)]
pub struct Debris {
    /// where it is at game time `t`
    pos: DVec3,
    t: f64,
    vel: DVec3,
    rot: DQuat,
    /// angular velocity, rad/s (system frame)
    spin: DVec3,
    /// about how far it reaches from its middle, m (what it bumps with)
    radius: f64,
}

/// of a piece's speed into what it hits, the share it bounces back with
const BOUNCE: f64 = 0.4;

/// Bounce a piece of wreckage (at `pos`, moving at `vel`) off something
/// moving at `other` whose surface faces `n` (out, towards the piece),
/// the piece `depth` m into it: out of it, its speed into it turned back
/// (some lost), and a kick to its tumble.
fn bounce(pos: &mut DVec3, vel: &mut DVec3, spin: &mut DVec3, other: DVec3, n: DVec3, depth: f64) {
    *pos += n * depth;
    let into = (*vel - other).dot(n);
    if into < 0.0 {
        *vel -= n * into * (1.0 + BOUNCE);
        *spin += n.any_orthonormal_vector() * (-into * 0.05).min(0.5);
    }
}

/// A wrecked ship's whole model, built this frame and broken up into
/// pieces the next (when its parts' meshes can be looked at).
#[derive(Component)]
pub struct Wreck {
    /// where it was at game time `t`
    pos: DVec3,
    t: f64,
    vel: DVec3,
    rot: DQuat,
    /// where its sections end, along its length: capsule, front of the
    /// spine, back of the spine; the rest is engines
    cuts: [f32; 3],
    seed: u64,
}

/// The Weapons window's text, and its lock and fire buttons.
#[derive(Component)]
pub struct WeaponsText;
/// the lock's lines' box
#[derive(Component)]
pub struct WeaponsLine;

/// The lock's lines shown only when they say something.
pub fn weapons_line(text: Single<&Text, With<WeaponsText>>, mut line: Single<&mut Node, With<WeaponsLine>>) {
    let want = if text.0.is_empty() { Display::None } else { Display::Flex };
    if line.display != want {
        line.display = want;
    }
}
#[derive(Component)]
pub struct LockButton;

/// Build a missile of type `kind` under `root`: about 3 m long, its nose
/// -Z. With `flames`, its engine's plume and the attitude puffs (hidden
/// until they fire).
pub fn build_missile(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, kind: usize, flames: bool) {
    let c = MISSILES[kind].colour;
    let white = materials.add(StandardMaterial { base_color: Color::srgb(0.9, 0.9, 0.88), metallic: 0.3, perceptual_roughness: 0.5, ..default() });
    let band = materials.add(StandardMaterial { base_color: Color::srgb(c[0], c[1], c[2]), metallic: 0.2, perceptual_roughness: 0.5, ..default() });
    let dark = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.15, 0.16),
        metallic: 0.8,
        perceptual_roughness: 0.4,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let mut add = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(root).add_child(e);
    };
    // body, nose cone, the type's bands, the nozzle
    add(commands, crate::ship_model::lathe(&[(0.0, -1.75), (0.08, -1.6), (0.15, -1.35), (0.17, -1.15)], 20), &band, Transform::default());
    add(commands, crate::ship_model::lathe(&[(0.17, -1.15), (0.17, 1.2)], 20), &white, Transform::default());
    for z in [-0.9f32, 0.7] {
        add(commands, crate::ship_model::lathe(&[(0.175, z), (0.175, z + 0.12)], 20), &band, Transform::default());
    }
    add(commands, crate::ship_model::lathe(&[(0.12, 1.2), (0.1, 1.3), (0.16, 1.5)], 16), &dark, Transform::default());
    // four fins at the tail, four small ones behind the nose
    for k in 0..4 {
        let a = k as f32 * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let face = Quat::from_rotation_z(a);
        add(commands, Mesh::from(Cuboid::new(0.32, 0.02, 0.5)), &white, Transform::from_translation(out * 0.32 + Vec3::Z * 0.95).with_rotation(face));
        add(commands, Mesh::from(Cuboid::new(0.14, 0.02, 0.25)), &band, Transform::from_translation(out * 0.24 - Vec3::Z * 0.85).with_rotation(face));
    }
    if !flames {
        return;
    }
    let flame_mesh = meshes.add(crate::ship_model::flame(true));
    let flame_mat = crate::ship_model::flame_material(materials);
    let e = commands
        .spawn((
            Mesh3d(flame_mesh.clone()),
            MeshMaterial3d(flame_mat.clone()),
            Transform::from_xyz(0.0, 0.0, 1.45),
            Visibility::Hidden,
            NotShadowCaster,
            MissilePlume(root),
        ))
        .id();
    commands.entity(root).add_child(e);
    // attitude jets round the body behind the nose, each pushing the nose
    // the other way
    let puff_mesh = meshes.add(crate::ship_model::puff());
    for d in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
        let e = commands
            .spawn((
                Mesh3d(puff_mesh.clone()),
                MeshMaterial3d(flame_mat.clone()),
                Transform::from_translation(d * 0.19 - Vec3::Z * 0.6).with_rotation(Quat::from_rotation_arc(Vec3::Z, d)),
                Visibility::Hidden,
                NotShadowCaster,
                MissilePuff(root, -d),
            ))
            .id();
        commands.entity(root).add_child(e);
    }
}

/// Where a ship of class `class` launches from, in its own frame: the
/// bay's tube mouths, and the way out.
fn launch_point(class: usize, slot: usize, tube: usize, tubes: usize) -> (DVec3, DVec3) {
    let Design::Modular(f) = &CLASSES[class].design;
    let (centre, out) = crate::ship_model::bay_pod(f, slot);
    // its place in the rack, thrown out of its open side
    let rack = crate::ship_model::rack_turn(out);
    ((centre + rack * crate::ship_model::rack_slot(tube, tubes) + out * 0.2).as_dvec3(), out.as_dvec3())
}

/// Where a weapons target is (a ship of the traffic, or an object in
/// space): position, velocity, attitude; None when it isn't here.
pub fn target_of(fleet: &crate::npc::Fleet, ship: &Ship, id: u32) -> Option<(DVec3, DVec3, DQuat)> {
    if crate::objects::is_object(id) {
        ship.objects.iter().find(|o| o.id == id).map(|o| (o.pos, o.vel, o.rot))
    } else {
        fleet.state(id)
    }
}

/// a weapons target's name
pub fn name_of(fleet: &crate::npc::Fleet, ship: &Ship, id: u32) -> String {
    match ship.objects.iter().find(|o| o.id == id) {
        Some(o) => o.name.clone(),
        None => fleet.npc(id).map_or(String::new(), |n| n.name.clone()),
    }
}

/// how long a weapons target is, m
pub fn length_of(fleet: &crate::npc::Fleet, ship: &Ship, id: u32) -> f64 {
    match ship.objects.iter().find(|o| o.id == id) {
        Some(o) => o.kind.size() as f64,
        None => fleet.npc(id).map_or(30.0, |n| CLASSES[n.class].length as f64),
    }
}

/// Why the ship can't lock its target now, if it can't.
fn can_lock(ship: &Ship, fleet: &crate::npc::Fleet) -> Result<u32, String> {
    use crate::modules::Kind;
    if !armed(ship) {
        return Err("No missile bay or point defence fitted: a shipyard can fit them.".into());
    }
    if !ship.fit.has(Kind::Targeting) {
        return Err("Locking on needs a targeting computer.".into());
    }
    let Some(id) = ship.target_ship.filter(|&id| !crate::player::is_drone(id) && !is_missile(id) && !is_crate(id)) else {
        // (nothing to say: no hint in the window)
        return Err(String::new());
    };
    let Some((p, ..)) = target_of(fleet, ship, id) else {
        return Err("That ship is not in range.".into());
    };
    if (p - ship.pos).length() > LOCK_RANGE {
        return Err(format!("Too far to lock on: within {} only.", crate::hud::fmt_dist(LOCK_RANGE)));
    }
    Ok(id)
}

/// 1 2 3: pick the missile type; K: lock on the target (again: let go);
/// F: fire at the locked ship.
#[allow(clippy::too_many_arguments)]
pub fn input(
    mut fx: Fx,
    keys: Res<ButtonInput<KeyCode>>,
    clock: Res<SimClock>,
    mut ship: ResMut<Ship>,
    mut fleet: ResMut<crate::npc::Fleet>,
    mut missiles: ResMut<Missiles>,
    mut msg: ResMut<Message>,
    mut request: ResMut<FireRequest>,
) {
    let dt = fx.time.delta_secs();
    missiles.since_fire += dt;
    // the lock: it takes a moment, and goes if the target does
    // (it holds on its ship whatever else is targeted, a missile in
    // flight say, until that ship goes out of range)
    if let Some(id) = ship.lock {
        let in_range = target_of(&fleet, &ship, id).is_some_and(|(p, ..)| (p - ship.pos).length() <= LOCK_RANGE) && armed(&ship) && ship.fit.has(crate::modules::Kind::Targeting);
        match in_range {
            true => {
                let was = ship.lock_t < LOCK_SECS;
                ship.lock_t += dt;
                if was && ship.lock_t >= LOCK_SECS {
                    let name = name_of(&fleet, &ship, id);
                    // a damaged targeting computer may lose it
                    let h = ship.health.of(crate::modules::Kind::Targeting, 0);
                    if crate::systems::fails(h, crate::systems::roll()) {
                        ship.lock = None;
                        msg.show(format!("The targeting computer failed to lock on {name} ({:.0}%).", h * 100.0));
                    } else {
                        msg.show(format!("Locked on {name}: Enter (or click a missile) fires."));
                    }
                }
            }
            false => {
                ship.lock = None;
                msg.show("Lock lost.");
            }
        }
    }
    // K: lock on the target, or let go of the lock on it
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if keys.just_pressed(KeyCode::KeyK) && !shift {
        if ship.lock.is_some() && ship.lock == ship.target_ship {
            ship.lock = None;
            msg.show("Lock released.");
        } else {
            match can_lock(&ship, &fleet) {
                Ok(_) if ship.health.of(crate::modules::Kind::Targeting, 0) <= 0.0 => msg.show("The targeting computer is wrecked: it can't lock on."),
                Ok(id) => {
                    ship.lock = Some(id);
                    ship.lock_t = 0.0;
                    let name = name_of(&fleet, &ship, id);
                    msg.show(format!("Locking on {name}..."));
                    // a ship feels the lock coming on: it takes it as an
                    // attack, and fights back (or runs) from now
                    let calm = fleet.npc(id).is_some_and(|n| n.alert_until < clock.t);
                    if fleet.npc(id).is_some() {
                        alert(&mut fleet, id, clock.t);
                        // (an attack: outgunned, it may let its cargo go)
                        if calm {
                            fleet.weigh_up(id, crate::jettison::player_threat(&ship), 0);
                        }
                        if calm {
                            msg.show(format!("{name} has seen your lock coming on: it takes it as an attack!"));
                        }
                    }
                }
                Err(why) if why.is_empty() => msg.show("Target a ship to lock on (Tab, ctrl: ships)."),
                Err(why) => msg.show(why),
            }
        }
    }
    // the missiles arming in their racks: away when their time comes
    // (the lock gone, or the ship docked: they stand down)
    let t = clock.t;
    let mut k = 0;
    while k < missiles.pending.len() {
        let (b, tube, id, at_t) = missiles.pending[k];
        if t < at_t {
            k += 1;
            continue;
        }
        missiles.pending.remove(k);
        if ship.docked || !missiles.armed[b] || target_of(&fleet, &ship, id).is_none() {
            msg.show(format!("Bay {}: launch aborted.", b + 1));
            continue;
        }
        let Some(kind) = ship.bays.get(b).and_then(|bay| bay[tube]) else { continue };
        ship.bays[b][tube] = None;
        let pick = kind as usize;
        // thrown out of its bay sideways, aiming off the target's middle by
        // its accuracy; the ship fired on fights back
        let (at, out) = launch_point(ship.class, ship.fit.slot_of(crate::modules::Kind::MissileBay, b), tube, tubes_of(&ship, b));
        let size = length_of(&fleet, &ship, id);
        let mk = ship.fit.marks(crate::modules::Kind::MissileBay).get(b).copied().unwrap_or(1);
        launch(&mut fx, &mut missiles, pick, Side::Player, Side::Npc(id), size, ship.pos + ship.rot * at, ship.vel, ship.rot * out, ship.rot, t, bay_punch(mk));
        alert(&mut fleet, id, t);
        let name = name_of(&fleet, &ship, id);
        msg.show(format!("{} away from bay {}, tube {}, at {name}.", MISSILES[pick].name, b + 1, tube + 1));
    }
    // Enter: a missile from the next armed bay round with one loaded
    // (and not already on its way out)
    let n_bays = bays(&ship);
    if keys.just_pressed(KeyCode::Enter) && request.0.is_none() && n_bays > 0 && !ship.docked {
        let going = |b: usize, tube: usize, m: &Missiles| m.pending.iter().any(|p| p.0 == b && p.1 == tube);
        let pick = (0..n_bays).map(|k| (missiles.next_bay + k) % n_bays).filter(|&b| missiles.armed[b]).find_map(|b| {
            (0..tubes_of(&ship, b)).rev().find(|&tube| ship.bays[b][tube].is_some() && !going(b, tube, &missiles)).map(|tube| (b, tube))
        });
        match pick {
            Some((b, tube)) => {
                missiles.next_bay = (b + 1) % n_bays;
                request.0 = Some((b, tube));
            }
            None if !missiles.armed[..n_bays.min(MAX_BAYS)].iter().any(|&a| a) => msg.show("No bay is armed: arm them in the Weapon control window."),
            None => msg.show("No missiles left in the armed bays."),
        }
    }
    // a tube to fire (clicked in the Weapon control window, or Enter)
    let Some(tube) = request.0.take() else { return };
    if tube.0 >= n_bays || ship.bays[tube.0][tube.1].is_none() {
        return;
    }
    if !missiles.armed[tube.0] && !missiles.pending.iter().any(|p| p.0 == tube.0 && p.1 == tube.1) {
        msg.show(format!("Bay {} is not armed: click its name to arm it.", tube.0 + 1));
        return;
    }
    // (one already waiting or arming: the click calls it off, and those
    // behind it move up)
    if let Some(k) = missiles.pending.iter().position(|p| p.0 == tube.0 && p.1 == tube.1) {
        let before = if k == 0 { t } else { missiles.pending[k - 1].3.max(t) };
        let gained = (missiles.pending[k].3 - before).max(0.0);
        missiles.pending.remove(k);
        for p in missiles.pending.iter_mut().skip(k) {
            p.3 -= gained;
        }
        msg.show(format!("Bay {}, tube {}: launch called off.", tube.0 + 1, tube.1 + 1));
        return;
    }
    let Some(id) = ship.lock.filter(|_| ship.lock_t >= LOCK_SECS) else {
        msg.show(if ship.lock.is_some() { "Still locking on." } else { "Lock on a ship first (K)." });
        return;
    };
    if ship.docked {
        msg.show("Not while docked.");
        return;
    }
    missiles.since_fire = 0.0;
    // a damaged bay may not let it go
    let h = ship.health.of(crate::modules::Kind::MissileBay, tube.0);
    if crate::systems::fails(h, crate::systems::roll()) {
        msg.show(if h <= 0.0 { format!("Bay {} is wrecked: it can't fire.", tube.0 + 1) } else { format!("Bay {}: the missile hangs on its rail ({:.0}%).", tube.0 + 1, h * 100.0) });
        return;
    }
    // it waits its turn behind those ordered before it, then arms and
    // goes after its bay's delay
    let mk = ship.fit.marks(crate::modules::Kind::MissileBay).get(tube.0).copied().unwrap_or(1);
    let delay = bay_delay(mk);
    let ahead = missiles.pending.len();
    let start = missiles.pending.last().map_or(t, |p| p.3.max(t));
    missiles.pending.push((tube.0, tube.1, id, start + delay));
    let label = crate::modules::mark_label(crate::modules::Kind::MissileBay, mk);
    msg.show(if ahead == 0 {
        format!("Bay {} ({label}): releasing, away in {delay:.1} s.", tube.0 + 1)
    } else {
        format!("Bay {} ({label}): queued behind {ahead}, away in {:.1} s.", tube.0 + 1, start + delay - t)
    });
}

/// Spawn a white blast of `size` m at `pos`.
#[allow(clippy::too_many_arguments)]
fn blast(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, now: f32, pos: DVec3, vel: DVec3, at: f64, size: f32, secs: f32) {
    let material = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(8.0, 8.0, 8.0),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().uv(32, 16))),
        MeshMaterial3d(material.clone()),
        Transform::from_scale(Vec3::ZERO),
        NotShadowCaster,
        Blast { pos, vel, at, t0: now, size, secs, material, colour: [8.0, 8.0, 8.0], ring: None },
        SystemEntity,
    ));
}

/// A coloured blast, a ball or (with `ring`, its axis) a ring of light:
/// `colour` its brightest (linear, above 1 to glow).
#[allow(clippy::too_many_arguments)]
pub fn blast_coloured(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, now: f32, pos: DVec3, vel: DVec3, at: f64, size: f32, secs: f32, colour: [f32; 3], ring: Option<Vec3>) {
    let material = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(colour[0], colour[1], colour[2]),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        ..default()
    });
    let mesh = match ring {
        Some(_) => meshes.add(Torus::new(0.92, 1.0).mesh().major_resolution(64).minor_resolution(8)),
        None => meshes.add(Sphere::new(1.0).mesh().uv(32, 16)),
    };
    commands.spawn((
        Mesh3d(mesh),
        MeshMaterial3d(material.clone()),
        Transform::from_scale(Vec3::ZERO),
        NotShadowCaster,
        Blast { pos, vel, at, t0: now, size, secs, material, colour, ring },
        SystemEntity,
    ));
}

/// Break ship class `class` up where it was: its model, to be split into
/// pieces next frame, and some of its containers.
#[allow(clippy::too_many_arguments)]
pub(crate) fn wreck(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    rng: &mut Rng,
    class: usize,
    cargo: [u32; crate::market::N_GOODS],
    pos: DVec3,
    vel: DVec3,
    rot: DQuat,
    t: f64,
) {
    let c = &CLASSES[class];
    let load: u32 = cargo.iter().sum();
    let Design::Modular(f) = &c.design;
    let lay = f.layout();
    let mid = (lay.trunk_end + lay.spine_end) * 0.5;
    let root = commands
        .spawn((
            Transform::default(),
            Visibility::Hidden,
            Wreck { pos, t, vel, rot, cuts: [lay.capsule_end, mid, lay.spine_end], seed: rng.next_u64() },
            SystemEntity,
        ))
        .id();
    crate::ship_model::build_ship(commands, root, meshes, materials, images, class, 0, crate::ship_model::Marks::STANDARD);
    // its cargo: some of it adrift, in containers off its racks, or a
    // small ship's crates
    let racks = f.containers() > 0;
    let spill = if racks {
        let carried = c.containers_loaded(load) as u32;
        let n = if carried > 0 { rng.int(0, carried.min(16) as i64) as u32 } else { 0 };
        (n * crate::ships::CONTAINER_T).min(load)
    } else {
        ((load as f64 * rng.range(0.3, 0.6)).round() as u32).min(16)
    };
    let take = crate::jettison::sample(&cargo, spill, rng);
    let mut crates = crate::jettison::split(racks, &take);
    crates.truncate(16);
    crate::jettison::overboard(commands, meshes, materials, images, rng, class, load, &crates, pos, vel, rot, t, true);
}

/// One piece of cargo adrift: `good`, `tons` of it, a container (or a
/// small ship's crate), from `pos` at `vel` (game time `t`), turned `rot`,
/// spinning `spin`; `colour` one of the containers'.
#[allow(clippy::too_many_arguments)]
pub fn spawn_crate(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, rng: &mut Rng, good: usize, tons: u32, small: bool, colour: usize, pos: DVec3, vel: DVec3, rot: DQuat, spin: DVec3, t: f64) {
    let e = commands
        .spawn((
            Transform::default(),
            Visibility::Inherited,
            // (a container 3 m long; a crate about 1)
            Debris { pos, t, vel, rot, spin, radius: if small { 0.9 } else { 1.6 } },
            SystemEntity,
            Crate { id: CRATE_IDS + (rng.next_u64() % 0x0FFF_FFFF) as u32, good, tons, small },
        ))
        .id();
    if small {
        crate::ship_model::build_crate(commands, e, meshes, materials, colour);
    } else {
        crate::ship_model::build_container(commands, e, meshes, materials, images, colour);
    }
}

/// What blasts, wrecks and missile models are made with.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Fx<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub meshes: ResMut<'w, Assets<Mesh>>,
    pub materials: ResMut<'w, Assets<StandardMaterial>>,
    pub images: ResMut<'w, Assets<Image>>,
    pub time: Res<'w, Time>,
}

impl Fx<'_, '_> {
    /// a white blast of `size` m at `pos`, moving at `vel`, for `secs`
    pub fn blast(&mut self, pos: DVec3, vel: DVec3, t: f64, size: f32, secs: f32) {
        let now = self.time.elapsed_secs();
        blast(&mut self.commands, &mut self.meshes, &mut self.materials, now, pos, vel, t, size, secs);
    }
}

/// `points` of damage to ship `id` of the traffic, at `at` (game time
/// `t`), from `by`: a small blast, or it breaks up. A ship fired on by the
/// player fights back. True if it was destroyed.
#[allow(clippy::too_many_arguments)]
pub fn hit_npc(fx: &mut Fx, fleet: &mut crate::npc::Fleet, model: &mut SystemModel, ship: &mut Ship, msg: &mut Message, rng: &mut Rng, id: u32, points: f64, at: DVec3, t: f64, by: Side, quiet: bool) -> bool {
    // an object in space: the damage left for objects.rs to take off it
    if let Some(o) = ship.objects.iter().find(|o| o.id == id) {
        let (vel, share) = (o.vel, (points / o.kind.strength() as f64) as f32);
        if !quiet {
            fx.blast(at, vel, t, 4.0, 0.3);
        }
        ship.object_hits.push((id, share, by == Side::Player));
        return false;
    }
    let Some(n) = fleet.npc(id) else { return false };
    let (name, class, faction, calm) = (n.name.clone(), n.class, n.faction, n.alert_until < t);
    if by == Side::Player {
        // (fired on afresh: its faction the colder for it)
        if calm {
            crate::factions::on_attack(&mut ship.standing, faction);
        }
        // (and colder still, fired on after it let its cargo go)
        if fleet.take_given_up(id) {
            crate::factions::on_attack(&mut ship.standing, faction);
            msg.show(format!("{name} had let its cargo go: firing on it costs you standing with {}.", crate::factions::name(faction)));
        }
        alert(fleet, id, t);
        // (and near the station: its defence force comes for you)
        crate::scan::misbehaving(fleet, model, at, t, id);
    }
    let (vel, local) = fleet.state(id).map_or((DVec3::ZERO, DVec3::ZERO), |s| (s.1, s.2.inverse() * (at - s.0)));
    // where it lands: an external system, or the hull
    let (roll, pick) = (rng.f64(), rng.f64());
    // (others' fights reported only near the player; its own, always)
    let heard = by == Side::Player || (at - ship.pos).length() < crate::npc::NEWS_RANGE;
    // (what it says: not for a point defence round, nor far off)
    let say = !quiet && heard;
    let points = match fleet.npc_mut(id) {
        Some(n) => {
            let fitted = crate::systems::Fitted::of_arms(&n.arms);
            // (quiet: a point defence round)
            let k = if quiet { crate::systems::GUN_SYS_K } else { 1.0 };
            let r = crate::systems::hit(&mut n.health, class, &fitted, local, points, k, roll, pick);
            if say {
                for (s, left) in &r.hurt {
                    msg.show(if *left <= 0.0 { format!("{name}: {} wrecked.", s.name()) } else { format!("{name}: {} damaged ({:.0}%).", s.name(), left * 100.0) });
                }
            }
            r.hull_points
        }
        None => points,
    };
    let share = (points / CLASSES[class].hull_strength()) as f32;
    let left = fleet.damage(id, share).unwrap_or(0.0);
    // attacked unprovoked (by the player, or raiders), outgunned: it may
    // let its cargo go (at the first hit, and as its hull fails)
    let attacker = match by {
        Side::Player => Some(crate::jettison::player_threat(ship)),
        Side::Npc(a) => fleet.npc(a).filter(|n| n.raider).map(|n| n.threat()),
    };
    if let (Some(might), true) = (attacker, left > 0.0) {
        let stage = if left < 0.25 { 2 } else if left < 0.5 { 1 } else { 0 };
        fleet.weigh_up(id, might, stage);
        if stage > 0 {
            fleet.weigh_up(id, might, 0);
        }
    }
    if left > 0.0 {
        if !quiet {
            fx.blast(at, vel, t, 5.0, 0.3);
        }
        if say {
            msg.show(format!("Hit {name}: hull {:.0}%.", left * 100.0));
        }
        return false;
    }
    // (a raider after a ship of the traffic, and the bounty on it: for the
    // player who brings it down)
    let prey = fleet.prey_of(id).filter(|&p| fleet.state(p).is_some());
    let bounty = fleet.npc(id).map_or(0, |n| n.bounty);
    let Some((e, pos, vel, rot, class, cargo)) = fleet.destroy(id, model) else { return false };
    if e != Entity::PLACEHOLDER {
        fx.commands.entity(e).despawn();
    }
    fx.blast(pos, vel, t, CLASSES[class].length * 0.7, 0.6);
    let mut wrng = Rng::new(rng.next_u64());
    let Fx { commands, meshes, materials, images, .. } = fx;
    wreck(commands, meshes, materials, images, &mut wrng, class, cargo, pos, vel, rot, t);
    if heard {
        msg.show(format!("{name} destroyed."));
    }
    if by == Side::Player {
        ship.run.kills += 1;
        ship.killed.push(id);
        crate::factions::on_kill(&mut ship.standing, faction);
        if bounty > 0 {
            ship.credits += bounty;
            msg.show(format!("Bounty on {name}: {bounty} cr paid."));
        }
        // a raider shot down off its prey: the prey's owners pay a share of
        // what it carries (at the prices here), and think the better of you
        if let Some(p) = prey.and_then(|p| fleet.npc(p)) {
            let prices = model.hub.map(|h| crate::market::station_prices(model.station_info(h)));
            let value: i64 = (0..crate::market::N_GOODS).map(|g| p.cargo[g] as i64 * prices.map_or(50, |pr| pr[g])).sum();
            let reward = (value as f64 * RESCUE_SHARE).round() as i64;
            let (pname, pf) = (p.name.clone(), p.faction);
            crate::factions::on_rescue(&mut ship.standing, pf);
            if reward > 0 {
                ship.credits += reward;
                msg.show(format!("{pname} is grateful: {reward} cr for driving off {name}."));
            } else {
                msg.show(format!("{pname} is grateful for driving off {name}."));
            }
        }
    }
    if ship.target_ship == Some(id) {
        ship.target_ship = None;
    }
    if ship.lock == Some(id) {
        ship.lock = None;
    }
    true
}

/// what a ship's owners pay for raiders shot down off it: this share of
/// what it carries
const RESCUE_SHARE: f64 = 0.15;

/// a hull with less than this left (it would read 0%) is gone
pub const HULL_GONE: f32 = 0.005;

/// `points` of damage to the player's ship, at `at`: a blast; at no hull
/// left it is lost (and the player starts again, docked).
#[allow(clippy::too_many_arguments)]
pub fn hit_player(fx: &mut Fx, ship: &mut Ship, _model: &SystemModel, msg: &mut Message, points: f64, at: DVec3, t: f64, by: &str, quiet: bool) {
    if ship.wrecked.is_some() {
        return;
    }
    // where it lands: on an external system, or the hull (and by chance
    // a system inside)
    let local = ship.rot.inverse() * (at - ship.pos);
    let mut rng = Rng::new((t * 1000.0) as u64 ^ (points * 7919.0) as u64 ^ 0xD4_A11A);
    let fitted = ship.fitted();
    let class = ship.class;
    let k = if quiet { crate::systems::GUN_SYS_K } else { 1.0 };
    let r = crate::systems::hit(&mut ship.health, class, &fitted, local, points, k, rng.f64(), rng.f64());
    let share = (r.hull_points / CLASSES[ship.class].hull_strength()) as f32;
    ship.hull = (ship.hull - share).max(0.0);
    if ship.hull < HULL_GONE {
        ship.hull = 0.0;
    }
    ship.hit(t, by);
    if ship.hull > 0.0 {
        if !quiet {
            fx.blast(at, ship.vel, t, 5.0, 0.3);
            msg.show(format!("HIT by {by}: hull {:.0}%.", ship.hull * 100.0));
        }
        for (s, left) in r.hurt {
            // (the guns' small hits say so only when they wreck it)
            if !quiet || left <= 0.0 {
                msg.show(if left <= 0.0 { format!("{} wrecked!", s.name()) } else { format!("{} damaged: {:.0}%.", s.name(), left * 100.0) });
            }
        }
        return;
    }
    // (it blows up and breaks apart: death.rs)
    crate::player::lost(ship, by);
}

/// Ship `id` has been locked on (or fired on) by the player: it fights
/// back (or runs) for a while.
pub fn alert(fleet: &mut crate::npc::Fleet, id: u32, t: f64) {
    // (a raider come for the player: no longer unprovoked)
    fleet.provoked(id);
    if let Some(n) = fleet.npc_mut(id) {
        if n.alert_until < t {
            n.next_fire = n.next_fire.max(t + 4.0);
        }
        n.alert_until = t + crate::npc::ALERT_SECS;
    }
    // and the warships near take up the hunt
    fleet.rouse_patrols(id, t);
}

/// Launch a missile of mark `kind` from `owner` at `target` (`size` m
/// long): from `pos`, thrown out along `out` (both system frame), its nose
/// along `rot`.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
pub fn launch(fx: &mut Fx, missiles: &mut Missiles, kind: usize, owner: Side, target: Side, size: f64, pos: DVec3, vel: DVec3, out: DVec3, rot: DQuat, t: f64, punch: f64) -> u32 {
    let mut rng = Rng::new(missiles.rng.next_u64());
    let aim = aim_off(&mut rng, kind, size);
    missiles.next_id = missiles.next_id.wrapping_add(1);
    let id = MISSILE_IDS + missiles.next_id % 0x0FFF_FFFE;
    let entity = fx.commands.spawn((Transform::default(), Visibility::Hidden, MissileModel, SystemEntity)).id();
    let Fx { commands, meshes, materials, .. } = fx;
    build_missile(commands, entity, meshes, materials, kind, true);
    missiles.list.push(Missile {
        kind,
        target,
        owner,
        pos,
        vel: vel + out * EJECT_SPEED,
        rot,
        fuel: MISSILES[kind].burn,
        launched: t,
        aim,
        coast_until: None,
        nearest: f64::INFINITY,
        misses: 0,
        size,
        rng,
        id,
        burning: false,
        turning: Vec3::ZERO,
        entity,
        punch,
    });
    id
}

impl Missiles {
    /// the missiles in flight: id, where, how fast, aimed at, fired by,
    /// mark
    pub fn states(&self) -> impl Iterator<Item = (u32, DVec3, DVec3, Side, Side, usize)> + '_ {
        self.list.iter().map(|m| (m.id, m.pos, m.vel, m.target, m.owner, m.kind))
    }

    /// Shoot missile `id` down: it goes, in a small blast. Where it was.
    pub fn shoot_down(&mut self, fx: &mut Fx, id: u32, t: f64) -> Option<DVec3> {
        let k = self.list.iter().position(|m| m.id == id)?;
        let m = self.list.remove(k);
        fx.blast(m.pos, m.vel, t, 3.0, 0.25);
        fx.commands.entity(m.entity).despawn();
        Some(m.pos)
    }

    /// missiles fired by `owner` still flying
    /// how many are coming for `target`
    pub fn aimed_at(&self, target: Side) -> usize {
        self.list.iter().filter(|m| m.target == target).count()
    }

    pub fn fired_by(&self, owner: Side) -> usize {
        self.list.iter().filter(|m| m.owner == owner).count()
    }
}

/// Fly the missiles to the game time; hits damage, and may wreck, ships.
pub fn fly(
    mut fx: Fx,
    clock: Res<SimClock>,
    mut missiles: ResMut<Missiles>,
    mut fleet: ResMut<crate::npc::Fleet>,
    mut model: ResMut<SystemModel>,
    mut ship: ResMut<Ship>,
    mut msg: ResMut<Message>,
) {
    // a jump leaves them behind (their models went with the system)
    if missiles.system != model.index {
        missiles.system = model.index;
        missiles.list.clear();
        missiles.flown_to = clock.t;
        ship.tracks.clear();
    }
    let (t0, t1) = (missiles.flown_to, clock.t);
    missiles.flown_to = t1;
    if t1 <= t0 {
        return;
    }
    let player_size = CLASSES[ship.class].length as f64;
    let mut k = 0;
    while k < missiles.list.len() {
        let target = missiles.list[k].target;
        // the target's state at the end of the frame (none: gone, or the
        // player docked, under the station's protection)
        let (state, size) = match target {
            Side::Npc(id) => (target_of(&fleet, &ship, id), length_of(&fleet, &ship, id)),
            Side::Player => ((!ship.docked).then_some((ship.pos, ship.vel, ship.rot)), player_size),
        };
        // where the target was during the frame: back along its velocity
        let at = |t: f64| state.map(|(p, v, q)| (p - v * (t1 - t), v, q));
        let m = &model;
        // (one launched this frame is already where it is at t1)
        let from = t0.max(missiles.list[k].launched);
        let event = missiles.list[k].fly(&at, &|p, t| m.gravity(p, t), size, from, t1);
        match event {
            Event::Flying => {
                k += 1;
                continue;
            }
            Event::Spent => {
                let m = missiles.list.remove(k);
                if ship.target_ship == Some(m.id) {
                    ship.target_ship = None;
                }
                fx.blast(m.pos, m.vel, t1, 3.0, 0.25);
                fx.commands.entity(m.entity).despawn();
            }
            Event::Hit(hit_at) => {
                let m = missiles.list.remove(k);
                if ship.target_ship == Some(m.id) {
                    ship.target_ship = None;
                }
                fx.commands.entity(m.entity).despawn();
                let ty = &MISSILES[m.kind];
                match target {
                    Side::Npc(id) => {
                        let mut rng = Rng::new(missiles.rng.next_u64());
                        hit_npc(&mut fx, &mut fleet, &mut model, &mut ship, &mut msg, &mut rng, id, ty.warhead * m.punch, hit_at, t1, m.owner, false);
                    }
                    Side::Player => {
                        let by = match m.owner {
                            Side::Npc(o) => format!("a {} from {}", ty.name, fleet.npc(o).map_or("?".to_string(), |n| n.name.clone())),
                            Side::Player => format!("your own {}", ty.name),
                        };
                        hit_player(&mut fx, &mut ship, &model, &mut msg, ty.warhead * m.punch, hit_at, t1, &by, false);
                    }
                }
            }
        }
    }
    // what the targeting computer sees of them
    ship.tracks = missiles
        .list
        .iter()
        .map(|m| Track { id: m.id, kind: m.kind, pos: m.pos, vel: m.vel, rot: m.rot, fuel: m.fuel.max(0.0), target: m.target, owner: m.owner, misses: m.misses })
        .collect();
}

/// The middle of a mesh's bounding box.
fn mesh_centre(m: &Mesh) -> Option<Vec3> {
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(ps)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else {
        return None;
    };
    let (lo, hi) = ps.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(Vec3::from(*p)), hi.max(Vec3::from(*p))));
    (!ps.is_empty()).then(|| (lo + hi) * 0.5)
}

/// Break the wrecks built last frame into pieces: the capsule, the two
/// halves of the spine and the engines, each tumbling off on its own.
pub fn split_wrecks(
    mut commands: Commands,
    wrecks: Query<(Entity, &Wreck, &Children)>,
    parts: Query<(&Transform, Option<&Mesh3d>, Has<MainPlume>, Has<Glow>, Has<RcsPuff>)>,
    meshes: Res<Assets<Mesh>>,
) {
    for (root, w, children) in wrecks.iter() {
        let mut sections: [Vec<(Entity, Transform, Vec3)>; 4] = Default::default();
        for &c in children {
            let Ok((tr, mesh, plume, glow, puff)) = parts.get(c) else { continue };
            // flames and glows are no use to a wreck
            let centre = mesh.and_then(|m| meshes.get(&m.0)).and_then(mesh_centre);
            let (Some(centre), false) = (centre, plume || glow || puff) else {
                commands.entity(c).despawn();
                continue;
            };
            let at = tr.transform_point(centre);
            let s = w.cuts.iter().position(|&cut| at.z < cut).unwrap_or(3);
            sections[s].push((c, *tr, at));
        }
        let mut rng = Rng::new(w.seed);
        for parts in sections.iter().filter(|p| !p.is_empty()) {
            let centre = parts.iter().map(|p| p.2).sum::<Vec3>() / parts.len() as f32;
            let radius = parts.iter().map(|p| (p.2 - centre).length()).fold(0.0f32, f32::max) as f64 + 1.0;
            let away = (centre.as_dvec3() * DVec3::new(1.0, 1.0, 0.3)).normalize_or(DVec3::Z);
            let piece = commands
                .spawn((
                    Transform::default(),
                    Visibility::Inherited,
                    Debris {
                        pos: w.pos + w.rot * centre.as_dvec3(),
                        t: w.t,
                        vel: w.vel + w.rot * (away * rng.range(2.0, 8.0)) + DVec3::new(rng.range(-1.5, 1.5), rng.range(-1.5, 1.5), rng.range(-1.5, 1.5)),
                        rot: w.rot,
                        spin: DVec3::new(rng.range(-0.25, 0.25), rng.range(-0.25, 0.25), rng.range(-0.25, 0.25)),
                        radius,
                    },
                    SystemEntity,
                ))
                .id();
            for (c, tr, _) in parts {
                commands.entity(*c).insert(Transform { translation: tr.translation - centre, ..*tr });
                commands.entity(piece).add_child(*c);
            }
        }
        commands.entity(root).despawn();
    }
}

/// Put the missiles, the wreckage and the blasts where they are relative
/// to the ship (the floating origin); fire the missiles' engines and
/// thrusters; grow and fade the blasts.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn place(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<SimClock>,
    ship: Res<Ship>,
    model: Res<SystemModel>,
    missiles: Res<Missiles>,
    mut models: Query<(&mut Transform, &mut Visibility), (With<MissileModel>, Without<Debris>, Without<Blast>, Without<MissilePlume>, Without<MissilePuff>)>,
    mut debris: Query<(&mut Debris, &mut Transform), (Without<MissileModel>, Without<Blast>, Without<HeldBy>)>,
    mut blasts: Query<(Entity, &Blast, &mut Transform), (Without<MissileModel>, Without<Debris>)>,
    mut plumes: Query<(&MissilePlume, &mut Transform, &mut Visibility), (Without<MissileModel>, Without<Debris>, Without<Blast>, Without<MissilePuff>)>,
    mut puffs: Query<(&MissilePuff, &mut Transform, &mut Visibility), (Without<MissileModel>, Without<Debris>, Without<Blast>, Without<MissilePlume>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    camera: Single<&GlobalTransform, With<ShipCamera>>,
    fleet: Res<crate::npc::Fleet>,
) {
    let now = time.elapsed_secs();
    let flicker = 1.0 + 0.1 * (now * 61.0).sin() * (now * 37.0).cos();
    let mut flames = std::collections::HashMap::new();
    for m in &missiles.list {
        if let Ok((mut tr, mut vis)) = models.get_mut(m.entity) {
            tr.translation = (m.pos - ship.pos).as_vec3();
            tr.rotation = m.rot.as_quat();
            // a missile is a few metres long: seen from far off, drawn no
            // smaller than a point of light would be
            let d = (m.pos - ship.pos).as_vec3().distance(camera.translation());
            tr.scale = Vec3::splat((d * 0.0006).max(1.0));
            *vis = Visibility::Inherited;
        }
        flames.insert(m.entity, (m.burning, m.turning));
    }
    for (p, mut tr, mut vis) in plumes.iter_mut() {
        let on = flames.get(&p.0).is_some_and(|f| f.0);
        *vis = if on { Visibility::Inherited } else { Visibility::Hidden };
        tr.scale = Vec3::splat(0.17 * flicker);
    }
    for (p, mut tr, mut vis) in puffs.iter_mut() {
        // the jets that turn the nose the way it is turning: the turn axis
        // crossed with the nose gives the way the nose moves
        let s = flames.get(&p.0).map_or(0.0, |f| f.1.cross(Vec3::NEG_Z).dot(p.1).max(0.0));
        *vis = if s > 0.2 { Visibility::Inherited } else { Visibility::Hidden };
        tr.scale = Vec3::splat(0.05 * s.sqrt() * flicker);
    }
    // wreckage drifts on, tumbling (game time; a piece made this frame
    // catches up from when it broke off)
    for (mut d, mut tr) in debris.iter_mut() {
        let dt = (clock.t - d.t).max(0.0);
        d.t = clock.t;
        // falling as everything else does (in steps of a second at most)
        let steps = dt.ceil().clamp(1.0, 600.0) as usize;
        let h = dt / steps as f64;
        for k in 0..steps {
            let tk = clock.t - dt + h * (k + 1) as f64;
            let g = model.gravity(d.pos, tk);
            d.vel += g * h;
            let v = d.vel;
            d.pos += v * h;
            // it bounces off whatever it meets: a station, a world, a ship
            let Debris { pos, vel, spin, radius, .. } = &mut *d;
            let r = *radius;
            if let Some(st) = model.nearest_station(*pos, tk) {
                let (sp, sv, sq) = model.station_frame(st, tk);
                let local = (sq.inverse() * (*pos - sp)).as_vec3();
                if let Some((n, depth)) = model.dock(st).shape.contact(local, r as f32, model.sun_at_station(st, tk)) {
                    bounce(pos, vel, spin, sv, sq * n.as_dvec3(), depth as f64);
                }
            }
            for (i, b) in model.bodies.iter().enumerate() {
                if b.kind == BodyKind::Station {
                    continue;
                }
                let (bp, bv) = model.state(i, tk);
                let off = *pos - bp;
                let reach = b.radius + r;
                if off.length_squared() < reach * reach {
                    bounce(pos, vel, spin, bv, off.normalize_or(DVec3::Y), reach - off.length());
                }
            }
            // the ships: the player's (whole), and the traffic's, by their
            // hulls' spheres
            let ships = std::iter::once((ship.pos, ship.vel, ship.rot, ship.class)).filter(|_| ship.wrecked.is_none()).chain(fleet.live_states().filter_map(|(id, p, v, q, _)| fleet.npc(id).map(|n| (p, v, q, n.class))));
            for (p, v, q, class) in ships {
                if (p - *pos).length() > CLASSES[class].length as f64 + r {
                    continue;
                }
                for &(z, sr) in &CLASSES[class].spheres {
                    let c = p + q * DVec3::new(0.0, 0.0, z);
                    let off = *pos - c;
                    let reach = sr as f64 + r;
                    if off.length_squared() < reach * reach {
                        bounce(pos, vel, spin, v, off.normalize_or(DVec3::Y), reach - off.length());
                    }
                }
            }
        }
        let w = d.spin;
        if w.length() > 0.0 {
            d.rot = (DQuat::from_scaled_axis(w * dt) * d.rot).normalize();
        }
        tr.translation = (d.pos - ship.pos).as_vec3();
        tr.rotation = d.rot.as_quat();
    }
    // and off each other
    let mut pairs = debris.iter_combinations_mut();
    while let Some([(mut a, _), (mut b, _)]) = pairs.fetch_next() {
        let off = a.pos - b.pos;
        let reach = a.radius + b.radius;
        if off.length_squared() >= reach * reach {
            continue;
        }
        // (only coming together: pieces of one wreck start out touching,
        // flying apart)
        let n = off.normalize_or(DVec3::Y);
        let closing = (a.vel - b.vel).dot(n);
        if closing >= 0.0 {
            continue;
        }
        let k = closing * 0.5 * (1.0 + BOUNCE);
        a.vel -= n * k;
        b.vel += n * k;
        a.spin += n.any_orthonormal_vector() * (-closing * 0.03).min(0.3);
    }
    // the blasts: a white ball swelling fast and fading
    for (e, b, mut tr) in blasts.iter_mut() {
        let u = (now - b.t0) / b.secs;
        if u >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        tr.translation = (b.pos + b.vel * (clock.t - b.at) - ship.pos).as_vec3();
        match b.ring {
            // a ring: swelling out flat, fading
            Some(axis) => {
                tr.rotation = Quat::from_rotation_arc(Vec3::Y, axis);
                let r = b.size * (0.1 + 0.9 * u.powf(0.5));
                tr.scale = Vec3::new(r, r * 0.6, r);
            }
            None => tr.scale = Vec3::splat(b.size * (0.25 + 0.75 * u.powf(0.35))),
        }
        if let Some(mut m) = materials.get_mut(&b.material) {
            let k = (1.0 - u).powi(2);
            m.base_color = Color::linear_rgb(b.colour[0] * k, b.colour[1] * k, b.colour[2] * k);
        }
    }
}

/// The wireframe pictures of the missiles, for the Weapon control
/// window's tubes, by type, and an empty tube's.
#[derive(Resource)]
pub struct MissileIcons {
    pub kinds: [Handle<Image>; N_MISSILES],
    pub empty: Handle<Image>,
    /// point defence turrets, by mark; a drone
    pub turrets: [Handle<Image>; 4],
    pub pod: Handle<Image>,
    /// railguns, by mark
    pub rails: [Handle<Image>; 4],
}

/// icon size on screen, px (drawn at twice that)
const ICON: (u32, u32) = crate::wire::TUBE;

/// A missile drawn as lines, nose up, in an image `ICON` x 2: its outline,
/// the rings round its body and a line down its middle, in green, with
/// its type's bands in its colour. `kind` None: an empty tube's dim,
/// dotted outline.
fn icon(kind: Option<usize>) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let (w, h) = (ICON.0 * 2, ICON.1 * 2);
    // (laid out for an icon 30 x 92; drawn at the size it is)
    const K: f32 = ICON.0 as f32 / 30.0;
    let mut px = vec![0u8; (w * h * 4) as usize];
    let mut plot = |x: i32, y: i32, c: [u8; 4]| {
        for dx in 0..2 {
            for dy in 0..2 {
                let (x, y) = (x + dx, y + dy);
                if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                    let i = ((y as u32 * w + x as u32) * 4) as usize;
                    px[i..i + 4].copy_from_slice(&c);
                }
            }
        }
    };
    let mut line = |a: (f32, f32), b: (f32, f32), c: [u8; 4], dotted: bool| {
        let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) as i32).max(1);
        for i in 0..=n {
            if dotted && (i / 4) % 2 == 1 {
                continue;
            }
            let t = i as f32 / n as f32;
            plot((a.0 + (b.0 - a.0) * t).round() as i32, (a.1 + (b.1 - a.1) * t).round() as i32, c);
        }
    };
    let green = [140, 255, 166, 255];
    // proportions by type: half-width, nose length, fins (span, length),
    // and forward fins
    let (hw, nose, fin, fin_l, canard) = match kind {
        Some(0) => (7.0 * K, 22.0 * K, 9.0 * K, 22.0 * K, false),
        Some(1) => (9.0 * K, 28.0 * K, 12.0 * K, 28.0 * K, true),
        Some(_) => (11.0 * K, 34.0 * K, 15.0 * K, 32.0 * K, true),
        None => (9.0 * K, 28.0 * K, 12.0 * K, 28.0 * K, false),
    };
    let (cx, top, bottom) = (w as f32 / 2.0, 6.0 * K, h as f32 - 10.0 * K);
    let body_top = top + nose;
    let (c, dotted) = match kind {
        Some(_) => (green, false),
        None => ([60, 110, 75, 255], true),
    };
    // nose cone, body, nozzle
    line((cx, top), (cx - hw, body_top), c, dotted);
    line((cx, top), (cx + hw, body_top), c, dotted);
    line((cx - hw, body_top), (cx - hw, bottom), c, dotted);
    line((cx + hw, body_top), (cx + hw, bottom), c, dotted);
    line((cx - hw, bottom), (cx + hw, bottom), c, dotted);
    line((cx - hw * 0.6, bottom), (cx - hw * 0.8, bottom + 8.0 * K), c, dotted);
    line((cx + hw * 0.6, bottom), (cx + hw * 0.8, bottom + 8.0 * K), c, dotted);
    line((cx - hw * 0.8, bottom + 8.0 * K), (cx + hw * 0.8, bottom + 8.0 * K), c, dotted);
    // tail fins
    for s in [-1.0f32, 1.0] {
        line((cx + s * hw, bottom - fin_l), (cx + s * (hw + fin), bottom - 4.0 * K), c, dotted);
        line((cx + s * (hw + fin), bottom - 4.0 * K), (cx + s * (hw + fin), bottom + 4.0 * K), c, dotted);
        line((cx + s * (hw + fin), bottom + 4.0 * K), (cx + s * hw, bottom), c, dotted);
        if canard {
            let y = body_top + 14.0 * K;
            line((cx + s * hw, y), (cx + s * (hw + fin * 0.5), y + 10.0 * K), c, dotted);
            line((cx + s * (hw + fin * 0.5), y + 10.0 * K), (cx + s * hw, y + 16.0 * K), c, dotted);
        }
    }
    if let Some(k) = kind {
        // the wireframe: a line down the middle, rings round the body
        let faint = [70, 140, 90, 255];
        line((cx, top + 4.0 * K), (cx, bottom - 2.0 * K), faint, false);
        let rings = 5;
        for r in 1..rings {
            let y = body_top + (bottom - body_top) * r as f32 / rings as f32;
            line((cx - hw, y), (cx + hw, y), faint, false);
        }
        // its type's bands, in its colour
        let col = MISSILES[k].colour.map(|v| (v * 255.0) as u8);
        let band = [col[0], col[1], col[2], 255];
        for y in [body_top + 6.0 * K, bottom - fin_l - 8.0 * K] {
            line((cx - hw, y), (cx + hw, y), band, false);
            line((cx - hw, y + 3.0 * K), (cx + hw, y + 3.0 * K), band, false);
        }
    }
    Image::new(Extent3d { width: w, height: h, depth_or_array_layers: 1 }, TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, bevy::asset::RenderAssetUsages::default())
}

pub fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(MissileIcons {
        kinds: std::array::from_fn(|k| images.add(icon(Some(k)))),
        empty: images.add(icon(None)),
        turrets: std::array::from_fn(|k| images.add(crate::wire::turret(k as u8 + 1))),
        pod: images.add(crate::wire::pod()),
        rails: std::array::from_fn(|k| images.add(crate::wire::railgun(k as u8 + 1))),
    });
}

/// The Weapon control window's point defence line, its text and its
/// arm / make safe button.
#[derive(Component)]
pub struct PdsRow;
#[derive(Component)]
pub struct PdsText;
/// a turret in the Weapon control window: its place, picture and heat
#[derive(Component)]
pub struct TurretIcon(usize);
/// a turret tile's compact line (under the picture), its wide figures
/// (beside it), those figures' words, and its heat bar
#[derive(Component)]
pub struct TurretSmall;
#[derive(Component)]
pub struct TurretWide;
#[derive(Component)]
pub struct TurretInfo(usize);
#[derive(Component)]
pub struct TurretHeatBar(usize);

/// this many turrets or fewer: wide tiles, their figures beside the
/// picture
const WIDE_TURRETS: usize = 2;
#[derive(Component)]
pub struct TurretPicture(usize);
#[derive(Component)]
pub struct TurretHeat(usize);
/// a turret's magazine: its bar's fill, and the rounds left as a share
#[derive(Component)]
pub struct AmmoFill(usize);
#[derive(Component)]
pub struct AmmoPct(usize);

/// the colour of a magazine with `k` of its rounds left: green, then
/// amber, then red
pub fn ammo_colour(k: f32) -> Color {
    if k > 0.5 {
        Color::srgb(0.3, 1.0, 0.4)
    } else if k > 0.2 {
        Color::srgb(1.0, 0.8, 0.25)
    } else {
        Color::srgb(1.0, 0.3, 0.25)
    }
}

/// a point defence mode's button
#[derive(Component)]
pub struct PdsButton(crate::pds::PdsMode);

/// a button of where the turrets aim on the locked ship
#[derive(Component)]
pub struct PdsAimButton(crate::pds::PdsAim);

/// A bay's row in the Weapon control window, and a tube in it (bay, tube).
#[derive(Component)]
pub struct BayRow(usize);
#[derive(Component)]
pub struct Tube(usize, usize);

/// The Weapon control window's contents: what the lock is doing, then
/// each bay's tubes, a missile drawn in each loaded one (click it: it
/// goes), and the lock and fire buttons.
pub fn window_body(b: &mut ChildSpawnerCommands, icons: &MissileIcons) {
    let text = |size: f32, c: Color| (TextFont::from_font_size(size), TextColor(c));
    // the lock: two lines, whatever they say (the window keeps its size)
    // (hidden while there is nothing to say: no ship targeted)
    b.spawn((Node { height: Val::Px(34.0), overflow: Overflow::clip(), ..default() }, WeaponsLine)).with_children(|h| {
        h.spawn((Text::new(""), text(13.0, Color::srgb(0.55, 1.0, 0.65)), WeaponsText));
    });
    // one switch over all of them, the window's width: every railgun on,
    // every bay armed, point defence on (or all of it off)
    b.spawn((
        Node { justify_content: JustifyContent::Center, padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)), border: UiRect::all(Val::Px(1.0)), margin: UiRect::top(Val::Px(5.0)), ..default() },
        BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.7)),
        BackgroundColor(Color::srgba(0.05, 0.16, 0.1, 1.0)),
        ArmAllButton,
    ))
    .with_children(|t| {
        t.spawn((Text::new("ARM ALL"), text(15.0, Color::srgb(0.55, 1.0, 0.65)), bevy::picking::Pickable::IGNORE, ArmAllText));
    })
    .observe(|ev: On<bevy::picking::events::PointerClick>, ship: Res<Ship>, mut missiles: ResMut<Missiles>, mut rail: ResMut<crate::railgun::Rail>, mut guns: ResMut<crate::pds::Guns>, mut msg: ResMut<Message>| {
        if ev.button == bevy::picking::pointer::PointerButton::Primary {
            arm_all(&ship, &mut missiles, &mut rail, &mut guns, &mut msg);
        }
    });
    // the railgun
    crate::railgun::window_row(b, icons);
    // point defence: what the turrets are doing, and their mode
    b.spawn((
        Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), padding: UiRect::all(Val::Px(6.0)), border: UiRect::all(Val::Px(1.0)), margin: UiRect::top(Val::Px(5.0)), ..default() },
        BorderColor::all(CARD_IDLE),
        BackgroundColor(CARD_BG),
        PdsRow,
    ))
    .with_children(|r| {
        // its name, its mode in a word; what the turrets are doing
        r.spawn(Node { justify_content: JustifyContent::SpaceBetween, height: Val::Px(16.0), ..default() }).with_children(|t| {
            t.spawn((Text::new(""), text(13.0, Color::srgb(0.55, 1.0, 0.65)), PdsTitle));
            t.spawn((Text::new(""), text(13.0, Color::srgb(0.5, 0.65, 0.58)), PdsModeWord));
        });
        r.spawn(Node { height: Val::Px(15.0), overflow: Overflow::clip(), ..default() }).with_children(|t| {
            t.spawn((Text::new(""), text(12.0, Color::srgb(0.6, 0.75, 0.66)), PdsText));
        });
        r.spawn(Node { column_gap: Val::Px(4.0), ..default() }).with_children(|row| {
            for mode in crate::pds::PdsMode::ALL {
                row.spawn((
                    Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)), border: UiRect::all(Val::Px(1.0)), flex_grow: 1.0, flex_basis: Val::Px(0.0), justify_content: JustifyContent::Center, ..default() },
                    BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.6)),
                    BackgroundColor(Color::srgba(0.05, 0.16, 0.1, 1.0)),
                    PdsButton(mode),
                ))
                .with_children(|b| {
                    b.spawn((Text::new(mode.label()), text(13.0, Color::srgb(0.55, 1.0, 0.65)), bevy::picking::Pickable::IGNORE));
                })
                .observe(move |ev: On<bevy::picking::events::PointerClick>, mut guns: ResMut<crate::pds::Guns>, mut msg: ResMut<Message>| {
                    if ev.button == bevy::picking::pointer::PointerButton::Primary {
                        crate::pds::set_mode(&mut guns, mode, &mut msg);
                    }
                });
            }
        });
        // where on the locked ship they aim (the buttons justified, as the
        // modes': each an equal share of the row)
        r.spawn(Node { column_gap: Val::Px(4.0), align_items: AlignItems::Center, ..default() }).with_children(|row| {
            for aim in crate::pds::PdsAim::ALL {
                row.spawn((
                    Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)), border: UiRect::all(Val::Px(1.0)), flex_grow: 1.0, flex_basis: Val::Px(0.0), justify_content: JustifyContent::Center, ..default() },
                    BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.6)),
                    BackgroundColor(Color::srgba(0.05, 0.16, 0.1, 1.0)),
                    PdsAimButton(aim),
                ))
                .with_children(|b| {
                    b.spawn((Text::new(aim.label()), text(13.0, Color::srgb(0.55, 1.0, 0.65)), bevy::picking::Pickable::IGNORE));
                })
                .observe(move |ev: On<bevy::picking::events::PointerClick>, mut guns: ResMut<crate::pds::Guns>, mut msg: ResMut<Message>| {
                    if ev.button == bevy::picking::pointer::PointerButton::Primary {
                        guns.aim = aim;
                        msg.show(format!("Point defence: aiming at the locked ship's {}.", aim.label().to_lowercase()));
                    }
                });
            }
        });
        // the turrets, each drawn from above in a box like a missile's
        // tube, flashing yellow while it fires and red while it pauses to cool;
        // its rate of fire under it
        // the turrets: a tile each, sharing the row (one or two: wide,
        // their figures and a heat bar beside the picture; more: compact,
        // the rate and the rounds left under it); each picture drawn from
        // above in a box like a missile's tube, flashing yellow while it
        // fires and red while it pauses to cool, its magazine a bar beside
        // it, green to amber to red as it empties
        r.spawn(Node { column_gap: Val::Px(6.0), ..default() }).with_children(|row| {
            for k in 0..6 {
                row.spawn((
                    Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), align_items: AlignItems::Center, column_gap: Val::Px(8.0), row_gap: Val::Px(2.0), padding: UiRect::all(Val::Px(3.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
                    BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.2)),
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.15)),
                    TurretIcon(k),
                ))
                .with_children(|t| {
                    t.spawn(Node { column_gap: Val::Px(3.0), flex_shrink: 0.0, ..default() }).with_children(|pic| {
                        pic.spawn((
                            ImageNode::new(icons.turrets[0].clone()),
                            Node { width: Val::Px(ICON.0 as f32 + 6.0), height: Val::Px(ICON.1 as f32 + 4.0), border: UiRect::all(Val::Px(1.0)), ..default() },
                            BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.5)),
                            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.25)),
                            TurretPicture(k),
                        ));
                        pic.spawn((
                            Node { width: Val::Px(7.0), height: Val::Px(ICON.1 as f32 + 4.0), border: UiRect::all(Val::Px(1.0)), ..default() },
                            BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.4)),
                            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.25)),
                        ))
                        .with_children(|b| {
                            b.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(0.0), right: Val::Px(0.0), bottom: Val::Px(0.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(Color::srgb(0.3, 1.0, 0.4)), AmmoFill(k)));
                        });
                    });
                    // compact: its rate of fire, and the rounds left
                    t.spawn((Node { column_gap: Val::Px(6.0), ..default() }, TurretSmall)).with_children(|l| {
                        l.spawn((Text::new(""), text(11.0, Color::srgb(0.5, 0.65, 0.58)), TurretHeat(k)));
                        l.spawn((Text::new(""), text(11.0, Color::srgb(0.5, 0.65, 0.58)), AmmoPct(k)));
                    });
                    // wide: its figures, and a heat bar under them
                    t.spawn((Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, row_gap: Val::Px(4.0), ..default() }, TurretWide)).with_children(|d| {
                        d.spawn((Text::new(""), text(11.0, Color::srgb(0.5, 0.65, 0.58)), TurretInfo(k)));
                        d.spawn((Node { height: Val::Px(6.0), width: Val::Percent(100.0), border: UiRect::all(Val::Px(1.0)), ..default() }, BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.4)))).with_children(|b| {
                            b.spawn((Node { height: Val::Percent(100.0), width: Val::Percent(0.0), ..default() }, BackgroundColor(Color::srgb(0.3, 1.0, 0.4)), TurretHeatBar(k)));
                        });
                    });
                });
            }
        });
    });
    // the bays, in a card: what is loaded and flying, then the bays two
    // to a line
    b.spawn((
        Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), padding: UiRect::all(Val::Px(6.0)), border: UiRect::all(Val::Px(1.0)), margin: UiRect::top(Val::Px(5.0)), ..default() },
        BorderColor::all(CARD_IDLE),
        BackgroundColor(CARD_BG),
        BaysCard,
    ))
    .with_children(|card| {
    card.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, column_gap: Val::Px(8.0), height: Val::Px(20.0), ..default() }).with_children(|t| {
        t.spawn((Text::new("MISSILE BAYS"), text(13.0, Color::srgb(0.55, 1.0, 0.65)), TextLayout::no_wrap()));
    });
    // what is loaded and flying
    card.spawn((Text::new(""), text(12.0, Color::srgb(0.5, 0.65, 0.58)), BaysWord));
    card.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(12.0), row_gap: Val::Px(4.0), ..default() }).with_children(|grid| {
    for bay in 0..MAX_BAYS {
        // each bay a line: its name and mark at the left, its tubes
        grid.spawn((Node { align_items: AlignItems::Center, column_gap: Val::Px(6.0), ..default() }, BayRow(bay)))
            .with_children(|r| {
                // its name and mark, a switch: click to arm or disarm it
                r.spawn((
                    // (as tall as the tubes beside it, its words in the middle)
                    Node { width: Val::Px(34.0), height: Val::Px(ICON.1 as f32 + 4.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, border: UiRect::all(Val::Px(1.0)), ..default() },
                    BorderColor::all(CARD_IDLE),
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.25)),
                    BayArm(bay),
                ))
                .with_children(|l| {
                    l.spawn((Text::new(format!("B{}", bay + 1)), text(11.0, Color::srgb(0.5, 0.65, 0.58)), TextLayout::justify(Justify::Center), bevy::picking::Pickable::IGNORE, BayLabel(bay)));
                })
                .observe(move |ev: On<bevy::picking::events::PointerClick>, mut missiles: ResMut<Missiles>, mut msg: ResMut<Message>| {
                    if ev.button == bevy::picking::pointer::PointerButton::Primary {
                        let s = missiles.toggle_bay(bay);
                        msg.show(s);
                    }
                });
                r.spawn(Node { column_gap: Val::Px(2.0), ..default() }).with_children(|row| {
                    for tube in 0..SLOTS {
                        row.spawn((
                            ImageNode::new(icons.empty.clone()),
                            Node {
                                width: Val::Px(ICON.0 as f32 + 6.0),
                                height: Val::Px(ICON.1 as f32 + 4.0),
                                border: UiRect::all(Val::Px(1.0)),
                                ..default()
                            },
                            BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.3)),
                            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.25)),
                            Tube(bay, tube),
                        ))
                        .observe(move |ev: On<bevy::picking::events::PointerClick>, mut req: ResMut<FireRequest>| {
                            if ev.button == bevy::picking::pointer::PointerButton::Primary {
                                req.0 = Some((bay, tube));
                            }
                        })
                        .observe(|ev: On<bevy::picking::events::PointerOver>, mut q: Query<&mut BackgroundColor>| {
                            if let Ok(mut bg) = q.get_mut(ev.entity) {
                                bg.0 = Color::srgba(0.1, 0.3, 0.18, 0.8);
                            }
                        })
                        .observe(|ev: On<bevy::picking::events::PointerOut>, mut q: Query<&mut BackgroundColor>| {
                            if let Ok(mut bg) = q.get_mut(ev.entity) {
                                bg.0 = Color::srgba(0.0, 0.0, 0.0, 0.25);
                            }
                        });
                    }
                });
            });
    }
    });
    });
}

/// the Weapon control window's cards: point defence's name and mode
/// word, the bays' card, its line, each bay's label
#[derive(Component)]
pub struct PdsTitle;
#[derive(Component)]
pub struct PdsModeWord;
#[derive(Component)]
pub struct BaysCard;
#[derive(Component)]
pub struct BaysWord;
#[derive(Component)]
pub struct BayLabel(usize);
/// a bay's name box, its arming switch; the "Arm all" button's word
#[derive(Component)]
pub struct BayArm(usize);
#[derive(Component)]
pub struct ArmAllText;
/// the big Arm all button over the weapons
#[derive(Component)]
pub struct ArmAllButton;

/// The bays' arming switches: lit red while armed; the "Arm all"
/// button's word.
#[allow(clippy::type_complexity)]
pub fn bay_arms(
    ship: Res<Ship>,
    missiles: Res<Missiles>,
    rail: Res<crate::railgun::Rail>,
    guns: Res<crate::pds::Guns>,
    mut boxes: Query<(&BayArm, &mut BorderColor, &mut BackgroundColor), Without<ArmAllButton>>,
    mut labels: Query<(&BayLabel, &mut TextColor)>,
    mut all: Single<&mut Text, With<ArmAllText>>,
    mut button: Single<(&mut BackgroundColor, &mut BorderColor, &mut Node), With<ArmAllButton>>,
) {
    for (a, mut b, mut bg) in boxes.iter_mut() {
        let on = missiles.armed[a.0];
        let (c, fill) = if on { (Color::srgba(1.0, 0.35, 0.3, 0.9), Color::srgba(0.45, 0.08, 0.06, 1.0)) } else { (CARD_IDLE, Color::srgba(0.0, 0.0, 0.0, 0.25)) };
        if b.top != c {
            *b = BorderColor::all(c);
        }
        if bg.0 != fill {
            bg.0 = fill;
        }
    }
    for (l, mut tc) in labels.iter_mut() {
        let c = if missiles.armed[l.0] { Color::srgb(1.0, 0.75, 0.7) } else { Color::srgb(0.5, 0.65, 0.58) };
        if tc.0 != c {
            tc.0 = c;
        }
    }
    // the big switch over them all: lit red while everything is armed
    let armed = all_armed(&ship, &missiles, &rail, &guns);
    let any = bays(&ship) > 0 || ship.fit.has(crate::modules::Kind::Railgun) || ship.fit.has(crate::modules::Kind::Pds);
    let s = if armed { "DISARM ALL" } else { "ARM ALL" };
    if all.0 != s {
        all.0 = s.into();
    }
    let (ref mut bg, ref mut border, ref mut node) = *button;
    let (fill, edge) = if armed { (Color::srgba(0.45, 0.08, 0.06, 1.0), Color::srgba(1.0, 0.35, 0.3, 0.9)) } else { (Color::srgba(0.05, 0.16, 0.1, 1.0), Color::srgba(0.55, 1.0, 0.65, 0.7)) };
    if bg.0 != fill {
        bg.0 = fill;
    }
    if border.top != edge {
        **border = BorderColor::all(edge);
    }
    let want = if any { Display::Flex } else { Display::None };
    if node.display != want {
        node.display = want;
    }
}

/// every weapon armed: each railgun on, each bay armed, point defence on
fn all_armed(ship: &Ship, missiles: &Missiles, rail: &crate::railgun::Rail, guns: &crate::pds::Guns) -> bool {
    let rails = (ship.fit.mk(crate::modules::Kind::Railgun) as usize).min(crate::railgun::GUNS);
    let n = bays(ship);
    (0..rails).all(|i| rail.on[i]) && (0..n).all(|b| missiles.armed[b]) && (!ship.fit.has(crate::modules::Kind::Pds) || guns.mode != crate::pds::PdsMode::Off)
}

/// The big Arm all: every railgun on, every bay armed, point defence on
/// Auto (if it was off); all armed already, all of it off.
fn arm_all(ship: &Ship, missiles: &mut Missiles, rail: &mut crate::railgun::Rail, guns: &mut crate::pds::Guns, msg: &mut Message) {
    let rails = (ship.fit.mk(crate::modules::Kind::Railgun) as usize).min(crate::railgun::GUNS);
    let n = bays(ship);
    let on = !all_armed(ship, missiles, rail, guns);
    for i in 0..rails {
        rail.on[i] = on;
    }
    for b in 0..n.min(MAX_BAYS) {
        missiles.armed[b] = on;
    }
    if ship.fit.has(crate::modules::Kind::Pds) {
        if on && guns.mode == crate::pds::PdsMode::Off {
            guns.mode = crate::pds::PdsMode::Auto;
        } else if !on {
            guns.mode = crate::pds::PdsMode::Off;
        }
    }
    msg.show(if on { "All weapons armed: railguns on, missile bays armed, point defence on." } else { "All weapons disarmed." });
}

/// a card's border at rest, and its background (as the Drone control's)
const CARD_IDLE: Color = Color::srgba(0.55, 1.0, 0.65, 0.3);
const CARD_BG: Color = Color::srgba(0.0, 0.05, 0.03, 0.92);

/// The cards' words and borders: point defence's name, its mode (dim when
/// off, red when it may fire) and border; the bays' loaded and flying,
/// each bay's mark, the card's border red while locked.
#[allow(clippy::type_complexity)]
pub fn cards(
    ship: Res<Ship>,
    guns: Res<crate::pds::Guns>,
    missiles: Res<Missiles>,
    mut title: Single<&mut Text, (With<PdsTitle>, Without<PdsModeWord>, Without<BaysWord>, Without<BayLabel>)>,
    mut mode: Single<(&mut Text, &mut TextColor), (With<PdsModeWord>, Without<PdsTitle>, Without<BaysWord>, Without<BayLabel>)>,
    mut word: Single<&mut Text, (With<BaysWord>, Without<PdsTitle>, Without<PdsModeWord>, Without<BayLabel>)>,
    mut labels: Query<(&BayLabel, &mut Text), (Without<PdsTitle>, Without<PdsModeWord>, Without<BaysWord>)>,
    mut borders: Query<(&mut BorderColor, &mut Node, Has<PdsRow>, Has<BaysCard>), Or<(With<PdsRow>, With<BaysCard>)>>,
) {
    use crate::pds::PdsMode;
    let pds = ship.fit.mk(crate::modules::Kind::Pds);
    let s = format!("POINT DEFENCE x{pds}");
    if title.0 != s {
        title.0 = s;
    }
    let (ref mut mt, ref mut mc) = *mode;
    let s = guns.mode.label().to_uppercase();
    if mt.0 != s {
        mt.0 = s;
    }
    let live = guns.mode != PdsMode::Off && !ship.docked;
    let red = Color::srgb(1.0, 0.35, 0.3);
    mc.0 = if live { red } else { Color::srgb(0.5, 0.65, 0.58) };
    let n = bays(&ship);
    let mut s = format!("{} / {} loaded", total(&ship), capacity(&ship));
    if missiles.flying() {
        s += &format!(", {} in flight", missiles.count());
    }
    if word.0 != s {
        word.0 = s;
    }
    let marks = ship.fit.marks(crate::modules::Kind::MissileBay);
    for (l, mut t) in labels.iter_mut() {
        let s = format!("B{}\n{}", l.0 + 1, crate::modules::mark_label(crate::modules::Kind::MissileBay, marks.get(l.0).copied().unwrap_or(1)));
        if t.0 != s {
            t.0 = s;
        }
    }
    let locked = ship.lock.is_some() && ship.lock_t >= LOCK_SECS && !ship.docked;
    for (mut b, mut node, is_pds, is_bays) in borders.iter_mut() {
        let c = if is_pds && live || is_bays && locked { red.with_alpha(0.7) } else { CARD_IDLE };
        if b.top != c {
            *b = BorderColor::all(c);
        }
        if is_bays {
            let want = if n > 0 { Display::Flex } else { Display::None };
            if node.display != want {
                node.display = want;
            }
        }
    }
}

/// The Weapon control window's turrets: each drawn by its mark, red
/// while it fires, flashing slowly while it cools from overheating; its
/// heat under it.
#[allow(clippy::type_complexity)]
pub fn turret_icons(
    ship: Res<Ship>,
    guns: Res<crate::pds::Guns>,
    icons: Res<MissileIcons>,
    time: Res<Time>,
    mut turret_icons: Query<(&TurretIcon, &mut Node, &mut BorderColor)>,
    mut turret_pictures: Query<(&TurretPicture, &mut ImageNode)>,
    mut turret_heat: Query<(&TurretHeat, &mut Text, &mut TextColor), (Without<AmmoPct>, Without<TurretInfo>)>,
    mut ammo_fill: Query<(&AmmoFill, &mut Node, &mut BackgroundColor), (Without<TurretIcon>, Without<TurretHeatBar>)>,
    mut ammo_pct: Query<(&AmmoPct, &mut Text, &mut TextColor), (Without<TurretHeat>, Without<TurretInfo>)>,
    mut parts: Query<(&mut Node, Has<TurretSmall>), (Or<(With<TurretSmall>, With<TurretWide>)>, Without<TurretIcon>, Without<AmmoFill>, Without<TurretHeatBar>)>,
    mut heat_bars: Query<(&TurretHeatBar, &mut Node, &mut BackgroundColor), (Without<TurretIcon>, Without<AmmoFill>, Without<TurretSmall>, Without<TurretWide>)>,
    mut infos: Query<(&TurretInfo, &mut Text, &mut TextColor), (Without<TurretHeat>, Without<AmmoPct>)>,
) {
    // each magazine: its bar, and the share left
    for (a, mut node, mut bg) in ammo_fill.iter_mut() {
        let k = ship.pds_ammo[a.0.min(5)] as f32 / crate::pds::MAGAZINE as f32;
        let h = Val::Percent(k * 100.0);
        if node.height != h {
            node.height = h;
        }
        let c = ammo_colour(k);
        if bg.0 != c {
            bg.0 = c;
        }
    }
    for (a, mut t, mut c) in ammo_pct.iter_mut() {
        let k = ship.pds_ammo[a.0.min(5)] as f32 / crate::pds::MAGAZINE as f32;
        let s = format!("{:>3.0}%", k * 100.0);
        if t.0 != s {
            t.0 = s;
        }
        let col = ammo_colour(k);
        if c.0 != col {
            c.0 = col;
        }
    }
    // the turrets: each drawn by its mark, red while it fires, flashing
    // slowly while it cools from overheating
    let marks = ship.fit.turrets();
    let state = guns.player();
    let now = time.elapsed_secs();
    // one or two: wide tiles, the figures beside the picture; more:
    // compact, the rate and rounds under it
    let wide = marks.len() <= WIDE_TURRETS;
    for (i, mut node, mut border) in turret_icons.iter_mut() {
        let want = if i.0 < marks.len() { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
        let dir = if wide { FlexDirection::Row } else { FlexDirection::Column };
        if node.flex_direction != dir {
            node.flex_direction = dir;
        }
        // (wide: the figures and the bar down at the picture's foot)
        let align = if wide { AlignItems::FlexEnd } else { AlignItems::Center };
        if node.align_items != align {
            node.align_items = align;
        }
        let busy = state.get(i.0).is_some_and(|g| g.firing || g.overheated);
        let c = if busy { Color::srgba(1.0, 0.85, 0.3, 0.5) } else { Color::srgba(0.55, 1.0, 0.65, 0.2) };
        if border.top != c {
            *border = BorderColor::all(c);
        }
    }
    for (mut node, small) in parts.iter_mut() {
        let want = if small != wide { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    }
    // the heat bars: how hot, green to amber to red; shut down, the wait
    // left, red
    for (b, mut node, mut bg) in heat_bars.iter_mut() {
        let Some(&mk) = marks.get(b.0) else { continue };
        let g = state.get(b.0);
        let (k, c) = match g {
            Some(g) if g.overheated => ((g.shut / crate::pds::spec(mk).shutdown).clamp(0.0, 1.0) as f32, Color::srgb(1.0, 0.25, 0.2)),
            Some(g) => {
                let k = (g.heat / 100.0).clamp(0.0, 1.0) as f32;
                (k, if g.heat > crate::pds::SLOWING { Color::srgb(1.0, 0.8, 0.3) } else { Color::srgb(0.3, 1.0, 0.4) })
            }
            None => (0.0, Color::srgb(0.3, 1.0, 0.4)),
        };
        let w = Val::Percent(k * 100.0);
        if node.width != w {
            node.width = w;
        }
        if bg.0 != c {
            bg.0 = c;
        }
    }
    // the wide tiles' figures: its model and rate, what it is doing, its
    // rounds and health
    for (f, mut t, mut tc) in infos.iter_mut() {
        let Some(&mk) = marks.get(f.0) else { continue };
        let g = state.get(f.0);
        let (doing, col) = match g {
            Some(g) if g.overheated => (format!("COOLING, back in {:.1} s", g.shut.max(0.0)), Color::srgb(1.0, 0.3, 0.25)),
            Some(g) if g.firing => (format!("FIRING {:.0}/s, heat {:.0}%", crate::pds::rounds_per_sec(mk, g.heat, false), g.heat), Color::srgb(1.0, 0.85, 0.3)),
            Some(g) if g.heat > 1.0 => (format!("idle, heat {:.0}%", g.heat), Color::srgb(0.55, 1.0, 0.65)),
            _ => ("idle".to_string(), Color::srgb(0.5, 0.65, 0.58)),
        };
        let rounds = ship.pds_ammo[f.0.min(5)] as f32 / crate::pds::MAGAZINE as f32;
        let health = ship.health.of(crate::modules::Kind::Pds, f.0);
        let s = format!("{}, {:.0} rounds/s\n{doing}\nrounds {:.0}%   health {:.0}%", crate::modules::mark_label(crate::modules::Kind::Pds, mk), crate::pds::spec(mk).rate, rounds * 100.0, health * 100.0);
        if t.0 != s {
            t.0 = s;
        }
        if tc.0 != col {
            tc.0 = col;
        }
    }
    for (p, mut img) in turret_pictures.iter_mut() {
        let Some(&mk) = marks.get(p.0) else { continue };
        let pic = &icons.turrets[(mk.clamp(1, 4) - 1) as usize];
        if &img.image != pic {
            img.image = pic.clone();
        }
        let g = state.get(p.0);
        // yellow flashing as it fires, red flashing while it pauses to cool
        let colour = match g {
            Some(g) if g.overheated => if (now * 3.0) as i32 % 2 == 0 { Color::srgb(1.0, 0.2, 0.15) } else { Color::srgb(0.4, 0.08, 0.06) },
            Some(g) if g.firing => if (now * 10.0) as i32 % 2 == 0 { Color::srgb(1.0, 0.9, 0.2) } else { Color::WHITE },
            _ => Color::WHITE,
        };
        if img.color != colour {
            img.color = colour;
        }
    }
    for (h, mut t, mut c) in turret_heat.iter_mut() {
        if marks.get(h.0).is_none() { continue }
        let g = state.get(h.0);
        let heat = g.map_or(0.0, |g| g.heat);
        // firing: its rate of fire as hot as it is (slowing as it heats,
        // amber then); idle, 0; shut down, overheated, 0 in red
        let firing = g.is_some_and(|g| g.firing && !g.overheated);
        // (two places for the number, whatever it is: the text keeps
        // its width, and its place)
        let rate = if firing { crate::pds::rounds_per_sec(marks[h.0], heat, false).round() } else { 0.0 };
        let s = format!("{:>2}/s", rate as i64);
        if t.0 != s {
            t.0 = s;
        }
        let col = if g.is_some_and(|g| g.overheated) {
            Color::srgb(1.0, 0.3, 0.25)
        } else if firing && heat > crate::pds::SLOWING {
            Color::srgb(1.0, 0.85, 0.3)
        } else if firing {
            Color::srgb(0.55, 1.0, 0.65)
        } else {
            Color::srgb(0.5, 0.65, 0.58)
        };
        if c.0 != col {
            c.0 = col;
        }
    }
}

/// The Weapon control window: shown with a missile bay; the lock, the
/// bays' tubes as they are, the buttons dimmed when they can't work.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn status(
    mut commands: Commands,
    ship: Res<Ship>,
    fleet: Res<crate::npc::Fleet>,
    missiles: Res<Missiles>,
    icons: Res<MissileIcons>,
    mut windows: Query<&mut crate::hud_window::HudWindow>,
    mut text: Single<&mut Text, With<WeaponsText>>,
    mut rows: Query<(&BayRow, &mut Node), (Without<Tube>, Without<PdsRow>)>,
    mut pds_row: Single<&mut Node, (With<PdsRow>, Without<BayRow>, Without<Tube>)>,
    mut pds_text: Single<&mut Text, (With<PdsText>, Without<WeaponsText>)>,
    mut pds_buttons: Query<(&PdsButton, &mut BackgroundColor)>,
    mut aim_buttons: Query<(&PdsAimButton, &mut BackgroundColor), Without<PdsButton>>,

    guns: Res<crate::pds::Guns>,
    time: Res<Time>,
    mut tubes: Query<(&Tube, &mut ImageNode, &mut BorderColor, &mut Node), (Without<BayRow>, Without<PdsRow>)>,
    lock_button: Single<(Entity, Has<crate::hud_window::Disabled>), With<LockButton>>,
) {
    let n = bays(&ship);
    let fx_now = time.elapsed_secs();
    let pds = ship.fit.mk(crate::modules::Kind::Pds);
    for mut w in windows.iter_mut() {
        let any = armed(&ship) || ship.fit.has(crate::modules::Kind::Railgun);
        if w.id == crate::hud_window::Win::Weapons && w.available != any {
            w.available = any;
        }
    }
    if !armed(&ship) {
        return;
    }
    // point defence
    let want = if pds > 0 { Display::Flex } else { Display::None };
    if pds_row.display != want {
        pds_row.display = want;
    }
    use crate::pds::PdsMode;
    let s = if guns.mode == PdsMode::Off { "the turrets are off".to_string() } else { guns.doing.clone() };
    if pds_text.0 != s {
        pds_text.0 = s;
    }
    // the mode in force lit: red when the turrets may fire
    for (b, mut bg) in pds_buttons.iter_mut() {
        let colour = match (b.0 == guns.mode, b.0) {
            (true, PdsMode::Off) => Color::srgba(0.12, 0.34, 0.2, 1.0),
            (true, _) => Color::srgba(0.45, 0.08, 0.06, 1.0),
            (false, _) => Color::srgba(0.05, 0.16, 0.1, 1.0),
        };
        if bg.0 != colour {
            bg.0 = colour;
        }
    }
    for (b, mut bg) in aim_buttons.iter_mut() {
        let colour = if b.0 == guns.aim { Color::srgba(0.12, 0.34, 0.2, 1.0) } else { Color::srgba(0.05, 0.16, 0.1, 1.0) };
        if bg.0 != colour {
            bg.0 = colour;
        }
    }
    let locked = ship.lock.is_some() && ship.lock_t >= LOCK_SECS;
    let set = |commands: &mut Commands, (e, off): (Entity, bool), want_off: bool| {
        if want_off && !off {
            commands.entity(e).insert(crate::hud_window::Disabled);
        } else if !want_off && off {
            commands.entity(e).remove::<crate::hud_window::Disabled>();
        }
    };
    set(&mut commands, *lock_button, ship.lock.is_none() && can_lock(&ship, &fleet).is_err());
    for (r, mut node) in rows.iter_mut() {
        let want = if r.0 < n { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    }
    for (t, mut img, mut border, mut node) in tubes.iter_mut() {
        // (only as many tubes as its rack has)
        let want = if t.1 < tubes_of(&ship, t.0) { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
        let kind = ship.bays[t.0][t.1];
        let want = kind.map_or(&icons.empty, |k| &icons.kinds[k as usize]);
        if &img.image != want {
            img.image = want.clone();
        }
        // (a disarmed bay's missiles dim)
        let tint = if missiles.armed[t.0] { Color::WHITE } else { Color::srgba(1.0, 1.0, 1.0, 0.45) };
        if img.color != tint {
            img.color = tint;
        }
        // a loaded tube lights up when a click would fire it; the one
        // arming flashes amber, those queued behind it are amber
        let at = missiles.pending.iter().position(|p| p.0 == t.0 && p.1 == t.1);
        let c = match kind {
            Some(_) if at == Some(0) => if (fx_now * 8.0) as i32 % 2 == 0 { Color::srgb(1.0, 0.8, 0.3) } else { Color::srgba(1.0, 0.8, 0.3, 0.3) },
            Some(_) if at.is_some() => Color::srgba(1.0, 0.8, 0.3, 0.75),
            Some(_) if locked && !ship.docked && missiles.armed[t.0] => Color::srgba(1.0, 0.35, 0.3, 0.9),
            Some(_) => Color::srgba(0.55, 1.0, 0.65, 0.6),
            None => Color::srgba(0.55, 1.0, 0.65, 0.2),
        };
        if border.top != c {
            *border = BorderColor::all(c);
        }
    }
    let s = match ship.lock {
        Some(id) => {
            let name = name_of(&fleet, &ship, id);
            let d = target_of(&fleet, &ship, id).map_or(0.0, |(p, ..)| (p - ship.pos).length());
            if locked {
                format!("LOCKED: {name}, {}{}", crate::hud::fmt_dist(d), if n > 0 { "\nEnter or click fires; click again cancels" } else { "" })
            } else {
                format!("locking on {name}: {:.0}%", (ship.lock_t / LOCK_SECS * 100.0).min(99.0))
            }
        }
        None => match can_lock(&ship, &fleet) {
            Ok(_) => "no lock: K to lock on the target".to_string(),
            Err(why) => why,
        },
    };
    if text.0 != s {
        text.0 = s;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn missile(kind: usize, aim: DVec3) -> Missile {
        Missile {
            kind,
            target: Side::Npc(0),
            owner: Side::Player,
            pos: DVec3::ZERO,
            vel: DVec3::X * EJECT_SPEED,
            rot: DQuat::IDENTITY,
            fuel: MISSILES[kind].burn,
            launched: 0.0,
            aim,
            coast_until: None,
            nearest: f64::INFINITY,
            misses: 0,
            size: 40.0,
            rng: Rng::new(aim.x.to_bits() ^ 0x5eed),
            id: MISSILE_IDS,
            burning: false,
            turning: Vec3::ZERO,
            entity: Entity::PLACEHOLDER,
            punch: 1.0,
        }
    }

    /// What became of a shot.
    struct Shot {
        hit: bool,
        /// relative speed at the hit
        speed: f64,
        /// passes missed before
        misses: u32,
        /// game seconds flown
        secs: f64,
    }

    /// Fly at a target `dist` ahead and to the side, crossing at `speed`.
    fn shoot(kind: usize, aim: DVec3, dist: f64, speed: f64) -> Shot {
        let mut m = missile(kind, aim);
        let start = DVec3::new(dist * 0.3, 0.0, -dist);
        let v = DVec3::new(-speed, 0.0, speed * 0.2);
        let target = |t: f64| Some((start + v * t, v, DQuat::IDENTITY));
        let mut t = 0.0;
        loop {
            let e = m.fly(&target, &|_, _| DVec3::ZERO, 40.0, t, t + 0.5);
            t += 0.5;
            match e {
                Event::Flying => {}
                Event::Hit(_) => return Shot { hit: true, speed: (m.vel - v).length(), misses: m.misses, secs: t },
                Event::Spent => return Shot { hit: false, speed: 0.0, misses: m.misses, secs: t },
            }
            assert!(t < 3600.0, "still flying after an hour");
        }
    }

    /// Aimed at the middle, every type hits a ship crossing its path, at
    /// about the speed its burn gives (it burns all the way in).
    #[test]
    fn hits_at_full_speed() {
        for kind in 0..N_MISSILES {
            for (dist, speed) in [(20_000.0, 0.0), (40_000.0, 300.0), (8_000.0, 1_000.0)] {
                let shot = shoot(kind, DVec3::ZERO, dist, speed);
                assert!(shot.hit && shot.misses == 0, "{} missed at {dist} m, {speed} m/s", MISSILES[kind].name);
                // fast: most of the way to the speed a straight burn of
                // that distance gives
                let flat_out = (2.0 * MISSILES[kind].accel * dist).sqrt().min(MISSILES[kind].delta_v());
                assert!(shot.speed > 0.6 * flat_out, "{}: {:.0} m/s, flat out {flat_out:.0}", MISSILES[kind].name, shot.speed);
            }
        }
    }

    /// Aimed off the middle by the type's accuracy, the cheaper ones miss
    /// their first pass more often: about as often as `hit_chance` says.
    /// Those that miss come round and try again, so more hit in the end,
    /// and those that never do blow up when their fuel is gone.
    #[test]
    fn accuracy_decides_hits_and_misses_try_again() {
        let mut rng = Rng::new(7);
        let mut rates = Vec::new();
        for (kind, ty) in MISSILES.iter().enumerate() {
            let n = 100;
            let (mut first, mut any) = (0, 0);
            for _ in 0..n {
                let aim = aim_off(&mut rng, kind, 40.0);
                let shot = shoot(kind, aim, 20_000.0, 200.0);
                first += (shot.hit && shot.misses == 0) as usize;
                any += shot.hit as usize;
                if !shot.hit {
                    // it went round again, and blew up when it ran dry
                    assert!(shot.misses > 0);
                    assert!((shot.secs - ty.burn - EJECT_SECS).abs() < 1.0, "{}: spent after {} s", ty.name, shot.secs);
                }
            }
            let rate = first as f64 / n as f64;
            assert!((rate - ty.hit_chance()).abs() < 0.15, "{}: first pass hit {rate:.2}, expected {:.2}", ty.name, ty.hit_chance());
            // (the Mk1 hasn't the fuel to come round from a pass at full
            // speed; the others have)
            assert!(kind == 0 || any > first || first == n, "{}: no second tries hit", ty.name);
            rates.push(rate);
        }
        assert!(rates[0] < rates[1] && rates[1] <= rates[2], "{rates:?}");
    }
}
