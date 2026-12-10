//! The miners' drones: a miner hovering at its rock sends its drones down
//! to the surface, as the player's do: round the rock clear of its lumps,
//! down to a spot under the miner, a spell hovering over it kicking up
//! dust, and back up; again and again until the miner is done. Seen only
//! (they are not saved: a miner's work is its timetable's).

use crate::drone::{flight_secs, route, route_len, HOVER, MINE_SECS, SHIELD_Z};
use crate::player::{Ship, SimClock};
use crate::world::{SystemEntity, SystemModel};
use bevy::light::NotShadowCaster;
use bevy::math::DVec3;
use bevy::prelude::*;

/// a miner's drones: two or three
fn drones_of(miner: u32) -> u8 {
    2 + (miner % 2) as u8
}

/// game s between one drone setting off and the next
const STAGGER: f64 = 12.0;
/// game s aboard between trips
const TURNAROUND: f64 = 20.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Leg {
    Aboard,
    Out,
    Work,
    Back,
}

struct Unit {
    miner: u32,
    k: u8,
    rock: usize,
    /// the spot under it on the surface and the ground's slope there, in
    /// the rock's own frame at radius 1
    spot: Vec3,
    normal: Vec3,
    /// where the leg under way starts, relative to the rock's centre
    from: DVec3,
    leg: Leg,
    t0: f64,
    t1: f64,
    trip: u32,
    entity: Entity,
    /// its marker light
    beacon: Entity,
}

/// The miners' drones in the player's system.
#[derive(Resource, Default)]
pub struct MinerDrones {
    units: Vec<Unit>,
    sys: usize,
    last_t: f64,
}

#[derive(Component)]
pub struct MinerDrone;

/// a miner's drone's marker light: a point that stays a few pixels across
/// however far off it is, blinking, so the drones can be followed down to
/// the rock
#[derive(Component)]
pub struct MinerBeacon;

/// A puff of dust under a miner's drone: in the rock's own frame (it turns
/// with the rock), when it was kicked up (real s), how it grows and fades.
#[derive(Component)]
pub struct MinerDust {
    rock: usize,
    from: Vec3,
    drift: Vec3,
    born: f32,
    life: f32,
    size: (f32, f32),
    colour: [f32; 3],
    alpha: f32,
    material: Handle<StandardMaterial>,
}

fn hash(a: u64, b: u64) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h & 0xFFFF) as f32 / 65535.0
}

