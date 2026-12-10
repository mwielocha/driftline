//! The docking computer: brings the ship from anywhere near the station to
//! a docking port and latches on, using the attitude thrusters to move the
//! ship sideways and back and forth (it turns the nose into the port as it
//! goes):
//!
//! 1. Around: if the port faces away, fly round the station, outside its
//!    bounding sphere, until on the port's side.
//! 2. Line up: stop on the port's axis, a little way out, nose to the port.
//! 3. Close in: slowly along the axis, slower as it nears, until the probe
//!    touches and the latches close.
//!
//! Each port keeps a clear corridor in front of it (station.rs), so the
//! line-up point and the way in are free of the station's parts.

use crate::world::SystemModel;
use bevy::math::{DQuat, DVec3};

/// what the attitude thrusters can push the ship sideways with, m/s^2
#[cfg_attr(not(test), allow(dead_code))]
pub const RCS_ACCEL: f64 = 2.5;
/// how far out on the port's axis it lines up (from the nose to the port)
const LINE_UP: f64 = 40.0;
/// how far outside the station's bounding sphere it flies round
const CLEARANCE: f64 = 60.0;
/// top speeds, m/s
const AROUND_SPEED: f64 = 60.0;
const CLOSE_SPEED: f64 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Around,
    LineUp,
    CloseIn,
}

#[derive(Clone, Copy, Debug)]
pub struct Docking {
    /// the station (its body) and its port
    pub station: usize,
    pub port: usize,
    pub phase: Phase,
}

impl Docking {
    pub fn new(station: usize, port: usize) -> Self {
        Docking { station, port, phase: Phase::Around }
    }

    pub fn status(&self) -> &'static str {
        match self.phase {
            Phase::Around => "coming round to the port",
            Phase::LineUp => "lining up",
            Phase::CloseIn => "closing in",
        }
    }
}

/// What the docking computer wants this moment.
pub struct Command {
    /// the acceleration it wants (relative to the station), m/s^2
    pub accel: DVec3,
    /// where it wants the nose
    pub aim: DVec3,
    pub phase: Phase,
    /// the probe is in: latch
    pub latched: bool,
    /// how far the nose is from the port, m
    #[allow(dead_code)]
    pub gap: f64,
}

/// Steer towards velocity `want` relative to the station, within what the
/// thrusters can do.
fn chase(want: DVec3, v: DVec3, rcs: f64) -> DVec3 {
    ((want - v) / 1.5).clamp_length_max(rcs)
}

/// fastest it may go `d` metres from a stop, braking at most `a`, capped
fn stop_speed(d: f64, a: f64, cap: f64) -> f64 {
    (2.0 * a * d.max(0.0)).sqrt().min(d.max(0.0) / 2.0 + 0.2).min(cap)
}

