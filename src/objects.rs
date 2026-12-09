//! Man-made objects in space: surveillance satellites, long-distance
//! communication arrays and spy telescopes, each in orbit round a moon or
//! an asteroid, each belonging to a faction. They can be targeted, shot
//! at and destroyed, and each has a drone docking port: a drone sent to it
//! can repair it, hack it (it goes over to another faction) or download
//! its data. The missions send the player to do all of that (missions.rs).
//!
//! Each system's objects are generated from its seed, the same every
//! time; what has happened to them (their hulls, who holds them, which are
//! gone) is kept in `Objects`, and saved.

use crate::factions::{FACTIONS, PIRATES};
use crate::player::Ship;
use crate::rng::Rng;
use crate::world::{BodyKind, SystemEntity, SystemModel};
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::math::{DQuat, DVec3};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

/// objects' ids among the things that can be targeted (a system's `k`th
/// is OBJECT_IDS + system * 8 + k)
pub const OBJECT_IDS: u32 = 0xD000_0000;
/// the most a system has
pub const PER_SYSTEM: usize = 6;

pub fn is_object(id: u32) -> bool {
    (OBJECT_IDS..crate::weapons::CRATE_IDS).contains(&id)
}

/// the system an object is in
pub fn system_of(id: u32) -> usize {
    ((id - OBJECT_IDS) / 8) as usize
}

/// What an object is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum ObjKind {
    /// a camera on a small bus, looking down at what it orbits
    Surveillance,
    /// a big dish on a truss, talking to the other systems
    Relay,
    /// a long tube, a telescope turned on what goes on below
    Telescope,
}

impl ObjKind {
    pub fn name(self) -> &'static str {
        match self {
            ObjKind::Surveillance => "surveillance satellite",
            ObjKind::Relay => "long-distance communication array",
            ObjKind::Telescope => "spy telescope",
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            ObjKind::Surveillance => "SURV",
            ObjKind::Relay => "LDCA",
            ObjKind::Telescope => "SPYT",
        }
    }

    /// how big it is across, m (the target view, the hit radius)
    pub fn size(self) -> f32 {
        match self {
            ObjKind::Surveillance => 12.0,
            ObjKind::Relay => 30.0,
            ObjKind::Telescope => 20.0,
        }
    }

    /// how much a hit takes off it, against a ship's hull: the bigger,
    /// the sturdier
    pub fn strength(self) -> f32 {
        match self {
            ObjKind::Surveillance => 40.0,
            ObjKind::Relay => 110.0,
            ObjKind::Telescope => 75.0,
        }
    }

    /// its drone docking port, in its own frame (-Y down to what it
    /// orbits), and the way out of it
    pub fn port(self) -> (Vec3, Vec3) {
        match self {
            ObjKind::Surveillance => (Vec3::new(0.0, 0.0, 1.75), Vec3::Z),
            ObjKind::Relay => (Vec3::new(0.0, 0.0, 2.6), Vec3::Z),
            ObjKind::Telescope => (Vec3::new(0.0, 4.4, 1.55), Vec3::Z),
        }
    }
}

/// An object as generated: what, round which body, how, whose.
#[derive(Clone, Debug)]
pub struct Spec {
    pub id: u32,
    pub kind: ObjKind,
    pub name: String,
    /// the body it orbits, and its orbit round it
    pub parent: usize,
    pub radius: f64,
    pub omega: f64,
    pub phase: f64,
    pub tilt: DQuat,
    /// the faction it was built by
    pub builder: u8,
}

impl Spec {
    /// the system it is in
    pub fn id_system(&self) -> usize {
        system_of(self.id)
    }
}

/// What has become of an object: its hull, who holds it now (hacked), gone.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct ObjState {
    pub hull: f32,
    pub owner: Option<u8>,
    pub destroyed: bool,
}

impl Default for ObjState {
    fn default() -> Self {
        ObjState { hull: 1.0, owner: None, destroyed: false }
    }
}

/// What has become of the objects, by id (those never touched aren't
/// in it).
#[derive(Resource, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Objects {
    pub state: std::collections::HashMap<u32, ObjState>,
}

impl Objects {
    pub fn get(&self, id: u32) -> ObjState {
        self.state.get(&id).copied().unwrap_or_default()
    }

