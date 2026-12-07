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
}

impl Autopilot {
    pub fn new(target: usize) -> Self {
        Autopilot {
            target,
            phase: Phase::Approach,
            braking: false,
            status: "turning to target",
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
            let u = r / dist;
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
                done,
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
            Command {
                accel: err / TAU - g_rel + bend,
                aim: err.normalize_or_zero(),
                braking: false,
                time_to_go: err.length() / main_accel,
                done: err.length() < 3.0 && (dist - stop).abs() < stop * 0.01,
            }
        }
    }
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
            let push = if want > 1e-6 && along > gimbal {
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
}
