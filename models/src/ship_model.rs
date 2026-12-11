//! Ship models, built in code for their class (ships.rs) from the design
//! numbers: the player's, and the NPC ships'. In metres; the nose points
//! along -Z, like a ship's forward direction. The player's model is rebuilt
//! when its class or load changes.
//!
//! The main engine shows an exhaust plume while thrusting; each attitude
//! nozzle shows a puff when it fires, worked out from the turn being made
//! and the retro thrust.

use crate::modules::Kind;
use crate::ships::{CLASSES, CONTAINER_L, CONTAINER_W, Cabin, Design, MAX_PORTS, SEGMENT, ShipSpec};
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

/// The player's ship model's root; at the origin (the floating origin is
/// the ship).
#[derive(Component)]
pub struct ShipModel;

/// a headlamp's glowing lens, on ship model `0` (lit while the player's
/// headlights are on)
#[derive(Component)]
pub struct HeadLamp(pub Entity);

/// a headlamp's halo, turned to the camera
#[derive(Component)]
pub struct LampHalo;

/// A soft round glow: white, fading from the middle out to nothing at
/// the edge (made once).
pub fn halo_image(images: &mut Assets<Image>) -> Handle<Image> {
    static HALO: std::sync::OnceLock<Handle<Image>> = std::sync::OnceLock::new();
    HALO.get_or_init(|| {
        let n = 64usize;
        let mut data = vec![0u8; n * n * 4];
        for y in 0..n {
            for x in 0..n {
                let (dx, dy) = ((x as f32 + 0.5) / n as f32 * 2.0 - 1.0, (y as f32 + 0.5) / n as f32 * 2.0 - 1.0);
                let r = (dx * dx + dy * dy).sqrt();
                let a = (1.0 - r).clamp(0.0, 1.0).powf(1.8);
                data[(y * n + x) * 4..(y * n + x) * 4 + 4].copy_from_slice(&[255, 255, 255, (a * 255.0) as u8]);
            }
        }
        images.add(Image::new(bevy::render::render_resource::Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 }, bevy::render::render_resource::TextureDimension::D2, data, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, bevy::asset::RenderAssetUsages::default()))
    }).clone()
}

/// What a ship model's engines are doing, on its root: the main engine
/// (-1 retro .. 1), the attitude thrusters' turn (-1..1 per axis) and push.
#[derive(Component, Default, Clone, Copy)]
pub struct Drives {
    pub thrust: f32,
    pub torque: Vec3,
    pub rcs: Vec3,
}

/// The glowing disc in the main drive's nozzle, `size` times the base one.
#[derive(Component)]
pub struct MainPlume {
    pub owner: Entity,
    pub size: f32,
}

/// A glow sprite behind the main engine, `size` metres across.
#[derive(Component)]
pub struct Glow {
    pub owner: Entity,
    pub size: f32,
}

/// An attitude nozzle: where it is and which way its exhaust goes, in the
/// ship's frame.
#[derive(Component)]
pub struct RcsPuff {
    pub owner: Entity,
    pub pos: Vec3,
    pub exhaust: Vec3,
    pub size: f32,
}


/// A surface of revolution around the Z axis. `profile` is (radius, z)
/// along the outside, from nose to tail; each segment of it becomes a band
/// with its own normals, so corners in the profile stay sharp.
pub fn lathe(profile: &[(f32, f32)], sides: usize) -> Mesh {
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
            // (a panel with no area: none; a zero normal would shade as
            // NaN, and the bloom would spread it over the whole screen)
            if n.length_squared() < 1e-12 {
                continue;
            }
            let mut n = n.normalize();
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
pub fn flame(shells: bool) -> Mesh {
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

/// A thruster's puff along +Z from its nozzle at z = 0: nested egg
/// shapes of light (round across, longer than wide, so it looks round from
/// any side), white and small inside, wide, dim and blue outside, fading
/// along its length. About 0.8 across and 1.4 long at the outside.
pub fn puff() -> Mesh {
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut col: Vec<[f32; 4]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    const SHELLS: usize = 8;
    for i in 0..SHELLS {
        let t = i as f32 / (SHELLS - 1) as f32;
        let r = 0.18 + 0.62 * t;
        let len = 0.45 + 0.95 * t;
        // (fuller towards the nozzle: an egg, its blunt end at the nozzle)
        let profile: Vec<(f32, f32)> = (0..=20)
            .map(|k| {
                let a = k as f32 / 20.0 * std::f32::consts::PI;
                let z = len * (1.0 - a.cos()) * 0.5;
                (r * a.sin() * (1.0 - 0.25 * z / len), z)
            })
            .collect();
        let m = lathe(&profile, 32);
        let base = pos.len() as u32;
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = m.attribute(Mesh::ATTRIBUTE_POSITION) else {
            continue;
        };
        let white = [0.9, 0.95, 1.0];
        let blue = [0.15, 0.35, 1.0];
        let c: [f32; 3] = std::array::from_fn(|j| white[j] + (blue[j] - white[j]) * t.powf(0.6));
        let bright = 0.14 * (1.0 - 0.6 * t);
        for v in p {
            let k = (1.0 - 0.75 * v[2] / len).clamp(0.0, 1.0);
            col.push([c[0] * bright * k, c[1] * bright * k, c[2] * bright * k, 1.0]);
            pos.push(*v);
        }
        if let Some(Indices::U32(ix)) = m.indices() {
            idx.extend(ix.iter().map(|i| i + base));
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


/// What a model is built with: its engines' and thrusters' marks (they
/// show, modules.rs), and what sits in its external slots.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Marks {
    pub engines: u8,
    pub thrusters: u8,
    /// drones, missile bays, point defence turrets and railguns, each in
    /// its slot (drones are drawn by drone.rs)
    pub slots: crate::modules::Slots,
    /// the rockets in the bays' racks, bay by bay: their marks + 1 (0:
    /// empty)
    pub loaded: [[u8; crate::weapons::SLOTS]; 6],
    /// its scanner's mark (0: none): a dish on the cabin's side
    pub scanner: u8,
}

impl Marks {
    /// the standard fit, Mk1s, nothing outside
    pub const STANDARD: Marks = Marks { engines: 1, thrusters: 1, slots: crate::modules::Slots([None; crate::modules::SLOTS]), loaded: [[0; crate::weapons::SLOTS]; 6], scanner: 0 };

    pub fn of(fit: &crate::modules::Fit) -> Marks {
        Marks { engines: fit.mk(Kind::Engines).max(1), thrusters: fit.mk(Kind::Thrusters).max(1), slots: *fit.slots(), loaded: [[0; crate::weapons::SLOTS]; 6], scanner: fit.mk(Kind::Scanner) }
    }
}

/// Build the parts of ship class `class` under `root`, with `shown`
/// containers aboard and engines and thrusters of `marks`.
#[allow(clippy::too_many_arguments)]
pub fn build_ship(
    commands: &mut Commands,
    root: Entity,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    class: usize,
    shown: usize,
    marks: Marks,
) {
    match &CLASSES[class].design {
        Design::Modular(f) => build_modular(commands, root, meshes, materials, images, f, shown, marks),
    }
}

pub fn flame_material(materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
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
pub fn add_drive_glow(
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
            MainPlume { owner: root, size: k },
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
                Glow { owner: root, size: size * k },
            ))
            .id();
        commands.entity(root).add_child(e);
    }
}

/// A thruster block at `centre`, facing `out`, its nozzles firing the
/// ways `nozzles` says, each with its puff.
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
    quads: &QuadLook,
    nozzles: Nozzles,
) {
    // better marks: bigger blocks, nozzles in pairs (Mk2 on), a stripe of
    // the mark's colour and a propellant sphere on the block (Mk3)
    let mk = quads.mk;
    let k = k * [1.0, 1.2, 1.4][(mk.clamp(1, 3) - 1) as usize];
    let tangent = Vec3::Z.cross(out).normalize_or(Vec3::X);
    let block = meshes.add(Cuboid::new(0.55 * k, 0.3 * k, 0.55 * k));
    let nozzle = meshes.add(Cylinder::new(0.05 * k, 0.22 * k));
    let spawn = |commands: &mut Commands, b: (Mesh3d, MeshMaterial3d<StandardMaterial>, Transform, NotShadowCaster)| {
        let e = commands.spawn(b).id();
        commands.entity(root).add_child(e);
    };
    let facing = Quat::from_rotation_arc(Vec3::Y, out);
    spawn(commands, (Mesh3d(block), MeshMaterial3d(block_mat.clone()), Transform::from_translation(centre).with_rotation(facing), NotShadowCaster));
    if let Some(stripe) = &quads.stripe {
        let band = meshes.add(Cuboid::new(0.57 * k, 0.07 * k, 0.57 * k));
        spawn(commands, (Mesh3d(band), MeshMaterial3d(stripe.clone()), Transform::from_translation(centre + out * 0.06 * k).with_rotation(facing), NotShadowCaster));
    }
    if mk >= 3 {
        let tank = meshes.add(Sphere::new(0.16 * k).mesh().uv(16, 8));
        spawn(commands, (Mesh3d(tank), MeshMaterial3d(quads.tank.clone()), Transform::from_translation(centre + out * 0.25 * k), NotShadowCaster));
    }
    let dirs: Vec<Vec3> = match nozzles {
        Nozzles::Retro => vec![-Vec3::Z],
        // (and one aft, for pushing ahead with the main engine off)
        Nozzles::Side => vec![tangent, -tangent, out, Vec3::Z],
    };
    for dir in dirs {
        // in pairs, side by side across the nozzle's direction
        let across = dir.cross(out).normalize_or(out);
        let offsets: &[f32] = if mk >= 2 { &[-0.12, 0.12] } else { &[0.0] };
        for &o in offsets {
            let at = centre + across * o * k;
            let tip = at + dir * 0.38 * k;
            spawn(
                commands,
                (
                    Mesh3d(nozzle.clone()),
                    MeshMaterial3d(nozzle_mat.clone()),
                    Transform::from_translation(at + dir * 0.3 * k).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)),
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
                    RcsPuff { owner: root, pos: tip, exhaust: dir, size: 0.38 * k },
                ))
                .id();
            commands.entity(root).add_child(e);
        }
    }
}

/// Which ways a thruster block's nozzles fire: a retro ring's forward,
/// the side ring's across and out.
#[derive(Clone, Copy)]
enum Nozzles {
    Retro,
    Side,
}

/// How a model's thruster quads look, by the thrusters' mark.
struct QuadLook {
    mk: u8,
    /// the mark's stripe (Mk2 on)
    stripe: Option<Handle<StandardMaterial>>,
    tank: Handle<StandardMaterial>,
}

/// the trim on the models' parts: a plain dark grey (no colours: the
/// marks show in what is on them, not in paint)
pub const TRIM: [f32; 3] = [0.2, 0.21, 0.23];

/// A band in the trim (paint, not light: nothing glows but the drives).
fn mark_material(materials: &mut Assets<StandardMaterial>, _kind: Kind, _mk: u8) -> Handle<StandardMaterial> {
    let c = crate::ship_model::TRIM;
    materials.add(StandardMaterial { base_color: Color::srgb(c[0], c[1], c[2]), metallic: 0.2, perceptual_roughness: 0.55, ..default() })
}


