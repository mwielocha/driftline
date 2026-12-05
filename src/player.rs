//! The player's ship: controls, Newtonian flight with time acceleration,
//! docking, trading and hyperspace jumps.

use crate::galaxy::{self, Galaxy, JUMP_RANGE};
use crate::autopilot::{self, Autopilot, Phase};
use crate::market;
use crate::world::{self, BodyKind, BodyVisual, StarLight, SystemEntity, SystemModel};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions};

/// main engine and retro thrusters, m/s^2: the retros are the small
/// attitude thrusters firing forward, a tenth of the main engine, so to
/// slow down properly you turn round and burn the main engine
const MAIN_ACCEL: f64 = 30.0;
const RETRO_ACCEL: f64 = 3.0;
/// how far the engines can swivel off the nose, for the autopilot, rad
const GIMBAL: f64 = 0.14;
/// turn rate the keys ask for, rad/s
const TURN_RATE: f64 = 1.2;
/// mouse steering: rad per pixel of movement, and its highest turn rate
const MOUSE_TURN: f64 = 0.003;
const MOUSE_MAX_RATE: f64 = 2.0;
/// what the attitude thrusters can do, rad/s^2 per axis: a turn takes a
/// third of a second to build up or stop at full rate
const ANG_ACCEL: f64 = 3.5;
/// how close and how slow you must be to dock, m and m/s
const DOCK_RANGE: f64 = 5_000.0;
const DOCK_SPEED: f64 = 150.0;
/// how fast the docking springs push a ship off, m/s
const UNDOCK_SPEED: f64 = 3.0;
pub const FUEL_CAPACITY: f32 = 5.0;
pub const CARGO_CAPACITY: u32 = 20;
/// tonnes of fuel per light year
const FUEL_PER_LY: f64 = 0.45;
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
    /// the station docking port the ship is attached to, while docked
    pub port: Option<usize>,
    /// navigation target: a body index of the current system
    pub target: Option<usize>,
    /// hyperspace destination: a system index
    pub jump_dest: Option<usize>,
    pub credits: i64,
    pub cargo: [u32; 4],
    pub fuel: f32,
    // this frame's controls
    pub thrust: f64,
    pub match_velocity: bool,
    /// P: flying itself to a target
    pub autopilot: Option<Autopilot>,
}

impl Ship {
    pub fn cargo_used(&self) -> u32 {
        self.cargo.iter().sum()
    }
}

/// A message shown for a few seconds of real time.
#[derive(Resource, Default)]
pub struct Message {
    pub text: String,
    pub remaining: f32,
}

impl Message {
    pub fn show(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.remaining = 4.0;
    }
}

