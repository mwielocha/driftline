//! The current star system: an exact orbit model (64-bit, metres, centred
//! on the star) and its visuals, which are re-centred on the ship every
//! frame (a floating origin) so huge distances render without jitter.

use crate::galaxy::{self, Galaxy, PlanetKind, SystemInfo};
use crate::textures;
use bevy::light::NotShadowCaster;
use bevy::math::DVec3;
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
        }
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
    model: &SystemModel,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    let sphere = meshes.add(Sphere::new(1.0).mesh().uv(192, 96));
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
            BodyKind::Station => spawn_station(commands, i, meshes, materials),
        }
    }
}

/// A ring station: a hub, a spinning habitat ring on spokes and a lit
/// docking bay on the hub's face.
fn spawn_station(
    commands: &mut Commands,
    index: usize,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    let hull = materials.add(StandardMaterial {
        base_color: Color::srgb(0.62, 0.64, 0.68),
        perceptual_roughness: 0.5,
        metallic: 0.6,
        ..default()
    });
    let dark = materials.add(StandardMaterial {
        base_color: Color::srgb(0.2, 0.21, 0.24),
        perceptual_roughness: 0.7,
        ..default()
    });
    let lights = materials.add(StandardMaterial {
        base_color: Color::srgb(0.6, 0.9, 1.0),
        emissive: LinearRgba::rgb(2.0, 6.0, 9.0),
        ..default()
    });
    let ring = meshes.add(Torus::new(230.0, 270.0));
    let hub = meshes.add(Cylinder::new(60.0, 260.0));
    let spoke = meshes.add(Cuboid::new(16.0, 16.0, 460.0));
    let bay = meshes.add(Cuboid::new(70.0, 30.0, 6.0));
    let beacon = meshes.add(Sphere::new(6.0).mesh().ico(2).unwrap());

    commands
        .spawn((
            Transform::default(),
            Visibility::default(),
            BodyVisual(index),
            SystemEntity,
        ))
        .with_children(|s| {
            // the hub's axis is the station's Y; the bay faces +Y
            s.spawn((Mesh3d(hub), MeshMaterial3d(hull.clone()), Transform::default()));
            s.spawn((
                Mesh3d(bay),
                MeshMaterial3d(lights.clone()),
                Transform::from_xyz(0.0, 131.0, 0.0)
                    .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            ));
            for y in [-150.0, 150.0] {
                s.spawn((
                    Mesh3d(beacon.clone()),
                    MeshMaterial3d(lights.clone()),
                    Transform::from_xyz(0.0, y, 0.0),
                ));
            }
            s.spawn((Transform::default(), Visibility::default(), Spin(0.05)))
                .with_children(|r| {
                    r.spawn((Mesh3d(ring), MeshMaterial3d(hull.clone()), Transform::default()));
                    for k in 0..3 {
                        let a = k as f32 * std::f32::consts::TAU / 6.0;
                        r.spawn((
                            Mesh3d(spoke.clone()),
                            MeshMaterial3d(dark.clone()),
                            Transform::from_rotation(Quat::from_rotation_y(a)),
                        ));
                    }
                });
        });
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
    let model = SystemModel::new(galaxy, index);
    spawn_system_visuals(commands, &model, meshes, materials, images);
    model
}

pub fn spin(time: Res<Time>, sim: Res<crate::player::SimClock>, mut q: Query<(&mut Transform, &Spin)>) {
    let dt = time.delta_secs() * sim.accel as f32;
    for (mut t, s) in q.iter_mut() {
        t.rotate_local_y(s.0 * dt.min(10.0));
    }
}
