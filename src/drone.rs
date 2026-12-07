//! Mining drones: an upgrade bought at a shipyard, as many as the ship has
//! external slots for. Each is a round pod in the manner of the space
//! pods of the films of the late sixties (an original design, its face a
//! panel: they fly themselves), with two arms under its face, riding in
//! its slot on the capsule's side.
//!
//! Each drone is active or not (the Drone control window). Active and
//! aboard, it goes to work by itself: with a cargo container targeted
//! (from a wreck), it flies out, takes it in its arms and brings it back,
//! if the hold has room; in orbit round an asteroid, it flies down,
//! hovers over a spot on the surface working the rock with its arms,
//! mines for a couple of minutes and
//! flies back with a tonne of what the asteroid is made of (ice or iron
//! ore), again and again until the asteroid is mined out, the hold is
//! full or it is made inactive (it then comes back). Each asteroid holds
//! a deposit by its size, which runs down as it is mined. All in game
//! time, so time acceleration speeds it up. While any are out the ship
//! can neither jump nor dock.

use crate::market;
use crate::player::{Message, ShipCamera, SimClock, Ship};
use crate::ships::{CLASSES, Design};
use crate::world::{BodyKind, BodyVisual, SystemModel};
use bevy::app::Propagate;
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;
use std::f32::consts::FRAC_PI_2;

/// tonnes it brings back from a trip
const LOAD_T: u32 = 1;
/// the most drones a ship carries (its external slots)
pub const MAX_DRONES: usize = 6;
/// the pod's radius, m
const POD_R: f32 = 0.55;
/// a mining drone hovers this high over its spot, m (its face down, its
/// arms working the rock)
const HOVER: f64 = 2.5;
/// game seconds on the surface, and taking hold of a container
const MINE_SECS: f64 = 150.0;
const GRAB_SECS: f64 = 4.0;
/// a flight takes this long, plus a second for every this many metres,
/// within these bounds, s
const FLIGHT_BASE: f64 = 20.0;
const FLIGHT_SPEED: f64 = 400.0;
const FLIGHT_MAX: f64 = 300.0;
/// drones set off no closer together than this, s
const LAUNCH_GAP: f64 = 3.0;

/// What has been mined from each asteroid, by (system, body).
#[derive(Resource, Default)]
pub struct Deposits {
    mined: std::collections::HashMap<(usize, usize), u32>,
}

impl Deposits {
    /// tonnes an asteroid of radius `radius` holds to start with: from
    /// some 14 t for a 2 km rock to several hundred for the biggest
    fn full(radius: f64) -> u32 {
        (10.0 + radius / 1000.0 * 2.0).round() as u32
    }

    /// tonnes left in body `body` of system `sys`
    pub fn left(&self, sys: usize, body: usize, radius: f64) -> u32 {
        Self::full(radius).saturating_sub(self.mined.get(&(sys, body)).copied().unwrap_or(0))
    }

    fn take(&mut self, sys: usize, body: usize, t: u32) {
        *self.mined.entry((sys, body)).or_insert(0) += t;
    }
}


#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// aboard, in its slot
    Stowed,
    Outbound,
    /// on the asteroid, mining; or taking hold of a container
    Working,
    Returning,
}

/// What a drone is out for: an asteroid (a body), or a container (its id).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Mine(usize),
    Salvage(u32),
}

/// One drone.
pub struct Unit {
    /// set to go to work by itself
    pub active: bool,
    pub phase: Phase,
    pub job: Job,
    /// mining: where the leg under way starts, relative to the asteroid;
    /// the landing spot on the surface as drawn and the ground's slope
    /// there, in the asteroid's own frame at radius 1
    from: DVec3,
    spot: Vec3,
    normal: Vec3,
    /// salvage: where it took hold of the container, when, and how it was
    /// drifting
    grab: (DVec3, DVec3, f64),
    /// the leg under way, game time
    t0: f64,
    t1: f64,
    /// where it is (system frame) and its velocity, and its attitude
    pos: DVec3,
    vel: DVec3,
    rot: Quat,
    /// the frame the targeting computer's view turns with: its own
    /// attitude in flight; over the rock, up away from the ground (its
    /// arms' side toward -Z), so the ground stays at the foot of the view
    view: Quat,
    last_t: f64,
    /// what it brings back: a good, a tonne
    carrying: Option<usize>,
    /// its engines (for the flames): the main thruster at its back, 0..1,
    /// and the way the attitude jets push, in its own frame
    pub main: f32,
    pub push: Vec3,
    /// why it isn't working, while active and aboard
    pub idle: String,
    entity: Entity,
    label: Entity,
}

impl Unit {
    fn new() -> Unit {
        Unit {
            active: false,
            phase: Phase::Stowed,
            job: Job::Mine(0),
            from: DVec3::ZERO,
            spot: Vec3::Y,
            normal: Vec3::Y,
            grab: (DVec3::ZERO, DVec3::ZERO, 0.0),
            t0: 0.0,
            t1: 0.0,
            pos: DVec3::ZERO,
            vel: DVec3::ZERO,
            rot: Quat::IDENTITY,
            view: Quat::IDENTITY,
            last_t: 0.0,
            carrying: None,
            main: 0.0,
            push: Vec3::ZERO,
            idle: String::new(),
            entity: Entity::PLACEHOLDER,
            label: Entity::PLACEHOLDER,
        }
    }

    /// away from the ship
    pub fn out(&self) -> bool {
        self.phase != Phase::Stowed
    }

    /// what it is doing, in a few words
    pub fn doing(&self, model: &SystemModel, t: f64) -> String {
        let left = fmt_secs((self.t1 - t).max(0.0));
        let name = match self.job {
            Job::Mine(i) => model.bodies.get(i).map_or(String::new(), |b| b.name.clone()),
            Job::Salvage(_) => "a container".into(),
        };
        let load = self.carrying.map_or(String::new(), |g| format!(" with {} t of {}", LOAD_T, market::GOODS[g].to_lowercase()));
        match (self.phase, self.job) {
            (Phase::Stowed, _) if self.active => if self.idle.is_empty() { "active, aboard".into() } else { format!("active: {}", self.idle) },
            (Phase::Stowed, _) => "inactive, aboard".into(),
            (Phase::Outbound, Job::Mine(_)) => format!("flying down to {name}, {left}"),
            (Phase::Outbound, Job::Salvage(_)) => format!("flying out to {name}, {left}"),
            (Phase::Working, Job::Mine(_)) => format!("mining {name}, {left} to go"),
            (Phase::Working, Job::Salvage(_)) => format!("taking hold of {name}, {left}"),
            (Phase::Returning, _) => format!("flying back{load}, {left}"),
        }
    }
}

/// The ship's drones.
#[derive(Resource, Default)]
pub struct Drones {
    pub units: Vec<Unit>,
    next_launch: f64,
}

impl Drones {
    /// any away from the ship
    pub fn any_out(&self) -> bool {
        self.units.iter().any(|u| u.out())
    }


    pub fn phase(&self, i: usize) -> Option<Phase> {
        self.units.get(i).map(|u| u.phase)
    }
}

