//! The target view: a HUD window showing whatever is targeted (a planet,
//! moon, asteroid, the star, the station, a ship, the drone),
//! rendered by a camera of its own into an image. It needs a targeting
//! computer (modules.rs): without one the window says so.
//!
//! Close by, the camera orbits the target: drag in the window to turn
//! round it, scroll to zoom; it starts on the side lit by the star, toward
//! the ship. Far off it looks from the ship instead, a telescope zoomed to
//! fit the target: everything is drawn relative to the ship, and a camera
//! sent hundreds of millions of km away would run out of precision.
//!
//! A ship or a man-made object far off (over a thousand times its size)
//! is drawn by a stand-in instead: a copy of its model at the view's own
//! origin, in a layer of its own, turned as it is and lit as the star
//! lights it; out there its own model's points would be placed only to
//! a few metres, and a small one would fall apart into a few triangles.

use crate::camera::OWN_SHIP_LAYER;
use crate::hud_window::{HudWindow, Win};
use crate::npc::Fleet;
use crate::player::{Ship, SimClock};
use crate::world::{BodyKind, SystemModel};
use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::input::mouse::MouseScrollUnit;
use bevy::math::DVec3;
use bevy::picking::events::{PointerDrag, PointerScroll};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};

/// the orbiting camera's field of view, rad
const FOV: f32 = 0.6;
/// beyond this (target distance plus the orbit's), the telescope, m
const ORBIT_LIMIT: f64 = 1.0e8;
/// The telescope needs its target this big for its distance (across over
/// distance): positions relative to the ship are only good to about one
/// part in ten million, so a small rock an AU away would come out as a few
/// jagged points.
const RESOLVABLE: f64 = 1.0e-5;
/// drag: radians per pixel
const DRAG_TURN: f32 = 0.008;
/// the stand-in's layer, and how far off (in its sizes) a target is drawn
/// by one
pub const PROXY_LAYER: usize = 13;
const PROXY_BEYOND: f64 = 1000.0;

/// The stand-in's root (for ship or object `0`), and its lights (copying
/// the star lights).
#[derive(Component)]
pub struct ProxyRoot(u32);
#[derive(Component)]
pub struct ProxyLight(usize);

/// whether the target (`id`, `rel` off, `size` across) is drawn by a
/// stand-in
fn proxied(id: Option<u32>, rel: DVec3, size: f32) -> bool {
    let Some(id) = id else { return false };
    let kind_ok = crate::objects::is_object(id) || !(crate::player::is_drone(id) || crate::weapons::is_crate(id) || crate::weapons::is_missile(id));
    kind_ok && rel.length() > size as f64 * PROXY_BEYOND && (size as f64 / rel.length() >= RESOLVABLE || rel.length() <= ORBIT_LIMIT)
}

/// Keep the stand-in for the target there is one for (built once, turned
/// as the target is each frame), its lights as the star's; gone when
/// there is none.
#[allow(clippy::too_many_arguments)]
pub fn proxy(
    mut commands: Commands,
    ship: Res<Ship>,
    model: Res<SystemModel>,
    fleet: Res<Fleet>,
    clock: Res<SimClock>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut roots: Query<(Entity, &ProxyRoot, &mut Transform)>,
    stars: Query<(&crate::world::StarLight, &Transform, &DirectionalLight), (Without<ProxyRoot>, Without<ProxyLight>)>,
    mut lights: Query<(&ProxyLight, &mut Transform, &mut DirectionalLight), (Without<ProxyRoot>, Without<crate::world::StarLight>)>,
) {
    let want = target(&ship, &model, &fleet, clock.t).filter(|&(_, rel, _, size)| proxied(ship.target_ship, rel, size)).and_then(|(_, _, rot, _)| Some((ship.target_ship?, rot.unwrap_or_default())));
    let mut have = false;
    for (e, r, mut tr) in roots.iter_mut() {
        match want {
            Some((id, rot)) if id == r.0 => {
                tr.rotation = rot;
                have = true;
            }
            _ => commands.entity(e).despawn(),
        }
    }
    if let (Some((id, rot)), false) = (want, have) {
        let root = commands.spawn((Transform::from_rotation(rot), Visibility::Inherited, ProxyRoot(id), bevy::app::Propagate(RenderLayers::layer(PROXY_LAYER)))).id();
        if let Some(o) = ship.objects.iter().find(|o| o.id == id) {
            crate::objects::build(&mut commands, root, &mut meshes, &mut materials, &mut images, o.kind, id);
        } else if let Some(n) = fleet.npc(id) {
            let shown = crate::ships::CLASSES[n.class].containers_loaded(n.cargo.iter().sum());
            crate::ship_model::build_ship(&mut commands, root, &mut meshes, &mut materials, &mut images, n.class, shown, n.arms.marks(n.class));
            if let Some(f) = n.faction {
                crate::factions::ship_decal(&mut commands, root, &mut meshes, &mut materials, &mut images, n.class, f);
            }
        }
    }
    // its lights: the star's, from the same way
    if lights.is_empty() {
        for k in 0..2 {
            commands.spawn((DirectionalLight { illuminance: 0.0, ..default() }, Transform::default(), RenderLayers::layer(PROXY_LAYER), ProxyLight(k)));
        }
    }
    for (pl, mut tr, mut light) in lights.iter_mut() {
        if let Some((_, st, sl)) = stars.iter().find(|(s, _, _)| s.0 == pl.0) {
            tr.rotation = st.rotation;
            light.illuminance = sl.illuminance;
            light.color = sl.color;
        }
    }
}

