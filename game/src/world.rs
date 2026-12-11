//! The current star system: an exact orbit model (64-bit, metres, centred
//! on the star) and its visuals, which are re-centred on the ship every
//! frame (a floating origin) so huge distances render without jitter.

use crate::galaxy::{self, Galaxy, Look, Rings, SystemInfo};
use crate::textures;
use bevy::light::NotShadowCaster;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;

/// how far a docked ship's nose sits off its port's face, m (the two in
/// one plane flicker through each other)
const DOCK_GAP: f64 = 0.04;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BodyKind {
    Star,
    Planet,
    /// a round moon of a planet
    Moon,
    /// a small irregular rock, round a planet or the star
    Asteroid,
    Station,
}

/// A circular orbit around another body.
#[derive(Clone, Copy)]
pub struct Orbit {
    pub parent: usize,
    pub radius: f64,
    /// angular speed, rad/s
    pub omega: f64,
    pub phase: f64,
    /// the orbit's plane: the flat (x, z) circle turned by this (a moon's
    /// orbit lies in its planet's equator)
    pub tilt: DQuat,
}

pub struct Body {
    pub name: String,
    pub kind: BodyKind,
    pub radius: f64,
    /// G*M; 0 for things too small to pull
    pub mu: f64,
    pub orbit: Option<Orbit>,
    /// what it looks like (planets, moons, asteroids), and the seed of its
    /// surface
    pub look: Option<Look>,
    pub seed: u64,
    /// its equator: the way its pole leans (its rings lie in it)
    pub equator: DQuat,
    pub rings: Option<Rings>,
    /// what an asteroid can be mined for (a good)
    pub ore: Option<usize>,
}

/// An orbit's parent: the system's centre (where a single star sits, and
/// a binary's pair goes round), not a body.
pub const CENTRE: usize = usize::MAX;

#[derive(Resource)]
pub struct SystemModel {
    pub index: usize,
    pub info: SystemInfo,
    /// star first, then planets, then the station; parents before children
    pub bodies: Vec<Body>,
    /// the stations' bodies, in the order of `info.stations` (none in some
    /// systems)
    pub stations: Vec<usize>,
    /// each station's docking ports, solid parts and who holds its ports
    pub docks: Vec<Dock>,
    /// the station the traffic comes to (the first), if any
    pub hub: Option<usize>,
}

/// A station's docking ports (filled in when its visuals are built), its
/// solid parts, and which NPC ship (by id) holds each port, docked or
/// docking.
#[derive(Default, Clone)]
pub struct Dock {
    pub ports: Vec<crate::station::DockPort>,
    pub shape: crate::station::StationShape,
    pub occupied: Vec<Option<u32>>,
    /// a ship out in space close in front of each port (the nearest, by
    /// id; `PLAYER_NEAR` the player's): no other ship goes to dock there
    /// while it is (npc::crowd_ports)
    pub near: Vec<Option<u32>>,
}

/// the player's ship in `Dock::near`
pub const PLAYER_NEAR: u32 = u32::MAX - 100;

impl Dock {
    /// port `i` is free for ship `me` to dock at: nobody holds it, and no
    /// other ship hangs about in front of it
    pub fn free_for(&self, i: usize, me: u32) -> bool {
        self.occupied.get(i).is_some_and(|o| o.is_none()) && self.near.get(i).is_none_or(|n| n.is_none_or(|n| n == me))
    }
}

impl SystemModel {
    pub fn new(galaxy: &Galaxy, index: usize) -> Self {
        let info = galaxy::generate_system(&galaxy.systems[index]);
        // a binary's stars go round each other, about the system's centre
        // (where a single star sits still)
        let pair = info.companion.as_ref().map(|c| {
            let m = info.star.mu + c.star.mu;
            let a = c.orbit_radius;
            let omega = (m / a.powi(3)).sqrt();
            let tilt = DQuat::from_rotation_x(0.05);
            (
                Orbit { parent: CENTRE, radius: a * c.star.mu / m, omega, phase: c.phase, tilt },
                Orbit { parent: CENTRE, radius: a * info.star.mu / m, omega, phase: c.phase + std::f64::consts::PI, tilt },
            )
        });
        let mut bodies = vec![Body {
            name: galaxy.systems[index].name.clone(),
            kind: BodyKind::Star,
            radius: info.star.radius,
            mu: info.star.mu,
            orbit: pair.map(|p| p.0),
            look: None,
            seed: 0,
            equator: DQuat::IDENTITY,
            rings: None,
            ore: None,
        }];
        // the planets first (the station's planet is 1 + its index)
        let flat = DQuat::IDENTITY;
        for p in &info.planets {
            let axis = DVec3::new(p.tilt_dir.cos(), 0.0, p.tilt_dir.sin());
            bodies.push(Body {
                name: p.name.clone(),
                kind: BodyKind::Planet,
                radius: p.radius,
                mu: p.mu,
                orbit: Some(Orbit {
                    parent: CENTRE,
                    radius: p.orbit_radius,
                    omega: (info.central_mu() / p.orbit_radius.powi(3)).sqrt(),
                    phase: p.phase,
                    tilt: flat,
                }),
                look: Some(p.look),
                seed: p.seed,
                equator: DQuat::from_axis_angle(axis, p.tilt),
                rings: p.rings,
                ore: None,
            });
        }
        // their moons and rocks, in their equators
        let satellite = |s: &galaxy::Satellite, parent: usize, parent_mu: f64, tilt: DQuat| Body {
            name: s.name.clone(),
            kind: if s.asteroid { BodyKind::Asteroid } else { BodyKind::Moon },
            radius: s.radius,
            mu: s.mu,
            orbit: Some(Orbit {
                parent,
                radius: s.orbit_radius,
                omega: (parent_mu / s.orbit_radius.powi(3)).sqrt(),
                phase: s.phase,
                tilt,
            }),
            look: Some(s.look),
            seed: s.seed,
            equator: DQuat::IDENTITY,
            rings: None,
            ore: s.ore,
        };
        let mut moon_body = std::collections::HashMap::new();
        for (k, p) in info.planets.iter().enumerate() {
            let tilt = bodies[1 + k].equator;
            for (m, s) in p.moons.iter().enumerate() {
                moon_body.insert((k, m), bodies.len());
                bodies.push(satellite(s, 1 + k, p.mu, tilt));
            }
        }
        let belt_start = bodies.len();
        for a in &info.asteroids {
            bodies.push(satellite(a, CENTRE, info.central_mu(), flat));
        }
        // the stations, each round its planet, moon or rock
        let mut stations = Vec::new();
        for st in &info.stations {
            let parent = match st.parent {
                galaxy::StationParent::Planet(p) => 1 + p,
                galaxy::StationParent::Moon(p, m) => moon_body[&(p, m)],
                galaxy::StationParent::Belt(a) => belt_start + a,
            };
            let r = st.orbit_radius;
            bodies.push(Body {
                name: st.name.clone(),
                kind: BodyKind::Station,
                radius: 300.0,
                mu: 0.0,
                orbit: Some(Orbit {
                    parent,
                    radius: r,
                    omega: (bodies[parent].mu / r.powi(3)).sqrt(),
                    phase: st.phase,
                    tilt: flat,
                }),
                look: None,
                seed: 0,
                equator: DQuat::IDENTITY,
                rings: None,
                ore: None,
            });
            stations.push(bodies.len() - 1);
        }
        // a binary's second star, last: it and the first go round each
        // other, about the system's centre
        if let Some(c) = &info.companion {
            bodies.push(Body {
                name: c.name.clone(),
                kind: BodyKind::Star,
                radius: c.star.radius,
                mu: c.star.mu,
                orbit: pair.map(|p| p.1),
                look: None,
                seed: 0,
                equator: DQuat::IDENTITY,
                rings: None,
                ore: None,
            });
        }
        let n = stations.len();
        SystemModel {
            index,
            info,
            bodies,
            hub: stations.first().copied(),
            stations,
            docks: vec![Dock::default(); n],
        }
    }

