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

}

/// Where an object's drone cradle sits, in its own frame: on its port,
/// turned as a ship's on its hull (out along +Z), so a drone docks into
/// it as it does at home.
pub fn port_frame(kind: ObjKind, id: u32) -> Transform {
    let (at, out) = port(kind, id);
    Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::NEG_Z, -out))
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
            build(&mut commands, e, &mut meshes, &mut materials, &mut images, s.kind, s.id);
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
        if st.hull < crate::weapons::HULL_GONE {
            st.hull = 0.0;
        }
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
pub(crate) fn dish(r: f32, depth: f32) -> Mesh {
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
pub fn build(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, kind: ObjKind, id: u32) {
    // the drones' docking port: a drone cradle as on a ship's hull (its
    // frame out along +Z, as a ship's: `port_frame`)
    let cradle = commands.spawn((port_frame(kind, id), Visibility::Inherited)).id();
    commands.entity(root).add_child(cradle);
    crate::drone::build_cradle(commands, cradle, meshes, materials, 1, None);
    let mats = kit_mats(materials, images);
    let mut k = Kit { commands: Some(commands), meshes: Some(meshes), root, mats, shape: None, frames: Vec::new() };
    modular(&mut k, kind, id);
}

/// What object `id` (of `kind`) is solid as, for collisions: the spheres
/// its parts fill, in its own frame (its drone cradle too); worked out
/// once, by building it dry.
pub fn shape(kind: ObjKind, id: u32) -> std::sync::Arc<Vec<(Vec3, f32)>> {
    static SHAPES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<u32, std::sync::Arc<Vec<(Vec3, f32)>>>>> = std::sync::LazyLock::new(Default::default);
    if let Some(s) = SHAPES.lock().ok().and_then(|m| m.get(&id).cloned()) {
        return s;
    }
    let mut k = Kit { commands: None, meshes: None, root: Entity::PLACEHOLDER, mats: std::array::from_fn(|_| Handle::default()), shape: Some(Vec::new()), frames: Vec::new() };
    modular(&mut k, kind, id);
    let mut v = k.shape.unwrap_or_default();
    // (the cradle on its port)
    v.push((port(kind, id).0 + Vec3::Z * 0.3, 0.7));
    let s = std::sync::Arc::new(v);
    if let Ok(mut m) = SHAPES.lock() {
        m.insert(id, s.clone());
    }
    s
}

/// The materials an object is built of, as `M` orders them.
fn kit_mats(materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) -> [Handle<StandardMaterial>; N_MATS] {
    let mat = |materials: &mut Assets<StandardMaterial>, c: Color, metal: f32, rough: f32| {
        materials.add(StandardMaterial { base_color: c, metallic: metal, perceptual_roughness: rough, double_sided: true, cull_mode: None, ..default() })
    };
    let cells = materials.add(StandardMaterial {
        base_color: Color::srgb(0.5, 0.55, 0.75),
        base_color_texture: Some(images.add(crate::textures::solar_cells())),
        metallic: 0.3,
        perceptual_roughness: 0.35,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    [
        mat(materials, Color::srgb(0.85, 0.62, 0.22), 0.9, 0.35),
        mat(materials, Color::srgb(0.62, 0.63, 0.66), 0.2, 0.55),
        mat(materials, Color::srgb(0.35, 0.36, 0.38), 0.6, 0.45),
        mat(materials, Color::srgb(0.04, 0.04, 0.05), 0.2, 0.2),
        cells,
        materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.1, 0.05), emissive: LinearRgba::rgb(40.0, 2.0, 1.0), unlit: true, ..default() }),
        mat(materials, Color::srgb(0.8, 0.84, 0.92), 1.0, 0.08),
        mat(materials, Color::srgb(1.0, 0.76, 0.3), 1.0, 0.15),
        mat(materials, Color::srgb(0.78, 0.72, 0.85), 0.8, 0.3),
        mat(materials, Color::srgb(0.86, 0.88, 0.9), 0.05, 0.8),
        mat(materials, Color::srgb(0.04, 0.07, 0.16), 0.9, 0.04),
    ]
}

/// An object's body (its bus): its shape, its half sizes and where it
/// sits in the object's frame (-Y down to what it orbits, Z along its
/// way), and its skin; all by its kind and id, each object its own.
#[derive(Clone, Copy)]
struct Plan {
    sides: u32,
    half: Vec3,
    at: Vec3,
    skin: M,
    seed: u64,
}