/// The image the view is drawn into, for the window.
#[derive(Resource)]
pub struct TargetViewImage(pub Handle<Image>);

#[derive(Component)]
pub struct TargetViewCamera;
/// the window's picture, and its caption
#[derive(Component)]
pub struct TargetViewPicture;
#[derive(Component)]
pub struct TargetViewCaption;

/// the static over the picture, and the NO SIGNAL over that
#[derive(Component)]
pub struct StaticOverlay;
#[derive(Component)]
pub struct NoSignal;

/// Frames of a screen's static (snow and a band or two rolling through),
/// shown one after another.
#[derive(Resource)]
pub struct StaticFrames(Vec<Handle<Image>>);

/// how many frames of static, and their size, px
const STATIC_FRAMES: usize = 6;
const STATIC_W: u32 = 160;
const STATIC_H: u32 = 90;

/// One frame of static: grey snow, a little brighter in a band or two,
/// faint scan lines.
fn static_frame(seed: u64) -> Image {
    use bevy::image::{ImageSampler, ImageSamplerDescriptor, ImageFilterMode};
    let mut rng = crate::rng::Rng::new(seed);
    let band = rng.range(0.0, STATIC_H as f64) as u32;
    let mut px = vec![0u8; (STATIC_W * STATIC_H * 4) as usize];
    for y in 0..STATIC_H {
        let lift = if (y as i64 - band as i64).abs() < 6 { 0.25 } else { 0.0 };
        let line = if y % 2 == 0 { 1.0 } else { 0.8 };
        for x in 0..STATIC_W {
            let v = ((rng.f64() as f32 * 0.85 + lift) * line).clamp(0.0, 1.0);
            let c = (v * 255.0) as u8;
            let i = ((y * STATIC_W + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[c, c, c, 255]);
        }
    }
    let mut img = Image::new(Extent3d { width: STATIC_W, height: STATIC_H, depth_or_array_layers: 1 }, bevy::render::render_resource::TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, bevy::asset::RenderAssetUsages::default());
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { mag_filter: ImageFilterMode::Nearest, min_filter: ImageFilterMode::Nearest, ..default() });
    img
}