/// A box from `a` to `b` (a beam), `t` thick.
fn beam(a: Vec3, b: Vec3, t: f32) -> (Mesh, Transform) {
    let d = b - a;
    (
        Mesh::from(Cuboid::new(t, d.length(), t)),
        Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize())),
    )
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
    // the steel's sizes, in proportion to a 2.5 m wide container
    let k = CONTAINER_W / 2.5;
    let mut m = Mesh::from(Cuboid::new(0.01, 0.01, 0.01));
    let mut add = |mesh: Mesh| {
        let _ = m.merge(&mesh);
    };
    for x in [-1.0f32, 1.0] {
        for y in [-1.0f32, 1.0] {
            // the rail along the length and the corner castings
            add(Mesh::from(Cuboid::new(0.12 * k, 0.12 * k, CONTAINER_L)).translated_by(Vec3::new(x * (h - 0.04 * k), y * (h - 0.04 * k), 0.0)));
            for z in [-1.0f32, 1.0] {
                add(Mesh::from(Cuboid::new(0.2 * k, 0.2 * k, 0.22 * k)).translated_by(Vec3::new(x * (h - 0.06 * k), y * (h - 0.06 * k), z * (l - 0.08 * k))));
            }
        }
    }
    for z in [-1.0f32, 1.0] {
        // the end frames
        for (x, y, sx, sy) in [(0.0, 1.0, 1.0, 0.0), (0.0, -1.0, 1.0, 0.0), (1.0, 0.0, 0.0, 1.0), (-1.0, 0.0, 0.0, 1.0)] {
            let size = Vec3::new(if sx > 0.0 { CONTAINER_W } else { 0.14 * k }, if sy > 0.0 { CONTAINER_W } else { 0.14 * k }, 0.1 * k);
            add(Mesh::from(Cuboid::from_size(size)).translated_by(Vec3::new(x * (h - 0.07 * k), y * (h - 0.07 * k), z * (l - 0.02 * k))));
        }
    }
    // four locking bars across the doors, with handles
    for i in 0..4 {
        let x = -h + CONTAINER_W * (0.14 + 0.24 * i as f32);
        add(Mesh::from(Cylinder::new(0.025 * k, CONTAINER_W - 0.2 * k)).translated_by(Vec3::new(x, 0.0, l + 0.04 * k)));
        add(Mesh::from(Cuboid::new(0.05 * k, 0.3 * k, 0.05 * k)).translated_by(Vec3::new(x + 0.06 * k, -0.1 * k, l + 0.07 * k)));
    }
    m
}

/// The colour of the container in segment `s`, place `j` of a ship's
/// racks: mostly two colours per ship, odd ones in between.
fn container_colour(f: &crate::ships::ShipSpec, s: usize, j: usize) -> usize {
    let h = (s as u32).wrapping_mul(2_654_435_761) ^ (j as u32).wrapping_mul(40_503) ^ (f.segments() as u32 * 977 + f.tanks as u32 * 31);
    let h = h ^ (h >> 13);
    let main = (f.segments() * 3 + f.tanks) % CONTAINER_COLOURS.len();
    let second = (main + 2 + f.rod as usize) % CONTAINER_COLOURS.len();
    match h % 10 {
        0..=4 => main,
        5..=7 => second,
        n => (n as usize * 3 + j) % CONTAINER_COLOURS.len(),
    }
}

/// Where class `class`'s containers sit on its racks, in the order they
/// fill: each one's middle and turn in the ship's frame (long along Z),
/// and its colour.
pub fn rack_slots(class: usize) -> Vec<(Vec3, Quat, usize)> {
    let Design::Modular(f) = &CLASSES[class].design;
    let places = f.racks.places(f.rod_r);
    f.fill_order()
        .into_iter()
        .map(|(s, j)| {
            let (a, b) = places[j];
            (Vec3::new(a, b, f.segment_z(s)), Quat::from_rotation_z(f.racks.turn(a, b)), container_colour(f, s, j))
        })
        .collect()
}

/// A 1 t cargo crate (a small ship's, with no racks): a banded box
/// `CRATE_SIZE` across, its colour one of the containers'.
pub fn build_crate(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, colour: usize) {
    let c = CONTAINER_COLOURS[colour % CONTAINER_COLOURS.len()];
    let paint = materials.add(StandardMaterial { base_color: Color::srgb(c[0], c[1], c[2]), metallic: 0.2, perceptual_roughness: 0.7, ..default() });
    let steel = materials.add(StandardMaterial { base_color: Color::srgb(0.3, 0.31, 0.3), metallic: 0.6, perceptual_roughness: 0.5, ..default() });
    let k = CRATE_SIZE;
    let body = commands.spawn((Mesh3d(meshes.add(Cuboid::new(k, k, k * 1.2))), MeshMaterial3d(paint), Transform::default(), NotShadowCaster)).id();
    commands.entity(root).add_child(body);
    // (steel bands round it, and its corners)
    for z in [-0.45, 0.0, 0.45] {
        let band = commands.spawn((Mesh3d(meshes.add(Cuboid::new(k + 0.03, k + 0.03, 0.06))), MeshMaterial3d(steel.clone()), Transform::from_xyz(0.0, 0.0, z * k * 1.2), NotShadowCaster)).id();
        commands.entity(root).add_child(band);
    }
}

/// a small ship's crate: across, m (and a fifth longer): a little under a
/// drone's width, so one sits square against its top
pub const CRATE_SIZE: f32 = 0.75;

/// container colours, as in the stations' racks
pub const CONTAINER_COLOURS: [[f32; 3]; 7] = [
    [0.85, 0.40, 0.12],
    [0.14, 0.30, 0.58],
    [0.60, 0.13, 0.10],
    [0.20, 0.44, 0.24],
    [0.86, 0.68, 0.14],
    [0.55, 0.56, 0.58],
    [0.88, 0.88, 0.86],
];