#[derive(Component)]
pub struct ShipCamera;

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let galaxy = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
    let mut model = SystemModel::new(&galaxy, galaxy.start);
    world::spawn_system_visuals(&mut commands, &mut model, &mut meshes, &mut materials, &mut images);
    let (pos, vel, rot) = model.docked_pose(0, 0.0);
    let dest = galaxy::neighbours(&galaxy.systems, galaxy.start, JUMP_RANGE)
        .first()
        .map(|n| n.0);
    commands.insert_resource(Ship {
        pos,
        vel,
        rot,
        spin: DVec3::ZERO,
        torque: DVec3::ZERO,
        docked: true,
        port: Some(0),
        target: Some(model.station),
        jump_dest: dest,
        credits: 1_000,
        cargo: [0; 4],
        fuel: FUEL_CAPACITY,
        thrust: 0.0,
        match_velocity: false,
        autopilot: None,
    });
    commands.insert_resource(model);
    commands.insert_resource(galaxy);
    commands.insert_resource(SimClock {
        t: 0.0,
        accel: 1.0,
        wanted: 0,
        autopilot_cap: false,
    });
    let mut msg = Message::default();
    msg.show("Docked. Press L to undock, F1 for help.");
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
) {
    let dt = time.delta_secs();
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

    if keys.just_pressed(KeyCode::KeyX) && clock.wanted + 1 < TIME_STEPS.len() {
        clock.wanted += 1;
    }
    if keys.just_pressed(KeyCode::KeyZ) && clock.wanted > 0 {
        clock.wanted -= 1;
    }
    if keys.just_pressed(KeyCode::Tab) {
        let n = model.bodies.len();
        ship.target = Some(match ship.target {
            Some(t) => (t + 1) % n,
            None => model.station,
        });
    }

    if keys.just_pressed(KeyCode::KeyP) {
        if ship.autopilot.take().is_some() {
            msg.show("Autopilot off.");
        } else if ship.docked {
            msg.show("Undock first (L).");
        } else if let Some(target) = ship.target {
            ship.autopilot = Some(Autopilot::new(target));
            msg.show(format!("Autopilot: flying to {}.", model.bodies[target].name));
        } else {
            msg.show("Select a target first.");
        }
    }

    if ship.docked {
        ship.thrust = 0.0;
        ship.match_velocity = false;
        ship.spin = DVec3::ZERO;
        ship.torque = DVec3::ZERO;
        return;
    }

    // Turning, with attitude thrusters: the controls ask for a turn rate
    // (pitch, yaw, roll in the ship's own frame); the thrusters push the
    // actual rate towards it at a limited angular acceleration. With no
    // input they null the spin, so the ship eases to a stop.
    let mut want = DVec3::ZERO;
    let axis_key = |neg: bool, pos: bool| (pos as i32 - neg as i32) as f64 * TURN_RATE;
    want.x = axis_key(keys.pressed(KeyCode::ArrowUp), keys.pressed(KeyCode::ArrowDown));
    want.y = axis_key(
        keys.pressed(KeyCode::ArrowRight) || keys.pressed(KeyCode::KeyD),
        keys.pressed(KeyCode::ArrowLeft) || keys.pressed(KeyCode::KeyA),
    );
    want.z = axis_key(keys.pressed(KeyCode::KeyE), keys.pressed(KeyCode::KeyQ));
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

    // flying by hand switches the autopilot off
    let manual = want != DVec3::ZERO
        || [KeyCode::KeyW, KeyCode::KeyS, KeyCode::KeyT, KeyCode::KeyV]
            .iter()
            .any(|k| keys.pressed(*k));
    if manual && ship.autopilot.take().is_some() {
        msg.show("Autopilot off.");
    }
    // the autopilot points the nose where it wants to thrust
    if let Some(ap) = ship.autopilot {
        let cmd = autopilot::command(&model, &ap, ship.pos, ship.vel, clock.t, clock.accel, MAIN_ACCEL);
        if cmd.accel.length() > 0.05 && cmd.aim != DVec3::ZERO {
            want = aim(&ship, cmd.aim);
        }
    }

    // T: swing the nose towards the target
    if keys.pressed(KeyCode::KeyT) {
        if let Some(target) = ship.target {
            let to = (model.state(target, clock.t).0 - ship.pos).normalize_or_zero();
            if to != DVec3::ZERO {
                want = aim(&ship, to);
            }
        }
    }

    let dt = dt as f64;
    let step = ANG_ACCEL * dt;
    let d = want - ship.spin;
    let push = d.clamp(DVec3::splat(-step), DVec3::splat(step));
    ship.spin += push;
    ship.torque = if step > 0.0 { push / step } else { DVec3::ZERO };
    let spin = ship.spin;
    if spin.length_squared() > 0.0 {
        ship.rot = (ship.rot * DQuat::from_scaled_axis(spin * dt)).normalize();
    }

    if ship.autopilot.is_some() {
        // the autopilot sets the thrust in the physics steps
        ship.match_velocity = false;
        return;
    }
    ship.thrust = if keys.pressed(KeyCode::KeyW) {
        1.0
    } else if keys.pressed(KeyCode::KeyS) {
        -1.0
    } else {
        0.0
    };
    ship.match_velocity = keys.pressed(KeyCode::KeyV) && ship.target.is_some();
}