/// a drone's model, and its label (which drone)
#[derive(Component)]
pub struct DroneModel(usize);
#[derive(Component)]
pub struct DroneLabel(usize);
/// the Drone control window's text, a drone's line in it (its row, its
/// words, its active / inactive button)
#[derive(Component)]
pub struct MiningText;
#[derive(Component)]
pub struct DroneRow(usize);
#[derive(Component)]
pub struct DroneText(usize);
#[derive(Component)]
pub struct DroneToggle(usize);

fn flight_secs(dist: f64) -> f64 {
    (FLIGHT_BASE + dist / FLIGHT_SPEED).min(FLIGHT_MAX)
}

fn smooth(u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

fn fmt_secs(s: f64) -> String {
    let s = s.ceil() as i64;
    if s < 60 { format!("{s} s") } else { format!("{}:{:02}", s / 60, s % 60) }
}

/// Where drone `i` sits on ship class `class`: in external slot `i` on the
/// capsule's side, its back to the hull, its face out (ship frame: the
/// pod's middle, and its attitude).
pub fn mount(class: usize, i: usize) -> (Vec3, Quat) {
    let Design::Freighter(f) = &CLASSES[class].design;
    let (at, out) = crate::ship_model::hardpoint(f, i);
    (at + out * (POD_R + 0.08), Quat::from_rotation_arc(Vec3::NEG_Z, out))
}

/// The asteroid the ship is in orbit round, to mine: the targeted one, or
/// else the nearest one it is bound to. Or why there is none.
fn asteroid(ship: &Ship, model: &SystemModel, deposits: &Deposits, t: f64) -> Result<usize, String> {
    let bound_to = |i: usize| {
        let b = &model.bodies[i];
        let (ap, av) = model.state(i, t);
        let d = (ship.pos - ap).length();
        let v = (ship.vel - av).length();
        d < b.radius * 2.2 + 5_000.0 && v < (2.0 * b.mu / d.max(1.0)).sqrt() + 15.0
    };
    let minable = |i: usize| model.bodies[i].kind == BodyKind::Asteroid && model.bodies[i].ore.is_some();
    let pick = ship.target.filter(|&i| ship.target_ship.is_none() && minable(i)).or_else(|| {
        (0..model.bodies.len()).filter(|&i| minable(i) && bound_to(i)).min_by(|&a, &b| {
            let da = (model.state(a, t).0 - ship.pos).length();
            let db = (model.state(b, t).0 - ship.pos).length();
            da.partial_cmp(&db).unwrap()
        })
    });
    let Some(i) = pick else {
        return Err("get into orbit round an asteroid, or target a container".into());
    };
    let b = &model.bodies[i];
    if !bound_to(i) {
        return Err(format!("get into orbit round {} (within {}, slow)", b.name, crate::hud::fmt_dist(b.radius * 1.2 + 5_000.0)));
    }
    if deposits.left(model.index, i, b.radius) == 0 {
        return Err(format!("{} is mined out", b.name));
    }
    Ok(i)
}

/// Keep a drone for each fitted, with its model and label; a sold drone
/// goes (one aboard).
pub fn keep(
    mut commands: Commands,
    ship: Res<Ship>,
    mut drones: ResMut<Drones>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    hud: Single<Entity, With<crate::hud::HudRoot>>,
) {
    let want = (ship.fit.mk(crate::modules::Kind::Drone) as usize).min(MAX_DRONES);
    while drones.units.len() > want {
        let u = drones.units.pop().unwrap();
        commands.entity(u.entity).despawn();
        commands.entity(u.label).despawn();
    }
    while drones.units.len() < want {
        let i = drones.units.len();
        let mut u = Unit::new();
        u.entity = commands
            .spawn((Transform::default(), Visibility::Hidden, DroneModel(i), Propagate(RenderLayers::layer(crate::camera::OWN_SHIP_LAYER))))
            .id();
        build_pod(&mut commands, u.entity, &mut meshes, &mut materials, true);
        u.label = commands
            .spawn((
                Text::new(""),
                TextFont::from_font_size(13.0),
                TextColor(Color::srgb(1.0, 0.8, 0.4)),
                Node { position_type: PositionType::Absolute, display: Display::None, ..default() },
                DroneLabel(i),
            ))
            .id();
        commands.entity(*hud).add_child(u.label);
        drones.units.push(u);
    }
}

/// Set drone `i` active or not (an active one out comes back when set
/// inactive).
pub fn set_active(drones: &mut Drones, i: usize, active: bool, model: &SystemModel, ship: &Ship, t: f64, msg: &mut Message) {
    let Some(u) = drones.units.get_mut(i) else { return };
    u.active = active;
    if !active && matches!(u.phase, Phase::Outbound | Phase::Working) {
        // back now: from where it is, round the asteroid
        if let Job::Mine(b) = u.job {
            u.from = u.pos - model.state(b, t).0;
        } else {
            u.grab = (u.pos, u.vel, t);
        }
        u.phase = Phase::Returning;
        u.t0 = t;
        u.t1 = t + flight_secs((u.pos - ship.pos).length());
    }
    msg.show(format!("Drone {}: {}.", i + 1, if active { "active" } else { "inactive" }));
}

/// The drones at work: active ones aboard set off (for a targeted
/// container, or the asteroid the ship is in orbit round), and those out
/// fly their legs, mine, take hold, and bring their loads aboard.
#[allow(clippy::too_many_arguments)]
pub fn fly(
    mut commands: Commands,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    mut ship: ResMut<Ship>,
    mut drones: ResMut<Drones>,
    mut msg: ResMut<Message>,
    bodies: Query<(&BodyVisual, &Transform)>,
    mut deposits: ResMut<Deposits>,
    mut crates: Query<(Entity, &crate::weapons::Crate, &mut crate::weapons::Debris)>,
) {
    let t = clock.t;
    let class = ship.class;
    let mount_at = |i: usize, ship: &Ship| {
        let (at, _) = mount(class, i);
        ship.pos + ship.rot * at.as_dvec3()
    };
    // room in the hold, less what the drones out will bring
    let coming = drones.units.iter().filter(|u| u.out()).count() as u32 * LOAD_T;
    let mut room = ship.capacity().saturating_sub(ship.cargo_used()).saturating_sub(coming);

    // ---- set off
    let n = drones.units.len();
    for i in 0..n {
        let next = drones.next_launch;
        let u = &mut drones.units[i];
        if !u.active || u.out() {
            continue;
        }
        if ship.docked {
            u.idle = "docked".into();
            continue;
        }
        if room < LOAD_T {
            u.idle = "the hold is full".into();
            continue;
        }
        if t < next {
            continue;
        }
        // a container targeted, not already taken by another
        let container = ship.target_ship.filter(|&id| crate::weapons::is_crate(id)).and_then(|id| ship.crates.iter().find(|c| c.id == id)).map(|c| (c.id, c.pos));
        let taken: Vec<Job> = drones.units.iter().filter(|o| o.out()).map(|o| o.job).collect();
        let u = &mut drones.units[i];
        let start = mount_at(i, &ship);
        if let Some((id, cp)) = container.filter(|(id, _)| !taken.contains(&Job::Salvage(*id))) {
            u.job = Job::Salvage(id);
            u.phase = Phase::Outbound;
            u.from = start;
            u.t0 = t;
            u.t1 = t + flight_secs((cp - start).length());
            u.carrying = None;
            u.idle.clear();
        } else {
            match asteroid(&ship, &model, &deposits, t) {
                Err(why) => {
                    u.idle = why;
                    continue;
                }
                Ok(b) => {
                    // no more drones on it than it has tonnes left
                    let on_it = taken.iter().filter(|j| **j == Job::Mine(b)).count() as u32 * LOAD_T;
                    let body = &model.bodies[b];
                    if deposits.left(model.index, b, body.radius) <= on_it {
                        u.idle = format!("{} is being mined out", body.name);
                        continue;
                    }
                    let (ap, _) = model.state(b, t);
                    let rel = start - ap;
                    // down below where it is: the spot in the asteroid's frame
                    let rot = bodies.iter().find(|(bv, _)| bv.0 == b).map_or(Quat::IDENTITY, |(_, tr)| tr.rotation);
                    let (spot, normal) = crate::world::asteroid_ground(body.seed, rot.inverse() * rel.as_vec3());
                    let low = (rot * spot * body.radius as f32).as_dvec3();
                    u.job = Job::Mine(b);
                    u.phase = Phase::Outbound;
                    u.from = rel;
                    u.spot = spot;
                    u.normal = normal;
                    u.t0 = t;
                    u.t1 = t + flight_secs(route_len(rel, low, body.radius * CLEAR_RADII));
                    u.carrying = None;
                    u.idle.clear();
                    msg.show(format!("Drone {} away to {} ({}).", i + 1, body.name, market::GOODS[body.ore.unwrap()].to_lowercase()));
                }
            }
        }
        u.pos = start;
        u.vel = ship.vel;
        u.last_t = t;
        drones.next_launch = t + LAUNCH_GAP;
        room -= LOAD_T;
    }

    // ---- fly
    for i in 0..n {
        let home = mount_at(i, &ship);
        let u = &mut drones.units[i];
        if !u.out() {
            continue;
        }
        let k = ((t - u.t0) / (u.t1 - u.t0).max(1e-3)).clamp(0.0, 1.0);
        // where it is, which way it faces, and which way it is heading
        // (over its spot it faces the ground: which way its top is then)
        let mut upright: Option<DVec3> = None;
        let (pos, face): (DVec3, DVec3) = match u.job {
            Job::Mine(b) if b < model.bodies.len() => {
                let body = &model.bodies[b];
                let (ap, _) = model.state(b, t);
                let rot = bodies.iter().find(|(bv, _)| bv.0 == b).map_or(Quat::IDENTITY, |(_, tr)| tr.rotation);
                let low = (rot * u.spot * body.radius as f32).as_dvec3();
                let normal = (rot * u.normal).as_dvec3();
                // hovering over its spot, its face and arms to the ground,
                // bobbing a little as it works
                let bob = if u.phase == Phase::Working { 0.25 * (t * 0.9 + i as f64).sin() } else { 0.0 };
                let at_ground = low + normal * (POD_R as f64 + HOVER + bob);
                let clear = body.radius * CLEAR_RADII;
                let ship_rel = home - ap;
                let at = |k: f64, u: &Unit| match u.phase {
                    Phase::Outbound => route(u.from, at_ground, clear, k, false),
                    Phase::Returning => route(ship_rel, u.from, clear, k, true),
                    _ => at_ground,
                };
                let ahead = at((k + 0.01).min(1.0), u) - at((k - 0.01).max(0.0), u);
                let vertical = match u.phase {
                    Phase::Outbound => k > 1.0 - VERTICAL,
                    Phase::Returning => k < VERTICAL,
                    Phase::Working => true,
                    Phase::Stowed => false,
                };
                // over its spot (and coming down to it, going up from it):
                // facing the rock, its arms reaching down to it, its top
                // toward a steady line across the ground; on its way
                // round: facing the way it goes
                let face = if vertical {
                    upright = Some(normal.cross(DVec3::Z).try_normalize().unwrap_or_else(|| normal.any_orthonormal_vector()));
                    -normal
                } else {
                    ahead.normalize_or(-normal)
                };
                match u.phase {
                    Phase::Outbound if k >= 1.0 => {
                        u.phase = Phase::Working;
                        u.t0 = t;
                        u.t1 = t + MINE_SECS;
                        msg.show(format!("Drone {} over {}: mining.", i + 1, body.name));
                    }
                    Phase::Working if k >= 1.0 => {
                        let left = deposits.left(model.index, b, body.radius);
                        if let (Some(g), true) = (body.ore, left > 0) {
                            deposits.take(model.index, b, LOAD_T.min(left));
                            u.carrying = Some(g);
                        }
                        u.phase = Phase::Returning;
                        u.from = at_ground;
                        u.t0 = t;
                        u.t1 = t + flight_secs(route_len(ship_rel, at_ground, clear));
                    }
                    _ => {}
                }
                (ap + at(k, u), face)
            }
            Job::Salvage(id) => {
                let c = ship.crates.iter().find(|c| c.id == id).map(|c| (c.pos, c.vel, c.good));
                match u.phase {
                    Phase::Outbound => {
                        let Some((cp, _, _)) = c else {
                            // gone: back
                            u.grab = (u.pos, u.vel, t);
                            u.phase = Phase::Returning;
                            u.t0 = t;
                            u.t1 = t + flight_secs((u.pos - home).length());
                            continue;
                        };
                        // from its slot (the ship carrying it along) out to
                        // the container, drifting
                        let p = home.lerp(cp, smooth(k));
                        if k >= 1.0 {
                            u.phase = Phase::Working;
                            u.t0 = t;
                            u.t1 = t + GRAB_SECS;
                            // it has hold: the container stops tumbling
                            for (_, cr, mut d) in crates.iter_mut() {
                                if cr.id == id {
                                    crate::weapons::hold_still(&mut d);
                                }
                            }
                        }
                        (p, (cp - p).normalize_or(DVec3::NEG_Z))
                    }
                    Phase::Working => {
                        let Some((cp, cv, good)) = c else {
                            u.phase = Phase::Returning;
                            u.grab = (u.pos, u.vel, t);
                            u.t0 = t;
                            u.t1 = t + flight_secs((u.pos - home).length());
                            continue;
                        };
                        if k >= 1.0 {
                            // got it: the container goes with the drone
                            for (e, cr, _) in crates.iter() {
                                if cr.id == id {
                                    commands.entity(e).despawn();
                                }
                            }
                            ship.crates.retain(|c| c.id != id);
                            if ship.target_ship == Some(id) {
                                ship.target_ship = None;
                            }
                            u.carrying = Some(good);
                            u.grab = (cp, cv, t);
                            u.phase = Phase::Returning;
                            u.t0 = t;
                            u.t1 = t + flight_secs((cp - home).length());
                            msg.show(format!("Drone {} has the container ({}): bringing it in.", i + 1, market::GOODS[good].to_lowercase()));
                        }
                        (cp + (u.pos - cp).normalize_or(DVec3::Z) * 2.2, (cp - u.pos).normalize_or(DVec3::NEG_Z))
                    }
                    _ => {
                        let (gp, gv, gt) = u.grab;
                        let from = gp + gv * (t - gt);
                        let p = from.lerp(home, smooth(k));
                        (p, (home - from).normalize_or(DVec3::NEG_Z))
                    }
                }
            }
            Job::Mine(_) => {
                u.phase = Phase::Stowed;
                continue;
            }
        };
        // back aboard
        if u.phase == Phase::Returning && k >= 1.0 {
            u.phase = Phase::Stowed;
            if let Some(g) = u.carrying.take() {
                let n = LOAD_T.min(ship.capacity().saturating_sub(ship.cargo_used()));
                ship.cargo[g] += n;
                msg.show(if n > 0 {
                    format!("Drone {} aboard with {n} t of {}.", i + 1, market::GOODS[g].to_lowercase())
                } else {
                    format!("Drone {} aboard: the hold is full, its load dumped.", i + 1)
                });
            }
            continue;
        }
        let dt = t - u.last_t;
        if dt > 0.0 {
            u.vel = (pos - u.pos) / dt;
        }
        u.last_t = t;
        u.pos = pos;
        u.rot = match upright {
            Some(up) => {
                let z = -face.normalize_or(DVec3::NEG_Z).as_vec3();
                let x = up.as_vec3().cross(z).normalize_or(Vec3::X);
                Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z))
            }
            None => Quat::from_rotation_arc(Vec3::NEG_Z, face.normalize_or(DVec3::NEG_Z).as_vec3()),
        };
        // the view's frame: over the rock, up away from it (the pod's
        // back), its -Z the side the arms are on (the pod's -Y)
        u.view = match upright {
            Some(_) => {
                let y = u.rot * Vec3::Z;
                let z = u.rot * Vec3::Y;
                Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z))
            }
            None => u.rot,
        };
        // the thruster at its back speeds it up the first third of a leg,
        // the jets at its face slow it down the last third
        let flying = matches!(u.phase, Phase::Outbound | Phase::Returning);
        (u.main, u.push) = if !flying {
            (0.0, Vec3::ZERO)
        } else if k < 0.35 {
            (1.0 - (k / 0.35) as f32 * 0.5, Vec3::ZERO)
        } else if k > 0.65 {
            (0.0, Vec3::Z)
        } else {
            (0.0, Vec3::ZERO)
        };
    }
    // what the targeting computer sees of them
    ship.drones_out = drones
        .units
        .iter()
        .enumerate()
        .filter(|(_, u)| u.out())
        .map(|(i, u)| (crate::player::drone_id(i), u.pos, u.vel, u.view))
        .collect();
}

