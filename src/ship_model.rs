//! The player's ship, modelled on the Apollo command and service module:
//! a conical capsule on a cylindrical service module, with the main engine
//! bell at the back and four attitude thruster quads around the middle.
//! Built in code from lathe profiles, in metres. The nose points along -Z,
//! like the ship's forward direction.
//!
//! The main engine shows an exhaust plume while thrusting; each attitude
//! nozzle shows a puff when it fires, worked out from the turn being made
//! and the retro thrust.

use crate::player::Ship;
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

/// The ship model's root; at the origin (the floating origin is the ship).
#[derive(Component)]
pub struct ShipModel;

#[derive(Component)]
pub struct MainPlume;

/// An attitude nozzle: where it is and which way its exhaust goes, in the
/// ship's frame.
#[derive(Component)]
pub struct RcsPuff {
    pos: Vec3,
    exhaust: Vec3,
}

/// service module radius
const R: f32 = 1.96;
/// where the attitude quads sit along the service module
const QUAD_Z: f32 = 1.3;
/// where the engine bell ends
const BELL_EXIT_Z: f32 = 8.2;

/// A surface of revolution around the Z axis. `profile` is (radius, z)
/// along the outside, from nose to tail; each segment of it becomes a band
/// with its own normals, so corners in the profile stay sharp.
pub(crate) fn lathe(profile: &[(f32, f32)], sides: usize) -> Mesh {
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut nrm: Vec<[f32; 3]> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    for w in profile.windows(2) {
        let ((r0, z0), (r1, z1)) = (w[0], w[1]);
        let (dr, dz) = (r1 - r0, z1 - z0);
        let len = (dr * dr + dz * dz).sqrt();
        if len < 1e-6 {
            continue;
        }
        // outward normal in the (r, z) plane, for a nose-to-tail profile
        let (nr, nz) = (dz / len, -dr / len);
        let base = pos.len() as u32;
        for j in 0..=sides {
            let a = j as f32 / sides as f32 * TAU;
            let (s, c) = a.sin_cos();
            for (r, z) in [(r0, z0), (r1, z1)] {
                pos.push([r * c, r * s, z]);
                nrm.push([nr * c, nr * s, nz]);
                uv.push([j as f32 / sides as f32, z]);
            }
        }
        for j in 0..sides as u32 {
            let (a0, a1, b0, b1) = (base + 2 * j, base + 2 * j + 1, base + 2 * j + 2, base + 2 * j + 3);
            // wind each triangle so it faces along the normal
            for tri in [[a0, b0, a1], [a1, b0, b1]] {
                let p = |i: u32| Vec3::from(pos[i as usize]);
                let n = (p(tri[1]) - p(tri[0])).cross(p(tri[2]) - p(tri[0]));
                let want = Vec3::from(nrm[tri[0] as usize]) + Vec3::from(nrm[tri[2] as usize]);
                if n.dot(want) >= 0.0 {
                    idx.extend(tri);
                } else {
                    idx.extend([tri[0], tri[2], tri[1]]);
                }
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

/// An exhaust plume along +Z, base at z = 0 (radius about 1), fading out
/// by z = 1: nested open cylinders, each faint, so they add up to a bright
/// core with soft sides. The colour is in the vertices and fades along the
/// length (the outer layers sooner), so with additive blending the plume
/// thins out instead of ending in a hard edge.
fn flame() -> Mesh {
    const LAYERS: usize = 8;
    // enough rings along the length for a smooth fade
    let profiles: Vec<Vec<(f32, f32)>> = (0..LAYERS)
        .map(|i| {
            let r = 0.25 + 0.95 * i as f32 / (LAYERS - 1) as f32;
            (0..=12).map(|k| (k as f32 / 12.0, k as f32 / 12.0)).map(|(t, z)| (r * (1.0 + 0.12 * t), z)).collect()
        })
        .collect();
    let layers: Vec<(&[(f32, f32)], [f32; 3], f32)> = profiles
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let t = i as f32 / (LAYERS - 1) as f32;
            (&p[..], [0.1, 0.1, 0.096], 1.0 - 0.55 * t)
        })
        .collect();
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut col: Vec<[f32; 4]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    for (profile, c, fade) in layers {
        let m = lathe(profile, 32);
        let base = pos.len() as u32;
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else {
            continue;
        };
        for v in p {
            let k = (1.0 - v[2] / fade).clamp(0.0, 1.0).powf(1.6);
            col.push([c[0] * k, c[1] * k, c[2] * k, 1.0]);
            pos.push(*v);
        }
        if let Some(Indices::U32(i)) = m.indices() {
            idx.extend(i.iter().map(|i| i + base));
        }
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

fn mat(materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], metallic: f32, rough: f32) -> Handle<StandardMaterial> {
    materials.add(StandardMaterial {
        base_color: Color::srgb(rgb[0], rgb[1], rgb[2]),
        metallic,
        perceptual_roughness: rough,
        ..default()
    })
}

/// A transform that places a part on the side of the ship at angle `a`
/// (around Z), radius `r`, depth `z`, with its local +Y facing outwards.
fn on_side(a: f32, r: f32, z: f32) -> Transform {
    let out = Vec3::new(a.cos(), a.sin(), 0.0);
    Transform::from_translation(out * r + Vec3::Z * z).with_rotation(Quat::from_rotation_arc(Vec3::Y, out))
}

pub fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // capsule: docking probe, tunnel, a rounded shoulder into the cone, the
    // heat shield on the back
    let capsule = meshes.add(lathe(
        &[
            (0.0, -3.62),
            (0.30, -3.62),
            (0.42, -3.50),
            (0.42, -3.05),
            (0.62, -3.05),
            (0.70, -2.95),
            (1.90, -0.25),
            (1.96, -0.12),
            (1.96, 0.0),
            (1.70, 0.12),
            (0.0, 0.28),
        ],
        64,
    ));
    // docking probe
    let probe = meshes.add(lathe(&[(0.0, -4.35), (0.05, -4.3), (0.05, -3.9), (0.22, -3.65), (0.22, -3.62)], 16));
    // service module: a cylinder with a sloped aft bulkhead
    let sm = meshes.add(lathe(
        &[(0.0, 0.32), (R, 0.32), (R, 5.3), (1.55, 5.55), (0.55, 5.6), (0.0, 5.6)],
        64,
    ));
    // engine bell: a flared curve from throat to exit
    let bell_profile: Vec<(f32, f32)> = (0..=16)
        .map(|i| {
            let s = i as f32 / 16.0;
            (0.32 + 0.98 * s.powf(0.6), 5.5 + (BELL_EXIT_Z - 5.5) * s)
        })
        .collect();
    let bell = meshes.add(lathe(&bell_profile, 48));
    let band = meshes.add(lathe(&[(R + 0.015, 0.0), (R + 0.015, 0.18)], 64));

    let capsule_mat = mat(&mut materials, [0.86, 0.87, 0.9], 0.7, 0.28);
    let sm_mat = mat(&mut materials, [0.82, 0.83, 0.85], 0.25, 0.45);
    let dark_mat = mat(&mut materials, [0.18, 0.18, 0.2], 0.3, 0.6);
    let radiator_mat = mat(&mut materials, [0.94, 0.95, 0.96], 0.0, 0.7);
    let quad_mat = mat(&mut materials, [0.55, 0.56, 0.58], 0.6, 0.4);
    let window_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.05, 0.07, 0.1),
        metallic: 0.0,
        perceptual_roughness: 0.08,
        reflectance: 0.9,
        ..default()
    });
    let bell_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.31, 0.33),
        metallic: 0.8,
        perceptual_roughness: 0.4,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    // unlit and added on top; the flame's colours are in its vertices and
    // this scales them up so the core feeds the bloom
    let flame_mat = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(3.0, 3.0, 3.0),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        ..default()
    });

    let cuboid = |meshes: &mut Assets<Mesh>, x: f32, y: f32, z: f32| meshes.add(Cuboid::new(x, y, z));
    let window = cuboid(&mut meshes, 0.32, 0.03, 0.4);
    let hatch = cuboid(&mut meshes, 0.75, 0.03, 0.8);
    let quad_box = cuboid(&mut meshes, 0.55, 0.3, 0.55);
    let nozzle = meshes.add(Cylinder::new(0.05, 0.22));
    let radiator = cuboid(&mut meshes, 1.3, 0.04, 2.6);
    let boom = cuboid(&mut meshes, 0.1, 1.4, 0.1);
    let dish = meshes.add(Cylinder::new(0.4, 0.06));
    let flame = meshes.add(flame());

    let root = commands
        .spawn((Transform::default(), Visibility::Hidden, ShipModel))
        .id();
    let part = |commands: &mut Commands, mesh: &Handle<Mesh>, m: &Handle<StandardMaterial>, t: Transform| {
        let e = commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m.clone()), t, NotShadowCaster)).id();
        commands.entity(root).add_child(e);
        e
    };

    part(&mut commands, &capsule, &capsule_mat, Transform::default());
    part(&mut commands, &probe, &dark_mat, Transform::default());
    part(&mut commands, &sm, &sm_mat, Transform::default());
    part(&mut commands, &bell, &bell_mat, Transform::default());
    for z in [0.32, 2.6, 5.12] {
        part(&mut commands, &band, &dark_mat, Transform::from_xyz(0.0, 0.0, z));
    }

    // windows and the hatch on the cone; the cone's slope tilts them
    let slope = (1.90f32 - 0.70).atan2(2.7);
    let on_cone = |a: f32, z: f32| {
        let r = 0.70 + (z + 2.95) / 2.7 * 1.20 + 0.01;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let n = (out * slope.cos() - Vec3::Z * slope.sin()).normalize();
        let up = (Vec3::Z - n * n.z).normalize(); // along the slope
        let rot = Quat::from_mat3(&Mat3::from_cols(n.cross(up), n, up));
        Transform::from_translation(out * r + Vec3::Z * z).with_rotation(rot)
    };
    for a in [-0.75f32, 0.75] {
        part(&mut commands, &window, &window_mat, on_cone(FRAC_PI_2 + a, -1.55));
    }
    part(&mut commands, &hatch, &dark_mat, on_cone(FRAC_PI_2, -1.1));
    for a in [FRAC_PI_2 + 1.6, FRAC_PI_2 - 1.6] {
        part(&mut commands, &window, &window_mat, on_cone(a, -1.0));
    }

    // radiator panels on the service module
    for a in [0.25f32, 0.25 + std::f32::consts::PI] {
        part(&mut commands, &radiator, &radiator_mat, on_side(a, R + 0.02, 3.6));
    }

    // high-gain antenna on a boom by the engine
    let a = -2.3f32;
    let out = Vec3::new(a.cos(), a.sin(), 0.0);
    part(&mut commands, &boom, &dark_mat, Transform::from_translation(out * (R + 0.7) + Vec3::Z * 5.2).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)));
    for (dx, dy) in [(-0.45, -0.45), (0.45, -0.45), (-0.45, 0.45), (0.45, 0.45)] {
        let side = Vec3::new(-out.y, out.x, 0.0);
        let p = out * (R + 1.4) + Vec3::Z * 5.2 + side * dx + Vec3::Z * dy;
        part(&mut commands, &dish, &dark_mat, Transform::from_translation(p).with_rotation(Quat::from_rotation_arc(Vec3::Y, Vec3::Z)));
    }

    // main engine plume
    let plume = commands
        .spawn((
            Mesh3d(flame.clone()),
            MeshMaterial3d(flame_mat.clone()),
            Transform::from_xyz(0.0, 0.0, BELL_EXIT_Z - 0.5),
            Visibility::Hidden,
            NotShadowCaster,
            MainPlume,
        ))
        .id();
    commands.entity(root).add_child(plume);

    // four attitude quads, each with nozzles fore, aft and to both sides
    for k in 0..4 {
        let a = k as f32 * FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let tangent = Vec3::new(-out.y, out.x, 0.0);
        let centre = out * (R + 0.15) + Vec3::Z * QUAD_Z;
        part(&mut commands, &quad_box, &quad_mat, on_side(a, R + 0.15, QUAD_Z));
        for dir in [Vec3::Z, -Vec3::Z, tangent, -tangent] {
            let tip = centre + dir * 0.38;
            part(&mut commands, &nozzle, &dark_mat, Transform::from_translation(centre + dir * 0.3).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)));
            // the flame burns along +Z; point it along the exhaust
            let e = commands
                .spawn((
                    Mesh3d(flame.clone()),
                    MeshMaterial3d(flame_mat.clone()),
                    Transform::from_translation(tip).with_rotation(Quat::from_rotation_arc(Vec3::Z, dir)),
                    Visibility::Hidden,
                    NotShadowCaster,
                    RcsPuff { pos: tip, exhaust: dir },
                ))
                .id();
            commands.entity(root).add_child(e);
        }
    }
}