    pub fn get_mut(&mut self, id: u32) -> &mut ObjState {
        self.state.entry(id).or_default()
    }

    /// who holds it now
    pub fn owner(&self, s: &Spec) -> u8 {
        self.get(s.id).owner.unwrap_or(s.builder)
    }
}

/// Factions that build objects: all but the pirates.
fn builders() -> Vec<u8> {
    (0..FACTIONS.len() as u8).filter(|&f| f != PIRATES).collect()
}

/// The objects of the system `model` is of: a few, round its moons and
/// asteroids, built by the factions with stations there (or any).
pub fn generate(model: &SystemModel) -> Vec<Spec> {
    let mut rng = Rng::new(crate::rng::hash2(model.bodies[0].seed, 0x0B1E_C7 ^ model.index as u64));
    let homes: Vec<usize> = (0..model.bodies.len()).filter(|&i| matches!(model.bodies[i].kind, BodyKind::Moon | BodyKind::Asteroid)).collect();
    if homes.is_empty() {
        return Vec::new();
    }
    // who builds them here: the factions holding its stations, mostly
    let local: Vec<u8> = model.info.stations.iter().filter_map(crate::factions::station_owner).filter(|&f| f != PIRATES).collect();
    let all = builders();
    let n = (rng.int(1, 4) as usize).min(PER_SYSTEM).min(homes.len() * 2);
    let mut out = Vec::new();
    for k in 0..n {
        let parent = *rng.pick(&homes);
        let b = &model.bodies[parent];
        let kind = *rng.pick(&[ObjKind::Surveillance, ObjKind::Surveillance, ObjKind::Relay, ObjKind::Telescope]);
        // low over it: a moon's a few hundred km up, a rock's a few km
        let radius = b.radius * rng.range(1.15, 1.35) + rng.range(2_000.0, 6_000.0);
        let omega = if b.mu > 0.0 { (b.mu / radius.powi(3)).sqrt() } else { 2e-4 };
        let tilt = b.equator * DQuat::from_rotation_x(rng.range(-0.7, 0.7)) * DQuat::from_rotation_y(rng.range(0.0, std::f64::consts::TAU));
        let builder = if !local.is_empty() && rng.f64() < 0.75 { *rng.pick(&local) } else { *rng.pick(&all) };
        let id = OBJECT_IDS + model.index as u32 * 8 + k as u32;
        let name = format!("{}-{}{:02}", kind.prefix(), FACTIONS[builder as usize].tag, rng.int(1, 99));
        out.push(Spec { id, kind, name, parent, radius, omega, phase: rng.range(0.0, std::f64::consts::TAU), tilt, builder });
    }
    out
}

/// Where object `s` is at time `t`, how it moves, and how it lies (its
/// -Y down to what it orbits, its Z along its way).
pub fn state(model: &SystemModel, s: &Spec, t: f64) -> (DVec3, DVec3, DQuat) {
    let (pp, pv) = model.state(s.parent, t);
    let a = s.phase + s.omega * t;
    let out = s.tilt * DVec3::new(a.cos(), 0.0, -a.sin());
    let along = s.tilt * DVec3::new(-a.sin(), 0.0, -a.cos());
    let pos = pp + out * s.radius;
    let vel = pv + along * (s.radius * s.omega);
    let x = along.cross(out).normalize_or(DVec3::X);
    let rot = DQuat::from_mat3(&bevy::math::DMat3::from_cols(x, out, along));
    (pos, vel, rot)
}

/// An object in the player's system, as the targeting computer sees it.
#[derive(Clone, Debug)]
pub struct ObjTrack {
    pub id: u32,
    pub kind: ObjKind,
    pub name: String,
    pub parent: usize,
    pub pos: DVec3,
    pub vel: DVec3,
    pub rot: DQuat,
    pub owner: u8,
    pub hull: f32,
}

/// The objects of the system the player is in, and their models and
/// labels.
#[derive(Resource, Default)]
pub struct Here {
    pub sys: Option<usize>,
    pub specs: Vec<Spec>,
    models: Vec<(u32, Entity)>,
}

#[derive(Component)]
pub struct ObjModel(pub u32);
#[derive(Component)]
pub struct ObjLabel(pub u32);
/// a blinking light on an object
#[derive(Component)]
pub struct ObjBeacon;

