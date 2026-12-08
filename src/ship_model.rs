//! Ship models, built in code for their class (ships.rs) from the design
//! numbers: the player's, and the NPC ships'. In metres; the nose points
//! along -Z, like a ship's forward direction. The player's model is rebuilt
//! when its class or load changes.
//!
//! The main engine shows an exhaust plume while thrusting; each attitude
//! nozzle shows a puff when it fires, worked out from the turn being made
//! and the retro thrust.

use crate::modules::Kind;
use crate::player::{Ship, ShipCamera};
use crate::ships::{CLASSES, CONTAINER_L, CONTAINER_W, Cabin, Design, MAX_PORTS, PORT_PITCH, SEGMENT, ShipSpec};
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
    /// drones, missile bays and point defence turrets round the
    /// capsule, in its external slots in that order
    pub bays: u8,
    pub drones: u8,
    /// point defence turrets, in the external slots after the bays
    pub pds: u8,
    /// the rockets in the bays' racks: their marks + 1 (0: empty)
    pub loaded: [[u8; crate::weapons::SLOTS]; 6],
    /// a railgun's mark (0: none), in the slot after the turrets
    pub railgun: u8,
    /// each point defence turret's mark (its barrels: more for better)
    pub pds_mk: [u8; 6],
    /// each missile bay's model (its rack's covers, its band)
    pub bays_mk: [u8; 6],
    /// each drone's model
    pub drones_mk: [u8; 6],
}

impl Marks {
    /// the standard fit, Mk1s
    pub const STANDARD: Marks = Marks { engines: 1, thrusters: 1, bays: 0, drones: 0, pds: 0, loaded: [[0; crate::weapons::SLOTS]; 6], railgun: 0, pds_mk: [1; 6], bays_mk: [1; 6], drones_mk: [1; 6] };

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
        let mut pds_mk = [1u8; 6];
        for (k, &m) in fit.turrets().iter().enumerate().take(6) {
            pds_mk[k] = m.clamp(1, 4);
        }
        let mut bays_mk = [1u8; 6];
        for (k, &m) in fit.marks(Kind::MissileBay).iter().enumerate().take(6) {
            bays_mk[k] = m.clamp(1, 5);
        }
        let mut drones_mk = [1u8; 6];
        for (k, &m) in fit.drone_marks().iter().enumerate().take(6) {
            drones_mk[k] = m.clamp(1, 5);
        }
        Marks { engines: fit.mk(Kind::Engines).max(1), thrusters: fit.mk(Kind::Thrusters).max(1), bays: fit.mk(Kind::MissileBay), drones: fit.mk(Kind::Drone), pds: fit.mk(Kind::Pds), loaded: [[0; crate::weapons::SLOTS]; 6], railgun: fit.mk(Kind::Railgun), pds_mk, bays_mk, drones_mk }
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

/// Build the model again when the ship's class changes.
#[allow(clippy::too_many_arguments)]
pub fn rebuild(
    mut commands: Commands,
    ship: Res<Ship>,
    mut built: Local<Option<(usize, usize, Marks)>>,
    root: Single<(Entity, Option<&Children>), With<ShipModel>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut view: ResMut<crate::camera::View>,
) {
    // the containers aboard follow the load
    let shown = CLASSES[ship.class].containers_loaded(ship.cargo_used());
    let marks = Marks::of_ship(&ship);
    // (a model with nothing in it yet: a new run's, whatever was built
    // for the last)
    let (root, kids) = *root;
    if *built == Some((ship.class, shown, marks)) && kids.is_some_and(|k| !k.is_empty()) {
        return;
    }
    let new_class = built.map(|b| b.0) != Some(ship.class);
    *built = Some((ship.class, shown, marks));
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
        Nozzles::Side => vec![tangent, -tangent, out],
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
                    RcsPuff { owner: root, pos: tip, exhaust: dir, size: 0.09 * k },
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

/// A glowing band of the trim colour of model `mk` of `kind`.
fn mark_material(materials: &mut Assets<StandardMaterial>, kind: Kind, mk: u8) -> Handle<StandardMaterial> {
    let c = crate::modules::trim(kind, mk);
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
    let foil = mat(materials, [0.85, 0.66, 0.3], 0.9, 0.35);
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
        stripe: (marks.thrusters >= 2).then(|| mark_material(materials, Kind::Thrusters, marks.thrusters)),
        tank: mat(materials, [0.86, 0.86, 0.84], 0.3, 0.4),
    };
    let flame_mat = flame_material(materials);
    let flame_mesh = meshes.add(flame(true));
    let along = Quat::from_rotation_x(FRAC_PI_2);
    // a band round the hull at `z`, `w` wide, on radius `rad`
    let band = |commands: &mut Commands, meshes: &mut Assets<Mesh>, m: &Handle<StandardMaterial>, rad: f32, z: f32, w: f32| {
        part(commands, lathe(&[(rad + 0.015, z - w * 0.5), (rad + 0.015, z + w * 0.5)], 48), m, Transform::default(), meshes);
    };
    // a round porthole facing `out` at `at`
    let porthole = |commands: &mut Commands, meshes: &mut Assets<Mesh>, at: Vec3, out: Vec3, size: f32| {
        let tr = Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Y, out));
        part(commands, Mesh::from(Torus::new(size * 0.8, size * 1.1)), &dark, tr, meshes);
        part(commands, Mesh::from(Cylinder::new(size * 0.85, 0.04)), &glass, tr, meshes);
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