/// Put the models where the drones are: in their slots (seen from
/// outside), or out at work; and label those out on screen.
#[allow(clippy::type_complexity)]
pub fn place(
    ship: Res<Ship>,
    drones: Res<Drones>,
    mut models: Query<(&DroneModel, &mut Transform, &mut Visibility, &mut Propagate<RenderLayers>)>,
    camera: Single<(&Camera, &GlobalTransform), With<ShipCamera>>,
    mut labels: Query<(&DroneLabel, &mut Node, &mut Text, &mut TextColor)>,
) {
    let (cam, cam_gt) = *camera;
    for (m, mut tr, mut vis, mut layers) in models.iter_mut() {
        let Some(u) = drones.units.get(m.0) else { continue };
        // aboard, it is part of the ship (seen from outside only); out,
        // part of the scene
        let want = RenderLayers::layer(if u.out() { 0 } else { crate::camera::OWN_SHIP_LAYER });
        if layers.0 != want {
            layers.0 = want;
        }
        *vis = Visibility::Inherited;
        if u.out() {
            tr.translation = (u.pos - ship.pos).as_vec3();
            tr.rotation = u.rot;
        } else {
            let (at, r) = mount(ship.class, m.0);
            let q = ship.rot.as_quat();
            tr.translation = q * at;
            tr.rotation = q * r;
        }
    }
    for (l, mut node, mut text, mut colour) in labels.iter_mut() {
        node.display = Display::None;
        let Some(u) = drones.units.get(l.0).filter(|u| u.out()) else { continue };
        let id = crate::player::drone_id(l.0);
        colour.0 = if ship.target_ship == Some(id) { Color::srgb(1.0, 0.8, 0.4) } else { Color::srgba(0.55, 1.0, 0.65, 0.75) };
        let rel = (u.pos - ship.pos).as_vec3();
        if (rel - cam_gt.translation()).dot(cam_gt.forward().as_vec3()) > 0.0 {
            if let Ok(v) = cam.world_to_viewport(cam_gt, rel) {
                node.display = Display::Flex;
                node.left = Val::Px(v.x + 8.0);
                node.top = Val::Px(v.y + 6.0);
                text.0 = format!("drone {}  {}", l.0 + 1, crate::hud::fmt_dist(rel.length() as f64));
            }
        }
    }
}

