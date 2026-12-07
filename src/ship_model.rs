//! Ship models, built in code for their class (ships.rs) from the design
//! numbers: the player's, and the NPC ships'. In metres; the nose points
//! along -Z, like a ship's forward direction. The player's model is rebuilt
//! when its class or load changes.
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

/// The player's ship model's root; at the origin (the floating origin is
/// the ship).
#[derive(Component)]
pub struct ShipModel;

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
    owner: Entity,
    size: f32,
}

/// A glow sprite behind the main engine, `size` metres across.
#[derive(Component)]
pub struct Glow {
    owner: Entity,
    size: f32,
}

/// An attitude nozzle: where it is and which way its exhaust goes, in the
/// ship's frame.
#[derive(Component)]
pub struct RcsPuff {
    owner: Entity,
    pos: Vec3,
    exhaust: Vec3,
    size: f32,
}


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
pub(crate) fn flame(shells: bool) -> Mesh {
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


/// The model's root; its parts are built by `rebuild` for the ship's class.
pub fn spawn(mut commands: Commands) {
    // on a layer of its own: the outside view and the target view show it,
    // the cockpit view (whose camera is inside it) doesn't
    commands.spawn((
        Transform::default(),
        Visibility::Inherited,
        ShipModel,
        Drives::default(),
        bevy::app::Propagate(bevy::camera::visibility::RenderLayers::layer(crate::camera::OWN_SHIP_LAYER)),
    ));
}

/// The marks of the engines and thrusters a model is built with: they
/// show (modules.rs).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Marks {
    pub engines: u8,
    pub thrusters: u8,
    /// mining drones, missile bays and point defence turrets round the
    /// capsule, in its external slots in that order
    pub bays: u8,
    pub drones: u8,
    /// point defence turrets, in the external slots after the bays
    pub pds: u8,
    /// the rockets in the bays' racks: their marks + 1 (0: empty)
    pub loaded: [[u8; 6]; 6],
    /// a railgun's mark (0: none), in the slot after the turrets
    pub railgun: u8,
    /// each point defence turret's mark (its barrels: more for better)
    pub pds_mk: [u8; 6],
}

impl Marks {
    /// the standard fit, Mk1s
    pub const STANDARD: Marks = Marks { engines: 1, thrusters: 1, bays: 0, drones: 0, pds: 0, loaded: [[0; 6]; 6], railgun: 0, pds_mk: [1; 6] };

    /// the player's ship as it is: its modules, and the rockets in its racks
    pub fn of_ship(ship: &Ship) -> Marks {
        let mut m = Marks::of(&ship.fit);
        for (b, bay) in ship.bays.iter().enumerate() {
            for (k, t) in bay.iter().enumerate() {
                m.loaded[b][k] = t.map_or(0, |x| x + 1);
            }
        }
        m
    }

    pub fn of(fit: &crate::modules::Fit) -> Marks {
        use crate::modules::Kind;
        let mut pds_mk = [1u8; 6];
        for (k, &m) in fit.turrets().iter().enumerate().take(6) {
            pds_mk[k] = m.clamp(1, 3);
        }
        Marks { engines: fit.mk(Kind::Engines).max(1), thrusters: fit.mk(Kind::Thrusters).max(1), bays: fit.mk(Kind::MissileBay), drones: fit.mk(Kind::Drone), pds: fit.mk(Kind::Pds), loaded: [[0; 6]; 6], railgun: fit.mk(Kind::Railgun), pds_mk }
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
        Design::Freighter(f) => build_freighter(commands, root, meshes, materials, images, f, shown, marks),
    }
}

/// Build the model again when the ship's class changes.
#[allow(clippy::too_many_arguments)]
pub fn rebuild(
    mut commands: Commands,
    ship: Res<Ship>,
    mut built: Local<Option<(usize, usize, Marks)>>,
    root: Single<Entity, With<ShipModel>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut view: ResMut<crate::camera::View>,
) {
    // the containers aboard follow the load
    let shown = CLASSES[ship.class].containers_loaded(ship.cargo_used());
    let marks = Marks::of_ship(&ship);
    if *built == Some((ship.class, shown, marks)) {
        return;
    }
    let new_class = built.map(|b| b.0) != Some(ship.class);
    *built = Some((ship.class, shown, marks));
    let root = *root;
    commands.entity(root).despawn_related::<Children>();
    let class = &CLASSES[ship.class];
    build_ship(&mut commands, root, &mut meshes, &mut materials, &mut images, ship.class, shown, marks);
    // the outside view backs off to fit a new ship
    if new_class {
        view.fit(class.length);
    }
}

pub(crate) fn flame_material(materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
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
    quads: &QuadLook,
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
    for dir in [Vec3::Z, -Vec3::Z, tangent, -tangent] {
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
                    RcsPuff { owner: root, pos: tip, exhaust: dir, size: 0.09 * k },
                ))
                .id();
            commands.entity(root).add_child(e);
        }
    }
}