/// The command for a ship at `pos` moving at `vel`, its nose along `fwd`,
/// its docking probe `nose` metres ahead of its centre.
pub fn command(model: &SystemModel, d: &Docking, pos: DVec3, vel: DVec3, fwd: DVec3, t: f64, nose_len: f64, rcs: f64) -> Command {
    #[allow(non_snake_case)]
    let NOSE = nose_len;
    let (sp, sv, _) = model.station_frame(d.station, t);
    let (face, dir) = model.port_frame(d.station, d.port, t);
    let v = vel - sv;
    let nose = pos + fwd * NOSE;
    let gap = (nose - face).dot(dir);
    let aim = -dir;
    let brake = rcs * 0.6;
    let mut phase = d.phase;

    // where the ship's centre should be lined up: on the axis, out from the
    // port, with the nose facing in
    let line_up = face + dir * (LINE_UP + NOSE);
    let r_out = model.dock(d.station).shape.radius as f64 + CLEARANCE;
    let from_centre = pos - sp;

    if phase == Phase::Around {
        // round the station until on the port's side; then line up (the
        // corridor is clear)
        let side = from_centre.normalize_or_zero().angle_between(dir);
        if side < 0.35 || from_centre.dot(dir) > r_out * 0.9 {
            phase = Phase::LineUp;
        }
    }
    let accel = match phase {
        Phase::Around => {
            // a point a little further round, on a sphere clear of the
            // station: heading for it keeps the ship outside while it
            // swings round to the port's side
            let here = from_centre.normalize_or_zero();
            let step = here.angle_between(dir).min(0.5);
            let axis = here.cross(dir).try_normalize().unwrap_or_else(|| here.any_orthonormal_vector());
            let ahead = DQuat::from_axis_angle(axis, step) * here;
            let waypoint = sp + ahead * r_out;
            let to = waypoint - pos;
            let want = to.normalize_or_zero() * stop_speed(to.length(), brake, AROUND_SPEED).max(8.0);
            chase(want, v, rcs)
        }
        Phase::LineUp => {
            // first onto the port's axis, keeping this far out; then in
            // along it to the line-up point, through the clear corridor
            let rel = pos - face;
            let along = rel.dot(dir);
            let off = rel - dir * along;
            let goal = if off.length() > 2.0 { face + dir * along.max(LINE_UP + NOSE) } else { line_up };
            let to = goal - pos;
            let to_line_up = line_up - pos;
            let want = to.normalize_or_zero() * stop_speed(to.length(), brake, AROUND_SPEED);
            if to_line_up.length() < 1.5 && v.length() < 0.5 && fwd.angle_between(aim) < 0.03 {
                phase = Phase::CloseIn;
            }
            chase(want, v, rcs)
        }
        Phase::CloseIn => {
            // along the axis, slower as the gap closes, keeping on it
            let along = gap.max(0.0);
            let speed = (along / 6.0).clamp(0.25, CLOSE_SPEED);
            let off_axis = {
                let rel = pos - (face + dir * (NOSE + along));
                rel - dir * rel.dot(dir)
            };
            let want = -dir * speed - off_axis / 3.0;
            chase(want, v, rcs)
        }
    };
    Command {
        accel,
        aim,
        phase,
        latched: phase == Phase::CloseIn && gap < 0.1,
        gap,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::galaxy;
    use bevy::math::DVec3;

    /// From well out on different sides of real stations, the docking
    /// computer brings the ship to a port without touching the station.
    #[test]
    fn docks_without_touching() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        for (k, sys) in [g.start, 3, 17, 42, 77].into_iter().enumerate() {
            let mut model = SystemModel::new(&g, sys);
            let Some(st) = model.hub else { continue };
            let info = model.station_info(st).clone();
            let (ports, shape) = crate::station::layout(info.seed, info.size());
            model.dock_mut(st).occupied = vec![None; ports.len()];
            model.dock_mut(st).ports = ports;
            model.dock_mut(st).shape = shape;
            let (sp, sv, _) = model.station_frame(st, 0.0);
            let dirs = [DVec3::X, DVec3::NEG_Y, DVec3::new(-1.0, 0.3, 0.6).normalize()];
            let start = sp + dirs[k % 3] * 2_000.0;
            // the port nearest that side
            let port = (0..model.dock(st).ports.len())
                .min_by(|&a, &b| {
                    let d = |i: usize| {
                        let (f, dir) = model.port_frame(st, i, 0.0);
                        (f + dir * 50.0 - start).length()
                    };
                    d(a).partial_cmp(&d(b)).unwrap()
                })
                .unwrap();
            let mut d = Docking::new(st, port);
            let (mut p, mut v) = (start, sv);
            let mut fwd = DVec3::Z;
            let (mut t, h) = (0.0, 0.05);
            let mut latched = false;
            let mut touches = 0;
            while t < 1_500.0 {
                let cmd = command(&model, &d, p, v, fwd, t, crate::ships::CLASSES[0].nose, RCS_ACCEL);
                // the nose turns at 1 rad/s
                let ang = fwd.angle_between(cmd.aim);
                if ang > 1e-6 {
                    let axis = fwd.cross(cmd.aim).try_normalize().unwrap_or(fwd.any_orthonormal_vector());
                    fwd = DQuat::from_axis_angle(axis, ang.min(h)) * fwd;
                }
                d.phase = cmd.phase;
                if cmd.latched {
                    latched = true;
                    break;
                }
                v += (model.gravity(p, t) + cmd.accel) * h;
                p += v * h;
                t += h;
                if d.phase != Phase::CloseIn {
                    let (sp, _, sq) = model.station_frame(st, t);
                    let sun = model.sun_at_station(st, t);
                    let rot = DQuat::from_rotation_arc(DVec3::NEG_Z, fwd);
                    for (z, r) in [(-3.3, 1.0f32), (0.0, 2.1), (3.0, 2.05), (6.6, 1.4)] {
                        let at = p + rot * DVec3::new(0.0, 0.0, z);
                        if model.dock(st).shape.contact((sq.inverse() * (at - sp)).as_vec3(), r, sun).is_some() {
                            touches += 1;
                        }
                    }
                }
            }
            assert!(latched, "system {sys}: not docked after {t:.0} s ({:?})", d.phase);
            assert_eq!(touches, 0, "system {sys}: touched the station");
        }
    }
}