/// Fly the miners' drones, and put their models where they are.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly(
    mut commands: Commands,
    clock: Res<SimClock>,
    ship: Res<Ship>,
    model: Res<SystemModel>,
    fleet: Res<crate::npc::Fleet>,
    mut drones: ResMut<MinerDrones>,
    mut models: Query<(&mut Transform, &mut Visibility), (With<MinerDrone>, Without<MinerBeacon>)>,
    mut beacons: Query<&mut Transform, (With<MinerBeacon>, Without<MinerDrone>)>,
    time: Res<Time>,
    mut light: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let t = clock.t;
    // another system, or another game: none of these are about
    if drones.sys != model.index || t < drones.last_t {
        for u in drones.units.drain(..) {
            if let Ok(mut e) = commands.get_entity(u.entity) {
                e.despawn();
            }
        }
        drones.sys = model.index;
    }
    drones.last_t = t;
    let working = fleet.miners_at_work(&model);
    // those whose miner is done (or gone) are aboard it: gone with it
    drones.units.retain(|u| {
        let keep = working.iter().any(|w| w.0 == u.miner && w.2 == u.rock);
        if !keep {
            if let Ok(mut e) = commands.get_entity(u.entity) {
                e.despawn();
            }
        }
        keep
    });
    // a miner just set to work: its drones, aboard, to set off in turn
    for &(id, _, rock, _) in &working {
        if drones.units.iter().any(|u| u.miner == id) {
            continue;
        }
        let (bulb, glow) = light
            .get_or_insert_with(|| {
                (
                    meshes.add(Sphere::new(0.3).mesh().ico(1).unwrap()),
                    materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.75, 0.35), emissive: LinearRgba::rgb(8.0, 5.0, 2.0), unlit: true, ..default() }),
                )
            })
            .clone();
        // (a mining corporation's miners fly its own make)
        let mk = match fleet.npc(id).and_then(|n| n.faction) {
            Some(0) => 4,
            Some(1) => 5,
            _ => 2,
        };
        for k in 0..drones_of(id) {
            let entity = commands.spawn((Transform::default(), Visibility::Hidden, MinerDrone, SystemEntity)).id();
            crate::drone::build_pod(&mut commands, entity, &mut meshes, &mut materials, crate::drone::PodUse::Still, mk);
            // (on its tower's top)
            let beacon = commands.spawn((Mesh3d(bulb.clone()), MeshMaterial3d(glow.clone()), Transform::from_xyz(0.0, 0.0, -1.2), NotShadowCaster, MinerBeacon)).id();
            commands.entity(entity).add_child(beacon);
            drones.units.push(Unit { miner: id, k, rock, spot: Vec3::Y, normal: Vec3::Y, from: DVec3::ZERO, leg: Leg::Aboard, t0: t, t1: t + STAGGER * k as f64, trip: 0, entity, beacon });
        }
    }
    for u in drones.units.iter_mut() {
        let Some(&(_, mpos, rock, until)) = working.iter().find(|w| w.0 == u.miner) else { continue };
        let body = &model.bodies[rock];
        let r = body.radius;
        let (rp, _) = model.state(rock, t);
        // (all in the rock's own frame: the miner turns with it, and the
        // drones' spots with it)
        let rot = crate::world::rock_rotation(&model, rock, t);
        let drot = rot.as_dquat();
        let miner = drot.inverse() * (mpos - rp);
        let clear = miner.length();
        let ground = |u: &Unit| -> DVec3 { (u.spot * r as f32).as_dvec3() + u.normal.as_dvec3() * (SHIELD_Z as f64 + HOVER) };
        // on to the leg it is on now (several, at a high time warp)
        for _ in 0..8 {
            if t < u.t1 {
                break;
            }
            let start = u.t1;
            match u.leg {
                Leg::Aboard => {
                    // a trip, if there is time for it before the miner is
                    // done: down to a spot under the miner, a little aside
                    u.trip += 1;
                    let seed = (u.miner as u64) << 16 | (u.k as u64) << 8 | u.trip as u64;
                    let down = miner.normalize_or(DVec3::Y).as_vec3();
                    let aside = Quat::from_axis_angle(down, hash(seed, 1) * std::f32::consts::TAU) * down.any_orthonormal_vector();
                    let dir = (down + aside * (0.01 + 0.03 * hash(seed, 2))).normalize();
                    let (spot, normal) = crate::world::asteroid_ground(body.seed, dir);
                    let low = (spot * r as f32).as_dvec3();
                    let flight = flight_secs(route_len(miner, low, clear));
                    if start + 2.0 * flight + MINE_SECS * 1.2 > until {
                        u.t1 = f64::INFINITY;
                        break;
                    }
                    u.spot = spot;
                    u.normal = normal;
                    u.from = miner;
                    u.leg = Leg::Out;
                    u.t0 = start;
                    u.t1 = start + flight;
                }
                Leg::Out => {
                    u.leg = Leg::Work;
                    u.t0 = start;
                    u.t1 = start + MINE_SECS * (0.8 + 0.4 * hash(u.miner as u64, u.trip as u64) as f64);
                }
                Leg::Work => {
                    u.leg = Leg::Back;
                    u.from = ground(u);
                    u.t0 = start;
                    u.t1 = start + flight_secs(route_len(miner, u.from, clear));
                }
                Leg::Back => {
                    u.leg = Leg::Aboard;
                    u.t0 = start;
                    u.t1 = start + TURNAROUND;
                }
            }
        }
        let Ok((mut tr, mut vis)) = models.get_mut(u.entity) else { continue };
        let k = ((t - u.t0) / (u.t1 - u.t0).max(1e-3)).clamp(0.0, 1.0);
        let at = |k: f64| -> DVec3 {
            match u.leg {
                Leg::Out => route(u.from, ground(u), clear, k, false),
                Leg::Back => route(miner, u.from, clear, k, true),
                _ => ground(u),
            }
        };
        if u.leg == Leg::Aboard {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Inherited;
        let normal = u.normal.as_dvec3();
        // plate first in flight; near the ground, its plate (and eye) down
        let face = match u.leg {
            Leg::Work => -normal,
            _ => {
                let ahead = at((k + 0.01).min(1.0)) - at((k - 0.01).max(0.0));
                let near = (at(k) - ground(u)).length() < (r * 0.1).min(300.0);
                if near { -normal } else { ahead.normalize_or(-normal) }
            }
        };
        tr.translation = (rp + drot * at(k) - ship.pos).as_vec3();
        tr.rotation = rot * Quat::from_rotation_arc(Vec3::NEG_Z, face.as_vec3());
        // its light: a few pixels across however far, a blink a second
        if let Ok(mut b) = beacons.get_mut(u.beacon) {
            let far = (tr.translation.length() / 100.0).max(1.0);
            let blink = (time.elapsed_secs() + u.k as f32 * 0.37).fract() < 0.2;
            b.scale = Vec3::splat(far * if blink { 1.8 } else { 1.0 });
        }
    }
}