    /// station body `b`'s place among the stations
    pub fn station_no(&self, b: usize) -> usize {
        self.stations.iter().position(|&s| s == b).unwrap_or(0)
    }

    /// station body `b`'s dock (ports, shape, who holds them)
    pub fn dock(&self, b: usize) -> &Dock {
        &self.docks[self.station_no(b)]
    }

    pub fn dock_mut(&mut self, b: usize) -> &mut Dock {
        let k = self.station_no(b);
        &mut self.docks[k]
    }

    /// what station body `b` is (its name, economy, size, shipyard)
    pub fn station_info(&self, b: usize) -> &galaxy::StationInfo {
        &self.info.stations[self.station_no(b)]
    }

    /// the station nearest `pos` at time `t`, if any
    pub fn nearest_station(&self, pos: DVec3, t: f64) -> Option<usize> {
        self.stations.iter().copied().min_by(|&a, &b| (self.state(a, t).0 - pos).length().partial_cmp(&(self.state(b, t).0 - pos).length()).unwrap())
    }

    /// What star body `i` is (the first star for anything else).
    pub fn star_info(&self, i: usize) -> &galaxy::StarInfo {
        match &self.info.companion {
            Some(c) if i != 0 && self.bodies[i].kind == BodyKind::Star => &c.star,
            _ => &self.info.star,
        }
    }

    /// The size things keep their distance from body `i` by: its radius,
    /// but a neutron star's is that of a small sun.
    pub fn standoff(&self, i: usize) -> f64 {
        match self.bodies[i].kind {
            BodyKind::Star => self.star_info(i).standoff,
            _ => self.bodies[i].radius,
        }
    }

