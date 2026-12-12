//! Collisions between things moving in space: the player's ship, the
//! ships of the traffic, the stations and the objects in space (the
//! planets and moons are a crash, player.rs). Ships are their hulls'
//! spheres (ships.rs); two that touch, closing, bounce apart, the momentum
//! shared by their masses (a docked ship is held fast by its station), and
//! each hull takes the blow by its own change of speed: a gentle bump
//! nothing, a hard one all of it.

use crate::npc::Fleet;
use crate::player::{Message, Ship, SimClock};
use crate::rng::Rng;
use crate::ships::CLASSES;
use crate::weapons::{Fx, Side};
use crate::world::SystemModel;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;

/// how much of the closing speed two things part with (0: they stop
/// against each other, 1: they bounce off as fast)
pub const BOUNCE: f64 = 0.3;
/// a change of speed this big wrecks a ship outright, m/s; the damage
/// goes as its square
const KILL_DV: f64 = 40.0;
/// below this change of speed a bump does no harm, m/s
const HARMLESS_DV: f64 = 2.0;
/// an object in space is smashed by a blow this hard, m/s
const OBJECT_KILL: f64 = 20.0;

/// the share of a ship's hull a change of speed `dv` takes
fn hull_share(dv: f64) -> f64 {
    if dv < HARMLESS_DV { 0.0 } else { (dv / KILL_DV).powi(2) }
}

/// The deepest touch between ship hulls `a` and `b` (each: where, how
/// turned, its class): the way out of `b` for `a`, how deep, and where.
fn touch(a: (DVec3, DQuat, usize), b: (DVec3, DQuat, usize)) -> Option<(DVec3, f64, DVec3)> {
    let reach = crate::npc::hull_reach(a.2) + crate::npc::hull_reach(b.2);
    if (a.0 - b.0).length() > reach {
        return None;
    }
    let mut best: Option<(DVec3, f64, DVec3)> = None;
    for &(za, ra) in &CLASSES[a.2].spheres {
        let pa = a.0 + a.1 * DVec3::new(0.0, 0.0, za);
        for &(zb, rb) in &CLASSES[b.2].spheres {
            let pb = b.0 + b.1 * DVec3::new(0.0, 0.0, zb);
            let d = pa - pb;
            let depth = (ra + rb) as f64 - d.length();
            if depth > 0.0 && best.is_none_or(|x| depth > x.1) {
                let n = d.normalize_or((a.0 - b.0).normalize_or(DVec3::X));
                best = Some((n, depth, pb + n * rb as f64));
            }
        }
    }
    best
}

/// The deepest touch between ship hull `a` (where, how turned, its class)
/// and object `o` (its id, where, how turned, its kind): the way out of
/// the object for the ship, how deep, and where; the object as the
/// spheres its parts fill (objects::shape).
fn touch_object(a: (DVec3, DQuat, usize), o: (u32, DVec3, DQuat, crate::objects::ObjKind)) -> Option<(DVec3, f64, DVec3)> {
    let (id, op, orot, kind) = o;
    if (a.0 - op).length() > crate::npc::hull_reach(a.2) + kind.size() as f64 * 1.2 {
        return None;
    }
    let parts = crate::objects::shape(kind, id);
    let mut best: Option<(DVec3, f64, DVec3)> = None;
    for &(za, ra) in &CLASSES[a.2].spheres {
        let pa = a.0 + a.1 * DVec3::new(0.0, 0.0, za);
        for &(c, rb) in parts.iter() {
            let pb = op + orot * c.as_dvec3();
            let d = pa - pb;
            let depth = (ra + rb) as f64 - d.length();
            if depth > 0.0 && best.is_none_or(|x| depth > x.1) {
                let n = d.normalize_or((a.0 - op).normalize_or(DVec3::X));
                best = Some((n, depth, pb + n * rb as f64));
            }
        }
    }
    best
}

/// The deepest touch between ship hull `a` and the navigation beacon
/// (where, how turned): the way out of it for the ship, how deep, and
/// where; the beacon as the spheres its parts fill (beacon::shape).
fn touch_beacon(a: (DVec3, DQuat, usize), bp: DVec3, bq: DQuat) -> Option<(DVec3, f64, DVec3)> {
    if (a.0 - bp).length() > crate::npc::hull_reach(a.2) + crate::beacon::reach() as f64 {
        return None;
    }
    let mut best: Option<(DVec3, f64, DVec3)> = None;
    for &(za, ra) in &CLASSES[a.2].spheres {
        let pa = a.0 + a.1 * DVec3::new(0.0, 0.0, za);
        for &(c, rb) in crate::beacon::shape().iter() {
            let pb = bp + bq * c.as_dvec3();
            let d = pa - pb;
            let depth = (ra + rb) as f64 - d.length();
            if depth > 0.0 && best.is_none_or(|x| depth > x.1) {
                let n = d.normalize_or((a.0 - bp).normalize_or(DVec3::X));
                best = Some((n, depth, pb + n * rb as f64));
            }
        }
    }
    best
}