fn plan(kind: ObjKind, id: u32) -> Plan {
    let seed = (id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (kind as u64 + 1).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    let mut r = Rng::new(seed);
    // a box, a hexagonal or octagonal prism, or a drum
    let sides = *r.pick(&[4u32, 4, 6, 8, 24]);
    let (lo, hi) = match kind {
        ObjKind::Surveillance => (Vec3::new(0.9, 0.8, 1.1), Vec3::new(1.2, 1.1, 1.5)),
        ObjKind::Relay => (Vec3::new(1.3, 1.1, 1.3), Vec3::new(1.7, 1.5, 1.7)),
        ObjKind::Telescope => (Vec3::new(1.2, 1.0, 1.2), Vec3::new(1.5, 1.3, 1.5)),
    };
    let mut half = Vec3::new(r.range(lo.x as f64, hi.x as f64) as f32, r.range(lo.y as f64, hi.y as f64) as f32, r.range(lo.z as f64, hi.z as f64) as f32);
    if sides != 4 {
        half.z = half.x;
    }
    let at = if kind == ObjKind::Telescope { Vec3::new(0.0, 5.5, 0.0) } else { Vec3::ZERO };
    let skin = *r.pick(&[M::Foil, M::Foil, M::White, M::Grey]);
    Plan { sides, half, at, skin, seed }
}

/// An object's drone port, in its own frame: on its body's +Z face (on a
/// docking plate, out past the body's corners), and the way out of it.
pub fn port(kind: ObjKind, id: u32) -> (Vec3, Vec3) {
    let p = plan(kind, id);
    (p.at + Vec3::Z * (p.half.z + 0.12), Vec3::Z)
}

/// An object built of its parts: the body (its seams, a radiator, star
/// trackers, thruster blocks at its corners, whip antennas, the docking
/// plate and a beacon), then what its kind carries: a surveillance
/// satellite its cameras (and maybe a radar panel) and a dish, a relay a
/// truss with a big dish and smaller ones, a telescope its long tube and
/// sunshade; and its solar wings.
fn modular(k: &mut Kit, kind: ObjKind, id: u32) {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let p = plan(kind, id);
    let mut r = Rng::new(p.seed ^ 0x51DE);
    let (h, c) = (p.half, p.at);
    // ---- the body
    let body_mesh = |sides: u32, r: f32, len: f32| -> Mesh { Cylinder::new(r, len).mesh().resolution(sides).build() };
    // (the face out along +Z, and the body's reach across)
    let face_z = if p.sides == 4 { h.z } else { h.x * (PI / p.sides as f32).cos() };
    if p.sides == 4 {
        k.p(bx(h.x * 2.0, h.y * 2.0, h.z * 2.0), p.skin, Transform::from_translation(c));
        // seams round it, and the frame's edges
        for y in [-0.45f32, 0.0, 0.45] {
            k.p(bx(h.x * 2.0 + 0.03, 0.05, h.z * 2.0 + 0.03), M::Grey, Transform::from_translation(c + Vec3::Y * h.y * y));
        }
        for (sx, sz) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            k.p(bx(0.07, h.y * 2.0 + 0.04, 0.07), M::Grey, Transform::from_translation(c + Vec3::new(sx * h.x, 0.0, sz * h.z)));
        }
    } else {
        let turn = Quat::from_rotation_y(PI / p.sides as f32);
        k.p(body_mesh(p.sides, h.x, h.y * 2.0), p.skin, Transform::from_translation(c).with_rotation(turn));
        for y in [-1.0f32, 1.0] {
            k.p(body_mesh(p.sides, h.x * 1.03, 0.08), M::Grey, Transform::from_translation(c + Vec3::Y * y * h.y).with_rotation(turn));
        }
        k.p(body_mesh(p.sides, h.x * 1.02, 0.05), M::Grey, Transform::from_translation(c).with_rotation(turn));
    }
    // the docking plate under the cradle
    let plate_from = face_z - 0.03;
    let plate_to = h.z + 0.12;
    k.p(bx(1.3, 1.3, plate_to - plate_from), M::Grey, Transform::from_translation(c + Vec3::Z * (plate_from + plate_to) * 0.5));
    // a radiator on the back face, ribbed
    let back = -face_z - 0.03;
    let (rw, rh) = (h.x * 1.5, h.y * 1.4);
    k.p(bx(rw, rh, 0.04), M::Radiator, Transform::from_translation(c + Vec3::Z * back));
    for i in 0..5 {
        let x = -rw * 0.4 + i as f32 * rw * 0.2;
        k.p(bx(0.04, rh, 0.05), M::Grey, Transform::from_translation(c + Vec3::new(x, 0.0, back - 0.03)));
    }
    // star trackers on the top's back corners, looking up and out
    for sx in [-1.0f32, 1.0] {
        let at = c + Vec3::new(sx * h.x * 0.55, h.y, -face_z * 0.55);
        let dir = Vec3::new(sx * 0.35, 1.0, -0.45).normalize();
        k.tube(at, dir, 0.11, 0.32, M::Dark);
        k.p(ConicalFrustum { radius_top: 0.2, radius_bottom: 0.12, height: 0.22 }.mesh().build(), M::White, Transform::from_translation(at + dir * 0.42).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)));
    }
    // thruster blocks at the lower corners, a nozzle each way out
    for (sx, sz) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
        let at = c + Vec3::new(sx * h.x * 0.85, -h.y * 0.85, sz * face_z * 0.85);
        k.p(bx(0.22, 0.18, 0.22), M::Grey, Transform::from_translation(at));
        for out in [Vec3::new(sx, 0.0, 0.0), Vec3::new(0.0, 0.0, sz), Vec3::NEG_Y] {
            k.p(ConicalFrustum { radius_top: 0.03, radius_bottom: 0.07, height: 0.14 }.mesh().build(), M::Dark, Transform::from_translation(at + out * 0.16).with_rotation(Quat::from_rotation_arc(Vec3::Y, -out)));
        }
    }
    // whip antennas off the top
    for _ in 0..r.int(1, 3) {
        let a = r.range(0.0, TAU as f64) as f32;
        let foot = c + Vec3::new(a.cos() * h.x * 0.6, h.y, a.sin() * face_z * 0.4);
        let tip = foot + Vec3::new(a.cos() * 0.4, 1.0, a.sin() * 0.3).normalize() * r.range(1.0, 2.4) as f32;
        k.p(cyl(0.06, 0.12), M::Grey, Transform::from_translation(foot));
        k.rod(foot, tip, 0.018, M::White);
        k.p(Sphere::new(0.04).into(), M::Grey, Transform::from_translation(tip));
    }
    k.beacon(c + Vec3::new(0.0, h.y + 0.15, face_z * 0.5));

    // ---- what it carries
    match kind {
        ObjKind::Surveillance => {
            // its cameras, looking down
            let n = r.int(1, 2);
            for i in 0..n {
                let x = if n == 1 { 0.0 } else { (i as f32 - 0.5) * h.x * 0.9 };
                let dir = Vec3::new(x * 0.08, -1.0, r.range(-0.15, 0.15) as f32).normalize();
                let rad = r.range(0.28, 0.48) as f32;
                k.lens(c + Vec3::new(x, -h.y, -face_z * 0.2), dir, rad, r.range(0.8, 1.6) as f32);
            }
            // a radar panel under it, now and then
            if r.f64() < 0.35 {
                let y = c.y - h.y - 0.35;
                for z in [-1.4f32, 1.4] {
                    k.rod(c + Vec3::new(0.0, -h.y, z * 0.5), Vec3::new(c.x, y, c.z + z), 0.04, M::Grey);
                }
                k.p(bx(1.0, 0.07, 4.6), M::White, Transform::from_translation(Vec3::new(c.x + h.x * 0.6, y, c.z)));
                for i in 0..9 {
                    k.p(bx(1.02, 0.08, 0.03), M::Grey, Transform::from_translation(Vec3::new(c.x + h.x * 0.6, y, c.z - 2.2 + i as f32 * 0.55)));
                }
            }
            // a dish on a boom off the back, to talk home
            let foot = c + Vec3::new(-h.x * 0.4, h.y, -face_z);
            let end = foot + Vec3::new(-0.3, 0.6, -1.0).normalize() * r.range(1.0, 1.8) as f32;
            k.rod(foot, end, 0.05, M::Grey);
            k.dish_on(end, Vec3::new(-0.2, 0.7, -0.6).normalize(), r.range(0.5, 0.8) as f32);
            // its wings: one or a pair, two or three panels each
            let pair = r.f64() < 0.7;
            let segs = r.int(2, 3) as usize;
            let (len, wid) = (r.range(1.6, 2.2) as f32, r.range(1.2, 1.6) as f32);
            let tilt = r.range(-0.4, 0.4) as f32;
            for sx in if pair { vec![-1.0f32, 1.0] } else { vec![1.0] } {
                k.wing(c + Vec3::X * sx * h.x, Vec3::X * sx, segs, len, wid, tilt);
            }
        }
        ObjKind::Relay => {
            // a truss across, four longerons and braces
            let half_len = r.range(8.0, 13.0) as f32;
            let w = 0.35f32;
            let corners = [Vec3::new(0.0, w, w), Vec3::new(0.0, -w, w), Vec3::new(0.0, -w, -w), Vec3::new(0.0, w, -w)];
            for sx in [-1.0f32, 1.0] {
                let (a, b) = (c + Vec3::X * sx * h.x, c + Vec3::X * sx * (h.x + half_len));
                for q in corners {
                    k.rod(a + q, b + q, 0.035, M::Grey);
                }
                let bays = (half_len / 1.6).round() as usize;
                for i in 0..=bays {
                    let x = a + (b - a) * (i as f32 / bays as f32);
                    for j in 0..4 {
                        k.rod(x + corners[j], x + corners[(j + 1) % 4], 0.02, M::Grey);
                    }
                    if i < bays {
                        let x2 = a + (b - a) * ((i + 1) as f32 / bays as f32);
                        k.rod(x + corners[(i % 2) * 2], x2 + corners[(i % 2) * 2 + 1], 0.015, M::Grey);
                    }
                }
                // a dish at the end, on a short boom, and a light
                let end = c + Vec3::X * sx * (h.x + half_len);
                let face = Vec3::new(sx * 0.6, 0.8, r.range(-0.3, 0.3) as f32).normalize();
                k.rod(end, end + face * 0.9, 0.05, M::Grey);
                k.dish_on(end + face * 0.9, face, r.range(1.2, 2.0) as f32);
                k.beacon(end + Vec3::Y * (w + 0.2));
                // its wings, off the truss, either way along the orbit
                let at = c + Vec3::X * sx * (h.x + half_len * r.range(0.45, 0.7) as f32);
                for sz in [-1.0f32, 1.0] {
                    k.wing(at + Vec3::Z * sz * w, Vec3::Z * sz, r.int(3, 4) as usize, r.range(1.8, 2.4) as f32, r.range(2.2, 3.0) as f32, 0.0);
                }
            }
            // the big dish, up on its mast, turned away from what it
            // orbits (to the other systems)
            let mast = r.range(1.6, 2.6) as f32;
            let top = c + Vec3::Y * (h.y + mast);
            k.rod(c + Vec3::Y * h.y, top, 0.16, M::Grey);
            k.p(cyl(0.4, 0.3), M::Grey, Transform::from_translation(top));
            let face = Vec3::new(r.range(-0.15, 0.15) as f32, 1.0, r.range(-0.25, 0.25) as f32).normalize();
            k.dish_on(top + face * 0.3, face, r.range(4.0, 6.0) as f32);
            // and smaller ones round the body
            for i in 0..r.int(1, 2) {
                let sz = if i == 0 { -1.0f32 } else { 1.0 };
                let foot = c + Vec3::new(0.0, h.y * 0.5, sz * face_z);
                let face = Vec3::new(r.range(-0.5, 0.5) as f32, 0.5, sz).normalize();
                k.rod(foot, foot + face * 0.8, 0.05, M::Grey);
                k.dish_on(foot + face * 0.8, face, r.range(0.8, 1.3) as f32);
            }
        }
        ObjKind::Telescope => {
            // the tube, down from the bus, ringed with baffles, its
            // aperture's glass at the foot; a sunshade cut aslant
            let rad = r.range(1.2, 1.55) as f32;
            let len = r.range(9.0, 12.0) as f32;
            let top = c.y - h.y;
            let foot = top - len;
            k.p(cyl(rad, len), M::White, at(0.0, (top + foot) * 0.5, 0.0));
            k.p(cyl(rad * 1.06, 0.6), p.skin, at(0.0, top - 0.3, 0.0));
            for i in 1..((len / 2.2) as usize) {
                k.p(Torus::new(rad * 0.98, rad * 1.08).into(), M::Grey, at(0.0, top - i as f32 * 2.2, 0.0));
            }
            k.p(cyl(rad * 1.04, 0.25), M::Grey, at(0.0, foot, 0.0));
            k.p(cyl(rad * 0.9, 0.04), M::Glass, at(0.0, foot + 0.4, 0.0));
            k.p(Torus::new(rad * 0.88, rad * 0.98).into(), M::Grey, at(0.0, foot + 0.35, 0.0));
            let shade = r.range(0.35, 0.65) as f32;
            k.p(bx(rad * 2.4, 0.05, rad * 2.6), M::Foil, Transform::from_xyz(0.0, foot - rad * 0.55, rad * 0.4).with_rotation(Quat::from_rotation_x(shade)));
            // star trackers on the tube
            for sx in [-1.0f32, 1.0] {
                k.tube(Vec3::new(sx * rad, top - 1.2, 0.0), Vec3::new(sx, -0.3, 0.0).normalize(), 0.12, 0.4, M::Dark);
            }
            // a dish on the bus, and its wings
            let foot_d = c + Vec3::new(0.0, h.y, -face_z * 0.6);
            k.rod(foot_d, foot_d + Vec3::new(0.0, 0.8, -0.4), 0.05, M::Grey);
            k.dish_on(foot_d + Vec3::new(0.0, 0.8, -0.4), Vec3::new(0.0, 0.6, -0.8).normalize(), r.range(0.6, 0.9) as f32);
            let segs = r.int(2, 3) as usize;
            let (wl, ww) = (r.range(1.8, 2.4) as f32, r.range(1.4, 1.9) as f32);
            for sx in [-1.0f32, 1.0] {
                k.wing(c + Vec3::X * sx * h.x, Vec3::X * sx, segs, wl, ww, 0.0);
            }
            let _ = FRAC_PI_2;
        }
    }
}