    /// The star bodies.
    pub fn stars(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.bodies.len()).filter(|&i| self.bodies[i].kind == BodyKind::Star)
    }

    /// Station body `b`'s position, velocity and attitude at time `t`: its
    /// +Y points away from what it orbits.
    pub fn station_frame(&self, b: usize, t: f64) -> (DVec3, DVec3, DQuat) {
        let (p, v) = self.state(b, t);
        let parent = self.bodies[b].orbit.unwrap().parent;
        let out = (p - self.state(parent, t).0).normalize();
        (p, v, DQuat::from_rotation_arc(DVec3::Y, out))
    }

    /// The direction of the star, in station `b`'s frame, at time `t`.
    pub fn sun_at_station(&self, b: usize, t: f64) -> Vec3 {
        let (p, _, q) = self.station_frame(b, t);
        (q.inverse() * -p).normalize_or_zero().as_vec3()
    }

    /// Where the nose of a ship at station `b`'s port `i` touches, and the
    /// way the port faces (system frame), at time `t`.
    pub fn port_frame(&self, b: usize, i: usize, t: f64) -> (DVec3, DVec3) {
        let (p, _, q) = self.station_frame(b, t);
        let port = self.dock(b).ports[i];
        (p + q * port.pos.as_dvec3(), q * port.dir.as_dvec3())
    }

    /// Where a ship docked at station `b`'s port `i` is: its nose (the
    /// docking probe, `nose` metres ahead of its centre) in the port, facing
    /// the station.
    pub fn docked_pose(&self, b: usize, i: usize, t: f64, nose: f64) -> (DVec3, DVec3, DQuat) {
        let (p, v, q) = self.station_frame(b, t);
        let Some(port) = self.dock(b).ports.get(i) else {
            return (p, v, q);
        };
        let dir = port.dir.as_dvec3();
        let face = p + q * port.pos.as_dvec3();
        // (a hair off the port's face: nose and face in one plane, the two
        // flickered through each other)
        let pos = face + q * dir * (nose + DOCK_GAP);
        // the ship's forward is -Z; it points into the port
        let rot = q * DQuat::from_rotation_arc(DVec3::NEG_Z, -dir);
        (pos, v, rot)
    }

    /// position and velocity of body `i` at time `t` (relative to the
    /// system's centre; `CENTRE` itself is there, still)
    pub fn state(&self, i: usize, t: f64) -> (DVec3, DVec3) {
        if i == CENTRE {
            return (DVec3::ZERO, DVec3::ZERO);
        }
        match self.bodies[i].orbit {
            None => (DVec3::ZERO, DVec3::ZERO),
            Some(o) => {
                let (pp, pv) = if o.parent == CENTRE { (DVec3::ZERO, DVec3::ZERO) } else { self.state(o.parent, t) };
                let a = o.phase + o.omega * t;
                let pos = o.tilt * DVec3::new(a.cos(), 0.0, -a.sin()) * o.radius;
                let vel = o.tilt * DVec3::new(-a.sin(), 0.0, -a.cos()) * (o.radius * o.omega);
                (pp + pos, pv + vel)
            }
        }
    }

    /// What body `i` is, in a few words: "gas giant with rings, 4 moons",
    /// "ice moon of Kelo V", "asteroid 12 km across, in the belt".
    pub fn describe(&self, i: usize) -> String {
        let b = &self.bodies[i];
        let look = b.look.map_or("", |l| l.label());
        let km = |m: f64| crate::hud::fmt_dist(m);
        match b.kind {
            BodyKind::Star => format!("{}, radius {}", self.star_info(i).class.label(), km(b.radius)),
            BodyKind::Planet => {
                let moons = self.bodies.iter().filter(|m| m.orbit.is_some_and(|o| o.parent == i) && m.kind == BodyKind::Moon).count();
                let rocks = self.bodies.iter().filter(|m| m.orbit.is_some_and(|o| o.parent == i) && m.kind == BodyKind::Asteroid).count();
                let mut s = look.to_string();
                if b.rings.is_some() {
                    s += " with rings";
                }
                s += &format!(", radius {}", km(b.radius));
                if moons > 0 {
                    s += &format!("\n{moons} moon{}", if moons > 1 { "s" } else { "" });
                }
                if rocks > 0 {
                    s += &format!("{}{rocks} captured asteroid{}", if moons > 0 { ", " } else { "\n" }, if rocks > 1 { "s" } else { "" });
                }
                s
            }
            BodyKind::Moon => {
                let parent = &self.bodies[b.orbit.unwrap().parent];
                let kind = look.trim_end_matches(" world").trim_end_matches(" rock");
                format!("{kind} moon of {}, radius {}", parent.name, km(b.radius))
            }
            BodyKind::Asteroid => {
                let parent = b.orbit.unwrap().parent;
                let where_ = if parent == CENTRE { "in the asteroid belt".to_string() } else { format!("round {}", self.bodies[parent].name) };
                let ore = b.ore.map_or("rock".to_string(), |g| crate::market::GOODS[g].to_lowercase());
                format!("{ore} asteroid {} across, {where_}", km(b.radius * 2.0))
            }
            BodyKind::Station => "station".into(),
        }
    }

    /// gravitational acceleration at `p`, time `t`
    pub fn gravity(&self, p: DVec3, t: f64) -> DVec3 {
        let mut a = DVec3::ZERO;
        for (i, b) in self.bodies.iter().enumerate() {
            if b.mu <= 0.0 {
                continue;
            }
            let d = self.state(i, t).0 - p;
            let r2 = d.length_squared().max(1.0);
            a += d * (b.mu / (r2 * r2.sqrt()));
        }
        a
    }
}

/// Everything belonging to the current system, despawned on a jump.
#[derive(Component)]
pub struct SystemEntity;

/// A visual for body `.0` of the SystemModel.
#[derive(Component)]
pub struct BodyVisual(pub usize);

#[derive(Component)]
pub struct Spin(pub f32);

/// An asteroid's visual (body `.0`): turned as `rock_rotation` has it at
/// the game's time (which the miners working it, and their drones, follow).
#[derive(Component)]
pub struct RockSpin(pub usize);

/// how fast an asteroid turns, rad/s (game)
pub const ROCK_SPIN: f64 = 0.01;

/// Which way asteroid `i` is turned at game time `t`: about its own pole,
/// steadily.
pub fn rock_rotation(model: &SystemModel, i: usize, t: f64) -> Quat {
    model.bodies[i].equator.as_quat() * Quat::from_rotation_y((ROCK_SPIN * t).rem_euclid(std::f64::consts::TAU) as f32)
}

/// the way asteroid `i` turns: its pole, times its rate, rad/s
pub fn rock_omega(model: &SystemModel, i: usize) -> DVec3 {
    model.bodies[i].equator * DVec3::Y * ROCK_SPIN
}

#[derive(Component)]
pub struct Sky;

/// A star's light: the first star's (0) or a binary's second (1).
#[derive(Component)]
pub struct StarLight(pub usize);

/// A star too small to see from afar (a neutron star): drawn no smaller
/// than a bright point.
#[derive(Component)]
pub struct PointStar;

/// A pulsar's two beams, turning about its spin axis.
#[derive(Component)]
pub struct PulsarBeams {
    axis: Vec3,
    tilt: f32,
    period: f32,
}

/// how far a pulsar's beams are drawn, m (some 4 AU)
const BEAM_LENGTH: f32 = 6.0e11;
/// full daylight, lux; a star's own brightness scales it (star_brightness)
pub const DAYLIGHT: f32 = 12_000.0;