/// Keep the objects of the system up to date: generated (and their models
/// built) on coming into it, and the ship's list of those still there,
/// where they are now.
#[allow(clippy::too_many_arguments)]
pub fn track(
    mut commands: Commands,
    model: Res<SystemModel>,
    clock: Res<crate::player::SimClock>,
    objects: Res<Objects>,
    mut here: ResMut<Here>,
    mut ship: ResMut<Ship>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if here.sys != Some(model.index) {
        // (the old system's models went with its other things)
        here.sys = Some(model.index);
        here.specs = generate(&model);
        remember(&here.specs);
        here.models.clear();
        for s in here.specs.clone() {
            let e = commands.spawn((Transform::default(), Visibility::Hidden, ObjModel(s.id), SystemEntity)).id();
            build(&mut commands, e, &mut meshes, &mut materials, &mut images, s.kind);
            here.models.push((s.id, e));
        }
    }
    let t = clock.t;
    ship.objects = here
        .specs
        .iter()
        .filter(|s| !objects.get(s.id).destroyed)
        .map(|s| {
            let (pos, vel, rot) = state(&model, s, t);
            ObjTrack { id: s.id, kind: s.kind, name: s.name.clone(), parent: s.parent, pos, vel, rot, owner: objects.owner(s), hull: objects.get(s.id).hull }
        })
        .collect();
    if ship.target_ship.is_some_and(|id| is_object(id) && !ship.objects.iter().any(|o| o.id == id)) {
        ship.target_ship = None;
    }
}

/// Put the models where the objects are (hidden when gone), their lights
/// blinking, and label them on screen.
#[allow(clippy::type_complexity)]
pub fn place(
    mut commands: Commands,
    ship: Res<Ship>,
    time: Res<Time>,
    mut models: Query<(&ObjModel, &mut Transform, &mut Visibility), Without<ObjBeacon>>,
    mut beacons: Query<&mut Visibility, (With<ObjBeacon>, Without<ObjModel>)>,
    mut labels: Query<(Entity, &ObjLabel, &mut Text, &mut Node, &mut TextColor)>,
    camera: Single<(&Camera, &GlobalTransform), With<crate::player::ShipCamera>>,
    hud: Single<Entity, With<crate::hud::HudRoot>>,
    missions: Res<crate::missions::Missions>,
) {
    for (m, mut tr, mut vis) in models.iter_mut() {
        match ship.objects.iter().find(|o| o.id == m.0) {
            Some(o) => {
                tr.translation = (o.pos - ship.pos).as_vec3();
                tr.rotation = o.rot.as_quat();
                *vis = Visibility::Inherited;
            }
            None => *vis = Visibility::Hidden,
        }
    }
    let on = (time.elapsed_secs() * 1.2).fract() < 0.12;
    for mut v in beacons.iter_mut() {
        *v = if on { Visibility::Inherited } else { Visibility::Hidden };
    }
    let (cam, cam_gt) = *camera;
    let mut have = std::collections::HashSet::new();
    for (e, l, mut text, mut node, mut colour) in labels.iter_mut() {
        let Some(o) = ship.objects.iter().find(|o| o.id == l.0) else {
            commands.entity(e).despawn();
            continue;
        };
        have.insert(l.0);
        let rel = o.pos - ship.pos;
        let d = rel.length();
        let targeted = ship.target_ship == Some(o.id);
        // a mission's object stands out
        let wanted = missions.active.iter().any(|m| m.object() == Some(o.id));
        colour.0 = if targeted {
            Color::srgb(1.0, 0.8, 0.4)
        } else if wanted {
            crate::player::MISSION_BLUE
        } else {
            Color::srgb(0.85, 0.75, 1.0)
        };
        let from_cam = rel - cam_gt.translation().as_dvec3();
        match cam.world_to_viewport(cam_gt, rel.as_vec3()) {
            Ok(v) if (targeted || wanted || d < crate::npc::SENSOR_RANGE) && from_cam.as_vec3().dot(cam_gt.forward().as_vec3()) > 0.0 => {
                node.display = Display::Flex;
                node.left = Val::Px(v.x + 10.0);
                node.top = Val::Px(v.y + 6.0);
                text.0 = format!("{} ({})  {}", o.name, FACTIONS[o.owner as usize].tag, crate::hud::fmt_dist(d));
            }
            _ => node.display = Display::None,
        }
    }
    for o in &ship.objects {
        if !have.contains(&o.id) {
            let e = commands
                .spawn((
                    Text::new(""),
                    TextFont::from_font_size(12.0),
                    TextColor(Color::srgb(0.85, 0.75, 1.0)),
                    Node { position_type: PositionType::Absolute, display: Display::None, ..default() },
                    ObjLabel(o.id),
                ))
                .id();
            commands.entity(*hud).add_child(e);
        }
    }
}

