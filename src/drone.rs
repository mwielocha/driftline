//! The mining drone: an upgrade bought at a shipyard. It rides on the side
//! of the ship's crew capsule, a small lander in the manner of the lunar
//! landers of the 1960s (an original design): a gold-foil octagonal
//! descent stage on four splayed legs with footpads, an angular ascent
//! cabin with windows, a docking tunnel and an antenna.
//!
//! In orbit round an asteroid (the target), G (or the Mining window's
//! button) sends it down: it flies to the surface below the ship, lands,
//! mines for a couple of minutes and flies back with a tonne of what the
//! asteroid is made of (ice or iron ore). Each asteroid holds a deposit
//! by its size, which runs down as it is mined. All in game time,
//! so time acceleration speeds it up. While it is out the ship can neither
//! jump nor dock.

use crate::market;
use crate::player::{DRONE_ID, Message, ShipCamera, SimClock, Ship};
use crate::ships::{CLASSES, Design};
use crate::world::{BodyKind, BodyVisual, SystemModel};
use bevy::app::Propagate;
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

/// tonnes it brings back from a trip
const LOAD_T: u32 = 1;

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

/// the Mining window's launch button
#[derive(Component)]
pub struct LaunchButton;
/// game seconds on the surface
const MINE_SECS: f64 = 150.0;
/// a flight takes this long, plus a second for every this many metres,
/// within these bounds, s
const FLIGHT_BASE: f64 = 20.0;
const FLIGHT_SPEED: f64 = 400.0;
const FLIGHT_MAX: f64 = 300.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// aboard, on its mount
    Stowed,
    Outbound,
    Mining,
    Returning,
}

#[derive(Resource)]
pub struct Drone {
    pub phase: Phase,
    /// the asteroid it works (a body index)
    pub body: usize,
    /// where the leg under way starts, relative to the asteroid
    from: DVec3,
    /// its landing spot on the surface as drawn, and the ground's slope
    /// there (its normal), in the asteroid's own frame at radius 1
    spot: Vec3,
    normal: Vec3,
    /// what its engines are doing (for the flames): the descent engine,
    /// 0..1, and the way the attitude thrusters push, in its own frame
    pub main: f32,
    pub push: Vec3,
    /// the leg under way, game time
    t0: f64,
    t1: f64,
    /// where it is now relative to the ship (the floating origin), and its
    /// attitude
    pos: DVec3,
    rot: Quat,
    /// the game time its velocity was last worked out at
    last_t: f64,
}

impl Default for Drone {
    fn default() -> Self {
        Drone {
            phase: Phase::Stowed,
            body: 0,
            from: DVec3::ZERO,
            spot: Vec3::Y,
            normal: Vec3::Y,
            main: 0.0,
            push: Vec3::ZERO,
            t0: 0.0,
            t1: 0.0,
            pos: DVec3::ZERO,
            rot: Quat::IDENTITY,
            last_t: 0.0,
        }
    }
}

impl Drone {
    /// where its model is drawn, relative to the ship
    pub fn rel(&self) -> DVec3 {
        self.pos
    }

    /// its attitude (feet down, toward the ground)
    pub fn attitude(&self) -> Quat {
        self.rot
    }

    /// away from the ship
    pub fn out(&self) -> bool {
        self.phase != Phase::Stowed
    }

    /// what it is doing, for the target window
    pub fn doing(&self, model: &SystemModel, t: f64) -> String {
        let name = model.bodies.get(self.body).map_or("", |b| b.name.as_str());
        let left = fmt_secs((self.t1 - t).max(0.0));
        match self.phase {
            Phase::Stowed => "aboard".into(),
            Phase::Outbound => format!("flying down to {name}, lands in {left}"),
            Phase::Mining => format!("mining {name}, {left} to go"),
            Phase::Returning => format!("flying back, aboard in {left}"),
        }
    }
}

/// the drone's model
#[derive(Component)]
pub struct DroneModel;
/// its name and distance on screen, while it is out
#[derive(Component)]
pub struct DroneLabel;
/// the Mining window's text
#[derive(Component)]
pub struct MiningText;