/// Follow the ship's attitude, and show the engines that are firing.
pub fn animate(
    ship: Res<Ship>,
    time: Res<Time>,
    view: Res<crate::camera::View>,
    mut root: Single<(&mut Transform, &mut Visibility), (With<ShipModel>, Without<MainPlume>, Without<RcsPuff>)>,
    mut plume: Single<(&mut Transform, &mut Visibility), (With<MainPlume>, Without<RcsPuff>)>,
    mut puffs: Query<(&RcsPuff, &mut Transform, &mut Visibility), Without<MainPlume>>,
) {
    *root.1 = if view.external { Visibility::Inherited } else { Visibility::Hidden };
    root.0.translation = Vec3::ZERO;
    root.0.rotation = ship.rot.as_quat();

    // a little flicker so the flames look alive
    let flicker = 1.0 + 0.08 * (time.elapsed_secs() * 47.0).sin() * (time.elapsed_secs() * 31.0).cos();
    if ship.thrust > 0.0 {
        *plume.1 = Visibility::Inherited;
        // from inside the bell, burning aft
        plume.0.scale = Vec3::new(1.05, 1.05, 11.0 * flicker);
    } else {
        *plume.1 = Visibility::Hidden;
    }

    // which nozzles fire: those whose push turns the ship the way the
    // thrusters are working, and the forward-facing ones for retro thrust
    let torque = ship.torque.as_vec3();
    let retro = if ship.thrust < 0.0 { 1.0 } else { 0.0 };
    for (p, mut t, mut vis) in puffs.iter_mut() {
        let force = -p.exhaust;
        let turn = p.pos.cross(force).normalize_or_zero().dot(torque).max(0.0);
        let back = force.dot(Vec3::Z).max(0.0) * retro;
        let s = (turn + back).min(1.0);
        if s > 0.05 {
            *vis = Visibility::Inherited;
            t.scale = Vec3::new(0.07, 0.07, 0.9 * s.sqrt() * flicker);
        } else {
            *vis = Visibility::Hidden;
        }
    }
}
