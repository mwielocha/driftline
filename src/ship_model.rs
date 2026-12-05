//! The player's ship model, built in code for its class (ships.rs): the
//! capsule (an Apollo-style command and service module from lathe
//! profiles), or a cargo ship from its design numbers. In metres; the nose
//! points along -Z, like the ship's forward direction. The model is rebuilt
//! when the class changes.
//!
//! The main engine shows an exhaust plume while thrusting; each attitude
//! nozzle shows a puff when it fires, worked out from the turn being made
//! and the retro thrust.

use crate::player::{Ship, ShipCamera};
use crate::ships::{CLASSES, CONTAINER_L, CONTAINER_W, CapsuleKind, Design, Freighter, LAYER};
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

/// The ship model's root; at the origin (the floating origin is the ship).
#[derive(Component)]
pub struct ShipModel;

/// The glowing disc in the main drive's nozzle, `size` times the capsule's.
#[derive(Component)]
pub struct MainPlume {
    size: f32,
}

/// A glow sprite behind the main engine, `size` metres across.
#[derive(Component)]
pub struct Glow {
    size: f32,
}

/// An attitude nozzle: where it is and which way its exhaust goes, in the
/// ship's frame.
#[derive(Component)]
pub struct RcsPuff {
    pos: Vec3,
    exhaust: Vec3,
    size: f32,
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

/// Like `lathe`, but flat-shaded round the axis: each of the `sides`
/// panels faces straight out, for faceted shapes.
fn lathe_flat(profile: &[(f32, f32)], sides: usize) -> Mesh {
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut nrm: Vec<[f32; 3]> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    for w in profile.windows(2) {
        let ((r0, z0), (r1, z1)) = (w[0], w[1]);
        for j in 0..sides {
            let (a0, a1) = (j as f32 / sides as f32 * TAU, (j + 1) as f32 / sides as f32 * TAU);
            let p = |r: f32, a: f32, z: f32| Vec3::new(r * a.cos(), r * a.sin(), z);
            let q = [p(r0, a0, z0), p(r0, a1, z0), p(r1, a1, z1), p(r1, a0, z1)];
            let mid = (a0 + a1) * 0.5;
            let mut n = (q[1] - q[0]).cross(q[3] - q[0]);
            if n.length_squared() < 1e-10 {
                n = (q[2] - q[1]).cross(q[3] - q[1]);
            }
            let mut n = n.normalize_or_zero();
            let out = Vec3::new(mid.cos(), mid.sin(), 0.0) + Vec3::Z * (if z1 > z0 { 0.0 } else { 1.0 });
            let flip = n.dot(out) < 0.0 && n.dot(Vec3::new(mid.cos(), mid.sin(), 0.0)).abs() > 1e-3
                || (n.dot(Vec3::new(mid.cos(), mid.sin(), 0.0)).abs() <= 1e-3 && n.z.signum() != (if r1 < r0 { 1.0 } else { -1.0 }));
            if flip {
                n = -n;
            }
            let base = pos.len() as u32;
            for v in q {
                pos.push(v.into());
                nrm.push(n.into());
                uv.push([j as f32 / sides as f32, v.z]);
            }
            let tri = |a: u32, b: u32, c: u32, pos: &Vec<[f32; 3]>| {
                let (pa, pb, pc) = (Vec3::from(pos[a as usize]), Vec3::from(pos[b as usize]), Vec3::from(pos[c as usize]));
                if (pb - pa).cross(pc - pa).dot(n) >= 0.0 { [a, b, c] } else { [a, c, b] }
            };
            idx.extend(tri(base, base + 1, base + 2, &pos));
            idx.extend(tri(base, base + 2, base + 3, &pos));
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

/// An ion-drive glow along +Z, base at z = 0 (radius about 1), gone by
/// z = 1: a blazing white disc filling the nozzle, brighter in a ring,
/// inside a short bulb of blue light, white at its heart and deep blue at
/// its edges. Nested shells, each faint, add up to the bright core and soft
/// sides; the colour is in the vertices and fades along the length, so
/// with additive blending and bloom it glows rather than looks solid.
fn flame(shells: bool) -> Mesh {
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut col: Vec<[f32; 4]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let mut add = |profile: &[(f32, f32)], colour: &dyn Fn(f32, f32) -> [f32; 3]| {
        let m = lathe(profile, 40);
        let base = pos.len() as u32;
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else {
            return;
        };
        for v in p {
            let c = colour((v[0] * v[0] + v[1] * v[1]).sqrt(), v[2]);
            col.push([c[0], c[1], c[2], 1.0]);
            pos.push(*v);
        }
        if let Some(Indices::U32(i)) = m.indices() {
            idx.extend(i.iter().map(|i| i + base));
        }
    };

    // the glow: nested half-ellipsoids, round domes of light hanging off
    // the nozzle, small and white inside, wide, dim and blue outside
    const SHELLS: usize = 10;
    for i in 0..if shells { SHELLS } else { 0 } {
        let t = i as f32 / (SHELLS - 1) as f32;
        let r0 = 0.35 + 1.65 * t;
        let len = 0.25 + 0.75 * t;
        let profile: Vec<(f32, f32)> = (0..=16)
            .map(|k| {
                let a = k as f32 / 16.0 * std::f32::consts::FRAC_PI_2;
                (r0 * a.cos(), len * a.sin())
            })
            .collect();
        let white = [0.9, 0.95, 1.0];
        let blue = [0.1, 0.3, 1.0];
        let c: [f32; 3] = std::array::from_fn(|j| white[j] + (blue[j] - white[j]) * t.powf(0.5));
        let bright = 0.16 * (1.0 - 0.6 * t);
        add(&profile, &move |_, z| {
            let k = (1.0 - 0.6 * z / len).clamp(0.0, 1.0);
            [c[0] * bright * k, c[1] * bright * k, c[2] * bright * k]
        });
    }

    // the disc in the nozzle: white-hot, a bright ring round a slightly
    // dimmer middle, fading at the rim
    let disc: Vec<(f32, f32)> = (0..=24).map(|k| (k as f32 / 24.0 * 1.05, 0.02)).collect();
    add(&disc, &|r, _| {
        let ring = (-((r - 0.62) / 0.14).powi(2)).exp();
        let v = (0.75 + 0.9 * ring) * (1.0 - (r / 1.05).powi(6)).max(0.0);
        [0.8 * v, 0.9 * v, 1.0 * v]
    });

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

/// The model's root; its parts are built by `rebuild` for the ship's class.
pub fn spawn(mut commands: Commands) {
    commands.spawn((Transform::default(), Visibility::Hidden, ShipModel));
}

/// Build the model again when the ship's class changes.
#[allow(clippy::too_many_arguments)]
pub fn rebuild(
    mut commands: Commands,
    ship: Res<Ship>,
    mut built: Local<Option<(usize, usize)>>,
    root: Single<Entity, With<ShipModel>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut view: ResMut<crate::camera::View>,
) {
    // the containers aboard follow the load
    let shown = CLASSES[ship.class].containers_loaded(ship.cargo_used());
    if *built == Some((ship.class, shown)) {
        return;
    }
    let new_class = built.map(|b| b.0) != Some(ship.class);
    *built = Some((ship.class, shown));
    let root = *root;
    commands.entity(root).despawn_related::<Children>();
    let class = &CLASSES[ship.class];
    match &class.design {
        Design::Capsule => build_capsule(&mut commands, root, &mut meshes, &mut materials, &mut images),
        Design::Freighter(f) => build_freighter(&mut commands, root, &mut meshes, &mut materials, &mut images, f, shown),
    }
    // the outside view backs off to fit a new ship
    if new_class {
        view.fit(class.length);
    }
}

fn flame_material(materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
    // unlit and added on top; the flame's colours are in its vertices and
    // this scales them up so the core feeds the bloom
    materials.add(StandardMaterial {
        base_color: Color::linear_rgb(3.0, 3.0, 3.0),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        cull_mode: None,
        ..default()
    })
}

/// The main drive's glowing nozzle disc and its glow sprites, for a bell
/// ending at `exit_z` with radius `exit_r`.
fn add_drive_glow(
    commands: &mut Commands,
    root: Entity,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    exit: Vec3,
    exit_r: f32,
) {
    let exit_z = exit.z;
    let k = exit_r / 1.3;
    let flame_mat = flame_material(materials);
    let plume = commands
        .spawn((
            Mesh3d(meshes.add(flame(false))),
            MeshMaterial3d(flame_mat),
            Transform::from_xyz(exit.x, exit.y, exit_z - 0.35 * k),
            Visibility::Hidden,
            NotShadowCaster,
            MainPlume { size: k },
        ))
        .id();
    commands.entity(root).add_child(plume);
    // soft sprites that always face the camera: a white-hot core, a pale
    // blue middle and a wide deep-blue halo
    let glow_tex = images.add(crate::textures::glow());
    let sprite = meshes.add(Rectangle::new(1.0, 1.0));
    for (z, size, rgb) in [
        (1.8, 12.0, [0.12, 0.3, 1.2]),
        (1.3, 7.5, [0.35, 0.65, 1.6]),
        (0.9, 4.6, [2.0, 2.4, 3.2]),
        (0.5, 2.8, [4.0, 4.3, 4.8]),
    ] {
        let mat = materials.add(StandardMaterial {
            base_color: Color::linear_rgb(rgb[0], rgb[1], rgb[2]),
            base_color_texture: Some(glow_tex.clone()),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            ..default()
        });
        let e = commands
            .spawn((
                Mesh3d(sprite.clone()),
                MeshMaterial3d(mat),
                Transform::from_xyz(exit.x, exit.y, exit_z + z * k),
                Visibility::Hidden,
                NotShadowCaster,
                Glow { size: size * k },
            ))
            .id();
        commands.entity(root).add_child(e);
    }
}

/// An attitude thruster block at `centre`, facing `out`, with nozzles
/// fore, aft and to both sides, each with its puff.
#[allow(clippy::too_many_arguments)]
fn add_quad(
    commands: &mut Commands,
    root: Entity,
    meshes: &mut Assets<Mesh>,
    block_mat: &Handle<StandardMaterial>,
    nozzle_mat: &Handle<StandardMaterial>,
    flame_mat: &Handle<StandardMaterial>,
    flame_mesh: &Handle<Mesh>,
    centre: Vec3,
    out: Vec3,
    k: f32,
) {
    let tangent = Vec3::Z.cross(out).normalize_or(Vec3::X);
    let block = meshes.add(Cuboid::new(0.55 * k, 0.3 * k, 0.55 * k));
    let nozzle = meshes.add(Cylinder::new(0.05 * k, 0.22 * k));
    let spawn = |commands: &mut Commands, b: (Mesh3d, MeshMaterial3d<StandardMaterial>, Transform, NotShadowCaster)| {
        let e = commands.spawn(b).id();
        commands.entity(root).add_child(e);
    };
    spawn(
        commands,
        (Mesh3d(block), MeshMaterial3d(block_mat.clone()), Transform::from_translation(centre).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)), NotShadowCaster),
    );
    for dir in [Vec3::Z, -Vec3::Z, tangent, -tangent] {
        let tip = centre + dir * 0.38 * k;
        spawn(
            commands,
            (
                Mesh3d(nozzle.clone()),
                MeshMaterial3d(nozzle_mat.clone()),
                Transform::from_translation(centre + dir * 0.3 * k).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)),
                NotShadowCaster,
            ),
        );
        // the flame burns along +Z; point it along the exhaust
        let e = commands
            .spawn((
                Mesh3d(flame_mesh.clone()),
                MeshMaterial3d(flame_mat.clone()),
                Transform::from_translation(tip).with_rotation(Quat::from_rotation_arc(Vec3::Z, dir)),
                Visibility::Hidden,
                NotShadowCaster,
                RcsPuff { pos: tip, exhaust: dir, size: 0.09 * k },
            ))
            .id();
        commands.entity(root).add_child(e);
    }
}

fn build_capsule(
    commands: &mut Commands,
    root: Entity,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    let (mut commands, mut meshes, mut materials) = (commands, meshes, materials);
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
    let flame_mat = flame_material(materials);

    let cuboid = |meshes: &mut Assets<Mesh>, x: f32, y: f32, z: f32| meshes.add(Cuboid::new(x, y, z));
    let window = cuboid(&mut meshes, 0.32, 0.03, 0.4);
    let hatch = cuboid(&mut meshes, 0.75, 0.03, 0.8);
    let radiator = cuboid(&mut meshes, 1.3, 0.04, 2.6);
    let boom = cuboid(&mut meshes, 0.1, 1.4, 0.1);
    let dish = meshes.add(Cylinder::new(0.4, 0.06));
    let flame = meshes.add(flame(true));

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

    add_drive_glow(commands, root, meshes, materials, images, Vec3::Z * BELL_EXIT_Z, 1.3);

    // four attitude quads, each with nozzles fore, aft and to both sides
    for k in 0..4 {
        let a = k as f32 * FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let centre = out * (R + 0.15) + Vec3::Z * QUAD_Z;
        add_quad(commands, root, meshes, &quad_mat, &dark_mat, &flame_mat, &flame, centre, out, 1.0);
    }
}

/// A box from `a` to `b` (a beam), `t` thick.
fn beam(a: Vec3, b: Vec3, t: f32) -> (Mesh, Transform) {
    let d = b - a;
    (
        Mesh::from(Cuboid::new(t, d.length(), t)),
        Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize())),
    )
}