/// A ship built from its spec (ships.rs): the cabin of its kind with its
/// port section, the container rod, the engine section with the engines
/// fitted, and what hangs in its ports.
#[allow(clippy::too_many_arguments)]
fn build_modular(
    commands: &mut Commands,
    root: Entity,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    f: &ShipSpec,
    shown: usize,
    marks: Marks,
) {
    let lay = f.layout();
    let r = f.cabin_r;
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
    let quads = QuadLook {
        mk: marks.thrusters,
        stripe: (marks.thrusters >= 2).then(|| mark_material(materials, Kind::Thrusters, marks.thrusters)),
        tank: mat(materials, [0.86, 0.86, 0.84], 0.3, 0.4),
    };
    // (the thrusters' puffs: brighter than the main plume's flame, so a
    // small puff shows)
    let flame_mat = materials.add(StandardMaterial { base_color: Color::linear_rgb(7.0, 7.0, 7.5), unlit: true, alpha_mode: AlphaMode::Add, cull_mode: None, ..default() });
    let flame_mesh = meshes.add(puff());
    let along = Quat::from_rotation_x(FRAC_PI_2);
    // a band round the hull at `z`, `w` wide, on radius `rad`
    let band = |commands: &mut Commands, meshes: &mut Assets<Mesh>, m: &Handle<StandardMaterial>, rad: f32, z: f32, w: f32| {
        part(commands, lathe(&[(rad + 0.015, z - w * 0.5), (rad + 0.015, z + w * 0.5)], 48), m, Transform::default(), meshes);
    };
    // a ball's profile, centre `c`, radius `rr`, from angle a0 to a1 (from
    // the nose)
    let ball = |c: f32, rr: f32, a0: f32, a1: f32, n: usize| -> Vec<(f32, f32)> {
        (0..=n)
            .map(|i| {
                let a = a0 + (a1 - a0) * i as f32 / n as f32;
                (rr * a.sin(), c - rr * a.cos())
            })
            .collect()
    };
    let pi = std::f32::consts::PI;

    // the reactor's trims: coolant panels, a blue-grey and a dull amber
    // (painted, not lit)
    let glow_blue = mat(materials, [0.24, 0.34, 0.44], 0.5, 0.4);
    let glow_amber = mat(materials, [0.55, 0.38, 0.16], 0.6, 0.45);
    let g = r / 1.5;
    // a profile closed at both ends (a flat cap wherever it doesn't come
    // to the axis), so no section is ever open to see through
    let solid = |prof: &[(f32, f32)]| -> Vec<(f32, f32)> {
        let mut v = prof.to_vec();
        if v.first().is_some_and(|p| p.0 > 1e-3) {
            v.insert(0, (0.0, v[0].1));
        }
        if v.last().is_some_and(|p| p.0 > 1e-3) {
            let z = v.last().unwrap().1;
            v.push((0.0, z));
        }
        v
    };
    // a section of the hull from `a` to `b`, radius `rad`, its ends
    // chamfered down, closed
    let ch = 0.12 * g;
    let drum = |a: f32, b: f32, rad: f32| -> Vec<(f32, f32)> { vec![(0.0, a), (rad - ch, a), (rad, a + ch), (rad, b - ch), (rad - ch, b), (0.0, b)] };
    // the joint between two sections: a narrower collar, banded
    let joint = |commands: &mut Commands, meshes: &mut Assets<Mesh>, a: f32, b: f32| {
        let jr = lay.joint_r;
        part(commands, lathe(&solid(&[(jr, a - 0.1), (jr, b + 0.1)]), 40), &dark, Transform::default(), meshes);
        part(commands, lathe(&[(jr + 0.02, (a + b) * 0.5 - 0.05), (jr + 0.02, (a + b) * 0.5 + 0.05)], 40), &metal, Transform::default(), meshes);
    };

    // ---- 1. the cabin, closed at its end
    let z0 = lay.nose;
    let c1 = lay.cabin_end;
    match f.cabin {
        Cabin::Soyuz => {
            // the orbital module, a ball; a short neck; the descent
            // module, a bell widening to the hull
            let (om_r, om_len) = (r * 0.62, r * 1.1);
            let om: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let a = i as f32 / 16.0 * pi;
                    (om_r * a.sin(), z0 + om_len * 0.5 * (1.0 - a.cos()))
                })
                .collect();
            part(commands, lathe(&om, 40), &paint, Transform::default(), meshes);
            band(commands, meshes, &accent, om_r, z0 + om_len * 0.5, 0.36 * k);
            let neck = z0 + om_len;
            part(commands, lathe(&solid(&[(r * 0.32, neck - 0.05), (r * 0.32, neck + 0.15 * r + 0.05)]), 24), &dark, Transform::default(), meshes);
            let d0 = neck + 0.15 * r;
            let bell: Vec<(f32, f32)> = (0..=14)
                .map(|i| {
                    let t = i as f32 / 14.0;
                    (r * (0.5 + 0.5 * t.powf(0.55)), d0 + (c1 - d0) * t)
                })
                .collect();
            part(commands, lathe(&solid(&bell), 48), &paint, Transform::default(), meshes);
        }
        Cabin::Dome => {
            // a squat dome, closed at the nose
            let dome: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let a = i as f32 / 16.0 * FRAC_PI_2;
                    (r * a.sin(), z0 + (c1 - z0) * (1.0 - a.cos()))
                })
                .collect();
            part(commands, lathe(&solid(&dome), 48), &paint, Transform::default(), meshes);
            band(commands, meshes, &accent, r, c1 - 0.15, 0.22 * k);
        }
        Cabin::Ogive => {
            // a pointed nose (a tangent ogive), an armour band where it ends
            let len = c1 - z0;
            let ogive: Vec<(f32, f32)> = (0..=18)
                .map(|i| {
                    let t = i as f32 / 18.0;
                    (if i == 0 { 0.0 } else { r * (1.0 - (1.0 - t) * (1.0 - t)).sqrt() }, z0 + len * t)
                })
                .collect();
            part(commands, lathe(&solid(&ogive), 48), &paint, Transform::default(), meshes);
            band(commands, meshes, &accent, r, c1 - 0.15, 0.3 * k);
        }
        Cabin::TwinBall => {
            // a small ball at the nose, sunk into the half ball behind it
            let r1 = 0.45 * r;
            let cb = z0 + r1;
            part(commands, lathe(&ball(cb, r1, 0.0, pi, 20), 32), &paint, Transform::default(), meshes);
            band(commands, meshes, &accent, r1, cb, 0.16 * k);
            part(commands, lathe(&solid(&ball(c1, r, 0.0, FRAC_PI_2, 18)), 48), &paint, Transform::default(), meshes);
            band(commands, meshes, &accent, r, c1 - 0.12, 0.2 * k);
        }
        Cabin::Bullet => {
            // half an ellipsoid, long
            let nose: Vec<(f32, f32)> = (0..=18)
                .map(|i| {
                    let a = i as f32 / 18.0 * FRAC_PI_2;
                    (r * a.sin(), z0 + (c1 - z0) * (1.0 - a.cos()))
                })
                .collect();
            part(commands, lathe(&solid(&nose), 48), &paint, Transform::default(), meshes);
            for z in [c1 - 0.15, z0 + (c1 - z0) * 0.55] {
                let rad = r * (1.0 - (1.0 - (z - z0) / (c1 - z0)).powi(2)).sqrt();
                band(commands, meshes, &accent, rad, z, 0.12 * k);
            }
        }
        Cabin::Spindle => {
            // a slender ogive, a small ball at its tip
            let tb = 0.2 * r;
            let a0 = z0 + tb * 1.6;
            let len = c1 - a0;
            let ogive: Vec<(f32, f32)> = (0..=18)
                .map(|i| {
                    let t = i as f32 / 18.0;
                    ((r * (1.0 - (1.0 - t) * (1.0 - t)).sqrt()).max(tb * 0.6), a0 + len * t)
                })
                .collect();
            part(commands, lathe(&solid(&ogive), 48), &paint, Transform::default(), meshes);
            part(commands, Sphere::new(tb).mesh().uv(20, 12), &accent, Transform::from_xyz(0.0, 0.0, z0 + tb), meshes);
            band(commands, meshes, &accent, r, c1 - 0.15, 0.22 * k);
        }
    }
    // antennas: masts out to the cabin's sides (and one up), swept back,
    // each its own length, a foot and a tip
    let az = c1 - 0.35 * r;
    let spots: [f32; 3] = [0.25, pi - 0.25, FRAC_PI_2 + 0.5];
    let seed = (f.body_len * 13.0) as usize + f.tanks * 7 + f.retro as usize * 3 + f.body as usize;
    for (i, &a) in spots.iter().take(f.antennas).enumerate() {
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let h = ((seed + i * 5 + 1) * 2_654_435_761 % 1000) as f32 / 1000.0;
        let len = (0.7 + 2.3 * h) * g;
        let foot = out * (r * 0.9) + Vec3::Z * az;
        let tip = foot + (out + Vec3::Z * 0.3).normalize() * len;
        part(commands, Mesh::from(Cylinder::new(0.07 * k, 0.16)), &dark, Transform::from_translation(foot).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)), meshes);
        let (m, t) = beam(foot, tip, 0.025 * k.max(0.8));
        part(commands, m, &metal, t, meshes);
        part(commands, Sphere::new(0.05 * k.max(0.8)).mesh().uv(8, 6), &accent, Transform::from_translation(tip), meshes);
    }
    // the headlamp, a searchlight under the cabin near its widest,
    // looking ahead: a short drum held at its middle in a yoke on a
    // turntable, cooling rings round its back, a bezel round its front;
    // a dark lens, and over it the lit one with a halo round it and a
    // light on the hull near (head_lamps)
    {
        let lens = mat(materials, [0.08, 0.09, 0.1], 0.9, 0.08);
        let glow = materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.96, 0.85), emissive: LinearRgba::rgb(160.0, 150.0, 120.0), unlit: true, ..default() });
        let halo = materials.add(StandardMaterial { base_color: Color::srgb(1.6, 1.48, 1.2), base_color_texture: Some(halo_image(images)), unlit: true, alpha_mode: AlphaMode::Add, double_sided: true, cull_mode: None, ..default() });
        let z = c1 - (c1 - z0) * 0.22;
        // (the light as bright as a lamp of 1.3 k; the lamp itself small)
        let lk = k * 1.3;
        let k = k * 0.55;
        let out = Vec3::NEG_Y;
        let fwd = Quat::from_rotation_x(-FRAC_PI_2);
        // the turntable on the hull, a post, and the yoke's foot
        let foot = out * (r * 0.97) + Vec3::Z * z;
        part(commands, Mesh::from(Cylinder::new(0.3 * k, 0.12 * k)), &metal, Transform::from_translation(foot + out * 0.04 * k), meshes);
        let at = out * (r * 0.97 + 0.62 * k) + Vec3::Z * z;
        let (m, t) = beam(foot, out * (r * 0.97 + 0.2 * k) + Vec3::Z * z, 0.1 * k);
        part(commands, m, &dark, t, meshes);
        // (the yoke: a bar across under the drum, an arm up each side to
        // its trunnions)
        let base_y = out * (r * 0.97 + 0.22 * k) + Vec3::Z * z;
        part(commands, Mesh::from(Cuboid::new(1.0 * k, 0.08 * k, 0.16 * k)), &dark, Transform::from_translation(base_y), meshes);
        for sx in [-1.0f32, 1.0] {
            let side = Vec3::X * sx * 0.46 * k;
            part(commands, Mesh::from(Cuboid::new(0.07 * k, 0.42 * k, 0.16 * k)), &dark, Transform::from_translation((base_y + at) * 0.5 + side), meshes);
            part(commands, Mesh::from(Cylinder::new(0.08 * k, 0.12 * k)), &metal, Transform::from_translation(at + side).with_rotation(Quat::from_rotation_z(FRAC_PI_2)), meshes);
        }
        // the drum, a touch longer than wide, its back rounded off
        part(commands, Mesh::from(Cylinder::new(0.36 * k, 0.8 * k)), &dark, Transform::from_translation(at).with_rotation(fwd), meshes);
        part(commands, Sphere::new(0.36 * k).mesh().uv(16, 8).scaled_by(Vec3::new(1.0, 1.0, 0.45)), &dark, Transform::from_translation(at + Vec3::Z * 0.4 * k), meshes);
        for i in 0..3 {
            part(commands, Mesh::from(Torus::new(0.35 * k, 0.41 * k)), &metal, Transform::from_translation(at + Vec3::Z * (0.08 + 0.1 * i as f32) * k).with_rotation(fwd), meshes);
        }
        // the bezel round the front, and the glass in it
        part(commands, Mesh::from(Torus::new(0.3 * k, 0.42 * k)), &metal, Transform::from_translation(at - Vec3::Z * 0.4 * k).with_rotation(fwd), meshes);
        part(commands, Mesh::from(Cylinder::new(0.31 * k, 0.02)), &lens, Transform::from_translation(at - Vec3::Z * 0.41 * k).with_rotation(fwd), meshes);
        let lit = at - Vec3::Z * 0.43 * k;
        let e = commands.spawn((Mesh3d(meshes.add(Cylinder::new(0.31 * k, 0.02))), MeshMaterial3d(glow), Transform::from_translation(lit).with_rotation(fwd), NotShadowCaster, Visibility::Hidden, HeadLamp(root))).id();
        commands.entity(root).add_child(e);
        // (the halo: a soft round glow, turned to the camera: head_lamps)
        let e = commands.spawn((Mesh3d(meshes.add(Rectangle::new(2.0 * k, 2.0 * k))), MeshMaterial3d(halo), Transform::from_translation(lit - Vec3::Z * 0.25 * k), NotShadowCaster, bevy::light::NotShadowReceiver, Visibility::Hidden, HeadLamp(root), LampHalo)).id();
        commands.entity(root).add_child(e);
        let e = commands.spawn((PointLight { color: Color::srgb(1.0, 0.94, 0.8), intensity: 40_000.0 * lk * lk, range: 6.0 * lk, shadow_maps_enabled: false, ..default() }, Transform::from_translation(lit - Vec3::Z * 0.4 * k), Visibility::Hidden, HeadLamp(root))).id();
        commands.entity(root).add_child(e);
    }
    // the scanner: a dish on an arm out from the cabin's side, below the
    // antennas, looking ahead
    if marks.scanner > 0 {
        let a = -0.55f32;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let foot = out * (r * 0.92) + Vec3::Z * (c1 - 0.55 * r);
        let reach = 0.75;
        let dish = commands.spawn((Transform::from_translation(foot + out * reach), Visibility::Inherited)).id();
        commands.entity(root).add_child(dish);
        build_scanner(commands, dish, meshes, materials, marks.scanner, Vec3::new(-out.y, out.x, 0.0), -out);
        let (m, t) = beam(foot, foot + out * reach, 0.07);
        part(commands, m, &dark, t, meshes);
    }
    joint(commands, meshes, c1, lay.retro_from);

    // ---- 2. the retro ring: a short section, its retro thrusters firing
    // forward
    let (q0, q1) = (lay.retro_from, lay.retro_end);
    let qm = (q0 + q1) * 0.5;
    let col = r;
    match f.retro {
        1 => part(commands, lathe(&drum(q0, q1, r), 48), &metal, Transform::default(), meshes),
        2 => {
            part(commands, lathe(&drum(q0, q1, r), 48), &paint, Transform::default(), meshes);
            for z in [q0 + 0.15, q1 - 0.15] {
                band(commands, meshes, &dark, r, z, 0.08);
            }
        }
        3 => part(commands, lathe(&drum(q0, q1, r), 48), &accent, Transform::default(), meshes),
        4 => part(commands, lathe_flat(&drum(q0, q1, r), 8), &dark, Transform::default(), meshes),
        5 => {
            part(commands, lathe(&drum(q0, q1, r), 48), &dark, Transform::default(), meshes);
            band(commands, meshes, &metal, r, qm, 0.06);
        }
        _ => part(commands, lathe(&drum(q0, q1, r), 48), &dark, Transform::default(), meshes),
    }
    let retro_n = [4, 4, 6, 4, 8, 6][f.retro as usize % 6];
    let retro_off = if retro_n == 4 && f.retro % 2 == 1 { 0.0 } else { std::f32::consts::FRAC_PI_4 };
    for i in 0..retro_n {
        let a = i as f32 / retro_n as f32 * TAU + retro_off;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        add_quad(commands, root, meshes, &dark, &dark, &flame_mat, &flame_mesh, out * (col + 0.12 * k) + Vec3::Z * qm, out, k * 0.85, &quads, Nozzles::Retro);
    }
    joint(commands, meshes, q1, lay.ports_from);

    // ---- 3. the body: a section a row of ports long, every other one a
    // little thicker; trimmed by its design; a round marker where each
    // port is
    let rows = f.body_rows();
    for row in 0..rows {
        let (a, b, rad) = f.body_seg(row);
        if f.body == 4 {
            part(commands, lathe_flat(&drum(a, b, rad), 8), &paint, Transform::from_rotation(Quat::from_rotation_z(TAU / 16.0)), meshes);
        } else {
            part(commands, lathe(&drum(a, b, rad), 48), &paint, Transform::default(), meshes);
        }
        let m = (a + b) * 0.5;
        match f.body {
            1 => {
                let n = ((b - a) / 0.7).floor() as usize;
                for i in 1..n {
                    band(commands, meshes, &metal, rad, a + (b - a) * i as f32 / n as f32, 0.05);
                }
            }
            2 => {
                for i in 0..4 {
                    let ang = i as f32 * FRAC_PI_2 + std::f32::consts::FRAC_PI_4 + if row % 2 == 1 { std::f32::consts::FRAC_PI_4 } else { 0.0 };
                    let out = Vec3::new(ang.cos(), ang.sin(), 0.0) * (rad + 0.03);
                    let (mm, t) = beam(out + Vec3::Z * (a + 0.25), out + Vec3::Z * (b - 0.25), 0.05);
                    part(commands, mm, &metal, t, meshes);
                }
            }
            3 => {
                for z in [a + 0.3, b - 0.3] {
                    band(commands, meshes, &accent, rad, z, 0.18 * k);
                }
            }
            5 => {
                for z in [a + 0.45, b - 0.45] {
                    part(commands, lathe(&[(rad, z - 0.25), (rad + 0.05, z - 0.2), (rad + 0.05, z + 0.2), (rad, z + 0.25)], 48), &dark, Transform::default(), meshes);
                }
            }
            4 => {}
            _ => band(commands, meshes, &dark, rad, m, 0.1),
        }
        if row + 1 < rows {
            joint(commands, meshes, b, f.body_seg(row + 1).0);
        }
    }
    for kp in 0..f.ports.min(MAX_PORTS) {
        let (at, out) = hardpoint(f, kp);
        let face = Quat::from_rotation_arc(Vec3::Y, out);
        part(commands, Mesh::from(Cylinder::new(0.3, 0.04)), &accent, Transform::from_translation(at + out * 0.01).with_rotation(face), meshes);
        part(commands, Mesh::from(Cylinder::new(0.2, 0.05)), &dark, Transform::from_translation(at + out * 0.015).with_rotation(face), meshes);
    }
    joint(commands, meshes, lay.ports_to, lay.side_from);

    // ---- 4. the side thrusters' ring
    let (t0, t1) = (lay.side_from, lay.capsule_end);
    let tm = (t0 + t1) * 0.5;
    match f.side {
        1 => {
            part(commands, lathe(&drum(t0, t1, r), 48), &metal, Transform::default(), meshes);
            band(commands, meshes, &accent, r, tm, 0.25 * g);
        }
        3 => {
            part(commands, lathe(&drum(t0, t1, r), 48), &paint, Transform::default(), meshes);
            for z in [t0 + 0.15, t1 - 0.15] {
                band(commands, meshes, &dark, r, z, 0.08);
            }
        }
        4 => part(commands, lathe_flat(&drum(t0, t1, r), 6), &dark, Transform::default(), meshes),
        5 => {
            part(commands, lathe(&drum(t0, t1, r), 48), &metal, Transform::default(), meshes);
            band(commands, meshes, &dark, r, tm, 0.06);
        }
        _ => part(commands, lathe(&drum(t0, t1, r), 48), &dark, Transform::default(), meshes),
    }
    let side_n = [4, 4, 4, 6, 6, 4][f.side as usize % 6];
    for i in 0..side_n {
        let a = i as f32 / side_n as f32 * TAU + std::f32::consts::FRAC_PI_4;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        add_quad(commands, root, meshes, &dark, &dark, &flame_mat, &flame_mesh, out * (r + 0.12 * k) + Vec3::Z * tm, out, k, &quads, Nozzles::Side);
    }
    if f.segments() == 0 {
        joint(commands, meshes, t1, lay.spine_end);
    }

    // ---- 5. a freighter's container rod: a row of segments, a container
    // long, of the rod's design; the containers on their cradles
    if f.segments() > 0 {
        let (s0, s1) = (lay.capsule_end - 0.1, lay.spine_end + 0.15);
        let rr = f.rod_r;
        let neck = rr * 0.45;
        let segs: Vec<(f32, f32)> = (0..f.segments()).map(|s| (lay.capsule_end + 0.2 + s as f32 * SEGMENT, lay.capsule_end + 0.2 + (s + 1) as f32 * SEGMENT)).collect();
        part(commands, lathe(&[(neck, s0), (neck, s1)], 16), &dark, Transform::default(), meshes);
        match f.rod {
            1 => {
                // a square truss: four longerons, a frame at every joint,
                // braces across each bay
                let corners: Vec<Vec3> = (0..4).map(|i| {
                    let a = i as f32 * FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
                    Vec3::new(a.cos(), a.sin(), 0.0) * rr
                }).collect();
                for c in &corners {
                    let (m, t) = beam(*c + Vec3::Z * s0, *c + Vec3::Z * s1, 0.06);
                    part(commands, m, &metal, t, meshes);
                }
                for (si, &(a, b)) in segs.iter().enumerate() {
                    for z in [a, b] {
                        for i in 0..4 {
                            let (m, t) = beam(corners[i] + Vec3::Z * z, corners[(i + 1) % 4] + Vec3::Z * z, 0.05);
                            part(commands, m, &accent, t, meshes);
                        }
                    }
                    for i in 0..4 {
                        let (p, q) = if (i + si) % 2 == 0 { (a, b) } else { (b, a) };
                        let (m, t) = beam(corners[i] + Vec3::Z * p, corners[(i + 1) % 4] + Vec3::Z * q, 0.03);
                        part(commands, m, &dark, t, meshes);
                    }
                }
            }
            2 => {
                // a smooth tube, collars at the joints
                part(commands, lathe(&[(rr * 0.85, s0), (rr * 0.85, s1)], 24), &paint, Transform::default(), meshes);
                for &(a, _) in &segs {
                    part(commands, lathe(&[(rr * 0.85, a - 0.1), (rr * 1.05, a - 0.05), (rr * 1.05, a + 0.05), (rr * 0.85, a + 0.1)], 24), &accent, Transform::default(), meshes);
                }
            }
            3 => {
                // hexagonal segments, dark joints
                for &(a, b) in &segs {
                    part(commands, lathe_flat(&[(neck, a + 0.1), (rr, a + 0.2), (rr, b - 0.2), (neck, b - 0.1)], 6), &paint, Transform::default(), meshes);
                }
            }
            4 => {
                // barrels with a pair of bands each
                for &(a, b) in &segs {
                    part(commands, lathe(&[(neck, a + 0.12), (rr, a + 0.3), (rr, b - 0.3), (neck, b - 0.12)], 24), &metal, Transform::default(), meshes);
                    for z in [a + 0.7, b - 0.7] {
                        band(commands, meshes, &accent, rr, z, 0.12);
                    }
                }
            }
            5 => {
                // an open lattice: three longerons, ring frames
                for i in 0..3 {
                    let a = i as f32 / 3.0 * TAU + FRAC_PI_2;
                    let c = Vec3::new(a.cos(), a.sin(), 0.0) * rr;
                    let (m, t) = beam(c + Vec3::Z * s0, c + Vec3::Z * s1, 0.05);
                    part(commands, m, &metal, t, meshes);
                }
                for &(a, b) in &segs {
                    for z in [a, (a + b) * 0.5] {
                        part(commands, Mesh::from(Torus::new(rr - 0.04, rr + 0.04)), &accent, Transform::from_xyz(0.0, 0.0, z).with_rotation(along), meshes);
                    }
                }
            }
            _ => {
                // barrels, bevelled, every other a shade darker, banded
                let bevel = (rr * 0.8).min(0.35);
                for (s, &(a, b)) in segs.iter().enumerate() {
                    let (a, b) = (a + 0.12, b - 0.12);
                    part(commands, lathe(&[(neck, a), (rr, a + bevel), (rr, b - bevel), (neck, b)], 24), if s % 2 == 0 { &metal } else { &paint }, Transform::default(), meshes);
                    part(commands, lathe(&[(rr + 0.02, (a + b) * 0.5 - 0.12), (rr + 0.02, (a + b) * 0.5 + 0.12)], 24), &accent, Transform::default(), meshes);
                }
            }
        }
        let places = f.racks.places(f.rod_r);
        let sides_mesh = meshes.add(container_sides());
        let doors_mesh = meshes.add(Rectangle::new(CONTAINER_W - 0.02, CONTAINER_W - 0.02));
        let front_mesh = meshes.add(Rectangle::new(CONTAINER_W - 0.02, CONTAINER_W - 0.02));
        let steel_mesh = meshes.add(container_hardware());
        // as many containers as the load needs, in the order racks fill;
        // a container's cradle (arms out from the rod to it) only where one
        // sits
        let loaded: std::collections::HashSet<(usize, usize)> = f.fill_order().into_iter().take(shown).collect();
        for s in 0..f.segments() {
            let zc = f.segment_z(s);
            for (j, &(a, b)) in places.iter().enumerate() {
                if !loaded.contains(&(s, j)) {
                    continue;
                }
                let out = Vec3::new(a, b, 0.0);
                for z in [zc - CONTAINER_L * 0.5 + 0.2, zc + CONTAINER_L * 0.5 - 0.2] {
                    let foot = out.normalize_or(Vec3::X) * rr;
                    let (m, t) = beam(foot + Vec3::Z * z, out + Vec3::Z * z, 0.08);
                    part(commands, m, &metal, t, meshes);
                }
                let colour = container_colour(f, s, j);
                let [side_m, door_m, front_m, steel_m] = &containers[colour];
                let at = Vec3::new(a, b, zc);
                // (the wide rings' containers turned to face out)
                let q = Quat::from_rotation_z(f.racks.turn(a, b));
                for (mesh, m, tr) in [
                    (&sides_mesh, side_m, Transform::from_translation(at).with_rotation(q)),
                    (&doors_mesh, door_m, Transform::from_translation(at + Vec3::Z * (CONTAINER_L * 0.5 + 0.005)).with_rotation(q)),
                    (&front_mesh, front_m, Transform::from_translation(at - Vec3::Z * (CONTAINER_L * 0.5 + 0.005)).with_rotation(q * Quat::from_rotation_y(pi))),
                    (&steel_mesh, steel_m, Transform::from_translation(at).with_rotation(q)),
                ] {
                    let e = commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
                    commands.entity(root).add_child(e);
                }
            }
        }
    }

    // ---- 6. the reactor: a short section of the hull, trimmed by design
    let (r0, r1) = (lay.spine_end, lay.reactor_end);
    let rm = (r0 + r1) * 0.5;
    if f.reactor == 4 {
        part(commands, lathe_flat(&drum(r0, r1, r), 6), &paint, Transform::default(), meshes);
    } else {
        part(commands, lathe(&drum(r0, r1, r), 48), &paint, Transform::default(), meshes);
    }
    match f.reactor {
        0 => {
            // a band of glowing slits round its middle
            for i in 0..12 {
                let a = i as f32 / 12.0 * TAU;
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                part(commands, Mesh::from(Cuboid::new(0.08, 0.03, (r1 - r0) * 0.45)), &glow_blue, Transform::from_translation(out * (r + 0.005) + Vec3::Z * rm).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)), meshes);
            }
        }
        1 => band(commands, meshes, &glow_blue, r, rm, 0.08),
        2 => {
            let n = 6;
            for i in 1..n {
                band(commands, meshes, &metal, r, r0 + (r1 - r0) * i as f32 / n as f32, 0.05);
            }
        }
        3 => {
            for z in [r0 + (r1 - r0) * 0.3, r0 + (r1 - r0) * 0.7] {
                band(commands, meshes, &accent, r, z, 0.15 * k);
            }
        }
        4 => {
            for i in 0..6 {
                let a = i as f32 / 6.0 * TAU;
                let c = Vec3::new(a.cos(), a.sin(), 0.0) * (r + 0.01);
                let (m, t) = beam(c + Vec3::Z * (r0 + 0.25), c + Vec3::Z * (r1 - 0.25), 0.025);
                part(commands, m, &glow_amber, t, meshes);
            }
        }
        _ => {
            for z in [r0 + (r1 - r0) * 0.25, r0 + (r1 - r0) * 0.75] {
                band(commands, meshes, &glow_blue, r, z, 0.05);
            }
        }
    }
    joint(commands, meshes, r1, lay.tanks_from);

    // ---- 7. the fuel section: a slim core, its tanks (banded drums) in
    // full rings round it, evenly
    let (e0, e9) = (lay.tanks_from, lay.tanks_end);
    let core_r = lay.core_r;
    part(commands, lathe(&drum(e0, e9, core_r), 40), &paint, Transform::default(), meshes);
    let per = f.tanks_per_ring();
    let rings = f.tanks.div_ceil(per).max(1);
    let ring_len = (e9 - e0) / rings as f32;
    let tr = lay.tank_r;
    let ring_r = core_r + tr * 0.75;
    for ring in 0..rings {
        let (a0, a1) = (e0 + ring as f32 * ring_len + 0.1, e0 + (ring + 1) as f32 * ring_len - 0.1);
        let zc = (a0 + a1) * 0.5;
        for i in 0..per {
            let a = i as f32 / per as f32 * TAU + if per == 4 { std::f32::consts::FRAC_PI_4 } else { 0.0 };
            let c = Vec3::new(a.cos(), a.sin(), 0.0) * ring_r;
            let tank = lathe(&[(0.0, a0), (tr * 0.7, a0 + tr * 0.1), (tr, a0 + tr * 0.5), (tr, a1 - tr * 0.5), (tr * 0.7, a1 - tr * 0.1), (0.0, a1)], 28);
            part(commands, tank, &paint, Transform::from_translation(c), meshes);
            for z in [a0 + (a1 - a0) * 0.3, a0 + (a1 - a0) * 0.7] {
                part(commands, lathe(&[(tr + 0.015, z - 0.06), (tr + 0.015, z + 0.06)], 28), if f.tank_design % 2 == 0 { &accent } else { &dark }, Transform::from_translation(c), meshes);
            }
            let _ = zc;
        }
        if ring + 1 < rings {
            band(commands, meshes, &dark, core_r, a1 + 0.1, 0.12);
        }
    }
    joint(commands, meshes, e9, lay.engine_from);

    // ---- the engine section: a short section of the hull, its aft end
    // the thrust plate the engine hangs from
    let e1 = lay.prop_end;
    let plate_r = r * 0.85;
    part(commands, lathe(&drum(lay.engine_from, e1, plate_r), 48), &paint, Transform::default(), meshes);
    band(commands, meshes, &dark, plate_r, e1 - 0.2, 0.2);

    // ---- 8. the engine: one, as fitted, its look by its model: Mk1 a
    // plain bell; Mk2 banded, struts round its throat; Mk3 bigger, ribbed
    // with cooling bands, a turbopump; Meridian's Tradewind long and slim
    // in a gimbal ring; Lantern's Sprint short and wide round a plug
    let raw = marks.engines.max(1);
    let (bell_r, bell_len) = match raw {
        1 => (lay.bell_r * 0.9, lay.bell_len * 0.9),
        2 => (lay.bell_r * 0.95, lay.bell_len),
        4 => (lay.bell_r * 0.75, lay.bell_len * 1.2),
        5 => (lay.bell_r * 1.05, lay.bell_len * 0.65),
        _ => (lay.bell_r, lay.bell_len * 1.05),
    };
    let bell_at = |s: f32| bell_r * (0.3 + 0.7 * s.powf(0.6));
    let bell_profile: Vec<(f32, f32)> = (0..=16)
        .map(|i| {
            let s = i as f32 / 16.0;
            (bell_at(s), e1 + bell_len * s)
        })
        .collect();
    let e = commands.spawn((Mesh3d(meshes.add(lathe(&bell_profile, 40))), MeshMaterial3d(bell_mat.clone()), Transform::default(), NotShadowCaster)).id();
    commands.entity(root).add_child(e);
    let ring = |rad: f32, t: f32| Mesh::from(Torus::new(rad - t * 0.3, rad + t));
    let bands: &[f32] = match raw {
        1 => &[],
        2 => &[0.35, 0.7],
        4 => &[0.2, 0.97],
        5 => &[0.97],
        _ => &[0.15, 0.3, 0.45, 0.6, 0.75, 0.97],
    };
    for &b in bands {
        part(commands, ring(bell_at(b), 0.025 * bell_r), &metal, Transform::from_xyz(0.0, 0.0, e1 + bell_len * b).with_rotation(along), meshes);
    }
    if raw >= 2 {
        let stripe = mark_material(materials, Kind::Engines, raw);
        part(commands, ring(bell_at(0.08), 0.04 * bell_r), &stripe, Transform::from_xyz(0.0, 0.0, e1 + bell_len * 0.08).with_rotation(along), meshes);
    }
    // the throat's mount: struts from the plate (Mk2 on), a turbopump
    // beside it (Mk3), a gimbal ring (Tradewind), a plug (Sprint)
    if raw >= 2 {
        let n = if raw == 3 { 8 } else { 6 };
        for s in 0..n {
            let a = s as f32 / n as f32 * TAU;
            let p = Vec2::new(a.cos(), a.sin());
            let (m, t) = beam((p * plate_r * 0.85).extend(e1 - 0.05), (p * bell_at(0.25)).extend(e1 + bell_len * 0.25), 0.05 * k);
            part(commands, m, &metal, t, meshes);
        }
    }
    if raw == 3 {
        for s in [1.0f32, -1.0] {
            part(commands, Mesh::from(Cylinder::new(bell_r * 0.16, bell_len * 0.3)), &metal, Transform::from_xyz(s * bell_r * 0.55, 0.0, e1 + bell_len * 0.15).with_rotation(along), meshes);
        }
    }
    if raw == 4 {
        part(commands, Mesh::from(Torus::new(bell_at(0.12) + 0.05, bell_at(0.12) + 0.12)), &accent, Transform::from_xyz(0.0, 0.0, e1 + bell_len * 0.12).with_rotation(along), meshes);
    }
    if raw == 5 {
        part(commands, lathe(&[(bell_r * 0.25, e1), (bell_r * 0.3, e1 + bell_len * 0.5), (0.0, e1 + bell_len * 1.05)], 24), &metal, Transform::default(), meshes);
    }
    add_drive_glow(commands, root, meshes, materials, images, Vec3::Z * (e1 + bell_len), bell_r);

    // ---- what sits in the external slots: missile bays (racks, their
    // rockets lying along the hull, thrown out sideways when they fire),
    // railguns, point defence turrets (drones: drone.rs)
    for slot in 0..crate::modules::SLOTS {
        let Some((kind, mk)) = marks.slots.0[slot] else { continue };
        let i = marks.slots.index(slot).unwrap_or(0);
        match kind {
            Kind::MissileBay => {
                let (centre, out) = bay_pod(f, slot);
                let rack = commands.spawn((Transform::from_translation(centre).with_rotation(rack_turn(out)).with_scale(Vec3::splat(RACK_SCALE)), Visibility::Inherited)).id();
                commands.entity(root).add_child(rack);
                build_rack(commands, rack, meshes, materials, marks.loaded[i.min(5)], mk);
            }
            Kind::Railgun => {
                let (at, out) = railgun_mount(f, slot, mk);
                // (its up out from the hull, its barrel forward along -Z: out
                // is across the hull's axis, so turning Y onto it leaves Z
                // alone)
                let gun = commands.spawn((Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)), Visibility::Inherited)).id();
                commands.entity(root).add_child(gun);
                build_railgun(commands, gun, meshes, materials, mk, Some((root, i)));
            }
            Kind::Pds => {
                let (pivot, out) = turret_mount(f, slot);
                // raised on its mount off the hull, clear of it
                let mount = commands.spawn((Transform::from_translation(pivot - out * TURRET_RISE * PDS_SCALE).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)).with_scale(Vec3::splat(PDS_SCALE)), Visibility::Inherited)).id();
                commands.entity(root).add_child(mount);
                build_turret_mount(commands, mount, meshes, materials);
                let head = commands.spawn((Transform::from_translation(pivot).with_rotation(Quat::from_rotation_arc(Vec3::NEG_Z, out)).with_scale(Vec3::splat(PDS_SCALE)), Visibility::Inherited, TurretHead(i))).id();
                commands.entity(root).add_child(head);
                build_turret(commands, head, meshes, materials, mk.clamp(1, 4));
            }
            Kind::Drone => {
                // the drone's cradle (the drone itself: drone.rs)
                let cradle = commands.spawn((crate::drone::cradle_mount(f, slot), Visibility::Inherited)).id();
                commands.entity(root).add_child(cradle);
                crate::drone::build_cradle(commands, cradle, meshes, materials, mk, Some((root, i)));
            }
            Kind::FuelTank => {
                // an extra tank strapped along the hull over its port: a
                // banded drum on two saddles
                let (tr, tl) = tank_size(mk);
                let (at, out) = hardpoint(f, slot);
                let c = at + out * (tr + 0.08);
                part(commands, Mesh::from(Capsule3d::new(tr, tl - 2.0 * tr)), &paint, Transform::from_translation(c).with_rotation(along), meshes);
                for k in [-0.3f32, 0.3] {
                    let z = Vec3::Z * k * tl;
                    part(commands, Mesh::from(Cylinder::new(tr + 0.02, 0.1)), &dark, Transform::from_translation(c + z).with_rotation(along), meshes);
                    let (m, t) = beam(at + z, at + out * 0.12 + z, 0.18);
                    part(commands, m, &metal, t, meshes);
                }
            }
            _ => {}
        }
    }
}