/// The screen as the targeting computer leaves it: without one (none
/// fitted, or wrecked) NO SIGNAL; damaged, static over the picture, the
/// more the worse it is (all static at a quarter whole or less), with
/// now and then a burst of it all.
pub fn interference(
    ship: Res<Ship>,
    time: Res<Time>,
    frames: Res<StaticFrames>,
    mut overlay: Single<&mut ImageNode, (With<StaticOverlay>, Without<TargetViewPicture>)>,
    mut no_signal: Single<&mut Node, With<NoSignal>>,
    mut tick: Local<(u32, f32)>,
) {
    use crate::modules::Kind;
    let fitted = ship.fit.has(Kind::Targeting);
    let h = if fitted { ship.health.of(Kind::Targeting, 0) } else { 0.0 };
    let dead = !fitted || h <= 0.0;
    let want = if dead { Display::Flex } else { Display::None };
    if no_signal.display != want {
        no_signal.display = want;
    }
    // (a new frame of snow some 20 times a second, and a burst's chance)
    let now = time.elapsed_secs();
    let fresh = now - tick.1 > 0.05;
    if fresh {
        tick.1 = now;
        tick.0 = tick.0.wrapping_add(1 + (now * 997.0) as u32 % 3);
    }
    let amount = if !fitted {
        0.0
    } else if dead {
        1.0
    } else {
        ((1.0 - h) / 0.75).clamp(0.0, 1.0)
    };
    let burst = amount > 0.0 && ((tick.0.wrapping_mul(2_654_435_761) >> 8) % 1000) as f32 / 1000.0 < amount * amount * 0.12;
    let a = if amount <= 0.0 { 0.0 } else if burst { 1.0 } else { (amount * (0.8 + 0.2 * ((tick.0 % 5) as f32 / 4.0))).min(1.0) };
    let c = Color::srgba(1.0, 1.0, 1.0, a);
    if overlay.color != c {
        overlay.color = c;
    }
    if fresh && a > 0.0 {
        let img = frames.0[tick.0 as usize % frames.0.len()].clone();
        if overlay.image != img {
            overlay.image = img;
        }
    }
}

/// The orbit round the target, kept until the target changes.
#[derive(Resource, Default)]
pub struct Orbit {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    /// the frame the orbit turns in: the drone's own (its feet down on the
    /// screen), or the system's
    frame: Quat,
    /// what it was set up for: (body, ship, and for the drone the leg of
    /// its trip, so the view frames it again as it lands and lifts off)
    target: Option<(Option<usize>, Option<u32>, u8)>,
}

pub fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let image = images.add(Image::new_target_texture(640, 360, TextureFormat::Rgba8Unorm, Some(TextureFormat::Rgba8UnormSrgb)));
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: -3,
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        RenderTarget::Image(image.clone().into()),
        Projection::Perspective(PerspectiveProjection { fov: FOV, near: 0.5, ..default() }),
        bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
        Transform::default(),
        RenderLayers::from_layers(&[0, OWN_SHIP_LAYER]),
        TargetViewCamera,
    ));
    commands.insert_resource(TargetViewImage(image));
    commands.insert_resource(Orbit::default());
    commands.insert_resource(StaticFrames((0..STATIC_FRAMES).map(|k| images.add(static_frame(0x5747_1C00 + k as u64))).collect()));
}

/// The window's contents: the picture (drag to turn, scroll to zoom) and
/// a caption.
pub fn window_body(b: &mut ChildSpawnerCommands, image: Handle<Image>, height: f32) {
    b.spawn((
        ImageNode::new(image),
        Node { width: Val::Percent(100.0), height: Val::Px(height), ..default() },
        BackgroundColor(Color::BLACK),
        TargetViewPicture,
    ))
    // over the picture: the static of a damaged computer, and NO SIGNAL
    // without one
    .with_children(|p| {
        p.spawn((
            ImageNode { color: Color::NONE, ..default() },
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
            Pickable::IGNORE,
            StaticOverlay,
        ))
        .with_children(|o| {
            o.spawn((
                Text::new("NO SIGNAL"),
                crate::hud_window::text(26.0, Color::srgb(0.9, 0.92, 0.95)),
                Node { padding: UiRect::axes(Val::Px(10.0), Val::Px(3.0)), display: Display::None, ..default() },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.75)),
                Pickable::IGNORE,
                NoSignal,
            ));
        });
    })
    .observe(|ev: On<PointerDrag>, mut orbit: ResMut<Orbit>| {
        orbit.yaw -= ev.delta.x * DRAG_TURN;
        orbit.pitch = (orbit.pitch - ev.delta.y * DRAG_TURN).clamp(-1.5, 1.5);
    })
    .observe(|ev: On<PointerScroll>, mut orbit: ResMut<Orbit>| {
        let lines = match ev.unit {
            MouseScrollUnit::Line => ev.y,
            MouseScrollUnit::Pixel => ev.y / 24.0,
        };
        orbit.zoom = (orbit.zoom * (-lines * 0.12).exp()).clamp(0.2, 6.0);
    });
    b.spawn((Text::new(""), crate::hud_window::text(13.0, Color::srgb(1.0, 0.8, 0.4)), TargetViewCaption));
}

