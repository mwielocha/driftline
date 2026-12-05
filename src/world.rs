//! The current star system: an exact orbit model (64-bit, metres, centred
//! on the star) and its visuals, which are re-centred on the ship every
//! frame (a floating origin) so huge distances render without jitter.

use crate::galaxy::{self, Galaxy, PlanetKind, SystemInfo};
use crate::textures;
use bevy::light::NotShadowCaster;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BodyKind {
    Star,
    Planet,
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
}

pub struct Body {
    pub name: String,
    pub kind: BodyKind,
    pub radius: f64,
    /// G*M; 0 for things too small to pull
    pub mu: f64,
    pub orbit: Option<Orbit>,
}

#[derive(Resource)]
pub struct SystemModel {
    pub index: usize,
    pub info: SystemInfo,
    /// star first, then planets, then the station; parents before children
    pub bodies: Vec<Body>,
    pub station: usize,
    /// the station's docking ports, filled in when its visuals are built
    pub ports: Vec<crate::station::DockPort>,
    /// the station's solid parts, filled in with its visuals
    pub shape: crate::station::StationShape,
    /// which NPC ship (by id) holds each docking port, docked or docking
    pub occupied: Vec<Option<u32>>,
}

impl SystemModel {
    pub fn new(galaxy: &Galaxy, index: usize) -> Self {
        let info = galaxy::generate_system(&galaxy.systems[index]);
        let mut bodies = vec![Body {
            name: galaxy.systems[index].name.clone(),
            kind: BodyKind::Star,
            radius: info.star.radius,
            mu: info.star.mu,
            orbit: None,
        }];
        for p in &info.planets {
            bodies.push(Body {
                name: p.name.clone(),
                kind: BodyKind::Planet,
                radius: p.radius,
                mu: p.mu,
                orbit: Some(Orbit {
                    parent: 0,
                    radius: p.orbit_radius,
                    omega: (info.star.mu / p.orbit_radius.powi(3)).sqrt(),
                    phase: p.phase,
                }),
            });
        }
        let parent = 1 + info.station.planet;
        let r = info.station.orbit_radius;
        bodies.push(Body {
            name: info.station.name.clone(),
            kind: BodyKind::Station,
            radius: 300.0,
            mu: 0.0,
            orbit: Some(Orbit {
                parent,
                radius: r,
                omega: (bodies[parent].mu / r.powi(3)).sqrt(),
                phase: info.station.phase,
            }),
        });
        let station = bodies.len() - 1;
        SystemModel {
            index,
            info,
            bodies,
            station,
            ports: Vec::new(),
            shape: Default::default(),
            occupied: Vec::new(),
        }
    }

    /// The station's position, velocity and attitude at time `t`: its +Y
    /// points away from its planet.
    pub fn station_frame(&self, t: f64) -> (DVec3, DVec3, DQuat) {
        let (p, v) = self.state(self.station, t);
        let parent = self.bodies[self.station].orbit.unwrap().parent;
        let out = (p - self.state(parent, t).0).normalize();
        (p, v, DQuat::from_rotation_arc(DVec3::Y, out))
    }

    /// The direction of the star, in the station's frame, at time `t`.
    pub fn sun_at_station(&self, t: f64) -> Vec3 {
        let (p, _, q) = self.station_frame(t);
        (q.inverse() * -p).normalize_or_zero().as_vec3()
    }

    /// Where the nose of a ship at port `i` touches, and the way the port
    /// faces (system frame), at time `t`.
    pub fn port_frame(&self, i: usize, t: f64) -> (DVec3, DVec3) {
        let (p, _, q) = self.station_frame(t);
        let port = self.ports[i];
        (p + q * port.pos.as_dvec3(), q * port.dir.as_dvec3())
    }

