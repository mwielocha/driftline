//! Drones: an upgrade bought at a shipyard, as many as the ship has
//! external slots for. Each is a small capsule in the manner of the
//! re-entry capsules of the late sixties (an original design): a cone with
//! a rounded heat shield, a small engine under it, a thruster head on
//! top, and three long spider legs round its shoulder, drawn in tight
//! while it rides in its slot on the ship's capsule or flies.
//!
//! Each drone takes orders (the Drone control window): Mine, while the
//! ship is in orbit round an asteroid: it flies down, stands on its legs
//! five metres over a spot on the surface (riding round with the rock),
//! mines for a couple of minutes and brings back a tonne of what the
//! asteroid is made of (ice or iron ore), again and again until the hold
//! is full or the asteroid is mined out; Collect, with a cargo container
//! targeted (from a wreck): it flies out, takes the container in its legs
//! and brings it in, one container to an order; and Recall, which brings
//! it back. Each asteroid holds a deposit by its size, which runs down as
//! it is mined. All in game time, so time acceleration speeds it up.
//! While any are out the ship can neither jump nor dock.

use crate::market;
use crate::player::{Message, ShipCamera, SimClock, Ship};
use crate::ships::{CLASSES, CONTAINER_L, CONTAINER_W, Design};
use crate::world::{BodyKind, BodyVisual, SystemModel};
use bevy::app::Propagate;
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

/// tonnes it brings back from a trip
const LOAD_T: u32 = 2;
/// the most drones a ship carries (its external slots)
pub const MAX_DRONES: usize = 6;
/// from its middle to its underside, the docking plate (toward -Z), which
/// it turns to the rock it mines, m
pub(crate) const SHIELD_Z: f32 = TOP_Z;
/// a mining drone hovers this high over its spot (its docking plate over
/// the ground), m
pub(crate) const HOVER: f64 = 4.0;
/// game seconds on the surface, and taking hold of a container
pub(crate) const MINE_SECS: f64 = 90.0;

/// how far a drone of this model goes for a container, from the ship, m
/// (mining, any model works from orbit round the rock)
pub fn drone_range(mk: u8) -> f64 {
    match mk {
        2 => 10_000.0,
        3 => 20_000.0,
        4 => 10_000.0,
        5 => 40_000.0,
        _ => 5_000.0,
    }
}

/// how long a drone of this model takes to mine its load, s (game)
pub fn drone_mine_secs(mk: u8) -> f64 {
    match mk {
        2 => 80.0,
        3 => 50.0,
        4 => 30.0,
        5 => 60.0,
        _ => 120.0,
    }
}

/// drone `i`'s model
fn drone_mk(ship: &Ship, i: usize) -> u8 {
    ship.fit.drone_marks().get(i).copied().unwrap_or(1)
}
const GRAB_SECS: f64 = 4.0;
/// a flight takes this long, plus a second for every this many metres,
/// within these bounds, s
const FLIGHT_BASE: f64 = 20.0;
const FLIGHT_SPEED: f64 = 400.0;
const FLIGHT_MAX: f64 = 300.0;
/// drones set off no closer together than this, s
const LAUNCH_GAP: f64 = 3.0;

/// What has been mined from each asteroid, by (system, body).
#[derive(Resource, Default, Clone, serde::Serialize, serde::Deserialize)]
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

/// What a drone is out for: an asteroid (a body), a container (its id),
/// or work at an object in space's docking port (its id).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Mine(usize),
    Salvage(u32),
    Service(u32, Service),
}

/// Work a drone does docked at an object in space.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Service {
    /// its hull made good
    Repair,
    /// its systems taken over: it goes over to this faction
    Hack(u8),
    /// its data copied
    Download,
}

impl Service {
    /// what it does, as a verb
    pub fn verb(self) -> &'static str {
        match self {
            Service::Repair => "repair",
            Service::Hack(_) => "hack",
            Service::Download => "download the data of",
        }
    }

    /// what it is doing, in a word
    pub fn word(self) -> &'static str {
        match self {
            Service::Repair => "REPAIRING",
            Service::Hack(_) => "HACKING",
            Service::Download => "DOWNLOADING",
        }
    }

    /// how long it takes, docked, s (game)
    pub fn secs(self) -> f64 {
        match self {
            Service::Repair => 60.0,
            Service::Hack(_) => 90.0,
            Service::Download => 75.0,
        }
    }
}

/// What a drone has been told to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Order {
    /// stay aboard (or come back)
    Idle,
    /// mine the asteroid the ship is in orbit round, trip after trip
    Mine,
    /// bring in this container
    Collect(u32),
    /// dock at this object in space and work on it
    Service(u32, Service),
}

/// One drone.
pub struct Unit {
    pub order: Order,
    pub phase: Phase,
    pub job: Job,
    /// mining: where the leg under way starts, relative to the asteroid;
    /// the spot on the surface as drawn and the ground's slope there, in
    /// the asteroid's own frame at radius 1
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
    /// attitude in flight; over the rock, up away from the ground, so the
    /// ground stays at the foot of the view
    view: Quat,
    last_t: f64,
    /// what it brings back: a good, a tonne
    carrying: Option<(usize, u32)>,
    /// what it carries is a small ship's crate (not a container)
    carried_small: bool,
    /// collecting: the container's face it settles on (out from it), its
    /// long axis, and whether that face is the container's +Y (else -Y)
    hold_face: DVec3,
    hold_long: DVec3,
    hold_up: bool,
    /// its engines (for the flames): the main engine under it, 0..1, and
    /// the way the attitude jets push, in its own frame
    pub main: f32,
    pub push: Vec3,
    /// why it isn't doing its order, aboard
    pub idle: String,
    entity: Entity,
    label: Entity,
    /// the model its pod was built as
    built_mk: u8,
    /// bringing a container in: the hold looked at yet (just before it
    /// comes aboard), and how big the container is drawn (it shrinks
    /// away as the drone comes in, not to pass through the hull)
    hold_checked: bool,
    pub held_scale: f32,
}

impl Unit {
    fn new() -> Unit {
        Unit {
            order: Order::Idle,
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
            carried_small: false,
            hold_face: DVec3::Y,
            hold_long: DVec3::Z,
            hold_up: true,
            main: 0.0,
            push: Vec3::ZERO,
            idle: String::new(),
            entity: Entity::PLACEHOLDER,
            label: Entity::PLACEHOLDER,
            built_mk: 0,
            hold_checked: false,
            held_scale: 1.0,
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
            Job::Service(id, _) => crate::objects::name(id),
        };
        let load = self.carrying.map_or(String::new(), |(g, n)| format!(" with {} t of {}", n, market::GOODS[g].to_lowercase()));
        match (self.phase, self.job) {
            (Phase::Stowed, _) => match self.order {
                Order::Idle => "aboard".into(),
                _ if !self.idle.is_empty() => format!("aboard: {}", self.idle),
                _ => "aboard, setting off".into(),
            },
            (Phase::Outbound, Job::Mine(_)) => format!("flying down to {name}, {left}"),
            (Phase::Outbound, Job::Salvage(_)) => format!("flying out to {name}, {left}"),
            (Phase::Working, Job::Mine(_)) => format!("mining {name}, {left} to go"),
            (Phase::Working, Job::Salvage(_)) => format!("taking hold of {name}, {left}"),
            (Phase::Outbound, Job::Service(_, s)) => format!("flying out to {name} to {} it, {left}", s.verb()),
            (Phase::Working, Job::Service(_, s)) => format!("docked at {name}: {}, {left} to go", s.word().to_lowercase()),
            (Phase::Returning, _) => format!("flying back{load}, {left}"),
        }
    }

    /// What it is doing, for its card: a word, what to (or with), and
    /// the time left on this leg.
    pub fn state(&self, model: &SystemModel, t: f64) -> (&'static str, String, String) {
        let left = fmt_secs((self.t1 - t).max(0.0));
        let name = match self.job {
            Job::Mine(i) => model.bodies.get(i).map_or(String::new(), |b| b.name.clone()),
            Job::Salvage(_) => "a container".into(),
            Job::Service(id, _) => crate::objects::name(id),
        };
        match (self.phase, self.job) {
            (Phase::Stowed, _) => (
                "ABOARD",
                match self.order {
                    Order::Idle => "ready".into(),
                    _ if !self.idle.is_empty() => self.idle.clone(),
                    _ => "setting off".into(),
                },
                String::new(),
            ),
            (Phase::Outbound, _) => ("OUTBOUND", format!("to {name}"), left),
            (Phase::Working, Job::Mine(_)) => ("MINING", name, left),
            (Phase::Working, Job::Salvage(_)) => ("LATCHING ON", name, left),
            (Phase::Working, Job::Service(_, s)) => (s.word(), name, left),
            (Phase::Returning, _) => ("RETURNING", self.carrying.map_or("empty".into(), |(g, n)| format!("{} t of {}", n, market::GOODS[g].to_lowercase())), left),
        }
    }
}

/// The ship's drones.
#[derive(Resource, Default)]
pub struct Drones {
    pub units: Vec<Unit>,
    next_launch: f64,
    /// auto: the drones aboard go for the containers in reach (each its
    /// own, the nearest first), and else mine the asteroid the ship is in
    /// orbit round, while they can
    pub auto: bool,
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
/// words, its order buttons)
#[derive(Component)]
pub struct MiningText;
#[derive(Component)]
pub struct DroneRow(usize);
#[derive(Component)]
pub struct DroneText(usize);
/// an order button: which drone, which order (0 Mine, 1 Collect, 2 Recall)
#[derive(Component)]
pub struct OrderButton(usize, u8);

pub(crate) fn flight_secs(dist: f64) -> f64 {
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

/// Where a drone in external slot `slot` sits on ship class `class`: on
/// the body's side, docked by its flat top, its engine out (ship frame:
/// the drone's middle, and its attitude).
pub fn mount(class: usize, slot: usize) -> (Vec3, Quat) {
    let Design::Modular(f) = &CLASSES[class].design;
    let (at, out) = crate::ship_model::hardpoint(f, slot);
    (at + out * (TOP_Z + CRADLE_H), Quat::from_rotation_arc(Vec3::NEG_Z, -out))
}

/// Where a drone's cradle sits in external slot `slot` of ship design
/// `f`: on the hull, turned as the drone in it is.
pub fn cradle_mount(f: &crate::ships::ShipSpec, slot: usize) -> Transform {
    let (at, out) = crate::ship_model::hardpoint(f, slot);
    Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::NEG_Z, -out))
}

/// how high a drone's cradle holds its plate off the hull, m; and from
/// the drone's middle down to the hull under it
const CRADLE_H: f32 = 0.2 * SCALE;
pub const CRADLE_DROP: f32 = TOP_Z + CRADLE_H;

/// A drone's cradle (part of the drone: fitted with it, left on the hull
/// while it is out): which ship model (and which of its drones) it is
/// for; its jaws (how far open), its lights, its umbilical.
#[derive(Component)]
pub struct DockJaw {
    owner: Entity,
    drone: usize,
    base: Quat,
    open: f32,
}
#[derive(Component)]
pub struct DockLamp {
    owner: Entity,
    drone: usize,
    green: Handle<StandardMaterial>,
    amber: Handle<StandardMaterial>,
}
#[derive(Component)]
pub struct DockHose {
    owner: Entity,
    drone: usize,
}