/// How a model's thruster quads look, by the thrusters' mark.
struct QuadLook {
    mk: u8,
    /// the mark's stripe (Mk2 on)
    stripe: Option<Handle<StandardMaterial>>,
    tank: Handle<StandardMaterial>,
}

/// A glowing band of mark `mk`'s colour.
fn mark_material(materials: &mut Assets<StandardMaterial>, mk: u8) -> Handle<StandardMaterial> {
    let c = crate::module_model::mark_colour(mk);
    materials.add(StandardMaterial {
        base_color: Color::srgb(c[0], c[1], c[2]),
        emissive: LinearRgba::rgb(c[0] * 1.2, c[1] * 1.2, c[2] * 1.2),
        ..default()
    })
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

/// container colours, as in the stations' racks
pub(crate) const CONTAINER_COLOURS: [[f32; 3]; 7] = [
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
    marks: Marks,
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
        stripe: (marks.thrusters >= 2).then(|| mark_material(materials, marks.thrusters)),
        tank: mat(materials, [0.86, 0.86, 0.84], 0.3, 0.4),
    };
    let flame_mat = flame_material(materials);
    let flame_mesh = meshes.add(flame(true));

    // ---- the crew capsule, in the class's style
    let z0 = lay.nose;
    let ze = lay.capsule_end;
    // the straight section the mining drone rides on (capsules.rs: the
    // cones and the Soyuz descent module end this much earlier, and the
    // shield's cylinder runs on to make it)
    let bay = f.capsule.bay_extra(r);
    let bands = |commands: &mut Commands, meshes: &mut Assets<Mesh>, from: f32, to: f32| {
        for z in [from + 0.06, to - 0.18] {
            part(commands, lathe(&[(r + 0.012, z), (r + 0.012, z + 0.12)], 48), &dark, Transform::default(), meshes);
        }
    };
    // the heat shield behind, the same for all
    #[allow(unused)]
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
            add_quad(commands, root, meshes, &dark, &dark, &flame_mat, &flame_mesh, out * (rad + 0.12 * k) + Vec3::Z * z, out, k, &quads);
        }
    };
    match f.capsule {
        CapsuleKind::Blunt => {
            let (top_r, top_z) = (r * 0.58, z0 + 0.35);
            let zc = ze - 0.12 - bay;
            part(commands, lathe(&[(0.0, z0), (r * 0.4, z0 + 0.03), (r * 0.52, z0 + 0.2), (top_r - 0.02, top_z - 0.02)], 48), &paint, Transform::default(), meshes);
            part(commands, lathe(&[(top_r - 0.02, top_z - 0.02), (top_r + 0.02, top_z + 0.03)], 48), &dark, Transform::default(), meshes);
            part(commands, lathe(&[(top_r, top_z), (r, zc)], 48), &paint, Transform::default(), meshes);
            shield(commands, meshes, zc);
            bands(commands, meshes, zc, ze - 0.12);
            for a in [FRAC_PI_2 - 0.5, FRAC_PI_2 + 0.5, -FRAC_PI_2 - 0.5, -FRAC_PI_2 + 0.5] {
                window(commands, meshes, on_cone(a, 0.35, top_r, top_z, r, zc), 0.42, 0.5);
            }
            pods(commands, meshes, top_r, top_z, r, zc, 0.55, 0.0);
        }
        CapsuleKind::Tall => {
            // a docking tunnel, then a steep cone
            let (tun_r, tun_z) = (r * 0.3, z0 + 0.5);
            part(commands, lathe(&[(0.0, z0), (tun_r, z0), (tun_r, tun_z)], 32), &metal, Transform::default(), meshes);
            part(commands, lathe(&[(tun_r, tun_z), (r * 0.38, tun_z), (r * 0.38, tun_z + 0.1)], 32), &dark, Transform::default(), meshes);
            let (c0, cz) = (r * 0.38, tun_z + 0.1);
            let zc = ze - 0.1 - bay;
            part(commands, lathe(&[(c0, cz), (r, zc)], 48), &paint, Transform::default(), meshes);
            // a painted band round the cone
            let band_z = cz + (zc - cz) * 0.75;
            let band_r = c0 + (r - c0) * 0.75 + 0.015;
            part(commands, lathe(&[(band_r, band_z), (band_r + 0.04, band_z + 0.25)], 48), &accent, Transform::default(), meshes);
            shield(commands, meshes, zc);
            bands(commands, meshes, zc, ze - 0.1);
            for a in [FRAC_PI_2 - 0.35, FRAC_PI_2 + 0.35] {
                window(commands, meshes, on_cone(a, 0.3, c0, cz, r, zc), 0.32, 0.55);
            }
            pods(commands, meshes, c0, cz, r, zc, 0.5, std::f32::consts::FRAC_PI_4);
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
            let zc = ze - 0.12 - bay;
            part(commands, lathe_flat(&[(0.0, z0), (top_r, z0), (top_r, top_z)], 8), &dark, Transform::default(), meshes);
            part(commands, lathe_flat(&[(top_r, top_z), (r, zc), (r, ze)], 8), &paint, Transform::default(), meshes);
            part(commands, lathe_flat(&[(r, ze), (r * 0.9, ze + 0.1), (0.0, ze + 0.16)], 8), &paint, Transform::default(), meshes);
            // windows on the two upper panels, flat on them
            let apothem = (std::f32::consts::PI / 8.0).cos();
            for a in [FRAC_PI_2 - std::f32::consts::FRAC_PI_8, FRAC_PI_2 + std::f32::consts::FRAC_PI_8] {
                window(commands, meshes, on_cone(a, 0.4, top_r * apothem, top_z, r * apothem, zc), 0.5, 0.55);
            }
            pods(commands, meshes, top_r * apothem, top_z, r * apothem, zc, 0.6, 0.0);
            // dark bands round the drone's section, flat on the panels
            for z in [zc + 0.06, ze - 0.3] {
                part(commands, lathe_flat(&[(r + 0.012, z), (r + 0.012, z + 0.12)], 8), &dark, Transform::default(), meshes);
            }
        }
        CapsuleKind::Soyuz => {
            // the orbital module: a slightly long ball at the nose
            let (om_r, om_len) = (r * 0.62, r * 1.25);
            let om: Vec<(f32, f32)> = (0..=14)
                .map(|i| {
                    let a = i as f32 / 14.0 * std::f32::consts::PI;
                    (om_r * a.sin(), z0 + om_len * 0.5 * (1.0 - a.cos()))
                })
                .collect();
            part(commands, lathe(&om, 40), &paint, Transform::default(), meshes);
            // a band of dark insulation round its middle, two portholes
            let mid = z0 + om_len * 0.5;
            part(commands, lathe(&[(om_r + 0.02, mid - 0.18 * k), (om_r + 0.02, mid + 0.18 * k)], 40), &accent, Transform::default(), meshes);
            for a in [FRAC_PI_2 - 0.6, FRAC_PI_2 + 0.6] {
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                let tr = Transform::from_translation(out * (om_r + 0.03) + Vec3::Z * (mid - 0.45 * k)).with_rotation(Quat::from_rotation_arc(Vec3::Y, out));
                window(commands, meshes, tr, 0.3, 0.3);
            }
            // the hatch between the modules
            let neck = z0 + om_len;
            part(commands, lathe(&[(r * 0.32, neck - 0.05), (r * 0.32, neck + 0.2)], 24), &dark, Transform::default(), meshes);
            // the descent module: a bell (headlamp) widening to the shield
            let (d0, d1) = (neck + 0.2, ze - 0.1 - bay);
            let bell: Vec<(f32, f32)> = (0..=12)
                .map(|i| {
                    let t = i as f32 / 12.0;
                    (r * (0.5 + 0.5 * t.powf(0.6)), d0 + (d1 - d0) * t)
                })
                .collect();
            part(commands, lathe(&bell, 48), &paint, Transform::default(), meshes);
            shield(commands, meshes, d1);
            bands(commands, meshes, d1, ze - 0.1);
            for a in [FRAC_PI_2 - 0.4, FRAC_PI_2 + 0.4] {
                window(commands, meshes, on_cone(a, 0.45, r * 0.6, d0 + (d1 - d0) * 0.2, r * 0.9, d0 + (d1 - d0) * 0.7), 0.26, 0.3);
            }
            pods(commands, meshes, r * 0.75, d0 + (d1 - d0) * 0.4, r * 0.95, d1, 0.5, std::f32::consts::FRAC_PI_4);
        }
        CapsuleKind::Sphere => {
            // a big ball, a row of round windows across its front, a band
            // round its middle
            let c = z0 + r;
            let ball: Vec<(f32, f32)> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::PI;
                    (r * a.sin(), c - r * a.cos())
                })
                .collect();
            part(commands, lathe(&ball, 64), &paint, Transform::default(), meshes);
            part(commands, lathe(&[(r + 0.02, c - 0.12 * k), (r + 0.02, c + 0.12 * k)], 64), &accent, Transform::default(), meshes);
            // the windows: a row across the front, a little below the
            // middle, each set into the ball facing out
            for i in 0..5 {
                let x = (i as f32 - 2.0) * 0.17;
                let dir = Vec3::new(x, -0.28, -1.0).normalize();
                let tr = Transform::from_translation(Vec3::Z * c + dir * (r + 0.01)).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir));
                let m = Cylinder::new(0.22 * k, 0.04);
                part(commands, Mesh::from(m), &glass, tr, meshes);
            }
            // a ring of thruster pods round the middle
            for i in 0..4 {
                let a = i as f32 * FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                add_quad(commands, root, meshes, &dark, &dark, &flame_mat, &flame_mesh, out * (r + 0.05) + Vec3::Z * c, out, k, &quads);
            }
            // the neck to the spine
            part(commands, lathe(&[(r * 0.42, c + r * 0.85), (r * 0.42, ze + 0.16)], 32), &metal, Transform::default(), meshes);
        }
    }
    // the docking probe at the nose
    let (m, t) = beam(Vec3::new(0.0, 0.0, z0 - 0.5), Vec3::new(0.0, 0.0, z0 + 0.1), 0.16 * k);
    part(commands, m, &metal, t, meshes);

    // ---- the trunk (no solar cells: the ships run on fusion), fins at the
    // back
    let tr = r * f.capsule.trunk_share();
    let (t0, t1) = (ze + 0.16, lay.trunk_end);
    part(commands, lathe(&[(tr, t0), (tr, t1), (tr * 0.5, t1 + 0.05), (0.0, t1 + 0.05)], 48), &paint, Transform::default(), meshes);
    for z in [t0 + 0.1, t1 - 0.2] {
        part(commands, lathe(&[(tr + 0.02, z), (tr + 0.02, z + 0.12)], 48), &dark, Transform::default(), meshes);
    }
    for i in 0..if f.capsule.shielded() { 4 } else { 0 } {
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
    if f.layers > 0 && f.vertebrae {
        // a tube with rings along it, like a backbone
        part(commands, lathe(&[(0.42, s0), (0.42, lay.prop_end - 0.3)], 24), &paint, Transform::default(), meshes);
        let mut z = s0 + 0.4;
        while z < lay.prop_end - 0.6 {
            part(commands, lathe(&[(0.42, z), (0.85, z + 0.1), (0.85, z + 0.35), (0.42, z + 0.45)], 24), &paint, Transform::default(), meshes);
            z += 1.3;
        }
    }
    if f.layers > 0 && !f.vertebrae {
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
    }
    if f.layers > 0 {
        // the containers, layer by layer, packed round the spine
        let slots = f.slot_offsets();
        let sides_mesh = meshes.add(container_sides());
        let doors_mesh = meshes.add(Rectangle::new(CONTAINER_W - 0.02, CONTAINER_W - 0.02));
        let front_mesh = meshes.add(Rectangle::new(CONTAINER_W - 0.02, CONTAINER_W - 0.02));
        let steel_mesh = meshes.add(container_hardware());
        // as many containers as the load needs, in the order racks fill
        let loaded: std::collections::HashSet<(usize, usize)> = f.fill_order().into_iter().take(shown).collect();
        let layer_z = |l: usize| s0 + 0.5 + l as f32 * LAYER + LAYER * 0.5;
        for l in 0..f.layers {
            let zc = layer_z(l);
            for (j, &(a, b, dz)) in slots.iter().enumerate() {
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
                let at = Vec3::new(a, b, zc + dz);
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
        add_quad(commands, root, meshes, &dark, &dark, &flame_mat, &flame_mesh, out * (plate_r + 0.2 * k) + Vec3::Z * (p1 - 0.6), out, k, &quads);
    }

    // ---- the engines: better marks have longer, wider bells, with cooling
    // bands and a stripe of the mark's colour at the throat
    let mk = marks.engines.clamp(1, 3) as usize;
    let bell_r = lay.bell_r * [1.0, 1.08, 1.16][mk - 1];
    let bell_len = lay.bell_len * [1.0, 1.2, 1.38][mk - 1];
    let spots: Vec<Vec2> = match f.engines {
        1 => vec![Vec2::ZERO],
        n => {
            let rr = if n <= 4 { bell_r * 1.3 } else { bell_r * 2.2 };
            (0..n)
                .map(|i| {
                    let a = i as f32 / n as f32 * TAU + 0.3;
                    Vec2::new(a.cos(), a.sin()) * rr
                })
                .collect()
        }
    };
    let bell_at = |s: f32| bell_r * (0.3 + 0.7 * s.powf(0.6));
    let bell_profile: Vec<(f32, f32)> = (0..=16)
        .map(|i| {
            let s = i as f32 / 16.0;
            (bell_at(s), p1 + bell_len * s)
        })
        .collect();
    let bell = meshes.add(lathe(&bell_profile, 32));
    let bands: &[f32] = match mk {
        1 => &[],
        2 => &[0.35, 0.7],
        _ => &[0.25, 0.5, 0.75, 0.97],
    };
    let stripe = (mk >= 2).then(|| mark_material(materials, mk as u8));
    for p in &spots {
        let e = commands
            .spawn((Mesh3d(bell.clone()), MeshMaterial3d(bell_mat.clone()), Transform::from_xyz(p.x, p.y, 0.0), NotShadowCaster))
            .id();
        commands.entity(root).add_child(e);
        let ring = |r: f32, t: f32| Mesh::from(Torus::new(r - t * 0.3, r + t));
        let along = Quat::from_rotation_x(FRAC_PI_2);
        for &b in bands {
            let tr = Transform::from_xyz(p.x, p.y, p1 + bell_len * b).with_rotation(along);
            part(commands, ring(bell_at(b), 0.025 * bell_r), &metal, tr, meshes);
        }
        if let Some(stripe) = &stripe {
            let tr = Transform::from_xyz(p.x, p.y, p1 + bell_len * 0.08).with_rotation(along);
            part(commands, ring(bell_at(0.08), 0.04 * bell_r), stripe, tr, meshes);
        }
        add_drive_glow(commands, root, meshes, materials, images, p.extend(p1 + bell_len), bell_r);
    }

    // ---- missile bays: racks on the capsule's sides, their rockets
    // lying along the hull (thrown out sideways when they fire)
    for b in 0..marks.bays as usize {
        let (centre, out) = bay_pod(f, b, marks.drones as usize);
        let rack = commands.spawn((Transform::from_translation(centre).with_rotation(Quat::from_rotation_arc(Vec3::X, out)), Visibility::Inherited)).id();
        commands.entity(root).add_child(rack);
        build_rack(commands, rack, meshes, materials, marks.loaded[b]);
    }

    // ---- a railgun, in the slot after the turrets, along the hull
    if marks.railgun > 0 {
        let (at, out) = railgun_mount(f, marks.railgun);
        // (its up out from the hull, its barrel forward along -Z: out is
        // across the hull's axis, so turning Y onto it leaves Z alone)
        let gun = commands.spawn((Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)), Visibility::Inherited)).id();
        commands.entity(root).add_child(gun);
        build_railgun(commands, gun, meshes, materials, marks.railgun);
    }

    // ---- point defence turrets, in the slots after the bays
    for p in 0..marks.pds as usize {
        let (pivot, out) = turret_mount(f, p, marks.bays as usize, marks.drones as usize);
        // raised on its mount off the hull, clear of it
        let mount = commands.spawn((Transform::from_translation(pivot - out * TURRET_RISE).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)), Visibility::Inherited)).id();
        commands.entity(root).add_child(mount);
        build_turret_mount(commands, mount, meshes, materials);
        let head = commands.spawn((Transform::from_translation(pivot).with_rotation(Quat::from_rotation_arc(Vec3::NEG_Z, out)), Visibility::Inherited, TurretHead(p))).id();
        commands.entity(root).add_child(head);
        build_turret(commands, head, meshes, materials, marks.pds_mk[p.min(5)]);
    }
}

