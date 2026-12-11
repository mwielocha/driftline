//! Point defence: gatling turrets firing streams of small rounds, and the
//! traffic fighting back.
//!
//! A turret sits in an external slot (modules.rs) and turns to aim; it
//! fires fifteen rounds a second, each flying straight at 1.4 km/s on top
//! of the ship's own velocity, gone after 2.5 s (3.5 km). Aiming, it leads
//! its target (where it will be when the rounds get there). The player's
//! turrets have four modes, set in the Weapon control window: off;
//! defence (only missiles coming for the ship); offence (only the locked
//! ship, if near enough); and auto (both, missiles first). A round hitting a missile brings it down;
//! hitting a ship it does a little damage (weapons.rs, `hit_npc`).
//!
//! Ships of the traffic carry their own missile bays and turrets (npc.rs,
//! `Arms`). Their turrets always shoot at missiles coming for them; fired
//! on by the player they dodge each missile on its way, and fire their
//! own missiles back.

use crate::player::{Message, SimClock, Ship};
use crate::rng::Rng;
use crate::ship_model::{ShipModel, TurretHead, TurretSpin};
use crate::ships::{CLASSES, Design};
use crate::weapons::{Fx, Missiles, Side};
use crate::world::SystemModel;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;
use std::collections::HashMap;

/// rounds a turret's magazine holds (a Mk1 firing flat out empties it in
/// ten minutes: a few fights), and what one costs to buy, cr
pub const MAGAZINE: u32 = 6_000;
pub const ROUND_CR: f64 = 0.4;


/// rounds' speed off the barrel, m/s, and how long they fly, s
const MUZZLE: f64 = 1_400.0;
const ROUND_SECS: f64 = 2.5;
/// a turret engages within this range, m
pub const PDS_RANGE: f64 = 3_000.0;
/// What a turret of each mark does: rounds a second; the rounds' scatter
/// (rad); how far off it leads a target crossing its sights (a share of
/// how far the target crosses while the rounds fly); heat a round, and
/// heat shed a second (it overheats at 100); and how long, overheated, it
/// shuts down, s (game time).
pub struct GunSpec {
    pub rate: f64,
    pub scatter: f64,
    pub tracking: f64,
    pub heat: f64,
    pub cooling: f64,
    pub shutdown: f64,
    /// damage a round does to a ship, warhead points (15% more than they
    /// were when the hulls were made 15% stronger: the guns hurt as
    /// they did)
    pub points: f64,
}

/// (held on a target, a Mk1 overheats in some three seconds and shuts
/// down for four; a Mk3 lasts about four and is back in two)
/// (the fourth: Aegis's Bulwark, lasting some five seconds, back in one
/// and a half, its rounds heavier)
pub const SPECS: [GunSpec; 4] = [
    GunSpec { rate: 10.0, scatter: 0.008, tracking: 0.5, heat: 4.0, cooling: 6.0, shutdown: 4.0, points: 0.0575 },
    GunSpec { rate: 15.0, scatter: 0.005, tracking: 0.3, heat: 2.6, cooling: 10.0, shutdown: 3.0, points: 0.075 },
    GunSpec { rate: 22.0, scatter: 0.003, tracking: 0.15, heat: 1.8, cooling: 14.0, shutdown: 2.0, points: 0.092 },
    GunSpec { rate: 26.0, scatter: 0.0022, tracking: 0.1, heat: 1.4, cooling: 18.0, shutdown: 1.5, points: 0.1265 },
];

/// a turret's spec, by mark (or model)
pub fn spec(mk: u8) -> &'static GunSpec {
    &SPECS[(mk.clamp(1, 4) - 1) as usize]
}

/// Heat: above SLOWING a turret fires slower, down to half its rate
/// at HOT; there it shuts down for its mark's `shutdown`, cooling, then
/// fires again. Held on a target it comes to fire in bursts.
pub const SLOWING: f64 = 55.0;
const HOT: f64 = 100.0;

/// How fast a turret this hot fires, a share of its full rate.
pub fn heat_rate(heat: f64) -> f64 {
    if heat <= SLOWING { 1.0 } else { 1.0 - (heat - SLOWING) / (HOT - SLOWING) * 0.5 }
}

/// How many rounds a second a turret of mark `mk` fires as hot as it is
/// (none while it is shut down, overheated).
pub fn rounds_per_sec(mk: u8, heat: f64, overheated: bool) -> f64 {
    if overheated { 0.0 } else { spec(mk).rate * heat_rate(heat) }
}
/// how much a missile weaves on its way in, m, for its accuracy (the
/// better ones are harder to hit)
const MISSILE_WEAVE: f64 = 8.0;
/// how fast a turret turns, rad/s (game time)
const SLEW: f64 = 3.0;
/// it fires when on target to within this, rad
const ON_TARGET: f64 = 0.03;
/// what the traffic's turrets track the player's ship as
const PLAYER_AIM: u32 = u32::MAX;

/// How long a turret of mark `mk` takes to lock its fire control on a new
/// target before it fires, s: what lets a missile coming close behind
/// another through.
pub fn acquire_secs(mk: u8) -> f64 {
    [1.0, 0.8, 0.6, 0.5][(mk.clamp(1, 4) - 1) as usize]
}

/// How fast a target may cross a turret's sights (as it sees it, rad/s)
/// and still be followed by its fire control; faster, the track is lost
/// (a missile sprinting in close, or weaving).
pub fn track_rate(mk: u8) -> f64 {
    [0.25, 0.4, 0.6, 0.75][(mk.clamp(1, 4) - 1) as usize]
}