/// How bright a star's light is drawn, for its luminosity: dim red
/// dwarfs and pulsars, bright blue-white stars, but within a range you
/// can still fly by.
pub fn star_brightness(lum: f32) -> f32 {
    lum.powf(0.15).clamp(0.3, 1.25)
}

/// The colour a star's light tints things: most of the way to its own.
pub fn light_colour(c: [f32; 3]) -> Color {
    let m = |x: f32| 1.0 + (x - 1.0) * 0.75;
    Color::srgb(m(c[0]), m(c[1]), m(c[2]))
}

/// Two cones point to point along Y, a unit long each way, `half_angle`
/// wide, bright at the star and fading out along their length (vertex
/// colours, for an additive material).
fn beam_mesh(half_angle: f32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let sides = 24;
    let steps = 12;
    let r_end = half_angle.tan();
    let mut pos = Vec::new();
    let mut col = Vec::new();
    let mut nrm = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    // (u along it, from the star: the shader fades and pulses by it)
    let mut uvs = Vec::new();
    for dir in [1.0f32, -1.0] {
        let base = pos.len() as u32;
        for i in 0..=steps {
            let u = i as f32 / steps as f32;
            // quickly from the star, then a long slow fade
            let y = u * u;
            let b = (1.0 - u).powf(1.5);
            for j in 0..=sides {
                let a = j as f32 / sides as f32 * std::f32::consts::TAU;
                let (sn, cs) = a.sin_cos();
                pos.push([cs * r_end * y, dir * y, sn * r_end * y]);
                nrm.push([cs, 0.0, sn]);
                col.push([b, b, b, 1.0]);
                uvs.push([y, j as f32 / sides as f32]);
            }
        }
        for i in 0..steps {
            for j in 0..sides {
                let a = base + i * (sides + 1) + j;
                let b = a + sides + 1;
                idx.extend([a, b, a + 1, a + 1, b, b + 1]);
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(idx))
}

/// A pulsar's beam (assets/shaders/pulsar_beam.wesl): a glowing shaft of
/// light, soft at its edges, pulses running out along it.
#[derive(Asset, bevy::render::render_resource::AsBindGroup, Reflect, Debug, Clone)]
pub struct BeamMaterial {
    /// its colour and brightness; the camera's position (render space) and
    /// the time
    #[uniform(0)]
    pub colour: Vec4,
    #[uniform(0)]
    pub camera: Vec4,
}

impl Material for BeamMaterial {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/pulsar_beam.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _: &bevy::mesh::MeshVertexBufferLayoutRef,
        _: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        // both faces: the near side and the far, each adding its glow
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// a pulsar's beam just spawned, its material to make: its colour
#[derive(Component)]
pub struct NewBeam(pub Vec4);

/// Give the beams just spawned their material.
pub fn make_beams(mut commands: Commands, new: Query<(Entity, &NewBeam)>, mut mats: ResMut<Assets<BeamMaterial>>) {
    for (e, b) in new.iter() {
        let m = mats.add(BeamMaterial { colour: b.0, camera: Vec4::ZERO });
        commands.entity(e).remove::<NewBeam>().insert((MeshMaterial3d(m.clone()), BeamShell(m)));
    }
}

/// a pulsar's beam's material, to keep up to date
#[derive(Component)]
pub struct BeamShell(pub Handle<BeamMaterial>);

/// Keep the beams' camera and time up to date.
pub fn update_beams(time: Res<Time>, camera: Single<&Transform, With<crate::player::ShipCamera>>, beams: Query<&BeamShell>, mut mats: ResMut<Assets<BeamMaterial>>) {
    for b in beams.iter() {
        if let Some(mut m) = mats.get_mut(&b.0) {
            m.camera = camera.translation.extend(time.elapsed_secs_wrapped());
        }
    }
}

/// Turn the pulsars' beams.
pub fn spin_pulsars(time: Res<Time>, mut beams: Query<(&PulsarBeams, &mut Transform)>) {
    for (p, mut tr) in beams.iter_mut() {
        let a = time.elapsed_secs_wrapped() / p.period * std::f32::consts::TAU;
        let rest = Quat::from_rotation_arc(Vec3::Y, p.axis) * Quat::from_rotation_x(p.tilt);
        tr.rotation = Quat::from_axis_angle(p.axis, a) * rest;
    }
}

pub fn setup_sky(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let tex = images.add(textures::starfield(0x57A2));
    let mat = materials.add(StandardMaterial {
        base_color_texture: Some(tex),
        unlit: true,
        cull_mode: None,
        ..default()
    });
    // inside a huge sphere around the camera, beyond everything in a system
    commands.spawn((
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().uv(64, 32))),
        MeshMaterial3d(mat),
        Transform::from_scale(Vec3::splat(1.0e13)),
        NotShadowCaster,
        Sky,
        // (behind the target view's stand-in too)
        bevy::camera::visibility::RenderLayers::from_layers(&[0, crate::target_view::PROXY_LAYER]),
    ));
    // a light for each star of a binary (the second dark when there is
    // none); place_visuals aims and colours them
    for k in 0..2 {
        commands.spawn((
            DirectionalLight {
                illuminance: if k == 0 { DAYLIGHT } else { 0.0 },
                ..default()
            },
            Transform::default(),
            // the scene, and the player's own ship
            bevy::camera::visibility::RenderLayers::from_layers(&[0, crate::camera::OWN_SHIP_LAYER]),
            StarLight(k),
        ));
    }
    commands.insert_resource(GlobalAmbientLight {
        color: Color::WHITE,
        brightness: 4.0,
        affects_lightmapped_meshes: true,
    });
}

/// Spawn the meshes for the current system.
pub fn spawn_system_visuals(
    commands: &mut Commands,
    model: &mut SystemModel,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    world_mats: &mut Assets<WorldMaterial>,
    atmo_mats: &mut Assets<AtmosphereMaterial>,
    images: &mut Assets<Image>,
) {
    // with tangents, for the normal maps
    let sphere = meshes.add(Sphere::new(1.0).mesh().uv(256, 128).with_generated_tangents().unwrap());
    let mut docks = vec![Dock::default(); model.stations.len()];
    for (i, b) in model.bodies.iter().enumerate() {
        match b.kind {
            BodyKind::Star => {
                let st = *model.star_info(i);
                let c = st.color;
                let mat = materials.add(StandardMaterial {
                    base_color: Color::srgb(c[0], c[1], c[2]),
                    emissive: LinearRgba::rgb(c[0] * 40.0, c[1] * 40.0, c[2] * 40.0),
                    unlit: true,
                    ..default()
                });
                let mut e = commands.spawn((
                    Mesh3d(sphere.clone()),
                    MeshMaterial3d(mat),
                    Transform::from_scale(Vec3::splat(b.radius as f32)),
                    NotShadowCaster,
                    BodyVisual(i),
                    SystemEntity,
                ));
                // its glow round it, fading out, as on the title screen:
                // many faint shells (a neutron star's tight and hot,
                // blue-white, where its beams blaze out of it)
                {
                    let pulsar = st.pulsar.is_some();
                    let (spread, bright, col) = if pulsar { (1.2, 0.16, [c[0] * 0.75, c[1] * 0.9, c[2] * 1.2]) } else { (2.2, 0.07, c) };
                    let shell = meshes.add(Sphere::new(1.0).mesh().uv(48, 24));
                    // (under one node, grown with the distance: `star_glow`)
                    e.with_children(|g| {
                        g.spawn((Transform::default(), Visibility::Inherited, StarGlow(i))).with_children(|g| {
                        for n in 0..24 {
                            let f = n as f32 / 24.0;
                            let (k, a) = (1.02 + spread * f * f, bright * (1.0 - f).powi(2));
                            let m = materials.add(StandardMaterial { base_color: Color::srgba(col[0], col[1], col[2], a), unlit: true, alpha_mode: AlphaMode::Add, ..default() });
                            // (the main view's only: the target view, zoomed
                            // in, would see it grown huge)
                            g.spawn((Mesh3d(shell.clone()), MeshMaterial3d(m), Transform::from_scale(Vec3::splat(k)), NotShadowCaster, bevy::camera::visibility::RenderLayers::layer(crate::camera::ATMOSPHERE_LAYER)));
                        }
                        });
                    });
                }
                if let Some(p) = st.pulsar {
                    e.insert(PointStar);
                    // the beams: a shaft of light each way, glowing (a hot
                    // core, a soft sheath), turning with the star
                    let axis = Vec3::from(p.axis).normalize();
                    // (its material made by `make_beams`)
                    commands.spawn((
                        Mesh3d(meshes.add(beam_mesh(0.045))),
                        Transform::from_scale(Vec3::splat(BEAM_LENGTH)),
                        NotShadowCaster,
                        BodyVisual(i),
                        PulsarBeams { axis, tilt: p.tilt, period: p.period },
                        NewBeam(Vec4::new(c[0] * 0.6, c[1] * 0.8, c[2] * 1.2, 1.6)),
                        SystemEntity,
                    ));
                }
            }
            BodyKind::Planet | BodyKind::Moon | BodyKind::Asteroid => {
                let look = b.look.unwrap_or(Look::Barren);
                let rock = b.kind == BodyKind::Asteroid;
                let home = model.stations.iter().any(|&st| model.bodies[st].orbit.map(|o| o.parent) == Some(i));
                let w = surface_size(b, home);
                // a quick, small texture now; the full one is made in the
                // background (finish_surfaces swaps it in)
                let quick = textures::surface(look, b.seed, QUICK_W.min(w), w);
                let glow = quick.glow.map(|g| images.add(g));
                let mat = world_mats.add(WorldMaterial {
                    base: StandardMaterial {
                        base_color_texture: Some(images.add(quick.albedo)),
                        normal_map_texture: quick.normal.map(|n| images.add(n)),
                        perceptual_roughness: match look {
                            Look::Terran => 0.6,
                            Look::Metallic => 0.45,
                            _ => 0.95,
                        },
                        metallic: if look == Look::Metallic { 0.6 } else { 0.0 },
                        emissive: if glow.is_some() { LinearRgba::rgb(4.0, 4.0, 4.0) } else { LinearRgba::BLACK },
                        emissive_texture: glow,
                        ..default()
                    },
                    extension: detail_for(look, b.radius, QUICK_W.min(w), b.seed),
                });
                let pending = (w > QUICK_W).then(|| PendingSurface {
                    task: None,
                    look,
                    seed: b.seed,
                    // the station's planet first, then the biggest
                    order: if home { 0 } else { u32::MAX - w },
                    material: mat.clone(),
                    w,
                });
                let mesh = if rock { meshes.add(asteroid_mesh(b.seed)) } else { sphere.clone() };
                let mut e = commands.spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(mat),
                    Transform::from_scale(Vec3::splat(b.radius as f32)).with_rotation(b.equator.as_quat()),
                    NotShadowCaster,
                    BodyVisual(i),
                    SystemEntity,
                ));
                if rock {
                    e.insert(RockSpin(i));
                } else {
                    e.insert(Spin(0.002));
                }
                if let Some(p) = pending {
                    e.insert(p);
                }
                if let Some((colour, thick, bright)) = look.atmosphere() {
                    let k = 1.0 + thick;
                    let air = atmo_mats.add(AtmosphereMaterial {
                        centre: Vec4::new(0.0, 0.0, 0.0, b.radius as f32),
                        star: Vec4::new(0.0, 0.0, 0.0, b.radius as f32 * k),
                        colour: Vec4::new(colour[0], colour[1], colour[2], bright),
                        camera: Vec4::ZERO,
                    });
                    let shell = sphere.clone();
                    e.with_children(|c| {
                        c.spawn((
                            Mesh3d(shell),
                            MeshMaterial3d(air.clone()),
                            Transform::from_scale(Vec3::splat(k)),
                            NotShadowCaster,
                            AtmosphereShell(i, air),
                            // the main camera's only: its shader is given that camera's place
                            bevy::camera::visibility::RenderLayers::layer(crate::camera::ATMOSPHERE_LAYER),
                        ));
                    });
                }
                if let Some(r) = b.rings {
                    // the rings, in the equator (children turn with it)
                    let tint = match look {
                        Look::Jovian => [0.75, 0.68, 0.58],
                        Look::Saturnian => [0.92, 0.85, 0.7],
                        Look::IceGiant => [0.7, 0.78, 0.82],
                        _ => [0.85, 0.88, 0.9],
                    };
                    let ring_mat = materials.add(StandardMaterial {
                        base_color_texture: Some(images.add(textures::rings(r.seed, tint))),
                        alpha_mode: AlphaMode::Blend,
                        cull_mode: None,
                        double_sided: true,
                        perceptual_roughness: 1.0,
                        ..default()
                    });
                    e.with_children(|c| {
                        c.spawn((
                            Mesh3d(meshes.add(ring_mesh(r.inner as f32, r.outer as f32))),
                            MeshMaterial3d(ring_mat),
                            Transform::default(),
                            NotShadowCaster,
                        ));
                    });
                }
            }
            BodyKind::Station => {
                let k = model.station_no(i);
                let st = &model.info.stations[k];
                let (ports, shape) = crate::station::spawn(commands, i, st.seed, st.size(), st.shipyard, crate::factions::station_owner(st), meshes, materials, images);
                docks[k] = Dock { occupied: vec![None; ports.len()], near: vec![None; ports.len()], ports, shape };
            }
        }
    }
    model.docks = docks;
}