/// what a part is made of (`Kit::mats`)
#[derive(Clone, Copy)]
enum M {
    Foil,
    White,
    Grey,
    Dark,
    Cells,
    Red,
    /// a polished mirror
    Mirror,
    /// gold-coated mirror segments
    Gold,
    /// sunshield membrane, silvery violet
    Kapton,
    /// a radiator's white paint, matt
    Radiator,
    /// a lens's glass, dark and glossy
    Glass,
}

/// how many materials an object is built of (`M`)
const N_MATS: usize = 11;

/// What an object's model is built with: its parts go under `root`.
/// (Or, dry, what it would be built of only: the spheres its parts fill,
/// for collisions: `shape`.)
struct Kit<'a, 'w, 's> {
    commands: Option<&'a mut Commands<'w, 's>>,
    meshes: Option<&'a mut Assets<Mesh>>,
    root: Entity,
    mats: [Handle<StandardMaterial>; N_MATS],
    /// dry: the spheres so far, and the groups' frames
    shape: Option<Vec<(Vec3, f32)>>,
    frames: Vec<Transform>,
}

impl Kit<'_, '_, '_> {
    fn p(&mut self, mesh: Mesh, m: M, tr: Transform) {
        if let Some(shape) = self.shape.as_mut() {
            // dry: the part as spheres along its longest side
            let Some(bevy::mesh::VertexAttributeValues::Float32x3(ps)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { return };
            let (lo, hi) = ps.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(Vec3::from(*p)), hi.max(Vec3::from(*p))));
            if lo.x > hi.x {
                return;
            }
            let frame = self.frames.last().copied().unwrap_or_default() * tr;
            let (c, h) = ((lo + hi) * 0.5, (hi - lo) * 0.5 * tr.scale);
            // (its sides largest to least: a grid of balls over the two
            // largest, each as thick as the least side, so a rod is a row
            // of them, a panel or a dish a sheet)
            let axes = [Vec3::X, Vec3::Y, Vec3::Z];
            let mut by: [usize; 3] = [0, 1, 2];
            by.sort_by(|&a, &b| h[b].partial_cmp(&h[a]).unwrap());
            let (a, b, c3) = (by[0], by[1], by[2]);
            let cell = h[c3].max(0.35);
            let na = ((h[a] / cell).ceil() as usize).clamp(1, 12);
            let nb = ((h[b] / cell).ceil() as usize).clamp(1, 12);
            let (sa, sb) = (h[a] / na as f32, h[b] / nb as f32);
            let r = (sa * sa + sb * sb + h[c3] * h[c3]).sqrt();
            for i in 0..na {
                for j in 0..nb {
                    let local = c * tr.scale + axes[a] * (-h[a] + sa * (2 * i + 1) as f32) + axes[b] * (-h[b] + sb * (2 * j + 1) as f32);
                    shape.push((frame.translation + frame.rotation * local, r));
                }
            }
            return;
        }
        let (Some(commands), Some(meshes)) = (self.commands.as_mut(), self.meshes.as_mut()) else { return };
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(self.mats[m as usize].clone()), tr, NotShadowCaster)).id();
        commands.entity(self.root).add_child(e);
    }

    /// a rod `r` thick from `a` to `b`
    fn rod(&mut self, a: Vec3, b: Vec3, r: f32, m: M) {
        let d = b - a;
        self.p(Cylinder::new(r, d.length()).into(), m, Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize())));
    }

    /// a tube `r` round and `len` long from `at` along `dir`
    fn tube(&mut self, at: Vec3, dir: Vec3, r: f32, len: f32, m: M) {
        self.p(cyl(r, len), m, Transform::from_translation(at + dir * len * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)));
    }

    /// A dish `r` across at `at`, opening along `face`: its feed out in
    /// front on three struts, a ring round its rim, its mount behind.
    fn dish_on(&mut self, at: Vec3, face: Vec3, r: f32) {
        let q = Quat::from_rotation_arc(Vec3::Y, face);
        let depth = r * 0.3;
        self.p(dish(r, depth), M::White, Transform::from_translation(at).with_rotation(q));
        self.p(Torus::new(r * 0.97, r * 1.02).into(), M::Grey, Transform::from_translation(at + face * depth).with_rotation(q));
        let feed = at + face * r * 0.75;
        self.p(cyl(r * 0.07, r * 0.16), M::Grey, Transform::from_translation(feed).with_rotation(q));
        let side = face.any_orthonormal_vector();
        for i in 0..3 {
            let a = i as f32 / 3.0 * std::f32::consts::TAU;
            let rim = at + face * depth + (Quat::from_axis_angle(face, a) * side) * r * 0.95;
            self.rod(rim, feed, (r * 0.012).max(0.012), M::Grey);
        }
        self.tube(at - face * 0.05, -face, r * 0.18, r * 0.25, M::Dark);
    }

    /// A camera looking along `dir` from `at`: its baffle tube, a lip at
    /// the mouth, the dark glass inside its bezel, a housing behind.
    fn lens(&mut self, at: Vec3, dir: Vec3, r: f32, len: f32) {
        let q = Quat::from_rotation_arc(Vec3::Y, dir);
        self.tube(at, dir, r, len, M::White);
        self.p(cyl(r * 1.12, 0.08), M::Grey, Transform::from_translation(at + dir * len).with_rotation(q));
        self.p(cyl(r * 0.82, 0.03), M::Glass, Transform::from_translation(at + dir * (len - 0.12)).with_rotation(q));
        self.p(Torus::new(r * 0.8, r * 0.92).into(), M::Grey, Transform::from_translation(at + dir * (len - 0.1)).with_rotation(q));
        self.p(cyl(r * 1.2, 0.2), M::Grey, Transform::from_translation(at + dir * 0.1).with_rotation(q));
    }

    /// A solar wing from `root` out along `dir`: a boom and a yoke, then
    /// `segs` panels of cells `len` long and `wid` wide, framed, hinged one
    /// to the next, turned `tilt` about the wing's length (to the sun).
    fn wing(&mut self, root: Vec3, dir: Vec3, segs: usize, len: f32, wid: f32, tilt: f32) {
        let boom = 0.7;
        let q = Quat::from_rotation_arc(Vec3::X, dir) * Quat::from_rotation_x(tilt);
        self.rod(root, root + dir * boom, 0.06, M::Grey);
        self.p(bx(0.16, 0.16, 0.16), M::Grey, Transform::from_translation(root + dir * boom).with_rotation(q));
        // the yoke, out to the first panel's corners
        let first = root + dir * (boom + 0.3);
        for sz in [-1.0f32, 1.0] {
            self.rod(root + dir * boom, first + q * Vec3::new(0.0, 0.0, sz * wid * 0.5), 0.025, M::Grey);
        }
        for i in 0..segs {
            let centre = first + dir * (len * (i as f32 + 0.5) + 0.06 * i as f32);
            self.p(bx(len * 0.97, 0.035, wid), M::Cells, Transform::from_translation(centre).with_rotation(q));
            // its frame, and a hinge to the next
            for sz in [-1.0f32, 1.0] {
                self.p(bx(len, 0.05, 0.05), M::Grey, Transform::from_translation(centre + q * Vec3::new(0.0, 0.0, sz * wid * 0.5)).with_rotation(q));
            }
            for sx in [-1.0f32, 1.0] {
                self.p(bx(0.05, 0.05, wid), M::Grey, Transform::from_translation(centre + dir * sx * len * 0.5).with_rotation(q));
            }
        }
    }

    /// a blinking red light
    fn beacon(&mut self, at: Vec3) {
        let (Some(commands), Some(meshes)) = (self.commands.as_mut(), self.meshes.as_mut()) else { return };
        let e = commands.spawn((Mesh3d(meshes.add(Sphere::new(0.18))), MeshMaterial3d(self.mats[M::Red as usize].clone()), Transform::from_translation(at), NotShadowCaster, ObjBeacon, Visibility::Hidden)).id();
        commands.entity(self.root).add_child(e);
    }

    /// a group under the root, placed by `tr`: what is built until
    /// `ungroup` goes in it
    fn group(&mut self, tr: Transform) -> Entity {
        let old = self.root;
        let frame = self.frames.last().copied().unwrap_or_default() * tr;
        self.frames.push(frame);
        let Some(commands) = self.commands.as_mut() else { return old };
        let e = commands.spawn((tr, Visibility::Inherited)).id();
        commands.entity(old).add_child(e);
        self.root = e;
        old
    }

    fn ungroup(&mut self, old: Entity) {
        self.frames.pop();
        self.root = old;
    }
}