/// an extra fuel tank of mark `mk`: its radius and its length, m
pub fn tank_size(mk: u8) -> (f32, f32) {
    match mk {
        1 => (0.38, 2.0),
        2 => (0.46, 2.7),
        _ => (0.52, 3.3),
    }
}


/// A railgun's mount on ship spec `f`, in external slot `slot`, for a gun
/// of mark `mk`: on its pylon over the port; its trunnions' middle and
/// the way up (out from the hull).
pub fn railgun_mount(f: &ShipSpec, slot: usize, mk: u8) -> (Vec3, Vec3) {
    let (at, out) = hardpoint(f, slot);
    (at + out * RAIL_PYLON * rail_scale(mk), out)
}

/// how high a railgun's mount holds its trunnions over the hull, m, for
/// a Mk1 (bigger marks are bigger all over: `rail_scale`)
pub const RAIL_PYLON: f32 = 0.7;

/// how far forward of its trunnions a Mk1 railgun's muzzle is, m
pub const RAIL_MUZZLE: f32 = 3.0;

/// how big a railgun of mark `mk` is, against a Mk1
pub fn rail_scale(mk: u8) -> f32 {
    match mk {
        0 | 1 => 0.75,
        2 => 0.85,
        4 => 1.05,
        _ => 0.95,
    }
}