/// how often a working drone kicks up a puff, real s
const DUST_EVERY: f32 = 0.08;

/// Dust under the miners' drones at work: puffs billowing out from the
/// ground, the rock's own colour, spreading and fading.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn dust(
    mut commands: Commands,
    time: Res<Time>,
    ship: Res<Ship>,
    clock: Res<SimClock>,
    model: Res<SystemModel>,
    drones: Res<MinerDrones>,
    mut puffs: Query<(Entity, &MinerDust, &mut Transform)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut next: Local<f32>,
    mut seed: Local<u64>,
    mut ball: Local<Option<Handle<Mesh>>>,
) {
    let now = time.elapsed_secs();
    let ball = ball.get_or_insert_with(|| meshes.add(Sphere::new(1.0).mesh().uv(16, 10))).clone();
    if now >= *next && clock.accel <= 100.0 {
        *next = now + DUST_EVERY;
        for u in drones.units.iter().filter(|u| u.leg == Leg::Work && u.rock < model.bodies.len()) {
            use crate::galaxy::Look;
            let body = &model.bodies[u.rock];
            let colour = match body.look {
                Some(Look::Ice) => [0.82, 0.86, 0.9],
                Some(Look::Carbonaceous) => [0.13, 0.12, 0.11],
                Some(Look::Metallic) => [0.48, 0.48, 0.5],
                _ => [0.36, 0.32, 0.28],
            };
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407 + u.miner as u64 * 7 + u.k as u64);
            let mut rng = crate::rng::Rng::new(*seed);
            let mut rr = |a: f64, b: f64| rng.range(a, b) as f32;
            let side = u.normal.any_orthonormal_vector();
            let out = Quat::from_axis_angle(u.normal, rr(0.0, std::f64::consts::TAU)) * side;
            let shade = rr(0.75, 1.1);
            let colour = [colour[0] * shade, colour[1] * shade, colour[2] * shade];
            let material = materials.add(StandardMaterial { base_color: Color::srgba(colour[0], colour[1], colour[2], 0.0), alpha_mode: AlphaMode::Blend, perceptual_roughness: 1.0, ..default() });
            commands.spawn((
                Mesh3d(ball.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_scale(Vec3::ZERO),
                NotShadowCaster,
                MinerDust {
                    rock: u.rock,
                    from: u.spot * body.radius as f32 + u.normal * 0.4,
                    drift: out * rr(1.5, 4.0) + u.normal * rr(0.3, 1.5),
                    born: now,
                    life: rr(3.0, 5.0),
                    size: (rr(0.5, 0.9), rr(3.0, 5.5)),
                    colour,
                    alpha: rr(0.4, 0.6),
                    material,
                },
                SystemEntity,
            ));
        }
    }
    for (e, p, mut tr) in puffs.iter_mut() {
        let age = now - p.born;
        if age > p.life || p.rock >= model.bodies.len() {
            commands.entity(e).despawn();
            continue;
        }
        let k = age / p.life;
        let spread = 1.0 - (1.0 - k).powi(2);
        let (rp, _) = model.state(p.rock, clock.t);
        let rot = crate::world::rock_rotation(&model, p.rock, clock.t);
        tr.translation = (rp - ship.pos).as_vec3() + rot * (p.from + p.drift * spread * p.life * 0.6);
        tr.scale = Vec3::splat(p.size.0 + (p.size.1 - p.size.0) * k.sqrt());
        let a = p.alpha * (k / 0.08).min(1.0) * (1.0 - k).powf(1.5);
        if let Some(mut m) = materials.get_mut(&p.material) {
            m.base_color = Color::srgba(p.colour[0], p.colour[1], p.colour[2], a);
        }
    }
}

