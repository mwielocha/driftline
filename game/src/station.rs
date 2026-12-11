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

/// how near the player's ship turns a port's floodlights on, m
const LAMP_REACH: f64 = 180.0;
/// what the floodlights light a ship with, lux (as the headlights do: a
/// little dimmer)
const LAMP_LUX: f32 = 700.0;
/// how fast the clamps swing, rad/s: in, and back out
const CLAMP_IN: f32 = 0.45;
const CLAMP_OUT: f32 = 1.2;

/// How far in a clamp swings to rest its pad on ship `class`'s nose,
/// docked at a port of scale `s` (its probe at the port's face): the
/// nose taken as half an ellipsoid (as round as any of the cabins, or
/// rounder: the pad stops short rather than sinks in).
pub fn clamp_shut(class: usize, s: f32) -> f32 {
    let c = &crate::ships::CLASSES[class];
    let crate::ships::Design::Modular(spec) = &c.design;
    let r = spec.cabin_r;
    let len = spec.cabin.nose_len(r);
    let probe = (c.nose as f32 - c.length * 0.5).max(0.0);
    let hull = |behind: f32| -> f32 {
        let u = ((behind - probe) / len).clamp(0.0, 1.0);
        r * (2.0 * u - u * u).sqrt()
    };
    let mut a = CLAMP_OPEN;
    while a > -1.2 {
        let next = a - 0.01;
        let tip_r = CLAMP_HINGE_R * s + CLAMP_LEN * next.sin();
        let tip_z = CLAMP_HINGE_Z * s + CLAMP_LEN * next.cos() - 1.32 * s;
        // (the pad's inner face, and its near and far edges along the hull)
        let inner = tip_r - CLAMP_PAD * next.cos();
        let touch = hull(tip_z).max(hull(tip_z - 0.34)) + 0.04;
        if inner < touch {
            break;
        }
        a = next;
    }
    a
}

/// The docking ports' gear: each port's clamps swing in on a ship docked
/// there (the player's, or one of the traffic's), and out again when it
/// goes; its floodlights come on with the player's ship near, in front of
/// it, bright enough to light it and no brighter (as the headlights).
#[allow(clippy::too_many_arguments)]
pub fn port_gear(
    mut commands: Commands,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    time: Res<Time>,
    ship: Res<crate::player::Ship>,
    fleet: Res<crate::npc::Fleet>,
    roots: Query<&crate::world::BodyVisual, With<StationRoot>>,
    gears: Query<(&PortGear, &ChildOf, &Children)>,
    mut clamps: Query<(&mut Clamp, &mut Transform)>,
    mut lamps: Query<(&mut SpotLight, &mut Visibility, Has<bevy::camera::visibility::RenderLayers>), With<PortLamp>>,
) {
    let t = clock.t;
    let dt = time.delta_secs();
    for (g, parent, kids) in gears.iter() {
        let Ok(bv) = roots.get(parent.parent()) else { continue };
        let st = bv.0;
        if model.dock(st).ports.len() <= g.port {
            continue;
        }
        let player_here = ship.docked && ship.station == st && ship.port == Some(g.port);
        let class = if player_here {
            Some(ship.class)
        } else {
            model.dock(st).occupied.get(g.port).copied().flatten().filter(|&id| fleet.is_docked(id)).and_then(|id| fleet.npc(id)).map(|n| n.class)
        };
        let want = class.map_or(CLAMP_OPEN, |c| clamp_shut(c, g.scale));
        // the lamps: the player's ship in front of the port, near
        let (face, dir) = model.port_frame(st, g.port, t);
        let rel = ship.pos - face;
        let near = ship.wrecked.is_none() && rel.length() < LAMP_REACH && rel.dot(dir) > -1.0 && model.bodies[st].kind == crate::world::BodyKind::Station;
        // (lit for the ship's middle, its nose a few metres nearer)
        let d = (rel.length() as f32).max(4.0);
        let power = LAMP_LUX * 4.0 * std::f32::consts::PI * d * d;
        for &k in kids {
            if let Ok((mut c, mut tr)) = clamps.get_mut(k) {
                if (c.angle - want).abs() > 1e-4 {
                    let step = if want < c.angle { CLAMP_IN } else { CLAMP_OUT } * dt;
                    c.angle += (want - c.angle).clamp(-step, step);
                    tr.rotation = c.base * Quat::from_rotation_y(c.angle);
                }
            } else if let Ok((mut spot, mut vis, layered)) = lamps.get_mut(k) {
                let v = if near { Visibility::Inherited } else { Visibility::Hidden };
                if *vis != v {
                    *vis = v;
                }
                if !layered {
                    // (they light the player's own ship too)
                    commands.entity(k).insert(bevy::camera::visibility::RenderLayers::from_layers(&[0, crate::camera::OWN_SHIP_LAYER]));
                }
                if near && (spot.intensity - power).abs() > power * 0.02 {
                    spot.intensity = power;
                }
            }
        }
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

    /// The clamps swing in on every class's nose, from open, and stop on
    /// it (in, but not past the axis).
    #[test]
    fn clamps_close_on_every_ship() {
        for c in 0..crate::ships::CLASSES.len() {
            for s in [1.0, 1.6] {
                let a = clamp_shut(c, s);
                assert!(a < CLAMP_OPEN - 0.3 && a > -1.1, "{} at {s}: {a}", crate::ships::CLASSES[c].name);
            }
        }
    }

}
