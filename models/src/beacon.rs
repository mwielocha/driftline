//! The navigation beacon: what marks a populated system's jump point. A
//! small, plain spacecraft: a gold-foiled hexagonal bus, a pair of solar
//! wings, a dish, a radiator, thruster quads, whip antennas below and a
//! mast on top carrying a red light that flashes, glowing as a ship's
//! headlamp does (the game flashes it and turns its halo to the camera:
//! `BeaconParts`).

use crate::object_model::{bx, cyl, hex, kit_mats, Kit, M};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;

/// how tall it stands, whips to lamp, m (framing it)
pub const HEIGHT: f32 = 4.6;
/// where its lamp is
pub const LAMP: Vec3 = Vec3::new(0.0, 2.25, 0.0);

/// The beacon's lamp, on its root: what lights up as it flashes (the lit
/// lens, the halo, the light on the craft) and the halo (turned to the
/// camera).
#[derive(Component, Clone)]
pub struct BeaconParts {
    pub lamp: Vec<Entity>,
    pub halo: Entity,
}

/// Build the beacon under `root` (its Y up its mast), and put its
/// `BeaconParts` on the root.
pub fn build(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) {
    let mats = kit_mats(materials, images);
    let mut k = Kit { commands: Some(commands), meshes: Some(meshes), root, mats, shape: None, frames: Vec::new() };
    assemble(&mut k);
    // the lamp: a red lens under a little dome, lit as it flashes, a soft
    // halo round it and its light on the craft (as a headlamp's)
    let glow = materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.15, 0.08), emissive: LinearRgba::rgb(160.0, 14.0, 8.0), unlit: true, ..default() });
    let halo_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.7, 0.22, 0.12),
        base_color_texture: Some(crate::ship_model::halo_image(images)),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    let lens = commands.spawn((Mesh3d(meshes.add(Sphere::new(0.07).mesh().uv(12, 8))), MeshMaterial3d(glow), Transform::from_translation(LAMP), NotShadowCaster, Visibility::Hidden)).id();
    let halo = commands.spawn((Mesh3d(meshes.add(Rectangle::new(0.9, 0.9))), MeshMaterial3d(halo_mat), Transform::from_translation(LAMP), NotShadowCaster, bevy::light::NotShadowReceiver, Visibility::Hidden)).id();
    let light = commands.spawn((PointLight { color: Color::srgb(1.0, 0.12, 0.06), intensity: 70_000.0, range: 8.0, shadow_maps_enabled: false, ..default() }, Transform::from_translation(LAMP + Vec3::Y * 0.1), Visibility::Hidden)).id();
    commands.entity(root).add_children(&[lens, halo, light]);
    commands.entity(root).insert(BeaconParts { lamp: vec![lens, halo, light], halo });
}

/// What the beacon is solid as, for collisions: the spheres its parts
/// fill, in its own frame.
pub fn shape() -> std::sync::Arc<Vec<(Vec3, f32)>> {
    static SHAPE: std::sync::OnceLock<std::sync::Arc<Vec<(Vec3, f32)>>> = std::sync::OnceLock::new();
    SHAPE
        .get_or_init(|| {
            let mut k = Kit { commands: None, meshes: None, root: Entity::PLACEHOLDER, mats: std::array::from_fn(|_| Handle::default()), shape: Some(Vec::new()), frames: Vec::new() };
            assemble(&mut k);
            std::sync::Arc::new(k.shape.unwrap_or_default())
        })
        .clone()
}

/// how far out its parts reach from its middle, m (anything further off
/// can't touch it)
pub fn reach() -> f32 {
    shape().iter().map(|(c, r)| c.length() + r).fold(0.0, f32::max)
}