fn at(x: f32, y: f32, z: f32) -> Transform {
    Transform::from_xyz(x, y, z)
}

fn cyl(r: f32, h: f32) -> Mesh {
    Cylinder::new(r, h).into()
}

fn hex(r: f32, h: f32) -> Mesh {
    Cylinder::new(r, h).mesh().resolution(6).build()
}

fn bx(x: f32, y: f32, z: f32) -> Mesh {
    Cuboid::new(x, y, z).into()
}

/// how many spy telescope designs there are (`telescope`)
pub const TELESCOPES: u8 = 12;

/// A spy telescope of design `v` (its aperture down, -Y, to what it
/// orbits).
fn telescope(k: &mut Kit, v: u8) {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    let (rx, ry, rz) = (Quat::from_rotation_x, Quat::from_rotation_y, Quat::from_rotation_z);
    // a tube's open end: a grey lip and the dark inside
    let mouth = |k: &mut Kit, r: f32, y: f32| {
        k.p(cyl(r + 0.03, 0.3), M::Grey, at(0.0, y, 0.0));
        k.p(cyl(r - 0.12, 0.05), M::Dark, at(0.0, y + 0.9, 0.0));
    };
    // a wing either side at height `y`, out from `x0`: (span, chord)
    let wings = |k: &mut Kit, x0: f32, y: f32, span: f32, chord: f32| {
        for s in [-1.0f32, 1.0] {
            k.rod(Vec3::new(s * x0, y, 0.0), Vec3::new(s * (x0 + 0.8), y, 0.0), 0.06, M::Grey);
            k.p(bx(span, 0.05, chord), M::Cells, at(s * (x0 + 0.8 + span * 0.5), y, 0.0));
        }
    };
    match v {
        // the first: a tube, its sunshade cut aslant, the bus on top with
        // its wings
        0 => {
            k.p(cyl(1.6, 12.0), M::White, at(0.0, -2.0, 0.0));
            k.p(cyl(1.62, 0.3), M::Grey, at(0.0, -7.6, 0.0));
            k.p(cyl(1.45, 0.05), M::Dark, at(0.0, -6.5, 0.0));
            k.p(bx(3.6, 0.05, 3.6), M::Foil, at(0.0, -8.6, 0.6).with_rotation(rx(0.5)));
            k.p(bx(2.6, 2.4, 2.6), M::Foil, at(0.0, 5.2, 0.0));
            for s in [-1.0f32, 1.0] {
                k.p(bx(6.0, 0.05, 2.0), M::Cells, at(s * 4.7, 5.2, 0.0));
            }
            k.p(dish(0.8, 0.25), M::White, at(0.0, 6.45, -0.6));
            k.beacon(Vec3::new(0.0, 6.6, 1.0));
        }
        // a door hinged open at the mouth, long wings along the tube, two
        // dishes on booms
        1 => {
            k.p(cyl(1.5, 11.0), M::White, at(0.0, -1.5, 0.0));
            k.p(cyl(1.75, 3.0), M::White, at(0.0, 5.5, 0.0));
            k.p(cyl(1.78, 0.2), M::Grey, at(0.0, 4.0, 0.0));
            mouth(k, 1.5, -7.0);
            let a = 1.75f32;
            k.p(cyl(1.5, 0.1), M::White, at(1.5 - 1.5 * a.cos(), -7.05 - 1.5 * a.sin(), 0.0).with_rotation(rz(a)));
            for s in [-1.0f32, 1.0] {
                k.rod(Vec3::new(s * 1.5, 1.0, 0.0), Vec3::new(s * 2.7, 1.0, 0.0), 0.07, M::Grey);
                k.p(bx(2.4, 10.0, 0.05), M::Cells, at(s * 3.9, 0.0, 0.0));
                k.rod(Vec3::new(0.0, 1.0, s * 1.5), Vec3::new(0.0, 1.0, s * 3.8), 0.06, M::Grey);
                k.p(dish(0.9, 0.25), M::White, at(0.0, 1.0, s * 3.9).with_rotation(rx(s * FRAC_PI_2)));
            }
            k.beacon(Vec3::new(0.0, 7.2, 0.0));
        }
        // segmented gold mirror under a layered sunshield
        2 => {
            for i in 0..4 {
                let f = 1.0 - 0.05 * i as f32;
                k.p(bx(14.0 * f, 0.04, 8.0 * f), M::Kapton, at(0.0, 1.05 - 0.35 * i as f32, 0.0).with_rotation(ry(PI / 4.0)));
            }
            k.p(bx(2.4, 1.6, 2.4), M::Grey, at(0.0, 2.2, 0.0));
            k.p(bx(1.2, 0.05, 4.0), M::Cells, at(0.0, 2.2, -3.4));
            k.p(cyl(0.4, 2.3), M::Grey, at(0.0, -0.4, 0.0));
            k.p(bx(4.6, 0.3, 4.6), M::Dark, at(0.0, -1.35, 0.0));
            let d = 1.5f32;
            for q in -2i32..=2 {
                for r in -2i32..=2 {
                    let s3 = -q - r;
                    let dist = q.abs().max(r.abs()).max(s3.abs());
                    if dist == 0 || dist > 2 {
                        continue;
                    }
                    let x = d * (q as f32 + r as f32 * 0.5);
                    let z = d * r as f32 * 3f32.sqrt() * 0.5;
                    k.p(hex(0.84, 0.12), M::Gold, at(x, -1.6, z).with_rotation(ry(PI / 6.0)));
                }
            }
            for i in 0..3 {
                let a = i as f32 * TAU / 3.0 + FRAC_PI_2;
                k.rod(Vec3::new(3.2 * a.cos(), -1.6, 3.2 * a.sin()), Vec3::new(0.0, -7.0, 0.0), 0.06, M::Grey);
            }
            k.p(cyl(0.4, 0.15), M::Mirror, at(0.0, -7.0, 0.0));
            k.beacon(Vec3::new(0.0, 3.1, 0.0));
        }
        // a long baffle cut aslant, radiator fins along the tube, one big
        // wing
        3 => {
            k.p(cyl(1.4, 13.0), M::White, at(0.0, -1.5, 0.0));
            mouth(k, 1.4, -8.0);
            k.p(bx(3.2, 0.05, 5.5), M::Foil, at(0.0, -9.6, 1.0).with_rotation(rx(0.95)));
            for i in 0..4 {
                let a = PI / 4.0 + i as f32 * FRAC_PI_2;
                k.p(bx(1.2, 8.0, 0.06), M::Radiator, at(2.0 * a.cos(), -1.0, 2.0 * a.sin()).with_rotation(ry(-a)));
            }
            k.p(hex(1.9, 3.0), M::Foil, at(0.0, 6.5, 0.0));
            k.rod(Vec3::new(1.7, 6.5, 0.0), Vec3::new(5.0, 6.5, 0.0), 0.08, M::Grey);
            k.p(bx(7.0, 0.05, 3.0), M::Cells, at(8.5, 6.5, 0.0));
            k.beacon(Vec3::new(0.0, 8.2, 0.0));
        }
        // twin tubes on one bus
        4 => {
            for s in [-1.0f32, 1.0] {
                let g = k.group(at(s * 1.3, 0.0, 0.0));
                k.p(cyl(1.1, 11.0), M::White, at(0.0, -1.5, 0.0));
                mouth(k, 1.1, -7.0);
                k.ungroup(g);
            }
            for y in [-4.0f32, 1.0] {
                k.p(bx(4.8, 0.4, 0.4), M::Grey, at(0.0, y, 0.0));
            }
            k.p(bx(5.0, 2.4, 2.8), M::Foil, at(0.0, 5.2, 0.0));
            wings(k, 2.5, 5.2, 5.0, 2.2);
            k.p(dish(0.8, 0.25), M::White, at(0.0, 6.45, -0.6));
            k.beacon(Vec3::new(0.0, 6.6, 1.0));
        }
        // a skirt of panels round the bus
        5 => {
            k.p(cyl(1.5, 12.0), M::White, at(0.0, -2.0, 0.0));
            mouth(k, 1.5, -8.0);
            k.p(cyl(1.8, 2.6), M::Foil, at(0.0, 5.0, 0.0));
            for i in 0..10 {
                let a = i as f32 * TAU / 10.0;
                k.p(bx(3.2, 0.05, 1.1), M::Cells, at(3.4 * a.cos(), 3.95, 3.4 * a.sin()).with_rotation(ry(-a) * rz(-0.25)));
            }
            k.p(dish(0.7, 0.2), M::White, at(0.0, 6.3, 0.0));
            k.beacon(Vec3::new(0.0, 6.9, 0.8));
        }
        // an open truss tube: mirror box above, the secondary on a spider
        6 => {
            k.p(hex(2.2, 1.4), M::Grey, at(0.0, 2.5, 0.0));
            k.p(dish(2.0, 0.35), M::Mirror, at(0.0, 1.75, 0.0).with_rotation(rx(PI)));
            k.p(Torus::new(1.9, 2.1).into(), M::Grey, at(0.0, 1.6, 0.0));
            k.p(Torus::new(1.6, 1.8).into(), M::Grey, at(0.0, -7.5, 0.0));
            for i in 0..8 {
                let a = i as f32 * TAU / 8.0;
                let top = Vec3::new(2.0 * a.cos(), 1.6, 2.0 * a.sin());
                for d in [-1.0f32, 1.0] {
                    let b = a + d * TAU / 16.0;
                    k.rod(top, Vec3::new(1.7 * b.cos(), -7.5, 1.7 * b.sin()), 0.05, M::White);
                }
            }
            k.p(bx(3.4, 0.06, 0.06), M::Grey, at(0.0, -7.5, 0.0));
            k.p(bx(0.06, 0.06, 3.4), M::Grey, at(0.0, -7.5, 0.0));
            k.p(cyl(0.45, 0.4), M::Dark, at(0.0, -7.3, 0.0));
            k.p(bx(2.6, 1.8, 2.6), M::Foil, at(0.0, 4.2, 0.0));
            wings(k, 1.3, 4.2, 5.0, 2.0);
            k.beacon(Vec3::new(0.0, 5.3, 0.9));
        }
        // a long tube, a foil bus, four wings crosswise
        7 => {
            k.p(cyl(1.7, 14.0), M::White, at(0.0, -2.5, 0.0));
            mouth(k, 1.7, -9.5);
            k.p(bx(3.8, 0.05, 3.8), M::Grey, at(0.0, -10.4, 0.7).with_rotation(rx(0.4)));
            k.p(cyl(1.75, 4.0), M::Foil, at(0.0, 6.5, 0.0));
            for i in 0..4 {
                let a = PI / 4.0 + i as f32 * FRAC_PI_2;
                let (c, s) = (a.cos(), a.sin());
                k.rod(Vec3::new(1.7 * c, 6.5, 1.7 * s), Vec3::new(3.0 * c, 6.5, 3.0 * s), 0.06, M::Grey);
                k.p(bx(5.0, 0.05, 1.8), M::Cells, at(5.5 * c, 6.5, 5.5 * s).with_rotation(ry(-a)));
            }
            k.beacon(Vec3::new(0.0, 8.7, 0.0));
        }
        // a squat wide tube, its shade petals opened out like a flower
        8 => {
            k.p(cyl(2.4, 6.0), M::White, at(0.0, -1.0, 0.0));
            mouth(k, 2.4, -4.0);
            for i in 0..10 {
                let a = i as f32 * TAU / 10.0;
                let (c, s) = (a.cos(), a.sin());
                let tilt = 0.5f32;
                let dir = Vec3::new(c * tilt.sin(), -tilt.cos(), s * tilt.sin());
                let t = Vec3::new(-s, 0.0, c);
                let rot = Quat::from_mat3(&Mat3::from_cols(t, dir, t.cross(dir)));
                k.p(bx(1.5, 3.6, 0.04), M::Foil, Transform::from_translation(Vec3::new(2.4 * c, -4.0, 2.4 * s) + dir * 1.8).with_rotation(rot));
            }
            k.p(bx(2.6, 2.0, 2.6), M::Foil, at(0.0, 3.0, 0.0));
            wings(k, 1.3, 3.0, 5.0, 2.0);
            k.beacon(Vec3::new(0.0, 4.2, 0.9));
        }
        // a tube on trunnions in a yoke under a long bus, turned to look
        // aslant; radiators on top, a wing behind
        9 => {
            k.p(bx(2.2, 2.0, 7.0), M::Grey, at(0.0, 4.0, 0.0));
            for x in [-0.6f32, 0.6] {
                k.p(bx(0.05, 2.5, 5.0), M::Radiator, at(x, 6.25, 0.0));
            }
            for s in [-1.0f32, 1.0] {
                k.p(bx(0.4, 4.4, 0.6), M::Grey, at(s * 1.75, 1.0, 0.0));
                k.p(cyl(0.35, 0.5), M::Dark, at(s * 1.5, -0.6, 0.0).with_rotation(rz(FRAC_PI_2)));
            }
            let g = k.group(at(0.0, -0.6, 0.0).with_rotation(rx(0.45)));
            k.p(cyl(1.3, 10.0), M::White, at(0.0, -1.5, 0.0));
            mouth(k, 1.3, -6.5);
            k.ungroup(g);
            k.rod(Vec3::new(0.0, 4.0, -3.5), Vec3::new(0.0, 4.0, -6.0), 0.07, M::Grey);
            k.p(bx(3.0, 0.05, 6.0), M::Cells, at(0.0, 4.0, -9.0));
            k.beacon(Vec3::new(0.0, 5.1, 3.0));
        }
        // a long tube ringed with baffles, a dish on a boom, one wing
        // and a radiator
        10 => {
            k.p(cyl(1.3, 14.0), M::White, at(0.0, -2.0, 0.0));
            mouth(k, 1.3, -9.0);
            for i in 0..6 {
                k.p(cyl(1.55, 0.25), M::Grey, at(0.0, -8.3 + i as f32 * 2.4, 0.0));
            }
            k.p(bx(2.4, 2.4, 2.4), M::Foil, at(0.0, 6.2, 0.0));
            k.rod(Vec3::new(0.0, 6.2, -1.2), Vec3::new(0.0, 6.2, -5.5), 0.07, M::Grey);
            k.p(dish(1.5, 0.4), M::White, at(0.0, 6.2, -5.7).with_rotation(rx(-FRAC_PI_2)));
            k.rod(Vec3::new(-1.2, 6.2, 0.0), Vec3::new(-2.6, 6.2, 0.0), 0.06, M::Grey);
            k.p(bx(6.0, 0.05, 2.2), M::Cells, at(-5.6, 6.2, 0.0));
            k.rod(Vec3::new(1.2, 6.2, 0.0), Vec3::new(2.0, 6.2, 0.0), 0.06, M::Grey);
            k.p(bx(4.0, 0.05, 2.2), M::Radiator, at(4.0, 6.2, 0.0));
            k.beacon(Vec3::new(0.0, 7.6, 0.0));
        }
        // a hexagonal tube with radiator panels on three faces, V wings
        _ => {
            k.p(hex(1.8, 12.0), M::Grey, at(0.0, -2.0, 0.0));
            for i in 0..3 {
                let a = PI / 6.0 + i as f32 * TAU / 3.0;
                k.p(bx(0.05, 10.0, 1.5), M::Radiator, at(1.6 * a.cos(), -2.0, 1.6 * a.sin()).with_rotation(ry(-a)));
            }
            k.p(hex(1.85, 0.3), M::White, at(0.0, -8.0, 0.0));
            k.p(hex(1.6, 0.05), M::Dark, at(0.0, -7.1, 0.0));
            k.p(hex(1.9, 2.6), M::Foil, at(0.0, 5.3, 0.0));
            for s in [-1.0f32, 1.0] {
                k.rod(Vec3::new(s * 1.6, 5.3, 0.0), Vec3::new(s * 2.2, 5.3, 0.0), 0.07, M::Grey);
                for z in [-1.0f32, 1.0] {
                    k.p(bx(5.0, 0.05, 1.9), M::Cells, at(s * 4.7, 5.3 + 0.3, z * 0.95).with_rotation(rx(-z * 0.3)));
                }
            }
            k.beacon(Vec3::new(0.0, 6.8, 0.0));
        }
    }
}

