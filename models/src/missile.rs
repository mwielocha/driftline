//! A missile's model.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// the nozzle's exit: where along the missile, and its radius
pub const NOZZLE_Z: f32 = 1.5;
pub const NOZZLE_R: f32 = 0.12;

/// Build a torpedo of type `kind` under `root`, some 3 m long, its nose
/// -Z: slim and dark, no fins (nothing to bite on out here), its seeker's
/// window at the tip, a tapered tail and the engine's bell. Each type its
/// own: a Mk1 slim, its nose pointed, one band; a Mk2 thicker, its nose
/// rounded, two bands and a raised collar; a Mk3 thicker still, a blunt
/// nose on a wider warhead section, three bands, two collars and a longer
/// bell. With `flames`, the
/// attitude puffs (hidden until they fire; its plume: `missile_plume`).
pub fn build_missile(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, kind: usize, flames: bool) {
    let hull = materials.add(StandardMaterial { base_color: Color::srgb(0.11, 0.115, 0.125), metallic: 0.65, perceptual_roughness: 0.45, ..default() });
    let seam = materials.add(StandardMaterial { base_color: Color::srgb(0.05, 0.05, 0.055), metallic: 0.5, perceptual_roughness: 0.6, ..default() });
    let band = materials.add(StandardMaterial { base_color: Color::srgb(0.05, 0.05, 0.055), metallic: 0.2, perceptual_roughness: 0.5, ..default() });
    let glass = materials.add(StandardMaterial { base_color: Color::srgb(0.02, 0.03, 0.05), metallic: 0.1, perceptual_roughness: 0.05, reflectance: 1.0, ..default() });
    let bell = materials.add(StandardMaterial {
        base_color: Color::srgb(0.2, 0.19, 0.18),
        metallic: 0.9,
        perceptual_roughness: 0.35,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let mut add = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(root).add_child(e);
    };
    let lathe = crate::ship_model::lathe;
    // by type: how thick, the nose (pointed, rounded, blunt over a swollen
    // warhead), its bands, its collars, its bell
    let mk = kind.min(2);
    let r = [0.09f32, 0.115, 0.14][mk];
    // the nose, its seeker's window at the tip
    let nose: Vec<(f32, f32)> = (0..=10).map(|k| {
        let u = k as f32 / 10.0;
        let a = u * std::f32::consts::FRAC_PI_2;
        match mk {
            // (a cone, slightly rounded)
            0 => (r * u.powf(0.8), -1.75 + 0.45 * u),
            // (half an ellipsoid)
            1 => (r * a.sin(), -1.4 - 0.35 * a.cos()),
            // (a blunt dome, on the warhead's wider section)
            _ => ((r + 0.012) * a.sin(), -1.45 - 0.22 * a.cos()),
        }
    }).collect();
    add(commands, lathe(&nose[3..], 20), &hull, Transform::default());
    add(commands, lathe(&nose[..=3], 20), &glass, Transform::default());
    let nose_end = nose[10].1;
    if mk == 2 {
        // the warhead's section, a shade wider, its seam behind it
        add(commands, lathe(&[(r + 0.012, nose_end), (r + 0.012, -0.75), (r, -0.7)], 24), &hull, Transform::default());
        add(commands, lathe(&[(r + 0.016, -0.78), (r + 0.016, -0.74)], 24), &seam, Transform::default());
        add(commands, lathe(&[(r, -0.7), (r, 1.0)], 24), &hull, Transform::default());
    } else {
        add(commands, lathe(&[(r, nose_end), (r, 1.0)], 20), &hull, Transform::default());
    }
    for z in [-0.95f32, -0.2, 0.55] {
        add(commands, lathe(&[(r + 0.004, z), (r + 0.004, z + 0.025)], 20), &seam, Transform::default());
    }
    // its bands behind the nose, one a mark
    for k in 0..=mk {
        let z = -1.25 + 0.12 * k as f32 + if mk == 2 { 0.12 } else { 0.0 };
        add(commands, lathe(&[(r + 0.014 + 0.005, z), (r + 0.014 + 0.005, z + 0.06)], 20), &band, Transform::default());
    }
    // raised collars: a Mk2's one at its middle, a Mk3's two
    for k in 0..mk {
        let z = 0.05 + 0.35 * k as f32;
        add(commands, lathe(&[(r, z), (r + 0.02, z + 0.02), (r + 0.02, z + 0.08), (r, z + 0.1)], 24), &seam, Transform::default());
    }
    // the tail, tapering to the engine, and its bell (a Mk3's longer)
    let throat = 0.065 * (r / 0.14).max(0.75);
    let bell_from = if mk == 2 { 1.2 } else { 1.26 };
    add(commands, lathe(&[(r, 1.0), (throat * 1.5, bell_from - 0.01), (throat, bell_from + 0.02)], 20), &hull, Transform::default());
    add(commands, lathe(&[(throat * 0.92, bell_from), (throat * 1.15, bell_from + 0.07), (NOZZLE_R * (0.8 + 0.1 * mk as f32), NOZZLE_Z - 0.08), (NOZZLE_R * (0.85 + 0.075 * mk as f32), NOZZLE_Z)], 20), &bell, Transform::default());
    // the attitude jets' ports, behind the nose
    for k in 0..4 {
        let a = k as f32 * std::f32::consts::FRAC_PI_2;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        add(commands, Mesh::from(Cylinder::new(0.02 + 0.005 * mk as f32, 0.02)), &seam, Transform::from_translation(out * r - Vec3::Z * 0.6).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)));
    }
    if !flames {
        return;
    }
    // attitude jets round the body behind the nose, each pushing the nose
    // the other way
    let flame_mat = crate::ship_model::flame_material(materials);
    let puff_mesh = meshes.add(crate::ship_model::puff());
    for d in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
        let e = commands
            .spawn((
                Mesh3d(puff_mesh.clone()),
                MeshMaterial3d(flame_mat.clone()),
                Transform::from_translation(d * (r + 0.01) - Vec3::Z * 0.6).with_rotation(Quat::from_rotation_arc(Vec3::Z, d)),
                Visibility::Hidden,
                NotShadowCaster,
                MissilePuff(root, -d),
            ))
            .id();
        commands.entity(root).add_child(e);
    }
}

/// A flying missile's engine plume: as the main engine's, the glowing
/// disc in its bell and the glow behind it, shown while it burns (the
/// root's `Drives`).
pub fn missile_plume(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) {
    crate::ship_model::add_drive_glow(commands, root, meshes, materials, images, Vec3::Z * NOZZLE_Z, NOZZLE_R);
}

/// an attitude puff: its owner and which way it pushes the nose
#[derive(Component)]
pub struct MissilePuff(pub Entity, pub Vec3);