fn flight_secs(dist: f64) -> f64 {
    (FLIGHT_BASE + dist / FLIGHT_SPEED).min(FLIGHT_MAX)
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

/// Where the drone sits on ship class `class`: on the middle of its crew
/// capsule's straight section (ships.rs, `drone_bay`), its feet against
/// the hull, its top outwards. The model's origin is at the soles of its
/// feet, its up +Y.
pub fn mount(class: usize) -> (Vec3, Quat) {
    let Design::Freighter(f) = &CLASSES[class].design;
    let bay = f.drone_bay();
    let out = Vec3::new(bay.angle.cos(), bay.angle.sin(), 0.0);
    (out * bay.radius + Vec3::Z * bay.z, Quat::from_rotation_z(bay.angle) * Quat::from_rotation_z(-FRAC_PI_2))
}

/// Can the drone go now? The asteroid it would mine, or why not.
pub fn can_launch(ship: &Ship, drone: &Drone, model: &SystemModel, deposits: &Deposits, t: f64) -> Result<usize, String> {
    if !ship.fit.has(crate::modules::Kind::Drone) {
        return Err("No mining drone fitted: a station shipyard sells them (Upgrades).".into());
    }
    if drone.out() {
        return Err("The drone is out.".into());
    }
    if ship.docked {
        return Err("Undock first.".into());
    }
    let target = ship.target.filter(|_| ship.target_ship.is_none());
    let Some(i) = target.filter(|&i| model.bodies[i].kind == BodyKind::Asteroid && model.bodies[i].ore.is_some()) else {
        return Err("Target an asteroid to mine.".into());
    };
    let b = &model.bodies[i];
    let (ap, av) = model.state(i, t);
    let d = (ship.pos - ap).length();
    let reach = b.radius * 2.2 + 5_000.0;
    // bound to it: slower than its escape speed (and a little)
    let v = (ship.vel - av).length();
    let bound = (2.0 * b.mu / d.max(1.0)).sqrt() + 15.0;
    if d > reach || v > bound {
        return Err(format!(
            "Get into orbit round {} first: within {} of it, under {:.0} m/s (the autopilot, P, gets you there).",
            b.name,
            crate::hud::fmt_dist(reach - b.radius),
            bound
        ));
    }
    if ship.cargo_used() >= ship.capacity() {
        return Err("Hold full: sell some cargo first.".into());
    }
    if deposits.left(model.index, i, b.radius) == 0 {
        return Err(format!("{} is mined out.", b.name));
    }
    Ok(i)
}

/// G: send the drone down to the targeted asteroid.
pub fn launch(
    keys: Res<ButtonInput<KeyCode>>,
    ship: Res<Ship>,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    mut drone: ResMut<Drone>,
    mut msg: ResMut<Message>,
    bodies: Query<(&BodyVisual, &Transform)>,
    deposits: Res<Deposits>,
) {
    if !keys.just_pressed(KeyCode::KeyG) {
        return;
    }
    let t = clock.t;
    match can_launch(&ship, &drone, &model, &deposits, t) {
        Err(why) => msg.show(why),
        Ok(i) => {
            let (ap, _) = model.state(i, t);
            let rel = ship.pos - ap;
            // land below the ship: its direction in the asteroid's frame
            let rot = bodies.iter().find(|(bv, _)| bv.0 == i).map_or(Quat::IDENTITY, |(_, tr)| tr.rotation);
            let b = &model.bodies[i];
            let (spot, normal) = crate::world::asteroid_ground(b.seed, rot.inverse() * rel.as_vec3());
            let low = (rot * spot * b.radius as f32).as_dvec3();
            let dist = route_len(rel, low, b.radius * CLEAR_RADII);
            *drone = Drone { phase: Phase::Outbound, body: i, from: rel, spot, normal, t0: t, t1: t + flight_secs(dist), ..default() };
            let what = market::GOODS[model.bodies[i].ore.unwrap()].to_lowercase();
            msg.show(format!("Drone away to {} ({what}).", model.bodies[i].name));
        }
    }
}

fn smooth(u: f64) -> f64 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// Fly the drone along its legs, mine, and bring the load aboard.
pub fn fly(
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    mut ship: ResMut<Ship>,
    mut drone: ResMut<Drone>,
    mut msg: ResMut<Message>,
    bodies: Query<(&BodyVisual, &Transform)>,
    mut deposits: ResMut<Deposits>,
) {
    if !drone.out() {
        ship.drone_out = None;
        return;
    }
    let t = clock.t;
    let i = drone.body;
    if i >= model.bodies.len() {
        drone.phase = Phase::Stowed;
        ship.drone_out = None;
        return;
    }
    let b = &model.bodies[i];
    let (ap, _) = model.state(i, t);
    // the landing spot as the asteroid turns
    let rot = bodies.iter().find(|(bv, _)| bv.0 == i).map_or(Quat::IDENTITY, |(_, tr)| tr.rotation);
    // the landing spot, and the ground's slope there, as the asteroid turns
    let low = (rot * drone.spot * b.radius as f32).as_dvec3();
    let ground = ap + low;
    let normal = (rot * drone.normal).as_dvec3();
    let clear = b.radius * CLEAR_RADII;
    let u = ((t - drone.t0) / (drone.t1 - drone.t0).max(1e-3)).clamp(0.0, 1.0);
    let ship_rel = ship.pos - ap;
    // where it is along its flight at `k` (relative to the asteroid)
    let at = |k: f64, drone: &Drone| match drone.phase {
        Phase::Outbound => route(drone.from, low, clear, k, false),
        Phase::Returning => route(ship_rel, drone.from, clear, k, true),
        _ => low,
    };
    let rel_now = at(u, &drone);
    // which way it is heading, to fire its thrusters by
    let ahead = at((u + 0.01).min(1.0), &drone) - at((u - 0.01).max(0.0), &drone);
    let vertical = match drone.phase {
        Phase::Outbound => u > 1.0 - VERTICAL,
        Phase::Returning => u < VERTICAL,
        _ => false,
    };
    let pos = match drone.phase {
        Phase::Stowed => return,
        Phase::Outbound => {
            if u >= 1.0 {
                drone.phase = Phase::Mining;
                drone.t0 = t;
                drone.t1 = t + MINE_SECS;
                msg.show(format!("Drone down on {}: anchored, mining.", b.name));
            }
            ap + rel_now
        }
        Phase::Mining => {
            if u >= 1.0 {
                drone.phase = Phase::Returning;
                drone.from = low;
                drone.t0 = t;
                drone.t1 = t + flight_secs(route_len(ship_rel, low, clear));
                msg.show(format!("Drone lifting off {}, loaded.", b.name));
            }
            ground
        }
        Phase::Returning => {
            if u >= 1.0 {
                drone.phase = Phase::Stowed;
                // targeted, the target goes back to the asteroid
                if ship.target_ship == Some(DRONE_ID) {
                    ship.target_ship = None;
                    ship.target = Some(i);
                }
                if let Some(g) = b.ore {
                    let n = LOAD_T.min(ship.capacity().saturating_sub(ship.cargo_used())).min(deposits.left(model.index, i, b.radius));
                    ship.cargo[g] += n;
                    deposits.take(model.index, i, n);
                    let left = deposits.left(model.index, i, b.radius);
                    msg.show(format!("Drone aboard with {n} t of {}; {} has {left} t left.", market::GOODS[g].to_lowercase(), b.name));
                }
            }
            // round to the ship, wherever it has got to
            ap + rel_now
        }
    };
    // where it is relative to the asteroid (both race round the star at
    // tens of km/s, so a position kept from one frame to the next must be
    // relative), and its velocity from where it was last frame
    let rel = pos - ap;
    let vel = match ship.drone_out {
        Some((_, last, v)) => {
            let dt = clock.t - drone.last_t;
            if dt > 0.0 { (rel - last) / dt } else { v }
        }
        None => DVec3::ZERO,
    };
    drone.last_t = clock.t;
    ship.drone_out = if drone.out() { Some((i, rel, vel)) } else { None };
    drone.pos = pos - ship.pos;
    // feet down: on the ground (and coming down to it, going up from it)
    // square to its slope, flying round with its feet to the asteroid
    let radial = (pos - ap).normalize_or(DVec3::Y);
    let up = if drone.phase == Phase::Mining || vertical { normal } else { radial };
    drone.rot = Quat::from_rotation_arc(Vec3::Y, up.as_vec3());
    // the descent engine holds it up going down and lifts it off, hardest
    // near the ground; the thrusters push it along round the asteroid,
    // speeding up the first half of the way and slowing down the second
    let near = |k: f64| (1.0 - k).max(0.25) as f32;
    (drone.main, drone.push) = match drone.phase {
        Phase::Outbound if vertical => (near((1.0 - u) / VERTICAL), Vec3::ZERO),
        Phase::Returning if vertical => (near(u / VERTICAL), Vec3::ZERO),
        Phase::Outbound | Phase::Returning => {
            let k = if drone.phase == Phase::Outbound { u / (1.0 - VERTICAL) } else { (u - VERTICAL) / (1.0 - VERTICAL) };
            let local = drone.rot.inverse() * ahead.as_vec3();
            let side = Vec3::new(local.x, 0.0, local.z);
            // speeding up, slowing down, coasting in the middle
            let sign = if k < 0.3 { 1.0 } else if k > 0.7 { -1.0 } else { 0.0 };
            if side.length() > 0.3 * local.length() {
                // round the asteroid: the thrusters
                (0.0, side.normalize() * sign)
            } else {
                // straight in or out: the descent engine, which pushes up
                (if local.y * sign > 0.0 { 0.6 } else { 0.0 }, Vec3::ZERO)
            }
        }
        _ => (0.0, Vec3::ZERO),
    };
}

/// Put the model where the drone is: on its mount (seen from outside),
/// or out on its way; and label it on screen while it is out.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn place(
    ship: Res<Ship>,
    drone: Res<Drone>,
    mut model: Single<(&mut Transform, &mut Visibility, &mut Propagate<RenderLayers>), With<DroneModel>>,
    camera: Single<(&Camera, &GlobalTransform), With<ShipCamera>>,
    mut label: Single<(&mut Node, &mut Text, &mut TextColor), With<DroneLabel>>,
) {
    let (ref mut tr, ref mut vis, ref mut layers) = *model;
    // aboard, it is part of the ship (seen from outside only); out, part of
    // the scene
    let want = RenderLayers::layer(if drone.out() { 0 } else { crate::camera::OWN_SHIP_LAYER });
    if layers.0 != want {
        layers.0 = want;
    }
    let (ref mut node, ref mut text, ref mut colour) = *label;
    colour.0 = if ship.target_ship == Some(DRONE_ID) { Color::srgb(1.0, 0.8, 0.4) } else { Color::srgba(0.55, 1.0, 0.65, 0.75) };
    node.display = Display::None;
    if !ship.fit.has(crate::modules::Kind::Drone) {
        **vis = Visibility::Hidden;
        return;
    }
    if !drone.out() {
        // on the ship, which is at the origin
        let (at, r) = mount(ship.class);
        let q = ship.rot.as_quat();
        tr.translation = q * at;
        tr.rotation = q * r;
        **vis = Visibility::Inherited;
        return;
    }
    tr.translation = drone.pos.as_vec3();
    tr.rotation = drone.rot;
    **vis = Visibility::Inherited;
    let (cam, cam_gt) = *camera;
    let rel = drone.pos.as_vec3();
    if (rel - cam_gt.translation()).dot(cam_gt.forward().as_vec3()) > 0.0 {
        if let Ok(v) = cam.world_to_viewport(cam_gt, rel) {
            node.display = Display::Flex;
            node.left = Val::Px(v.x + 8.0);
            node.top = Val::Px(v.y + 6.0);
            text.0 = format!("drone  {}", crate::hud::fmt_dist(drone.pos.length()));
        }
    }
}