    // glowing trims: the reactor's
    let glow_blue = materials.add(StandardMaterial { base_color: Color::srgb(0.4, 0.75, 1.0), emissive: LinearRgba::rgb(1.2, 3.0, 6.0), ..default() });
    let glow_amber = materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.6, 0.2), emissive: LinearRgba::rgb(5.0, 2.2, 0.5), ..default() });
    let white = mat(materials, [0.9, 0.9, 0.9], 0.1, 0.5);
    let g = r / 1.5;
    let core_r = lay.core_r;
    // where the hull narrows behind the side thrusters, to the rod or the
    // reactor
    let waist = core_r * 1.1;

    // ---- 1. the cabin: the docking gear at its nose, then the cabin
    // proper widening to the hull; antennas out to its sides
    let z0 = lay.nose;
    let c1 = lay.cabin_end;
    match f.cabin {
        Cabin::Soyuz => {
            // the orbital module, a ball (its probe at the nose); the
            // hatch; the descent module, a bell widening to the hull
            let (om_r, om_len) = (r * 0.62, r * 1.1);
            let om: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let a = i as f32 / 16.0 * pi;
                    (om_r * a.sin(), z0 + om_len * 0.5 * (1.0 - a.cos()))
                })
                .collect();
            part(commands, lathe(&om, 40), &paint, Transform::default(), meshes);
            let mid = z0 + om_len * 0.5;
            band(commands, meshes, &accent, om_r, mid, 0.36 * k);
            for a in [FRAC_PI_2 - 0.6, FRAC_PI_2 + 0.6] {
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                porthole(commands, meshes, out * (om_r - 0.02) + Vec3::Z * (mid - 0.45 * k), out, 0.16 * k);
            }
            let neck = z0 + om_len;
            part(commands, lathe(&[(r * 0.32, neck - 0.05), (r * 0.32, neck + 0.15 * r)], 24), &dark, Transform::default(), meshes);
            let d0 = neck + 0.15 * r;
            let bell: Vec<(f32, f32)> = (0..=14)
                .map(|i| {
                    let t = i as f32 / 14.0;
                    (r * (0.5 + 0.5 * t.powf(0.55)), d0 + (c1 - d0) * t)
                })
                .collect();
            part(commands, lathe(&bell, 48), &paint, Transform::default(), meshes);
            for a in [FRAC_PI_2 - 0.4, FRAC_PI_2 + 0.4] {
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                porthole(commands, meshes, out * (r * 0.8) + Vec3::Z * (d0 + (c1 - d0) * 0.45), (out - Vec3::Z * 0.4).normalize(), 0.14 * k);
            }
            let (m, t) = beam(Vec3::new(0.0, 0.0, z0 - 0.45), Vec3::new(0.0, 0.0, z0 + 0.2), 0.1 * k);
            part(commands, m, &metal, t, meshes);
            part(commands, Sphere::new(0.07 * k).mesh().uv(10, 6), &metal, Transform::from_xyz(0.0, 0.0, z0 - 0.45), meshes);
        }
        Cabin::Dome => {
            // an androgynous docking ring (three guide petals) on a short
            // drum; a squat dome, a ring of windows round it
            let (dr, dl) = (r * 0.45, r * 0.25);
            part(commands, lathe(&[(0.0, z0 + 0.05), (dr * 0.8, z0 + 0.05), (dr, z0 + 0.12), (dr, z0 + dl)], 32), &dark, Transform::default(), meshes);
            part(commands, Mesh::from(Torus::new(dr * 0.85, dr * 1.05)), &metal, Transform::from_xyz(0.0, 0.0, z0 + 0.1).with_rotation(along), meshes);
            for i in 0..3 {
                let a = i as f32 / 3.0 * TAU + FRAC_PI_2;
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                let (m, t) = beam(out * dr * 0.9 + Vec3::Z * (z0 + 0.1), out * dr * 0.55 + Vec3::Z * (z0 - 0.3 * k), 0.06 * k);
                part(commands, m, &accent, t, meshes);
            }
            let zd = z0 + dl;
            let dome: Vec<(f32, f32)> = (0..=14)
                .map(|i| {
                    let a = i as f32 / 14.0 * FRAC_PI_2;
                    (dr + (r - dr) * a.sin(), zd + (c1 - zd) * (1.0 - a.cos()))
                })
                .collect();
            part(commands, lathe(&dome, 48), &paint, Transform::default(), meshes);
            for i in 0..6 {
                let a = i as f32 / 6.0 * TAU + TAU / 12.0;
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                let z = zd + (c1 - zd) * 0.45;
                porthole(commands, meshes, out * (dr + (r - dr) * 0.82) + Vec3::Z * z, (out * 0.75 - Vec3::Z * 0.66).normalize(), 0.13 * k);
            }
            band(commands, meshes, &accent, r, c1 - 0.12, 0.2 * k);
        }
        Cabin::Ogive => {
            // a pointed nose (a tangent ogive), a long thin probe at its
            // tip, slit windows high on it, an armour band where it ends
            let len = c1 - z0;
            let mut ogive: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    (r * (1.0 - (1.0 - t) * (1.0 - t)).sqrt().max(0.0), z0 + len * t)
                })
                .collect();
            ogive[0].0 = 0.0;
            part(commands, lathe(&ogive, 48), &paint, Transform::default(), meshes);
            for a in [FRAC_PI_2 - 0.3, FRAC_PI_2 + 0.3] {
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                let z = z0 + len * 0.55;
                let rad = r * (1.0 - 0.45f32 * 0.45).sqrt();
                let tr = Transform::from_translation(out * rad + Vec3::Z * z).with_rotation(Quat::from_rotation_arc(Vec3::Y, (out - Vec3::Z * 0.35).normalize()));
                part(commands, Mesh::from(Cuboid::new(0.5 * k, 0.04, 0.16 * k)), &glass, tr, meshes);
            }
            band(commands, meshes, &accent, r, c1 - 0.15, 0.3 * k);
            let (m, t) = beam(Vec3::new(0.0, 0.0, z0 - 0.9), Vec3::new(0.0, 0.0, z0 + 0.3), 0.05 * k);
            part(commands, m, &metal, t, meshes);
            part(commands, lathe(&[(0.0, z0 - 0.9), (0.09 * k, z0 - 0.82), (0.05 * k, z0 - 0.7)], 12), &accent, Transform::default(), meshes);
        }
        Cabin::TwinBall => {
            // a small docking ball at the nose (a hatch ring on its tip),
            // a neck, the cabin a half ball the hull's width
            let r1 = 0.4 * r;
            let cb = z0 + r1;
            part(commands, lathe(&ball(cb, r1, 0.0, pi, 20), 32), &paint, Transform::default(), meshes);
            part(commands, Mesh::from(Torus::new(r1 * 0.35, r1 * 0.5)), &dark, Transform::from_xyz(0.0, 0.0, z0 + 0.03).with_rotation(along), meshes);
            band(commands, meshes, &accent, r1, cb, 0.18 * k);
            let neck = cb + r1;
            part(commands, lathe(&[(r * 0.25, neck - 0.1), (r * 0.25, c1 - r + 0.05)], 20), &dark, Transform::default(), meshes);
            part(commands, lathe(&ball(c1, r, 0.0, FRAC_PI_2, 18), 48), &paint, Transform::default(), meshes);
            for a in [FRAC_PI_2 - 0.5, FRAC_PI_2, FRAC_PI_2 + 0.5] {
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                let dir = (out * 0.7 - Vec3::Z * 0.71).normalize();
                porthole(commands, meshes, Vec3::Z * c1 + dir * (r - 0.02), dir, 0.15 * k);
            }
        }
        Cabin::Faceted => {
            // eight-sided: a square docking adapter at the nose, then a
            // faceted frustum out to the hull, flat window panels on top
            let ad = r * 0.3;
            part(commands, Mesh::from(Cuboid::new(r * 0.75, r * 0.75, ad)), &dark, Transform::from_xyz(0.0, 0.0, z0 + ad * 0.5), meshes);
            part(commands, Mesh::from(Torus::new(r * 0.24, r * 0.32)), &metal, Transform::from_xyz(0.0, 0.0, z0 - 0.01).with_rotation(along), meshes);
            let zf = z0 + ad;
            let fr = [(0.0, zf), (r * 0.55, zf), (r * 0.85, zf + (c1 - zf) * 0.55), (r, c1)];
            part(commands, lathe_flat(&fr, 8), &paint, Transform::from_rotation(Quat::from_rotation_z(TAU / 16.0)), meshes);
            for a in [FRAC_PI_2 - TAU / 8.0, FRAC_PI_2, FRAC_PI_2 + TAU / 8.0] {
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                let z = zf + (c1 - zf) * 0.3;
                let rad = r * 0.55 + (r * 0.3) * 0.55 * 0.95;
                let slope = (r * 0.3) / ((c1 - zf) * 0.55);
                let n = (out - Vec3::Z * slope).normalize();
                let tr = Transform::from_translation(out * rad + Vec3::Z * z).with_rotation(Quat::from_rotation_arc(Vec3::Y, n));
                part(commands, Mesh::from(Cuboid::new(0.42 * r, 0.03, 0.35 * r)), &glass, tr, meshes);
            }
            band(commands, meshes, &accent, r, c1 - 0.12, 0.2 * k);
        }
        Cabin::Blunt => {
            // a blunt capsule: a drogue (a cone the probe goes into) in a
            // ring at its flat nose, a rounded shoulder, a band of windows
            part(commands, Mesh::from(Torus::new(r * 0.28, r * 0.4)), &metal, Transform::from_xyz(0.0, 0.0, z0 + 0.04).with_rotation(along), meshes);
            part(commands, lathe(&[(r * 0.34, z0), (0.0, z0 + r * 0.25)], 24), &dark, Transform::default(), meshes);
            let zs = z0 + r * 0.12;
            let mut cap: Vec<(f32, f32)> = vec![(r * 0.34, z0 + 0.02), (r * 0.55, zs)];
            cap.extend((1..=10).map(|i| {
                let a = i as f32 / 10.0 * FRAC_PI_2;
                (r * 0.55 + r * 0.45 * a.sin(), zs + r * 0.45 * (1.0 - a.cos()))
            }));
            cap.push((r, c1));
            part(commands, lathe(&cap, 48), &paint, Transform::default(), meshes);
            let zw = zs + r * 0.7;
            part(commands, lathe(&[(r + 0.01, zw - 0.12 * r), (r + 0.01, zw + 0.12 * r)], 48), &glass, Transform::default(), meshes);
            for i in 0..12 {
                let a = i as f32 / 12.0 * TAU;
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                part(commands, Mesh::from(Cuboid::new(0.05, 0.03, 0.26 * r)), &dark, Transform::from_translation(out * (r + 0.02) + Vec3::Z * zw).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)), meshes);
            }
        }
    }
    // antennas: masts out to the cabin's sides (and one up), swept back,
    // each with a foot and a tip
    let az = c1 - 0.35 * r;
    let spots: [f32; 3] = [0.25, pi - 0.25, FRAC_PI_2 + 0.5];
    for (i, &a) in spots.iter().take(f.antennas).enumerate() {
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let len = (1.4 + 0.6 * (i % 2) as f32) * g;
        let foot = out * (r * 0.92) + Vec3::Z * az;
        let tip = foot + (out + Vec3::Z * 0.3).normalize() * len;
        part(commands, Mesh::from(Cylinder::new(0.07 * k, 0.16)), &dark, Transform::from_translation(foot).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)), meshes);
        let (m, t) = beam(foot, tip, 0.025 * k.max(0.8));
        part(commands, m, &metal, t, meshes);
        part(commands, Sphere::new(0.05 * k.max(0.8)).mesh().uv(8, 6), &accent, Transform::from_translation(tip), meshes);
    }

    // ---- 2. the retro ring: a short collar, its retro thrusters firing
    // forward
    let (q0, q1) = (c1, lay.retro_end);
    let qm = (q0 + q1) * 0.5;
    let col = r * 1.05;
    match f.retro {
        0 => part(commands, lathe(&[(r, q0), (col, q0 + 0.06), (col, q1 - 0.06), (r, q1)], 48), &dark, Transform::default(), meshes),
        1 => part(commands, lathe(&[(r, q0), (col, q0 + (q1 - q0) * 0.5), (r, q1)], 48), &metal, Transform::default(), meshes),
        2 => {
            part(commands, lathe(&[(r, q0), (r, q1)], 48), &paint, Transform::default(), meshes);
            for z in [q0 + 0.12, q1 - 0.12] {
                band(commands, meshes, &dark, r + 0.02, z, 0.12);
            }
        }
        3 => part(commands, lathe(&[(r, q0), (col, q0 + 0.04), (col, q1 - 0.04), (r, q1)], 48), &accent, Transform::default(), meshes),
        4 => part(commands, lathe_flat(&[(r, q0), (col * 1.02, q0 + 0.08), (col * 1.02, q1 - 0.08), (r, q1)], 8), &dark, Transform::default(), meshes),
        _ => {
            part(commands, lathe(&[(r, q0), (r, q1)], 48), &dark, Transform::default(), meshes);
            for i in 0..4 {
                band(commands, meshes, &metal, r + 0.02, q0 + (q1 - q0) * (i as f32 + 0.5) / 4.0, 0.05);
            }
        }
    }
    let retro_n = [4, 4, 6, 4, 8, 6][f.retro as usize % 6];
    let retro_off = if retro_n == 4 && f.retro % 2 == 1 { 0.0 } else { std::f32::consts::FRAC_PI_4 };
    for i in 0..retro_n {
        let a = i as f32 / retro_n as f32 * TAU + retro_off;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        add_quad(commands, root, meshes, &dark, &dark, &flame_mat, &flame_mesh, out * (col + 0.12 * k) + Vec3::Z * qm, out, k * 0.85, &quads, Nozzles::Retro);
    }

    // ---- 3. the body: a drum, its ports along it (a frame round each),
    // dressed by its design
    let (p0, p1) = (lay.ports_from, lay.ports_to);
    if f.body == 4 {
        part(commands, lathe_flat(&[(r, p0), (r, p1)], 8), &paint, Transform::from_rotation(Quat::from_rotation_z(TAU / 16.0)), meshes);
    } else {
        part(commands, lathe(&[(r, p0), (r, p1)], 48), &paint, Transform::default(), meshes);
    }
    let rows: Vec<f32> = (0..=f.port_rows()).map(|row| p0 + PORT_MARGIN_AT + row as f32 * PORT_PITCH).filter(|&z| z < p1 - 0.1).collect();
    match f.body {
        0 => {
            for &z in &rows {
                band(commands, meshes, &dark, r, z, 0.1);
            }
        }
        1 => {
            // ribbed
            let n = ((p1 - p0) / 0.7).floor() as usize;
            for i in 1..n {
                band(commands, meshes, &metal, r + 0.01, p0 + (p1 - p0) * i as f32 / n as f32, 0.05);
            }
        }
        2 => {
            // stringers along it, between the ports
            for i in 0..4 {
                let a = i as f32 * FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
                let out = Vec3::new(a.cos(), a.sin(), 0.0) * (r + 0.03);
                let (m, t) = beam(out + Vec3::Z * (p0 + 0.1), out + Vec3::Z * (p1 - 0.1), 0.05);
                part(commands, m, &metal, t, meshes);
            }
            for &z in &rows {
                band(commands, meshes, &dark, r, z, 0.08);
            }
        }
        3 => {
            // a stripe of the trim along its back, bands at its ends
            let (m, t) = beam(Vec3::new(0.0, r + 0.01, p0 + 0.2), Vec3::new(0.0, r + 0.01, p1 - 0.2), 0.12 * k);
            part(commands, m, &accent, t, meshes);
            for z in [p0 + 0.15, p1 - 0.15] {
                band(commands, meshes, &accent, r, z, 0.2 * k);
            }
        }
        4 => {
            for &z in &rows {
                part(commands, lathe_flat(&[(r + 0.02, z - 0.06), (r + 0.02, z + 0.06)], 8), &dark, Transform::from_rotation(Quat::from_rotation_z(TAU / 16.0)), meshes);
            }
        }
        _ => {
            // armoured: raised belts between the rows of ports
            for &z in &rows {
                part(commands, lathe(&[(r, z - 0.32), (r + 0.06, z - 0.26), (r + 0.06, z + 0.26), (r, z + 0.32)], 48), &dark, Transform::default(), meshes);
            }
            let (m, t) = beam(Vec3::new(0.0, r + 0.03, p0 + 0.4), Vec3::new(0.0, r + 0.03, p1 - 0.4), 0.18);
            part(commands, m, &accent, t, meshes);
        }
    }
    // a hold's hatch on its back (a ship with no containers)
    if f.hold_t() > 0 {
        let hz = p1 - 0.9 * g;
        part(commands, Mesh::from(Cuboid::new(0.9 * r, 0.04, 1.0 * g)), &dark, Transform::from_xyz(0.0, r * 0.985, hz), meshes);
        part(commands, Mesh::from(Cuboid::new(0.8 * r, 0.05, 0.9 * g)), &metal, Transform::from_xyz(0.0, r * 0.99, hz), meshes);
    }
    for kp in 0..f.ports.min(MAX_PORTS) {
        let (at, out) = hardpoint(f, kp);
        let frame = Quat::from_rotation_arc(Vec3::Y, out);
        part(commands, Mesh::from(Cuboid::new(1.1, 0.05, 1.1)), &accent, Transform::from_translation(at + out * 0.06).with_rotation(frame), meshes);
        part(commands, Mesh::from(Cuboid::new(0.9, 0.06, 0.9)), &dark, Transform::from_translation(at + out * 0.065).with_rotation(frame), meshes);
    }

    // ---- 4. the side thrusters' ring, then the hull narrowing aft (to
    // the rod, or the reactor)
    let (t0, t1) = (p1, lay.capsule_end);
    let narrow = t1 - 0.35 * g;
    let tm = (t0 + narrow) * 0.5;
    let col = r * 1.06;
    let aft = |m: &Handle<StandardMaterial>, commands: &mut Commands, meshes: &mut Assets<Mesh>| {
        let prof: Vec<(f32, f32)> = (0..=8)
            .map(|i| {
                let a = i as f32 / 8.0 * FRAC_PI_2;
                (waist + (r - waist) * a.cos(), narrow + (t1 - narrow) * a.sin())
            })
            .collect();
        part(commands, lathe(&prof, 48), m, Transform::default(), meshes);
    };
    match f.side {
        0 => part(commands, lathe(&[(r, t0), (col, t0 + 0.08), (col, narrow - 0.08), (r, narrow)], 48), &dark, Transform::default(), meshes),
        1 => {
            part(commands, lathe(&[(r, t0), (r, narrow)], 48), &metal, Transform::default(), meshes);
            band(commands, meshes, &accent, r + 0.02, tm, 0.25 * g);
        }
        2 => part(commands, lathe(&[(r, t0), (col, tm), (r, narrow)], 48), &dark, Transform::default(), meshes),
        3 => {
            part(commands, lathe(&[(r, t0), (r, narrow)], 48), &paint, Transform::default(), meshes);
            for z in [t0 + 0.1, narrow - 0.1] {
                band(commands, meshes, &dark, r + 0.02, z, 0.1);
            }
        }
        4 => part(commands, lathe_flat(&[(r, t0), (col * 1.02, t0 + 0.1), (col * 1.02, narrow - 0.1), (r, narrow)], 6), &dark, Transform::default(), meshes),
        _ => part(commands, lathe(&[(r, t0), (col, t0 + 0.05), (col, tm - 0.05), (r, tm), (col, tm + 0.05), (col, narrow - 0.05), (r, narrow)], 48), &metal, Transform::default(), meshes),
    }
    aft(&paint, commands, meshes);
    let side_n = [4, 4, 4, 6, 6, 4][f.side as usize % 6];
    for i in 0..side_n {
        let a = i as f32 / side_n as f32 * TAU + std::f32::consts::FRAC_PI_4;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        add_quad(commands, root, meshes, &dark, &dark, &flame_mat, &flame_mesh, out * (col + 0.12 * k) + Vec3::Z * tm, out, k, &quads, Nozzles::Side);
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
                // mostly two colours per ship, odd ones in between
                let h = (s as u32).wrapping_mul(2_654_435_761) ^ (j as u32).wrapping_mul(40_503) ^ (f.segments() as u32 * 977 + f.tanks as u32 * 31);
                let h = h ^ (h >> 13);
                let main = (f.segments() * 3 + f.tanks) % CONTAINER_COLOURS.len();
                let second = (main + 2 + f.rod as usize) % CONTAINER_COLOURS.len();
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
                    (&front_mesh, front_m, Transform::from_translation(at - Vec3::Z * (CONTAINER_L * 0.5 + 0.005)).with_rotation(Quat::from_rotation_y(pi))),
                    (&steel_mesh, steel_m, Transform::from_translation(at)),
                ] {
                    let e = commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
                    commands.entity(root).add_child(e);
                }
            }
        }
    }

    // the core, from the rod (or the side thrusters) to the stern: foil
    let (r0, r1) = (lay.spine_end, lay.reactor_end);
    part(commands, lathe(&[(waist, lay.spine_end - 0.15), (core_r, lay.spine_end + 0.1), (core_r, lay.prop_end)], 32), &foil, Transform::default(), meshes);

    // ---- 6. the reactor: short, by design
    let rm = (r0 + r1) * 0.5;
    let rx = r * 0.8;
    let (ra, rb) = (r0 + 0.15 * g, r1 - 0.15 * g);
    match f.reactor {
        0 => {
            // a drum, a band of glowing blue slits round its middle
            part(commands, lathe(&[(core_r, ra), (rx, ra + 0.15), (rx, rb - 0.15), (core_r, rb)], 40), &dark, Transform::default(), meshes);
            for i in 0..12 {
                let a = i as f32 / 12.0 * TAU;
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                part(commands, Mesh::from(Cuboid::new(0.08, 0.03, (rb - ra) * 0.5)), &glow_blue, Transform::from_translation(out * (rx + 0.005) + Vec3::Z * rm).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)), meshes);
            }
        }
        1 => {
            // a drum with a pair of radiator wings
            part(commands, lathe(&[(core_r, ra), (rx, ra + 0.1), (rx, rb - 0.1), (core_r, rb)], 40), &metal, Transform::default(), meshes);
            for s in [1.0f32, -1.0] {
                let reach = r * 1.0;
                part(commands, Mesh::from(Cuboid::new(reach, 0.05, (rb - ra) * 0.85)), &white, Transform::from_xyz(s * (rx + reach * 0.5), 0.0, rm), meshes);
                for i in 1..4 {
                    let x = s * (rx + reach * i as f32 / 4.0);
                    part(commands, Mesh::from(Cuboid::new(0.03, 0.07, (rb - ra) * 0.85)), &dark, Transform::from_xyz(x, 0.0, rm), meshes);
                }
            }
            band(commands, meshes, &glow_blue, rx, rm, 0.06);
        }
        2 => {
            // a ball core in a cage of six struts and two rings
            let br = (rb - ra) * 0.45;
            part(commands, Sphere::new(br.min(rx * 0.9)).mesh().uv(32, 16), &foil, Transform::from_xyz(0.0, 0.0, rm), meshes);
            band(commands, meshes, &glow_amber, br.min(rx * 0.9), rm, 0.05);
            for i in 0..6 {
                let a = i as f32 / 6.0 * TAU;
                let c = Vec3::new(a.cos(), a.sin(), 0.0) * rx;
                let (m, t) = beam(c + Vec3::Z * ra, c + Vec3::Z * rb, 0.05);
                part(commands, m, &dark, t, meshes);
            }
            for z in [ra, rb] {
                part(commands, Mesh::from(Torus::new(rx - 0.05, rx + 0.05)), &accent, Transform::from_xyz(0.0, 0.0, z).with_rotation(along), meshes);
            }
        }
        3 => {
            // cooling fins: a stack of thin discs
            let n = 7;
            for i in 0..n {
                let z = ra + (rb - ra) * (i as f32 + 0.5) / n as f32;
                part(commands, Mesh::from(Cylinder::new(rx, 0.05)), if i % 3 == 1 { &accent } else { &metal }, Transform::from_xyz(0.0, 0.0, z).with_rotation(along), meshes);
            }
            part(commands, lathe(&[(core_r * 1.1, ra), (core_r * 1.1, rb)], 24), &glow_blue, Transform::default(), meshes);
        }
        4 => {
            // six-sided, amber seams glowing between its plates
            part(commands, lathe_flat(&[(core_r, ra), (rx, ra + 0.12), (rx, rb - 0.12), (core_r, rb)], 6), &dark, Transform::default(), meshes);
            for i in 0..6 {
                let a = i as f32 / 6.0 * TAU;
                let c = Vec3::new(a.cos(), a.sin(), 0.0) * (rx + 0.01);
                let (m, t) = beam(c + Vec3::Z * (ra + 0.2), c + Vec3::Z * (rb - 0.2), 0.025);
                part(commands, m, &glow_amber, t, meshes);
            }
            band(commands, meshes, &accent, rx * 0.97, rm, 0.15);
        }
        _ => {
            // a torus round the core, glowing inside, on spokes
            let tr = ((rb - ra) * 0.4).min(rx * 0.35);
            part(commands, Mesh::from(Torus::new(rx - 2.0 * tr, rx)), &paint, Transform::from_xyz(0.0, 0.0, rm).with_rotation(along), meshes);
            part(commands, Mesh::from(Torus::new(rx - 2.0 * tr - 0.02, rx - 2.0 * tr + 0.06)), &glow_blue, Transform::from_xyz(0.0, 0.0, rm).with_rotation(along), meshes);
            for i in 0..4 {
                let a = i as f32 / 4.0 * TAU + std::f32::consts::FRAC_PI_4;
                let out = Vec3::new(a.cos(), a.sin(), 0.0);
                let (m, t) = beam(out * core_r + Vec3::Z * rm, out * (rx - tr) + Vec3::Z * rm, 0.05);
                part(commands, m, &metal, t, meshes);
            }
        }
    }

    // ---- 7. the fuel tanks: rings of them round the core, as many as it
    // carries
    let (e0, e1) = (lay.reactor_end, lay.prop_end);
    let per = f.tanks_per_ring();
    let ring_len = (e1 - e0 - 0.3) / f.tanks.div_ceil(per).max(1) as f32;
    let tr = if f.tank_design == 5 { lay.tank_r * 0.75 } else { lay.tank_r };
    let ring_r = core_r + tr + 0.08;
    for ring in 0..f.tanks.div_ceil(per) {
        let n = (f.tanks - ring * per).min(per);
        let (a0, a1) = (e0 + ring as f32 * ring_len + 0.15, e0 + (ring + 1) as f32 * ring_len - 0.1);
        let zc = (a0 + a1) * 0.5;
        for i in 0..n {
            let a = (i as f32 + 0.5) / per as f32 * TAU + std::f32::consts::FRAC_PI_4 * (ring % 2) as f32;
            let out = Vec3::new(a.cos(), a.sin(), 0.0);
            let c = out * ring_r;
            let drum = |rad: f32, a0: f32, a1: f32| lathe(&[(0.0, a0), (rad * 0.7, a0 + rad * 0.1), (rad, a0 + rad * 0.5), (rad, a1 - rad * 0.5), (rad * 0.7, a1 - rad * 0.1), (0.0, a1)], 28);
            match f.tank_design {
                1 => part(commands, Sphere::new(tr).mesh().uv(28, 14), &white, Transform::from_translation(c + Vec3::Z * zc), meshes),
                2 => part(commands, drum(tr, a0, a1), &foil, Transform::from_translation(c), meshes),
                3 => {
                    part(commands, drum(tr, a0, a1), &paint, Transform::from_translation(c), meshes);
                    for z in [a0 + (a1 - a0) * 0.3, a0 + (a1 - a0) * 0.7] {
                        part(commands, lathe(&[(tr + 0.015, z - 0.06), (tr + 0.015, z + 0.06)], 28), &accent, Transform::from_translation(c), meshes);
                    }
                }
                4 => {
                    part(commands, Sphere::new(tr).mesh().uv(28, 14), &paint, Transform::from_translation(c + Vec3::Z * zc), meshes);
                    for z in [zc - tr, zc + tr] {
                        let side = out.cross(Vec3::Z) * tr;
                        let (m, t) = beam(c + side + Vec3::Z * z, c - side + Vec3::Z * z, 0.03);
                        part(commands, m, &dark, t, meshes);
                    }
                    part(commands, Mesh::from(Torus::new(tr * 0.98, tr * 1.06)), &accent, Transform::from_translation(c + Vec3::Z * zc).with_rotation(along), meshes);
                }
                5 => part(commands, drum(tr, a0, a1), &white, Transform::from_translation(c), meshes),
                _ => part(commands, drum(tr, a0, a1), &paint, Transform::from_translation(c), meshes),
            }
            let (m, t) = beam(out * core_r + Vec3::Z * zc, c + Vec3::Z * zc, 0.07);
            part(commands, m, &metal, t, meshes);
        }
        band(commands, meshes, &accent, core_r, a1 + 0.05, 0.1);
    }
    // the thrust plate
    let plate_r = r * 0.78;
    part(commands, lathe_flat(&[(0.0, e1 - 0.3), (plate_r, e1 - 0.3), (plate_r, e1), (0.0, e1)], 12), &dark, Transform::default(), meshes);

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

    // ---- missile bays: racks in their ports, their rockets lying along
    // the hull (thrown out sideways when they fire)
    for b in 0..marks.bays as usize {
        let (centre, out) = bay_pod(f, b, marks.drones as usize);
        let rack = commands.spawn((Transform::from_translation(centre).with_rotation(rack_turn(out)), Visibility::Inherited)).id();
        commands.entity(root).add_child(rack);
        build_rack(commands, rack, meshes, materials, marks.loaded[b], marks.bays_mk[b.min(5)]);
    }

    // ---- a railgun, on the cabin's top
    if marks.railgun > 0 {
        let (at, out) = railgun_mount(f, marks.railgun);
        // (its up out from the hull, its barrel forward along -Z: out is
        // across the hull's axis, so turning Y onto it leaves Z alone)
        let gun = commands.spawn((Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)), Visibility::Inherited)).id();
        commands.entity(root).add_child(gun);
        build_railgun(commands, gun, meshes, materials, marks.railgun);
    }

    // ---- point defence turrets, in the ports after the bays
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