/// The turn rate (ship frame) that swings the nose onto direction `to`,
/// braking in time to stop on it.
fn aim(ship: &Ship, to: DVec3) -> DVec3 {
    let fwd = ship.rot * DVec3::NEG_Z;
    let (axis, angle) = DQuat::from_rotation_arc(fwd, to).to_axis_angle();
    if angle <= 1e-4 {
        return DVec3::ZERO;
    }
    let rate = (TURN_RATE * 1.5).min((2.0 * ANG_ACCEL * angle).sqrt() * 0.8);
    ship.rot.inverse() * axis * rate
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
) {
    let mut cap = time_cap(&model, &ship, clock.t);
    // the autopilot turns the ship in real time, which at a high rate is a
    // long time in the game: keep a turn short against the time to go
    clock.autopilot_cap = false;
    if let Some(ap) = ship.autopilot {
        let cmd = autopilot::command(&model, &ap, ship.pos, ship.vel, clock.t, clock.accel, MAIN_ACCEL);
        // (once braking, the nose stays put and the steps can be longer)
        let limit = match ap.phase {
            Phase::Orbit => 10.0,
            _ if ap.braking => (cmd.time_to_go / 4.0).max(1.0),
            _ => (cmd.time_to_go / 12.0).max(1.0),
        };
        let fit = TIME_STEPS.iter().copied().filter(|&s| s <= limit).fold(1.0, f64::max);
        if fit < cap {
            cap = fit;
            clock.autopilot_cap = true;
        }
    }
    clock.accel = TIME_STEPS[clock.wanted].min(cap);

    let span = (time.delta_secs() as f64).min(0.1) * clock.accel;
    let steps = (span / 1.0).ceil().clamp(1.0, 4000.0) as usize;
    let h = span / steps as f64;
    let forward = ship.rot * DVec3::NEG_Z;

    for _ in 0..steps {
        clock.t += h;
        let t = clock.t;
        if ship.docked {
            // held by the docking latches, moving with the station
            let (p, v, q) = model.docked_pose(ship.port.unwrap_or(0), t);
            ship.pos = p;
            ship.vel = v;
            ship.rot = q;
            continue;
        }
        let mut a = model.gravity(ship.pos, t);
        let mut steered = false;
        if let Some(mut ap) = ship.autopilot {
            // Thrust once the nose points the way wanted, the engines
            // gimballing the last few degrees: the main engine forwards, the
            // retros for small corrections.
            // (the ship's position is still the one from the start of the step)
            let cmd = autopilot::command(&model, &ap, ship.pos, ship.vel, t - h, clock.accel, MAIN_ACCEL);
            ap.braking = cmd.braking;
            let want = cmd.accel.length();
            let along = cmd.accel.dot(forward);
            let gimbal = GIMBAL.cos() * want;
            ship.thrust = if want > 1e-6 && along > gimbal {
                a += cmd.accel * (MAIN_ACCEL / want).min(1.0);
                want.min(MAIN_ACCEL) / MAIN_ACCEL
            } else if want > 1e-6 && along < -gimbal && want < RETRO_ACCEL * 2.0 {
                a += cmd.accel * (RETRO_ACCEL / want).min(1.0);
                -want.min(RETRO_ACCEL) / RETRO_ACCEL
            } else {
                0.0
            };
            steered = true;
            let to_target = model.state(ap.target, t).0 - ship.pos;
            ap.status = match ap.phase {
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
                        if model.ports.is_empty() {
                            msg.show(format!("Autopilot: arrived at {name}."));
                        } else {
                            let port = dock_nearest(&model, &mut ship, t);
                            msg.show(format!("Autopilot: docked at {name}, port {} of {}.", port + 1, model.ports.len()));
                            continue;
                        }
                    }
                    (Phase::Approach, _) => {
                        ap.phase = Phase::Orbit;
                        ship.autopilot = Some(ap);
                    }
                    (Phase::Orbit, _) => {
                        ship.autopilot = None;
                        ship.thrust = 0.0;
                        msg.show(format!("Autopilot: in orbit round {name}."));
                    }
                }
            }
        }
        if steered {
            // the autopilot has thrust already
        } else if ship.thrust > 0.0 {
            a += forward * MAIN_ACCEL * ship.thrust;
        } else if ship.thrust < 0.0 {
            a += forward * RETRO_ACCEL * ship.thrust;
        }
        if ship.match_velocity {
            if let Some(target) = ship.target {
                let rel = ship.vel - model.state(target, t).1;
                let s = rel.length();
                if s > 1e-3 {
                    a -= rel / s * MAIN_ACCEL.min(s / h);
                }
            }
        }
        ship.vel += a * h;
        let v = ship.vel;
        ship.pos += v * h;

        for (i, b) in model.bodies.iter().enumerate() {
            if b.kind == BodyKind::Station {
                continue;
            }
            if (model.state(i, t).0 - ship.pos).length() < b.radius {
                // a crash puts you back at the station, minus your cargo
                let name = b.name.clone();
                ship.docked = true;
                ship.port = Some(0);
                ship.autopilot = None;
                ship.cargo = [0; 4];
                ship.credits = (ship.credits - 200).max(0);
                msg.show(format!("You crashed into {name}. Rescued (200 cr), cargo lost."));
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
) {
    if !keys.just_pressed(KeyCode::KeyL) {
        return;
    }
    let t = clock.t;
    let (sp, sv, q) = model.station_frame(t);
    let name = model.bodies[model.station].name.clone();
    if ship.docked {
        // the latches let go and springs push the ship gently back
        let port = model.ports[ship.port.unwrap_or(0)];
        ship.docked = false;
        ship.port = None;
        ship.vel = sv + q * port.dir.as_dvec3() * UNDOCK_SPEED;
        ship.spin = DVec3::ZERO;
        msg.show(format!("Undocked from {name}."));
        return;
    }
    let d = (sp - ship.pos).length();
    let s = (sv - ship.vel).length();
    if d > DOCK_RANGE {
        msg.show(format!("Too far from {name} to dock ({:.1} km).", d / 1000.0));
    } else if s > DOCK_SPEED {
        msg.show(format!("Too fast to dock ({s:.0} m/s). Hold V to match speed."));
    } else if model.ports.is_empty() {
        msg.show(format!("{name} has no free docking port."));
    } else {
        let near = dock_nearest(&model, &mut ship, t);
        let n = model.ports.len();
        msg.show(format!("Docked at {name}, port {} of {n}.", near + 1));
    }
}

/// Dock at the station port nearest the ship; returns the port.
fn dock_nearest(model: &SystemModel, ship: &mut Ship, t: f64) -> usize {
    let near = (0..model.ports.len())
        .min_by(|&a, &b| {
            let da = (model.docked_pose(a, t).0 - ship.pos).length();
            let db = (model.docked_pose(b, t).0 - ship.pos).length();
            da.partial_cmp(&db).unwrap()
        })
        .unwrap_or(0);
    ship.docked = true;
    ship.port = Some(near);
    ship.target = Some(model.station);
    ship.autopilot = None;
    ship.thrust = 0.0;
    near
}

/// While docked: 1-4 buy a tonne, shift+1-4 sell one, R refuels.
pub fn trading(
    keys: Res<ButtonInput<KeyCode>>,
    model: Res<SystemModel>,
    mut ship: ResMut<Ship>,
    mut msg: ResMut<Message>,
) {
    if !ship.docked {
        return;
    }
    let prices = market::prices(model.info.station.economy, model.info.station.seed);
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let digits = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4];
    for (i, k) in digits.iter().enumerate() {
        if !keys.just_pressed(*k) {
            continue;
        }
        let good = market::GOODS[i];
        if shift {
            if ship.cargo[i] == 0 {
                msg.show(format!("No {good} to sell."));
            } else {
                ship.cargo[i] -= 1;
                ship.credits += market::sell_price(prices[i]);
                msg.show(format!("Sold 1 t of {good}."));
            }
        } else if ship.cargo_used() >= CARGO_CAPACITY {
            msg.show("Cargo hold full.");
        } else if ship.credits < prices[i] {
            msg.show("Not enough credits.");
        } else {
            ship.cargo[i] += 1;
            ship.credits -= prices[i];
            msg.show(format!("Bought 1 t of {good}."));
        }
    }
    if keys.just_pressed(KeyCode::KeyR) {
        let need = FUEL_CAPACITY - ship.fuel;
        let cost = (need as f64 * market::FUEL_PRICE as f64).ceil() as i64;
        if need <= 0.01 {
            msg.show("Fuel tank already full.");
        } else if ship.credits < cost {
            msg.show("Not enough credits for fuel.");
        } else {
            ship.credits -= cost;
            ship.fuel = FUEL_CAPACITY;
            msg.show(format!("Refuelled for {cost} cr."));
        }
    }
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
    mut commands: Commands,
    old: Query<Entity, With<SystemEntity>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let near = galaxy::neighbours(&galaxy.systems, model.index, JUMP_RANGE);
    if keys.just_pressed(KeyCode::KeyN) && !near.is_empty() {
        let cur = near.iter().position(|n| Some(n.0) == ship.jump_dest);
        ship.jump_dest = Some(near[cur.map_or(0, |c| (c + 1) % near.len())].0);
    }
    if !keys.just_pressed(KeyCode::KeyJ) {
        return;
    }
    let t = clock.t;
    let Some(dest) = ship.jump_dest else {
        msg.show("No destination in range.");
        return;
    };
    if ship.docked {
        msg.show("Launch first (L).");
        return;
    }
    for (i, b) in model.bodies.iter().enumerate() {
        let limit = match b.kind {
            BodyKind::Star => b.radius * 10.0,
            BodyKind::Planet => b.radius * 3.0,
            BodyKind::Station => 50_000.0,
        };
        if (model.state(i, t).0 - ship.pos).length() < limit {
            msg.show(format!("Too close to {} to jump.", b.name));
            return;
        }
    }
    let ly = galaxy.systems[dest].pos.distance(galaxy.systems[model.index].pos);
    if ly > JUMP_RANGE {
        msg.show(format!("{} is out of the drive's range.", galaxy.systems[dest].name));
        return;
    }
    let fuel = (ly * FUEL_PER_LY) as f32;
    if fuel > ship.fuel {
        msg.show(format!("Not enough fuel ({fuel:.1} t needed)."));
        return;
    }
    ship.fuel -= fuel;

    let new = world::load_system(
        &mut commands,
        &galaxy,
        dest,
        &old,
        &mut meshes,
        &mut materials,
        &mut images,
    );
    // arrive near the inhabited planet, facing it
    let parent = new.bodies[new.station].orbit.unwrap().parent;
    let (pp, pv) = new.state(parent, t);
    let from_star = pp.normalize();
    let side = from_star.cross(DVec3::Y).normalize();
    let dir = (from_star * 0.5 + side).normalize();
    ship.pos = pp + dir * new.bodies[parent].radius * 30.0;
    ship.vel = pv;
    ship.rot = DQuat::from_rotation_arc(DVec3::NEG_Z, -dir);
    ship.spin = DVec3::ZERO;
    ship.autopilot = None;
    // arriving somewhere new, time runs at its normal rate again
    clock.wanted = 0;
    clock.accel = 1.0;
    ship.target = Some(new.station);
    let back = galaxy::neighbours(&galaxy.systems, dest, JUMP_RANGE);
    ship.jump_dest = back.first().map(|n| n.0);
    msg.show(
        format!(
            "Arrived in {} ({}).",
            galaxy.systems[dest].name,
            new.info.star.class.label()
        ),
    );
    *model = new;
}

/// Floating origin: put every visual at its position relative to the ship.
pub fn place_visuals(
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    ship: Res<Ship>,
    mut bodies: Query<
        (&BodyVisual, &mut Transform, &mut Visibility),
        (Without<ShipCamera>, Without<StarLight>),
    >,
    mut light: Query<&mut Transform, (With<StarLight>, Without<BodyVisual>, Without<ShipCamera>)>,
) {
    let t = clock.t;
    for (bv, mut tr, mut vis) in bodies.iter_mut() {
        if bv.0 >= model.bodies.len() {
            continue;
        }
        let (p, _) = model.state(bv.0, t);
        tr.translation = (p - ship.pos).as_vec3();
        if model.bodies[bv.0].kind == BodyKind::Station {
            *vis = Visibility::Inherited;
            tr.rotation = model.station_frame(t).2.as_quat();
        }
    }
    // sunlight from the star (at the origin of the system)
    let dir = ship.pos.normalize_or_zero().as_vec3();
    for mut tr in light.iter_mut() {
        if dir != Vec3::ZERO {
            *tr = Transform::default().looking_to(dir, Vec3::Y);
        }
    }
}