/// The Mining window: shown only with a drone fitted; what the drone is
/// doing, or why it can't go; the launch button greyed out while the
/// drone is out, the hold is full or the asteroid is mined out.
#[allow(clippy::too_many_arguments)]
pub fn status(
    mut commands: Commands,
    ship: Res<Ship>,
    drone: Res<Drone>,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    deposits: Res<Deposits>,
    mut text: Single<&mut Text, With<MiningText>>,
    mut windows: Query<&mut crate::hud_window::HudWindow>,
    button: Single<(Entity, Has<crate::hud_window::Disabled>), With<LaunchButton>>,
) {
    for mut w in windows.iter_mut() {
        if w.id == crate::hud_window::Win::Mining && w.available != ship.fit.has(crate::modules::Kind::Drone) {
            w.available = ship.fit.has(crate::modules::Kind::Drone);
        }
    }
    let t = clock.t;
    let target = ship.target.filter(|&i| ship.target_ship.is_none() && model.bodies[i].ore.is_some());
    let mined_out = target.is_some_and(|i| deposits.left(model.index, i, model.bodies[i].radius) == 0);
    let off = drone.out() || ship.cargo_used() >= ship.capacity() || mined_out;
    let (b, was_off) = *button;
    if off && !was_off {
        commands.entity(b).insert(crate::hud_window::Disabled);
    } else if !off && was_off {
        commands.entity(b).remove::<crate::hud_window::Disabled>();
    }
    let left = (drone.t1 - t).max(0.0);
    let name = model.bodies.get(drone.body).map_or("", |b| b.name.as_str());
    let s = match drone.phase {
        Phase::Outbound => format!("Drone flying to {name}: lands in {}", fmt_secs(left)),
        Phase::Mining => format!("Drone mining {name}: {} to go", fmt_secs(left)),
        Phase::Returning => format!("Drone flying back: aboard in {}", fmt_secs(left)),
        Phase::Stowed => match can_launch(&ship, &drone, &model, &deposits, t) {
            Ok(i) => {
                let b = &model.bodies[i];
                let what = market::GOODS[b.ore.unwrap()].to_lowercase();
                let left = deposits.left(model.index, i, b.radius);
                format!("Drone aboard, ready: {LOAD_T} t a trip.\n{} is {what}: {left} t left.", b.name)
            }
            Err(why) => why,
        },
    };
    if text.0 != s {
        text.0 = s;
    }
}