/// where the first row of ports starts along the port section, m
const PORT_MARGIN_AT: f32 = 0.5;

/// A railgun's mount on ship spec `f`, for a gun of mark `mk`: on top of
/// the cabin's port section (its first row), right over the ship's axis
/// (so from the cockpit its shot runs straight out ahead, under the
/// crosshair), clear of the ports round the sides and keel; its
/// trunnions' middle and the way up.
pub fn railgun_mount(f: &ShipSpec, mk: u8) -> (Vec3, Vec3) {
    let lay = f.layout();
    let r = f.cabin.section_r(f.cabin_r);
    let z = lay.ports_from + PORT_MARGIN_AT + PORT_PITCH * 0.5;
    (Vec3::Y * (r + RAIL_PYLON * rail_scale(mk)) + Vec3::Z * z, Vec3::Y)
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
        4 => 1.5,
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
pub fn build_railgun(commands: &mut Commands, parent: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, raw: u8) {
    // (Vanguard's Lance: a Mk3's three barrels, bigger, ringed with field
    // coils in the faction's colour)
    let raw = raw.max(1);
    let mk = raw.clamp(1, 3);
    let s = rail_scale(raw);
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
    let stripe = mark_material(materials, Kind::Railgun, raw);
    let mut add = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(g).add_child(e);
    };
    let along = Quat::from_rotation_x(FRAC_PI_2);
    let n = mk as usize;
    let gap = 0.24f32;
    if raw > 3 {
        // the field coils round the barrels, ahead of the housing
        for k in 0..5 {
            let z = -0.95 - k as f32 * 0.32;
            let half = gap * (n - 1) as f32 * 0.5 + 0.16;
            add(commands, Mesh::from(Cuboid::new(half * 2.0, 0.3, 0.06)), &stripe, Transform::from_xyz(0.0, 0.0, z));
        }
    }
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
const RACK: (f32, f32, f32) = (0.36, 0.32, 1.6);
/// its rockets: two layers out from the hull this far apart, two side by
/// side this far apart, two end to end at these places along it
const RACK_LAYER: f32 = 0.3;
const RACK_COL: f32 = 0.3;
const RACK_ENDS: [f32; 2] = [-0.78, 0.78];

/// where a rack's tube `k` holds its rocket, in the rack's frame (out +X,
/// across Y, along the hull Z): eight, two side by side in two layers
/// out from the hull at either end, the inner layer first
pub fn rack_slot(k: usize) -> Vec3 {
    let (col, layer, end) = ((k % 2) as f32, ((k / 2) % 2) as f32, (k / 4).min(1));
    Vec3::new((layer - 0.5) * RACK_LAYER, (col - 0.5) * RACK_COL, RACK_ENDS[end])
}

/// A missile bay's rack under `parent`: an open launch rack against the
/// hull (its back at -X): a mounting beam along the hull, frames across
/// at its ends and middle like the rungs of a ladder, rails along its
/// corners, and its rockets hung each on a launch rail of its own, two
/// side by side, two layers out, two end to end, noses forward; those
/// loaded (`loaded`: their marks + 1, 0 for an empty rail).
pub fn build_rack(commands: &mut Commands, parent: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, loaded: [u8; crate::weapons::SLOTS], mk: u8) {
    let mk = mk.max(1);
    let dark = mat(materials, [0.16, 0.17, 0.18], 0.6, 0.45);
    let steel = mat(materials, [0.6, 0.61, 0.63], 0.9, 0.3);
    let band = mark_material(materials, Kind::MissileBay, mk);
    let plate = mat(materials, if mk == 4 { [0.8, 0.82, 0.84] } else { [0.3, 0.31, 0.32] }, 0.5, 0.5);
    let mut add = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(parent).add_child(e);
    };
    let (hx, hy, hz) = RACK;
    // the mounting beam against the hull
    add(commands, Mesh::from(Cuboid::new(0.08, 0.16, hz * 2.0)), &dark, Transform::from_xyz(-hx, 0.0, 0.0));
    // the frames across: at either end and the middle, open rectangles
    for z in [-hz, 0.0, hz] {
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
    for k in 0..crate::weapons::SLOTS {
        let at = rack_slot(k);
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

/// External slot `k` (the drones' first, then the bays', then the
/// turrets') on ship spec `f`: a port on its cabin's port section, in rows
/// of three (starboard, port, keel) from the front; where it sits on the
/// hull, and which way is out.
pub fn hardpoint(f: &ShipSpec, k: usize) -> (Vec3, Vec3) {
    let lay = f.layout();
    let (row, side) = (k / 3, k % 3);
    let a = [0.0, std::f32::consts::PI, -FRAC_PI_2][side];
    let out = Vec3::new(a.cos(), a.sin(), 0.0);
    let z = lay.ports_from + PORT_MARGIN_AT + PORT_PITCH * (row as f32 + 0.5);
    (out * f.cabin.section_r(f.cabin_r) + Vec3::Z * z, out)
}

/// Point defence turret `p` on ship design `f` with `bays` missile bays:
/// the pivot of its head, and which way is out.
pub fn turret_mount(f: &ShipSpec, p: usize, bays: usize, drones: usize) -> (Vec3, Vec3) {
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

/// How a rack in a port facing `out` (across the ship) is turned: round
/// the ship's long axis only, so its rockets always point forward,
/// whichever side it is on.
pub fn rack_turn(out: Vec3) -> Quat {
    Quat::from_rotation_z(out.y.atan2(out.x))
}

/// Missile bay pod `b` on ship design `f` with `drones` drones: its
/// middle, and the way its tubes face (out from the capsule). The bays
/// take the external slots after the drones'.
pub fn bay_pod(f: &ShipSpec, b: usize, drones: usize) -> (Vec3, Vec3) {
    let (at, out) = hardpoint(f, drones + b);
    // (the rack's back against the hull)
    (at + out * (RACK.0 + 0.02), out)
}

/// The player's model follows the ship's attitude and engines.
pub fn sync_player(ship: Res<Ship>, mut root: Single<(&mut Transform, &mut Drives, &mut Visibility), With<ShipModel>>) {
    let (ref mut t, ref mut drives, ref mut vis) = *root;
    // destroyed: gone (its wreck tumbles off in pieces)
    let want = if ship.wrecked.is_some() { Visibility::Hidden } else { Visibility::Inherited };
    if **vis != want {
        **vis = want;
    }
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