/// A flat ring in the XZ plane from `inner` to `outer`, both faces; u runs
/// across it (inner to outer), v round it.
fn ring_mesh(inner: f32, outer: f32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let n = 256;
    let mut pos = Vec::new();
    let mut nrm = Vec::new();
    let mut uv = Vec::new();
    let mut idx = Vec::new();
    for k in 0..=n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU;
        let (c, s) = (a.cos(), a.sin());
        for (r, u) in [(inner, 0.0), (outer, 1.0)] {
            pos.push([c * r, 0.0, s * r]);
            nrm.push([0.0, 1.0, 0.0]);
            uv.push([u, k as f32 / n as f32 * 8.0]);
        }
    }
    for k in 0..n as u32 {
        let (a, b, c, d) = (2 * k, 2 * k + 1, 2 * k + 2, 2 * k + 3);
        idx.extend([a, c, b, b, c, d]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

/// An asteroid's surface in its own frame, for radius 1: where the
/// direction `v` (a unit vector) meets it. Its mesh is a sphere moved out
/// to this.
pub fn asteroid_surface(seed: u64, v: Vec3) -> Vec3 {
    let mut rng = crate::rng::Rng::new(seed ^ 0xA57E);
    let squash = Vec3::new(rng.range(1.0, 1.12) as f32, rng.range(0.72, 0.9) as f32, rng.range(0.8, 1.0) as f32);
    let (x, y, z) = (v.x as f64, v.y as f64, v.z as f64);
    let big = crate::textures::fractal(seed, x * 1.5 + 5.0, y * 1.5 + 5.0, z * 1.5 + 5.0, 4);
    let small = crate::textures::fractal(seed ^ 0x55, x * 5.0, y * 5.0, z * 5.0, 3);
    let r = 0.85 + (big - 0.5) as f32 * 0.5 + (small - 0.5) as f32 * 0.12;
    v * r * squash
}

/// Whether `p` is inside body `i` at game time `t`: under a world's
/// surface, or an asteroid's own lumpy one (as it is turned then).
pub fn inside(model: &SystemModel, i: usize, p: DVec3, t: f64) -> bool {
    let b = &model.bodies[i];
    let rel = p - model.state(i, t).0;
    let d = rel.length();
    if b.kind != BodyKind::Asteroid {
        return d < b.radius;
    }
    // (its lumps reach no further than this)
    if d > b.radius * 1.35 {
        return false;
    }
    let local = rock_rotation(model, i, t).inverse() * rel.as_vec3();
    d < asteroid_surface(b.seed, local.normalize_or(Vec3::Y)).length() as f64 * b.radius
}

/// Where the line out from an asteroid's centre along `dir` meets its
/// surface as drawn (the mesh's flat facets, not the smooth shape they
/// approximate, so a lander stands on what is seen), and the facet's
/// outward normal: both in the asteroid's own frame, radius 1.
pub fn asteroid_ground(seed: u64, dir: Vec3) -> (Vec3, Vec3) {
    use bevy::mesh::{Indices, VertexAttributeValues};
    let dir = dir.normalize_or(Vec3::Y);
    let m = asteroid_mesh_shape(seed);
    let (Some(VertexAttributeValues::Float32x3(ps)), Some(Indices::U32(idx))) = (m.attribute(Mesh::ATTRIBUTE_POSITION), m.indices()) else {
        return (asteroid_surface(seed, dir), dir);
    };
    for tri in idx.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(ps[tri[k] as usize]));
        // Moller-Trumbore, the ray from the origin
        let (e1, e2) = (b - a, c - a);
        let h = dir.cross(e2);
        let det = e1.dot(h);
        if det.abs() < 1e-9 {
            continue;
        }
        let f = 1.0 / det;
        let s = -a;
        let u = f * s.dot(h);
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = s.cross(e1);
        let v = f * dir.dot(q);
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let t = f * e2.dot(q);
        if t > 0.0 {
            let n = e1.cross(e2).normalize_or(dir);
            return (dir * t, if n.dot(dir) < 0.0 { -n } else { n });
        }
    }
    (asteroid_surface(seed, dir), dir)
}