/// a round within this of a missile brings it down, m
const MISSILE_R: f64 = 2.5;
/// The share of a turret's rounds passing that close to a missile that
/// bring it down (the rest glance off its casing, or miss what matters),
/// by how well it tracks (its `tracking`, the share of a crossing target's
/// way it aims off by: the less, the better): a Mk1 one in four, a Mk2
/// near half, a Mk3 three in five, Aegis's Bulwark two in three.
pub fn kill_chance(tracking: f64) -> f64 {
    (0.25 + (0.5 - tracking)).clamp(0.2, 0.7)
}
/// a ship fired on fires a missile back this often, s, with no more than
/// this many in flight at a time
const NPC_FIRE_EVERY: f64 = 15.0;
const NPC_IN_FLIGHT: usize = 4;
/// at most this many in one salvo (one a bay)
const NPC_SALVO: usize = 3;
/// it fires back within this range, m
pub const NPC_FIRE_RANGE: f64 = 100_000.0;
/// it jinks the other way this often while dodging, s
const JINK_SECS: f64 = 5.0;

/// One round in flight.
struct Round {
    pos: DVec3,
    vel: DVec3,
    until: f64,
    owner: Side,
    /// what it does to a ship it hits, warhead points
    points: f64,
    /// the chance it brings down a missile it passes close to (its
    /// turret's tracking)
    kill: f64,
}

/// A turret's state: where it points (in its ship's frame), whether it is
/// firing, and its barrels' spin.
#[derive(Clone, Copy)]
pub struct Gun {
    aim: DVec3,
    pub firing: bool,
    /// rounds owed (fractions carry over)
    owed: f64,
    spin: f32,
    /// its heat (0..100), whether it has overheated (and is shut down),
    /// and for how much longer, s
    pub heat: f64,
    pub overheated: bool,
    pub shut: f64,
    /// its mark
    pub mk: u8,
    /// what it is tracking (its fire control locked on), and how long
    /// still before it can fire on it, s
    track: Option<u32>,
    acquire: f64,
}

#[derive(Resource)]
pub struct Guns {
    rounds: Vec<Round>,
    turrets: HashMap<Side, Vec<Gun>>,
    /// what the player's turrets shoot at, and where on a ship
    pub mode: PdsMode,
    pub aim: PdsAim,
    /// what the player's are doing, for the window
    pub doing: String,
    flown_to: f64,
    system: usize,
    rng: Rng,
}

impl Default for Guns {
    fn default() -> Self {
        Guns { rounds: Vec::new(), turrets: HashMap::new(), mode: PdsMode::Off, aim: PdsAim::Hull, doing: String::new(), flown_to: 0.0, system: usize::MAX, rng: Rng::new(0x6A7_11E6) }
    }
}

/// Where on the locked ship the player's turrets aim: its hull (the
/// middle), its weapons (racks, turrets, the railgun, those still
/// working, the nearest first) or its engines (the main engines; the
/// thrusters with them gone).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PdsAim {
    Hull,
    Weapons,
    Engines,
}

impl PdsAim {
    pub const ALL: [PdsAim; 3] = [PdsAim::Hull, PdsAim::Weapons, PdsAim::Engines];

    pub fn label(self) -> &'static str {
        match self {
            PdsAim::Hull => "Hull",
            PdsAim::Weapons => "Weapons",
            PdsAim::Engines => "Engines",
        }
    }
}

/// Where on ship `id` (at `p`, turned `q`) the player's turrets aim, by
/// `aim`, from `from`.
fn aim_point(fleet: &crate::npc::Fleet, id: u32, p: DVec3, q: DQuat, aim: PdsAim, from: DVec3) -> DVec3 {
    let Some(n) = fleet.npc(id) else { return p };
    let want: fn(crate::systems::Sys) -> bool = match aim {
        PdsAim::Hull => return p,
        PdsAim::Weapons => |s| s.weapon(),
        PdsAim::Engines => |s| s.drive(),
    };
    let fitted = crate::systems::Fitted::of_arms(&n.arms);
    let parts: Vec<(crate::systems::Sys, DVec3)> = fitted.external_at(n.class).into_iter().filter(|(s, ..)| want(*s) && n.health.get(*s) > 0.0).map(|(s, at, _)| (s, p + q * at)).collect();
    // (the main engines before the thrusters)
    let best = parts.iter().filter(|(s, _)| aim != PdsAim::Engines || s.kind == crate::modules::Kind::Engines).chain(parts.iter()).min_by(|a, b| (a.1 - from).length().partial_cmp(&(b.1 - from).length()).unwrap());
    best.map_or(p, |b| b.1)
}

/// What the player's turrets shoot at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PdsMode {
    Off,
    /// only missiles coming for the ship
    Defence,
    /// only the locked ship
    Offence,
    /// both, missiles first
    Auto,
}

impl PdsMode {
    pub const ALL: [PdsMode; 4] = [PdsMode::Off, PdsMode::Defence, PdsMode::Offence, PdsMode::Auto];

    pub fn label(self) -> &'static str {
        match self {
            PdsMode::Off => "Off",
            PdsMode::Defence => "Defence",
            PdsMode::Offence => "Offence",
            PdsMode::Auto => "Auto",
        }
    }

    fn defends(self) -> bool {
        matches!(self, PdsMode::Defence | PdsMode::Auto)
    }

    fn attacks(self) -> bool {
        matches!(self, PdsMode::Offence | PdsMode::Auto)
    }
}

impl Guns {
    /// the player's turrets as they are
    pub fn player(&self) -> &[Gun] {
        self.turrets.get(&Side::Player).map_or(&[], |g| g.as_slice())
    }

    /// any rounds flying (time is held down while they are)
    /// rounds in the player's fight: its own, or within `range` of `at`
    pub fn near(&self, at: DVec3, range: f64) -> bool {
        self.rounds.iter().any(|r| r.owner == Side::Player || (r.pos - at).length() < range)
    }
}