/// A railgun's mount on ship design `f`, for a gun of mark `mk`: on top
/// of the capsule, right over the ship's axis (so from the cockpit its
/// shot runs straight out ahead, under the crosshair), clear of the
/// hardpoints round the sides; its trunnions' middle and the way up.
pub fn railgun_mount(f: &Freighter, mk: u8) -> (Vec3, Vec3) {
    let bay = f.drone_bay();
    (Vec3::Y * (bay.radius + RAIL_PYLON * rail_scale(mk)) + Vec3::Z * bay.z, Vec3::Y)
}

/// how high a railgun's mount holds its trunnions over the hull, m, for
/// a Mk1 (bigger marks are bigger all over: `rail_scale`)
pub const RAIL_PYLON: f32 = 0.7;

/// how far forward of its trunnions a Mk1 railgun's muzzle is, m
pub const RAIL_MUZZLE: f32 = 3.0;

/// how big a railgun of mark `mk` is, against a Mk1
pub fn rail_scale(mk: u8) -> f32 {
    match mk {
        0 | 1 => 1.0,
        2 => 1.18,
        _ => 1.36,
    }
}

/// where a railgun of mark `mk`'s muzzle is, forward of its trunnions, m
pub fn rail_muzzle(mk: u8) -> f32 {
    RAIL_MUZZLE * rail_scale(mk)
}