/// The asteroid's shape: an icosphere pushed in and out.
fn asteroid_mesh_shape(seed: u64) -> Mesh {
    use bevy::mesh::VertexAttributeValues;
    let mut m = Sphere::new(1.0).mesh().ico(5).unwrap();
    if let Some(VertexAttributeValues::Float32x3(ps)) = m.attribute_mut(Mesh::ATTRIBUTE_POSITION) {
        for p in ps.iter_mut() {
            *p = asteroid_surface(seed, Vec3::from(*p)).into();
        }
    }
    m
}

fn asteroid_mesh(seed: u64) -> Mesh {
    let mut m = asteroid_mesh_shape(seed);
    m.compute_smooth_normals();
    m.generate_tangents().unwrap();
    m
}

/// Fine detail drawn on worlds beyond their textures' resolution
/// (assets/shaders/surface_detail.wesl).
#[derive(Asset, bevy::render::render_resource::AsBindGroup, Reflect, Debug, Clone, Default)]
pub struct SurfaceDetail {
    /// the first octave's frequency (cycles per radius), how much it shades
    /// the colour, how tall the bumps are (a share of each octave's
    /// wavelength), how much it stretches along the latitude
    #[uniform(100)]
    pub params: Vec4,
    /// the radius (m), a seed
    #[uniform(100)]
    pub extra: Vec4,
}