/// The Drone control window: shown with drones fitted; each drone's line,
/// and its active / inactive button.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn status(
    ship: Res<Ship>,
    drones: Res<Drones>,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    deposits: Res<Deposits>,
    mut text: Single<&mut Text, (With<MiningText>, Without<DroneText>)>,
    mut windows: Query<&mut crate::hud_window::HudWindow>,
    mut rows: Query<(&DroneRow, &mut Node)>,
    mut words: Query<(&DroneText, &mut Text), Without<MiningText>>,
    mut toggles: Query<(&DroneToggle, &mut BackgroundColor, &Children)>,
    mut labels: Query<&mut Text, (Without<MiningText>, Without<DroneText>)>,
) {
    let n = drones.units.len();
    for mut w in windows.iter_mut() {
        if w.id == crate::hud_window::Win::Mining && w.available != (n > 0) {
            w.available = n > 0;
        }
    }
    let t = clock.t;
    for (r, mut node) in rows.iter_mut() {
        let want = if r.0 < n { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    }
    for (w, mut tx) in words.iter_mut() {
        let Some(u) = drones.units.get(w.0) else { continue };
        let s = format!("{}: {}", w.0 + 1, u.doing(&model, t));
        if tx.0 != s {
            tx.0 = s;
        }
    }
    for (b, mut bg, children) in toggles.iter_mut() {
        let Some(u) = drones.units.get(b.0) else { continue };
        let colour = if u.active { Color::srgba(0.12, 0.34, 0.2, 1.0) } else { Color::srgba(0.05, 0.16, 0.1, 1.0) };
        if bg.0 != colour {
            bg.0 = colour;
        }
        let label = if u.active { "Active" } else { "Inactive" };
        if let Some(mut l) = children.first().and_then(|&c| labels.get_mut(c).ok()) {
            if l.0 != label {
                l.0 = label.into();
            }
        }
    }
    // what an active drone would do now
    let s = match asteroid(&ship, &model, &deposits, t) {
        Ok(i) => {
            let b = &model.bodies[i];
            format!("{}: {} t of {} left", b.name, deposits.left(model.index, i, b.radius), market::GOODS[b.ore.unwrap()].to_lowercase())
        }
        Err(why) => why,
    };
    let s = if ship.target_ship.is_some_and(crate::weapons::is_crate) { "a container targeted: an active drone will fetch it".to_string() } else { s };
    if text.0 != s {
        text.0 = s;
    }
}

/// The Drone control window's contents: what there is to work, and a
/// line for each drone: its picture, what it is doing, and its button.
pub fn window_body(b: &mut ChildSpawnerCommands, pod: Handle<Image>) {
    let text = |size: f32, c: Color| (TextFont::from_font_size(size), TextColor(c));
    b.spawn((Text::new(""), text(13.0, Color::srgb(1.0, 0.8, 0.4)), MiningText));
    for i in 0..MAX_DRONES {
        b.spawn((Node { column_gap: Val::Px(6.0), align_items: AlignItems::Center, ..default() }, DroneRow(i))).with_children(|r| {
            // (click it, while it is out at work: it is targeted)
            r.spawn((ImageNode::new(pod.clone()), Node { width: Val::Px(crate::wire::POD.0 as f32), height: Val::Px(crate::wire::POD.1 as f32), flex_shrink: 0.0, ..default() }))
                .observe(move |ev: On<bevy::picking::events::PointerClick>, drones: Res<Drones>, mut ship: ResMut<Ship>, fleet: Res<crate::npc::Fleet>, mut msg: ResMut<Message>| {
                    if ev.button != bevy::picking::pointer::PointerButton::Primary {
                        return;
                    }
                    match drones.units.get(i) {
                        Some(u) if u.active && u.out() => crate::player::select_ship(&mut ship, &fleet, crate::player::drone_id(i), &mut msg),
                        Some(_) => msg.show(format!("Drone {} is aboard.", i + 1)),
                        None => {}
                    }
                });
            r.spawn((Text::new(""), text(13.0, Color::srgb(0.55, 1.0, 0.65)), Node { flex_grow: 1.0, ..default() }, DroneText(i)));
            r.spawn((
                Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)), border: UiRect::all(Val::Px(1.0)), flex_shrink: 0.0, ..default() },
                BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.6)),
                BackgroundColor(Color::srgba(0.05, 0.16, 0.1, 1.0)),
                DroneToggle(i),
            ))
            .with_children(|b| {
                b.spawn((Text::new("Inactive"), text(13.0, Color::srgb(0.55, 1.0, 0.65)), bevy::picking::Pickable::IGNORE));
            })
            .observe(move |ev: On<bevy::picking::events::PointerClick>, mut drones: ResMut<Drones>, model: Res<SystemModel>, ship: Res<Ship>, clock: Res<SimClock>, mut msg: ResMut<Message>| {
                if ev.button == bevy::picking::pointer::PointerButton::Primary {
                    let active = drones.units.get(i).is_some_and(|u| !u.active);
                    set_active(&mut drones, i, active, &model, &ship, clock.t, &mut msg);
                }
            });
        });
    }
}