/// A railgun under `parent`, its up +Y (out from the hull), its barrels
/// forward along -Z, its trunnions at the origin: a heavy naval gun, on
/// the point defence turrets' mount set under its forward third. An
/// armoured housing with a sloped glacis and flared side plates, cooling
/// fins along its back, a rangefinder on top; behind it the breech and an
/// ammunition box feeding it; out of its front the barrels (one for a
/// Mk1, two for a Mk2, three for a Mk3, the whole gun bigger with each
/// mark), each a thick jacket, a tapering tube with a fume extractor and
/// a baffled muzzle brake, clamped together; its mark as bands on the
/// housing's sides.
pub fn build_railgun(commands: &mut Commands, parent: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, mk: u8) {
    let mk = mk.clamp(1, 3);
    let s = rail_scale(mk);
    let g = commands.spawn((Transform::from_scale(Vec3::splat(s)), Visibility::Inherited)).id();
    commands.entity(parent).add_child(g);
    // its mount, the point defence turrets', under the housing a third of
    // the gun's length from its back (the breech's end at 1.22, the
    // muzzle at -3)
    let mount = commands.spawn((Transform::from_xyz(0.0, -RAIL_PYLON, -0.19), Visibility::Inherited)).id();
    commands.entity(g).add_child(mount);
    build_turret_mount(commands, mount, meshes, materials);
    let armour = mat(materials, [0.3, 0.32, 0.31], 0.4, 0.6);
    let dark = mat(materials, [0.1, 0.1, 0.11], 0.6, 0.45);
    let barrel_m = mat(materials, [0.22, 0.23, 0.24], 0.8, 0.38);
    let glass = mat(materials, [0.02, 0.03, 0.05], 0.9, 0.05);
    let stripe = mark_material(materials, mk);
    let mut add = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(g).add_child(e);
    };
    let along = Quat::from_rotation_x(FRAC_PI_2);
    let n = mk as usize;
    let gap = 0.24f32;
    let w = 0.5 + gap * (n - 1) as f32;
    // the housing: its body, from a little ahead of the trunnions back
    // past the mount; a sloped glacis over its front; side plates flared
    // out; the trunnion caps
    let (front, back) = (-0.55f32, 0.75f32);
    let mid = (front + back) * 0.5;
    add(commands, Mesh::from(Cuboid::new(w, 0.42, back - front)), &armour, Transform::from_xyz(0.0, 0.0, mid));
    add(commands, Mesh::from(Cuboid::new(w - 0.04, 0.06, 0.5)), &armour, Transform::from_xyz(0.0, 0.18, front + 0.12).with_rotation(Quat::from_rotation_x(-0.45)));
    for side in [-1.0f32, 1.0] {
        add(commands, Mesh::from(Cuboid::new(0.04, 0.48, back - front + 0.1)), &armour, Transform::from_xyz(side * (w * 0.5 + 0.03), -0.01, mid).with_rotation(Quat::from_rotation_z(side * 0.12)));
        add(commands, Mesh::from(Cylinder::new(0.12, 0.07)), &dark, Transform::from_xyz(side * (w * 0.5 + 0.08), 0.0, 0.0).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
        for k in 0..mk {
            add(commands, Mesh::from(Cuboid::new(0.012, 0.3, 0.05)), &stripe, Transform::from_xyz(side * (w * 0.5 + 0.06), 0.0, 0.35 + k as f32 * 0.08).with_rotation(Quat::from_rotation_z(side * 0.12)));
        }
    }
    // cooling fins across its back half
    for k in 0..6 {
        add(commands, Mesh::from(Cuboid::new(w - 0.1, 0.07, 0.025)), &dark, Transform::from_xyz(0.0, 0.245, 0.1 + k as f32 * 0.1));
    }
    // the rangefinder on top, to one side
    add(commands, Mesh::from(Cuboid::new(0.12, 0.1, 0.22)), &dark, Transform::from_xyz(-w * 0.3, 0.28, -0.1));
    add(commands, Mesh::from(Cylinder::new(0.03, 0.01)), &glass, Transform::from_xyz(-w * 0.3, 0.28, -0.215).with_rotation(along));
    // the breech behind, and the ammunition box beside it, feeding it
    add(commands, Mesh::from(Cuboid::new(w - 0.1, 0.34, 0.45)), &armour, Transform::from_xyz(0.0, 0.0, back + 0.22));
    add(commands, Mesh::from(Cuboid::new(w - 0.16, 0.28, 0.05)), &dark, Transform::from_xyz(0.0, 0.0, back + 0.47));
    add(commands, Mesh::from(Cuboid::new(0.26, 0.34, 0.55)), &armour, Transform::from_xyz(w * 0.5 + 0.2, -0.04, back + 0.1));
    add(commands, Mesh::from(Cuboid::new(0.14, 0.1, 0.2)), &dark, Transform::from_xyz(w * 0.5 + 0.04, 0.05, back + 0.1));
    // the recoil cylinders under the housing's front
    for x in [-0.12f32, 0.12] {
        add(commands, Mesh::from(Cylinder::new(0.045, 0.6)), &dark, Transform::from_xyz(x, -0.24, front + 0.1).with_rotation(along));
    }
    // the barrels
    let muzzle = RAIL_MUZZLE;
    for b in 0..n {
        let x = (b as f32 - (n - 1) as f32 * 0.5) * gap;
        let at = Transform::from_xyz(x, 0.0, 0.0);
        let tube = lathe(&[(0.0, -muzzle + 0.32), (0.07, -muzzle + 0.32), (0.08, -1.2), (0.095, front - 0.3), (0.095, front + 0.05)], 24);
        add(commands, tube, &barrel_m, at);
        add(commands, Mesh::from(Cylinder::new(0.125, 0.35)), &barrel_m, Transform::from_xyz(x, 0.0, front - 0.17).with_rotation(along));
        // the fume extractor
        add(commands, lathe(&[(0.083, -1.95), (0.115, -1.85), (0.115, -1.55), (0.085, -1.45)], 24), &barrel_m, at);
        // the muzzle brake: three baffles, the gas let out between them
        for k in 0..3 {
            add(commands, Mesh::from(Cuboid::new(0.2, 0.17, 0.07)), &dark, Transform::from_xyz(x, 0.0, -muzzle + 0.04 + k as f32 * 0.12));
        }
        add(commands, Mesh::from(Cuboid::new(0.08, 0.17, 0.32)), &dark, Transform::from_xyz(x, 0.0, -muzzle + 0.16));
    }
    // a clamp holding the barrels together
    if n > 1 {
        add(commands, Mesh::from(Cuboid::new(gap * (n - 1) as f32 + 0.22, 0.08, 0.1)), &dark, Transform::from_xyz(0.0, 0.0, -1.2));
    }
}

