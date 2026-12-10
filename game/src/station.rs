//! The stations in the system: spawned where they orbit, their solar
//! wings turned to the star and their lights flashing (the models:
//! models::station).

pub use models::station::*;
use crate::player::SimClock;
use crate::world::SystemModel;
use bevy::prelude::*;

/// The docking ports and solid shape of the station built from `seed`.
#[cfg(test)]
pub fn layout(seed: u64, size: f32) -> (Vec<DockPort>, StationShape) {
    let b = Builder::build(seed, size);
    (b.ports.clone(), b.shape())
}

/// Spawn station `index` of the system, built from `seed`.
#[allow(clippy::too_many_arguments)]
pub fn spawn(
    commands: &mut Commands,
    index: usize,
    seed: u64,
    size: f32,
    shipyard: bool,
    owner: Option<u8>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) -> (Vec<DockPort>, StationShape) {
    let (root, ports, shape) = build(commands, seed, size, shipyard, meshes, materials, images);
    decal(commands, root, &shape, owner, meshes, materials, images);
    commands.entity(root).insert((crate::world::BodyVisual(index), crate::world::SystemEntity, StationRoot));
    (ports, shape)
}

/// Turn the solar wings to face the star, and flash the lights.
pub fn animate(
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    time: Res<Time>,
    roots: Query<(&Transform, &crate::world::BodyVisual), (With<StationRoot>, Without<SolarWing>)>,
    mut wings: Query<(&SolarWing, &ChildOf, &mut Transform)>,
    mut lights: Query<(&Blink, &mut Visibility)>,
) {
    // each station's wings, turned to the star from where it is
    for (w, parent, mut t) in wings.iter_mut() {
        let Ok((rt, bv)) = roots.get(parent.parent()) else { continue };
        let p = model.state(bv.0, clock.t).0;
        let sun = (-p).normalize_or_zero().as_vec3();
        if let Some(r) = wing_rotation(w.base, w.axis, rt.rotation.inverse() * sun) {
            t.rotation = r;
        }
    }
    let now = time.elapsed_secs();
    for (b, mut vis) in lights.iter_mut() {
        let f = (now / b.period + b.phase).fract();
        *vis = if f < b.duty { Visibility::Inherited } else { Visibility::Hidden };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stations differ from seed to seed, and none comes out bare.
    #[test]
    fn stations_vary() {
        let mut shapes = std::collections::HashSet::new();
        for seed in 0..200u64 {
            let size = (seed % 11) as f32 / 10.0;
            let b = Builder::build(seed, size);
            assert!(b.modules >= 2, "seed {seed}: {} modules", b.modules);
            assert!(!b.ports.is_empty(), "seed {seed}: no docking port");
            shapes.insert((b.modules, b.wings.len(), b.lights.len(), b.claimed.len()));
        }
        assert!(shapes.len() > 50, "only {} different layouts", shapes.len());
    }

    /// Most stations have a bit of bare hull for their owner's tag.
    #[test]
    fn stations_have_a_tag_spot() {
        let (mut found, mut all) = (0, 0);
        for seed in 0..200u64 {
            let b = Builder::build(seed * 7919, (seed % 10) as f32 / 10.0);
            all += 1;
            found += b.tag_spot().is_some() as usize;
        }
        assert!(found * 10 >= all * 9, "{found} of {all}");
    }

}