/// Set by the developer script (`gallery`): the spy telescope designs
/// laid out side by side in a view of their own.
pub static GALLERY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// the render layer the gallery is drawn on
const GALLERY_LAYER: usize = 12;

/// The gallery of spy telescope designs: four by three, numbered left to
/// right and top to bottom, far from everything, seen by a camera of its
/// own over the ship's view.
pub fn gallery(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>, mut done: Local<bool>) {
    use bevy::camera::visibility::RenderLayers;
    if *done || !GALLERY.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    *done = true;
    let c = Vec3::new(0.0, 100_000.0, 0.0);
    commands.spawn((
        Camera3d::default(),
        Camera { order: 5, clear_color: ClearColorConfig::Custom(Color::srgb(0.02, 0.02, 0.03)), ..default() },
        Projection::Perspective(PerspectiveProjection { fov: 45f32.to_radians(), ..default() }),
        bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
        AmbientLight { color: Color::srgb(0.75, 0.8, 1.0), brightness: 250.0, ..default() },
        Transform::from_translation(c),
        RenderLayers::layer(GALLERY_LAYER),
    ));
    // (a backdrop: the ship's view shows through otherwise)
    let back = materials.add(StandardMaterial { base_color: Color::srgb(0.03, 0.03, 0.04), unlit: true, ..default() });
    commands.spawn((Mesh3d(meshes.add(Cuboid::new(600.0, 400.0, 0.1))), MeshMaterial3d(back), Transform::from_translation(c + Vec3::new(0.0, 0.0, -200.0)), RenderLayers::layer(GALLERY_LAYER)));
    commands.spawn((DirectionalLight { illuminance: crate::world::DAYLIGHT, ..default() }, Transform::from_xyz(-1.0, 0.3, 1.2).looking_at(Vec3::ZERO, Vec3::Y), RenderLayers::layer(GALLERY_LAYER)));
    for v in 0..TELESCOPES {
        let (col, row) = ((v % 4) as f32, (v / 4) as f32);
        let pos = c + Vec3::new((col - 1.5) * 24.0, (1.0 - row) * 26.0, -100.0);
        let root = commands.spawn((Transform::from_translation(pos).with_rotation(Quat::from_rotation_x(-0.5) * Quat::from_rotation_y(0.65)), Visibility::Inherited, bevy::app::Propagate(RenderLayers::layer(GALLERY_LAYER)))).id();
        let mats = kit_mats(&mut materials, &mut images);
        let mut kit = Kit { commands: Some(&mut commands), meshes: Some(&mut meshes), root, mats, shape: None, frames: Vec::new() };
        telescope(&mut kit, v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An object is solid as its parts are: a relay out along its truss,
    /// a telescope down its tube; none of it a single ball round it.
    #[test]
    fn objects_solid_as_built() {
        let relay = shape(ObjKind::Relay, OBJECT_IDS + 11);
        assert!(relay.len() > 20, "{}", relay.len());
        assert!(relay.iter().any(|(c, _)| c.x.abs() > 8.0), "the truss");
        assert!(relay.iter().all(|(_, r)| *r < 7.0), "no part a huge ball");
        let tel = shape(ObjKind::Telescope, OBJECT_IDS + 12);
        assert!(tel.iter().any(|(c, _)| c.y < -3.0), "the tube");
        // (the same each time)
        assert_eq!(shape(ObjKind::Relay, OBJECT_IDS + 11).len(), relay.len());
    }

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