/// the rack's half sizes: out from the hull (X), across (Y), along it (Z)
const RACK: (f32, f32, f32) = (0.47, 0.22, 1.6);
/// how far apart its layers are, out from the hull, and where along the
/// hull its two rockets end to end lie
const RACK_LAYER: f32 = 0.3;
const RACK_ENDS: [f32; 2] = [-0.78, 0.78];

/// where a rack's tube `k` holds its rocket, in the rack's frame (out +X,
/// along the hull Z): three layers stacked out from the hull, two rockets
/// end to end in each, the inner layer first
pub fn rack_slot(k: usize) -> Vec3 {
    let (layer, end) = ((k % 3) as f32, k / 3);
    Vec3::new((layer - 1.0) * RACK_LAYER, 0.0, RACK_ENDS[end])
}

/// A missile bay's rack under `parent`: a long narrow box frame against
/// the hull (its back at -X, open to the side at +X), one rocket wide,
/// its rockets stacked in three layers out from the hull, two end to end
/// in each, noses forward, those loaded (`loaded`: their marks + 1, 0 for
/// an empty tube).
pub fn build_rack(commands: &mut Commands, parent: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, loaded: [u8; 6]) {
    let dark = mat(materials, [0.16, 0.17, 0.18], 0.6, 0.45);
    let steel = mat(materials, [0.6, 0.61, 0.63], 0.9, 0.3);
    let band = mat(materials, [0.85, 0.6, 0.15], 0.3, 0.5);
    let mut add = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(parent).add_child(e);
    };
    let (hx, hy, hz) = RACK;
    // the back plate against the hull, the side walls, the end plates
    // with their bands, and rails along the open side
    add(commands, Mesh::from(Cuboid::new(0.05, hy * 2.0, hz * 2.0)), &dark, Transform::from_xyz(-hx, 0.0, 0.0));
    for y in [-hy, hy] {
        add(commands, Mesh::from(Cuboid::new(hx * 2.0, 0.03, hz * 2.0)), &dark, Transform::from_xyz(0.0, y, 0.0));
        add(commands, Mesh::from(Cuboid::new(0.05, 0.05, hz * 2.0)), &steel, Transform::from_xyz(hx, y, 0.0));
    }
    for z in [-hz, hz] {
        add(commands, Mesh::from(Cuboid::new(hx * 2.0, hy * 2.0, 0.06)), &dark, Transform::from_xyz(0.0, 0.0, z));
        add(commands, Mesh::from(Cuboid::new(hx * 2.0 + 0.02, hy * 2.0 + 0.02, 0.05)), &band, Transform::from_xyz(0.0, 0.0, z * 0.985));
    }
    // a frame across the middle, between the two ends, and under each
    // layer a pair of cradles for each rocket
    add(commands, Mesh::from(Cuboid::new(hx * 2.0, hy * 2.0, 0.05)), &dark, Transform::from_xyz(0.0, 0.0, 0.0));
    for layer in 0..3 {
        let x = (layer as f32 - 1.0) * RACK_LAYER - 0.13;
        for z0 in RACK_ENDS {
            for dz in [-0.35f32, 0.35] {
                add(commands, Mesh::from(Cuboid::new(0.025, hy * 2.0 - 0.04, 0.05)), &steel, Transform::from_xyz(x, 0.0, z0 + dz));
            }
        }
    }
    // the rockets: small Wyverns, lying in their cradles
    for (k, &m) in loaded.iter().enumerate() {
        if m == 0 {
            continue;
        }
        let e = commands.spawn((Transform::from_translation(rack_slot(k)).with_scale(Vec3::splat(0.62)), Visibility::Inherited)).id();
        commands.entity(parent).add_child(e);
        crate::weapons::build_missile(commands, e, meshes, materials, (m - 1) as usize, false);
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
    add(commands, head, Mesh::from(Torus::new(0.355, 0.37)), &dark, Transform::from_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    add(commands, head, Sphere::new(0.07).mesh().uv(12, 8), &glass, Transform::from_xyz(0.2, 0.18, -0.24));
    // the barrels' shroud out of its front, the barrels turning in it
    add(commands, head, Mesh::from(Cylinder::new(0.16, 0.16)), &dark, Transform::from_xyz(0.0, 0.0, -0.36).with_rotation(along));
    let spin = commands.spawn((Transform::from_xyz(0.0, 0.0, -0.42), Visibility::Inherited, TurretSpin)).id();
    commands.entity(head).add_child(spin);
    // its barrels: four for a Mk1, six for a Mk2, eight for a Mk3, the
    // cluster wider with more
    let n = 2 + 2 * mk.clamp(1, 3) as usize;
    let ring = 0.028 * 1.25 / (std::f32::consts::PI / n as f32).sin();
    for k in 0..n {
        let a = k as f32 / n as f32 * TAU;
        let at = Vec3::new(a.cos(), a.sin(), 0.0) * ring;
        add(commands, spin, Mesh::from(Cylinder::new(0.028, 1.0)), &steel, Transform::from_translation(at - Vec3::Z * 0.5).with_rotation(along));
    }
    for z in [-0.15f32, -0.9] {
        add(commands, spin, Mesh::from(Cylinder::new(ring + 0.045, 0.05)), &dark, Transform::from_xyz(0.0, 0.0, z).with_rotation(along));
    }
}

/// External slot `k` (the drones' first, then the bays', then the
/// turrets') on ship design `f`: where it sits on the capsule's side, and
/// which way is out.
pub fn hardpoint(f: &Freighter, k: usize) -> (Vec3, Vec3) {
    let bay = f.drone_bay();
    let a = bay.angle + HARDPOINTS[k.min(5)];
    let out = Vec3::new(a.cos(), a.sin(), 0.0);
    (out * bay.radius + Vec3::Z * bay.z, out)
}

/// Point defence turret `p` on ship design `f` with `bays` missile bays:
/// the pivot of its head, and which way is out.
pub fn turret_mount(f: &Freighter, p: usize, bays: usize, drones: usize) -> (Vec3, Vec3) {
    let (at, out) = hardpoint(f, drones + bays + p);
    (at + out * TURRET_RISE, out)
}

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
const HARDPOINTS: [f32; 6] = [0.0, 3.14159265, 1.04719755, -1.04719755, 2.0943951, -2.0943951];

/// Missile bay pod `b` on ship design `f` with `drones` drones: its
/// middle, and the way its tubes face (out from the capsule). The bays
/// take the external slots after the drones'.
pub fn bay_pod(f: &Freighter, b: usize, drones: usize) -> (Vec3, Vec3) {
    let (at, out) = hardpoint(f, drones + b);
    // (the rack's back against the hull)
    (at + out * (RACK.0 + 0.02), out)
}

/// The player's model follows the ship's attitude and engines.
pub fn sync_player(ship: Res<Ship>, mut root: Single<(&mut Transform, &mut Drives), With<ShipModel>>) {
    let (ref mut t, ref mut drives) = *root;
    t.translation = Vec3::ZERO;
    t.rotation = ship.rot.as_quat();
    **drives = Drives {
        thrust: ship.thrust as f32,
        torque: ship.torque.as_vec3(),
        rcs: ship.rcs.as_vec3(),
    };
}

/// Show the engines that are firing, on every ship model.
#[allow(clippy::type_complexity)]
pub fn animate(
    time: Res<Time>,
    owners: Query<(&Drives, &Transform), (Without<MainPlume>, Without<RcsPuff>, Without<Glow>)>,
    mut plume: Query<(&MainPlume, &mut Transform, &mut Visibility), (Without<RcsPuff>, Without<Glow>, Without<ShipCamera>, Without<Drives>)>,
    mut puffs: Query<(&RcsPuff, &mut Transform, &mut Visibility), (Without<MainPlume>, Without<Glow>, Without<ShipCamera>, Without<Drives>)>,
    mut glows: Query<(&Glow, &mut Transform, &mut Visibility), (Without<MainPlume>, Without<RcsPuff>, Without<ShipCamera>, Without<Drives>)>,
    camera: Single<&Transform, (With<ShipCamera>, Without<Drives>, Without<MainPlume>, Without<RcsPuff>, Without<Glow>)>,
) {
    // a little flicker so the flames look alive
    let flicker = 1.0 + 0.08 * (time.elapsed_secs() * 47.0).sin() * (time.elapsed_secs() * 31.0).cos();
    for (p, mut t, mut vis) in plume.iter_mut() {
        let Ok((d, _)) = owners.get(p.owner) else { continue };
        if d.thrust > 0.0 {
            *vis = Visibility::Inherited;
            t.scale = Vec3::splat(flicker * p.size);
        } else {
            *vis = Visibility::Hidden;
        }
    }
    // the glow sprites face the camera
    for (g, mut t, mut vis) in glows.iter_mut() {
        let Ok((d, owner)) = owners.get(g.owner) else { continue };
        *vis = if d.thrust > 0.0 { Visibility::Inherited } else { Visibility::Hidden };
        t.rotation = owner.rotation.inverse() * camera.rotation;
        t.scale = Vec3::splat(g.size * (0.9 + 0.1 * flicker) * d.thrust.max(0.3));
    }

    // which nozzles fire: those whose push turns the ship the way the
    // thrusters are working, the forward-facing ones for retro thrust, and
    // those pushing the ship the way the docking computer moves it
    for (p, mut t, mut vis) in puffs.iter_mut() {
        let Ok((d, _)) = owners.get(p.owner) else { continue };
        let force = -p.exhaust;
        let turn = p.pos.cross(force).normalize_or_zero().dot(d.torque).max(0.0);
        let retro = if d.thrust < 0.0 { 1.0 } else { 0.0 };
        let back = force.dot(Vec3::Z).max(0.0) * retro;
        let slide = force.dot(d.rcs).max(0.0);
        let s = (turn + back + slide).min(1.0);
        if s > 0.05 {
            *vis = Visibility::Inherited;
            t.scale = Vec3::splat(p.size * s.sqrt() * flicker);
        } else {
            *vis = Visibility::Hidden;
        }
    }
}