/// Take the hits on the objects off their hulls (weapons.rs leaves them
/// on the ship): one brought down breaks up in a blast. The faction
/// holding it takes it ill when the player fires on it, and worse when it
/// destroys it.
pub fn damage(mut fx: crate::weapons::Fx, clock: Res<crate::player::SimClock>, mut objects: ResMut<Objects>, mut ship: ResMut<Ship>, here: Res<Here>, mut msg: ResMut<crate::player::Message>) {
    let t = clock.t;
    for (id, share, mine) in std::mem::take(&mut ship.object_hits) {
        let Some(o) = ship.objects.iter().find(|o| o.id == id).cloned() else { continue };
        let Some(spec) = here.specs.iter().find(|s| s.id == id) else { continue };
        let owner = objects.owner(spec);
        let st = objects.get_mut(id);
        if st.destroyed {
            continue;
        }
        let was = st.hull;
        st.hull = (st.hull - share).max(0.0);
        if mine && was >= 0.999 {
            crate::factions::on_attack(&mut ship.standing, Some(owner));
        }
        if st.hull > 0.0 {
            if mine {
                msg.show(format!("Hit {}: hull {:.0}%.", o.name, st.hull * 100.0));
            }
            continue;
        }
        st.destroyed = true;
        fx.blast(o.pos, o.vel, t, o.kind.size() * 0.8, 0.7);
        msg.show(format!("{} destroyed.", o.name));
        if mine {
            crate::factions::on_kill(&mut ship.standing, Some(owner));
            ship.objects_destroyed.push(id);
        }
        if ship.target_ship == Some(id) {
            ship.target_ship = None;
        }
        if ship.lock == Some(id) {
            ship.lock = None;
        }
    }
}

/// an object's name, by its id (whatever system it is in)
pub fn name(id: u32) -> String {
    NAMES.lock().ok().and_then(|n| n.get(&id).cloned()).unwrap_or_else(|| "the object".into())
}

/// the names of the objects generated so far, by id (systems run on
/// several threads: one table for all); and the objects themselves
static NAMES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<u32, String>>> = std::sync::LazyLock::new(Default::default);
static SPECS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<u32, Spec>>> = std::sync::LazyLock::new(Default::default);

/// Remember `specs` (for `name`, `position`).
pub fn remember(specs: &[Spec]) {
    if let Ok(mut n) = NAMES.lock() {
        for s in specs {
            n.insert(s.id, s.name.clone());
        }
    }
    if let Ok(mut m) = SPECS.lock() {
        for s in specs {
            m.insert(s.id, s.clone());
        }
    }
}

/// Where object `id` of the system `model` is of is at `t`, and how it
/// moves (None: not of this system).
pub fn position(model: &SystemModel, id: u32, t: f64) -> Option<(DVec3, DVec3)> {
    if !is_object(id) || system_of(id) != model.index {
        return None;
    }
    let known = SPECS.lock().ok().and_then(|m| m.get(&id).cloned());
    let s = match known {
        Some(s) => s,
        None => {
            let all = generate(model);
            remember(&all);
            all.into_iter().find(|s| s.id == id)?
        }
    };
    let (p, v, _) = state(model, &s, t);
    Some((p, v))
}

/// See to the work the drones finished at the objects: a repaired one's
/// hull made good, a hacked one gone over to its new faction (the
/// missions read the same list after).
pub fn services(mut objects: ResMut<Objects>, ship: Res<Ship>) {
    for &(id, sv) in &ship.object_done {
        match sv {
            crate::drone::Service::Repair => objects.get_mut(id).hull = 1.0,
            crate::drone::Service::Hack(f) => objects.get_mut(id).owner = Some(f),
            crate::drone::Service::Download => {}
        }
    }
}