/// where a railgun of mark `mk`'s muzzle is, forward of its trunnions, m
pub fn rail_muzzle(mk: u8) -> f32 {
    RAIL_MUZZLE * rail_scale(mk)
}

/// A railgun's barrel, which slides back when it fires (the recoil: the
/// game moves it): the model it is on and which of its railguns it is.
#[derive(Component)]
pub struct RailBarrel {
    pub owner: Entity,
    pub gun: usize,
    /// when it last fired (s, the app's clock)
    pub fired: f32,
}

/// how far a railgun's barrel slides back firing, against its length
pub const RAIL_RECOIL: f32 = 0.42;

/// A railgun under `parent`, its up +Y (out from the hull), its barrel
/// forward along -Z, its trunnions at the origin: a heavy turret. On the
/// hull an angular base plate with bolt lugs at its corners and a raised
/// ring; on it a round pedestal, and up from that a yoke, its cheeks
/// holding the gun at big round trunnion caps. The gun: an armoured
/// housing of layered blue-grey plates, chamfered, a stepped block on
/// top with a sensor at its front, a red mark on its side, a power cell
/// out of its back in rings; and out of its front the barrel (its own
/// entity, `RailBarrel`, recoiling), a true rail gun: two rails side by
/// side, slotted down their outer faces, tied by a shroud over their
/// root and braces along them, flared at the muzzle. Better marks are
/// bigger and have more to them: one brace on a Mk1's rails, two on a
/// Mk2's, three on a Mk3's; a Mk2's and a Mk3's capacitor fins on the
/// housing, a Mk3's augmenter rails beside the barrel; Vanguard's Lance
/// with copper field coils round its rails. Its mark as bands on the
/// housing's sides. `owner`: the model it is on, and which of its
/// railguns it is (for the recoil).
pub fn build_railgun(commands: &mut Commands, parent: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, raw: u8, owner: Option<(Entity, usize)>) {
    let raw = raw.max(1);
    let mk = raw.clamp(1, 3);
    let s = rail_scale(raw);
    let g = commands.spawn((Transform::from_scale(Vec3::splat(s)), Visibility::Inherited)).id();
    commands.entity(parent).add_child(g);
    let armour = mat(materials, [0.3, 0.34, 0.42], 0.45, 0.5);
    let armour2 = mat(materials, [0.38, 0.42, 0.5], 0.45, 0.5);
    let dark = mat(materials, [0.09, 0.09, 0.1], 0.55, 0.45);
    let plate = mat(materials, [0.16, 0.16, 0.17], 0.6, 0.5);
    let rail_m = mat(materials, [0.26, 0.27, 0.29], 0.85, 0.35);
    let steel = mat(materials, [0.55, 0.57, 0.6], 0.85, 0.35);
    let red = mat(materials, [0.75, 0.12, 0.1], 0.2, 0.5);
    let yellow = mat(materials, [0.9, 0.7, 0.1], 0.2, 0.55);
    let tc = crate::ship_model::TRIM;
    let stripe = mat(materials, tc, 0.3, 0.5);
    let copper = mat(materials, [0.62, 0.38, 0.2], 0.9, 0.4);
    let barrel = commands.spawn((Transform::default(), Visibility::Inherited)).id();
    commands.entity(g).add_child(barrel);
    if let Some((o, gun)) = owner {
        commands.entity(barrel).insert(RailBarrel { owner: o, gun, fired: f32::NEG_INFINITY });
    }
    let mut add_to = |commands: &mut Commands, to: Entity, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(to).add_child(e);
    };
    let along = Quat::from_rotation_x(FRAC_PI_2);
    let side_axis = Quat::from_rotation_z(FRAC_PI_2);
    let up = Quat::from_rotation_x(-FRAC_PI_2);
    let y0 = -RAIL_PYLON;
    // ---- the base plate on the hull: eight-sided, a raised ring, bolt
    // lugs at four corners
    add_to(commands, g, lathe(&[(0.0, 0.0), (0.78, 0.0), (0.78, 0.05), (0.7, 0.08), (0.0, 0.08)], 8), &plate, Transform::from_xyz(0.0, y0, -0.15).with_rotation(up * Quat::from_rotation_z(std::f32::consts::PI / 8.0)));
    add_to(commands, g, lathe(&[(0.52, 0.0), (0.52, 0.12), (0.44, 0.14), (0.0, 0.14)], 32), &dark, Transform::from_xyz(0.0, y0, -0.15).with_rotation(up));
    for k in 0..4 {
        let a = (k as f32 + 0.5) * FRAC_PI_2;
        let at = Vec3::new(a.cos() * 0.82, y0 + 0.03, -0.15 + a.sin() * 0.82);
        add_to(commands, g, Mesh::from(Cylinder::new(0.09, 0.06)), &plate, Transform::from_translation(at));
        add_to(commands, g, Mesh::from(Cylinder::new(0.04, 0.08)), &dark, Transform::from_translation(at));
    }
    // the pedestal, in rings
    add_to(commands, g, lathe(&[(0.36, 0.1), (0.36, 0.3), (0.3, 0.34), (0.3, 0.5), (0.0, 0.5)], 32), &dark, Transform::from_xyz(0.0, y0, -0.15).with_rotation(up));
    add_to(commands, g, Mesh::from(Torus::new(0.3, 0.38)), &plate, Transform::from_xyz(0.0, y0 + 0.3, -0.15));
    // the yoke: a cross bar on the pedestal, and a cheek up each side to
    // the trunnion caps (big round hubs, ringed)
    add_to(commands, g, Mesh::from(Cuboid::new(0.86, 0.12, 0.42)), &armour, Transform::from_xyz(0.0, y0 + 0.55, -0.1));
    for sx in [-1.0f32, 1.0] {
        let x = sx * 0.4;
        add_to(commands, g, Mesh::from(Cuboid::new(0.1, 0.62, 0.36)), &armour, Transform::from_xyz(x, y0 + 0.86, -0.05));
        add_to(commands, g, Mesh::from(Cuboid::new(0.1, 0.2, 0.3)), &armour, Transform::from_xyz(x, y0 + 0.62, 0.12).with_rotation(Quat::from_rotation_x(0.6)));
        add_to(commands, g, Mesh::from(Cylinder::new(0.2, 0.08)), &dark, Transform::from_xyz(sx * 0.47, 0.0, 0.0).with_rotation(side_axis));
        add_to(commands, g, Mesh::from(Torus::new(0.12, 0.17)), &plate, Transform::from_xyz(sx * 0.52, 0.0, 0.0).with_rotation(side_axis));
        add_to(commands, g, Mesh::from(Cylinder::new(0.08, 0.06)), &steel, Transform::from_xyz(sx * 0.53, 0.0, 0.0).with_rotation(side_axis));
        // (a hazard mark on the cheek)
        add_to(commands, g, Mesh::from(Cuboid::new(0.005, 0.06, 0.1)), &yellow, Transform::from_xyz(x + sx * 0.053, y0 + 0.72, -0.1));
    }
    // ---- the housing: a body, chamfered top edges, a stepped block on
    // top, the side plates proud of it with the mark's bands, a red mark
    let (front, back) = (-0.55f32, 0.5f32);
    let (mid, len) = ((front + back) * 0.5, back - front);
    let w = 0.6 + 0.04 * (mk - 1) as f32;
    add_to(commands, g, Mesh::from(Cuboid::new(w, 0.3, len)), &armour, Transform::from_xyz(0.0, 0.0, mid));
    for sx in [-1.0f32, 1.0] {
        add_to(commands, g, Mesh::from(Cuboid::new(0.14, 0.05, len - 0.04)), &armour2, Transform::from_xyz(sx * (w * 0.5 - 0.05), 0.17, mid).with_rotation(Quat::from_rotation_z(-sx * 0.6)));
        add_to(commands, g, Mesh::from(Cuboid::new(0.03, 0.24, len - 0.2)), &armour2, Transform::from_xyz(sx * (w * 0.5 + 0.015), -0.01, mid + 0.05));
        for k in 0..mk {
            add_to(commands, g, Mesh::from(Cuboid::new(0.006, 0.18, 0.04)), &stripe, Transform::from_xyz(sx * (w * 0.5 + 0.033), -0.01, 0.3 - k as f32 * 0.07));
        }
        // (seams across the plate)
        for z in [-0.25f32, 0.1] {
            add_to(commands, g, Mesh::from(Cuboid::new(0.006, 0.24, 0.012)), &dark, Transform::from_xyz(sx * (w * 0.5 + 0.033), -0.01, z));
        }
    }
    add_to(commands, g, Mesh::from(Cuboid::new(0.004, 0.06, 0.08)), &red, Transform::from_xyz(w * 0.5 + 0.034, 0.06, -0.1));
    add_to(commands, g, Mesh::from(Cuboid::new(w * 0.62, 0.12, len * 0.7)), &armour2, Transform::from_xyz(0.0, 0.2, mid + 0.08));
    add_to(commands, g, Mesh::from(Cuboid::new(w * 0.62, 0.06, 0.18)), &armour2, Transform::from_xyz(0.0, 0.2, mid - len * 0.35 - 0.02).with_rotation(Quat::from_rotation_x(-0.5)));
    add_to(commands, g, Mesh::from(Cuboid::new(w * 0.4, 0.07, len * 0.45)), &armour, Transform::from_xyz(0.0, 0.29, mid + 0.15));
    for k in 0..4 {
        add_to(commands, g, Mesh::from(Cuboid::new(w * 0.36, 0.012, 0.02)), &dark, Transform::from_xyz(0.0, 0.33, mid + 0.02 + k as f32 * 0.07));
    }
    // the sensor at the block's front, and the dark front face round the
    // rails' root
    add_to(commands, g, Mesh::from(Cuboid::new(0.14, 0.1, 0.12)), &dark, Transform::from_xyz(-w * 0.18, 0.2, front + 0.08));
    add_to(commands, g, Mesh::from(Cylinder::new(0.035, 0.01)), &steel, Transform::from_xyz(-w * 0.18, 0.2, front + 0.015).with_rotation(along));
    add_to(commands, g, Mesh::from(Cuboid::new(w - 0.1, 0.22, 0.04)), &dark, Transform::from_xyz(0.0, -0.01, front - 0.015));
    // the power cell out of its back, in rings, a cap on its end
    add_to(commands, g, lathe(&[(0.0, back), (0.15, back), (0.15, back + 0.38), (0.12, back + 0.44), (0.0, back + 0.44)], 24), &dark, Transform::from_xyz(0.0, 0.05, 0.0));
    for k in 0..3 {
        add_to(commands, g, Mesh::from(Torus::new(0.14, 0.17)), &plate, Transform::from_xyz(0.0, 0.05, back + 0.08 + k as f32 * 0.1).with_rotation(along));
    }
    // Mk2 on: capacitor fins on the housing's back half
    if mk >= 2 {
        for k in 0..(mk as usize * 2 + 1) {
            add_to(commands, g, Mesh::from(Cuboid::new(0.02, 0.08, 0.3)), &plate, Transform::from_xyz(-w * 0.2 + k as f32 * w * 0.4 / (mk as f32 * 2.0), 0.36, mid + 0.18));
        }
    }
    // ---- the barrel (recoiling): two rails, slotted down their outer
    // faces, a shroud over their root, braces along them, flared ends
    let muzzle = RAIL_MUZZLE;
    let (gap, rw, rh) = (0.07f32, 0.065f32, 0.13f32);
    let (r0, r1) = (front + 0.02, -muzzle + 0.05);
    let (rmid, rlen) = ((r0 + r1) * 0.5, r0 - r1);
    for sx in [-1.0f32, 1.0] {
        let x = sx * (gap + rw * 0.5);
        add_to(commands, barrel, Mesh::from(Cuboid::new(rw, rh, rlen)), &rail_m, Transform::from_xyz(x, 0.0, rmid));
        // (its inner face, where the slug runs, dark)
        add_to(commands, barrel, Mesh::from(Cuboid::new(0.004, rh * 0.55, rlen - 0.02)), &dark, Transform::from_xyz(sx * (gap - 0.001), 0.0, rmid));
        let slots = 18;
        for k in 0..slots {
            let z = r0 - 0.7 - (rlen - 0.9) * k as f32 / (slots - 1) as f32;
            add_to(commands, barrel, Mesh::from(Cuboid::new(0.006, rh * 0.45, 0.05)), &dark, Transform::from_xyz(x + sx * rw * 0.5, 0.0, z));
        }
        // the flare at the muzzle
        add_to(commands, barrel, Mesh::from(Cuboid::new(rw + 0.03, rh + 0.04, 0.12)), &rail_m, Transform::from_xyz(x + sx * 0.01, 0.0, -muzzle + 0.11));
    }
    add_to(commands, barrel, Mesh::from(Cuboid::new(gap * 2.0 + rw * 2.0 + 0.06, 0.05, 0.75)), &armour, Transform::from_xyz(0.0, rh * 0.5 + 0.02, r0 - 0.38));
    add_to(commands, barrel, Mesh::from(Cuboid::new(gap * 2.0 + rw * 2.0 + 0.06, 0.05, 0.75)), &armour, Transform::from_xyz(0.0, -rh * 0.5 - 0.02, r0 - 0.38));
    for k in 0..mk {
        let z = r0 - 1.0 - (rlen - 1.3) * (k as f32 + 1.0) / (mk as f32 + 1.0);
        for y in [rh * 0.5 + 0.015, -rh * 0.5 - 0.015] {
            add_to(commands, barrel, Mesh::from(Cuboid::new(gap * 2.0 + rw * 2.0 + 0.03, 0.03, 0.08)), &plate, Transform::from_xyz(0.0, y, z));
        }
    }
    // Mk3: augmenter rails beside the barrel, on standoffs
    if mk >= 3 {
        for sx in [-1.0f32, 1.0] {
            let x = sx * (gap + rw + 0.07);
            let (z0, z1) = (r0 - 0.8, -muzzle + 0.5);
            add_to(commands, barrel, Mesh::from(Cuboid::new(0.03, 0.05, z0 - z1)), &steel, Transform::from_xyz(x, 0.0, (z0 + z1) * 0.5));
            for k in 0..3 {
                let z = z0 + (z1 - z0) * k as f32 / 2.0;
                add_to(commands, barrel, Mesh::from(Cuboid::new(0.06, 0.025, 0.03)), &dark, Transform::from_xyz(sx * (gap + rw + 0.035), 0.0, z));
            }
        }
    }
    // Vanguard's Lance: copper field coils round the rails
    if raw > 3 {
        for k in 0..5 {
            let z = r0 - 0.9 - k as f32 * 0.3;
            add_to(commands, barrel, Mesh::from(Torus::new(0.2, 0.26)), &copper, Transform::from_xyz(0.0, 0.0, z).with_rotation(along));
        }
    }
}