/// What is targeted: its name, where it is relative to the ship, its
/// attitude (ships), and how big it is across, m.
fn target(ship: &Ship, model: &SystemModel, fleet: &Fleet, t: f64) -> Option<(String, DVec3, Option<Quat>, f32)> {
    match ship.target_ship {
        Some(id) if crate::player::is_drone(id) => {
            let d = ship.drones_out.iter().find(|d| d.0 == id)?;
            Some((format!("drone {}", crate::player::drone_index(id) + 1), d.1 - ship.pos, Some(d.3), d.4))
        }
        Some(id) if crate::weapons::is_crate(id) => {
            let c = ship.crates.iter().find(|c| c.id == id)?;
            Some((if c.small { "cargo crate".into() } else { "cargo container".into() }, c.pos - ship.pos, None, if c.small { 1.2 } else { 3.4 }))
        }
        Some(id) if crate::weapons::is_missile(id) => {
            let m = ship.tracks.iter().find(|m| m.id == id)?;
            Some((format!("{} missile", crate::weapons::MISSILES[m.kind].name), m.pos - ship.pos, Some(m.rot.as_quat()), 3.3))
        }
        Some(id) if crate::objects::is_object(id) => {
            let o = ship.objects.iter().find(|o| o.id == id)?;
            Some((o.name.clone(), o.pos - ship.pos, Some(o.rot.as_quat()), o.kind.size()))
        }
        Some(id) => {
            let (p, _, q) = fleet.state(id)?;
            let n = fleet.npc(id)?;
            Some((n.name.clone(), p - ship.pos, Some(q.as_quat()), crate::ships::CLASSES[n.class].length))
        }
        None => {
            let i = ship.target?;
            let b = &model.bodies[i];
            let (p, _) = model.state(i, t);
            let size = match b.kind {
                BodyKind::Station => model.dock(i).shape.radius * 2.0,
                // lumpy, a little bigger than its radius in places
                BodyKind::Asteroid => b.radius as f32 * 2.3,
                _ => b.radius as f32 * 2.0,
            };
            Some((b.name.clone(), p - ship.pos, None, size))
        }
    }
}