// ---------------------------------------------------------------- models

/// A dish: a shallow paraboloid of radius `r` and depth `depth`, opening
/// up +Y, its rim at y = depth.
fn dish(r: f32, depth: f32) -> Mesh {
    let (rings, segs) = (8u32, 32u32);
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut nrm: Vec<[f32; 3]> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let k = depth / (r * r);
    for i in 0..=rings {
        let rr = r * i as f32 / rings as f32;
        for j in 0..=segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU;
            let (s, c) = a.sin_cos();
            pos.push([rr * c, k * rr * rr, rr * s]);
            // the slope: d(y)/d(r) = 2 k r
            let n = Vec3::new(-2.0 * k * rr * c, 1.0, -2.0 * k * rr * s).normalize();
            nrm.push(n.into());
            uv.push([j as f32 / segs as f32, i as f32 / rings as f32]);
        }
    }
    let w = segs + 1;
    for i in 0..rings {
        for j in 0..segs {
            let a = i * w + j;
            idx.extend([a, a + w, a + 1, a + 1, a + w, a + w + 1]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

/// Build an object's model under `root`: its own frame, -Y down to what
/// it orbits, Z along its way.
pub fn build(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, kind: ObjKind) {
    let mat = |materials: &mut Assets<StandardMaterial>, c: Color, metal: f32, rough: f32| {
        materials.add(StandardMaterial { base_color: c, metallic: metal, perceptual_roughness: rough, double_sided: true, cull_mode: None, ..default() })
    };
    let foil = mat(materials, Color::srgb(0.85, 0.62, 0.22), 0.9, 0.35);
    let white = mat(materials, Color::srgb(0.62, 0.63, 0.66), 0.2, 0.55);
    let grey = mat(materials, Color::srgb(0.35, 0.36, 0.38), 0.6, 0.45);
    let dark = mat(materials, Color::srgb(0.04, 0.04, 0.05), 0.2, 0.2);
    let cells = materials.add(StandardMaterial {
        base_color: Color::srgb(0.5, 0.55, 0.75),
        base_color_texture: Some(images.add(crate::textures::solar_cells())),
        metallic: 0.3,
        perceptual_roughness: 0.35,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let red = materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.1, 0.05), emissive: LinearRgba::rgb(40.0, 2.0, 1.0), unlit: true, ..default() });
    let mut part = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(root).add_child(e);
    };
    let beacon = |commands: &mut Commands, meshes: &mut Assets<Mesh>, at: Vec3| {
        let e = commands.spawn((Mesh3d(meshes.add(Sphere::new(0.18))), MeshMaterial3d(red.clone()), Transform::from_translation(at), NotShadowCaster, ObjBeacon, Visibility::Hidden)).id();
        commands.entity(root).add_child(e);
    };
    // the docking port: a collar and a ring round it
    let (port, _) = kind.port();
    let port_tr = Transform::from_translation(port - Vec3::Z * 0.25).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2));
    part(commands, Cylinder::new(0.55, 0.5).into(), &grey, port_tr);
    part(commands, Torus::new(0.45, 0.62).into(), &white, Transform::from_translation(port).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
    match kind {
        ObjKind::Surveillance => {
            // the bus, in foil; wings either side; the camera looking down
            part(commands, Cuboid::new(1.8, 1.8, 3.0).into(), &foil, Transform::default());
            for s in [-1.0f32, 1.0] {
                part(commands, Cylinder::new(0.06, 1.2).into(), &grey, Transform::from_xyz(s * 1.5, 0.0, 0.0).with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)));
                part(commands, Cuboid::new(4.5, 0.05, 1.6).into(), &cells, Transform::from_xyz(s * 4.3, 0.0, 0.0));
            }
            part(commands, Cylinder::new(0.45, 1.4).into(), &white, Transform::from_xyz(0.0, -1.5, 0.3));
            part(commands, Cylinder::new(0.38, 0.05).into(), &dark, Transform::from_xyz(0.0, -2.22, 0.3));
            part(commands, dish(0.7, 0.2), &white, Transform::from_xyz(0.0, 0.95, -0.8));
            beacon(commands, meshes, Vec3::new(0.0, 1.0, 1.3));
        }
        ObjKind::Relay => {
            // a long truss across, a big dish on it turned away from what
            // it orbits (to the other systems), smaller ones at its ends,
            // and broad wings
            part(commands, Cylinder::new(1.4, 4.0).into(), &white, Transform::from_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)));
            for (y, z) in [(0.5f32, 0.5f32), (-0.5, 0.5), (0.0, -0.5)] {
                part(commands, Cuboid::new(26.0, 0.12, 0.12).into(), &grey, Transform::from_xyz(0.0, y, z));
            }
            for x in [-12.0f32, -6.0, 6.0, 12.0] {
                part(commands, Cuboid::new(0.1, 1.1, 1.1).into(), &grey, Transform::from_xyz(x, 0.0, 0.0));
            }
            part(commands, Cylinder::new(0.15, 3.0).into(), &grey, Transform::from_xyz(0.0, 2.2, 0.0));
            part(commands, dish(6.0, 1.6), &white, Transform::from_xyz(0.0, 3.4, 0.0));
            part(commands, Cylinder::new(0.08, 2.6).into(), &grey, Transform::from_xyz(0.0, 6.0, 0.0));
            for s in [-1.0f32, 1.0] {
                part(commands, dish(1.6, 0.45), &white, Transform::from_xyz(s * 13.0, 0.8, 0.0).with_rotation(Quat::from_rotation_z(-s * 0.6)));
                part(commands, Cuboid::new(8.0, 0.05, 3.2).into(), &cells, Transform::from_xyz(s * 9.0, -1.2, 0.0));
            }
            beacon(commands, meshes, Vec3::new(0.0, 7.4, 0.0));
            beacon(commands, meshes, Vec3::new(13.2, 0.0, 0.0));
        }
        ObjKind::Telescope => {
            // the tube, looking down, its sunshade cut aslant; the bus on
            // top with its wings
            part(commands, Cylinder::new(1.6, 12.0).into(), &white, Transform::from_xyz(0.0, -2.0, 0.0));
            part(commands, Cylinder::new(1.62, 0.3).into(), &grey, Transform::from_xyz(0.0, -7.6, 0.0));
            part(commands, Cylinder::new(1.45, 0.05).into(), &dark, Transform::from_xyz(0.0, -6.5, 0.0));
            part(commands, Cuboid::new(3.6, 0.05, 3.6).into(), &foil, Transform::from_xyz(0.0, -8.6, 0.6).with_rotation(Quat::from_rotation_x(0.5)));
            part(commands, Cuboid::new(2.6, 2.4, 2.6).into(), &foil, Transform::from_xyz(0.0, 5.2, 0.0));
            for s in [-1.0f32, 1.0] {
                part(commands, Cuboid::new(6.0, 0.05, 2.0).into(), &cells, Transform::from_xyz(s * 4.7, 5.2, 0.0));
            }
            part(commands, dish(0.8, 0.25), &white, Transform::from_xyz(0.0, 6.45, -0.6));
            beacon(commands, meshes, Vec3::new(0.0, 6.6, 1.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (lists the first systems' objects, to find one of each kind)
    #[test]
    #[ignore]
    fn dump_objects() {
        let g = crate::galaxy::generate_galaxy(crate::galaxy::GALAXY_SEED);
        for i in 0..12 {
            let m = SystemModel::new(&g, i);
            for s in generate(&m) {
                println!("{i} {} {:?} {} round {} ({:?}, r {:.0} km)", g.systems[i].name, s.kind, s.name, m.bodies[s.parent].name, m.bodies[s.parent].kind, s.radius / 1000.0);
            }
        }
    }

    /// Every system's objects are its own, the same each time, with ids
    /// that say which system.
    #[test]
    fn objects_stable() {
        let g = crate::galaxy::generate_galaxy(crate::galaxy::GALAXY_SEED);
        let m = SystemModel::new(&g, g.start);
        let a: Vec<u32> = generate(&m).iter().map(|s| s.id).collect();
        let b: Vec<u32> = generate(&m).iter().map(|s| s.id).collect();
        assert_eq!(a, b);
        assert!(a.iter().all(|&id| is_object(id) && system_of(id) == g.start));
    }
}
