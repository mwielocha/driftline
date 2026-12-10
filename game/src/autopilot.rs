//! The autopilot (P): flies to the target and stops there.
//!
//! It steers by the velocity it wants relative to the target: straight at
//! the stopping point, as fast as the ship can still brake from in the
//! distance left, allowing for the time it takes to turn round. Far out
//! that is faster than the ship is going, so it burns towards the target;
//! once the ship is as fast as the braking curve allows, the wanted
//! acceleration flips, the ship turns round mid-way and brakes along the
//! curve. It allows for gravity throughout.
//!
//! Where it stops depends on the target: a station within docking range,
//! and then it docks; a planet at a low orbit, and then it burns sideways
//! into a circular orbit; a star at a few radii, also into orbit.

use crate::world::{BodyKind, SystemModel};
use bevy::math::DVec3;

/// the share of the main engine the braking curve plans on, leaving the
/// rest for corrections
const BRAKE_SHARE: f64 = 0.6;
/// seconds the ship takes to turn round (in real time at x1, in game time
/// faster, when the autopilot turns it in the physics steps)
#[cfg_attr(not(test), allow(dead_code))]
const FLIP_SECS: f64 = 3.5;
/// how quickly it closes the gap to the wanted velocity, s
const TAU: f64 = 2.0;
/// the retro thrusters (pushing against the nose), m/s^2
#[cfg_attr(not(test), allow(dead_code))]
const RETRO: f64 = 3.0;
/// how gently it settles on the stopping point: the last stretch is
/// closed at (distance left) / SETTLE, s
const SETTLE: f64 = 5.0;
/// where it stops short of a station, m
pub const STATION_STOP: f64 = 1_000.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// flying to the stopping point
    Approach,
    /// at the stopping point of a planet or star: burning into orbit
    Orbit,
}

#[derive(Clone, Copy, Debug)]
pub struct Autopilot {
    pub target: usize,
    pub phase: Phase,
    /// turned round and braking: from then on the nose stays on the
    /// braking side, and the braking curve no longer allows for a turn
    pub braking: bool,
    /// what it is doing, for the HUD
    pub status: &'static str,
    /// a body in the way it is going round
    pub detour: Option<usize>,
}

impl Autopilot {
    pub fn new(target: usize) -> Self {
        Autopilot {
            target,
            phase: Phase::Approach,
            braking: false,
            status: "turning to target",
            detour: None,
        }
    }
}

/// How far from body `i`'s centre the autopilot stops: docking range of a
/// station, a low orbit round a planet, a few radii from a star.
pub fn stop_distance(model: &SystemModel, i: usize) -> f64 {
    let b = &model.bodies[i];
    match b.kind {
        BodyKind::Station => STATION_STOP,
        BodyKind::Planet | BodyKind::Moon => b.radius * 1.25,
        // lumpy: a little further out
        BodyKind::Asteroid => b.radius * 1.6,
        BodyKind::Star => model.standoff(i) * 4.0,
    }
}

/// the acceleration of body `i` at time `t` (it moves on its orbit)
fn body_accel(model: &SystemModel, i: usize, t: f64) -> DVec3 {
    let h = 1.0;
    (model.state(i, t + h).1 - model.state(i, t - h).1) / (2.0 * h)
}

/// What the autopilot wants this moment.
pub struct Command {
    /// the acceleration it wants (not counting gravity), m/s^2
    pub accel: DVec3,
    /// where it wants the nose
    pub aim: DVec3,
    /// whether it is (now) in the braking part of the approach
    pub braking: bool,
    /// game seconds to go, roughly
    #[allow(dead_code)]
    pub time_to_go: f64,
    /// arrived: the approach or the orbit is done
    pub done: bool,
    /// a body in the way of the trip it is going round
    pub detour: Option<usize>,
}