/// The drone's cradle under `root` (at the hull, the drone's frame: out
/// along +Z): a low eight-sided plinth trimmed in the model's colour,
/// status lights round it (green, the drone aboard; amber, out); a
/// receiving collar its plate drops into; four jointed arms with pistons
/// out on the diagonals to the cage's lower corners, their jaws closing
/// over them (open while it is away); an umbilical (fuel and power) to a
/// coupling on its leg. `owner`, its ship model and which drone: for the
/// jaws, the lights and the hose to follow it.
pub fn build_cradle(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, mk: u8, owner: Option<(Entity, usize)>) {
    let mk = mk.clamp(1, 5);
    let mat = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], metallic: f32, rough: f32| {
        materials.add(StandardMaterial { base_color: Color::srgb(rgb[0], rgb[1], rgb[2]), metallic, perceptual_roughness: rough, ..default() })
    };
    let trim = mat(materials, crate::modules::trim(crate::modules::Kind::Drone, mk), 0.4, 0.45);
    let steel = mat(materials, [0.7, 0.71, 0.74], 0.45, 0.35);
    let dark = mat(materials, [0.22, 0.23, 0.25], 0.5, 0.45);
    let black = mat(materials, [0.04, 0.04, 0.05], 0.3, 0.6);
    let arm_m = mat(materials, [0.05, 0.05, 0.06], 0.5, 0.45);
    let green = materials.add(StandardMaterial { base_color: Color::srgb(0.05, 0.2, 0.08), emissive: LinearRgba::rgb(0.2, 1.6, 0.4), ..default() });
    let amber = materials.add(StandardMaterial { base_color: Color::srgb(0.2, 0.12, 0.02), emissive: LinearRgba::rgb(1.6, 0.9, 0.1), ..default() });
    let model = commands.spawn((Transform::from_scale(Vec3::splat(SCALE)), Visibility::Inherited)).id();
    commands.entity(root).add_child(model);
    let (owner_e, drone) = owner.unwrap_or((Entity::PLACEHOLDER, usize::MAX));
    let mut add = |commands: &mut Commands, parent: Entity, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr)).id();
        commands.entity(parent).add_child(e);
        e
    };
    // (designed Y up, out from the hull; here out is +Z)
    let g = |v: Vec3| Vec3::new(v.x, -v.z, v.y);
    let rod = |a: Vec3, b: Vec3, rad: f32| {
        let (a, b) = (g(a), g(b));
        let d = b - a;
        (Mesh::from(Cylinder::new(rad, d.length())), Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize())))
    };
    let upright = Quat::from_rotation_x(FRAC_PI_2);
    let at = |v: Vec3| Transform::from_translation(g(v));
    // the drone's middle over the hull, and its plate's height
    let dock_y = 0.2 + TOP_Z / SCALE;

    // the plinth (sunk into the hull, for its curve), its trim, its lights
    add(commands, model, ConicalFrustum { radius_top: 0.48, radius_bottom: 0.55, height: 0.44 }.mesh().resolution(8).build(), &dark, at(Vec3::new(0.0, -0.06, 0.0)).with_rotation(upright * Quat::from_rotation_y(std::f32::consts::PI / 8.0)));
    add(commands, model, Mesh::from(Torus::new(0.485, 0.51)), &trim, at(Vec3::new(0.0, 0.12, 0.0)).with_rotation(upright));
    for k in 0..4 {
        let a = k as f32 / 4.0 * TAU + TAU / 8.0;
        let p = Vec3::new(a.cos() * 0.5, 0.06, a.sin() * 0.5);
        let e = add(commands, model, Mesh::from(Cuboid::new(0.06, 0.03, 0.03)), &green, Transform::from_translation(g(p)).looking_at(g(Vec3::new(0.0, 0.06, 0.0)), Vec3::Z));
        commands.entity(e).insert(DockLamp { owner: owner_e, drone, green: green.clone(), amber: amber.clone() });
    }
    // the receiving collar: a ring, the dark well the plate drops into
    add(commands, model, Mesh::from(Cylinder::new(0.32, 0.06)), &steel, at(Vec3::new(0.0, 0.19, 0.0)).with_rotation(upright));
    add(commands, model, Mesh::from(Cylinder::new(0.235, 0.02)), &black, at(Vec3::new(0.0, 0.215, 0.0)).with_rotation(upright));
    add(commands, model, Mesh::from(Torus::new(0.254, 0.286)), &dark, at(Vec3::new(0.0, 0.22, 0.0)).with_rotation(upright));

    // the cradle arms, to the cage's lower corners (the die's cube corners)
    const S: f32 = 0.44;
    for (x, z) in [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        let c = Vec3::new(x * S, dock_y - S, z * S);
        let out = Vec3::new(x, 0.0, z).normalize();
        let h = (c.x * c.x + c.z * c.z).sqrt();
        let foot = out * 0.46 + Vec3::Y * 0.12;
        let knee = out * (h + 0.16) + Vec3::Y * (c.y - 0.22);
        let top = out * (h + 0.07) + Vec3::Y * (c.y - 0.02);
        add(commands, model, Mesh::from(Cuboid::new(0.1, 0.08, 0.14)), &dark, Transform::from_translation(g(foot + Vec3::Y * 0.02)).looking_to(g(out), Vec3::Z));
        let (m, t) = rod(foot, knee, 0.026);
        add(commands, model, m, &arm_m, t);
        let (m, t) = rod(knee, top, 0.022);
        add(commands, model, m, &arm_m, t);
        let (m, t) = rod(foot.lerp(knee, 0.15) + Vec3::Y * 0.02, knee.lerp(top, 0.4), 0.012);
        add(commands, model, m, &steel, t);
        add(commands, model, Sphere::new(0.035).mesh().uv(12, 8), &dark, at(knee));
        // the jaw: hinged at the arm's top, a cup and a lip closing over
        // the corner (turned back, open)
        let base = Transform::from_translation(g(top)).looking_to(g(-out), Vec3::Z).rotation;
        let jaw = commands.spawn((Transform::from_translation(g(top)).with_rotation(base), Visibility::Inherited, DockJaw { owner: owner_e, drone, base, open: 0.0 })).id();
        commands.entity(model).add_child(jaw);
        add(commands, jaw, Mesh::from(Cuboid::new(0.11, 0.05, 0.12)), &trim, Transform::from_xyz(0.0, 0.0, -0.05));
        add(commands, jaw, Mesh::from(Cuboid::new(0.11, 0.09, 0.025)), &dark, Transform::from_xyz(0.0, 0.04, -0.11));
    }

    // the umbilical: a hose off the plinth up to a coupling on the leg
    let pts = [Vec3::new(-0.38, 0.16, 0.18), Vec3::new(-0.42, 0.38, 0.12), Vec3::new(-0.2, 0.45, 0.06), Vec3::new(-0.07, dock_y - 0.712 + 0.12, 0.0)];
    for w in pts.windows(2) {
        let (m, t) = rod(w[0], w[1], 0.022);
        let e = add(commands, model, m, &black, t);
        commands.entity(e).insert(DockHose { owner: owner_e, drone });
        let e = add(commands, model, Sphere::new(0.022).mesh().uv(8, 6), &black, at(w[1]));
        commands.entity(e).insert(DockHose { owner: owner_e, drone });
    }
    let e = add(commands, model, Mesh::from(Cylinder::new(0.035, 0.06)), &trim, at(pts[3]).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    commands.entity(e).insert(DockHose { owner: owner_e, drone });
}

/// The player's drones' cradles follow them: the jaws open (and the hose
/// let go, the lights amber) while the drone is out, shut on it home.
pub fn cradles(
    time: Res<Time>,
    drones: Res<Drones>,
    player: Query<(), With<crate::ship_model::ShipModel>>,
    mut jaws: Query<(&mut DockJaw, &mut Transform)>,
    mut lamps: Query<(&DockLamp, &mut MeshMaterial3d<StandardMaterial>)>,
    mut hoses: Query<(&DockHose, &mut Visibility)>,
) {
    let out = |owner: Entity, i: usize| player.get(owner).is_ok() && drones.units.get(i).is_some_and(|u| u.out());
    let dt = time.delta_secs();
    for (mut j, mut tr) in jaws.iter_mut() {
        let want = if out(j.owner, j.drone) { 1.0 } else { 0.0 };
        j.open += (want - j.open).clamp(-dt * 1.5, dt * 1.5);
        tr.rotation = j.base * Quat::from_rotation_x(j.open * 1.1);
    }
    for (l, mut m) in lamps.iter_mut() {
        let want = if out(l.owner, l.drone) { &l.amber } else { &l.green };
        if &m.0 != want {
            m.0 = want.clone();
        }
    }
    for (h, mut v) in hoses.iter_mut() {
        let want = if out(h.owner, h.drone) { Visibility::Hidden } else { Visibility::Inherited };
        if *v != want {
            *v = want;
        }
    }
}


/// how far out of the hull's spheres a drone keeps on the way out and
/// back, m; and how much of a leg it takes to get clear of the slot (or
/// back into it)
const HULL_CLEAR: f64 = 6.0;
const SLOT_SHARE: f64 = 0.12;

/// The asteroid for drone `i` to mine: the targeted one, or else the
/// nearest the ship is near enough (within the drone's reach of its
/// surface) and slow enough by. Or why there is none.
fn asteroid(ship: &Ship, model: &SystemModel, deposits: &Deposits, t: f64, _i: usize) -> Result<usize, String> {
    let bound_to = |i: usize| {
        let b = &model.bodies[i];
        let (ap, av) = model.state(i, t);
        let d = (ship.pos - ap).length();
        let v = (ship.vel - av).length();
        // (in orbit round it: anywhere out to where the autopilot parks,
        // whatever the rock's size, a little beyond for a margin; the
        // drone's model doesn't matter, only how fast it mines)
        let orbit = crate::autopilot::stop_distance(model, i) * 1.25;
        d < orbit && v < (2.0 * b.mu / d.max(1.0)).sqrt() + 15.0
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
        return Err("no asteroid in reach".into());
    };
    let b = &model.bodies[i];
    if !bound_to(i) {
        return Err(format!("get into orbit round {} (the autopilot parks there)", b.name));
    }
    if deposits.left(model.index, i, b.radius) == 0 {
        return Err(format!("{} is mined out", b.name));
    }
    Ok(i)
}