    /// Where a ship docked at port `i` is: its nose (the docking probe,
    /// `nose` metres ahead of its centre) in the port, facing the station.
    pub fn docked_pose(&self, i: usize, t: f64, nose: f64) -> (DVec3, DVec3, DQuat) {
        let (p, v, q) = self.station_frame(t);
        let Some(port) = self.ports.get(i) else {
            return (p, v, q);
        };
        let dir = port.dir.as_dvec3();
        let face = p + q * port.pos.as_dvec3();
        let pos = face + q * dir * nose;
        // the ship's forward is -Z; it points into the port
        let rot = q * DQuat::from_rotation_arc(DVec3::NEG_Z, -dir);
        (pos, v, rot)
    }

    /// position and velocity of body `i` at time `t` (relative to the star)
    pub fn state(&self, i: usize, t: f64) -> (DVec3, DVec3) {
        match self.bodies[i].orbit {
            None => (DVec3::ZERO, DVec3::ZERO),
            Some(o) => {
                let (pp, pv) = self.state(o.parent, t);
                let a = o.phase + o.omega * t;
                let pos = DVec3::new(a.cos(), 0.0, -a.sin()) * o.radius;
                let vel = DVec3::new(-a.sin(), 0.0, -a.cos()) * (o.radius * o.omega);
                (pp + pos, pv + vel)
            }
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

#[derive(Component)]
pub struct Sky;

#[derive(Component)]
pub struct StarLight;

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
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 12_000.0,
            ..default()
        },
        Transform::default(),
        StarLight,
    ));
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
    images: &mut Assets<Image>,
) {
    let sphere = meshes.add(Sphere::new(1.0).mesh().uv(192, 96));
    let mut ports = Vec::new();
    let mut shape = Default::default();
    for (i, b) in model.bodies.iter().enumerate() {
        match b.kind {
            BodyKind::Star => {
                let c = model.info.star.color;
                let mat = materials.add(StandardMaterial {
                    base_color: Color::srgb(c[0], c[1], c[2]),
                    emissive: LinearRgba::rgb(c[0] * 40.0, c[1] * 40.0, c[2] * 40.0),
                    unlit: true,
                    ..default()
                });
                commands.spawn((
                    Mesh3d(sphere.clone()),
                    MeshMaterial3d(mat),
                    Transform::from_scale(Vec3::splat(b.radius as f32)),
                    NotShadowCaster,
                    BodyVisual(i),
                    SystemEntity,
                ));
            }
            BodyKind::Planet => {
                let p = &model.info.planets[i - 1];
                let tex = images.add(textures::planet(p.kind, p.seed));
                let mat = materials.add(StandardMaterial {
                    base_color_texture: Some(tex),
                    perceptual_roughness: if p.kind == PlanetKind::Ocean { 0.6 } else { 0.95 },
                    metallic: 0.0,
                    ..default()
                });
                commands.spawn((
                    Mesh3d(sphere.clone()),
                    MeshMaterial3d(mat),
                    Transform::from_scale(Vec3::splat(b.radius as f32)),
                    NotShadowCaster,
                    BodyVisual(i),
                    Spin(0.002),
                    SystemEntity,
                ));
            }
            BodyKind::Station => {
                (ports, shape) = crate::station::spawn(
                    commands,
                    i,
                    model.info.station.seed,
                    model.info.station.size(),
                    meshes,
                    materials,
                    images,
                );
            }
        }
    }
    model.occupied = vec![None; ports.len()];
    model.ports = ports;
    model.shape = shape;
}

/// Despawn the current system's entities and spawn system `index`.
pub fn load_system(
    commands: &mut Commands,
    galaxy: &Galaxy,
    index: usize,
    old: &Query<Entity, With<SystemEntity>>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> SystemModel {
    for e in old.iter() {
        commands.entity(e).despawn();
    }
    let mut model = SystemModel::new(galaxy, index);
    spawn_system_visuals(commands, &mut model, meshes, materials, images);
    model
}

pub fn spin(time: Res<Time>, sim: Res<crate::player::SimClock>, mut q: Query<(&mut Transform, &Spin)>) {
    let dt = time.delta_secs() * sim.accel as f32;
    for (mut t, s) in q.iter_mut() {
        t.rotate_local_y(s.0 * dt.min(10.0));
    }
}