/// Part of a cylinder's side round Z: radius `r`, from `z0` to `z1`, between
/// angles `a0` and `a1`, facing out; UVs in units of `tile` metres.
fn cyl_patch(r: f32, z0: f32, z1: f32, a0: f32, a1: f32, tile: f32) -> Mesh {
    let n = 24;
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut nrm: Vec<[f32; 3]> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    for i in 0..=n {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        let (s, c) = a.sin_cos();
        for z in [z0, z1] {
            pos.push([r * c, r * s, z]);
            nrm.push([c, s, 0.0]);
            uv.push([r * (a - a0) / tile, (z - z0) / tile]);
        }
    }
    for i in 0..n as u32 {
        let (a, b, c, d) = (2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 3);
        idx.extend([a, c, b, b, c, d]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

/// A shipping container's sides along Z: a box W x W x L with the
/// corrugated-side texture running along its length (u along z), and no
/// end faces (the doors and the front end are separate).
fn container_sides() -> Mesh {
    let (h, l) = (CONTAINER_W * 0.5, CONTAINER_L * 0.5);
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut nrm: Vec<[f32; 3]> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    // four sides: (normal, across direction)
    for (n, across) in [(Vec3::X, Vec3::Y), (Vec3::NEG_X, Vec3::NEG_Y), (Vec3::Y, Vec3::NEG_X), (Vec3::NEG_Y, Vec3::X)] {
        let base = pos.len() as u32;
        for (a, b) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = n * h + across * (a * h) + Vec3::Z * (b * l);
            pos.push(p.into());
            nrm.push(n.into());
            uv.push([(b + 1.0) * 0.5, (a + 1.0) * 0.5]);
        }
        // wound to face along n
        let (p0, p1, p3) = (Vec3::from(pos[base as usize]), Vec3::from(pos[base as usize + 1]), Vec3::from(pos[base as usize + 3]));
        if (p1 - p0).cross(p3 - p0).dot(n) > 0.0 {
            idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        } else {
            idx.extend([base, base + 2, base + 1, base, base + 3, base + 2]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

/// A container's steel: corner castings, the rails along its edges, the
/// corner posts, and the doors' locking bars and their handles (doors at
/// +Z). One mesh, centred like the sides.
fn container_hardware() -> Mesh {
    let (h, l) = (CONTAINER_W * 0.5, CONTAINER_L * 0.5);
    let mut m = Mesh::from(Cuboid::new(0.01, 0.01, 0.01));
    let mut add = |mesh: Mesh| {
        let _ = m.merge(&mesh);
    };
    for x in [-1.0f32, 1.0] {
        for y in [-1.0f32, 1.0] {
            // the rail along the length and the corner castings
            add(Mesh::from(Cuboid::new(0.12, 0.12, CONTAINER_L)).translated_by(Vec3::new(x * (h - 0.04), y * (h - 0.04), 0.0)));
            for z in [-1.0f32, 1.0] {
                add(Mesh::from(Cuboid::new(0.2, 0.2, 0.22)).translated_by(Vec3::new(x * (h - 0.06), y * (h - 0.06), z * (l - 0.08))));
            }
        }
    }
    for z in [-1.0f32, 1.0] {
        // the end frames
        for (x, y, sx, sy) in [(0.0, 1.0, 1.0, 0.0), (0.0, -1.0, 1.0, 0.0), (1.0, 0.0, 0.0, 1.0), (-1.0, 0.0, 0.0, 1.0)] {
            let size = Vec3::new(if sx > 0.0 { CONTAINER_W } else { 0.14 }, if sy > 0.0 { CONTAINER_W } else { 0.14 }, 0.1);
            add(Mesh::from(Cuboid::from_size(size)).translated_by(Vec3::new(x * (h - 0.07), y * (h - 0.07), z * (l - 0.02))));
        }
    }
    // four locking bars across the doors, with handles
    for i in 0..4 {
        let x = -h + CONTAINER_W * (0.14 + 0.24 * i as f32);
        add(Mesh::from(Cylinder::new(0.025, CONTAINER_W - 0.2)).translated_by(Vec3::new(x, 0.0, l + 0.04)));
        add(Mesh::from(Cuboid::new(0.05, 0.3, 0.05)).translated_by(Vec3::new(x + 0.06, -0.1, l + 0.07)));
    }
    m
}

/// container colours, as in the stations' racks
const CONTAINER_COLOURS: [[f32; 3]; 7] = [
    [0.85, 0.40, 0.12],
    [0.14, 0.30, 0.58],
    [0.60, 0.13, 0.10],
    [0.20, 0.44, 0.24],
    [0.86, 0.68, 0.14],
    [0.55, 0.56, 0.58],
    [0.88, 0.88, 0.86],
];

/// A cargo ship: crew capsule, trunk, container spine, propulsion module
/// and engine cluster (see ships.rs).
fn build_freighter(
    commands: &mut Commands,
    root: Entity,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    f: &Freighter,
    shown: usize,
) {
    let lay = f.layout();
    let r = f.capsule_r;
    let k = r / 2.0;
    let plates = images.add(crate::textures::hull_plates());
    let paint = materials.add(StandardMaterial {
        base_color: Color::srgb(f.paint[0], f.paint[1], f.paint[2]),
        base_color_texture: Some(plates.clone()),
        metallic: 0.1,
        perceptual_roughness: 0.55,
        ..default()
    });
    let accent = mat(materials, f.accent, 0.3, 0.5);
    let dark = mat(materials, [0.13, 0.13, 0.15], 0.4, 0.55);
    let metal = mat(materials, [0.58, 0.6, 0.63], 0.8, 0.35);
    let foil = mat(materials, [0.85, 0.66, 0.3], 0.9, 0.35);
    let radiator = mat(materials, [0.92, 0.92, 0.93], 0.0, 0.7);
    let glass = materials.add(StandardMaterial {
        base_color: Color::srgb(0.04, 0.06, 0.09),
        perceptual_roughness: 0.06,
        reflectance: 1.0,
        ..default()
    });
    let solar = materials.add(StandardMaterial {
        base_color_texture: Some(images.add(crate::textures::solar_cells())),
        perceptual_roughness: 0.4,
        ..default()
    });
    let bell_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.3, 0.29, 0.31),
        metallic: 0.85,
        perceptual_roughness: 0.4,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    // containers: corrugated sides, doors at the back, a plain front, and
    // steel (castings, rails, locking bars) a shade darker, per colour
    let side_tex = images.add(crate::textures::container_side());
    let door_tex = images.add(crate::textures::container_doors());
    let tinted = |materials: &mut Assets<StandardMaterial>, c: [f32; 3], tex: Option<Handle<Image>>, shade: f32| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(c[0] * shade, c[1] * shade, c[2] * shade),
            base_color_texture: tex,
            metallic: 0.25,
            perceptual_roughness: 0.6,
            double_sided: true,
            cull_mode: None,
            ..default()
        })
    };
    let containers: Vec<[Handle<StandardMaterial>; 4]> = CONTAINER_COLOURS
        .iter()
        .map(|&c| {
            [
                tinted(materials, c, Some(side_tex.clone()), 1.0),
                tinted(materials, c, Some(door_tex.clone()), 1.0),
                tinted(materials, c, None, 0.85),
                tinted(materials, c, None, 0.55),
            ]
        })
        .collect();
    let part = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform, meshes: &mut Assets<Mesh>| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(root).add_child(e);
    };
    let flame_mat = flame_material(materials);
    let flame_mesh = meshes.add(flame(true));

    // ---- the crew capsule, in the class's style
    let z0 = lay.nose;
    let ze = lay.capsule_end;
    // the heat shield behind, the same for all
    let shield = |commands: &mut Commands, meshes: &mut Assets<Mesh>, from: f32| {
        part(commands, lathe(&[(r, from), (r, ze), (r * 0.9, ze + 0.1), (0.0, ze + 0.16)], 48), &paint, Transform::default(), meshes);
    };
    // a window tilted to lie on a cone running from (r0, za) to (r1, zb)
    let on_cone = |a: f32, frac: f32, r0: f32, za: f32, r1: f32, zb: f32| {
        let slope = (r1 - r0).atan2(zb - za);
        let z = za + (zb - za) * frac;
        let rad = r0 + (r1 - r0) * frac + 0.01;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let n = (out * slope.cos() - Vec3::Z * slope.sin()).normalize();
        let along = (Vec3::Z - n * n.z).normalize();
        Transform::from_translation(out * rad + Vec3::Z * z).with_rotation(Quat::from_mat3(&Mat3::from_cols(n.cross(along), n, along)))
    };
    let window = |commands: &mut Commands, meshes: &mut Assets<Mesh>, tr: Transform, w: f32, h: f32| {
        part(commands, Mesh::from(Cuboid::new(w * k, 0.03, h * k)), &glass, tr, meshes);
    };
    // thruster pods at `frac` of the way down a cone, at the four sides
    let pods = |commands: &mut Commands, meshes: &mut Assets<Mesh>, r0: f32, za: f32, r1: f32, zb: f32, frac: f32, turn: f32| {
        for i in 0..4 {
            let a = i as f32 * FRAC_PI_2 + turn;
            let z = za + (zb - za) * frac;
            let rad = r0 + (r1 - r0) * frac;
            let out = Vec3::new(a.cos(), a.sin(), 0.0);
            add_quad(commands, root, meshes, &dark, &dark, &flame_mat, &flame_mesh, out * (rad + 0.12 * k) + Vec3::Z * z, out, k);
        }
    };
    match f.capsule {
        CapsuleKind::Blunt => {
            let (top_r, top_z) = (r * 0.58, z0 + 0.35);
            part(commands, lathe(&[(0.0, z0), (r * 0.4, z0 + 0.03), (r * 0.52, z0 + 0.2), (top_r - 0.02, top_z - 0.02)], 48), &paint, Transform::default(), meshes);
            part(commands, lathe(&[(top_r - 0.02, top_z - 0.02), (top_r + 0.02, top_z + 0.03)], 48), &dark, Transform::default(), meshes);
            part(commands, lathe(&[(top_r, top_z), (r, ze - 0.12)], 48), &paint, Transform::default(), meshes);
            shield(commands, meshes, ze - 0.12);
            for a in [FRAC_PI_2 - 0.5, FRAC_PI_2 + 0.5, -FRAC_PI_2 - 0.5, -FRAC_PI_2 + 0.5] {
                window(commands, meshes, on_cone(a, 0.35, top_r, top_z, r, ze - 0.12), 0.42, 0.5);
            }
            pods(commands, meshes, top_r, top_z, r, ze - 0.12, 0.55, 0.0);
        }
        CapsuleKind::Tall => {
            // a docking tunnel, then a steep cone
            let (tun_r, tun_z) = (r * 0.3, z0 + 0.5);
            part(commands, lathe(&[(0.0, z0), (tun_r, z0), (tun_r, tun_z)], 32), &metal, Transform::default(), meshes);
            part(commands, lathe(&[(tun_r, tun_z), (r * 0.38, tun_z), (r * 0.38, tun_z + 0.1)], 32), &dark, Transform::default(), meshes);
            let (c0, cz) = (r * 0.38, tun_z + 0.1);
            part(commands, lathe(&[(c0, cz), (r, ze - 0.1)], 48), &paint, Transform::default(), meshes);
            // a painted band round the cone
            let band_z = cz + (ze - 0.1 - cz) * 0.75;
            let band_r = c0 + (r - c0) * 0.75 + 0.015;
            part(commands, lathe(&[(band_r, band_z), (band_r + 0.04, band_z + 0.25)], 48), &accent, Transform::default(), meshes);
            shield(commands, meshes, ze - 0.1);
            for a in [FRAC_PI_2 - 0.35, FRAC_PI_2 + 0.35] {
                window(commands, meshes, on_cone(a, 0.3, c0, cz, r, ze - 0.1), 0.32, 0.55);
            }
            pods(commands, meshes, c0, cz, r, ze - 0.1, 0.5, std::f32::consts::FRAC_PI_4);
        }
        CapsuleKind::Dome => {
            // a domed nose on a cylindrical crew module, a ring of windows
            let dome_h = 0.6 * r;
            let dome: Vec<(f32, f32)> = (0..=10)
                .map(|i| {
                    let a = i as f32 / 10.0 * FRAC_PI_2;
                    (r * a.sin(), z0 + dome_h * (1.0 - a.cos()))
                })
                .collect();
            part(commands, lathe(&dome, 48), &paint, Transform::default(), meshes);
            part(commands, lathe(&[(r, z0 + dome_h), (r, ze - 0.05)], 48), &paint, Transform::default(), meshes);
            let ring_z = z0 + dome_h + 0.35 * k;
            part(commands, lathe(&[(r + 0.015, ring_z - 0.25 * k), (r + 0.015, ring_z + 0.25 * k)], 48), &accent, Transform::default(), meshes);
            for i in 0..12 {
                let a = i as f32 / 12.0 * TAU;
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                let tr = Transform::from_translation(out * (r + 0.03) + Vec3::Z * ring_z).with_rotation(Quat::from_rotation_arc(Vec3::Y, out));
                window(commands, meshes, tr, 0.38, 0.3);
            }
            shield(commands, meshes, ze - 0.05);
            pods(commands, meshes, r, z0 + dome_h, r, ze, 0.65, std::f32::consts::FRAC_PI_4);
        }
        CapsuleKind::Faceted => {
            // eight flat panels, a flat nose plate
            let (top_r, top_z) = (r * 0.5, z0 + 0.25);
            part(commands, lathe_flat(&[(0.0, z0), (top_r, z0), (top_r, top_z)], 8), &dark, Transform::default(), meshes);
            part(commands, lathe_flat(&[(top_r, top_z), (r, ze - 0.12), (r, ze)], 8), &paint, Transform::default(), meshes);
            part(commands, lathe_flat(&[(r, ze), (r * 0.9, ze + 0.1), (0.0, ze + 0.16)], 8), &paint, Transform::default(), meshes);
            // windows on the two upper panels, flat on them
            let apothem = (std::f32::consts::PI / 8.0).cos();
            for a in [FRAC_PI_2 - std::f32::consts::FRAC_PI_8, FRAC_PI_2 + std::f32::consts::FRAC_PI_8] {
                window(commands, meshes, on_cone(a, 0.4, top_r * apothem, top_z, r * apothem, ze - 0.12), 0.5, 0.55);
            }
            pods(commands, meshes, top_r * apothem, top_z, r * apothem, ze - 0.12, 0.6, 0.0);
        }
    }
    // the docking probe at the nose
    let (m, t) = beam(Vec3::new(0.0, 0.0, z0 - 0.5), Vec3::new(0.0, 0.0, z0 + 0.1), 0.16 * k);
    part(commands, m, &metal, t, meshes);

    // ---- the trunk: solar cells over half of it, fins at the back
    let tr = r * 0.97;
    let (t0, t1) = (ze + 0.16, lay.trunk_end);
    part(commands, lathe(&[(tr, t0), (tr, t1), (r * 0.5, t1 + 0.05), (0.0, t1 + 0.05)], 48), &paint, Transform::default(), meshes);
    part(commands, cyl_patch(tr + 0.012, t0 + 0.25, t1 - 0.35, 0.15, std::f32::consts::PI - 0.15, 2.4), &solar, Transform::default(), meshes);
    for z in [t0 + 0.1, t1 - 0.2] {
        part(commands, lathe(&[(tr + 0.02, z), (tr + 0.02, z + 0.12)], 48), &dark, Transform::default(), meshes);
    }
    for i in 0..4 {
        let a = i as f32 * FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let fin = Mesh::from(Cuboid::new(0.08 * k, 0.55 * k, (t1 - t0) * 0.45));
        part(
            commands,
            fin,
            &accent,
            Transform::from_translation(out * (tr + 0.25 * k) + Vec3::Z * (t1 - (t1 - t0) * 0.25)).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)),
            meshes,
        );
    }

    // ---- the spine: an open square truss with container racks round it
    let half = 0.7;
    let s0 = lay.trunk_end + 0.05;
    let s1 = if f.layers > 0 { lay.spine_end } else { s0 };
    if f.layers > 0 {
        let corner = |x: f32, y: f32, z: f32| Vec3::new(x * half, y * half, z);
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let (m, t) = beam(corner(x, y, s0), corner(x, y, lay.prop_end - 0.3), 0.18);
            part(commands, m, &metal, t, meshes);
        }
        let mut z = s0;
        let mut flip = false;
        while z < s1 - 0.1 {
            let z2 = (z + LAYER * 0.5).min(s1);
            let c = [corner(-1.0, -1.0, z), corner(1.0, -1.0, z), corner(1.0, 1.0, z), corner(-1.0, 1.0, z)];
            for i in 0..4 {
                let (m, t) = beam(c[i], c[(i + 1) % 4], 0.12);
                part(commands, m, &metal, t, meshes);
                let d = [corner(-1.0, -1.0, z2), corner(1.0, -1.0, z2), corner(1.0, 1.0, z2), corner(-1.0, 1.0, z2)];
                let (a, b) = if flip { (c[i], d[(i + 1) % 4]) } else { (c[(i + 1) % 4], d[i]) };
                let (m, t) = beam(a, b, 0.09);
                part(commands, m, &metal, t, meshes);
            }
            flip = !flip;
            z = z2;
        }
        // the containers, layer by layer, with frames between
        let slots = f.slot_offsets();
        let rack_half = if f.ring { CONTAINER_W * 1.5 + 0.15 } else { CONTAINER_W + 0.1 };
        let sides_mesh = meshes.add(container_sides());
        let doors_mesh = meshes.add(Rectangle::new(CONTAINER_W - 0.02, CONTAINER_W - 0.02));
        let front_mesh = meshes.add(Rectangle::new(CONTAINER_W - 0.02, CONTAINER_W - 0.02));
        let steel_mesh = meshes.add(container_hardware());
        // as many containers as the load needs, in the order racks fill
        let loaded: std::collections::HashSet<(usize, usize)> = f.fill_order().into_iter().take(shown).collect();
        let layer_z = |l: usize| s0 + 0.5 + l as f32 * LAYER + LAYER * 0.5;
        for l in 0..f.layers {
            let zc = layer_z(l);
            for (j, &(a, b)) in slots.iter().enumerate() {
                if !loaded.contains(&(l, j)) {
                    continue;
                }
                // mostly two colours per ship, odd ones in between
                let h = (l as u32).wrapping_mul(2_654_435_761) ^ (j as u32).wrapping_mul(40_503) ^ (f.layers as u32 * 977 + f.tanks as u32 * 31);
                let h = h ^ (h >> 13);
                let main = (f.layers * 3 + f.tanks) % CONTAINER_COLOURS.len();
                let second = (main + 2 + f.engines) % CONTAINER_COLOURS.len();
                let colour = match h % 10 {
                    0..=4 => main,
                    5..=7 => second,
                    n => (n as usize * 3 + j) % CONTAINER_COLOURS.len(),
                };
                let [side_m, door_m, front_m, steel_m] = &containers[colour];
                let at = Vec3::new(a, b, zc);
                for (mesh, m, tr) in [
                    (&sides_mesh, side_m, Transform::from_translation(at)),
                    (&doors_mesh, door_m, Transform::from_translation(at + Vec3::Z * (CONTAINER_L * 0.5 + 0.005))),
                    (&front_mesh, front_m, Transform::from_translation(at - Vec3::Z * (CONTAINER_L * 0.5 + 0.005)).with_rotation(Quat::from_rotation_y(std::f32::consts::PI))),
                    (&steel_mesh, steel_m, Transform::from_translation(at)),
                ] {
                    let e = commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
                    commands.entity(root).add_child(e);
                }
            }
            for zf in [zc - LAYER * 0.5 + 0.1, zc + LAYER * 0.5 - 0.1] {
                let c = [
                    Vec3::new(-rack_half, -rack_half, zf),
                    Vec3::new(rack_half, -rack_half, zf),
                    Vec3::new(rack_half, rack_half, zf),
                    Vec3::new(-rack_half, rack_half, zf),
                ];
                for i in 0..4 {
                    let (m, t) = beam(c[i], c[(i + 1) % 4], 0.16);
                    part(commands, m, &dark, t, meshes);
                }
            }
        }
    }

    // ---- the propulsion module: a core, tanks round it, a thrust plate
    let p0 = s1 + 0.1;
    let p1 = lay.prop_end;
    let core_r = if f.tanks == 0 { r * 0.9 } else { r * 0.45 };
    if f.tanks == 0 {
        // no tanks to show: a service section, foil-wrapped, with a band
        part(commands, lathe(&[(core_r, p0), (core_r, p1)], 48), &foil, Transform::default(), meshes);
        part(commands, lathe(&[(core_r + 0.02, p0 + 0.3), (core_r + 0.02, p0 + 0.45)], 48), &dark, Transform::default(), meshes);
    } else {
        part(commands, lathe(&[(core_r, p0), (core_r, p1)], 32), &foil, Transform::default(), meshes);
    }
    let ring_r = core_r + lay.tank_r + 0.25;
    for i in 0..f.tanks {
        let a = (i as f32 + 0.5) / f.tanks as f32 * TAU;
        let c = Vec3::new(a.cos(), a.sin(), 0.0) * ring_r;
        if f.spherical {
            let ball = Sphere::new(lay.tank_r).mesh().uv(32, 16);
            part(commands, ball, &paint, Transform::from_translation(c + Vec3::Z * (p0 + p1) * 0.5), meshes);
        } else {
            let tr = lay.tank_r;
            let (a0, a1) = (p0 + 0.3, p1 - 0.6);
            let tank = lathe(
                &[(0.0, a0), (tr * 0.7, a0 + tr * 0.1), (tr, a0 + tr * 0.5), (tr, a1 - tr * 0.5), (tr * 0.7, a1 - tr * 0.1), (0.0, a1)],
                32,
            );
            part(commands, tank, &paint, Transform::from_translation(c), meshes);
        }
        let (m, t) = beam(Vec3::new(c.x, c.y, p0 + 0.2) * 0.35, Vec3::new(c.x, c.y, p0 + 0.2), 0.12);
        part(commands, m, &metal, t, meshes);
    }
    // radiator fins between the tanks
    if f.radiators {
        for i in 0..2 {
            let a = i as f32 * std::f32::consts::PI + if f.tanks % 2 == 0 { 0.0 } else { FRAC_PI_2 };
            let out = Vec3::new(a.cos(), a.sin(), 0.0);
            let reach = lay.half_width - core_r - 0.2;
            let fin = Mesh::from(Cuboid::new(0.06, reach, (p1 - p0) * 0.8));
            part(
                commands,
                fin,
                &radiator,
                Transform::from_translation(out * (core_r + reach * 0.5) + Vec3::Z * (p0 + p1) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)),
                meshes,
            );
        }
    }
    let plate_r = (ring_r + lay.tank_r * 0.3).max(r * 0.8);
    part(commands, lathe(&[(0.0, p1 - 0.35), (plate_r, p1 - 0.35), (plate_r, p1), (0.0, p1)], 8), &dark, Transform::default(), meshes);
    // stern thruster blocks
    for i in 0..4 {
        let a = i as f32 * FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        add_quad(commands, root, meshes, &dark, &dark, &flame_mat, &flame_mesh, out * (plate_r + 0.2 * k) + Vec3::Z * (p1 - 0.6), out, k);
    }

    // ---- the engines
    let spots: Vec<Vec2> = match f.engines {
        1 => vec![Vec2::ZERO],
        n => {
            let rr = if n <= 4 { lay.bell_r * 1.3 } else { lay.bell_r * 2.2 };
            (0..n)
                .map(|i| {
                    let a = i as f32 / n as f32 * TAU + 0.3;
                    Vec2::new(a.cos(), a.sin()) * rr
                })
                .collect()
        }
    };
    let bell_profile: Vec<(f32, f32)> = (0..=16)
        .map(|i| {
            let s = i as f32 / 16.0;
            (lay.bell_r * (0.3 + 0.7 * s.powf(0.6)), p1 + lay.bell_len * s)
        })
        .collect();
    let bell = meshes.add(lathe(&bell_profile, 32));
    for p in &spots {
        let e = commands
            .spawn((Mesh3d(bell.clone()), MeshMaterial3d(bell_mat.clone()), Transform::from_xyz(p.x, p.y, 0.0), NotShadowCaster))
            .id();
        commands.entity(root).add_child(e);
        add_drive_glow(commands, root, meshes, materials, images, p.extend(p1 + lay.bell_len), lay.bell_r);
    }
}