/// The targeted container, if one is, and not already another drone's
/// to collect (than drone `i`).
fn container_for(ship: &Ship, drones: &Drones, i: usize) -> Result<u32, String> {
    let Some(id) = ship.target_ship.filter(|&id| crate::weapons::is_crate(id)).filter(|id| ship.crates.iter().any(|c| c.id == *id)) else {
        return Err("no container targeted".into());
    };
    let reach = drone_range(drone_mk(ship, i));
    if ship.crates.iter().find(|c| c.id == id).is_some_and(|c| (c.pos - ship.pos).length() > reach) {
        return Err(format!("the container is out of its reach ({})", crate::hud::fmt_dist(reach)));
    }
    let taken = drones.units.iter().enumerate().any(|(k, o)| k != i && (o.order == Order::Collect(id) || (o.out() && o.job == Job::Salvage(id))));
    if taken {
        return Err("another drone is collecting it".into());
    }
    Ok(id)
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
    // (one aboard whose model changed, its slot's drone sold and another
    // bought: built again)
    for (i, u) in drones.units.iter_mut().enumerate() {
        let mk = drone_mk(&ship, i);
        if u.built_mk != mk && !u.out() {
            commands.entity(u.entity).despawn_related::<Children>();
            build_pod(&mut commands, u.entity, &mut meshes, &mut materials, PodUse::Live(i), mk);
            u.built_mk = mk;
        }
    }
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
        u.built_mk = drone_mk(&ship, i);
        build_pod(&mut commands, u.entity, &mut meshes, &mut materials, PodUse::Live(i), u.built_mk);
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

/// Bring drone `i` back now, from where it is (round the asteroid).
fn recall(u: &mut Unit, model: &SystemModel, ship: &Ship, t: f64) {
    if !matches!(u.phase, Phase::Outbound | Phase::Working) {
        return;
    }
    if let Job::Mine(b) = u.job {
        u.from = u.pos - model.state(b, t).0;
    } else {
        u.grab = (u.pos, u.vel, t);
    }
    u.phase = Phase::Returning;
    u.t0 = t;
    u.t1 = t + flight_secs((u.pos - ship.pos).length());
}

/// Give drone `i` an order (0 Mine, 1 Collect the targeted container, 2
/// Recall), if it can be done; one out on another errand comes back first.
#[allow(clippy::too_many_arguments)]
pub fn give_order(drones: &mut Drones, i: usize, which: u8, model: &SystemModel, ship: &Ship, deposits: &Deposits, t: f64, msg: &mut Message) {
    let order = match which {
        0 => match asteroid(ship, model, deposits, t, i) {
            Ok(_) => Order::Mine,
            Err(why) => {
                msg.show(format!("Drone {}: can't mine: {why}.", i + 1));
                return;
            }
        },
        1 => match container_for(ship, drones, i) {
            Ok(id) => Order::Collect(id),
            Err(why) => {
                msg.show(format!("Drone {}: can't collect: {why}.", i + 1));
                return;
            }
        },
        _ => Order::Idle,
    };
    // a manual recall: auto off (else it would send the drone straight out
    // again)
    if order == Order::Idle && drones.auto {
        drones.auto = false;
        msg.show("Drones: auto off.");
    }
    let Some(u) = drones.units.get_mut(i) else { return };
    // one out for a container keeps to it until it is in (or recalled)
    if let (Order::Collect(_), Job::Salvage(_), Phase::Outbound | Phase::Working) = (order, u.job, u.phase) {
        msg.show(format!("Drone {}: it is out for its container; recall it first.", i + 1));
        return;
    }
    let busy_elsewhere = match (order, u.job) {
        (Order::Idle, _) => true,
        (Order::Mine, Job::Mine(_)) => false,
        (Order::Collect(id), Job::Salvage(j)) => id != j,
        (Order::Service(id, _), Job::Service(j, _)) => id != j,
        _ => true,
    };
    if busy_elsewhere {
        recall(u, model, ship, t);
    }
    u.order = order;
    u.idle.clear();
    msg.show(format!(
        "Drone {}: {}.",
        i + 1,
        match order {
            Order::Idle => "recalled",
            Order::Mine => "mining",
            Order::Collect(_) => "collecting the container",
            Order::Service(..) => "off to the object",
        }
    ));
}

/// The drones at work: those with orders aboard set off (for their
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
    mut held: Query<(Entity, &crate::weapons::HeldBy, &mut crate::weapons::Debris), Without<crate::weapons::Crate>>,
) {
    let t = clock.t;
    let class = ship.class;
    let mount_at = |i: usize, ship: &Ship| {
        let (at, _) = mount(class, ship.fit.slot_of(crate::modules::Kind::Drone, i));
        ship.pos + ship.rot * at.as_dvec3()
    };
    // room in the hold, less what the drones out will bring
    let coming = drones.units.iter().filter(|u| u.out() && !matches!(u.job, Job::Service(..))).count() as u32 * LOAD_T;
    let mut room = ship.capacity().saturating_sub(ship.cargo_used()).saturating_sub(coming);

    // ---- auto: orders for the drones aboard
    if drones.auto && !ship.docked {
        auto_orders(&mut drones, &ship, &model, &deposits, t, room);
    }

    // ---- set off
    let n = drones.units.len();
    for i in 0..n {
        let next = drones.next_launch;
        let (order, out) = (drones.units[i].order, drones.units[i].out());
        if order == Order::Idle || out {
            continue;
        }
        if ship.docked {
            drones.units[i].idle = "docked".into();
            continue;
        }
        if room < LOAD_T && !matches!(order, Order::Service(..)) {
            let u = &mut drones.units[i];
            u.order = Order::Idle;
            msg.show(format!("Drone {}: the hold is full; it stays aboard.", i + 1));
            continue;
        }
        if t < next {
            continue;
        }
        // damaged, it may not launch (the order stands down)
        let h = ship.health.of(crate::modules::Kind::Drone, i);
        if crate::systems::fails(h, crate::systems::roll()) {
            drones.units[i].order = Order::Idle;
            drones.next_launch = t + LAUNCH_GAP;
            msg.show(if h <= 0.0 { format!("Drone {} is wrecked: it can't launch.", i + 1) } else { format!("Drone {} failed to launch ({:.0}%).", i + 1, h * 100.0) });
            continue;
        }
        let start = mount_at(i, &ship);
        match order {
            Order::Collect(id) => {
                let Some(cp) = ship.crates.iter().find(|c| c.id == id).map(|c| c.pos) else {
                    drones.units[i].order = Order::Idle;
                    msg.show(format!("Drone {}: the container is gone.", i + 1));
                    continue;
                };
                let u = &mut drones.units[i];
                u.job = Job::Salvage(id);
                u.hold_checked = false;
                u.held_scale = 1.0;
                u.phase = Phase::Outbound;
                u.from = start;
                u.t0 = t;
                u.t1 = t + flight_secs((cp - start).length());
                u.carrying = None;
                u.idle.clear();
                msg.show(format!("Drone {} away to the container.", i + 1));
            }
            Order::Service(id, sv) => {
                let Some((pp, _, _)) = ship.objects.iter().find(|o| o.id == id).map(port_of) else {
                    drones.units[i].order = Order::Idle;
                    msg.show(format!("Drone {}: the object is gone.", i + 1));
                    continue;
                };
                let u = &mut drones.units[i];
                u.job = Job::Service(id, sv);
                u.phase = Phase::Outbound;
                u.from = start;
                u.t0 = t;
                u.t1 = t + flight_secs((pp - start).length());
                u.carrying = None;
                u.idle.clear();
                msg.show(format!("Drone {} away to {} to {} it.", i + 1, crate::objects::name(id), sv.verb()));
                let u = &mut drones.units[i];
                u.pos = start;
                u.vel = ship.vel;
                u.last_t = t;
                drones.next_launch = t + LAUNCH_GAP;
                continue;
            }
            Order::Mine => {
                let b = match asteroid(&ship, &model, &deposits, t, i) {
                    Err(why) => {
                        drones.units[i].order = Order::Idle;
                        msg.show(format!("Drone {}: {why}; mining stopped.", i + 1));
                        continue;
                    }
                    Ok(b) => b,
                };
                // no more drones on it than it has tonnes left
                let on_it = drones.units.iter().filter(|o| o.out() && o.job == Job::Mine(b)).count() as u32 * LOAD_T;
                let body = &model.bodies[b];
                if deposits.left(model.index, b, body.radius) <= on_it {
                    drones.units[i].idle = format!("{} is being mined out", body.name);
                    continue;
                }
                let (ap, _) = model.state(b, t);
                let rel = start - ap;
                // down below where it is: the spot in the asteroid's frame
                let rot = bodies.iter().find(|(bv, _)| bv.0 == b).map_or(Quat::IDENTITY, |(_, tr)| tr.rotation);
                let (spot, normal) = crate::world::asteroid_ground(body.seed, rot.inverse() * rel.as_vec3());
                let low = (rot * spot * body.radius as f32).as_dvec3();
                let u = &mut drones.units[i];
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
            Order::Idle => continue,
        }
        let u = &mut drones.units[i];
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
        // (the leg it was on: one that has just begun, from the end of the
        // last, isn't over yet)
        let was = u.phase;
        // where it is, which way its tower points (-Z), and, standing or
        // holding, which way its side is (it flies tower first; over its
        // spot it stands engine down, tower up)
        let mut upright: Option<DVec3> = None;
        let (pos, face): (DVec3, DVec3) = match u.job {
            Job::Mine(b) if b < model.bodies.len() => {
                let body = &model.bodies[b];
                let (ap, _) = model.state(b, t);
                let rot = bodies.iter().find(|(bv, _)| bv.0 == b).map_or(Quat::IDENTITY, |(_, tr)| tr.rotation);
                let low = (rot * u.spot * body.radius as f32).as_dvec3();
                let normal = (rot * u.normal).as_dvec3();
                // standing on its legs over its spot, riding round with
                // the rock
                let at_ground = low + normal * (SHIELD_Z as f64 + HOVER);
                let clear = body.radius * CLEAR_RADII;
                let ship_rel = home - ap;
                let at = |k: f64, u: &Unit| match u.phase {
                    Phase::Outbound => route(u.from, at_ground, clear, k, false),
                    Phase::Returning => route(ship_rel, u.from, clear, k, true),
                    _ => at_ground,
                };
                let ahead = at((k + 0.01).min(1.0), u) - at((k - 0.01).max(0.0), u);
                // how far into the vertical part, 0..1 (coming down: from
                // its top; going up: from the ground)
                let vertical = match u.phase {
                    Phase::Outbound => ((k - (1.0 - VERTICAL)) / VERTICAL).max(0.0),
                    Phase::Returning => (1.0 - k / VERTICAL).max(0.0),
                    Phase::Working => 1.0,
                    Phase::Stowed => 0.0,
                };
                // engine down over the spot (turning to it as it comes
                // down, from tower first)
                let side = normal.cross(DVec3::Z).try_normalize().unwrap_or_else(|| normal.any_orthonormal_vector());
                let face = if vertical > 0.0 {
                    upright = Some(side);
                    turn_toward(ahead.normalize_or(-normal), -normal, smooth(vertical / 0.3))
                } else {
                    ahead.normalize_or(-normal)
                };
                match u.phase {
                    Phase::Outbound if k >= 1.0 => {
                        u.phase = Phase::Working;
                        u.t0 = t;
                        u.t1 = t + drone_mine_secs(drone_mk(&ship, i));
                        msg.show(format!("Drone {} hovering over {}: mining.", i + 1, body.name));
                    }
                    Phase::Working if k >= 1.0 => {
                        let left = deposits.left(model.index, b, body.radius);
                        if let (Some(g), true) = (body.ore, left > 0) {
                            deposits.take(model.index, b, LOAD_T.min(left));
                            u.carrying = Some((g, LOAD_T));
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
                let c = ship.crates.iter().find(|c| c.id == id).map(|c| (c.pos, c.vel, c.rot, (c.good, c.tons, c.small)));
                // it comes round to the container's broad face away from
                // the ship, lined up with it, sets its flat top against it,
                // and pushes it home ahead of it
                let hold = HOLD_D as f64;
                // (which way its side is, for a face and the container's
                // long axis: its X along the container)
                let side_for = |face: DVec3, long: DVec3| (-face).cross(long).try_normalize().unwrap_or_else(|| face.any_orthonormal_vector());
                match u.phase {
                    Phase::Outbound => {
                        let Some((cp, _, rot, _)) = c else {
                            // gone: back
                            u.grab = (u.pos, u.vel, t);
                            u.phase = Phase::Returning;
                            u.t0 = t;
                            u.t1 = t + flight_secs((u.pos - home).length());
                            continue;
                        };
                        let up_y = rot * DVec3::Y;
                        u.hold_up = up_y.dot(cp - home) >= 0.0;
                        u.hold_face = if u.hold_up { up_y } else { -up_y };
                        u.hold_long = rot * DVec3::Z;
                        // from its slot (the ship carrying it along) round
                        // the container (a bow out to the side) to beyond
                        // that face, then in to it, its flat top turned on
                        // it
                        let beyond = cp + u.hold_face * (hold + 12.0 * (1.0 - smooth((k - 0.7) / 0.3)));
                        let side = (cp - home).any_orthonormal_vector();
                        let bow = side * (std::f64::consts::PI * k).sin() * (CONTAINER_L as f64 + 12.0);
                        let p = home.lerp(beyond, smooth(k)) + bow;
                        let ahead = (beyond - home).normalize_or(-u.hold_face);
                        let face = turn_toward(ahead, -u.hold_face, smooth((k - 0.55) / 0.4));
                        upright = Some(side_for(face, u.hold_long));
                        // (the container steadied as it comes, so it can
                        // line up)
                        if k > 0.5 {
                            for (_, cr, mut d) in crates.iter_mut() {
                                if cr.id == id {
                                    crate::weapons::hold_still(&mut d);
                                }
                            }
                        }
                        if k >= 1.0 {
                            u.phase = Phase::Working;
                            u.t0 = t;
                            u.t1 = t + GRAB_SECS;
                        }
                        (p, face)
                    }
                    Phase::Working => {
                        let Some((cp, cv, _, (good, tons, small))) = c else {
                            u.phase = Phase::Returning;
                            u.grab = (u.pos, u.vel, t);
                            u.t0 = t;
                            u.t1 = t + flight_secs((u.pos - home).length());
                            continue;
                        };
                        upright = Some(side_for(-u.hold_face, u.hold_long));
                        if k >= 1.0 {
                            // latched on: the container goes with the drone,
                            // pushed ahead of it (no longer a target)
                            for (e, cr, _) in crates.iter() {
                                if cr.id == id {
                                    commands.entity(e).remove::<crate::weapons::Crate>().insert(crate::weapons::HeldBy(i));
                                }
                            }
                            ship.crates.retain(|c| c.id != id);
                            if ship.target_ship == Some(id) {
                                ship.target_ship = None;
                            }
                            u.carrying = Some((good, tons));
                            u.carried_small = small;
                            u.grab = (cp + u.hold_face * hold, cv, t);
                            u.phase = Phase::Returning;
                            u.t0 = t;
                            u.t1 = t + flight_secs((cp - home).length());
                            msg.show(format!("Drone {} has the {} ({} t of {}): bringing it in.", i + 1, if small { "crate" } else { "container" }, tons, market::GOODS[good].to_lowercase()));
                        }
                        (cp + u.hold_face * hold, -u.hold_face)
                    }
                    _ => {
                        let (gp, gv, gt) = u.grab;
                        let from = gp + gv * (t - gt);
                        let p = from.lerp(home, smooth(k));
                        let to_home = (home - from).normalize_or(DVec3::NEG_Z);
                        // how near the slot, or the hull (whichever is
                        // nearer)
                        let q = ship.rot;
                        let near = CLASSES[ship.class].spheres.iter().map(|&(z, r)| (p - (ship.pos + q * DVec3::new(0.0, 0.0, z))).length() - r as f64).fold((p - home).length(), f64::min);
                        // just before it comes in: room in the hold for it?
                        // If not, the container is left adrift by the ship
                        if u.carrying.is_some() && !u.hold_checked && near < HOLD_CHECK {
                            u.hold_checked = true;
                            if ship.capacity().saturating_sub(ship.cargo_used()) < u.carrying.map_or(LOAD_T, |c| c.1) {
                                let (good, tons) = u.carrying.take().unwrap_or((0, 1));
                                let r = if u.hold_up { Mat3::from_cols(Vec3::Y, Vec3::Z, Vec3::X) } else { Mat3::from_cols(Vec3::NEG_Y, Vec3::NEG_Z, Vec3::X) };
                                let rot = (u.rot * Quat::from_mat3(&r)).as_dquat();
                                // (where it was last frame, carried on to now:
                                // fast in orbit, a frame is a long way)
                                let at = u.pos + u.vel * (t - u.last_t) + (u.rot * Vec3::NEG_Z * HOLD_D).as_dvec3();
                                for (e, h, mut d) in held.iter_mut() {
                                    if h.0 == i {
                                        crate::weapons::set_adrift(&mut d, at, ship.vel, rot, t);
                                        commands.entity(e).remove::<crate::weapons::HeldBy>().insert(crate::weapons::Crate { id, good, tons, small: u.carried_small });
                                    }
                                }
                                u.order = Order::Idle;
                                u.held_scale = 1.0;
                                msg.show(format!("Drone {}: no room in the hold for the container; left adrift by the ship.", i + 1));
                            }
                        }
                        if u.carrying.is_some() {
                            // pushing the container ahead of it, all the way
                            // in, turning it toward the ship; the last few
                            // metres it shrinks away (stowed, not through
                            // the hull)
                            // (by how near the hull its path comes, which
                            // may cut across the ship before it is steered
                            // round it; once going, it doesn't come back)
                            let s = ((near - HIDE_NEAR) / (HIDE_FAR - HIDE_NEAR)).clamp(0.0, 1.0) as f32;
                            u.held_scale = u.held_scale.min(s);
                            let face = turn_toward(-u.hold_face, to_home, smooth(k / 0.2));
                            upright = Some(side_for(face, u.hold_long));
                            (p, face)
                        } else {
                            (p, to_home)
                        }
                    }
                }
            }
            Job::Service(id, sv) => {
                // to the object's docking port, round to face it, in and
                // docked plate first; there a while; then home
                let port = ship.objects.iter().find(|o| o.id == id).map(|o| (port_of(o), o.vel));
                match u.phase {
                    Phase::Outbound => {
                        let Some(((pp, out, side), _)) = port else {
                            u.grab = (u.pos, u.vel, t);
                            u.phase = Phase::Returning;
                            u.order = Order::Idle;
                            u.t0 = t;
                            u.t1 = t + flight_secs((u.pos - home).length());
                            msg.show(format!("Drone {}: the object is gone; coming back.", i + 1));
                            continue;
                        };
                        // (in the cradle as at home: its middle that far
                        // off the hull, turned to its arms)
                        let dock = pp + out * CRADLE_DROP as f64;
                        let beyond = dock + out * (12.0 * (1.0 - smooth((k - 0.7) / 0.3)));
                        upright = Some(side);
                        let side = (dock - home).any_orthonormal_vector();
                        let bow = side * (std::f64::consts::PI * k).sin() * 10.0;
                        let p = home.lerp(beyond, smooth(k)) + bow;
                        let ahead = (beyond - home).normalize_or(-out);
                        let face = turn_toward(ahead, -out, smooth((k - 0.55) / 0.4));
                        if k >= 1.0 {
                            u.phase = Phase::Working;
                            u.t0 = t;
                            u.t1 = t + sv.secs();
                            msg.show(format!("Drone {} docked at {}: {}.", i + 1, crate::objects::name(id), sv.word().to_lowercase()));
                        }
                        (p, face)
                    }
                    Phase::Working => {
                        let Some(((pp, out, side), vel)) = port else {
                            u.grab = (u.pos, u.vel, t);
                            u.phase = Phase::Returning;
                            u.order = Order::Idle;
                            u.t0 = t;
                            u.t1 = t + flight_secs((u.pos - home).length());
                            msg.show(format!("Drone {}: the object is gone; coming back.", i + 1));
                            continue;
                        };
                        let dock = pp + out * CRADLE_DROP as f64;
                        upright = Some(side);
                        if k >= 1.0 {
                            // done: what it did, for objects.rs and the
                            // missions to see to
                            ship.object_done.push((id, sv));
                            u.order = Order::Idle;
                            u.grab = (dock, vel, t);
                            u.phase = Phase::Returning;
                            u.t0 = t;
                            u.t1 = t + flight_secs((dock - home).length());
                            msg.show(format!(
                                "Drone {}: {} {}; coming back.",
                                i + 1,
                                crate::objects::name(id),
                                match sv {
                                    Service::Repair => "repaired",
                                    Service::Hack(_) => "hacked",
                                    Service::Download => "data downloaded",
                                }
                            ));
                        }
                        (dock, -out)
                    }
                    _ => {
                        let (gp, gv, gt) = u.grab;
                        let from = gp + gv * (t - gt);
                        (from.lerp(home, smooth(k)), (home - from).normalize_or(DVec3::NEG_Z))
                    }
                }
            }
            Job::Mine(_) => {
                u.phase = Phase::Stowed;
                continue;
            }
        };
        // back aboard
        if was == Phase::Returning && u.phase == Phase::Returning && k >= 1.0 {
            u.phase = Phase::Stowed;
            if let Job::Salvage(_) = u.job {
                // the container's in: that order done
                for (e, h, _) in held.iter() {
                    if h.0 == i {
                        commands.entity(e).despawn();
                    }
                }
                u.order = Order::Idle;
            }
            if let Some((g, n)) = u.carrying.take() {
                let n = n.min(ship.capacity().saturating_sub(ship.cargo_used()));
                ship.bought(g, n, 0);
                // (for the missions: what came off which rock)
                if let Job::Mine(b) = u.job {
                    if n > 0 {
                        ship.mined.push((model.index, b, n));
                    }
                }
                msg.show(if n > 0 {
                    format!("Drone {} aboard with {n} t of {}.", i + 1, market::GOODS[g].to_lowercase())
                } else {
                    format!("Drone {} aboard: the hold is full, its load dumped.", i + 1)
                });
            }
            continue;
        }
        // never through the ship: on the way out and back it keeps out of
        // the hull's spheres (but at its slot), backing straight out of
        // its slot top first, turning round once clear (and the other way
        // round coming in)
        let (pos, face) = if matches!(was, Phase::Outbound | Phase::Returning) {
            let q = ship.rot;
            let hull = q * (mount(ship.class, ship.fit.slot_of(crate::modules::Kind::Drone, i)).1 * Vec3::NEG_Z).as_dvec3();
            let (w, turn) = if was == Phase::Outbound { (smooth(k / SLOT_SHARE), smooth(k / SLOT_SHARE)) } else { (smooth((1.0 - k) / SLOT_SHARE), smooth((1.0 - k) / SLOT_SHARE)) };
            let mut p = pos;
            for _ in 0..2 {
                for &(z, r) in &CLASSES[ship.class].spheres {
                    let c = ship.pos + q * DVec3::new(0.0, 0.0, z);
                    let d = p - c;
                    let want = (r as f64 + HULL_CLEAR) * w;
                    if d.length() < want {
                        p = c + d.try_normalize().unwrap_or(-hull) * want;
                    }
                }
            }
            (p, turn_toward(hull, face, turn))
        } else {
            (pos, face)
        };
        let dt = t - u.last_t;
        if dt > 0.0 {
            u.vel = (pos - u.pos) / dt;
        }
        u.last_t = t;
        u.pos = pos;
        u.rot = pose(face, upright);
        // the view's frame: standing, up away from the ground (over the
        // rock its tower, -Z, points down at it)
        u.view = match (upright, u.job) {
            (Some(_), Job::Mine(_)) => {
                let y = u.rot * Vec3::Z;
                let z = u.rot * Vec3::Y;
                Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z))
            }
            _ => u.rot,
        };
        // mining, it turns slowly about its own axis over the rock
        if let (Job::Mine(_), Phase::Working) = (u.job, u.phase) {
            u.rot *= Quat::from_rotation_z((t * 0.25 % std::f64::consts::TAU) as f32);
        }
        // the engine under it speeds it up the first third of a leg, and
        // brakes it coming down onto the rock; the tower's jets slow it
        // the last third
        let flying = matches!(u.phase, Phase::Outbound | Phase::Returning);
        let landing = matches!(u.job, Job::Mine(_)) && u.phase == Phase::Outbound && k > 1.0 - VERTICAL && k < 0.97;
        (u.main, u.push) = if !flying {
            (0.0, Vec3::ZERO)
        } else if landing {
            (0.6, Vec3::ZERO)
        } else if k < 0.35 {
            (1.0 - (k / 0.35) as f32 * 0.5, Vec3::ZERO)
        } else if k > 0.65 {
            (0.0, Vec3::Z)
        } else {
            (0.0, Vec3::ZERO)
        };
    }
    // what the targeting computer sees of them (standing, the view takes
    // in its legs)
    ship.drones_out = drones
        .units
        .iter()
        .enumerate()
        .filter(|(_, u)| u.out())
        .map(|(i, u)| (crate::player::drone_id(i), u.pos, u.vel, u.view, if u.carrying.is_some() && matches!(u.job, Job::Salvage(_)) { 4.5 } else if u.phase == Phase::Working { 3.5 } else { 2.6 }))
        .collect();
}

/// An object's drone docking port, where it is now (system frame), and
/// the way out of it.
/// An object's drone port: where it is on the hull, the way out of it,
/// and its cradle's side (its +Y: a drone docked turns its own to it,
/// to sit in the cradle's arms as at home).
fn port_of(o: &crate::objects::ObjTrack) -> (DVec3, DVec3, DVec3) {
    let (at, out) = crate::objects::port(o.kind, o.id);
    let frame = crate::objects::port_frame(o.kind, o.id).rotation.as_dquat();
    (o.pos + o.rot * at.as_dvec3(), o.rot * out.as_dvec3(), o.rot * frame * DVec3::Y)
}

/// Send a drone aboard (one with no order, or between mining trips, that
/// reaches it) to object `id` to do `sv`. What to say.
pub fn send_to_object(drones: &mut Drones, ship: &Ship, id: u32, sv: Service) -> String {
    let Some(o) = ship.objects.iter().find(|o| o.id == id) else { return "No object targeted.".into() };
    if drones.units.iter().any(|u| u.order == Order::Service(id, sv) || (u.out() && matches!(u.job, Job::Service(j, _) if j == id) && u.phase != Phase::Returning)) {
        return format!("A drone is on its way to {} already.", o.name);
    }
    let d = (o.pos - ship.pos).length();
    let free = |i: usize, u: &Unit| !u.out() && matches!(u.order, Order::Idle | Order::Mine) && d <= drone_range(drone_mk(ship, i));
    let Some(i) = (0..drones.units.len()).find(|&i| free(i, &drones.units[i]) && drones.units[i].order == Order::Idle).or_else(|| (0..drones.units.len()).find(|&i| free(i, &drones.units[i]))) else {
        let reach = (0..drones.units.len()).map(|i| drone_range(drone_mk(ship, i))).fold(0.0, f64::max);
        return if drones.units.is_empty() {
            "No drone fitted.".into()
        } else if d > reach {
            format!("{} is out of the drones' reach ({}).", o.name, crate::hud::fmt_dist(reach))
        } else {
            "No drone free: recall one first.".into()
        };
    };
    let u = &mut drones.units[i];
    u.order = Order::Service(id, sv);
    u.idle.clear();
    format!("Drone {}: off to {} to {} it.", i + 1, o.name, sv.verb())
}

/// bringing a container in: the hold looked at this far from the slot,
/// m; the container shrinking away from this far from the hull to this
const HOLD_CHECK: f64 = 60.0;
const HIDE_FAR: f64 = 25.0;
const HIDE_NEAR: f64 = 10.0;

/// Auto: the drones aboard (with no order, or between mining trips) sent
/// for the containers in reach, the nearest first, each to its own, while
/// the hold has room; the rest to mine, with the ship in orbit round an
/// asteroid that has ore left.
fn auto_orders(drones: &mut Drones, ship: &Ship, model: &SystemModel, deposits: &Deposits, t: f64, room: u32) {
    // (what the orders already given and not yet under way will bring)
    let pending = drones.units.iter().filter(|u| !u.out() && u.order != Order::Idle).count() as u32 * LOAD_T;
    let mut room = room.saturating_sub(pending);
    let taken = |drones: &Drones, id: u32| drones.units.iter().any(|u| u.order == Order::Collect(id) || (u.out() && u.job == Job::Salvage(id)));
    let mut crates: Vec<(f64, u32)> = ship.crates.iter().map(|c| ((c.pos - ship.pos).length(), c.id)).collect();
    crates.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (d, id) in crates {
        if taken(drones, id) {
            continue;
        }
        // a drone aboard that reaches it: one with no order first (then
        // room is taken), else one between mining trips (its room already
        // counted)
        let free = |u: &Unit| !u.out();
        let idle = (0..drones.units.len()).find(|&i| free(&drones.units[i]) && drones.units[i].order == Order::Idle && d <= drone_range(drone_mk(ship, i)));
        let pick = match idle {
            Some(i) if room >= LOAD_T => {
                room -= LOAD_T;
                Some(i)
            }
            _ => (0..drones.units.len()).find(|&i| free(&drones.units[i]) && drones.units[i].order == Order::Mine && d <= drone_range(drone_mk(ship, i))),
        };
        if let Some(i) = pick {
            drones.units[i].order = Order::Collect(id);
            drones.units[i].idle.clear();
        }
    }
    // mining: in orbit round an asteroid with ore left (beyond what the
    // drones on it will take)
    let Ok(b) = asteroid(ship, model, deposits, t, 0) else { return };
    let body = &model.bodies[b];
    let mut left = deposits.left(model.index, b, body.radius).saturating_sub(drones.units.iter().filter(|u| u.out() && u.job == Job::Mine(b)).count() as u32 * LOAD_T);
    for u in drones.units.iter_mut() {
        if !u.out() && u.order == Order::Idle && room >= LOAD_T && left >= 1 {
            u.order = Order::Mine;
            u.idle.clear();
            room -= LOAD_T;
            left = left.saturating_sub(LOAD_T);
        }
    }
}

/// where a held container's middle is, under the drone, m (+Z)
const HOLD_D: f32 = TOP_Z + 0.02 + CONTAINER_W * 0.5;

/// Put the models where the drones are: in their slots (seen from
/// outside), or out at work, and the containers they hold under them; and
/// label those out on screen.
#[allow(clippy::type_complexity)]
pub fn place(
    ship: Res<Ship>,
    drones: Res<Drones>,
    mut models: Query<(&DroneModel, &mut Transform, &mut Visibility, &mut Propagate<RenderLayers>)>,
    mut held: Query<(&crate::weapons::HeldBy, &mut Transform, &mut Visibility), Without<DroneModel>>,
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
        // (aboard a ship destroyed: gone with it)
        *vis = if !u.out() && ship.wrecked.is_some() { Visibility::Hidden } else { Visibility::Inherited };
        if u.out() {
            tr.translation = (u.pos - ship.pos).as_vec3();
            tr.rotation = u.rot;
        } else {
            let (at, r) = mount(ship.class, ship.fit.slot_of(crate::modules::Kind::Drone, m.0));
            let q = ship.rot.as_quat();
            tr.translation = q * at;
            tr.rotation = q * r;
        }
    }
    // a container being pushed: against the drone's flat top, across it
    for (h, mut tr, mut vis) in held.iter_mut() {
        let Some(u) = drones.units.get(h.0) else { continue };
        let want = if u.held_scale <= 0.0 { Visibility::Hidden } else { Visibility::Inherited };
        if *vis != want {
            *vis = want;
        }
        tr.translation = (u.pos - ship.pos).as_vec3() + u.rot * Vec3::NEG_Z * HOLD_D;
        // (its long axis along the drone's X, the face it pushes on
        // against the top: as it lay when taken)
        let r = if u.hold_up { Mat3::from_cols(Vec3::Y, Vec3::Z, Vec3::X) } else { Mat3::from_cols(Vec3::NEG_Y, Vec3::NEG_Z, Vec3::X) };
        tr.rotation = u.rot * Quat::from_mat3(&r);
        tr.scale = Vec3::splat(u.held_scale.max(0.001));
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

const ORDER_NAMES: [&str; 3] = ["Mine", "Collect", "Recall"];
/// an order button's colours: its order in force, can be given, can't
const ORDER_ON: Color = Color::srgba(0.12, 0.34, 0.2, 1.0);
const ORDER_OFF: Color = Color::srgba(0.05, 0.16, 0.1, 1.0);
const LABEL_ON: Color = Color::srgb(0.55, 1.0, 0.65);
const LABEL_DIM: Color = Color::srgb(0.3, 0.45, 0.36);

/// The Drone control window: shown with drones fitted; what there is to
/// work, each drone's line, and its order buttons (lit for its order,
/// dim for one it can't be given now).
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
    mut buttons: Query<(&OrderButton, &mut BackgroundColor, &Children)>,
    mut labels: Query<(&mut Text, &mut TextColor), (Without<MiningText>, Without<DroneText>, Without<DroneState>, Without<DroneTime>)>,
    mut frames: Query<(Option<&DroneRow>, Option<&DroneFrame>, &mut BorderColor)>,
    mut bars: Query<(&DroneProgress, &mut Node, &mut BackgroundColor), (Without<DroneRow>, Without<OrderButton>)>,
    mut states: Query<(&DroneState, &mut Text, &mut TextColor), (Without<MiningText>, Without<DroneText>, Without<OrderButton>)>,
    mut times: Query<(&DroneTime, &mut Text), (Without<MiningText>, Without<DroneText>, Without<DroneState>)>,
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
    // the cards' borders by what each is doing, and its leg's progress
    let state = |i: usize| drones.units.get(i).map_or(CARD_IDLE, |u| match u.phase {
        Phase::Stowed => CARD_IDLE,
        Phase::Working => CARD_WORK,
        _ => CARD_OUT,
    });
    for (row, frame, mut border) in frames.iter_mut() {
        let Some(i) = row.map(|r| r.0).or(frame.map(|f| f.0)) else { continue };
        let c = state(i);
        if border.top != c {
            *border = BorderColor::all(c);
        }
    }
    for (p, mut node, mut bg) in bars.iter_mut() {
        let Some(u) = drones.units.get(p.0) else { continue };
        let k = if u.out() { ((t - u.t0) / (u.t1 - u.t0).max(1e-3)).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let w = Val::Percent(k * 100.0);
        if node.width != w {
            node.width = w;
        }
        let c = state(p.0);
        if bg.0 != c {
            bg.0 = c;
        }
    }
    for (w, mut tx) in words.iter_mut() {
        let Some(u) = drones.units.get(w.0) else { continue };
        let s = u.state(&model, t).1;
        if tx.0 != s {
            tx.0 = s;
        }
    }
    for (w, mut tx, mut c) in states.iter_mut() {
        let Some(u) = drones.units.get(w.0) else { continue };
        let s = u.state(&model, t).0;
        if tx.0 != s {
            tx.0 = s.into();
        }
        let want = match u.phase {
            Phase::Stowed => Color::srgb(0.5, 0.65, 0.58),
            Phase::Working => CARD_WORK,
            _ => CARD_OUT,
        };
        if c.0 != want {
            c.0 = want;
        }
    }
    for (w, mut tx) in times.iter_mut() {
        let Some(u) = drones.units.get(w.0) else { continue };
        let s = u.state(&model, t).2;
        if tx.0 != s {
            tx.0 = s;
        }
    }
    for (b, mut bg, children) in buttons.iter_mut() {
        let Some(u) = drones.units.get(b.0) else { continue };
        let (on, can) = match b.1 {
            0 => (u.order == Order::Mine, asteroid(&ship, &model, &deposits, t, b.0).is_ok()),
            1 => (matches!(u.order, Order::Collect(_)), container_for(&ship, &drones, b.0).is_ok()),
            _ => (u.order == Order::Idle && u.out(), u.out() || u.order != Order::Idle),
        };
        let colour = if on { ORDER_ON } else { ORDER_OFF };
        if bg.0 != colour {
            bg.0 = colour;
        }
        if let Some((_, mut c)) = children.first().and_then(|&c| labels.get_mut(c).ok()) {
            let want = if can || on { LABEL_ON } else { LABEL_DIM };
            if c.0 != want {
                c.0 = want;
            }
        }
    }
    // what there is to work (for the drone that reaches furthest)
    let far = (0..ship.fit.drone_marks().len()).max_by(|&a, &b| drone_range(drone_mk(&ship, a)).total_cmp(&drone_range(drone_mk(&ship, b)))).unwrap_or(0);
    let mine = asteroid(&ship, &model, &deposits, t, far);
    let s = match &mine {
        Ok(i) => {
            let b = &model.bodies[*i];
            format!("{}: {} t of {} left", b.name, deposits.left(model.index, *i, b.radius), market::GOODS[b.ore.unwrap()].to_lowercase())
        }
        Err(why) => format!("Mine: {why}"),
    };
    let s = if ship.target_ship.is_some_and(crate::weapons::is_crate) { format!("{s}\na container targeted: Collect brings it in") } else { s };
    if text.0 != s {
        text.0 = s;
    }
}

/// The Drone control window's contents: what there is to work, and a
/// line for each drone: its picture, what it is doing, and its orders.
pub fn window_body(b: &mut ChildSpawnerCommands, pod: Handle<Image>) {
    let text = |size: f32, c: Color| (TextFont::from_font_size(size), TextColor(c));
    // what there is to work: two lines, whatever they say (the window
    // keeps its size)
    b.spawn(Node { height: Val::Px(34.0), overflow: Overflow::clip(), ..default() }).with_children(|h| {
        h.spawn((Text::new(""), text(13.0, Color::srgb(1.0, 0.8, 0.4)), MiningText));
    });
    // auto: every drone fetching containers in reach, else mining
    b.spawn((
        Node { padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)), border: UiRect::all(Val::Px(1.0)), justify_content: JustifyContent::Center, ..default() },
        BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.6)),
        BackgroundColor(ORDER_OFF),
        AutoButton,
    ))
    .with_children(|b| {
        b.spawn((Text::new(""), text(13.0, LABEL_ON), bevy::picking::Pickable::IGNORE, AutoLabel));
    })
    .observe(|ev: On<bevy::picking::events::PointerClick>, mut drones: ResMut<Drones>, mut msg: ResMut<Message>| {
        if ev.button == bevy::picking::pointer::PointerButton::Primary {
            drones.auto = !drones.auto;
            msg.show(if drones.auto { "Drones: auto on: they fetch the containers in reach, and mine while in orbit round an asteroid." } else { "Drones: auto off." });
        }
    });
    // an object in space targeted: a drone sent to it, to repair it, hack
    // it or download its data (the last two for a mission)
    b.spawn((Node { column_gap: Val::Px(4.0), display: Display::None, ..default() }, ObjectRow)).with_children(|r| {
        for (k, name) in ["Repair", "Hack", "Download"].into_iter().enumerate() {
            r.spawn((
                Node { padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)), border: UiRect::all(Val::Px(1.0)), flex_grow: 1.0, flex_basis: Val::Px(0.0), justify_content: JustifyContent::Center, ..default() },
                BorderColor::all(Color::srgba(0.75, 0.65, 1.0, 0.7)),
                BackgroundColor(ORDER_OFF),
            ))
            .with_children(|b| {
                b.spawn((Text::new(name), text(13.0, LABEL_ON), bevy::picking::Pickable::IGNORE));
            })
            .observe(move |ev: On<bevy::picking::events::PointerClick>, mut drones: ResMut<Drones>, ship: Res<Ship>, missions: Res<crate::missions::Missions>, mut msg: ResMut<Message>| {
                if ev.button != bevy::picking::pointer::PointerButton::Primary {
                    return;
                }
                let Some(o) = ship.target_ship.and_then(|id| ship.objects.iter().find(|o| o.id == id)) else { return };
                let sv = match k {
                    0 if o.hull >= 0.999 => return msg.show(format!("{} needs no repair.", o.name)),
                    0 => Service::Repair,
                    1 => match missions.hack_for(o.id) {
                        Some(f) => Service::Hack(f),
                        None => return msg.show(format!("No mission of yours asks for {} to be hacked.", o.name)),
                    },
                    _ if missions.download_for(o.id) => Service::Download,
                    _ => return msg.show(format!("No mission of yours asks for the data of {}.", o.name)),
                };
                let s = send_to_object(&mut drones, &ship, o.id, sv);
                msg.show(s);
            });
        }
    });
    for i in 0..MAX_DRONES {
        // a card for each: its picture in a frame (click it: targeted),
        // what it is doing in a word and a line, how far along its leg,
        // its orders
        b.spawn((
            Node { column_gap: Val::Px(10.0), align_items: AlignItems::Stretch, padding: UiRect::all(Val::Px(6.0)), border: UiRect::all(Val::Px(1.0)), margin: UiRect::top(Val::Px(5.0)), ..default() },
            BorderColor::all(CARD_IDLE),
            BackgroundColor(Color::srgba(0.0, 0.05, 0.03, 0.92)),
            DroneRow(i),
        ))
        .with_children(|r| {
            r.spawn((
                Node { width: Val::Px(52.0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, justify_content: JustifyContent::Center, row_gap: Val::Px(2.0), border: UiRect::all(Val::Px(1.0)), flex_shrink: 0.0, ..default() },
                BorderColor::all(CARD_IDLE),
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.4)),
                DroneFrame(i),
            ))
            .with_children(|f| {
                f.spawn((ImageNode::new(pod.clone()), Node { width: Val::Px(40.0), height: Val::Px(40.0), ..default() }, bevy::picking::Pickable::IGNORE));
                f.spawn((Text::new(format!("D{}", i + 1)), text(11.0, Color::srgb(0.5, 0.65, 0.58)), bevy::picking::Pickable::IGNORE));
            })
            .observe(move |ev: On<bevy::picking::events::PointerClick>, drones: Res<Drones>, mut ship: ResMut<Ship>, fleet: Res<crate::npc::Fleet>, mut msg: ResMut<Message>| {
                if ev.button != bevy::picking::pointer::PointerButton::Primary {
                    return;
                }
                match drones.units.get(i) {
                    Some(u) if u.out() => crate::player::select_ship(&mut ship, &fleet, crate::player::drone_id(i), &mut msg),
                    Some(_) => msg.show(format!("Drone {} is aboard.", i + 1)),
                    None => {}
                }
            });
            r.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), flex_grow: 1.0, ..default() }).with_children(|c| {
                // the word, and the time left on the right
                c.spawn(Node { justify_content: JustifyContent::SpaceBetween, height: Val::Px(16.0), ..default() }).with_children(|t| {
                    t.spawn((Text::new(""), text(13.0, CARD_WORK), DroneState(i)));
                    t.spawn((Text::new(""), text(12.0, Color::srgb(0.5, 0.65, 0.58)), DroneTime(i)));
                });
                // what to, or with: one line, clipped
                c.spawn(Node { height: Val::Px(15.0), overflow: Overflow::clip(), ..default() }).with_children(|t| {
                    t.spawn((Text::new(""), text(12.0, Color::srgb(0.6, 0.75, 0.66)), DroneText(i)));
                });
                c.spawn((Node { height: Val::Px(5.0), width: Val::Percent(100.0), ..default() }, BackgroundColor(Color::srgba(0.55, 1.0, 0.65, 0.12)))).with_children(|t| {
                    t.spawn((Node { height: Val::Percent(100.0), width: Val::Percent(0.0), ..default() }, BackgroundColor(CARD_OUT), DroneProgress(i)));
                });
                c.spawn(Node { column_gap: Val::Px(4.0), margin: UiRect::top(Val::Px(2.0)), ..default() }).with_children(|r| {
                    for (k, name) in ORDER_NAMES.iter().enumerate() {
                        r.spawn((
                            Node { padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)), border: UiRect::all(Val::Px(1.0)), flex_grow: 1.0, flex_basis: Val::Px(0.0), justify_content: JustifyContent::Center, ..default() },
                            BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.6)),
                            BackgroundColor(ORDER_OFF),
                            OrderButton(i, k as u8),
                        ))
                        .with_children(|b| {
                            b.spawn((Text::new(*name), text(13.0, LABEL_ON), bevy::picking::Pickable::IGNORE));
                        })
                        .observe(move |ev: On<bevy::picking::events::PointerClick>, mut drones: ResMut<Drones>, model: Res<SystemModel>, ship: Res<Ship>, clock: Res<SimClock>, deposits: Res<Deposits>, mut msg: ResMut<Message>| {
                            if ev.button == bevy::picking::pointer::PointerButton::Primary {
                                give_order(&mut drones, i, k as u8, &model, &ship, &deposits, clock.t, &mut msg);
                            }
                        });
                    }
                });
            });
        });
    }
}