/// a blow's `other`: the navigation beacon
const BEACON: u32 = u32::MAX - 1;

/// Two things touching along `n` (out of b, toward a), with inverse
/// masses `ia` and `ib` (0: held fast): how each one's velocity changes,
/// if they are closing.
fn bounce(va: DVec3, vb: DVec3, n: DVec3, ia: f64, ib: f64) -> Option<(DVec3, DVec3)> {
    let closing = (va - vb).dot(n);
    if closing >= 0.0 || ia + ib <= 0.0 {
        return None;
    }
    let j = -(1.0 + BOUNCE) * closing / (ia + ib);
    Some((n * j * ia, -n * j * ib))
}

/// A blow to a ship of the traffic: what it moves and changes speed by,
/// and the damage, by `dv`, from what (`other`).
struct Blow {
    id: u32,
    dp: DVec3,
    dv: DVec3,
    /// the change of speed its hull takes (a docked ship, held fast,
    /// takes what it would have free)
    hurt: f64,
    at: DVec3,
    other: u32,
}

/// what a ship of mass `m` (t) takes from a closing speed `closing` with
/// one of mass `other` (t; infinite: a station): its change of speed,
/// free to move
fn blow(closing: f64, m: f64, other: f64) -> f64 {
    (1.0 + BOUNCE) * closing * if other.is_finite() { other / (m + other) } else { 1.0 }
}