/// the rack's half sizes: out from the hull (X), across (Y), along it (Z)
const RACK: (f32, f32, f32) = (0.36, 0.32, 1.6);
/// its rockets: two layers out from the hull this far apart, two side by
/// side this far apart, two end to end at these places along it
const RACK_LAYER: f32 = 0.3;
const RACK_COL: f32 = 0.3;
const RACK_ENDS: [f32; 2] = [-0.78, 0.78];

/// how big a missile rack is on the hull, against its model
pub const RACK_SCALE: f32 = 0.7;

/// where a rack's tube `k` holds its rocket, on the hull (the rack's
/// frame, as `rack_slot_raw`, at its size there)
pub fn rack_slot(k: usize, tubes: usize) -> Vec3 {
    rack_slot_raw(k, tubes) * RACK_SCALE
}

/// a rack of `tubes`: how many side by side, how many end to end (four:
/// two by two, short; six: three abreast, short; eight: two by two at
/// either end)
fn rack_shape(tubes: usize) -> (usize, usize) {
    match tubes {
        0..=4 => (2, 1),
        5..=6 => (3, 1),
        _ => (2, 2),
    }
}

/// the rack's half sizes for `tubes` (as `RACK`)
fn rack_size(tubes: usize) -> (f32, f32, f32) {
    let (cols, ends) = rack_shape(tubes);
    (RACK.0, RACK.1 + (cols as f32 - 2.0) * RACK_COL * 0.5, if ends == 1 { 0.85 } else { RACK.2 })
}