/// the Drone control window's Auto switch, and its label; the row of
/// orders for an object in space
#[derive(Component)]
pub struct AutoButton;
#[derive(Component)]
pub struct ObjectRow;
#[derive(Component)]
pub struct AutoLabel;

/// The Auto switch lit while on.
pub fn auto_button(drones: Res<Drones>, ship: Res<Ship>, mut button: Query<&mut BackgroundColor, With<AutoButton>>, mut label: Query<&mut Text, With<AutoLabel>>, mut row: Query<&mut Node, With<ObjectRow>>) {
    let want = if ship.target_ship.is_some_and(crate::objects::is_object) { Display::Flex } else { Display::None };
    for mut n in row.iter_mut() {
        if n.display != want {
            n.display = want;
        }
    }
    let c = if drones.auto { ORDER_ON } else { ORDER_OFF };
    for mut bg in button.iter_mut() {
        if bg.0 != c {
            bg.0 = c;
        }
    }
    let s = if drones.auto { "Auto: on (containers, then mining)" } else { "Auto: off" };
    for mut t in label.iter_mut() {
        if t.0 != s {
            t.0 = s.into();
        }
    }
}

/// a drone card's state word, and its leg's time left
#[derive(Component)]
pub struct DroneState(usize);
#[derive(Component)]
pub struct DroneTime(usize);