/// The drone's main thruster's flame, and an attitude jet's puff (which
/// way its exhaust goes, in the pod's frame); which drone.
#[derive(Component)]
pub struct DronePlume(usize);
#[derive(Component)]
pub struct DronePuff(usize, Vec3);

/// Show the drones' thrusters firing: the one at the back speeding up,
/// the jets at the face slowing down.
#[allow(clippy::type_complexity)]
pub fn flames(
    time: Res<Time>,
    drones: Res<Drones>,
    models: Query<&DroneModel>,
    mut plume: Query<(&DronePlume, &mut Transform, &mut Visibility), Without<DronePuff>>,
    mut puffs: Query<(&DronePuff, &mut Transform, &mut Visibility), Without<DronePlume>>,
) {
    let _ = models;
    let flicker = 1.0 + 0.1 * (time.elapsed_secs() * 53.0).sin() * (time.elapsed_secs() * 29.0).cos();
    for (p, mut tr, mut vis) in plume.iter_mut() {
        let u = drones.units.get(p.0);
        let on = u.is_some_and(|u| u.out() && u.main > 0.0);
        *vis = if on { Visibility::Inherited } else { Visibility::Hidden };
        tr.scale = Vec3::splat(0.12 * (0.6 + 0.4 * u.map_or(0.0, |u| u.main)) * flicker);
    }
    for (p, mut tr, mut vis) in puffs.iter_mut() {
        let u = drones.units.get(p.0);
        let s = u.map_or(0.0, |u| (-p.1).dot(u.push).max(0.0));
        let on = u.is_some_and(|u| u.out()) && s > 0.3;
        *vis = if on { Visibility::Inherited } else { Visibility::Hidden };
        tr.scale = Vec3::splat(0.04 * s.sqrt() * flicker);
    }
}

