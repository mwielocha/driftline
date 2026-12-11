//! A missile's model.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// the nozzle's exit: where along the missile, and its radius
pub const NOZZLE_Z: f32 = 1.5;
pub const NOZZLE_R: f32 = 0.12;

/// Build a missile of type `kind` under `root`: a torpedo some 3 m long,
/// its nose -Z: slim and dark, no fins (nothing to bite on out here), a
/// rounded nose painted in its type's colour with its seeker's window, a
/// thin dark band, a tapered tail and the engine's bell. With `flames`, the
/// attitude puffs (hidden until they fire; its plume: `missile_plume`).
pub fn build_missile(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, kind: usize, flames: bool) {
    // (the nose painted in its type's colour)
    let c = crate::weapons::MISSILES[kind.min(crate::weapons::MISSILES.len() - 1)].colour;
    let tip = materials.add(StandardMaterial { base_color: Color::srgb(c[0], c[1], c[2]), metallic: 0.3, perceptual_roughness: 0.5, ..default() });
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
    let r = 0.14;
    // the nose, rounded (half an ellipsoid), the seeker's window at its tip
    let nose: Vec<(f32, f32)> = (0..=10).map(|k| {
        let a = k as f32 / 10.0 * std::f32::consts::FRAC_PI_2;
        (r * a.sin(), -1.4 - 0.35 * a.cos())
    }).collect();
    add(commands, lathe(&nose[3..], 20), &tip, Transform::default());
    add(commands, lathe(&nose[..=3], 20), &glass, Transform::default());
    // the body, its seams, and the type's band behind the nose
    add(commands, lathe(&[(r, -1.4), (r, 1.0)], 20), &hull, Transform::default());
    for z in [-0.95f32, -0.2, 0.55] {
        add(commands, lathe(&[(r + 0.004, z), (r + 0.004, z + 0.025)], 20), &seam, Transform::default());
    }
    add(commands, lathe(&[(r + 0.005, -1.25), (r + 0.005, -1.17)], 20), &band, Transform::default());
    // the tail, tapering to the engine, and its bell
    add(commands, lathe(&[(r, 1.0), (0.1, 1.25), (0.065, 1.28)], 20), &hull, Transform::default());
    add(commands, lathe(&[(0.06, 1.26), (0.075, 1.33), (0.1, 1.42), (NOZZLE_R, NOZZLE_Z)], 20), &bell, Transform::default());
    // the attitude jets' ports, behind the nose
    for k in 0..4 {
        let a = k as f32 * std::f32::consts::FRAC_PI_2;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        add(commands, Mesh::from(Cylinder::new(0.025, 0.02)), &seam, Transform::from_translation(out * r - Vec3::Z * 0.6).with_rotation(Quat::from_rotation_arc(Vec3::Y, out)));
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
                Transform::from_translation(d * 0.15 - Vec3::Z * 0.6).with_rotation(Quat::from_rotation_arc(Vec3::Z, d)),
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