/// The point defence turrets of ship class `class` with its external
/// slots `slots`: each one's pivot and the way out, in the ship's frame.
fn mounts(class: usize, slots: &crate::modules::Slots) -> Vec<(DVec3, DVec3)> {
    let Design::Modular(f) = &CLASSES[class].design;
    (0..slots.marks(crate::modules::Kind::Pds).count())
        .map(|p| {
            let (at, out) = crate::ship_model::turret_mount(f, slots.of(crate::modules::Kind::Pds, p));
            (at.as_dvec3(), out.as_dvec3())
        })
        .collect()
}

/// How far to roll the ship (rad, about its long axis, + turning its X
/// toward its Y) to bring the turret whose side faces nearest the way
/// to `d` (ship frame) round to face it; None if `d` is near the long
/// axis (ahead or astern: rolling won't clear the hull).
fn roll_to_bear(mounts: &[(DVec3, DVec3)], d: DVec3) -> Option<f64> {
    if d.truncate().length() < 0.25 * d.length() {
        return None;
    }
    let want = d.y.atan2(d.x);
    mounts
        .iter()
        .filter(|(_, out)| out.truncate().length() > 0.3)
        .map(|(_, out)| {
            let r = want - out.y.atan2(out.x);
            // (the short way round)
            (r + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
        })
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
}

/// Ship class `class`'s hull, for what it shades from its own turrets:
/// sections along its length (z from, z to, radius), ship frame.
fn hull(class: usize) -> Vec<(f64, f64, f64)> {
    let Design::Modular(f) = &CLASSES[class].design;
    let l = f.layout();
    let r = f.cabin_r;
    let sr = f.cabin.section_r(r) as f64;
    let spine = f.rack_half() as f64 * 1.1;
    vec![
        (l.nose as f64, l.ports_from as f64, f.cabin.nose_r(r) as f64),
        (l.ports_from as f64, l.capsule_end as f64, sr),
        (l.capsule_end as f64, l.spine_end as f64, spine),
        (l.spine_end as f64, l.prop_end as f64, l.half_width as f64),
        (l.prop_end as f64, (l.prop_end + l.bell_len) as f64, l.half_width as f64 * 0.8),
    ]
}

/// Does the hull block a shot from `from` along `dir` (ship frame)?
fn blocked(hull: &[(f64, f64, f64)], from: DVec3, dir: DVec3) -> bool {
    hull.iter().any(|&(z0, z1, r)| {
        if z1 <= z0 || r <= 0.0 {
            return false;
        }
        // across the axis: |from.xy + dir.xy t| = r
        let (px, py, dx, dy) = (from.x, from.y, dir.x, dir.y);
        let a = dx * dx + dy * dy;
        let b = 2.0 * (px * dx + py * dy);
        let c = px * px + py * py - r * r;
        // along its length, between its ends
        let along = |t: f64| t > 1e-3 && (from.z + dir.z * t) >= z0 && (from.z + dir.z * t) <= z1;
        if a > 1e-12 {
            let disc = b * b - 4.0 * a * c;
            if disc >= 0.0 {
                let q = disc.sqrt();
                if along((-b - q) / (2.0 * a)) || along((-b + q) / (2.0 * a)) {
                    return true;
                }
            }
        }
        // through an end
        [z0, z1].into_iter().any(|z| {
            if dir.z.abs() < 1e-9 {
                return false;
            }
            let t = (z - from.z) / dir.z;
            t > 1e-3 && (px + dx * t).powi(2) + (py + dy * t).powi(2) <= r * r
        })
    })
}

/// The time a round fired now from `rel` back (relative to the target)
/// meets a target closing at `vrel`: |rel + vrel t| = MUZZLE t. None if
/// it can't catch it.
fn lead(rel: DVec3, vrel: DVec3) -> Option<f64> {
    // (vrel.vrel - M^2) t^2 + 2 rel.vrel t + rel.rel = 0
    let a = vrel.length_squared() - MUZZLE * MUZZLE;
    let b = 2.0 * rel.dot(vrel);
    let c = rel.length_squared();
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let r = disc.sqrt();
    [(-b - r) / (2.0 * a), (-b + r) / (2.0 * a)].into_iter().filter(|t| *t > 0.0).min_by(|x, y| x.partial_cmp(y).unwrap())
}

/// A shooter this frame: who, where, how fast, its attitude, its
/// turrets, and what they may shoot at (in order: the first in range
/// that can be reached).
struct Shooter {
    side: Side,
    class: usize,
    pos: DVec3,
    vel: DVec3,
    rot: DQuat,
    mounts: Vec<(DVec3, DVec3)>,
    /// its turrets' marks, and how whole each is
    marks: Vec<u8>,
    health: Vec<f32>,
    targets: Vec<Aim>,
    /// rounds left in each turret's magazine (the traffic's: no end)
    ammo: Vec<u32>,
}

/// Something a turret may shoot at: where, how fast, and how much it
/// weaves (m: missiles, by their accuracy).
#[derive(Clone, Copy)]
struct Aim {
    /// what it is: a missile's id, or a ship's
    id: u32,
    pos: DVec3,
    vel: DVec3,
    weave: f64,
    /// how fast it jinks across the turret's sights, m/s (a missile's, in
    /// its sprint)
    jink: f64,
}

/// Aim the turrets, fire them, fly the rounds and see what they hit; and
/// the traffic's ships fight back.
#[allow(clippy::too_many_arguments)]
pub fn guns(
    mut fx: Fx,
    clock: Res<SimClock>,
    mut guns: ResMut<Guns>,
    mut missiles: ResMut<Missiles>,
    mut fleet: ResMut<crate::npc::Fleet>,
    mut model: ResMut<SystemModel>,
    mut ship: ResMut<Ship>,
    mut msg: ResMut<Message>,
) {
    if guns.system != model.index {
        guns.system = model.index;
        guns.rounds.clear();
        guns.turrets.clear();
        guns.flown_to = clock.t;
    }
    let (t0, t1) = (guns.flown_to, clock.t);
    guns.flown_to = t1;
    if t1 <= t0 {
        ship.pds_roll = None;
        return;
    }
    let dt = t1 - t0;
    let in_flight: Vec<(u32, DVec3, DVec3, Side, Side, usize)> = missiles.states().collect();

    // ---- the traffic: dodging, firing back
    npc_combat(&mut fx, &mut fleet, &mut missiles, &mut ship, &mut msg, &in_flight, t1);

    // ---- who shoots, at what
    let mut shooters = Vec::new();
    let pds = ship.fit.mk(crate::modules::Kind::Pds) as usize;
    let mode = guns.mode;
    let weave = |kind: usize| crate::weapons::MISSILES[kind].accuracy * MISSILE_WEAVE;
    if pds > 0 && mode != PdsMode::Off && !ship.docked {
        let mut near: Vec<(f64, Aim)> = in_flight
            .iter()
            .filter(|m| mode.defends() && m.3 == Side::Player && m.4 != Side::Player)
            .map(|m| ((m.1 - ship.pos).length(), Aim { id: m.0, pos: m.1, vel: m.2, weave: weave(m.5), jink: crate::weapons::JINK[m.5.min(2)] }))
            .filter(|m| m.0 < PDS_RANGE)
            .collect();
        // the nearest missiles first; then the locked ship
        near.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let mut targets: Vec<Aim> = near.into_iter().map(|t| t.1).collect();
        let missile_threats = targets.len();
        if let Some((id, (p, v, q))) = ship.lock.filter(|_| mode.attacks() && ship.lock_t >= crate::weapons::LOCK_SECS).and_then(|id| crate::weapons::target_of(&fleet, &ship, id).map(|s| (id, s))) {
            if (p - ship.pos).length() < PDS_RANGE {
                // (an object in space: its middle)
                let aim = if crate::objects::is_object(id) { p } else { aim_point(&fleet, id, p, q, guns.aim, ship.pos) };
                targets.push(Aim { id, pos: aim, vel: v, weave: 0.0, jink: 0.0 });
            }
        }
        guns.doing = if missile_threats > 0 {
            format!("tracking {missile_threats} torpedo{}", if missile_threats == 1 { "" } else { "es" })
        } else if targets.is_empty() {
            match mode {
                PdsMode::Defence => "no torpedoes coming".into(),
                PdsMode::Offence if ship.lock.is_none() => "no lock".into(),
                _ => "nothing in range".into(),
            }
        } else {
            "firing at the locked ship".into()
        };
        shooters.push(Shooter {
            side: Side::Player,
            class: ship.class,
            pos: ship.pos,
            vel: ship.vel,
            rot: ship.rot,
            mounts: mounts(ship.class, ship.fit.slots()),
            marks: ship.fit.turrets().to_vec(),
            health: (0..pds).map(|k| ship.health.of(crate::modules::Kind::Pds, k)).collect(),
            targets,
            ammo: ship.pds_ammo[..pds.min(6)].to_vec(),
        });
    } else {
        guns.doing = if pds == 0 { String::new() } else if ship.docked { "off (docked)".into() } else { "off".into() };
    }
    for (id, p, v, q, _) in fleet.live_states() {
        let Some(n) = fleet.npc(id) else { continue };
        if n.arms.turrets.is_empty() {
            continue;
        }
        let mut near: Vec<(f64, Aim)> = in_flight
            .iter()
            .filter(|m| m.3 == Side::Npc(id))
            .map(|m| ((m.1 - p).length(), Aim { id: m.0, pos: m.1, vel: m.2, weave: weave(m.5), jink: crate::weapons::JINK[m.5.min(2)] }))
            .filter(|m| m.0 < PDS_RANGE)
            .collect();
        near.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let mut targets: Vec<Aim> = near.into_iter().map(|t| t.1).collect();
        // fired on, it shoots at the player too, when near enough
        if n.alert_until > t1 && !ship.docked && (ship.pos - p).length() < PDS_RANGE {
            targets.push(Aim { id: PLAYER_AIM, pos: ship.pos, vel: ship.vel, weave: 0.0, jink: 0.0 });
            let who = n.name.clone();
            ship.fired_on(t1, format!("{who}'s guns"));
        }
        if targets.is_empty() {
            continue;
        }
        shooters.push(Shooter {
            side: Side::Npc(id),
            class: n.class,
            pos: p,
            vel: v,
            rot: q,
            mounts: mounts(n.class, &n.arms.slots()),
            marks: n.arms.turrets.clone(),
            health: (0..n.arms.turrets.len()).map(|k| n.health.of(crate::modules::Kind::Pds, k)).collect(),
            targets,
            ammo: vec![u32::MAX; n.arms.turrets.len()],
        });
    }

    // ---- every turret cools
    for g in guns.turrets.values_mut() {
        for gun in g.iter_mut() {
            gun.firing = false;
        }
    }

    // ---- aim and fire
    let mut fired: Vec<Round> = Vec::new();
    let mut seen = Vec::new();
    let mut player_blocked = false;
    let mut player_roll = None;
    let mut player_dry = false;
    for s in shooters.iter_mut() {
        seen.push(s.side);
        let shade = hull(s.class);
        let mut any_shot = false;
        let mut any_blocked = false;
        // (the first target the hull hid, the way to it in the ship's frame)
        let mut hidden: Option<DVec3> = None;
        let n = s.mounts.len();
        let Guns { turrets, rng, .. } = &mut *guns;
        let turrets = turrets.entry(s.side).or_insert_with(Vec::new);
        turrets.resize(n, Gun { aim: DVec3::NEG_Z, firing: false, owed: 0.0, spin: 0.0, heat: 0.0, overheated: false, shut: 0.0, mk: 1, track: None, acquire: 0.0 });
        for (k, (at, out)) in s.mounts.iter().enumerate() {
            let mk = s.marks.get(k).copied().unwrap_or(1);
            let sp = spec(mk);
            let gun = &mut turrets[k];
            gun.mk = mk;
            let muzzle = s.pos + s.rot * (*at + *out * 0.2);
            // the first target it can reach, and not through its own hull
            let local_muzzle = *at + *out * 0.2;
            // damaged, it jams now and then (wrecked, it never fires)
            let jammed = crate::systems::fails(s.health.get(k).copied().unwrap_or(1.0), crate::systems::roll());
            // (what it can fire on: in reach, not behind its own hull, and
            // not crossing its sights faster than its fire control follows)
            let mut reach = |a: &Aim| {
                let rel = a.pos - muzzle;
                let t = lead(rel, a.vel - s.vel)?;
                let dir = (rel + (a.vel - s.vel) * t).normalize();
                if t >= ROUND_SECS {
                    return None;
                }
                if blocked(&shade, local_muzzle, s.rot.inverse() * dir) {
                    any_blocked = true;
                    hidden.get_or_insert(s.rot.inverse() * dir);
                    return None;
                }
                let vrel = a.vel - s.vel;
                let los = rel.normalize_or_zero();
                let rate = ((vrel - los * vrel.dot(los)).length() + a.jink) / rel.length().max(1.0);
                (rate <= track_rate(mk)).then_some((dir, *a, t))
            };
            // it keeps to what it tracks while it can; else the first it can
            let kept = gun.track.and_then(|id| s.targets.iter().find(|a| a.id == id)).and_then(|a| reach(a));
            let shot = if jammed { None } else { kept.or_else(|| s.targets.iter().find_map(|a| reach(a))) };
            // a new track (or one lost and found again): a moment to lock
            // on before it fires
            match shot {
                Some((_, a, _)) if gun.track != Some(a.id) => {
                    gun.track = Some(a.id);
                    gun.acquire = acquire_secs(mk);
                }
                None => gun.track = None,
                _ => {}
            }
            any_shot |= shot.is_some();
            let Some((dir, aim, flight)) = shot else {
                gun.owed = 0.0;
                continue;
            };
            // turn towards it
            let want = s.rot.inverse() * dir;
            let angle = gun.aim.angle_between(want);
            if angle > 1e-9 {
                let axis = gun.aim.cross(want).try_normalize().unwrap_or_else(|| gun.aim.any_orthonormal_vector());
                gun.aim = (DQuat::from_axis_angle(axis, angle.min(SLEW * dt)) * gun.aim).normalize();
            }
            if gun.acquire > 0.0 {
                gun.acquire -= dt;
                gun.owed = 0.0;
                continue;
            }
            if gun.overheated || gun.aim.angle_between(want) > ON_TARGET {
                gun.owed = 0.0;
                continue;
            }
            // its magazine empty: silent
            if s.ammo.get(k).is_some_and(|&a| a == 0) {
                gun.owed = 0.0;
                player_dry |= s.side == Side::Player;
                continue;
            }
            gun.firing = true;
            let rate = sp.rate * heat_rate(gun.heat);
            gun.owed += rate * dt;
            // where each round goes: the scatter, and how well it tracks a
            // target crossing its sights (and a missile's weaving)
            let rel = aim.pos - muzzle;
            let los = rel.normalize();
            let vrel = aim.vel - s.vel;
            let crossing = (vrel - los * vrel.dot(los)).length();
            let track_err = sp.tracking * crossing * flight + aim.weave;
            let point = muzzle + dir * rel.length();
            let (side_a, side_b) = (los.any_orthonormal_vector(), los.cross(los.any_orthonormal_vector()));
            while gun.owed >= 1.0 {
                if let Some(a) = s.ammo.get_mut(k) {
                    if *a == 0 {
                        gun.owed = 0.0;
                        break;
                    }
                    *a -= 1;
                }
                gun.owed -= 1.0;
                let (x, y, u) = (rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.f64());
                let (ex, ey, eu) = (rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.f64());
                let off = (side_a * ex + side_b * ey).normalize_or_zero() * track_err * eu;
                let d0 = (point + off - muzzle).normalize();
                let d = (d0 + (side_a * x + side_b * y) * sp.scatter * u.sqrt()).normalize();
                // spread through the frame, so a burst isn't one clump;
                // out of the barrels' ends, where the turret points
                let back = gun.owed / rate;
                let tip = s.pos + s.rot * (*at + gun.aim * (crate::ship_model::TURRET_MUZZLE * crate::ship_model::PDS_SCALE) as f64);
                fired.push(Round { pos: tip + d * MUZZLE * back, vel: s.vel + d * MUZZLE, until: t1 + ROUND_SECS - back, owner: s.side, points: sp.points, kill: kill_chance(sp.tracking) });
                gun.heat += sp.heat;
                if gun.heat >= HOT {
                    gun.overheated = true;
                    gun.shut = sp.shutdown;
                    gun.owed = 0.0;
                    break;
                }
            }
        }
        // every turret with a target in reach has it behind the hull
        if s.side == Side::Player && any_blocked && !any_shot {
            player_blocked = true;
            player_roll = hidden.and_then(|d| roll_to_bear(&s.mounts, d));
        }
    }
    // the hull in the way of them all: the ship rolled to bring the
    // nearest turret round to it (none rolled with the turrets off, or
    // the target dead ahead or astern, where rolling won't clear it)
    ship.pds_roll = if guns.mode != PdsMode::Off && ship.wrecked.is_none() { player_roll } else { None };
    if player_blocked && guns.mode != PdsMode::Off {
        guns.doing = if ship.pds_roll.is_some() { "target behind the hull: rolling to bring a turret round".into() } else { "target behind the hull: turn the ship".into() };
    }
    // what the player's turrets fired, out of their magazines
    if let Some(s) = shooters.iter().find(|s| s.side == Side::Player) {
        for (k, &a) in s.ammo.iter().enumerate() {
            ship.pds_ammo[k] = a;
        }
        if player_dry {
            guns.doing = if s.ammo.iter().all(|&a| a == 0) { "OUT OF ROUNDS: refill at a shipyard".into() } else { "a turret is out of rounds".into() };
        }
    }
    // cooling, all the time
    for g in guns.turrets.values_mut() {
        for gun in g.iter_mut() {
            gun.heat = (gun.heat - spec(gun.mk).cooling * dt).max(0.0);
            gun.shut = (gun.shut - dt).max(0.0);
            if gun.overheated && gun.shut <= 0.0 {
                gun.overheated = false;
            }
        }
    }
    for (side, turrets) in guns.turrets.iter_mut() {
        if !seen.contains(side) {
            for g in turrets.iter_mut() {
                g.firing = false;
            }
        }
    }

    // ---- fly the rounds, and see what they hit this frame (everything
    // moving straight on through it)
    let player = (ship.pos - ship.vel * dt, ship.pos, CLASSES[ship.class].length as f64 * 0.35);
    let ships: Vec<(u32, DVec3, DVec3, f64)> = fleet
        .live_states()
        .map(|(id, p, v, ..)| (id, p - v * dt, p, fleet.npc(id).map_or(15.0, |n| CLASSES[n.class].length as f64 * 0.35)))
        // (and the objects in space)
        .chain(ship.objects.iter().map(|o| (o.id, o.pos - o.vel * dt, o.pos, o.kind.size() as f64 * 0.35)))
        .collect();
    // missiles brought down, and by whom
    let mut downed: Vec<u32> = Vec::new();
    let mut downed_by: Vec<Side> = Vec::new();
    let mut ship_hits: Vec<(Side, DVec3, Side, f64)> = Vec::new();
    guns.rounds.retain_mut(|r| {
        let p0 = r.pos;
        r.pos += r.vel * dt;
        let p1 = r.pos;
        let near = |q0: DVec3, q1: DVec3| {
            let (a, b) = (p0 - q0, p1 - q1);
            let d = b - a;
            let s = if d.length_squared() > 0.0 { (-a.dot(d) / d.length_squared()).clamp(0.0, 1.0) } else { 1.0 };
            ((a + d * s).length(), q0.lerp(q1, s) + a + d * s)
        };
        for m in &in_flight {
            if m.4 == r.owner || downed.contains(&m.0) {
                continue;
            }
            // (a round that close: a hit, which may glance off; the roll
            // by where the round is and which missile)
            let roll = ((p1.x.to_bits() ^ p1.y.to_bits().rotate_left(21) ^ p1.z.to_bits().rotate_left(42) ^ m.0 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f64 / (1u64 << 24) as f64;
            if near(m.1 - m.2 * dt, m.1).0 < MISSILE_R && roll < r.kill {
                downed.push(m.0);
                downed_by.push(r.owner);
                return false;
            }
        }
        if r.owner != Side::Player && !ship.docked {
            let (d, at) = near(player.0, player.1);
            if d < player.2 {
                ship_hits.push((Side::Player, at, r.owner, r.points));
                return false;
            }
        }
        for (id, q0, q1, rad) in &ships {
            if r.owner == Side::Npc(*id) {
                continue;
            }
            let (d, at) = near(*q0, *q1);
            if d < *rad {
                ship_hits.push((Side::Npc(*id), at, r.owner, r.points));
                return false;
            }
        }
        r.until > t1
    });
    // (the rounds fired this frame are where they are at its end already)
    guns.rounds.extend(fired);
    for (id, by) in downed.into_iter().zip(downed_by) {
        let Some(m) = in_flight.iter().find(|m| m.0 == id) else { continue };
        let name = |side: Side| match side {
            Side::Npc(o) => fleet.npc(o).map_or("a ship".to_string(), |n| n.name.clone()),
            Side::Player => "you".to_string(),
        };
        // (others' missiles shot down: only near the player)
        let heard = by == Side::Player || m.4 == Side::Player || (m.1 - ship.pos).length() < crate::npc::NEWS_RANGE;
        if heard {
            msg.show(match (by, m.4) {
                (Side::Player, _) => format!("Point defence shot down a torpedo from {}.", name(m.4)),
                (_, Side::Player) => format!("Your torpedo was shot down by {}'s point defence.", name(by)),
                _ => format!("{} shot down a torpedo.", name(by)),
            });
        }
        missiles.shoot_down(&mut fx, id, t1);
        if ship.target_ship == Some(id) {
            ship.target_ship = None;
        }
    }
    // hits on ships: a little blast now and then, the damage summed
    let mut sum: HashMap<Side, (f64, DVec3, Side)> = HashMap::new();
    for (who, at, by, points) in ship_hits {
        let e = sum.entry(who).or_insert((0.0, at, by));
        e.0 += points;
        e.1 = at;
    }
    for (who, (points, at, by)) in sum {
        match who {
            Side::Npc(id) => {
                let mut rng = Rng::new(guns.rng.next_u64());
                crate::weapons::hit_npc(&mut fx, &mut fleet, &mut model, &mut ship, &mut msg, &mut rng, id, points, at, t1, by, true);
            }
            Side::Player => {
                let by = match by {
                    Side::Npc(o) => format!("gunfire from {}", fleet.npc(o).map_or("?".to_string(), |n| n.name.clone())),
                    Side::Player => "your own gunfire".into(),
                };
                crate::weapons::hit_player(&mut fx, &mut ship, &model, &mut msg, points, at, t1, &by, true);
            }
        }
        fx.blast(at, DVec3::ZERO, t1, 1.5, 0.12);
    }
}

/// The traffic fighting back: ships fired on dodge the missiles coming
/// for them, across their path and jinking, and fire missiles of their
/// own at the player.
fn npc_combat(fx: &mut Fx, fleet: &mut crate::npc::Fleet, missiles: &mut Missiles, ship: &mut Ship, msg: &mut Message, in_flight: &[(u32, DVec3, DVec3, Side, Side, usize)], t: f64) {
    let states: Vec<(u32, DVec3, DVec3, DQuat, bool)> = fleet.live_states().collect();
    for (id, p, v, q, docked) in states {
        let Some(n) = fleet.npc(id) else { continue };
        let alerted = n.alert_until > t;
        // dodge: across the line of the nearest missile coming for it,
        // switching sides now and then
        let threat = in_flight
            .iter()
            .filter(|m| m.3 == Side::Npc(id))
            .min_by(|a, b| (a.1 - p).length().partial_cmp(&(b.1 - p).length()).unwrap());
        // near enough for its turrets: it turns its nose on the missile, so
        // that every turret (round the capsule) has a clear shot past the
        // bow, and stops dodging
        let has_pds = !n.arms.turrets.is_empty();
        let face = threat.filter(|m| has_pds && !docked && (m.1 - p).length() < PDS_RANGE * 1.3).map(|m| (m.1 - p).normalize_or(DVec3::NEG_Z));
        fleet.set_face(id, face);
        // (one coming from a raider: dodged whether or not it is roused)
        let evade = threat.filter(|m| (alerted || m.4 != Side::Player) && !docked && face.is_none()).map(|m| {
            let line = (p - m.1).normalize_or(DVec3::X);
            let side = line.any_orthonormal_vector();
            let phase = ((t / JINK_SECS) as i64 + id as i64) % 4;
            let a = phase as f64 * std::f64::consts::FRAC_PI_2;
            (DQuat::from_axis_angle(line, a) * side + line * 0.3).normalize()
        });
        fleet.set_evade(id, evade);
        // a raider: at its prey, in range
        if let Some(prey) = fleet.prey_of(id) {
            let n = fleet.npc(id).unwrap();
            let target = fleet.state(prey);
            if let (false, Some((tp, _, _))) = (n.arms.missiles.is_empty() || t < n.next_fire || missiles.fired_by(Side::Npc(id)) >= NPC_IN_FLIGHT, target) {
                if (tp - p).length() <= NPC_FIRE_RANGE {
                    let (class, bays) = (n.class, n.arms.bays as usize);
                    let size = fleet.npc(prey).map_or(30.0, |v| CLASSES[v.class].length as f64);
                    let n = fleet.npc_mut(id).unwrap();
                    n.next_fire = t + NPC_FIRE_EVERY;
                    // a salvo: one a bay, side by side
                    for _ in 0..bays.clamp(1, NPC_SALVO) {
                        let Some(kind) = n.arms.missiles.pop() else { break };
                        let Design::Modular(f) = &CLASSES[class].design;
                        let b = (n.arms.missiles.len() / crate::weapons::SLOTS).min(bays.saturating_sub(1));
                        let (at, out) = crate::ship_model::bay_pod(f, b);
                        let at = at + crate::ship_model::rack_turn(out) * crate::ship_model::rack_slot(n.arms.missiles.len() % crate::weapons::SLOTS, crate::weapons::SLOTS);
                        crate::weapons::launch(fx, missiles, kind as usize, Side::Npc(id), Side::Npc(prey), size, p + q * at.as_dvec3(), v, q * out.as_dvec3(), q, t, 1.0);
                    }
                }
            }
            continue;
        }
        // fire back at the player, if it carries missiles and the player
        // is in range
        let n = fleet.npc(id).unwrap();
        if !alerted || ship.docked || n.arms.missiles.is_empty() || t < n.next_fire {
            continue;
        }
        if (ship.pos - p).length() > NPC_FIRE_RANGE || missiles.fired_by(Side::Npc(id)) >= NPC_IN_FLIGHT {
            continue;
        }
        let class = n.class;
        let bays = n.arms.bays as usize;
        let n = fleet.npc_mut(id).unwrap();
        n.next_fire = t + NPC_FIRE_EVERY;
        // a salvo: one a bay, side by side (a damaged bay may not let its
        // missile go)
        let size = CLASSES[ship.class].length as f64;
        let name = n.name.clone();
        let mut fired: Vec<usize> = Vec::new();
        for _ in 0..bays.clamp(1, NPC_SALVO) {
            if n.arms.missiles.is_empty() {
                break;
            }
            let b = ((n.arms.missiles.len() - 1) / crate::weapons::SLOTS).min(bays.saturating_sub(1));
            if crate::systems::fails(n.health.of(crate::modules::Kind::MissileBay, b), crate::systems::roll()) {
                continue;
            }
            let kind = n.arms.missiles.pop().unwrap() as usize;
            let Design::Modular(f) = &CLASSES[class].design;
            let b = (n.arms.missiles.len() / crate::weapons::SLOTS).min(bays.saturating_sub(1));
            let (at, out) = crate::ship_model::bay_pod(f, b);
            let at = at + crate::ship_model::rack_turn(out) * crate::ship_model::rack_slot(n.arms.missiles.len() % crate::weapons::SLOTS, crate::weapons::SLOTS);
            crate::weapons::launch(fx, missiles, kind, Side::Npc(id), Side::Player, size, p + q * at.as_dvec3(), v, q * out.as_dvec3(), q, t, 1.0);
            fired.push(kind);
        }
        if let Some(&kind) = fired.first() {
            let what = if fired.len() == 1 { format!("a {}", crate::weapons::MISSILES[kind].name) } else { format!("a salvo of {} torpedoes", fired.len()) };
            msg.show(format!("TORPEDO: {name} fires {what} at you!"));
            ship.fired_on(t, format!("{name}'s {}", crate::weapons::MISSILES[kind].name));
        }
    }
}

/// Turn the turrets' heads to where they aim, and spin the barrels of
/// those firing; draw the rounds as streaks of tracer.
#[allow(clippy::type_complexity)]
pub fn show(
    time: Res<Time>,
    ship: Res<Ship>,
    mut guns: ResMut<Guns>,
    mut heads: Query<(&TurretHead, &ChildOf, &mut Transform, &Children), Without<TurretSpin>>,
    mut spins: Query<&mut Transform, (With<TurretSpin>, Without<TurretHead>)>,
    owners: Query<(Has<ShipModel>, Option<&crate::npc::NpcModel>)>,
    mut gizmos: Gizmos,
    clock: Res<crate::player::SimClock>,
) {
    let dt = time.delta_secs();
    for g in guns.turrets.values_mut() {
        for gun in g.iter_mut() {
            if gun.firing {
                gun.spin += dt * 40.0;
            }
        }
    }
    for (head, parent, mut tr, children) in heads.iter_mut() {
        let Ok((mine, npc)) = owners.get(parent.parent()) else { continue };
        let side = if mine {
            Side::Player
        } else if let Some(n) = npc {
            Side::Npc(n.0)
        } else {
            continue;
        };
        let Some(gun) = guns.turrets.get(&side).and_then(|g| g.get(head.0)) else { continue };
        tr.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, gun.aim.as_vec3());
        for &c in children {
            if let Ok(mut s) = spins.get_mut(c) {
                s.rotation = Quat::from_rotation_z(gun.spin);
            }
        }
    }
    // tracer: a short bright streak behind each round, no longer than it
    // has flown (so none reaches back behind the barrels)
    for r in &guns.rounds {
        let rel = (r.pos - ship.pos).as_vec3();
        let flown = ((clock.t - (r.until - ROUND_SECS)) * MUZZLE).clamp(0.0, 14.0);
        let back = ((r.vel - ship.vel).normalize_or(DVec3::Z) * flown).as_vec3();
        gizmos.line(rel - back, rel, Color::linear_rgb(6.0, 3.5, 1.0));
    }
}

/// Set what the player's turrets shoot at.
pub fn set_mode(guns: &mut Guns, mode: PdsMode, msg: &mut Message) {
    if guns.mode == mode {
        return;
    }
    guns.mode = mode;
    msg.show(match mode {
        PdsMode::Off => "Point defence off.",
        PdsMode::Defence => "Point defence: defence (incoming torpedoes only).",
        PdsMode::Offence => "Point defence: offence (the locked ship only).",
        PdsMode::Auto => "Point defence: auto (incoming torpedoes first, then the locked ship).",
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A turret on the capsule's side can't fire through the ship, but has
    /// clear shots out to its side and forward past the bow; so a ship
    /// turned nose-on to a missile has every turret on it.
    #[test]
    fn rolls_the_short_way_to_a_turret() {
        // turrets on either side (+X, -X): a target up (+Y) is a quarter
        // turn from both; one off to +X a little up, a small roll
        let mounts = [(DVec3::ZERO, DVec3::X), (DVec3::ZERO, DVec3::NEG_X)];
        let r = roll_to_bear(&mounts, DVec3::new(1.0, 0.3, 0.0)).unwrap();
        assert!((r - 0.3f64.atan()).abs() < 1e-9);
        let r = roll_to_bear(&mounts, DVec3::new(-1.0, -0.2, 0.0)).unwrap();
        assert!((r - 0.2f64.atan()).abs() < 1e-9, "{r}");
        assert!((roll_to_bear(&mounts, DVec3::Y).unwrap().abs() - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        // dead ahead: no roll clears the hull
        assert!(roll_to_bear(&mounts, DVec3::new(0.1, 0.0, -1.0)).is_none());
    }

    #[test]
    fn the_hull_shades_its_turrets() {
        for class in 0..CLASSES.len() {
            let hull = hull(class);
            for (at, out) in mounts(class, &crate::modules::Slots::standard(0, 1, &[1, 1], 0)) {
                let muzzle = at + out * 0.2;
                assert!(!blocked(&hull, muzzle, out), "class {class}: blocked firing outwards");
                assert!(blocked(&hull, muzzle, -out), "class {class}: fires through the hull");
                // forward past the bow, a little out
                assert!(!blocked(&hull, muzzle, (DVec3::NEG_Z + out * 0.05).normalize()), "class {class}: no shot past the bow");
            }
        }
    }

    /// Leading a target: a round fired along the answer meets it.
    #[test]
    fn leads_its_target() {
        for (rel, vrel) in [(DVec3::new(0.0, 0.0, -2000.0), DVec3::new(300.0, 0.0, 0.0)), (DVec3::new(1500.0, 200.0, -800.0), DVec3::new(-900.0, 100.0, 400.0))] {
            let t = lead(rel, vrel).expect("reachable");
            let dir = (rel + vrel * t).normalize();
            let miss = (dir * MUZZLE * t - (rel + vrel * t)).length();
            assert!(miss < 1e-6, "misses by {miss}");
        }
        // running away faster than the rounds: no shot
        assert!(lead(DVec3::new(0.0, 0.0, -2000.0), DVec3::new(0.0, 0.0, -2000.0)).is_none());
    }
}