/// The command for a ship at `pos` moving at `vel`, at time `t`, with time
/// running `time_accel` times faster than real time (the ship turns in real
/// time, so in game time a turn takes longer at higher rates).
pub fn command(
    model: &SystemModel,
    ap: &Autopilot,
    pos: DVec3,
    vel: DVec3,
    t: f64,
    flip_secs: f64,
    main_accel: f64,
) -> Command {
    let (tp, tv) = model.state(ap.target, t);
    let r = tp - pos;
    let dist = r.length().max(1e-3);
    let v = vel - tv;
    let stop = stop_distance(model, ap.target);
    let mu = model.bodies[ap.target].mu;
    // gravity relative to the target, which falls along its orbit too
    let g_rel = model.gravity(pos, t) - body_accel(model, ap.target, t);

    match ap.phase {
        Phase::Approach => {
            // the rest of the trip as it will be flown (from how fast it is
            // closing now: speeding up as need be, then braking to a stop):
            // for where the target, and every body, will be by then
            let trip = Trip::new(v.dot(r / dist).max(0.0), (dist - stop).max(0.0), (main_accel * BRAKE_SHARE).max(1e-3));
            // a body coming into the way (where it will be when the ship
            // gets there): round it, by a point past its edge, keeping the
            // trip's speed; then on to the target
            let detour = route_block(model, ap.target, t, pos, vel, &trip, main_accel);
            let (u, dist) = match detour {
                Some((_, w)) => {
                    let leg = w - pos;
                    (leg.normalize_or(r / dist), leg.length() + (tp - w).length())
                }
                None => (r / dist, dist),
            };
            let d = dist - stop;
            // the target's own pull at the stopping point eats into braking
            let a = (main_accel * BRAKE_SHARE - mu / (stop * stop)).max(main_accel * 0.2);
            let curve = |turn: f64| {
                let v = if d >= 0.0 {
                    // coasting while turning, then braking: v*turn + v^2/2a = d
                    -a * turn + ((a * turn).powi(2) + 2.0 * a * d).sqrt()
                } else {
                    -(2.0 * a * -d).sqrt()
                };
                // the last stretch eases in, so it settles without
                // overshooting the stopping point
                v.signum() * v.abs().min(d.abs() / SETTLE)
            };
            // the fastest it may go to still turn round and stop in time
            let with_turn = curve(flip_secs);
            let closing = v.dot(u);
            // it turns round once at that speed, and only turns back if it
            // ends up much slower than that (pushed off course, say)
            let braking = if ap.braking {
                // close in, the retros make up any shortfall instead
                closing > 0.3 * with_turn || with_turn < 50.0
            } else {
                d > 0.0 && closing >= with_turn
            };
            let speed = if braking { curve(0.0) } else { with_turn };
            let want = u * speed;
            let mut accel = (want - v) / TAU - g_rel;
            let closing = closing.max(1.0);
            // braking, the nose stays on the braking side: going slower than
            // the curve, it speeds up only as much as the retros (which push
            // against the nose) can, rather than turn round again
            let f = accel.dot(u);
            let aim = if braking && (f > 0.0 || accel.length() < 0.05) {
                -u
            } else {
                accel.normalize_or_zero()
            };
            if braking && f > 0.0 {
                accel += u * (f.min(main_accel * 0.1 * 0.8) - f);
            }
            let done = d.abs() < (stop * 0.002).max(30.0) && v.length() < (stop * 2e-6).max(2.0);
            Command {
                accel,
                aim,
                braking,
                time_to_go: (d.abs() / closing).min(2.0 * (d.abs() / a).sqrt() + flip_secs),
                done: done && detour.is_none(),
                detour: detour.map(|x| x.0),
            }
        }
        Phase::Orbit => {
            // circular orbit: sideways at orbital speed, plus a gentle push
            // back to the orbit's radius. Gravity is cancelled except for
            // the part that already bends the ship's sideways speed round
            // the planet, so it holds its height while it speeds up.
            let out = -r / dist;
            let mut side = DVec3::Y.cross(out);
            if side.length_squared() < 1e-6 {
                side = DVec3::X.cross(out);
            }
            let side = side.normalize();
            let want = side * (mu / dist).sqrt() + out * (stop - dist) / 100.0;
            let err = want - v;
            let v_side = v - out * v.dot(out);
            let bend = -out * (v_side.length_squared() / dist);
            // (the nose kept facing away from the body, as it came in
            // braking: the main engine holds the ship up against its pull,
            // the thrusters push it sideways up to orbital speed)
            Command {
                accel: err / TAU - g_rel + bend,
                aim: out,
                braking: false,
                time_to_go: err.length() / main_accel,
                done: err.length() < 3.0 && (dist - stop).abs() < stop * 0.01,
                detour: None,
            }
        }
    }
}

/// how many points along the way a trip is checked at, for bodies in it
const ROUTE_SAMPLES: usize = 40;

/// The rest of a trip along a straight way, as the autopilot flies it:
/// closing at `c` now, `d` to go, speeding up at `a` as need be, then
/// braking to a stop at the end.
pub struct Trip {
    c: f64,
    d: f64,
    a: f64,
    /// the top speed, and when it is reached; when it stops
    top: f64,
    t1: f64,
    t2: f64,
    /// braking only (too fast to speed up any more): how hard
    brake: f64,
}

impl Trip {
    pub fn new(c: f64, d: f64, a: f64) -> Trip {
        if d <= 0.0 {
            return Trip { c, d, a, top: c, t1: 0.0, t2: 0.0, brake: a };
        }
        if c * c >= 2.0 * a * d {
            // braking all the way
            let brake = c * c / (2.0 * d);
            return Trip { c, d, a, top: c, t1: 0.0, t2: c / brake, brake };
        }
        let top = ((c * c + 2.0 * a * d) * 0.5).sqrt();
        let t1 = (top - c) / a;
        Trip { c, d, a, top, t1, t2: t1 + top / a, brake: a }
    }

    /// how long it takes, s
    pub fn secs(&self) -> f64 {
        self.t2
    }