fn assemble(k: &mut Kit) {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, TAU};
    let up = |y: f32| Transform::from_xyz(0.0, y, 0.0);
    // the bus: a gold-foiled hexagonal drum between grey deck plates, an
    // equipment box on one face, a radiator on the one opposite
    k.p(hex(0.62, 1.1), M::Foil, up(0.0).with_rotation(Quat::from_rotation_y(FRAC_PI_3 * 0.5)));
    for y in [-0.58f32, 0.58] {
        k.p(hex(0.68, 0.06), M::Grey, up(y).with_rotation(Quat::from_rotation_y(FRAC_PI_3 * 0.5)));
    }
    k.p(bx(0.42, 0.5, 0.14), M::White, Transform::from_xyz(0.0, 0.05, 0.58));
    k.p(bx(0.3, 0.06, 0.02), M::Dark, Transform::from_xyz(0.0, 0.22, 0.655));
    k.p(bx(0.62, 0.8, 0.03), M::Radiator, Transform::from_xyz(0.0, 0.0, -0.56));
    // solar wings either side
    k.wing(Vec3::new(0.6, 0.0, 0.0), Vec3::X, 2, 0.75, 0.6, 0.0);
    k.wing(Vec3::new(-0.6, 0.0, 0.0), Vec3::NEG_X, 2, 0.75, 0.6, 0.0);
    // a small dish on a boom, off the equipment box's side
    k.rod(Vec3::new(0.25, -0.3, 0.5), Vec3::new(0.45, -0.55, 0.85), 0.025, M::Grey);
    k.dish_on(Vec3::new(0.45, -0.6, 0.9), Vec3::new(0.3, -0.2, 1.0).normalize(), 0.32);
    // attitude thruster quads at the deck's corners
    for i in 0..4 {
        let a = i as f32 * FRAC_PI_2 + FRAC_PI_2 * 0.5;
        let out = Quat::from_rotation_y(a) * Vec3::X;
        let at = out * 0.6 + Vec3::Y * -0.48;
        k.p(bx(0.1, 0.1, 0.1), M::Dark, Transform::from_translation(at).with_rotation(Quat::from_rotation_y(-a)));
        for d in [Vec3::Y, Vec3::NEG_Y] {
            k.p(Cone { radius: 0.03, height: 0.06 }.into(), M::Grey, Transform::from_translation(at + d * 0.07).with_rotation(Quat::from_rotation_arc(Vec3::Y, -d)));
        }
    }
    // underneath: an engine bell, and whip antennas splayed out
    k.p(cyl(0.18, 0.1), M::Dark, up(-0.66));
    k.p(Cone { radius: 0.14, height: 0.2 }.into(), M::Grey, up(-0.8).with_rotation(Quat::from_rotation_x(std::f32::consts::PI)));
    for i in 0..3 {
        let a = i as f32 / 3.0 * TAU + 0.3;
        let out = Quat::from_rotation_y(a) * Vec3::X;
        let foot = out * 0.4 + Vec3::Y * -0.6;
        k.rod(foot, foot + (out * 0.55 + Vec3::NEG_Y * 1.0).normalize() * 1.6, 0.008, M::White);
    }
    // the mast on top, braced, and the lamp's housing at its tip: a
    // collar and a little dome over the lens
    k.tube(Vec3::new(0.0, 0.6, 0.0), Vec3::Y, 0.035, 1.55, M::White);
    for i in 0..3 {
        let a = i as f32 / 3.0 * TAU;
        let out = Quat::from_rotation_y(a) * Vec3::X;
        k.rod(out * 0.4 + Vec3::Y * 0.6, Vec3::Y * 1.2, 0.01, M::Grey);
    }
    k.p(cyl(0.07, 0.08), M::Dark, up(2.15));
    k.p(Torus::new(0.06, 0.09).into(), M::Grey, up(2.19));
    // a short whip beside the lamp
    k.rod(Vec3::new(0.0, 1.9, 0.0), Vec3::new(0.25, 2.5, 0.0), 0.006, M::White);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// It is small and solid where it is built: up its mast, out along
    /// its wings; nothing of it a big ball.
    #[test]
    fn beacon_solid_as_built() {
        let s = shape();
        assert!(s.len() > 10, "{}", s.len());
        assert!(s.iter().any(|(c, _)| c.y > 1.5), "the mast");
        assert!(s.iter().any(|(c, _)| c.x.abs() > 1.5), "the wings");
        assert!(s.iter().all(|(_, r)| *r < 1.0));
        assert!(reach() < HEIGHT);
    }
}