/// a drone card's frame round its picture, and its leg's progress bar
#[derive(Component)]
pub struct DroneFrame(usize);
#[derive(Component)]
pub struct DroneProgress(usize);

/// a drone card's border: aboard, flying, at work
const CARD_IDLE: Color = Color::srgba(0.55, 1.0, 0.65, 0.3);
const CARD_OUT: Color = Color::srgb(1.0, 0.8, 0.4);
const CARD_WORK: Color = Color::srgb(0.55, 1.0, 0.65);

/// The drone's main engine's flame, and an attitude jet's puff (which
/// way its exhaust goes, in the drone's frame); which drone.
#[derive(Component)]
pub struct DronePlume(usize);
#[derive(Component)]
pub struct DronePuff(usize, Vec3);

/// Show the drones' thrusters firing: the engine under it speeding up (or
/// braking onto the rock), the tower's jets slowing down.
#[allow(clippy::type_complexity)]
pub fn flames(
    time: Res<Time>,
    drones: Res<Drones>,
    mut plume: Query<(&DronePlume, &mut Transform, &mut Visibility), Without<DronePuff>>,
    mut puffs: Query<(&DronePuff, &mut Transform, &mut Visibility), Without<DronePlume>>,
) {
    let flicker = 1.0 + 0.1 * (time.elapsed_secs() * 53.0).sin() * (time.elapsed_secs() * 29.0).cos();
    for (p, mut tr, mut vis) in plume.iter_mut() {
        let u = drones.units.get(p.0);
        let on = u.is_some_and(|u| u.out() && u.main > 0.0);
        *vis = if on { Visibility::Inherited } else { Visibility::Hidden };
        let f = (0.6 + 0.4 * u.map_or(0.0, |u| u.main)) * flicker;
        tr.scale = Vec3::splat(0.3 * f);
    }
    for (p, mut tr, mut vis) in puffs.iter_mut() {
        let u = drones.units.get(p.0);
        let s = u.map_or(0.0, |u| (-p.1).dot(u.push).max(0.0));
        let on = u.is_some_and(|u| u.out()) && s > 0.3;
        *vis = if on { Visibility::Inherited } else { Visibility::Hidden };
        tr.scale = Vec3::splat(0.16 * s.sqrt() * flicker);
    }
}

