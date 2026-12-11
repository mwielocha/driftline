//! Faction decals: a faction's logo on a ship's hull, a station's.

use crate::factions::{FACTIONS, N_FACTIONS, graffiti};
use bevy::prelude::*;

pub fn decal_material(materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, f: u8) -> Handle<StandardMaterial> {
    let mut made = DECALS.lock().unwrap();
    if made.len() < N_FACTIONS {
        made.resize(N_FACTIONS, None);
    }
    if let Some(h) = made[f as usize].as_ref().filter(|h| materials.contains(h.id())) {
        return h.clone();
    }
    let c = FACTIONS[f as usize].colour;
    // paint: matt, a touch lit so it reads in a hull's shadow
    let h = materials.add(StandardMaterial {
        base_color: Color::srgb(c[0], c[1], c[2]),
        base_color_texture: Some(images.add(graffiti(f as usize))),
        alpha_mode: AlphaMode::Blend,
        emissive: LinearRgba::rgb(c[0] * 0.12, c[1] * 0.12, c[2] * 0.12),
        perceptual_roughness: 0.9,
        cull_mode: None,
        ..default()
    });
    made[f as usize] = Some(h.clone());
    h
}

/// A patch of a cylinder's side (radius `r`, round Z), `w` wide round it
/// and `h` long, centred on +Y, facing out: a decal on a round hull.
pub fn curved_patch(r: f32, w: f32, h: f32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let n = 10;
    let span = w / r;
    let (mut pos, mut nrm, mut uv, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let a = (u - 0.5) * span;
        let out = Vec3::new(a.sin(), a.cos(), 0.0);
        for (v, z) in [(0.0f32, -h * 0.5), (1.0, h * 0.5)] {
            pos.push((out * r + Vec3::Z * z).to_array());
            nrm.push(out.to_array());
            uv.push([u, v]);
        }
    }
    for i in 0..n as u32 {
        let b = i * 2;
        idx.extend([b, b + 2, b + 1, b + 1, b + 2, b + 3]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

/// A ship of faction `f`'s logo, under its model `root`: on top of its
/// cabin's port section (its ports are at the sides and the keel),
/// wrapped round the hull.
pub fn ship_decal(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, class: usize, f: u8) {
    let spec = crate::ships::CLASSES[class].spec();
    let lay = spec.layout();
    let r = spec.cabin.section_r(spec.cabin_r);
    let len = lay.ports_to - lay.ports_from;
    // (small enough to sit in the gap between the slots round it)
    let size = (r * 0.8).min(len * 0.8);
    let m = decal_material(materials, images, f);
    // the slots stand round the body at 0, 45, 90, 135, 180 and 270
    // degrees (ship_model::slot_angle): the tag goes on the bare plating
    // between 270 and 360, down one flank, clear of them all
    let at = -std::f32::consts::FRAC_PI_4;
    let e = commands
        .spawn((
            Mesh3d(meshes.add(curved_patch(r + 0.03, size, size))),
            MeshMaterial3d(m),
            // (the patch is centred on +Y: turned round to the gap)
            Transform::from_xyz(0.0, 0.0, (lay.ports_from + lay.ports_to) * 0.5).with_rotation(Quat::from_rotation_z(at - std::f32::consts::FRAC_PI_2)),
            bevy::light::NotShadowCaster,
        ))
        .id();
    commands.entity(root).add_child(e);
}

/// A station of faction `f`'s tag: sprayed on a module's hull (radius
/// `r`) where `at` puts it, `size` across.
#[allow(clippy::too_many_arguments)]
pub fn station_decal(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, f: u8, at: Transform, r: f32, size: f32) {
    let m = decal_material(materials, images, f);
    let e = commands.spawn((Mesh3d(meshes.add(curved_patch(r, size, size))), MeshMaterial3d(m), at, bevy::light::NotShadowCaster)).id();
    commands.entity(root).add_child(e);
}

/// A logo's material: the faction's colour, its lines painted on.
/// (made once a faction, and shared)
pub static DECALS: std::sync::Mutex<Vec<Option<Handle<StandardMaterial>>>> = std::sync::Mutex::new(Vec::new());