/// A raider's drone fetching a container: out to it, and back towing it.
struct Fetch {
    raider: u32,
    /// the container: its id, what is in it, its entity (taken in tow)
    crate_id: u32,
    good: usize,
    tons: u32,
    back: bool,
    from: DVec3,
    t0: f64,
    t1: f64,
    entity: Entity,
    beacon: Entity,
}

/// The raiders' drones out fetching containers.
#[derive(Resource, Default)]
pub struct SalvageDrones {
    units: Vec<Fetch>,
    sys: usize,
    last_t: f64,
}

/// a container in a raider's drone's tow, hidden from the world while it
/// goes
#[derive(Component)]
pub struct InTow;

/// Raiders with containers near (from a wreck: theirs, or anyone's) send
/// their drones to fetch them, one at a time: out to the nearest, latched
/// on, back with it in tow, its cargo into the raider's hold; none left,
/// the raider goes on its way.
#[allow(clippy::too_many_arguments)]
pub fn salvage(
    mut commands: Commands,
    clock: Res<SimClock>,
    ship: Res<Ship>,
    model: Res<SystemModel>,
    time: Res<Time>,
    mut fleet: ResMut<crate::npc::Fleet>,
    mut drones: ResMut<SalvageDrones>,
    crates: Query<(Entity, &crate::weapons::Crate), Without<InTow>>,
    mut models: Query<&mut Transform, (With<MinerDrone>, Without<MinerBeacon>)>,
    mut beacons: Query<&mut Transform, (With<MinerBeacon>, Without<MinerDrone>)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut light: Local<Option<(Handle<Mesh>, Handle<StandardMaterial>)>>,
) {
    let t = clock.t;
    if drones.sys != model.index || t < drones.last_t {
        for u in drones.units.drain(..) {
            if let Ok(mut e) = commands.get_entity(u.entity) {
                e.despawn();
            }
        }
        drones.sys = model.index;
    }
    drones.last_t = t;
    let raiders = fleet.raiders_here();
    let near = |at: DVec3, taken: &[u32]| {
        ship.crates
            .iter()
            .filter(|c| !taken.contains(&c.id) && (c.pos - at).length() < crate::npc::SALVAGE_RANGE)
            .min_by(|a, b| (a.pos - at).length().total_cmp(&(b.pos - at).length()))
            .cloned()
    };
    let mut taken: Vec<u32> = drones.units.iter().map(|u| u.crate_id).collect();
    // a raider with containers near and its drone aboard: off it goes
    for &(id, at, lurking) in &raiders {
        if drones.units.iter().any(|u| u.raider == id) {
            continue;
        }
        let Some(c) = near(at, &taken) else {
            if !lurking {
                fleet.salvage_done(id, t);
            }
            continue;
        };
        if lurking {
            fleet.start_salvage(id, t);
        }
        let (bulb, glow) = light
            .get_or_insert_with(|| {
                (
                    meshes.add(Sphere::new(0.3).mesh().ico(1).unwrap()),
                    materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.75, 0.35), emissive: LinearRgba::rgb(8.0, 5.0, 2.0), unlit: true, ..default() }),
                )
            })
            .clone();
        let entity = commands.spawn((Transform::default(), Visibility::Inherited, MinerDrone, SystemEntity)).id();
        crate::drone::build_pod(&mut commands, entity, &mut meshes, &mut materials, crate::drone::PodUse::Still, 2);
        let beacon = commands.spawn((Mesh3d(bulb), MeshMaterial3d(glow), Transform::from_xyz(0.0, 0.0, -1.2), NotShadowCaster, MinerBeacon)).id();
        commands.entity(entity).add_child(beacon);
        let d = (c.pos - at).length();
        taken.push(c.id);
        drones.units.push(Fetch { raider: id, crate_id: c.id, good: c.good, tons: c.tons, back: false, from: at, t0: t, t1: t + flight_secs(d), entity, beacon });
    }
    // fly them: out to the container (where it has drifted to), back to
    // the raider (where it has got to)
    let mut k = 0;
    while k < drones.units.len() {
        let u = &mut drones.units[k];
        let raider = fleet.state(u.raider).map(|s| s.0);
        let target = ship.crates.iter().find(|c| c.id == u.crate_id).map(|c| c.pos);
        let gone = raider.is_none() || (!u.back && target.is_none());
        if gone {
            if let Ok(mut e) = commands.get_entity(u.entity) {
                e.despawn();
            }
            drones.units.remove(k);
            continue;
        }
        let rp = raider.unwrap();
        let kk = ((t - u.t0) / (u.t1 - u.t0).max(1e-3)).clamp(0.0, 1.0);
        let s = kk * kk * (3.0 - 2.0 * kk);
        let (a, b) = if u.back { (u.from, rp) } else { (u.from, target.unwrap()) };
        let pos = a.lerp(b, s);
        if let Ok(mut tr) = models.get_mut(u.entity) {
            tr.translation = (pos - ship.pos).as_vec3();
            tr.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, (b - a).normalize_or(DVec3::NEG_Z).as_vec3());
            if let Ok(mut bt) = beacons.get_mut(u.beacon) {
                let far = (tr.translation.length() / 100.0).max(1.0);
                let blink = (time.elapsed_secs() * 1.3).fract() < 0.2;
                bt.scale = Vec3::splat(far * if blink { 1.8 } else { 1.0 });
            }
        }
        if kk >= 1.0 {
            if !u.back {
                // latched on: the container out of the world, in tow
                if let Some((e, _)) = crates.iter().find(|(_, c)| c.id == u.crate_id) {
                    commands.entity(e).despawn();
                }
                let tow = commands.spawn((Transform::from_xyz(0.0, 0.0, 2.6).with_scale(Vec3::splat(0.7)), Visibility::Inherited)).id();
                crate::ship_model::build_container(&mut commands, tow, &mut meshes, &mut materials, &mut images, (u.crate_id % 6) as usize);
                commands.entity(u.entity).add_child(tow);
                u.back = true;
                u.from = pos;
                u.t0 = t;
                u.t1 = t + flight_secs((rp - pos).length());
            } else {
                // home: its cargo into the raider's hold
                let (raider, good, tons, e) = (u.raider, u.good, u.tons, u.entity);
                fleet.give_cargo(raider, good, tons);
                if let Ok(mut c) = commands.get_entity(e) {
                    c.despawn();
                }
                drones.units.remove(k);
                continue;
            }
        }
        k += 1;
    }
}