/// How a drone's model is built: a working drone's (which, with its
/// flames), or a still one (a picture of one).
#[derive(Clone, Copy)]
pub enum PodUse {
    Live(usize),
    Still,
}

/// from the drone's middle to its flat top (the docking plate it pushes a
/// container with, and turns to the rock it mines), m
const TOP_Z: f32 = 0.8 * SCALE;
/// the drone's size against the design it is built to (its parts' sizes
/// below)
const SCALE: f32 = 0.81;

/// A drone under `root`: its middle at the origin, its docking plate at
/// -Z, its arms up +Z, its eye looking out along -Y and a little down.
/// Worked live, with its thrusters' flames (hidden until they fire).
///
/// A dark sphere with one dark red eye, caged in a steel wire twelve-sided
/// die (a dodecahedron, its edges doubled, a node at each corner); a hub on
/// top of the sphere, and from it four dark lattice arms, tapering, out
/// through the die's four upper corners on the diagonals, each ending in a
/// thruster block that fires every way (out, both sides, up and down: the
/// up ones its main push, plate first); the docking plate under the die on
/// a mast off the sphere; an antenna up off the hub. The eye looks out
/// through the middle of one of the die's faces. The arms' trim is the
/// model's colour.
pub fn build_pod(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, use_: PodUse, mk: u8) {
    // (built at full size under a child scaled down to the drone's own)
    let model = commands.spawn((Transform::from_scale(Vec3::splat(SCALE)), Visibility::Inherited)).id();
    commands.entity(root).add_child(model);
    const PLATE: f32 = TOP_Z / SCALE;
    use std::f32::consts::PI;
    let mk = mk.clamp(1, 5);
    let mat = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], metallic: f32, rough: f32| {
        materials.add(StandardMaterial { base_color: Color::srgb(rgb[0], rgb[1], rgb[2]), metallic, perceptual_roughness: rough, ..default() })
    };
    // (a faction's own make in its colours: Deepcore's orange, Halvorsen's
    // yellow, on the thruster blocks)
    let body = match mk {
        4 => [0.95, 0.62, 0.38],
        5 => [0.95, 0.88, 0.55],
        _ => [0.88, 0.88, 0.86],
    };
    let hull = mat(materials, body, 0.15, 0.55);
    let trim = {
        let c = crate::modules::trim(crate::modules::Kind::Drone, mk);
        mat(materials, c, 0.4, 0.45)
    };
    let graphite = mat(materials, [0.16, 0.17, 0.18], 0.75, 0.38);
    let steel = mat(materials, [0.7, 0.71, 0.74], 0.45, 0.35);
    let dark = mat(materials, [0.22, 0.23, 0.25], 0.5, 0.45);
    let black = mat(materials, [0.04, 0.04, 0.05], 0.3, 0.6);
    let arm_m = mat(materials, [0.05, 0.05, 0.06], 0.5, 0.45);
    let brace_m = mat(materials, [0.03, 0.03, 0.035], 0.4, 0.5);
    let eye_m = materials.add(StandardMaterial {
        base_color: Color::srgb(0.2, 0.01, 0.015),
        emissive: LinearRgba::rgb(0.05, 0.0, 0.0),
        metallic: 0.2,
        perceptual_roughness: 0.1,
        clearcoat: 1.0,
        clearcoat_perceptual_roughness: 0.05,
        ..default()
    });
    let pupil_m = materials.add(StandardMaterial { base_color: Color::srgb(0.05, 0.0, 0.0), emissive: LinearRgba::rgb(0.18, 0.0, 0.0), perceptual_roughness: 0.2, ..default() });
    let mut add_to = |commands: &mut Commands, parent: Entity, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(parent).add_child(e);
    };
    // (designed Y up, the eye out along +Z; here up is +Z, the eye -Y)
    let g = |v: Vec3| Vec3::new(v.x, -v.z, v.y);
    let rod = |a: Vec3, b: Vec3, rad: f32| {
        let (a, b) = (g(a), g(b));
        let d = b - a;
        (Mesh::from(Cylinder::new(rad, d.length())), Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize())))
    };
    // a cylinder or ring standing on the design's Y (up)
    let upright = Quat::from_rotation_x(FRAC_PI_2);
    let at = |v: Vec3| Transform::from_translation(g(v));

    // ---- the sphere: a seam round its middle, panel rings
    const R: f32 = 0.4;
    add_to(commands, model, Sphere::new(R).mesh().uv(40, 24), &graphite, Transform::default());
    add_to(commands, model, Mesh::from(Torus::new(R - 0.01, R + 0.012)), &black, Transform::default().with_rotation(upright));
    for y in [-0.22f32, 0.22] {
        let rr = (R * R - y * y).sqrt();
        add_to(commands, model, Mesh::from(Torus::new(rr - 0.004, rr + 0.008)), &black, at(Vec3::new(0.0, y, 0.0)).with_rotation(upright));
    }

    // ---- the cage: the die's corners (turned so a face looks out the
    // front, down at 32 degrees: the eye's window)
    const PHI: f32 = 1.618_034;
    const S: f32 = 0.44;
    let turn = Quat::from_axis_angle(Vec3::Y, -FRAC_PI_2);
    let mut die: Vec<Vec3> = Vec::new();
    for a in [-1.0f32, 1.0] {
        for b in [-1.0f32, 1.0] {
            die.push(Vec3::new(0.0, a / PHI, b * PHI));
            die.push(Vec3::new(a / PHI, b * PHI, 0.0));
            die.push(Vec3::new(a * PHI, 0.0, b / PHI));
            for c in [-1.0f32, 1.0] {
                die.push(Vec3::new(a, b, c));
            }
        }
    }
    let die: Vec<Vec3> = die.into_iter().map(|v| turn * (v * S)).collect();
    let edge = 2.0 * S / PHI;
    for i in 0..die.len() {
        for j in i + 1..die.len() {
            if (die[i].distance(die[j]) - edge).abs() < 1e-3 {
                let (m, tr) = rod(die[i], die[j], 0.016);
                add_to(commands, model, m, &steel, tr);
                // a finer wire just inside, the edge doubled
                let mid = (die[i] + die[j]) * 0.5;
                let (m, tr) = rod(die[i].lerp(mid, 0.12) * 0.93, die[j].lerp(mid, 0.12) * 0.93, 0.007);
                add_to(commands, model, m, &dark, tr);
            }
        }
    }
    for &v in &die {
        add_to(commands, model, Sphere::new(0.042).mesh().ico(0).unwrap(), &dark, at(v));
        // (spokes from the corners round its waist to the sphere)
        if v.y.abs() < 1e-3 {
            let (m, tr) = rod(v.normalize() * (R - 0.01), v, 0.014);
            add_to(commands, model, m, &dark, tr);
        }
    }
    let low = PHI * S;

    // ---- the eye: out through the middle of that face, a socket, the
    // dark red lens, its pupil
    {
        let look = g(Vec3::new(0.0, -1.0, PHI).normalize());
        let eye = commands.spawn((Transform::from_rotation(Quat::from_rotation_arc(Vec3::Z, look)), Visibility::Inherited)).id();
        commands.entity(model).add_child(eye);
        let flat = Quat::from_rotation_x(FRAC_PI_2);
        add_to(commands, eye, crate::ship_model::lathe(&[(0.125, R - 0.06), (0.13, R + 0.02)], 32), &dark, Transform::default());
        add_to(commands, eye, Mesh::from(Torus::new(0.112, 0.135)), &steel, Transform::from_xyz(0.0, 0.0, R + 0.02).with_rotation(flat));
        add_to(commands, eye, Mesh::from(Cylinder::new(0.12, 0.01)), &black, Transform::from_xyz(0.0, 0.0, R - 0.03).with_rotation(flat));
        add_to(commands, eye, Sphere::new(0.095).mesh().uv(24, 14), &eye_m, Transform::from_xyz(0.0, 0.0, R - 0.025).with_scale(Vec3::new(1.0, 1.0, 0.55)));
        add_to(commands, eye, Sphere::new(0.032).mesh().uv(16, 10), &pupil_m, Transform::from_xyz(0.0, 0.0, R + 0.02).with_scale(Vec3::new(1.0, 1.0, 0.3)));
        add_to(commands, eye, Mesh::from(Torus::new(0.048, 0.054)), &black, Transform::from_xyz(0.0, 0.0, R + 0.022).with_rotation(flat));
    }

    // ---- the docking plate under the die, on a mast off the sphere; its
    // latches
    {
        let (m, tr) = rod(Vec3::new(0.0, -R + 0.02, 0.0), Vec3::new(0.0, -PLATE + 0.04, 0.0), 0.06);
        add_to(commands, model, m, &dark, tr);
        add_to(commands, model, Mesh::from(Cylinder::new(0.22, 0.05)), &steel, at(Vec3::new(0.0, -PLATE + 0.03, 0.0)).with_rotation(upright));
        add_to(commands, model, Mesh::from(Torus::new(0.155, 0.185)), &black, at(Vec3::new(0.0, -PLATE + 0.005, 0.0)).with_rotation(upright));
        for k in 0..3 {
            let a = k as f32 / 3.0 * TAU;
            add_to(commands, model, Mesh::from(Cuboid::new(0.05, 0.05, 0.035)), &trim, at(Vec3::new(a.cos() * 0.19, -PLATE + 0.01, a.sin() * 0.19)));
        }
        // (Deepcore's Excavator: a ring of cutting teeth round the mast)
        if mk == 4 {
            add_to(commands, model, Mesh::from(Torus::new(0.26, 0.3)), &trim, at(Vec3::new(0.0, -low + 0.02, 0.0)).with_rotation(upright));
            for k in 0..10 {
                let a = k as f32 / 10.0 * TAU;
                let p = Vec3::new(a.cos() * 0.28, -low + 0.02, a.sin() * 0.28);
                add_to(commands, model, crate::ship_model::lathe(&[(0.03, 0.0), (0.0, 0.1)], 8), &steel, Transform::from_translation(g(p)).with_rotation(Quat::from_rotation_arc(Vec3::Z, Vec3::NEG_Z)));
            }
        }
    }

    // ---- the hub on top of the sphere
    const HUB: f32 = 0.17;
    add_to(commands, model, Mesh::from(ConicalFrustum { radius_top: HUB, radius_bottom: HUB + 0.02, height: 0.13 }), &arm_m, at(Vec3::new(0.0, S - 0.005, 0.0)).with_rotation(upright));
    add_to(commands, model, Mesh::from(Cylinder::new(HUB - 0.02, 0.03)), &dark, at(Vec3::new(0.0, S + 0.075, 0.0)).with_rotation(upright));
    add_to(commands, model, Mesh::from(Cylinder::new(HUB + 0.005, 0.02)), &trim, at(Vec3::new(0.0, S - 0.03, 0.0)).with_rotation(upright));
    {
        let (m, tr) = rod(Vec3::new(0.0, R - 0.06, 0.0), Vec3::new(0.0, S - 0.05, 0.0), 0.11);
        add_to(commands, model, m, &dark, tr);
    }
    // the antenna off it (longer, the better the model), a dish on a
    // Longreach's
    let ant = [0.0, 0.7, 0.85, 1.0, 0.85, 1.4][mk as usize];
    {
        let foot = Vec3::new(0.0, S + 0.09, -0.06);
        let tip = foot + Vec3::new(0.0, ant, -0.15 * ant);
        let (m, tr) = rod(foot, tip, 0.007);
        add_to(commands, model, m, &steel, tr);
        add_to(commands, model, Sphere::new(0.02).mesh().uv(8, 6), &trim, at(tip));
        if mk == 5 {
            add_to(commands, model, crate::ship_model::lathe(&[(0.02, 0.0), (0.14, 0.04), (0.2, 0.09)], 20), &steel, at(tip - Vec3::new(0.0, 0.25, -0.04)));
        }
        if mk >= 2 && mk != 5 {
            // a small dish on the hub's side
            let p = Vec3::new(0.0, S + 0.04, HUB + 0.05);
            add_to(commands, model, crate::ship_model::lathe(&[(0.015, 0.0), (0.08, 0.025), (0.11, 0.055)], 16), &steel, Transform::from_translation(g(p)).with_rotation(Quat::from_rotation_arc(Vec3::Z, g(Vec3::new(0.0, 0.6, 1.0).normalize()))));
        }
    }

    // ---- the arms: out from the hub through the die's upper corners
    let mut plumes: Vec<(Vec3, Vec3)> = Vec::new();
    let mut jets: Vec<(Vec3, Vec3)> = Vec::new();
    let reach = PHI * S + 0.8;
    let up = Vec3::Y;
    for &v in die.iter().filter(|v| (v.y - S).abs() < 1e-3) {
        let out = Vec3::new(v.x, 0.0, v.z).normalize();
        let side = Vec3::new(-out.z, 0.0, out.x);
        let from = out * (HUB - 0.04) + up * S;
        let to = out * reach + up * S;
        let face = |p: Vec3| Transform::from_translation(g(p)).looking_to(g(out), g(up));
        // the shoulder: a knuckle across, trim caps, cheek plates
        {
            let k = from + out * 0.05;
            add_to(commands, model, Mesh::from(Cylinder::new(0.055, 0.17)), &dark, Transform::from_translation(g(k)).with_rotation(Quat::from_rotation_arc(Vec3::Y, g(side))));
            for sgn in [-1.0f32, 1.0] {
                add_to(commands, model, Mesh::from(Cylinder::new(0.035, 0.02)), &trim, Transform::from_translation(g(k + side * sgn * 0.09)).with_rotation(Quat::from_rotation_arc(Vec3::Y, g(side))));
                add_to(commands, model, Mesh::from(Cuboid::new(0.018, 0.15, 0.2)), &arm_m, face(from + out * 0.11 + side * sgn * 0.072));
            }
        }
        // the truss: three longerons, tapering, a frame at each bay, zigzag
        // braces on its faces
        let a0 = from + out * 0.16;
        let a1 = to - out * 0.08;
        let corner = |t: f32, c: usize| {
            let w = 0.15 + (0.08 - 0.15) * t;
            let p = a0.lerp(a1, t);
            match c {
                0 => p + side * (w / 2.0) + up * (w * 0.3),
                1 => p - side * (w / 2.0) + up * (w * 0.3),
                _ => p - up * (w * 0.6),
            }
        };
        for c in 0..3 {
            let (m, tr) = rod(corner(0.0, c), corner(1.0, c), 0.013);
            add_to(commands, model, m, &arm_m, tr);
        }
        const BAYS: usize = 6;
        for i in 0..=BAYS {
            let t = i as f32 / BAYS as f32;
            for c in 0..3 {
                let (m, tr) = rod(corner(t, c), corner(t, (c + 1) % 3), 0.007);
                add_to(commands, model, m, &black, tr);
            }
            if i < BAYS {
                let t2 = (i + 1) as f32 / BAYS as f32;
                for c in 0..3 {
                    let (p, q) = if i % 2 == 1 { (c, (c + 1) % 3) } else { ((c + 1) % 3, c) };
                    let (m, tr) = rod(corner(t, p), corner(t2, q), 0.006);
                    add_to(commands, model, m, &brace_m, tr);
                }
            }
        }
        // its root faired, a trim stripe over it; a clamp where it runs
        // through the die's corner; a feed line under it; the block's collar
        let f = a0 + out * 0.04 - up * 0.02;
        add_to(commands, model, Mesh::from(Cuboid::new(0.17, 0.16, 0.2)), &arm_m, face(f));
        add_to(commands, model, Mesh::from(Cuboid::new(0.172, 0.03, 0.12)), &trim, face(f + up * 0.07));
        {
            let t = (v - a0).dot(out) / (a1 - a0).dot(out);
            let w = 0.15 + (0.08 - 0.15) * t + 0.04;
            add_to(commands, model, Mesh::from(Cuboid::new(w, w * 0.95, 0.06)), &dark, face(a0.lerp(a1, t) - up * (w * 0.12)));
        }
        let (m, tr) = rod(corner(0.0, 2) - up * 0.03, corner(1.0, 2) - up * 0.03, 0.011);
        add_to(commands, model, m, &black, tr);
        let (m, tr) = rod(to - out * 0.08, to, 0.065);
        add_to(commands, model, m, &dark, tr);

        // the block: its housing, a trim band round it, dark corner posts,
        // and a thruster on each face but the arm's
        let c = to + out * 0.08;
        let block = commands.spawn((face(c).looking_to(g(-out), g(up)), Visibility::Inherited)).id();
        commands.entity(model).add_child(block);
        // (in the block's frame: +Z out, +Y up)
        add_to(commands, block, Mesh::from(Cuboid::new(0.2, 0.2, 0.2)), &hull, Transform::default());
        add_to(commands, block, Mesh::from(Cuboid::new(0.206, 0.04, 0.206)), &trim, Transform::default());
        for (x, z) in [(-1.0f32, -1.0f32), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            add_to(commands, block, Mesh::from(Cuboid::new(0.03, 0.21, 0.03)), &dark, Transform::from_xyz(x * 0.1, 0.0, z * 0.1));
        }
        let nozzle = crate::ship_model::lathe(&(0..=8).map(|i| { let t = i as f32 / 8.0; (0.016 + 0.026 * t * t, t * 0.07) }).collect::<Vec<_>>(), 16);
        let block_rot = Transform::from_translation(g(c)).looking_to(g(-out), g(up)).rotation;
        for d in [Vec3::Z, Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
            let q = Quat::from_rotation_arc(Vec3::Z, d);
            add_to(commands, block, Mesh::from(Cylinder::new(0.045, 0.02)), &dark, Transform::from_translation(d * 0.105).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)));
            add_to(commands, block, nozzle.clone(), &steel, Transform::from_translation(d * 0.11).with_rotation(q));
            // (where its flame starts, and which way, in the drone's frame)
            let tip = g(c) + block_rot * (d * 0.18);
            let dir = block_rot * d;
            if d == Vec3::Y { plumes.push((tip, dir)) } else { jets.push((tip, dir)) }
        }
    }
    let _ = PI;

    let PodUse::Live(drone) = use_ else { return };
    let puff = meshes.add(crate::ship_model::puff());
    let flame_mat = crate::ship_model::flame_material(materials);
    for (p, d) in plumes {
        let e = commands
            .spawn((Mesh3d(puff.clone()), MeshMaterial3d(flame_mat.clone()), Transform::from_translation(p).with_rotation(Quat::from_rotation_arc(Vec3::Z, d)), Visibility::Hidden, NotShadowCaster, DronePlume(drone)))
            .id();
        commands.entity(model).add_child(e);
    }
    for (p, d) in jets {
        let e = commands
            .spawn((Mesh3d(puff.clone()), MeshMaterial3d(flame_mat.clone()), Transform::from_translation(p).with_rotation(Quat::from_rotation_arc(Vec3::Z, d)), Visibility::Hidden, NotShadowCaster, DronePuff(drone, d)))
            .id();
        commands.entity(model).add_child(e);
    }
}