    /// the share of the way gone `s` seconds on
    pub fn gone(&self, s: f64) -> f64 {
        if self.d <= 0.0 {
            return 1.0;
        }
        let s = s.clamp(0.0, self.t2);
        let x = if s <= self.t1 {
            self.c * s + 0.5 * self.a * s * s
        } else {
            let x1 = self.c * self.t1 + 0.5 * self.a * self.t1 * self.t1;
            let u = s - self.t1;
            x1 + self.top * u - 0.5 * self.brake * u * u
        };
        (x / self.d).clamp(0.0, 1.0)
    }
}

/// A body (other than the target) that will be in the way of a trip from
/// `pos` (moving at `vel`, at game time `t`) to the target, flown as
/// `trip`: seen from the target (as the autopilot steers), the ship going
/// along the way to it, the speed it has across the way cancelled at
/// `main` m/s^2 meanwhile, each body where it will be then. The first met
/// within its keep-off distance; and a point to go round it by: past its
/// edge, on the tangent from the ship on the target's side (so close in,
/// flown at again and again, it curves the ship round the body).
pub fn route_block(model: &SystemModel, target: usize, t: f64, pos: DVec3, vel: DVec3, trip: &Trip, main: f64) -> Option<(usize, DVec3)> {
    let (tp, tv) = model.state(target, t);
    let rel0 = pos - tp;
    let len = rel0.length();
    let eta = trip.secs();
    if len < 1.0 || eta <= 0.0 {
        return None;
    }
    let dir = -rel0 / len;
    // the speed across the way, cancelled at full thrust: how far off the
    // way it carries the ship by `s` seconds on
    let v_rel = vel - tv;
    let across = v_rel - dir * v_rel.dot(dir);
    let (w, a) = (across.length(), main.max(1e-3));
    let drift = |s: f64| -> DVec3 {
        if w < 1e-6 {
            return DVec3::ZERO;
        }
        let k = s.min(w / a);
        across / w * (w * k - 0.5 * a * k * k)
    };
    let ship = |s: f64| rel0 + dir * (trip.d * trip.gone(s)) + drift(s);
    let body = |i: usize, s: f64| model.state(i, t + s).0 - model.state(target, t + s).0;
    let mut best: Option<(f64, usize, DVec3)> = None;
    for i in 0..model.bodies.len() {
        if i == target {
            continue;
        }
        let bd = &model.bodies[i];
        let (c0, cv) = model.state(i, t);
        let c0 = c0 - tp;
        let mut r = keep_off(model, i);
        // (the ship or the end of the trip close in by it: its surface, and
        // a little, is what to keep off; inside even that, nothing to go
        // round)
        let end = ship(eta);
        let inside = |r: f64| (rel0 - c0).length() < r || (end - body(i, eta)).length() < r;
        if inside(r) {
            r = if bd.kind == BodyKind::Star { model.standoff(i) * 1.5 } else { bd.radius * 1.03 + 300.0 };
            if inside(r) {
                continue;
            }
        }
        // (too far off the way to reach it in the time: not looked at closer)
        let off_way = {
            let q = c0 - rel0;
            let along = q.dot(dir).clamp(0.0, len);
            (q - dir * along).length()
        };
        if off_way > r + (cv - tv).length() * eta * 1.3 + w * w / (2.0 * a) {
            continue;
        }
        // each stretch between two points along the way, the ship and the
        // body each going straight across it: how near they come in it
        // (fast, the ship covers far more than a body's width between two
        // points)
        let (mut s0, mut b0) = (rel0, c0);
        for k in 1..=ROUTE_SAMPLES {
            let sk = eta * k as f64 / ROUTE_SAMPLES as f64;
            let (s1, b1) = (ship(sk), body(i, sk));
            let r0 = s0 - b0;
            let dr = (s1 - s0) - (b1 - b0);
            let tau = if dr.length_squared() > 1e-9 { (-r0.dot(dr) / dr.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
            if (r0 + dr * tau).length() < r {
                let fk = (k as f64 - 1.0 + tau) / ROUTE_SAMPLES as f64;
                if best.is_none_or(|x| fk < x.0) {
                    let cb = b0.lerp(b1, tau);
                    // round it: on the tangent from the ship, the target's
                    // side; from inside that, out and round
                    let rr = r * 1.3;
                    let from = rel0 - cb;
                    let dd = from.length();
                    let e1 = from / dd.max(1e-6);
                    let to_target = -cb;
                    let e2 = (to_target - e1 * to_target.dot(e1)).try_normalize().unwrap_or_else(|| e1.any_orthonormal_vector());
                    let wp = if dd > rr {
                        let ang = (rr / dd).acos();
                        cb + (e1 * ang.cos() + e2 * ang.sin()) * rr
                    } else {
                        cb + (e1 * 0.5 + e2).normalize() * rr * 1.1
                    };
                    best = Some((fk, i, tp + wp));
                }
                break;
            }
            (s0, b0) = (s1, b1);
        }
    }
    best.map(|(_, i, w)| (i, w))
}

/// The way the autopilot means to fly from `pos` (moving at `vel`, game
/// time `t`): points along it as the trip goes on, where the ship will be
/// (in the system, the target moving on meanwhile), round a body in the
/// way by its point past it; and that point, if there is one.
pub fn route(model: &SystemModel, ap: &Autopilot, pos: DVec3, vel: DVec3, t: f64, main: f64) -> (Vec<DVec3>, Option<DVec3>) {
    let (tp, tv) = model.state(ap.target, t);
    let rel0 = pos - tp;
    let dist = rel0.length().max(1e-3);
    let stop = stop_distance(model, ap.target);
    let trip = Trip::new((vel - tv).dot(-rel0 / dist).max(0.0), (dist - stop).max(0.0), (main * BRAKE_SHARE).max(1e-3));
    let detour = route_block(model, ap.target, t, pos, vel, &trip, main).map(|x| x.1);
    // the way, seen from the target: to the point past the body (if any),
    // then in to the stopping point
    let mut legs = vec![rel0];
    if let Some(w) = detour {
        legs.push(w - tp);
    }
    let last = *legs.last().unwrap();
    legs.push(last.normalize_or_zero() * stop);
    let lens: Vec<f64> = legs.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let total: f64 = lens.iter().sum::<f64>().max(1e-3);
    let at = |x: f64| {
        let mut x = x * total;
        for (k, &l) in lens.iter().enumerate() {
            if x <= l || k == lens.len() - 1 {
                return legs[k].lerp(legs[k + 1], (x / l.max(1e-9)).clamp(0.0, 1.0));
            }
            x -= l;
        }
        legs[legs.len() - 1]
    };
    let eta = trip.secs().max(1.0);
    let points = (0..=60).map(|k| {
        let s = eta * k as f64 / 60.0;
        model.state(ap.target, t + s).0 + at(trip.gone(s))
    }).collect();
    (points, detour)
}

/// seconds the player is given to see a body coming and start steering
/// round it, once the autopilot gives up
const REACT_SECS: f64 = 15.0;

/// A body the ship's course runs into before it gets to the target (at
/// `to`): straight on as it is going, each body as it moves; and how far
/// off its surface the ship is. Only once it is near enough that, any
/// nearer, steering round it by hand (sideways, at `main` m/s^2, after a
/// moment to see it) could no longer be done: the autopilot gives up then.
pub fn impact(model: &SystemModel, target: usize, t: f64, pos: DVec3, vel: DVec3, to: DVec3, main: f64) -> Option<(usize, f64)> {
    let to_target = (to - pos).length();
    let mut best: Option<(usize, f64)> = None;
    for i in 0..model.bodies.len() {
        if i == target {
            continue;
        }
        let b = &model.bodies[i];
        let (c, cv) = model.state(i, t);
        let rel = pos - c;
        let w = vel - cv;
        let speed = w.length();
        let surface = if b.kind == BodyKind::Star { model.standoff(i) } else { b.radius };
        if speed < 1.0 || rel.length() <= surface {
            continue;
        }
        let tc = -rel.dot(w) / (speed * speed);
        let miss = (rel + w * tc).length();
        if tc <= 0.0 || miss >= surface * 1.02 {
            continue;
        }
        // (where it would hit, along the course: past the target, no matter)
        let hit = tc * speed - (surface * surface - miss.min(surface).powi(2)).sqrt();
        if hit > to_target {
            continue;
        }
        let dodge = (surface * 1.2 - miss).max(surface * 0.2);
        let need = speed * ((2.0 * dodge / (main * 0.8).max(1e-3)).sqrt() + REACT_SECS);
        let above = rel.length() - surface;
        if above < need && best.is_none_or(|x| above < x.1) {
            best = Some((i, above));
        }
    }
    best
}

/// A plan to meet a target `r` away, the ship moving `u` relative to it,
/// braking at `a`, to stop `standoff` short of it.
pub struct Plan {
    /// the way to burn
    pub aim: DVec3,
    /// how much speed to change, m/s
    pub dv: f64,
    /// the distance left, m
    pub dist: f64,
    /// about how long to get there and stop, s
    pub eta: f64,
    /// time to brake
    pub braking: bool,
}

pub fn plan(r: DVec3, u: DVec3, a: f64, standoff: f64) -> Plan {
    let dir = r.normalize_or(DVec3::NEG_Z);
    let dist = (r.length() - standoff).max(0.0);
    let closing = u.dot(dir);
    // the speed it can still brake from in the distance left, toward it;
    // the burn: from how it moves to that
    let want = dir * (2.0 * a * dist).sqrt();
    let dv = want - u;
    // about how long: speed up from the closing speed to the top, brake
    // from it (the same push both ways)
    let c = closing.max(0.0);
    let top = ((c * c + 2.0 * a * dist) * 0.5).sqrt();
    Plan {
        aim: dv.normalize_or(dir),
        dv: dv.length(),
        dist,
        eta: ((top - c) + top) / a.max(1e-6),
        braking: closing > 1.0 && closing * closing >= 2.0 * a * dist * 0.97,
    }
}

/// how far ahead the intercept looks along the ship's course for a body
/// it would hit, s
const AVOID_HORIZON: f64 = 900.0;

/// How close to body `i`'s centre the intercept lets the ship come, m.
fn keep_off(model: &SystemModel, i: usize) -> f64 {
    let b = &model.bodies[i];
    match b.kind {
        BodyKind::Star => model.standoff(i) * 3.0,
        BodyKind::Station => b.radius + 500.0,
        _ => b.radius * 1.2 + 3_000.0,
    }
}

/// A body in the intercept's way, and where to steer round it: one the
/// straight way from the ship (`pos`) to the target (`to`) passes too
/// close to, or one the ship's course (`vel`, against the body) would take
/// it too close to in the next few minutes. The nearest such, with the
/// waypoint off its edge on the ship's side of the way, and the body's
/// velocity. None if the way is clear.
pub fn avoid(model: &SystemModel, t: f64, pos: DVec3, vel: DVec3, to: DVec3) -> Option<(usize, DVec3, DVec3)> {
    let way = to - pos;
    let len = way.length();
    let d = way.normalize_or(DVec3::NEG_Z);
    let mut best: Option<(f64, usize, DVec3, DVec3)> = None;
    for i in 0..model.bodies.len() {
        let (c, cv) = model.state(i, t);
        let b = &model.bodies[i];
        let rel = pos - c;
        // the ship (or the target) close in by it, in a low orbit say: the
        // surface itself (and a little) is what to keep off; inside even
        // that, no detour
        let mut r = keep_off(model, i);
        let close = rel.length() < r || (to - c).length() < r;
        if close {
            r = if b.kind == BodyKind::Star { model.standoff(i) * 1.5 } else { b.radius * 1.03 + 300.0 };
            if rel.length() < r || (to - c).length() < r {
                continue;
            }
        }
        // the straight way passes too close
        let s = (-rel.dot(d)).clamp(0.0, len);
        let on_way = (rel + d * s).length() < r && s > 0.0 && s < len;
        // the course does
        let w = vel - cv;
        let tc = if w.length_squared() > 1e-6 { -rel.dot(w) / w.length_squared() } else { -1.0 };
        let on_course = tc > 0.0 && tc < AVOID_HORIZON && (rel + w * tc).length() < r;
        if !(on_way || on_course) {
            continue;
        }
        // off its edge, on the side the ship is (across the way, or across
        // the course if that is what is wrong)
        let along = if on_way { d } else { w.normalize_or(d) };
        let side = rel - along * rel.dot(along);
        let side = side.try_normalize().unwrap_or_else(|| along.any_orthonormal_vector());
        // (close in, round it at the height it is at, a little higher)
        let waypoint = c + side * if close { (r * 1.1).max(rel.length() * 1.05) } else { r * 1.3 };
        let near = rel.length();
        if best.is_none_or(|b| near < b.0) {
            best = Some((near, i, waypoint, cv));
        }
    }
    best.map(|(_, i, w, cv)| (i, w, cv))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::galaxy;

    /// Fly with the autopilot in a simple stand-in for the game: the nose
    /// turns towards the wanted acceleration at a limited rate, and thrust
    /// goes along the nose. Returns the autopilot's state at the end, the
    /// ship's distance from the target and its speed relative to it.
    fn fly(model: &SystemModel, target: usize, pos: DVec3, vel: DVec3, secs: f64) -> (Option<Autopilot>, f64, f64, f64) {
        fly_as(model, target, pos, vel, secs, 30.0, RETRO, 1.2, FLIP_SECS)
    }

    #[allow(clippy::too_many_arguments)]
    fn fly_as(
        model: &SystemModel,
        target: usize,
        pos: DVec3,
        vel: DVec3,
        secs: f64,
        main: f64,
        retro: f64,
        turn: f64,
        flip: f64,
    ) -> (Option<Autopilot>, f64, f64, f64) {
        let mut ap = Some(Autopilot::new(target));
        let (mut p, mut v) = (pos, vel);
        let mut nose = DVec3::Z;
        let mut t = 0.0;
        let h: f64 = 1.0 / 60.0;
        let mut min_alt = f64::MAX;
        while t < secs {
            let Some(mut a) = ap else { break };
            let cmd = command(model, &a, p, v, t, flip, main);
            let want = cmd.accel.length();
            a.braking = cmd.braking;
            ap = Some(a);
            if want > 0.05 && cmd.aim != DVec3::ZERO {
                let d = cmd.aim;
                let ang = nose.angle_between(d);
                let step = (turn * h).min(ang);
                if ang > 1e-9 {
                    let axis = nose.cross(d).try_normalize().unwrap_or(DVec3::Y);
                    nose = bevy::math::DQuat::from_axis_angle(axis, step) * nose;
                }
            }
            let along = cmd.accel.dot(nose);
            let gimbal = 0.14f64.cos() * want;
            let push = if a.phase == Phase::Orbit {
                // (into orbit as the game flies it: the engine along the
                // nose, the thrusters, a twelfth as strong, sideways)
                let m = if along > 0.0 { along.min(main) } else { -(-along).min(retro) };
                nose * m + (cmd.accel - nose * along).clamp_length_max(main / 12.0)
            } else if want > 1e-6 && along > gimbal {
                cmd.accel * (main / want).min(1.0)
            } else if want > 1e-6 && along < -gimbal && want < 2.0 * retro {
                cmd.accel * (retro / want).min(1.0)
            } else {
                DVec3::ZERO
            };
            v += (model.gravity(p, t) + push) * h;
            p += v * h;
            t += h;
            let (tp, _) = model.state(target, t);
            min_alt = min_alt.min((tp - p).length() - model.bodies[target].radius);
            if cmd.done {
                match a.phase {
                    Phase::Approach if model.bodies[target].kind != BodyKind::Station => {
                        a.phase = Phase::Orbit;
                        ap = Some(a);
                    }
                    _ => ap = None,
                }
            }
        }
        let (tp, tv) = model.state(target, t);
        ((ap), (tp - p).length(), (v - tv).length(), min_alt)
    }

    #[test]
    fn flies_to_a_station_and_stops() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let model = SystemModel::new(&g, g.start);
        let (sp, sv) = model.state(model.hub.unwrap(), 0.0);
        // 80 km out, drifting sideways
        let start = sp + DVec3::new(60_000.0, 0.0, 50_000.0);
        let (ap, dist, speed, _) = fly(&model, model.hub.unwrap(), start, sv + DVec3::new(0.0, 0.0, 200.0), 400.0);
        assert!(ap.is_none(), "still flying: {ap:?} {dist} m, {speed} m/s");
        assert!((dist - STATION_STOP).abs() < 60.0, "stopped {dist} m away");
        assert!(speed < 3.0, "still moving at {speed} m/s");
    }

    /// the heaviest ship, full: slow to push and slow to turn
    #[test]
    fn heavy_freighter_flies_to_a_station() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let model = SystemModel::new(&g, g.start);
        let (sp, sv) = model.state(model.hub.unwrap(), 0.0);
        let c = crate::ships::CLASSES.last().unwrap();
        let p = c.perf(c.capacity);
        let start = sp + DVec3::new(60_000.0, 0.0, 50_000.0);
        let flip = crate::player::flip_secs(p);
        let (ap, dist, speed, _) = fly_as(&model, model.hub.unwrap(), start, sv + DVec3::new(0.0, 0.0, 200.0), 900.0, p.main, p.retro, p.turn_rate.min(1.0), flip);
        assert!(ap.is_none(), "still flying: {ap:?} {dist} m, {speed} m/s");
        assert!((dist - STATION_STOP).abs() < 80.0, "stopped {dist} m away");
        assert!(speed < 3.0, "still moving at {speed} m/s");
    }

    /// moons and asteroids: the autopilot ends in orbit round them too,
    /// however weak their pull
    #[test]
    fn flies_to_moons_and_asteroids() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let model = SystemModel::new(&g, g.start);
        for kind in [BodyKind::Moon, BodyKind::Asteroid] {
            let i = (0..model.bodies.len()).find(|&i| model.bodies[i].kind == kind).expect("none in the start system");
            let (bp, bv) = model.state(i, 0.0);
            let r = model.bodies[i].radius;
            let start = bp + DVec3::new(r * 6.0 + 20_000.0, 0.0, r * 2.0);
            let (ap, dist, speed, min_alt) = fly(&model, i, start, bv, 20_000.0);
            assert!(ap.is_none(), "{kind:?}: still flying: {ap:?} {dist} m, {speed} m/s");
            assert!(min_alt > 0.0, "{kind:?}: hit it");
            let stop = stop_distance(&model, i);
            assert!((dist / stop - 1.0).abs() < 0.05, "{kind:?}: ended {dist} m out, wanted {stop}");
        }
    }

    #[test]
    fn flies_to_a_planet_and_orbits() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let model = SystemModel::new(&g, g.start);
        let planet = model.bodies[model.hub.unwrap()].orbit.unwrap().parent;
        let (pp, pv) = model.state(planet, 0.0);
        let r = model.bodies[planet].radius;
        let start = pp + DVec3::new(r * 6.0, 0.0, r * 2.0);
        let (ap, dist, speed, min_alt) = fly(&model, planet, start, pv, 20_000.0);
        assert!(ap.is_none(), "still flying: {ap:?} {dist} m, {speed} m/s");
        assert!(min_alt > 0.0, "hit the planet");
        let circular = (model.bodies[planet].mu / dist).sqrt();
        assert!((dist / (r * 1.25) - 1.0).abs() < 0.02, "orbit at {} radii", dist / r);
        assert!((speed / circular - 1.0).abs() < 0.01, "speed {speed}, circular {circular}");
    }

    /// Far off and still: burn straight at it, no braking. Closing too
    /// fast for the distance: brake, the burn pointing back. Drifting
    /// across: the burn leans against the drift.
    #[test]
    fn plans_the_burn() {
        let a = 10.0;
        let p = plan(DVec3::new(0.0, 0.0, -100_000.0), DVec3::ZERO, a, 1_000.0);
        assert!(!p.braking);
        assert!(p.aim.dot(DVec3::NEG_Z) > 0.99);
        // 2 km/s closing, 100 km to go: stopping takes 200 km at 10 m/s2
        let p = plan(DVec3::new(0.0, 0.0, -100_000.0), DVec3::new(0.0, 0.0, -2_000.0), a, 1_000.0);
        assert!(p.braking);
        assert!(p.aim.dot(DVec3::Z) > 0.9, "burns back: {:?}", p.aim);
        // drifting sideways at 300 m/s: the burn has a share against it
        let p = plan(DVec3::new(0.0, 0.0, -100_000.0), DVec3::new(300.0, 0.0, 0.0), a, 1_000.0);
        assert!(!p.braking);
        assert!(p.aim.x < -0.1 && p.aim.z < -0.5, "{:?}", p.aim);
    }

    /// A planet between the ship and its target: the intercept steers for
    /// a point off the planet's edge; with nothing in the way, it doesn't.
    #[test]
    fn steers_round_bodies() {
        let galaxy = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let model = SystemModel::new(&galaxy, galaxy.start);
        let p = (0..model.bodies.len()).find(|&i| model.bodies[i].kind == BodyKind::Planet).unwrap();
        let (c, cv) = model.state(p, 0.0);
        let r = model.bodies[p].radius;
        let from = c + DVec3::new(-r * 4.0, r * 0.1, 0.0);
        let to = c + DVec3::new(r * 4.0, 0.0, 0.0);
        let (b, w, _) = avoid(&model, 0.0, from, cv, to).expect("the planet is in the way");
        assert_eq!(b, p);
        assert!((w - c).length() > r * 1.2, "the waypoint clears it");
        // (the waypoint is on the ship's side: +y)
        assert!((w - c).y > 0.0);
        // beside it, going past: clear
        let from = c + DVec3::new(-r * 4.0, r * 3.0, 0.0);
        let to = c + DVec3::new(r * 4.0, r * 3.0, 0.0);
        assert!(avoid(&model, 0.0, from, cv, to).filter(|x| x.0 == p).is_none());
        // in a low orbit, the target on the far side: round, not through
        let from = c + DVec3::new(-r * 1.15, 0.0, 0.0);
        let to = c + DVec3::new(r * 1.15, 0.0, 1.0);
        let (b, w, _) = avoid(&model, 0.0, from, cv, to).expect("the planet is in the way");
        assert_eq!(b, p);
        assert!((w - c).length() > r * 1.15);
    }

    /// A planet not in the way now, but moving into it by the time the ship
    /// gets there (flying straight on, it would hit it): seen coming
    /// (where it will be), gone round; the ship never touches it, and gets
    /// to the star all the same.
    #[test]
    fn goes_round_a_planet_moving_into_the_way() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let sys = (0..g.systems.len()).find(|&i| {
            let info = galaxy::generate_system(&g.systems[i]);
            info.companion.is_none() && info.planets.len() >= 2
        }).unwrap();
        let model = SystemModel::new(&g, sys);
        let planet = 2;
        let main = 30.0;
        let (pp, pv) = model.state(planet, 0.0);
        let rp = pp.length();
        let n = pp.cross(pv).normalize();
        let omega = pv.length() / rp;
        let stop = stop_distance(&model, 0);
        let radius = model.bodies[planet].radius;
        // how near two things come over a step, each going straight
        let nearest = |a0: DVec3, a1: DVec3, b0: DVec3, b1: DVec3| {
            let (r0, dr) = (a0 - b0, (a1 - a0) - (b1 - b0));
            let k = if dr.length_squared() > 1e-9 { (-r0.dot(dr) / dr.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
            (r0 + dr * k).length()
        };
        // a flight to the star from twice the planet's distance; with the
        // closest it came to the planet, whether it went round it, its path
        let fly = |start: DVec3| {
            let mut ap = Autopilot::new(0);
            let (mut p, mut v, mut t) = (start, DVec3::ZERO, 0.0);
            let h = 20.0;
            let (mut closest, mut went_round, mut path) = (f64::MAX, false, Vec::new());
            while t < 3.0e6 {
                let cmd = command(&model, &ap, p, v, t, FLIP_SECS, main);
                ap.braking = cmd.braking;
                went_round |= cmd.detour == Some(planet);
                v += (model.gravity(p, t) + cmd.accel.clamp_length_max(main)) * h;
                let p0 = p;
                p += v * h;
                t += h;
                path.push((t, p));
                closest = closest.min(nearest(p0, p, model.state(planet, t - h).0, model.state(planet, t).0) - radius);
                if cmd.done {
                    break;
                }
            }
            (closest, went_round, path, (model.state(0, t).0 - p).length())
        };
        // first from the far side, the planet nowhere near: when the ship
        // crosses its orbit
        let turn = |a: f64| bevy::math::DQuat::from_axis_angle(n, a);
        let (_, _, path, _) = fly(turn(std::f64::consts::PI) * pp * 2.0);
        let k = path.iter().position(|(_, p)| p.length() <= rp).expect("crossed");
        let ((t0, p0), (t1, p1)) = (path[k - 1], path[k]);
        let crossing = t0 + (t1 - t0) * (p0.length() - rp) / (p0.length() - p1.length());
        // then from where the planet will be just then: straight on, the
        // same flight turned there, it would hit it
        let ahead = omega * crossing;
        let q = turn(ahead - std::f64::consts::PI);
        let straight_on = path.windows(2).map(|w| nearest(q * w[0].1, q * w[1].1, model.state(planet, w[0].0).0, model.state(planet, w[1].0).0) - radius).fold(f64::MAX, f64::min);
        assert!(straight_on < 0.0, "the set-up misses the planet anyway: {straight_on:.0} m");
        let (closest, went_round, _, left) = fly(turn(ahead) * pp * 2.0);
        assert!(went_round, "never went round it");
        assert!(closest > 0.0, "hit it: {closest:.0} m");
        assert!(left < stop * 1.5, "never got there: {left:.0} m off");
    }

    /// Heading straight at a planet, close: the autopilot gives up (there
    /// is still room to steer round it by hand); far off, not yet.
    #[test]
    fn gives_up_in_time() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let model = SystemModel::new(&g, g.start);
        let planet = (0..model.bodies.len()).find(|&i| model.bodies[i].kind == BodyKind::Planet).unwrap();
        let (pp, pv) = model.state(planet, 0.0);
        let r = model.bodies[planet].radius;
        let out = DVec3::Y;
        let toward = pv - out * 20_000.0;
        // (the target far off beyond it)
        let far = pp - out * 1e12;
        let near = impact(&model, 0, 0.0, pp + out * (r + 2.0e6), toward, far, 30.0);
        assert_eq!(near.map(|x| x.0), Some(planet));
        assert!(impact(&model, 0, 0.0, pp + out * (r + 1.0e9), toward, far, 30.0).is_none());
        // the target before it: no matter
        assert!(impact(&model, 0, 0.0, pp + out * (r + 2.0e6), toward, pp + out * (r + 1.0e6), 30.0).is_none());
    }


    /// From a station on the far side of its planet, to the star: round
    /// the planet (the ship at first going along with it), never touching
    /// it, the autopilot never giving up.
    #[test]
    fn leaves_a_station_round_its_planet() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        // a system whose station lies across its planet from the star
        let found = (0..g.systems.len()).find_map(|i| {
            let model = SystemModel::new(&g, i);
            let hub = model.hub?;
            let planet = model.bodies[hub].orbit?.parent;
            let (sp, _) = model.state(hub, 0.0);
            let (pp, _) = model.state(planet, 0.0);
            let (st, _) = model.state(0, 0.0);
            ((sp - pp).normalize().dot((st - pp).normalize()) < -0.9 && model.bodies[planet].kind == BodyKind::Planet).then_some((model, hub, planet))
        });
        let (model, hub, planet) = found.expect("a station behind its planet");
        let (sp, sv) = model.state(hub, 0.0);
        let mut ap = Autopilot::new(0);
        let (mut p, mut v, mut t) = (sp, sv, 0.0);
        let (h, main) = (2.0, 30.0);
        let radius = model.bodies[planet].radius;
        let mut closest = f64::MAX;
        while t < 4.0 * 3600.0 {
            let cmd = command(&model, &ap, p, v, t, FLIP_SECS, main);
            ap.braking = cmd.braking;
            assert!(impact(&model, 0, t, p, v, model.state(0, t).0, main).filter(|x| x.0 == planet).is_none(), "gave up at {t} s, {:.0} km off", (p - model.state(planet, t).0).length() / 1e3);
            v += (model.gravity(p, t) + cmd.accel.clamp_length_max(main)) * h;
            p += v * h;
            t += h;
            closest = closest.min((p - model.state(planet, t).0).length() - radius);
        }
        assert!(closest > 0.0, "hit the planet: {closest:.0} m");
        // and well on its way, the planet behind it
        assert!((p - model.state(planet, t).0).length() > radius * 10.0);
    }

}