/// where a rack's tube `k` holds its rocket, in the rack's frame (out +X,
/// across Y, along the hull Z): side by side in two layers out from the
/// hull (at either end, for a long rack), the inner layer first
fn rack_slot_raw(k: usize, tubes: usize) -> Vec3 {
    let (cols, ends) = rack_shape(tubes);
    let (col, layer, end) = ((k % cols) as f32, ((k / cols) % 2) as f32, (k / (cols * 2)).min(ends - 1));
    let z = if ends == 1 { 0.0 } else { RACK_ENDS[end] };
    Vec3::new((layer - 0.5) * RACK_LAYER, (col - (cols as f32 - 1.0) * 0.5) * RACK_COL, z)
}

/// A scanner under `parent`, looking ahead (-Z), in the manner of a radar
/// turret: each dish a flat face, light grey, rings round it and a cluster
/// of six emitters round a seventh in its middle, a dark rim; the main one
/// held in a yoke at trunnions, a housing behind it with vents, on a
/// turntable on a sloped pedestal (`down`: toward what it is mounted on),
/// a whip antenna up beside it. A Mk2 a smaller face overlapping the
/// main one's edge (`across` from it), set back; a Mk3 a third, a little
/// bigger than the second, below that. Each smaller one on struts from
/// the housing.
pub fn build_scanner(commands: &mut Commands, parent: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, mk: u8, across: Vec3, down: Vec3) {
    let mk = mk.clamp(1, 3);
    let face_m = mat(materials, [0.78, 0.79, 0.8], 0.3, 0.45);
    let grey = mat(materials, [0.45, 0.46, 0.48], 0.6, 0.45);
    let dark = mat(materials, [0.16, 0.17, 0.18], 0.6, 0.45);
    let steel = mat(materials, [0.6, 0.61, 0.63], 0.9, 0.3);
    let mut add = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(parent).add_child(e);
    };
    let face = Quat::from_rotation_x(-FRAC_PI_2);
    let across = across.normalize_or(Vec3::X);
    let down = down.normalize_or(Vec3::NEG_Y);
    let mut dishes = vec![(Vec3::ZERO, 0.5f32)];
    if mk >= 2 {
        dishes.push((across * 0.6 - down * 0.03 + Vec3::Z * 0.22, 0.28));
    }
    if mk >= 3 {
        dishes.push((across * 0.45 + down * 0.45 + Vec3::Z * 0.4, 0.32));
    }
    // the main one's mount: a housing behind, the yoke's cheeks at its
    // sides, a turntable and the pedestal toward the mount, a whip
    // (the mount's frame: X across, Y away from what it is on)
    let frame = Quat::from_mat3(&Mat3::from_cols(across, -down, across.cross(-down).normalize_or(Vec3::Z)));
    let hz = 0.32;
    add(commands, Mesh::from(Cuboid::new(0.5, 0.5, 0.3)), &grey, Transform::from_xyz(0.0, 0.0, hz).with_rotation(frame));
    for k in 0..4 {
        add(commands, Mesh::from(Cuboid::new(0.4, 0.02, 0.02)), &dark, Transform::from_translation(Vec3::Z * (hz + 0.152) - down * (0.15 - k as f32 * 0.08)).with_rotation(frame));
    }
    for s in [-1.0f32, 1.0] {
        let at = across * s * 0.58 + Vec3::Z * 0.15;
        add(commands, Mesh::from(Cuboid::new(0.12, 0.3, 0.5)), &grey, Transform::from_translation(at + down * 0.12).with_rotation(frame));
        add(commands, Mesh::from(Cylinder::new(0.1, 0.08)), &dark, Transform::from_translation(across * s * 0.52).with_rotation(Quat::from_rotation_arc(Vec3::Y, across)));
    }
    let turn = down * 0.6 + Vec3::Z * 0.15;
    add(commands, Mesh::from(Cuboid::new(1.25, 0.1, 0.45)), &grey, Transform::from_translation(down * 0.32 + Vec3::Z * 0.15).with_rotation(frame));
    add(commands, Mesh::from(Cylinder::new(0.3, 0.14)), &dark, Transform::from_translation(turn).with_rotation(Quat::from_rotation_arc(Vec3::Y, -down)));
    add(commands, Mesh::from(Torus::new(0.3, 0.34)), &steel, Transform::from_translation(turn + down * 0.05).with_rotation(Quat::from_rotation_arc(Vec3::Y, -down)));
    add(commands, crate::ship_model::lathe(&[(0.0, 0.0), (0.42, 0.0), (0.42, 0.06), (0.32, 0.22), (0.0, 0.22)], 4), &grey, Transform::from_translation(turn + down * 0.3).with_rotation(Quat::from_rotation_arc(Vec3::Z, -down)));
    let (m, t) = beam(across * 0.7 + Vec3::Z * 0.3, across * 0.75 - down * 1.1 + Vec3::Z * 0.3, 0.012);
    add(commands, m, &steel, t);
    // the struts out to the smaller ones
    for d in &dishes[1..] {
        let (m, t) = beam(Vec3::Z * hz, d.0 + Vec3::Z * 0.06, 0.03);
        add(commands, m, &dark, t);
    }
    // the faces
    for (at, r) in dishes {
        add(commands, Mesh::from(Cylinder::new(r, 0.08)), &face_m, Transform::from_translation(at).with_rotation(face));
        add(commands, Mesh::from(Torus::new(r * 0.96, r * 1.04)), &dark, Transform::from_translation(at).with_rotation(face));
        for k in [0.78f32, 0.55] {
            add(commands, Mesh::from(Torus::new(r * k - 0.006, r * k + 0.006)), &grey, Transform::from_translation(at - Vec3::Z * 0.041).with_rotation(face));
        }
        // the emitters: six round a seventh, hexagonal
        let e = r * 0.09;
        for k in 0..7 {
            let off = if k == 6 { Vec3::ZERO } else {
                let a = k as f32 / 6.0 * TAU;
                Vec3::new(a.cos(), a.sin(), 0.0) * e * 2.05
            };
            add(commands, Cylinder::new(e, 0.03).mesh().resolution(6).build(), &dark, Transform::from_translation(at + off - Vec3::Z * 0.05).with_rotation(face));
        }
    }
}

/// A missile bay's rack under `parent`: an open launch rack against the
/// hull (its back at -X): a mounting beam along the hull, frames across
/// at its ends and middle like the rungs of a ladder, rails along its
/// corners, and its rockets hung each on a launch rail of its own, two
/// side by side, two layers out, two end to end, noses forward; those
/// loaded (`loaded`: their marks + 1, 0 for an empty rail).
pub fn build_rack(commands: &mut Commands, parent: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, loaded: [u8; crate::weapons::SLOTS], model: u8) {
    let tubes = crate::modules::bay_tubes(model);
    let band = mark_material(materials, Kind::MissileBay, model.max(1));
    let mk = crate::modules::bay_mark(model).max(1);
    let dark = mat(materials, [0.16, 0.17, 0.18], 0.6, 0.45);
    let steel = mat(materials, [0.6, 0.61, 0.63], 0.9, 0.3);
    let plate = mat(materials, if mk == 4 { [0.8, 0.82, 0.84] } else { [0.3, 0.31, 0.32] }, 0.5, 0.5);
    let mut add = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(parent).add_child(e);
    };
    let (hx, hy, hz) = rack_size(tubes);
    let short = rack_shape(tubes).1 == 1;
    // the mounting beam against the hull
    add(commands, Mesh::from(Cuboid::new(0.08, 0.16, hz * 2.0)), &dark, Transform::from_xyz(-hx, 0.0, 0.0));
    // the frames across: at either end and the middle, open rectangles
    // (a short rack's middle frame would cut through its rockets)
    for z in [-hz, 0.0, hz] {
        if short && z == 0.0 {
            continue;
        }
        for y in [-hy, hy] {
            add(commands, Mesh::from(Cuboid::new(hx * 2.0, 0.04, 0.05)), &dark, Transform::from_xyz(0.0, y, z));
        }
        add(commands, Mesh::from(Cuboid::new(0.04, hy * 2.0, 0.05)), &dark, Transform::from_xyz(-hx, 0.0, z));
        add(commands, Mesh::from(Cuboid::new(0.04, hy * 2.0 + 0.04, 0.05)), &dark, Transform::from_xyz(hx, 0.0, z));
        // (a warning band on the end frames)
        if z != 0.0 {
            add(commands, Mesh::from(Cuboid::new(0.045, hy * 2.0 + 0.05, 0.03)), &band, Transform::from_xyz(hx, 0.0, z));
        }
    }
    // rails along its four corners
    for x in [-hx, hx] {
        for y in [-hy, hy] {
            add(commands, Mesh::from(Cuboid::new(0.035, 0.035, hz * 2.0)), &steel, Transform::from_xyz(x, y, 0.0));
        }
    }
    // covers, by model: a Mk2's over its top, a Mk3's top and bottom;
    // Aegis's Warden in white plating with nose fairings at its ends,
    // Vanguard's Hammer armoured, its skirts ribbed
    if mk >= 2 {
        add(commands, Mesh::from(Cuboid::new(hx * 2.0, 0.03, hz * 2.0)), &plate, Transform::from_xyz(0.0, hy + 0.04, 0.0));
    }
    if mk >= 3 {
        add(commands, Mesh::from(Cuboid::new(hx * 2.0, 0.03, hz * 2.0)), &plate, Transform::from_xyz(0.0, -hy - 0.04, 0.0));
    }
    if mk == 4 {
        for z in [-hz - 0.05, hz + 0.05] {
            let dir = if z < 0.0 { Vec3::NEG_Z } else { Vec3::Z };
            add(commands, lathe(&[(hy * 0.9, 0.0), (hy * 0.55, 0.3), (0.0, 0.45)], 20), &plate, Transform::from_xyz(-hx * 0.3, 0.0, z).with_rotation(Quat::from_rotation_arc(Vec3::Z, dir)).with_scale(Vec3::new(0.8, 1.0, 1.0)));
        }
    }
    if mk == 5 {
        for y in [-hy - 0.09, hy + 0.09] {
            add(commands, Mesh::from(Cuboid::new(hx * 2.0 + 0.1, 0.08, hz * 2.0 + 0.1)), &plate, Transform::from_xyz(0.0, y, 0.0));
            for k in 0..7 {
                let z = -hz + (k as f32 + 0.5) / 7.0 * hz * 2.0;
                add(commands, Mesh::from(Cuboid::new(hx * 2.0 + 0.12, 0.03, 0.06)), &band, Transform::from_xyz(0.0, y + y.signum() * 0.05, z));
            }
        }
    }
    // a launch rail for each rocket, struts from the frames
    for k in 0..tubes {
        let at = rack_slot_raw(k, tubes);
        let rail = at + Vec3::new(-0.09, 0.0, 0.0);
        add(commands, Mesh::from(Cuboid::new(0.03, 0.04, 1.3)), &steel, Transform::from_translation(rail));
        for dz in [-0.5f32, 0.5] {
            let foot = Vec3::new(-hx, rail.y, rail.z + dz);
            let d = rail + Vec3::Z * dz - foot;
            if d.length() > 0.02 {
                add(commands, Mesh::from(Cuboid::new(d.length(), 0.025, 0.025)), &dark, Transform::from_translation(foot + d * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::X, d.normalize())));
            }
        }
    }
    // the rockets, hung on their rails
    for (k, &m) in loaded.iter().enumerate().take(tubes) {
        if m == 0 {
            continue;
        }
        let e = commands.spawn((Transform::from_translation(rack_slot_raw(k, tubes)).with_scale(Vec3::splat(0.62)), Visibility::Inherited)).id();
        commands.entity(parent).add_child(e);
        crate::missile::build_missile(commands, e, meshes, materials, (m - 1) as usize, false);
    }
}