/// A puff of dust (or a bit of grit) kicked up from under a mining
/// drone: which drone, where it started (in the drone's steady frame, its
/// Y up from the ground), how it drifts, when it was kicked up (real s),
/// how long it lasts and how big it grows, its colour and opacity.
#[derive(Component)]
pub struct DustPuff {
    drone: usize,
    from: Vec3,
    drift: Vec3,
    born: f32,
    life: f32,
    size: (f32, f32),
    colour: [f32; 3],
    alpha: f32,
    material: Handle<StandardMaterial>,
}

/// how often a burst of dust is kicked up, real s
const DUST_EVERY: f32 = 0.05;

/// Dust blasted up from the rock under each mining drone: a thick cloud
/// billowing out and up round it, churning, dark with the rock's dust (or
/// bright with ice), and grit thrown out fast; each puff spreading and
/// fading.
#[allow(clippy::too_many_arguments)]
pub fn dust(
    mut commands: Commands,
    time: Res<Time>,
    ship: Res<Ship>,
    model: Res<SystemModel>,
    drones: Res<Drones>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut puffs: Query<(Entity, &DustPuff, &mut Transform)>,
    mut next: Local<f32>,
    mut seed: Local<u64>,
    mut shapes: Local<Option<(Handle<Mesh>, Handle<Mesh>)>>,
) {
    let now = time.elapsed_secs();
    let ground = -(SHIELD_Z + HOVER as f32);
    let (ball, grit) = shapes.get_or_insert_with(|| (meshes.add(Sphere::new(1.0).mesh().uv(24, 14)), meshes.add(Cuboid::new(1.0, 1.0, 1.0)))).clone();
    if now >= *next {
        *next = now + DUST_EVERY;
        for (i, u) in drones.units.iter().enumerate() {
            let Job::Mine(b) = u.job else { continue };
            if u.phase != Phase::Working || b >= model.bodies.len() {
                continue;
            }
            // (the dust the rock's own: bright ice, black carbonaceous,
            // grey metal, brown stone)
            use crate::galaxy::Look;
            let (dust, grit_c) = match model.bodies[b].look {
                Some(Look::Ice) => ([0.82, 0.86, 0.9], [0.9, 0.93, 0.97]),
                Some(Look::Carbonaceous) => ([0.13, 0.12, 0.11], [0.05, 0.05, 0.05]),
                Some(Look::Metallic) => ([0.48, 0.48, 0.5], [0.7, 0.7, 0.74]),
                _ => ([0.36, 0.32, 0.28], [0.18, 0.16, 0.14]),
            };
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407 + i as u64);
            let mut rng = crate::rng::Rng::new(*seed);
            let mut r = |a: f64, b: f64| rng.range(a, b) as f32;
            // the cloud: three puffs a burst
            for _ in 0..3 {
                let a = r(0.0, std::f64::consts::TAU);
                let out = Vec3::new(a.cos(), 0.0, a.sin());
                let shade = r(0.75, 1.1);
                let base = dust;
                let colour = [base[0] * shade, base[1] * shade, base[2] * shade];
                let material = materials.add(StandardMaterial { base_color: Color::srgba(colour[0], colour[1], colour[2], 0.0), alpha_mode: AlphaMode::Blend, perceptual_roughness: 1.0, ..default() });
                commands.spawn((
                    Mesh3d(ball.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_scale(Vec3::ZERO),
                    NotShadowCaster,
                    // (low on the rock, spreading out along it, hardly
                    // rising: the drone hovers clear above it)
                    DustPuff {
                        drone: i,
                        from: out * r(0.3, 1.2) + Vec3::Y * (ground - 0.6),
                        drift: out * r(1.8, 4.5) + Vec3::Y * r(0.0, 0.25),
                        born: now,
                        life: r(3.0, 5.0),
                        size: (r(0.4, 0.8), r(1.6, 2.8)),
                        colour,
                        alpha: r(0.4, 0.6),
                        material,
                    },
                    crate::world::SystemEntity,
                ));
            }
            // grit, thrown out fast and low
            let a = r(0.0, std::f64::consts::TAU);
            let out = Vec3::new(a.cos(), 0.0, a.sin());
            let colour = grit_c;
            let material = materials.add(StandardMaterial { base_color: Color::srgb(colour[0], colour[1], colour[2]), alpha_mode: AlphaMode::Blend, ..default() });
            let s = r(0.06, 0.16);
            commands.spawn((
                Mesh3d(grit.clone()),
                MeshMaterial3d(material.clone()),
                Transform::from_scale(Vec3::ZERO),
                NotShadowCaster,
                DustPuff { drone: i, from: out * 0.4 + Vec3::Y * (ground + 0.1), drift: out * r(5.0, 9.0) + Vec3::Y * r(0.5, 3.0), born: now, life: r(1.2, 2.0), size: (s, s), colour, alpha: 1.0, material },
                crate::world::SystemEntity,
            ));
        }
    }
    for (e, p, mut tr) in puffs.iter_mut() {
        let age = now - p.born;
        let Some(u) = drones.units.get(p.drone).filter(|u| u.out() && age < p.life) else {
            commands.entity(e).despawn();
            continue;
        };
        let k = age / p.life;
        // billowing out, slowing as it spreads, churning
        let spread = 1.0 - (1.0 - k).powi(2);
        let churn = Quat::from_rotation_y(age * 0.6 * if p.drone % 2 == 0 { 1.0 } else { -1.0 });
        tr.translation = (u.pos - ship.pos).as_vec3() + u.view * (p.from + churn * p.drift * spread * p.life * 0.6);
        tr.scale = Vec3::splat(p.size.0 + (p.size.1 - p.size.0) * k.sqrt());
        tr.rotation = Quat::from_rotation_x(age * 3.0) * Quat::from_rotation_z(age * 2.0);
        // in fast, out slowly
        let a = p.alpha * (k / 0.08).min(1.0) * (1.0 - k).powf(1.5);
        if let Some(mut m) = materials.get_mut(&p.material) {
            m.base_color = Color::srgba(p.colour[0], p.colour[1], p.colour[2], a);
        }
    }
}