/// Aim the view's camera at the target (or switch it off), and keep the
/// picture the size it is shown at.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update(
    ship: Res<Ship>,
    model: Res<SystemModel>,
    fleet: Res<Fleet>,
    drones: Res<crate::drone::Drones>,
    clock: Res<SimClock>,
    mut orbit: ResMut<Orbit>,
    windows: Query<&HudWindow>,
    hud: Single<&Visibility, With<crate::hud::HudRoot>>,
    mut camera: Single<(&mut Camera, &mut Transform, &mut Projection, &mut RenderLayers), With<TargetViewCamera>>,
    mut caption: Single<&mut Text, With<TargetViewCaption>>,
    mut picture: Single<(&mut ImageNode, &ComputedNode), With<TargetViewPicture>>,
    mut images: ResMut<Assets<Image>>,
) {
    let open = windows.iter().any(|w| w.id == Win::Target && w.open && w.available) && **hud != Visibility::Hidden;
    let (ref mut cam, ref mut tr, ref mut proj, ref mut layers) = *camera;
    // with the camera off, the picture is left black
    let working = ship.fit.has(crate::modules::Kind::Targeting) && ship.health.of(crate::modules::Kind::Targeting, 0) > 0.0;
    let on = working && open && target(&ship, &model, &fleet, clock.t).is_some();
    let tint = if on { Color::WHITE } else { Color::NONE };
    if picture.0.color != tint {
        picture.0.color = tint;
    }
    if !ship.fit.has(crate::modules::Kind::Targeting) {
        cam.is_active = false;
        caption.0 = "No targeting computer fitted: the view needs one.\nA shipyard can fit it (Upgrades).".into();
        return;
    }
    if !working {
        cam.is_active = false;
        caption.0 = "The targeting computer is wrecked: no picture.\nA shipyard can mend it (Repairs).".into();
        return;
    }
    let Some((name, rel, rot, size)) = target(&ship, &model, &fleet, clock.t).filter(|_| open) else {
        cam.is_active = false;
        caption.0 = "No target.".into();
        return;
    };
    cam.is_active = true;

    // the picture renders at its size on screen, in pixels
    let (ref img, node) = *picture;
    let px = node.size().round().as_uvec2();
    if px.x > 0 && px.y > 0 && images.get(&img.image).is_some_and(|i| i.size() != px) {
        if let Some(mut i) = images.get_mut(&img.image) {
            i.resize(Extent3d { width: px.x, height: px.y, depth_or_array_layers: 1 });
        }
    }

    // a new target: look at it from its sunlit side, toward the ship (a
    // ship from behind and to one side, so its profile shows)
    let is_drone = ship.target_ship.is_some_and(crate::player::is_drone);
    let leg = if is_drone { ship.target_ship.and_then(|id| drones.phase(crate::player::drone_index(id))).map_or(0, |p| p as u8) } else { 0 };
    let key = (ship.target, ship.target_ship, leg);
    if orbit.target != Some(key) {
        orbit.target = Some(key);
        orbit.zoom = 1.0;
        let to_ship = (-rel).normalize_or(DVec3::Z).as_vec3();
        let to_sun = (-(ship.pos + rel)).normalize_or(DVec3::Z).as_vec3();
        let dir = match rot {
            // a drone from in front and to one side, a little above (in
            // the frame it is seen in: over the rock, from the side its
            // arms reach down on, the ground under it)
            Some(q) if is_drone => (q * Vec3::new(0.7, 0.15, -1.0)).normalize(),
            Some(q) => (q * Vec3::new(0.8, 0.35, 1.0)).normalize(),
            None => (to_ship + to_sun).normalize_or(to_ship),
        };
        orbit.frame = match rot {
            Some(q) if is_drone => q,
            _ => Quat::IDENTITY,
        };
        let dir = orbit.frame.inverse() * dir;
        orbit.yaw = dir.x.atan2(dir.z);
        orbit.pitch = -dir.y.asin();
    }

    // the drone: the view turns with it, so it keeps its feet down on the
    // screen as the asteroid it stands on turns
    if let (Some(q), true) = (rot, is_drone) {
        orbit.frame = q;
    }
    let dist = size * 0.5 / (FOV * 0.5).tan() * 1.3 * orbit.zoom;
    let d = rel.length();
    let Projection::Perspective(p) = &mut **proj else { return };
    if proxied(ship.target_ship, rel, size) {
        // far off: round its stand-in, at the view's own origin
        p.fov = FOV;
        let q = orbit.frame * Quat::from_euler(EulerRot::YXZ, orbit.yaw, orbit.pitch, 0.0);
        tr.translation = q * Vec3::Z * dist;
        tr.rotation = q;
        let want = RenderLayers::layer(PROXY_LAYER);
        if **layers != want {
            **layers = want;
        }
        caption.0 = format!("{name}, {}   drag: turn, scroll: zoom", crate::hud::fmt_dist(d));
    } else if d + dist as f64 > ORBIT_LIMIT && (size as f64) / d < RESOLVABLE {
        // too small for its distance to draw: an empty view
        let want = RenderLayers::none();
        if **layers != want {
            **layers = want;
        }
        caption.0 = format!("{name}, {}: too far to make out", crate::hud::fmt_dist(d));
    } else if d + dist as f64 > ORBIT_LIMIT {
        // the telescope: from the ship, zoomed to fit it
        let fov = (2.0 * (size as f64 * 0.65 / d.max(1.0)).atan() * orbit.zoom as f64).clamp(1e-6, 1.2) as f32;
        p.fov = fov;
        **tr = Transform::default().looking_to(rel.normalize().as_vec3(), Vec3::Y);
        // (the ship's own model is round the camera: leave it out)
        let want = RenderLayers::layer(0);
        if **layers != want {
            **layers = want;
        }
        caption.0 = format!("{name}, {} (seen from the ship)", crate::hud::fmt_dist(d));
    } else {
        p.fov = FOV;
        let q = orbit.frame * Quat::from_euler(EulerRot::YXZ, orbit.yaw, orbit.pitch, 0.0);
        tr.translation = rel.as_vec3() + q * Vec3::Z * dist;
        tr.rotation = q;
        let want = RenderLayers::from_layers(&[0, OWN_SHIP_LAYER]);
        if **layers != want {
            **layers = want;
        }
        caption.0 = format!("{name}, {}   drag: turn, scroll: zoom", crate::hud::fmt_dist(d));
    }
}
