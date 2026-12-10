//! A missile's model.

use bevy::light::NotShadowCaster;
use crate::weapons::MISSILES;
use bevy::prelude::*;

/// Build a missile of type `kind` under `root`: about 3 m long, its nose
/// -Z. With `flames`, its engine's plume and the attitude puffs (hidden
/// until they fire).
pub fn build_missile(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, kind: usize, flames: bool) {
    let c = MISSILES[kind].colour;
    let white = materials.add(StandardMaterial { base_color: Color::srgb(0.9, 0.9, 0.88), metallic: 0.3, perceptual_roughness: 0.5, ..default() });
    let band = materials.add(StandardMaterial { base_color: Color::srgb(c[0], c[1], c[2]), metallic: 0.2, perceptual_roughness: 0.5, ..default() });
    let dark = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.15, 0.16),
        metallic: 0.8,
        perceptual_roughness: 0.4,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let mut add = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(root).add_child(e);
    };
    // body, nose cone, the type's bands, the nozzle
    add(commands, crate::ship_model::lathe(&[(0.0, -1.75), (0.08, -1.6), (0.15, -1.35), (0.17, -1.15)], 20), &band, Transform::default());
    add(commands, crate::ship_model::lathe(&[(0.17, -1.15), (0.17, 1.2)], 20), &white, Transform::default());
    for z in [-0.9f32, 0.7] {
        add(commands, crate::ship_model::lathe(&[(0.175, z), (0.175, z + 0.12)], 20), &band, Transform::default());
    }
    add(commands, crate::ship_model::lathe(&[(0.12, 1.2), (0.1, 1.3), (0.16, 1.5)], 16), &dark, Transform::default());
    // four fins at the tail, four small ones behind the nose
    for k in 0..4 {
        let a = k as f32 * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
        let out = Vec3::new(a.cos(), a.sin(), 0.0);
        let face = Quat::from_rotation_z(a);
        add(commands, Mesh::from(Cuboid::new(0.32, 0.02, 0.5)), &white, Transform::from_translation(out * 0.32 + Vec3::Z * 0.95).with_rotation(face));
        add(commands, Mesh::from(Cuboid::new(0.14, 0.02, 0.25)), &band, Transform::from_translation(out * 0.24 - Vec3::Z * 0.85).with_rotation(face));
    }
    if !flames {
        return;
    }
    let flame_mesh = meshes.add(crate::ship_model::flame(true));
    let flame_mat = crate::ship_model::flame_material(materials);
    let e = commands
        .spawn((
            Mesh3d(flame_mesh.clone()),
            MeshMaterial3d(flame_mat.clone()),
            Transform::from_xyz(0.0, 0.0, 1.45),
            Visibility::Hidden,
            NotShadowCaster,
            MissilePlume(root),
        ))
        .id();
    commands.entity(root).add_child(e);
    // attitude jets round the body behind the nose, each pushing the nose
    // the other way
    let puff_mesh = meshes.add(crate::ship_model::puff());
    for d in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
        let e = commands
            .spawn((
                Mesh3d(puff_mesh.clone()),
                MeshMaterial3d(flame_mat.clone()),
                Transform::from_translation(d * 0.19 - Vec3::Z * 0.6).with_rotation(Quat::from_rotation_arc(Vec3::Z, d)),
                Visibility::Hidden,
                NotShadowCaster,
                MissilePuff(root, -d),
            ))
            .id();
        commands.entity(root).add_child(e);
    }
}

#[derive(Component)]
pub struct MissilePlume(pub Entity);
/// an attitude puff: its owner and which way it pushes the nose
#[derive(Component)]
pub struct MissilePuff(pub Entity, pub Vec3);