/// The drone keeps this many radii from an asteroid's centre while it
/// flies round it (its lumps reach some 1.3), and comes down vertically
/// from there.
pub(crate) const CLEAR_RADII: f64 = 1.45;
/// the share of a flight spent coming down to the ground (or going up
/// from it), on the descent engine
const VERTICAL: f64 = 0.25;

/// `a` turned toward `b` by `k` (0..1) of the angle between them, round
/// the shorter way.
/// A drone's attitude: its tower (-Z) along `face`, and, given, its side
/// (+Y) toward `side`.
fn pose(face: DVec3, side: Option<DVec3>) -> Quat {
    match side {
        Some(side) => {
            let z = -face.normalize_or(DVec3::NEG_Z).as_vec3();
            let x = side.as_vec3().cross(z).normalize_or(Vec3::X);
            Quat::from_mat3(&Mat3::from_cols(x, z.cross(x), z))
        }
        None => Quat::from_rotation_arc(Vec3::NEG_Z, face.normalize_or(DVec3::NEG_Z).as_vec3()),
    }
}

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
pub(crate) fn route(far: DVec3, low: DVec3, clear: f64, k: f64, up: bool) -> DVec3 {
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
pub(crate) fn route_len(far: DVec3, low: DVec3, clear: f64) -> f64 {
    let r = clear.max(low.length());
    far.angle_between(low) * r + (far.length() - r).abs() + (r - low.length())
}


#[cfg(test)]
mod tests {
    use super::*;

    /// A drone docked at an object's port sits in its cradle as one does
    /// in a ship's: as far off the hull, turned to the cradle's arms.
    #[test]
    fn docks_in_an_objects_cradle() {
        use crate::objects::{ObjKind, ObjTrack, port_frame};
        for kind in [ObjKind::Surveillance, ObjKind::Relay, ObjKind::Telescope] {
            let rot = DQuat::from_euler(EulerRot::YXZ, 0.7, -0.4, 1.9);
            let o = ObjTrack { id: 1, kind, name: String::new(), parent: 0, pos: DVec3::new(100.0, -20.0, 5.0), vel: DVec3::ZERO, rot, owner: 0, hull: 1.0 };
            let (pp, out, side) = port_of(&o);
            let dock = pp + out * CRADLE_DROP as f64;
            let drone = pose(-out, Some(side));
            // the cradle, in the system's frame
            let frame = port_frame(kind, o.id);
            let cradle_at = o.pos + rot * frame.translation.as_dvec3();
            let cradle_rot = rot.as_quat() * frame.rotation;
            // as on a ship: the drone its CRADLE_DROP out from the cradle,
            // turned as the cradle is
            assert!((dock - (cradle_at + (cradle_rot * Vec3::Z).as_dvec3() * CRADLE_DROP as f64)).length() < 1e-4);
            assert!(drone.angle_between(cradle_rot) < 1e-3, "{kind:?}: {}", drone.angle_between(cradle_rot));
        }
        // and a ship's: the mount and the cradle the same way
        let class = crate::ships::start_class();
        let Design::Modular(f) = &CLASSES[class].design;
        let slot = 0;
        let (at, q) = mount(class, slot);
        let c = cradle_mount(f, slot);
        assert!((at - (c.translation + c.rotation * Vec3::Z * CRADLE_DROP)).length() < 1e-4);
        assert!(q.angle_between(c.rotation) < 1e-3);
    }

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