impl bevy::pbr::MaterialExtension for SurfaceDetail {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/surface_detail.wesl".into()
    }

    fn deferred_fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/surface_detail.wesl".into()
    }
}

/// A planet's air (assets/shaders/atmosphere.wesl), on a shell round it.
#[derive(Asset, bevy::render::render_resource::AsBindGroup, Reflect, Debug, Clone)]
pub struct AtmosphereMaterial {
    /// the centre (render space) and radius; the star's position and the
    /// shell's radius; the colour and brightness; the camera's position
    #[uniform(0)]
    pub centre: Vec4,
    #[uniform(0)]
    pub star: Vec4,
    #[uniform(0)]
    pub colour: Vec4,
    #[uniform(0)]
    pub camera: Vec4,
}

impl Material for AtmosphereMaterial {
    fn fragment_shader() -> bevy::shader::ShaderRef {
        "shaders/atmosphere.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _: &bevy::pbr::MaterialPipeline,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _: &bevy::mesh::MeshVertexBufferLayoutRef,
        _: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        // both faces: the shader keeps the near one from outside, the far
        // one from inside
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// The shell of body `.0`'s atmosphere.
#[derive(Component)]
pub struct AtmosphereShell(pub usize, pub Handle<AtmosphereMaterial>);

/// Keep the atmospheres' positions (planet, star, camera) up to date: they
/// move every frame round the floating origin.
pub fn update_atmospheres(
    model: Res<SystemModel>,
    clock: Res<crate::player::SimClock>,
    ship: Res<crate::player::Ship>,
    camera: Single<&Transform, With<crate::player::ShipCamera>>,
    shells: Query<&AtmosphereShell>,
    mut mats: ResMut<Assets<AtmosphereMaterial>>,
) {
    for s in shells.iter() {
        let Some(mut m) = mats.get_mut(&s.1) else { continue };
        let (p, _) = model.state(s.0, clock.t);
        m.centre = (p - ship.pos).as_vec3().extend(m.centre.w);
        m.star = (-ship.pos).as_vec3().extend(m.star.w);
        m.camera = camera.translation.extend(0.0);
    }
}

/// The material worlds are drawn with.
pub type WorldMaterial = bevy::pbr::ExtendedMaterial<StandardMaterial, SurfaceDetail>;

/// The detail for a world of look `look`, radius `radius`, whose texture is
/// `w` texels round: it starts where the texture stops.
fn detail_for(look: Look, radius: f64, w: u32, seed: u64) -> SurfaceDetail {
    let (shade, bump, stretch) = match look {
        Look::Jovian | Look::Saturnian | Look::IceGiant | Look::Toxic => (0.08, 0.0, 5.0),
        Look::Terran => (0.18, 0.3, 1.0),
        Look::Ice => (0.2, 0.35, 1.0),
        Look::Desert => (0.3, 0.4, 1.0),
        Look::Lava => (0.3, 0.5, 1.0),
        Look::Barren => (0.35, 0.6, 1.0),
        Look::Rock | Look::Carbonaceous | Look::Metallic => (0.4, 0.7, 1.0),
    };
    SurfaceDetail {
        params: Vec4::new(w as f32 / (4.0 * std::f32::consts::PI), shade, bump, stretch),
        extra: Vec4::new(radius as f32, (seed % 997) as f32, 0.0, 0.0),
    }
}

/// the quick texture a world shows while its full one is made
const QUICK_W: u32 = 512;

/// How many texels round its equator a world's full texture has: the most
/// for the planet the station orbits (seen closest, longest), less for
/// smaller things.
fn surface_size(b: &Body, home: bool) -> u32 {
    match b.kind {
        BodyKind::Planet if home => 8192,
        BodyKind::Planet => 4096,
        BodyKind::Moon if b.radius > 1.0e6 => 4096,
        BodyKind::Moon => 2048,
        _ if b.radius > 3.0e4 => 2048,
        _ => 1024,
    }
}

/// A world's full texture being made in the background, for its material.
#[derive(Component)]
pub struct PendingSurface {
    /// being made (one at a time, so the game keeps running smoothly)
    task: Option<bevy::tasks::Task<textures::Surface>>,
    look: Look,
    seed: u64,
    /// which goes first: lowest
    order: u32,
    material: Handle<WorldMaterial>,
    /// for the detail, which starts where the new texture stops
    w: u32,
}

/// Swap in the full textures as they are finished.
pub fn finish_surfaces(
    mut commands: Commands,
    mut pending: Query<(Entity, &mut PendingSurface)>,
    mut materials: ResMut<Assets<WorldMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    // start the next when none is being made
    if !pending.iter().any(|(_, p)| p.task.is_some()) {
        if let Some((_, mut p)) = pending.iter_mut().min_by_key(|(_, p)| p.order) {
            let (look, seed, w) = (p.look, p.seed, p.w);
            p.task = Some(bevy::tasks::AsyncComputeTaskPool::get().spawn(async move { textures::surface(look, seed, w, w) }));
        }
    }
    for (e, mut p) in pending.iter_mut() {
        let Some(task) = p.task.as_mut() else {
            continue;
        };
        let Some(s) = bevy::tasks::block_on(bevy::tasks::futures_lite::future::poll_once(task)) else {
            continue;
        };
        if let Some(mut m) = materials.get_mut(&p.material) {
            m.base.base_color_texture = Some(images.add(s.albedo));
            m.base.normal_map_texture = s.normal.map(|n| images.add(n));
            if let Some(g) = s.glow {
                m.base.emissive_texture = Some(images.add(g));
            }
            m.extension.params.x = p.w as f32 / (4.0 * std::f32::consts::PI);
        }
        commands.entity(e).remove::<PendingSurface>();
    }
}

/// Despawn the current system's entities and spawn system `index`.
pub fn load_system(
    commands: &mut Commands,
    galaxy: &Galaxy,
    index: usize,
    old: &Query<Entity, With<SystemEntity>>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    world_mats: &mut Assets<WorldMaterial>,
    atmo_mats: &mut Assets<AtmosphereMaterial>,
    images: &mut Assets<Image>,
) -> SystemModel {
    for e in old.iter() {
        commands.entity(e).despawn();
    }
    let mut model = SystemModel::new(galaxy, index);
    spawn_system_visuals(commands, &mut model, meshes, materials, world_mats, atmo_mats, images);
    model
}

/// A star's glow (its shells under it), and which body the star is.
#[derive(Component)]
pub struct StarGlow(usize);

/// the least a star's glow spans, as a share of its distance (some ten
/// degrees across): far off, it still glows as on the title screen
const GLOW_MIN: f32 = 0.05;
/// a neutron star is drawn no smaller than this share of its distance
/// (a bright point)
pub const POINT_STAR: f32 = 0.0012;

/// Grow each star's glow with its distance, so far off it still shows (a
/// soft halo some degrees across); close in, as it is (a few radii).
pub fn star_glow(model: Res<SystemModel>, clock: Res<crate::player::SimClock>, ship: Res<crate::player::Ship>, mut glows: Query<(&StarGlow, &mut Transform)>) {
    for (g, mut tr) in glows.iter_mut() {
        if g.0 >= model.bodies.len() {
            continue;
        }
        let d = (model.state(g.0, clock.t).0 - ship.pos).length() as f32;
        // (a neutron star is drawn as a point, its scale grown with the
        // distance: its glow is by that, and tighter)
        let pulsar = model.info.star.pulsar.is_some() && g.0 == 0;
        let r = if pulsar { (model.bodies[g.0].radius as f32).max(d * POINT_STAR) } else { model.bodies[g.0].radius as f32 };
        let k = (d * if pulsar { 0.02 } else { GLOW_MIN } / r).max(1.0);
        tr.scale = Vec3::splat(k);
    }
}

pub fn spin(time: Res<Time>, sim: Res<crate::player::SimClock>, model: Res<SystemModel>, mut q: Query<(&mut Transform, &Spin), Without<RockSpin>>, mut rocks: Query<(&mut Transform, &RockSpin), Without<Spin>>) {
    let dt = time.delta_secs() * sim.accel as f32;
    for (mut t, s) in q.iter_mut() {
        t.rotate_local_y(s.0 * dt.min(10.0));
    }
    for (mut t, r) in rocks.iter_mut() {
        if r.0 < model.bodies.len() {
            t.rotation = rock_rotation(&model, r.0, sim.t);
        }
    }
}

#[cfg(test)]
mod binary_tests {
    use super::*;

    /// A binary's stars go round each other about the system's centre: it
    /// stays their centre of mass, they stay the same distance apart, and
    /// each moves at the speed its orbit asks (real two-body motion).
    #[test]
    fn binary_stars_orbit_each_other() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        let mut seen = 0;
        for i in 0..g.systems.len() {
            let m = SystemModel::new(&g, i);
            let Some(c) = &m.info.companion else { continue };
            seen += 1;
            let b = m.bodies.len() - 1;
            assert_eq!(m.bodies[b].kind, BodyKind::Star);
            let (m1, m2) = (m.bodies[0].mu, m.bodies[b].mu);
            for k in 0..8 {
                let t = k as f64 * 3.7e4;
                let ((p1, v1), (p2, v2)) = (m.state(0, t), m.state(b, t));
                let centre = (p1 * m1 + p2 * m2) / (m1 + m2);
                assert!(centre.length() < c.orbit_radius * 1e-9, "the centre of mass moves");
                assert!(((p1 - p2).length() / c.orbit_radius - 1.0).abs() < 1e-9);
                // the relative speed of a circular two-body orbit
                let want = ((m1 + m2) / c.orbit_radius).sqrt();
                assert!(((v1 - v2).length() / want - 1.0).abs() < 1e-9);
            }
            // the planets go round both, clear of them
            let first = m.bodies.iter().filter(|b| b.kind == BodyKind::Planet).map(|b| b.orbit.unwrap().radius).fold(f64::MAX, f64::min);
            assert!(first > c.orbit_radius * 3.9);
        }
        assert!(seen > 10);
    }
}