/// Find the things touching, part them, and let the hulls take it.
#[allow(clippy::too_many_arguments)]
pub fn collide(mut fx: Fx, clock: Res<SimClock>, mut fleet: ResMut<Fleet>, mut model: ResMut<SystemModel>, mut ship: ResMut<Ship>, mut msg: ResMut<Message>, mut seed: Local<u64>) {
    let t = clock.t;
    *seed = seed.wrapping_add(1);
    let mut rng = Rng::new(*seed ^ 0xC011_1DE5);
    // the player's bumps into a station (player.rs bounced it off)
    for (speed, dv, at, name) in std::mem::take(&mut ship.bumps) {
        let points = hull_share(dv) * CLASSES[ship.class].hull_strength();
        if points > 0.0 {
            crate::weapons::hit_player(&mut fx, &mut ship, &model, &mut msg, points, at, t, &format!("{name} (a collision at {speed:.0} m/s)"), false);
        }
    }
    let bodies = fleet.bodies();
    let mut blows: Vec<Blow> = Vec::new();
    let flying = !ship.docked && ship.wrecked.is_none();
    // the player's ship against the traffic's
    if flying {
        let im = 1.0 / ship.mass().max(1.0);
        for b in &bodies {
            let Some((n, depth, at)) = touch((ship.pos, ship.rot, ship.class), (b.pos, b.rot, b.class)) else { continue };
            let ib = if b.fixed { 0.0 } else { 1.0 / b.mass.max(1.0) };
            let share = im / (im + ib);
            ship.pos += n * depth * share;
            let Some((dva, dvb)) = bounce(ship.vel, b.vel, n, im, ib) else {
                blows.push(Blow { id: b.id, dp: -n * depth * (1.0 - share), dv: DVec3::ZERO, hurt: 0.0, at, other: crate::world::PLAYER_NEAR });
                continue;
            };
            ship.vel += dva;
            let speed = (ship.vel - dva - b.vel).dot(-n);
            blows.push(Blow { id: b.id, dp: -n * depth * (1.0 - share), dv: dvb, hurt: blow(speed, b.mass, ship.mass()), at, other: crate::world::PLAYER_NEAR });
            let name = fleet.npc(b.id).map_or("a ship".to_string(), |n| n.name.clone());
            let points = hull_share(dva.length()) * CLASSES[ship.class].hull_strength();
            if points > 0.0 {
                crate::weapons::hit_player(&mut fx, &mut ship, &model, &mut msg, points, at, t, &format!("{name} (a collision at {speed:.0} m/s)"), false);
            } else {
                msg.show(format!("Bumped into {name}."));
            }
            if !flying || ship.wrecked.is_some() {
                break;
            }
        }
        // and the objects in space (held on their orbits)
        let objects: Vec<_> = ship.objects.iter().map(|o| (o.id, o.pos, o.vel, o.rot, o.kind, o.name.clone())).collect();
        for (id, op, ov, orot, kind, name) in objects {
            let Some((n, depth, at)) = touch_object((ship.pos, ship.rot, ship.class), (id, op, orot, kind)) else { continue };
            ship.pos += n * depth;
            let Some((dva, _)) = bounce(ship.vel, ov, n, 1.0, 0.0) else { continue };
            ship.vel += dva;
            let speed = dva.length() / (1.0 + BOUNCE);
            ship.object_hits.push((id, (speed / OBJECT_KILL).powi(2) as f32, false));
            let points = hull_share(dva.length()) * CLASSES[ship.class].hull_strength();
            if points > 0.0 && ship.wrecked.is_none() {
                crate::weapons::hit_player(&mut fx, &mut ship, &model, &mut msg, points, at, t, &format!("{name} (a collision at {speed:.0} m/s)"), false);
            }
        }
        // and the navigation beacon (held on its point)
        if crate::beacon::has_beacon(&model) && ship.wrecked.is_none() {
            let (bp, bv, bq) = crate::beacon::state(&model, t);
            if let Some((n, depth, at)) = touch_beacon((ship.pos, ship.rot, ship.class), bp, bq) {
                ship.pos += n * depth;
                if let Some((dva, _)) = bounce(ship.vel, bv, n, 1.0, 0.0) {
                    ship.vel += dva;
                    let speed = dva.length() / (1.0 + BOUNCE);
                    let points = hull_share(dva.length()) * CLASSES[ship.class].hull_strength();
                    if points > 0.0 {
                        crate::weapons::hit_player(&mut fx, &mut ship, &model, &mut msg, points, at, t, &format!("the navigation beacon (a collision at {speed:.0} m/s)"), false);
                    } else {
                        msg.show("Bumped into the navigation beacon.".to_string());
                    }
                }
            }
        }
    }
    let beacon = crate::beacon::has_beacon(&model).then(|| crate::beacon::state(&model, t));
    let mut object_blows: Vec<(u32, f32)> = Vec::new();
    // the traffic's ships against each other (those at the ports kept
    // apart by them), and against the stations, out in space
    for i in 0..bodies.len() {
        let a = &bodies[i];
        for b in &bodies[i + 1..] {
            if (a.at_port && b.at_port) || (a.fixed && b.fixed) {
                continue;
            }
            let Some((n, depth, at)) = touch((a.pos, a.rot, a.class), (b.pos, b.rot, b.class)) else { continue };
            let ia = if a.fixed { 0.0 } else { 1.0 / a.mass.max(1.0) };
            let ib = if b.fixed { 0.0 } else { 1.0 / b.mass.max(1.0) };
            let share = ia / (ia + ib);
            let (dva, dvb) = bounce(a.vel, b.vel, n, ia, ib).unwrap_or((DVec3::ZERO, DVec3::ZERO));
            let closing = (b.vel - a.vel).dot(n).max(0.0);
            blows.push(Blow { id: a.id, dp: n * depth * share, dv: dva, hurt: blow(closing, a.mass, b.mass), at, other: b.id });
            blows.push(Blow { id: b.id, dp: -n * depth * (1.0 - share), dv: dvb, hurt: blow(closing, b.mass, a.mass), at, other: a.id });
        }
        if a.at_port {
            continue;
        }
        // the objects in space (held on their orbits): the ship bounces
        // off, both hurt
        for o in &ship.objects {
            let Some((n, depth, at)) = touch_object((a.pos, a.rot, a.class), (o.id, o.pos, o.rot, o.kind)) else { continue };
            let dv = bounce(a.vel, o.vel, n, 1.0, 0.0).map_or(DVec3::ZERO, |d| d.0);
            blows.push(Blow { id: a.id, dp: n * depth, dv, hurt: dv.length(), at, other: u32::MAX });
            object_blows.push((o.id, (dv.length() / (1.0 + BOUNCE) / OBJECT_KILL).powi(2) as f32));
        }
        // the navigation beacon
        if let Some((bp, bv, bq)) = beacon {
            if let Some((n, depth, at)) = touch_beacon((a.pos, a.rot, a.class), bp, bq) {
                let dv = bounce(a.vel, bv, n, 1.0, 0.0).map_or(DVec3::ZERO, |d| d.0);
                blows.push(Blow { id: a.id, dp: n * depth, dv, hurt: dv.length(), at, other: BEACON });
            }
        }
        let Some(st) = model.nearest_station(a.pos, t) else { continue };
        let (sp, sv, sq) = model.station_frame(st, t);
        let shape = &model.dock(st).shape;
        if (a.pos - sp).length() > shape.radius as f64 + crate::npc::hull_reach(a.class) {
            continue;
        }
        let sun = model.sun_at_station(st, t);
        for &(z, r) in &CLASSES[a.class].spheres {
            let p = a.pos + a.rot * DVec3::new(0.0, 0.0, z);
            let local = (sq.inverse() * (p - sp)).as_vec3();
            let Some((n, depth)) = shape.contact(local, r, sun) else { continue };
            let n = sq * n.as_dvec3();
            let dv = bounce(a.vel, sv, n, 1.0, 0.0).map_or(DVec3::ZERO, |d| d.0);
            blows.push(Blow { id: a.id, dp: n * depth as f64, dv, hurt: dv.length(), at: p, other: u32::MAX });
            break;
        }
    }
    for (id, share) in object_blows {
        ship.object_hits.push((id, share, false));
    }
    // the blows: each ship moved apart, its speed changed, its hull hurt
    for b in blows {
        fleet.nudge(b.id, b.dp, b.dv);
        let Some(class) = fleet.npc(b.id).map(|n| n.class) else { continue };
        let points = hull_share(b.hurt) * CLASSES[class].hull_strength();
        if points <= 0.0 {
            continue;
        }
        if (b.at - ship.pos).length() < crate::npc::NEWS_RANGE && b.other != crate::world::PLAYER_NEAR {
            let name = fleet.npc(b.id).map_or(String::new(), |n| n.name.clone());
            let with = if b.other == u32::MAX { "the station".to_string() } else if b.other == BEACON { "the navigation beacon".to_string() } else { fleet.npc(b.other).map_or("a ship".to_string(), |n| n.name.clone()) };
            msg.show(format!("{name} has collided with {with}."));
        }
        let by = if b.other == crate::world::PLAYER_NEAR || b.other == u32::MAX || b.other == BEACON { Side::Npc(b.id) } else { Side::Npc(b.other) };
        crate::weapons::hit_npc(&mut fx, &mut fleet, &mut model, &mut ship, &mut msg, &mut rng, b.id, points, b.at, t, by, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ship touches an object where its parts are (out along a relay's
    /// truss) and not where they aren't (beside its middle, clear of it).
    #[test]
    fn objects_are_solid_where_built() {
        use crate::objects::{OBJECT_IDS, ObjKind, shape};
        let id = OBJECT_IDS + 11;
        let parts = shape(ObjKind::Relay, id);
        let far = parts.iter().map(|(c, _)| *c).max_by(|a, b| a.x.abs().partial_cmp(&b.x.abs()).unwrap()).unwrap();
        let o = (id, DVec3::ZERO, DQuat::IDENTITY, ObjKind::Relay);
        let class = crate::ships::start_class();
        // the ship's middle right on the truss's far end
        assert!(touch_object((far.as_dvec3(), DQuat::IDENTITY, class), o).is_some());
        // well above the truss's end, clear of everything
        assert!(touch_object((far.as_dvec3() + DVec3::Y * 60.0, DQuat::IDENTITY, class), o).is_none());
    }

    /// Two ships meeting head on part, momentum kept; a heavy one moves
    /// the light one more; one held fast sends the other back.
    #[test]
    fn bounces_keep_momentum() {
        let n = DVec3::X;
        // a (on the +x side) coming at b at 10 m/s
        let (va, vb) = (DVec3::new(-10.0, 0.0, 0.0), DVec3::ZERO);
        let (ma, mb) = (20.0, 80.0);
        let (dva, dvb) = bounce(va, vb, n, 1.0 / ma, 1.0 / mb).unwrap();
        let before = va * ma + vb * mb;
        let after = (va + dva) * ma + (vb + dvb) * mb;
        assert!((before - after).length() < 1e-9);
        assert!(dva.length() > dvb.length());
        // parting at BOUNCE of the closing speed
        let part = ((va + dva) - (vb + dvb)).dot(n);
        assert!((part - 10.0 * BOUNCE).abs() < 1e-9);
        // moving apart already: nothing
        assert!(bounce(-va, vb, n, 1.0, 1.0).is_none());
        // against a station
        let (dva, dvb) = bounce(va, vb, n, 1.0, 0.0).unwrap();
        assert!((dva.x - 10.0 * (1.0 + BOUNCE)).abs() < 1e-9 && dvb == DVec3::ZERO);
        // the damage: a touch nothing, KILL_DV all of it
        assert_eq!(hull_share(0.5), 0.0);
        assert!((hull_share(KILL_DV) - 1.0).abs() < 1e-9);
    }
}