fn fmt_secs(s: f64) -> String {
    let s = s.ceil() as i64;
    if s < 60 { format!("{s} s") } else { format!("{}:{:02}", s / 60, s % 60) }
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>) {
    let root = commands
        .spawn((
            Transform::default(),
            Visibility::Hidden,
            DroneModel,
            bevy::app::Propagate(RenderLayers::layer(crate::camera::OWN_SHIP_LAYER)),
        ))
        .id();
    build_lander(&mut commands, root, &mut meshes, &mut materials, true);
    commands.spawn((
        Text::new(""),
        TextFont::from_font_size(13.0),
        TextColor(Color::srgb(1.0, 0.8, 0.4)),
        Node { position_type: PositionType::Absolute, display: Display::None, ..default() },
        DroneLabel,
    ));
}

/// The lander, about 2 m tall and 2.6 m across its feet: origin at the
/// soles of its feet, up +Y, its front (hatch and windows) +Z.
/// The descent engine's flame, under its bell.
#[derive(Component)]
pub struct DronePlume;
/// An attitude thruster's puff: which way its exhaust goes (the drone's
/// frame).
#[derive(Component)]
pub struct DronePuff(Vec3);

/// Show the drone's engines firing: the descent engine going down to the
/// ground and lifting off, the thrusters pushing it round the asteroid.
pub fn flames(
    time: Res<Time>,
    drone: Res<Drone>,
    mut plume: Query<(&mut Transform, &mut Visibility), (With<DronePlume>, Without<DronePuff>)>,
    mut puffs: Query<(&DronePuff, &mut Transform, &mut Visibility), Without<DronePlume>>,
) {
    let flicker = 1.0 + 0.1 * (time.elapsed_secs() * 53.0).sin() * (time.elapsed_secs() * 29.0).cos();
    for (mut tr, mut vis) in plume.iter_mut() {
        let on = drone.out() && drone.main > 0.0;
        *vis = if on { Visibility::Inherited } else { Visibility::Hidden };
        tr.scale = Vec3::splat(0.26 * (0.6 + 0.4 * drone.main) * flicker);
    }
    for (p, mut tr, mut vis) in puffs.iter_mut() {
        let s = (-p.0).dot(drone.push).max(0.0);
        let on = drone.out() && s > 0.3;
        *vis = if on { Visibility::Inherited } else { Visibility::Hidden };
        tr.scale = Vec3::splat(0.05 * s.sqrt() * flicker);
    }
}