/// Follow the ship's attitude, and show the engines that are firing.
pub fn animate(
    ship: Res<Ship>,
    time: Res<Time>,
    view: Res<crate::camera::View>,
    mut root: Single<(&mut Transform, &mut Visibility), (With<ShipModel>, Without<MainPlume>, Without<RcsPuff>, Without<Glow>, Without<ShipCamera>)>,
    mut plume: Query<(&MainPlume, &mut Transform, &mut Visibility), (Without<RcsPuff>, Without<Glow>, Without<ShipCamera>)>,
    mut puffs: Query<(&RcsPuff, &mut Transform, &mut Visibility), (Without<MainPlume>, Without<Glow>, Without<ShipCamera>)>,
    mut glows: Query<(&Glow, &mut Transform, &mut Visibility), (Without<MainPlume>, Without<RcsPuff>, Without<ShipModel>, Without<ShipCamera>)>,
    camera: Single<&Transform, With<ShipCamera>>,
) {
    *root.1 = if view.external { Visibility::Inherited } else { Visibility::Hidden };
    root.0.translation = Vec3::ZERO;
    root.0.rotation = ship.rot.as_quat();

    // a little flicker so the flames look alive
    let flicker = 1.0 + 0.08 * (time.elapsed_secs() * 47.0).sin() * (time.elapsed_secs() * 31.0).cos();
    for (p, mut t, mut vis) in plume.iter_mut() {
        if ship.thrust > 0.0 {
            *vis = Visibility::Inherited;
            t.scale = Vec3::splat(flicker * p.size);
        } else {
            *vis = Visibility::Hidden;
        }
    }
    // the glow sprites face the camera
    let facing = ship.rot.as_quat().inverse() * camera.rotation;
    for (g, mut t, mut vis) in glows.iter_mut() {
        *vis = if ship.thrust > 0.0 { Visibility::Inherited } else { Visibility::Hidden };
        t.rotation = facing;
        t.scale = Vec3::splat(g.size * (0.9 + 0.1 * flicker) * ship.thrust.max(0.3) as f32);
    }

    // which nozzles fire: those whose push turns the ship the way the
    // thrusters are working, and the forward-facing ones for retro thrust
    let torque = ship.torque.as_vec3();
    let retro = if ship.thrust < 0.0 { 1.0 } else { 0.0 };
    for (p, mut t, mut vis) in puffs.iter_mut() {
        let force = -p.exhaust;
        let turn = p.pos.cross(force).normalize_or_zero().dot(torque).max(0.0);
        let back = force.dot(Vec3::Z).max(0.0) * retro;
        // and those pushing the ship the way the docking computer moves it
        let slide = force.dot(ship.rcs.as_vec3()).max(0.0);
        let s = (turn + back + slide).min(1.0);
        if s > 0.05 {
            *vis = Visibility::Inherited;
            t.scale = Vec3::splat(p.size * s.sqrt() * flicker);
        } else {
            *vis = Visibility::Hidden;
        }
    }
}
