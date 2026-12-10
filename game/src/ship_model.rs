//! The player's ship's model: built and rebuilt as it is fitted and
//! loaded, its lamps, drives and turrets animated (the parts: models).

pub use models::ship_model::*;
use crate::player::{Ship, ShipCamera};
use crate::ships::CLASSES;
use bevy::prelude::*;


/// The player's headlamps glow while the headlights are on.
pub fn head_lamps(ship: Res<Ship>, own: Query<Entity, With<ShipModel>>, roots: Query<&GlobalTransform, Without<HeadLamp>>, mut lamps: Query<(&HeadLamp, &mut Visibility, Option<&LampHalo>, &mut Transform)>, camera: Query<&GlobalTransform, (With<crate::player::ShipCamera>, Without<HeadLamp>)>) {
    let Ok(own) = own.single() else { return };
    let cam = camera.single().ok().map(|c| c.rotation());
    for (l, mut v, halo, mut tr) in lamps.iter_mut() {
        let want = if l.0 == own && ship.lights && ship.wrecked.is_none() { Visibility::Inherited } else { Visibility::Hidden };
        if *v != want {
            *v = want;
        }
        // (the halo face on to the camera)
        // (it hangs off the model's root)
        if let (Some(_), Some(cam), true, Ok(root)) = (halo, cam, want == Visibility::Inherited, roots.get(l.0)) {
            tr.rotation = root.rotation().inverse() * cam;
        }
    }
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
    let marks = crate::ship_model::ship_marks(&ship);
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
        // (even a small correction shows: half size at the least)
        if s > 0.03 {
            *vis = Visibility::Inherited;
            t.scale = Vec3::splat(p.size * s.sqrt().max(0.5) * flicker);
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

/// the player's ship as it is: its modules, and the rockets in its racks
pub fn ship_marks(ship: &Ship) -> Marks {
    let mut m = Marks::of(&ship.fit);
    for (b, bay) in ship.bays.iter().enumerate() {
        for (k, t) in bay.iter().enumerate() {
            m.loaded[b][k] = t.map_or(0, |x| x + 1);
        }
    }
    m
}