/// A point defence turret's head, turning to aim (its barrels along its
/// -Z): `.0` is which of the ship's turrets.
#[derive(Component)]
pub struct TurretHead(pub usize);
/// its barrel cluster, spinning while it fires
#[derive(Component)]
pub struct TurretSpin;

/// Build a gatling turret's head under `head`: a rounded housing, and a
/// cluster of six barrels along -Z that spins.
pub fn build_turret(commands: &mut Commands, head: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, mk: u8) {
    let mk = mk.max(1);
    let trim = mark_material(materials, Kind::Pds, mk);
    let grey = mat(materials, [0.34, 0.36, 0.35], 0.35, 0.6);
    let dark = mat(materials, [0.1, 0.1, 0.11], 0.6, 0.4);
    let steel = mat(materials, [0.5, 0.51, 0.53], 0.85, 0.35);
    let glass = mat(materials, [0.02, 0.03, 0.05], 0.9, 0.05);
    let mut add = |commands: &mut Commands, parent: Entity, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(parent).add_child(e);
    };
    let along = Quat::from_rotation_x(FRAC_PI_2);
    // the ball, turning every way, a seam round it, its sensor's window
    add(commands, head, Sphere::new(0.36).mesh().uv(28, 14), &grey, Transform::default());
    // (the seam its mark's colour)
    add(commands, head, Mesh::from(Torus::new(0.355, 0.37)), &trim, Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    if mk > 3 {
        // Aegis's Bulwark: armoured cheeks either side of the ball
        for side in [-1.0f32, 1.0] {
            add(commands, head, Mesh::from(Cuboid::new(0.06, 0.42, 0.5)), &grey, Transform::from_xyz(side * 0.36, 0.0, -0.05));
            add(commands, head, Mesh::from(Cuboid::new(0.065, 0.06, 0.4)), &trim, Transform::from_xyz(side * 0.37, 0.12, -0.05));
        }
    }
    add(commands, head, Sphere::new(0.07).mesh().uv(12, 8), &glass, Transform::from_xyz(0.2, 0.18, -0.24));
    // the barrels' shroud out of its front, the barrels turning in it
    add(commands, head, Mesh::from(Cylinder::new(0.16, 0.16)), &dark, Transform::from_xyz(0.0, 0.0, -0.36).with_rotation(along));
    let spin = commands.spawn((Transform::from_xyz(0.0, 0.0, -0.42), Visibility::Inherited, TurretSpin)).id();
    commands.entity(head).add_child(spin);
    // its barrels: four for a Mk1, six for a Mk2, eight for a Mk3, the
    // cluster wider with more
    // (the Bulwark: ten, longer)
    let n = 2 + 2 * mk.clamp(1, 4) as usize;
    let len = if mk > 3 { 1.12 } else { 1.0 };
    let ring = 0.028 * 1.25 / (std::f32::consts::PI / n as f32).sin();
    for k in 0..n {
        let a = k as f32 / n as f32 * TAU;
        let at = Vec3::new(a.cos(), a.sin(), 0.0) * ring;
        add(commands, spin, Mesh::from(Cylinder::new(0.028, len)), &steel, Transform::from_translation(at - Vec3::Z * len * 0.5).with_rotation(along));
    }
    for z in [-0.15f32, -0.9] {
        add(commands, spin, Mesh::from(Cylinder::new(ring + 0.045, 0.05)), &dark, Transform::from_xyz(0.0, 0.0, z).with_rotation(along));
    }
}

/// External slot `k` on ship spec `f`: a port on its body, in rows of
/// three from the front, a row to each body section (`slot_angle`);
/// where it sits on the hull, and which way is out.
pub fn hardpoint(f: &ShipSpec, k: usize) -> (Vec3, Vec3) {
    let (row, side) = (k / 3, k % 3);
    let (a, b, rad) = f.body_seg(row.min(f.body_rows() - 1));
    let a_ = slot_angle(k);
    let out = Vec3::new(a_.cos(), a_.sin(), 0.0);
    // spread along the section: the row's ports one ahead of another
    // (front, middle, back; the other way round on the next row), each
    // clear of the section's ends by half a rack
    let t = [0.0, 0.5, 1.0][if row % 2 == 0 { side } else { 2 - side }];
    let room = (b - a - 3.5).max(0.0);
    (out * rad + Vec3::Z * (a + 1.75 + room * t), out)
}

/// which way external slot `k` faces, round the hull (rad, from
/// starboard): the first row's starboard, port and keel; the next's turned
/// 45 degrees up (high starboard, high port, the back), so a gun behind
/// another sits clear of it; and so on, alternately
pub fn slot_angle(k: usize) -> f32 {
    use std::f32::consts::PI;
    let (row, side) = (k / 3, k % 3);
    if row % 2 == 0 { [0.0, PI, -FRAC_PI_2][side] } else { [PI * 0.25, PI * 0.75, FRAC_PI_2][side] }
}

/// A point defence turret in external slot `slot` on ship design `f`:
/// the pivot of its head, and which way is out.
pub fn turret_mount(f: &ShipSpec, slot: usize) -> (Vec3, Vec3) {
    let (at, out) = hardpoint(f, slot);
    (at + out * TURRET_RISE * PDS_SCALE, out)
}

/// how much bigger a point defence turret is on a ship than it is built
/// (to sit beside a drone in its cradle at about its size)
pub const PDS_SCALE: f32 = 1.05;

/// how far out from a point defence turret's pivot its barrels end, m
pub const TURRET_MUZZLE: f32 = 1.42;

/// how high a point defence turret's mount holds its ball's middle over
/// the hull, m
pub const TURRET_RISE: f32 = 0.8;

/// A point defence turret's mount under `parent` (its foot on the hull at
/// the origin, out along +Y, the ball's middle at `TURRET_RISE`): a
/// square base plate bolted down, a squat eight-sided housing tapering up
/// from it, braced by four ribs, an access panel in one face, and on top
/// the bearing ring the ball turns in.
pub fn build_turret_mount(commands: &mut Commands, parent: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) {
    let grey = mat(materials, [0.34, 0.36, 0.35], 0.35, 0.6);
    let dark = mat(materials, [0.1, 0.1, 0.11], 0.6, 0.4);
    let steel = mat(materials, [0.5, 0.51, 0.53], 0.85, 0.35);
    let mut add = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(parent).add_child(e);
    };
    let top = TURRET_RISE - 0.34;
    let (r_top, r_foot) = (0.27f32, 0.42f32);
    // the base plate and its bolts
    add(commands, Mesh::from(Cuboid::new(0.95, 0.05, 0.95)), &dark, Transform::from_xyz(0.0, 0.025, 0.0));
    for (x, z) in [(-0.4f32, -0.4f32), (0.4, -0.4), (-0.4, 0.4), (0.4, 0.4)] {
        add(commands, Mesh::from(Cylinder::new(0.025, 0.03)), &steel, Transform::from_xyz(x, 0.06, z));
    }
    // the housing: eight flat sides tapering up (profile top to foot,
    // turned so its axis is +Y)
    let housing = lathe_flat(&[(0.0, -top), (r_top, -top), (r_foot, -0.05)], 8);
    add(commands, housing, &grey, Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2) * Quat::from_rotation_z(TAU / 16.0)));
    // the ribs bracing it, on four of its faces
    let slope = ((r_foot - r_top) / (top - 0.05)).atan();
    for k in 0..4 {
        let a = k as f32 * FRAC_PI_2;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let r = (r_top + r_foot) * 0.5 * (TAU / 16.0).cos() + 0.02;
        let at = out * r + Vec3::Y * (top + 0.05) * 0.5;
        let face = Quat::from_rotation_y(-a) * Quat::from_rotation_z(slope);
        add(commands, Mesh::from(Cuboid::new(0.04, top - 0.08, 0.08)), &dark, Transform::from_translation(at).with_rotation(face));
    }
    // an access panel between two of them
    let a = std::f32::consts::FRAC_PI_4;
    let out = Vec3::new(a.cos(), 0.0, a.sin());
    let r = (r_top + r_foot) * 0.5 * (TAU / 16.0).cos() + 0.01;
    add(commands, Mesh::from(Cuboid::new(0.01, 0.18, 0.16)), &dark, Transform::from_translation(out * r + Vec3::Y * (top * 0.5)).with_rotation(Quat::from_rotation_y(-a) * Quat::from_rotation_z(slope)));
    // the bearing ring on top, the ball sitting in it
    add(commands, Mesh::from(Cylinder::new(0.3, 0.06)), &dark, Transform::from_xyz(0.0, top + 0.03, 0.0));
    add(commands, Mesh::from(Torus::new(0.26, 0.31)), &steel, Transform::from_xyz(0.0, top + 0.06, 0.0));
}

/// One loose cargo container (colour `colour` of the containers'),
/// centred on `root`'s origin, long along Z: for wreckage.
pub fn build_container(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, colour: usize) {
    let c = CONTAINER_COLOURS[colour % CONTAINER_COLOURS.len()];
    let tinted = |materials: &mut Assets<StandardMaterial>, tex: Option<Handle<Image>>, shade: f32| {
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
    let side = tinted(materials, Some(images.add(crate::textures::container_side())), 1.0);
    let doors = tinted(materials, Some(images.add(crate::textures::container_doors())), 1.0);
    let front = tinted(materials, None, 0.85);
    let steel = tinted(materials, None, 0.55);
    let end = Rectangle::new(CONTAINER_W - 0.02, CONTAINER_W - 0.02);
    for (mesh, m, tr) in [
        (meshes.add(container_sides()), side, Transform::default()),
        (meshes.add(end), doors, Transform::from_translation(Vec3::Z * (CONTAINER_L * 0.5 + 0.005))),
        (meshes.add(end), front, Transform::from_translation(-Vec3::Z * (CONTAINER_L * 0.5 + 0.005)).with_rotation(Quat::from_rotation_y(std::f32::consts::PI))),
        (meshes.add(container_hardware()), steel, Transform::default()),
    ] {
        let e = commands.spawn((Mesh3d(mesh), MeshMaterial3d(m), tr, NotShadowCaster)).id();
        commands.entity(root).add_child(e);
    }
}

/// The external slots round the capsule, as angles from the drone's:
/// its own, then the far side, then the four between.

/// How a rack in a port facing `out` (across the ship) is turned: round
/// the ship's long axis only, so its rockets always point forward,
/// whichever side it is on.
pub fn rack_turn(out: Vec3) -> Quat {
    Quat::from_rotation_z(out.y.atan2(out.x))
}

/// A missile bay's pod in external slot `slot` on ship design `f`: its
/// middle, and the way its tubes face (out from the hull).
pub fn bay_pod(f: &ShipSpec, slot: usize) -> (Vec3, Vec3) {
    let (at, out) = hardpoint(f, slot);
    // (the rack's back against the hull)
    (at + out * (RACK.0 * RACK_SCALE + 0.02), out)
}
