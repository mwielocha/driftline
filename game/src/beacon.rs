//! The navigation beacon: a populated system's jump point made solid (the
//! point ships come out of a jump round, player::arrival_point). A small
//! spacecraft standing on the point, going round the star with it, its
//! mast up off the system's plane, a red light flashing at its tip
//! (glowing as a headlamp does). Named on screen like the objects in
//! space; ships bounce off it (collide.rs). The empty systems have none.

pub use models::beacon::*;
use crate::player::{Ship, SimClock};
use crate::world::{SystemEntity, SystemModel};
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;

/// how often its light flashes, s, and how long each flash
const FLASH_EVERY: f32 = 1.5;
const FLASH_FOR: f32 = 0.2;

/// The system's beacon (on its root): which system, its label on screen.
#[derive(Component)]
pub struct NavBeacon {
    pub sys: usize,
    label: Entity,
}

#[derive(Component)]
pub struct BeaconLabel;

/// whether the system `model` is of has a beacon: one with stations
pub fn has_beacon(model: &SystemModel) -> bool {
    model.hub.is_some()
}

/// Where the beacon of the system `model` is of is at `t`, how it moves,
/// and how it lies (its mast up off the system's plane, facing the star).
pub fn state(model: &SystemModel, t: f64) -> (DVec3, DVec3, DQuat) {
    let (p, v) = crate::player::arrival_point(model, t);
    let up = p.cross(v).normalize_or(DVec3::Y);
    let to_star = (-p).normalize_or(DVec3::NEG_Z);
    let x = up.cross(-to_star).normalize_or(DVec3::X);
    let z = x.cross(up);
    (p, v, DQuat::from_mat3(&bevy::math::DMat3::from_cols(x, up, z)).normalize())
}

/// Keep the beacon of the system there: built on coming into a populated
/// system (the old one goes with the old system's things, or here).
#[allow(clippy::too_many_arguments)]
pub fn spawn(
    mut commands: Commands,
    model: Res<SystemModel>,
    beacons: Query<(Entity, &NavBeacon)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    hud: Single<Entity, With<crate::hud::HudRoot>>,
    labels: Query<Entity, With<BeaconLabel>>,
) {
    let mut have = false;
    for (e, b) in beacons.iter() {
        if b.sys == model.index && has_beacon(&model) {
            have = true;
        } else {
            commands.entity(e).despawn();
            commands.entity(b.label).despawn();
        }
    }
    if have {
        return;
    }
    // (labels left by a beacon gone with its system)
    for e in labels.iter() {
        commands.entity(e).despawn();
    }
    if !has_beacon(&model) {
        return;
    }
    let root = commands.spawn((Transform::default(), Visibility::Hidden, SystemEntity)).id();
    build(&mut commands, root, &mut meshes, &mut materials, &mut images);
    let label = commands
        .spawn((Text::new(""), TextFont::from_font_size(12.0), TextColor(Color::srgb(0.85, 0.75, 1.0)), Node { position_type: PositionType::Absolute, display: Display::None, ..default() }, BeaconLabel))
        .id();
    commands.entity(*hud).add_child(label);
    commands.entity(root).insert(NavBeacon { sys: model.index, label });
}

/// Put the beacon where its point is, and its name on screen.
#[allow(clippy::type_complexity)]
pub fn place(
    (model, galaxy): (Res<SystemModel>, Res<crate::galaxy::Galaxy>),
    clock: Res<SimClock>,
    ship: Res<Ship>,
    mut roots: Query<(&NavBeacon, &mut Transform, &mut Visibility)>,
    mut labels: Query<(&mut Text, &mut Node, &mut TextColor), With<BeaconLabel>>,
    camera: Single<(&Camera, &GlobalTransform), With<crate::player::ShipCamera>>,
) {
    let (cam, cam_gt) = *camera;
    for (b, mut tr, mut vis) in roots.iter_mut() {
        if b.sys != model.index {
            continue;
        }
        let (pos, _, rot) = state(&model, clock.t);
        let rel = (pos - ship.pos).as_vec3();
        tr.translation = rel;
        tr.rotation = rot.as_quat();
        *vis = Visibility::Inherited;
        if let Ok((mut text, mut node, mut colour)) = labels.get_mut(b.label) {
            colour.0 = Color::srgb(0.85, 0.75, 1.0);
            match crate::camera::to_viewport(cam, cam_gt, rel) {
                // (charted, as the bodies are: named wherever it is)
                Ok(v) if (rel - cam_gt.translation()).dot(cam_gt.forward().as_vec3()) > 0.0 => {
                    node.display = Display::Flex;
                    node.left = Val::Px(v.x + 10.0);
                    node.top = Val::Px(v.y + 6.0);
                    text.0 = format!("{} navigation beacon  {}", galaxy.systems[model.index].name, crate::hud::fmt_dist((pos - ship.pos).length()));
                }
                _ => node.display = Display::None,
            }
        }
    }
}

/// Flash the beacons' lights, their halos turned to the camera (in the
/// game and the gallery alike).
pub fn animate(
    time: Res<Time>,
    beacons: Query<(&BeaconParts, &GlobalTransform)>,
    mut parts: Query<(&mut Transform, &mut Visibility)>,
    camera: Query<&GlobalTransform, (With<crate::player::ShipCamera>, Without<BeaconParts>)>,
) {
    let on = (time.elapsed_secs() / FLASH_EVERY).fract() * FLASH_EVERY < FLASH_FOR;
    let cam = camera.single().ok().map(|c| c.rotation());
    for (b, gt) in beacons.iter() {
        for &e in &b.lamp {
            if let Ok((_, mut v)) = parts.get_mut(e) {
                *v = if on { Visibility::Inherited } else { Visibility::Hidden };
            }
        }
        if let (Some(cam), Ok((mut tr, _))) = (cam, parts.get_mut(b.halo)) {
            tr.rotation = gt.rotation().inverse() * cam;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The beacon stands on the jump point, upright off the system's
    /// plane, in the populated systems only; and a ship coming out of a
    /// jump comes out clear of it.
    #[test]
    fn beacon_on_the_jump_point() {
        let g = crate::galaxy::generate_galaxy(crate::galaxy::GALAXY_SEED);
        let mut with = 0;
        for i in 0..g.systems.len().min(40) {
            let m = SystemModel::new(&g, i);
            assert_eq!(has_beacon(&m), !m.info.stations.is_empty());
            if !has_beacon(&m) {
                continue;
            }
            with += 1;
            let (p, v, rot) = state(&m, 1000.0);
            assert!((p - crate::player::arrival_point(&m, 1000.0).0).length() < 1e-6);
            assert!((rot.length() - 1.0).abs() < 1e-9);
            assert!((rot * DVec3::Y).dot(p.cross(v).normalize()) > 0.999);
            for seed in 0..20 {
                let (at, _) = crate::player::arrival_spot(&m, 1000.0, seed);
                assert!((at - p).length() > reach() as f64 * 10.0);
            }
        }
        assert!(with > 0);
    }
}