/// A drone pod under `root`: its middle at the origin, its face -Z. With
/// `flames`, its thrusters' flames (hidden until they fire; the drone's
/// own, not a picture of one).
pub fn build_pod(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, flames: bool) {
    let mat = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], metallic: f32, rough: f32| {
        materials.add(StandardMaterial { base_color: Color::srgb(rgb[0], rgb[1], rgb[2]), metallic, perceptual_roughness: rough, ..default() })
    };
    let glow = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], k: f32| {
        materials.add(StandardMaterial { base_color: Color::srgb(rgb[0], rgb[1], rgb[2]), emissive: LinearRgba::rgb(rgb[0] * k, rgb[1] * k, rgb[2] * k), ..default() })
    };
    // its livery: matte white paint, the back and the hatches a shade
    // greyer; the seams between its panels, bare aluminium, black
    // anodised joints, glass
    let paint = mat(materials, [0.9, 0.9, 0.88], 0.0, 0.75);
    let seam = mat(materials, [0.18, 0.18, 0.19], 0.2, 0.7);
    let shade = materials.add(StandardMaterial {
        base_color: Color::srgb(0.8, 0.8, 0.79),
        metallic: 0.0,
        perceptual_roughness: 0.7,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let alu = mat(materials, [0.66, 0.67, 0.69], 0.85, 0.35);
    // (the dish is a single surface: seen from both sides)
    let dish_m = materials.add(StandardMaterial { base_color: Color::srgb(0.8, 0.81, 0.83), metallic: 0.6, perceptual_roughness: 0.45, double_sided: true, cull_mode: None, ..default() });
    let black = mat(materials, [0.05, 0.05, 0.055], 0.4, 0.5);
    let face = mat(materials, [0.2, 0.21, 0.22], 0.3, 0.6);
    let glass = mat(materials, [0.02, 0.03, 0.06], 0.9, 0.05);
    let rail = mat(materials, [0.7, 0.71, 0.73], 0.85, 0.35);
    let hazard = mat(materials, [0.9, 0.42, 0.08], 0.1, 0.6);
    let lamp = glow(materials, [1.0, 0.92, 0.75], 6.0);
    let red = glow(materials, [1.0, 0.1, 0.08], 4.0);
    let green = glow(materials, [0.1, 1.0, 0.2], 4.0);
    let mut add_to = |commands: &mut Commands, parent: Entity, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(parent).add_child(e);
    };
    let strut = |a: Vec3, b: Vec3, rad: f32| {
        let d = b - a;
        (Mesh::from(Cylinder::new(rad, d.length())), Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize())))
    };
    let beam = |a: Vec3, b: Vec3, w: f32| {
        let d = b - a;
        (Mesh::from(Cuboid::new(w, w, d.length())), Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Z, d.normalize())))
    };
    let across = Quat::from_rotation_z(FRAC_PI_2);
    let r = POD_R;

    // ---- the hull: a ball, matte white, its front cut flat for the
    // face, its panels' seams round it; the back a shade greyer
    let fz = -r * 0.8;
    let fr = (r * r - fz * fz).sqrt();
    let mut hull: Vec<(f32, f32)> = vec![(0.0, fz), (fr, fz)];
    for k in 1..=28 {
        // (angle from the nose: the face's edge at acos 0.8, the tail at pi)
        let a0 = (-fz / r).acos();
        let a = a0 + (std::f32::consts::PI - a0) * k as f32 / 28.0;
        hull.push((r * a.sin(), -r * a.cos()));
    }
    add_to(commands, root, crate::ship_model::lathe(&hull, 40), &paint, Transform::default());
    for z in [-0.42f32 * r, 0.0] {
        let sr = (r * r - z * z).sqrt();
        add_to(commands, root, Mesh::from(Torus::new(sr - 0.004, sr + 0.006)), &seam, Transform::from_xyz(0.0, 0.0, z).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    }
    let cap: Vec<(f32, f32)> = (0..=12)
        .map(|k| {
            let z = r * (0.3 + 0.7 * k as f32 / 12.0);
            ((r * r - z * z).max(0.0).sqrt() * 1.012, z * 1.012)
        })
        .collect();
    add_to(commands, root, crate::ship_model::lathe(&cap, 32), &shade, Transform::default());
    // ...a seam where the colours meet
    let er = (r * r - (r * 0.3) * (r * 0.3)).sqrt();
    add_to(commands, root, Mesh::from(Torus::new(er - 0.004, er + 0.012)), &seam, Transform::from_xyz(0.0, 0.0, r * 0.3).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    // access hatches, top and bottom
    for y in [1.0f32, -1.0] {
        let n = Vec3::new(0.0, y * 0.94, -0.34).normalize();
        add_to(commands, root, Mesh::from(Cuboid::new(0.2, 0.012, 0.16)), &shade, Transform::from_translation(n * (r + 0.003)).with_rotation(Quat::from_rotation_arc(Vec3::Y, n)));
        add_to(commands, root, Mesh::from(Cuboid::new(0.21, 0.008, 0.17)), &seam, Transform::from_translation(n * (r - 0.001)).with_rotation(Quat::from_rotation_arc(Vec3::Y, n)));
    }

    // ---- the face: a flat bezel, a dark plate, and in it the sensor head
    // (no window: it flies itself): two cameras, a laser rangefinder
    add_to(commands, root, Mesh::from(Torus::new(fr - 0.025, fr + 0.01)), &alu, Transform::from_xyz(0.0, 0.0, fz).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    add_to(commands, root, Mesh::from(Cylinder::new(fr - 0.035, 0.012)), &face, Transform::from_xyz(0.0, 0.0, fz - 0.006).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    // the sensor bar across its upper half: a stereo pair of cameras close
    // together, the rangefinder's window beside them
    let bar_y = 0.07;
    add_to(commands, root, Mesh::from(Cuboid::new(0.36, 0.085, 0.045)), &black, Transform::from_xyz(0.0, bar_y, fz - 0.03));
    for x in [-0.12f32, -0.035] {
        add_to(commands, root, Mesh::from(Cylinder::new(0.03, 0.03)), &alu, Transform::from_xyz(x, bar_y, fz - 0.065).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
        add_to(commands, root, Mesh::from(Cylinder::new(0.022, 0.006)), &glass, Transform::from_xyz(x, bar_y, fz - 0.081).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    }
    add_to(commands, root, Mesh::from(Cuboid::new(0.1, 0.045, 0.006)), &glass, Transform::from_xyz(0.095, bar_y, fz - 0.055));
    // its status light, and under the bar a grapple fixture (a square
    // plate and its pin), for the ship's arm to take it by
    add_to(commands, root, Sphere::new(0.008).mesh().uv(6, 4), &green, Transform::from_xyz(0.16, bar_y + 0.065, fz - 0.012));
    add_to(commands, root, Mesh::from(Cuboid::new(0.11, 0.11, 0.015)), &alu, Transform::from_xyz(0.0, -0.11, fz - 0.012));
    add_to(commands, root, Mesh::from(Cylinder::new(0.012, 0.05)), &black, Transform::from_xyz(0.0, -0.11, fz - 0.04).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    for (dx, dy) in [(-0.045f32, 0.0f32), (0.045, 0.0), (0.0, -0.045), (0.0, 0.045)] {
        add_to(commands, root, Mesh::from(Cuboid::new(0.012 + dy.abs() * 0.5, 0.012 + dx.abs() * 0.5, 0.008)), &black, Transform::from_xyz(dx, -0.11 + dy, fz - 0.022));
    }
    // floodlights over the face, boxed, looking ahead and down
    for x in [-0.2f32, 0.2] {
        let at = Vec3::new(x, r * 0.62, -r * 0.62);
        let tilt = Quat::from_rotation_x(-0.35);
        add_to(commands, root, Mesh::from(Cuboid::new(0.13, 0.055, 0.07)), &black, Transform::from_translation(at).with_rotation(tilt));
        add_to(commands, root, Mesh::from(Cuboid::new(0.11, 0.04, 0.005)), &lamp, Transform::from_translation(at + tilt * Vec3::new(0.0, 0.0, -0.036)).with_rotation(tilt));
    }

    // ---- on top: handrails, an antenna mast with its dish, a whip aerial
    for x in [-0.14f32, 0.14] {
        let (a, b) = (Vec3::new(x, r * 0.92, -0.12), Vec3::new(x, r * 0.92, 0.12));
        let (m, tr) = strut(a + Vec3::Y * 0.05, b + Vec3::Y * 0.05, 0.008);
        add_to(commands, root, m, &rail, tr);
        for p in [a, b] {
            let (m, tr) = strut(p - Vec3::Y * 0.02, p + Vec3::Y * 0.05, 0.007);
            add_to(commands, root, m, &rail, tr);
        }
    }
    let mast = Vec3::new(0.0, r * 0.82, r * 0.5);
    let (m, tr) = strut(mast, mast + Vec3::new(0.0, 0.16, 0.05), 0.012);
    add_to(commands, root, m, &alu, tr);
    let dish = crate::ship_model::lathe(&[(0.0, 0.0), (0.05, 0.012), (0.09, 0.04), (0.1, 0.055)], 20);
    let dish_at = mast + Vec3::new(0.0, 0.17, 0.06);
    add_to(commands, root, dish, &dish_m, Transform::from_translation(dish_at).with_rotation(Quat::from_rotation_arc(Vec3::Z, Vec3::new(0.0, 0.6, -0.8).normalize())));
    let (m, tr) = strut(Vec3::new(-0.16, r * 0.85, 0.2), Vec3::new(-0.2, r + 0.32, 0.32), 0.004);
    add_to(commands, root, m, &black, tr);
    // navigation lights: red to port, green to starboard
    add_to(commands, root, Sphere::new(0.018).mesh().uv(8, 6), &red, Transform::from_xyz(-r - 0.005, 0.0, -0.1));
    add_to(commands, root, Sphere::new(0.018).mesh().uv(8, 6), &green, Transform::from_xyz(r + 0.005, 0.0, -0.1));

    // ---- the arms: under the face, each an actuator at the shoulder, an
    // aluminium boom to the elbow's actuator, a forearm to the wrist's;
    // the left ends in a three-fingered gripper, the right in a core
    // drill (it turns while the drone works). The shoulder and elbow turn
    // (DroneArm), working the rock.
    for (side, x) in [(0usize, -0.22f32), (1, 0.22)] {
        let shoulder = Vec3::new(x, -r * 0.5, -r * 0.7);
        add_to(commands, root, Mesh::from(Cylinder::new(0.06, 0.12)), &black, Transform::from_translation(shoulder).with_rotation(across));
        add_to(commands, root, Mesh::from(Cuboid::new(0.14, 0.1, 0.12)), &alu, Transform::from_translation(shoulder + Vec3::new(0.0, 0.04, 0.06)));
        let upper = commands.spawn((Transform::from_translation(shoulder), Visibility::Inherited, DroneArm(side, false))).id();
        commands.entity(root).add_child(upper);
        let elbow = Vec3::new(0.0, -0.1, -0.3);
        let (m, tr) = beam(Vec3::ZERO, elbow, 0.05);
        add_to(commands, upper, m, &alu, tr);
        // its cable run
        let (m, tr) = strut(Vec3::new(0.035, 0.0, -0.03), elbow + Vec3::new(0.035, 0.0, 0.03), 0.008);
        add_to(commands, upper, m, &black, tr);
        add_to(commands, upper, Mesh::from(Cylinder::new(0.042, 0.1)), &black, Transform::from_translation(elbow).with_rotation(across));
        let fore = commands.spawn((Transform::from_translation(elbow), Visibility::Inherited, DroneArm(side, true))).id();
        commands.entity(upper).add_child(fore);
        let wrist = Vec3::new(0.0, 0.01, -0.26);
        let (m, tr) = beam(Vec3::ZERO, wrist, 0.04);
        add_to(commands, fore, m, &alu, tr);
        add_to(commands, fore, Mesh::from(Cylinder::new(0.035, 0.05)), &black, Transform::from_translation(wrist).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
        let hand = wrist + Vec3::new(0.0, 0.0, -0.035);
        if side == 0 {
            // the gripper: a palm and three two-jointed fingers
            add_to(commands, fore, Mesh::from(Cylinder::new(0.045, 0.025)), &alu, Transform::from_translation(hand).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
            for k in 0..3 {
                let a = k as f32 * std::f32::consts::TAU / 3.0 + 0.5;
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                let base = hand + out * 0.035 - Vec3::Z * 0.01;
                let knuckle = base + out * 0.025 - Vec3::Z * 0.05;
                let tip = knuckle - out * 0.03 - Vec3::Z * 0.04;
                let (m, tr) = strut(base, knuckle, 0.008);
                add_to(commands, fore, m, &black, tr);
                add_to(commands, fore, Sphere::new(0.011).mesh().uv(8, 6), &alu, Transform::from_translation(knuckle));
                let (m, tr) = strut(knuckle, tip, 0.007);
                add_to(commands, fore, m, &black, tr);
            }
        } else {
            // the drill: its motor, hazard-banded, and the bit, fluted,
            // turning about its length
            add_to(commands, fore, Mesh::from(Cylinder::new(0.04, 0.08)), &black, Transform::from_translation(hand - Vec3::Z * 0.02).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
            add_to(commands, fore, Mesh::from(Cylinder::new(0.042, 0.015)), &hazard, Transform::from_translation(hand - Vec3::Z * 0.035).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
            let bit = commands.spawn((Transform::from_translation(hand - Vec3::Z * 0.06), Visibility::Inherited, DroneDrill)).id();
            commands.entity(fore).add_child(bit);
            add_to(commands, bit, Mesh::from(Cylinder::new(0.016, 0.14)), &alu, Transform::from_xyz(0.0, 0.0, -0.07).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
            for k in 0..6 {
                let z = -0.02 - k as f32 * 0.02;
                add_to(commands, bit, Mesh::from(Cuboid::new(0.04, 0.006, 0.006)), &seam, Transform::from_xyz(0.0, 0.0, z).with_rotation(Quat::from_rotation_z(k as f32 * 0.6)));
            }
            add_to(commands, bit, Mesh::from(Cone::new(0.016, 0.035)), &alu, Transform::from_xyz(0.0, 0.0, -0.157).with_rotation(Quat::from_rotation_x(-FRAC_PI_2)));
        }
    }

    // ---- the main engine at the back: a mount ring and a bell
    add_to(commands, root, Mesh::from(Cylinder::new(0.12, 0.05)), &black, Transform::from_xyz(0.0, 0.0, r * 0.97).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    let bell = crate::ship_model::lathe(&[(0.035, 0.0), (0.045, 0.03), (0.075, 0.11), (0.1, 0.16)], 20);
    add_to(commands, root, bell, &alu, Transform::from_xyz(0.0, 0.0, r * 0.97 + 0.02));

    // ---- four thruster quads round its middle, each a block with four
    // nozzles, pointing two ways along the hull and two round it
    let mut jets: Vec<(Vec3, Vec3)> = Vec::new();
    for (out, round) in [(Vec3::X, Vec3::Y), (Vec3::NEG_X, Vec3::Y), (Vec3::Y, Vec3::X), (Vec3::NEG_Y, Vec3::X)] {
        let at = out * (r + 0.03) + Vec3::Z * 0.02;
        add_to(commands, root, Mesh::from(Cuboid::new(0.08, 0.08, 0.08)), &black, Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)));
        for d in [round, -round, Vec3::Z, Vec3::NEG_Z] {
            let n = crate::ship_model::lathe(&[(0.008, 0.0), (0.016, 0.035)], 10);
            let p = at + out * 0.01 + d * 0.04;
            add_to(commands, root, n, &alu, Transform::from_translation(p).with_rotation(Quat::from_rotation_arc(Vec3::Z, d)));
            jets.push((p, d));
        }
    }
    if !flames {
        return;
    }
    let flame_mesh = meshes.add(crate::ship_model::flame(true));
    let flame_mat = crate::ship_model::flame_material(materials);
    // which drone it is: the root's
    let e = commands
        .spawn((Mesh3d(flame_mesh.clone()), MeshMaterial3d(flame_mat.clone()), Transform::from_xyz(0.0, 0.0, r * 0.97 + 0.19), Visibility::Hidden, NotShadowCaster, PendingFlame(None)))
        .id();
    commands.entity(root).add_child(e);
    for (at, d) in jets {
        let e = commands
            .spawn((
                Mesh3d(flame_mesh.clone()),
                MeshMaterial3d(flame_mat.clone()),
                Transform::from_translation(at + d * 0.035).with_rotation(Quat::from_rotation_arc(Vec3::Z, d)),
                Visibility::Hidden,
                NotShadowCaster,
                PendingFlame(Some(d)),
            ))
            .id();
        commands.entity(root).add_child(e);
    }
}

/// A drone's arm: which (0 left, 1 right), and its upper arm (at the
/// shoulder) or forearm (at the elbow).
#[derive(Component)]
pub struct DroneArm(usize, bool);

/// A drone's drill bit, turning while it works.
#[derive(Component)]
pub struct DroneDrill;

/// Work the drones' arms while they work: reaching down and back, the two
/// out of step.
#[allow(clippy::type_complexity)]
pub fn arms(
    time: Res<Time>,
    drones: Res<Drones>,
    mut parts: Query<(&DroneArm, &ChildOf, &mut Transform), Without<DroneDrill>>,
    owners: Query<&ChildOf, Without<DroneArm>>,
    models: Query<&DroneModel>,
    mut drills: Query<(&ChildOf, &mut Transform), (With<DroneDrill>, Without<DroneArm>)>,
    arm_of: Query<&ChildOf, With<DroneArm>>,
) {
    let now = time.elapsed_secs();
    // the drills: bit <- forearm <- upper arm <- pod
    for (parent, mut tr) in drills.iter_mut() {
        let pod = arm_of.get(parent.parent()).ok().and_then(|up| arm_of.get(up.parent()).ok()).map(|p| p.parent());
        let working = pod.and_then(|p| models.get(p).ok()).and_then(|m| drones.units.get(m.0)).is_some_and(|u| u.phase == Phase::Working);
        if working {
            tr.rotation = Quat::from_rotation_z(now * 25.0);
        }
    }
    for (arm, parent, mut tr) in parts.iter_mut() {
        // the pod: the upper arm's parent, or the forearm's grandparent
        let pod = if arm.1 { owners.get(parent.parent()).map(|p| p.parent()).ok() } else { Some(parent.parent()) };
        let working = pod.and_then(|p| models.get(p).ok()).and_then(|m| drones.units.get(m.0)).is_some_and(|u| u.phase == Phase::Working);
        let phase = now * 2.2 + arm.0 as f32 * 1.7;
        let angle = if !working {
            0.0
        } else if arm.1 {
            -0.5 + 0.45 * (phase * 1.3).cos()
        } else {
            0.25 + 0.4 * phase.sin()
        };
        tr.rotation = Quat::from_rotation_x(angle);
    }
}

/// A drone's flame, before it knows which drone it is (set from its
/// model's when it is built).
#[derive(Component)]
pub struct PendingFlame(Option<Vec3>);

/// Give new flames their drone.
pub fn tag_flames(mut commands: Commands, pending: Query<(Entity, &PendingFlame, &ChildOf)>, models: Query<&DroneModel>) {
    for (e, p, parent) in pending.iter() {
        let Ok(m) = models.get(parent.parent()) else { continue };
        let mut ec = commands.entity(e);
        ec.remove::<PendingFlame>();
        match p.0 {
            None => {
                ec.insert(DronePlume(m.0));
            }
            Some(d) => {
                ec.insert(DronePuff(m.0, d));
            }
        }
    }
}

/// The drone keeps this many radii from an asteroid's centre while it
/// flies round it (its lumps reach some 1.3), and comes down vertically
/// from there.
const CLEAR_RADII: f64 = 1.45;
/// the share of a flight spent coming down to the ground (or going up
/// from it), on the descent engine
const VERTICAL: f64 = 0.25;

/// `a` turned toward `b` by `k` (0..1) of the angle between them, round
/// the shorter way.
fn turn_toward(a: DVec3, b: DVec3, k: f64) -> DVec3 {
    let angle = a.angle_between(b);
    if angle < 1e-9 {
        return a;
    }
    let axis = a.cross(b).try_normalize().unwrap_or_else(|| a.any_orthonormal_vector());
    DQuat::from_axis_angle(axis, angle * k) * a
}

/// A flight between `far` (off the surface: the ship's side) and the
/// ground `low`, both relative to the asteroid's centre, `k` 0..1 of the
/// way from `far` (going down) or, `up`, from `low` (going up): round the
/// asteroid at `clear` from its centre, never through it, and vertically
/// between there and the ground.
fn route(far: DVec3, low: DVec3, clear: f64, k: f64, up: bool) -> DVec3 {
    let above = low.normalize_or(DVec3::Y) * clear.max(low.length());
    // the way round: from far (out at its own height) to above the spot
    let round = |u: f64| {
        let u = smooth(u);
        turn_toward(far.normalize_or(DVec3::Y), above.normalize_or(DVec3::Y), u) * (far.length() + (above.length() - far.length()) * u)
    };
    let drop = |u: f64| above.lerp(low, smooth(u));
    if up {
        // up from the ground, then round to the ship
        if k < VERTICAL { drop(1.0 - k / VERTICAL) } else { round(1.0 - (k - VERTICAL) / (1.0 - VERTICAL)) }
    } else if k < 1.0 - VERTICAL {
        round(k / (1.0 - VERTICAL))
    } else {
        drop((k - (1.0 - VERTICAL)) / VERTICAL)
    }
}

/// how long a route is, roughly, m
fn route_len(far: DVec3, low: DVec3, clear: f64) -> f64 {
    let r = clear.max(low.length());
    far.angle_between(low) * r + (far.length() - r).abs() + (r - low.length())
}


#[cfg(test)]
mod tests {
    use super::*;

    /// From anywhere round an asteroid to a spot on the far side and back,
    /// the drone stays outside it all the way down to the ground, which it
    /// meets on the surface as drawn.
    #[test]
    fn flies_round_never_through() {
        let seed = 0x1234_5678;
        let radius = 2000.0;
        let r_max = (0..2000)
            .map(|i| {
                let a = i as f32 * 2.399;
                let y = 1.0 - 2.0 * (i as f32 + 0.5) / 2000.0;
                let s = (1.0 - y * y).sqrt();
                crate::world::asteroid_surface(seed, Vec3::new(a.cos() * s, y, a.sin() * s)).length() as f64
            })
            .fold(0.0, f64::max);
        assert!(r_max < CLEAR_RADII, "lumps reach {r_max} radii");
        for (ship_dir, spot_dir) in [(DVec3::X, DVec3::NEG_X), (DVec3::Y, DVec3::new(-0.3, -1.0, 0.2)), (DVec3::Z, DVec3::Z)] {
            let ship = ship_dir * radius * 1.6;
            let (spot, normal) = crate::world::asteroid_ground(seed, spot_dir.as_vec3());
            assert!(normal.dot(spot.normalize()) > 0.2, "the ground faces out");
            let low = spot.as_dvec3() * radius;
            // the ground is straight out along the spot's direction, on the
            // lumpy shape (not the fallback, which isn't)
            assert!(low.normalize().dot(spot_dir.normalize()) > 0.9999);
            assert!((0.5..r_max + 1e-3).contains(&(low.length() / radius)));
            for up in [false, true] {
                for k in 0..=400 {
                    let k = k as f64 / 400.0;
                    let p = route(ship, low, radius * CLEAR_RADII, k, up);
                    let near_end = if up { k < VERTICAL } else { k > 1.0 - VERTICAL };
                    if !near_end {
                        assert!(p.length() >= radius * r_max, "inside the asteroid at k {k}: {} m", p.length());
                    } else {
                        // coming straight down to the spot, above the ground
                        let along = (p - low).dot(low.normalize());
                        assert!(along >= -1e-6, "below the ground at k {k}");
                    }
                }
                let end = route(ship, low, radius * CLEAR_RADII, if up { 0.0 } else { 1.0 }, up);
                assert!(end.distance(low) < 1e-6);
                let start = route(ship, low, radius * CLEAR_RADII, if up { 1.0 } else { 0.0 }, up);
                assert!(start.distance(ship) < 1e-6);
            }
        }
    }
}