/// `flames`: with the engine's and thrusters' flames (hidden until they
/// fire), for the drone itself; not for pictures of it.
pub fn build_lander(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, flames: bool) {
    let (flame_mesh, flame_mat) = if flames {
        (Some(meshes.add(crate::ship_model::flame(true))), Some(crate::ship_model::flame_material(materials)))
    } else {
        (None, None)
    };
    let mat = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], metallic: f32, rough: f32| {
        materials.add(StandardMaterial { base_color: Color::srgb(rgb[0], rgb[1], rgb[2]), metallic, perceptual_roughness: rough, ..default() })
    };
    let gold = mat(materials, [0.86, 0.66, 0.28], 0.9, 0.35);
    let dark_gold = mat(materials, [0.45, 0.33, 0.14], 0.8, 0.5);
    let silver = mat(materials, [0.75, 0.76, 0.78], 0.8, 0.3);
    let grey = mat(materials, [0.62, 0.62, 0.6], 0.3, 0.6);
    let dark = mat(materials, [0.08, 0.08, 0.09], 0.2, 0.4);
    let glass = materials.add(StandardMaterial { base_color: Color::srgb(0.03, 0.04, 0.06), perceptual_roughness: 0.05, reflectance: 1.0, ..default() });
    let mut add = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(root).add_child(e);
    };
    let strut = |a: Vec3, b: Vec3, r: f32| {
        let d = b - a;
        (Mesh::from(Cylinder::new(r, d.length())), Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize())))
    };

    // the descent stage: an octagonal box in gold foil, darker on top and
    // underneath, with the descent engine's bell below
    let (stage_r, stage_lo, stage_hi) = (0.8, 0.52, 1.17);
    let oct = Cylinder::new(stage_r, stage_hi - stage_lo).mesh().resolution(8).build();
    add(commands, oct, &gold, Transform::from_xyz(0.0, (stage_lo + stage_hi) * 0.5, 0.0).with_rotation(Quat::from_rotation_y(TAU / 16.0)));
    for y in [stage_lo - 0.01, stage_hi + 0.01] {
        let lid = Cylinder::new(stage_r * 0.97, 0.02).mesh().resolution(8).build();
        add(commands, lid, &dark_gold, Transform::from_xyz(0.0, y, 0.0).with_rotation(Quat::from_rotation_y(TAU / 16.0)));
    }
    let bell = crate::ship_model::lathe(&[(0.13, 0.0), (0.2, 0.12), (0.28, 0.24)], 20);
    add(commands, bell, &dark, Transform::from_xyz(0.0, stage_lo, 0.0).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    if let (Some(m), Some(f)) = (&flame_mesh, &flame_mat) {
        // the flame burns along +Z: point it down out of the bell
        let e = commands
            .spawn((
                Mesh3d(m.clone()),
                MeshMaterial3d(f.clone()),
                Transform::from_xyz(0.0, stage_lo - 0.2, 0.0).with_rotation(Quat::from_rotation_arc(Vec3::Z, Vec3::NEG_Y)),
                Visibility::Hidden,
                NotShadowCaster,
                DronePlume,
            ))
            .id();
        commands.entity(root).add_child(e);
    }

    // four legs, front, back and sides: a main strut down and out to a
    // footpad, braced from below the stage
    for k in 0..4 {
        let a = k as f32 * FRAC_PI_2;
        let out = Vec3::new(a.sin(), 0.0, a.cos());
        let foot = out * 1.25 + Vec3::Y * 0.06;
        let (m, tr) = strut(out * 0.74 + Vec3::Y * 1.0, foot + Vec3::Y * 0.05, 0.035);
        add(commands, m, &silver, tr);
        let side = Vec3::new(out.z, 0.0, -out.x);
        for s in [-1.0, 1.0] {
            let (m, tr) = strut(out * 0.55 + side * s * 0.3 + Vec3::Y * stage_lo, out * 1.05 + Vec3::Y * 0.32, 0.022);
            add(commands, m, &silver, tr);
        }
        add(commands, Cylinder::new(0.17, 0.05).mesh().resolution(16).build(), &silver, Transform::from_translation(foot - Vec3::Y * 0.035));
    }

    // the ascent stage: an angular cabin, a tank bulging on one side, the
    // front face slanting back with two windows and the hatch below them
    let cabin_y = stage_hi + 0.38;
    add(commands, Mesh::from(Cuboid::new(1.0, 0.76, 0.8)), &grey, Transform::from_xyz(0.0, cabin_y, -0.05));
    let face = Transform::from_xyz(0.0, cabin_y + 0.05, 0.4).with_rotation(Quat::from_rotation_x(-0.35));
    add(commands, Mesh::from(Cuboid::new(0.86, 0.6, 0.22)), &grey, face);
    for x in [-0.2f32, 0.2] {
        let w = Transform::from_translation(face.transform_point(Vec3::new(x, 0.14, 0.115))).with_rotation(face.rotation * Quat::from_rotation_z(x.signum() * 0.25));
        add(commands, Mesh::from(Cuboid::new(0.2, 0.14, 0.01)), &glass, w);
    }
    let hatch = Transform::from_translation(face.transform_point(Vec3::new(0.0, -0.17, 0.115))).with_rotation(face.rotation);
    add(commands, Mesh::from(Cuboid::new(0.26, 0.2, 0.01)), &dark, hatch);
    add(commands, Sphere::new(0.27).mesh().uv(16, 8), &grey, Transform::from_xyz(-0.55, cabin_y - 0.05, -0.1).with_scale(Vec3::new(0.8, 1.0, 1.0)));
    // docking tunnel on top, an antenna mast with a dish behind it
    add(commands, Mesh::from(Cylinder::new(0.2, 0.18)), &silver, Transform::from_xyz(0.0, cabin_y + 0.47, -0.05));
    let (m, tr) = strut(Vec3::new(0.32, cabin_y + 0.38, -0.35), Vec3::new(0.38, cabin_y + 0.75, -0.42), 0.015);
    add(commands, m, &silver, tr);
    let dish = crate::ship_model::lathe(&[(0.01, 0.0), (0.12, 0.05), (0.16, 0.08)], 16);
    add(commands, dish, &silver, Transform::from_xyz(0.38, cabin_y + 0.75, -0.42).with_rotation(Quat::from_rotation_x(-0.6)));
    // attitude thruster quads at the cabin's four corners
    for (x, z) in [(-0.55f32, 0.38f32), (0.55, 0.38), (-0.55, -0.48), (0.55, -0.48)] {
        add(commands, Mesh::from(Cuboid::new(0.1, 0.1, 0.1)), &silver, Transform::from_xyz(x, cabin_y + 0.2, z));
        for d in [Vec3::X * x.signum(), Vec3::Z, Vec3::NEG_Z, Vec3::Y, Vec3::NEG_Y] {
            let nozzle = crate::ship_model::lathe(&[(0.015, 0.0), (0.03, 0.06)], 8);
            let at = Vec3::new(x, cabin_y + 0.2, z) + d * 0.05;
            add(commands, nozzle, &dark, Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Z, d)));
            if let (Some(m), Some(f)) = (&flame_mesh, &flame_mat) {
                let e = commands
                    .spawn((
                        Mesh3d(m.clone()),
                        MeshMaterial3d(f.clone()),
                        Transform::from_translation(at + d * 0.06).with_rotation(Quat::from_rotation_arc(Vec3::Z, d)),
                        Visibility::Hidden,
                        NotShadowCaster,
                        DronePuff(d),
                    ))
                    .id();
                commands.entity(root).add_child(e);
            }
        }
    }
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
