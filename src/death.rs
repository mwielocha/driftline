//! The death screen: when the ship is destroyed, game time stops and the
//! screen shows you, an astronaut in a suit sitting as if in a seat that is
//! no longer there, a big life-support pack on your back, floating and
//! slowly turning in the dark where the ship was, its wreckage drifting
//! off round you; a message says what happened, and Continue (or Enter)
//! puts you back in a new ship (`player::recover`).
//!
//! The scene is its own: a camera rendering a layer of its own into an
//! image that fills the screen, over everything else.

use crate::player::{Message, SimClock, Ship};
use crate::world::SystemModel;
use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::picking::events::PointerClick;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::window::PrimaryWindow;
use std::f32::consts::{FRAC_PI_2, TAU};

const DEATH_LAYER: usize = 8;
const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgba(0.55, 1.0, 0.65, 0.6);
const RED: Color = Color::srgb(1.0, 0.35, 0.3);

/// Everything the death screen spawned, despawned on Continue.
#[derive(Component)]
pub struct DeathPart;

#[derive(Component)]
pub struct Astronaut;

/// a piece of wreckage: how it drifts and tumbles, m/s and rad/s
#[derive(Component)]
pub struct Debris {
    vel: Vec3,
    spin: Vec3,
}

/// When the death screen came up, real s (None: not showing).
#[derive(Resource, Default)]
pub struct DeathScreen {
    since: Option<f32>,
}

/// Bring the death screen up when the ship is lost; turn the astronaut
/// and drift the wreckage while it shows; Enter to continue.
#[allow(clippy::too_many_arguments)]
pub fn update(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut screen: ResMut<DeathScreen>,
    mut ship: ResMut<Ship>,
    model: Res<SystemModel>,
    mut clock: ResMut<SimClock>,
    mut msg: ResMut<Message>,
    parts: Query<Entity, With<DeathPart>>,
    mut astronaut: Query<&mut Transform, (With<Astronaut>, Without<Debris>)>,
    mut debris: Query<(&Debris, &mut Transform), Without<Astronaut>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    let now = time.elapsed_secs();
    let Some(by) = ship.wrecked.clone() else {
        if screen.since.is_some() {
            screen.since = None;
            for e in parts.iter() {
                commands.entity(e).despawn();
            }
        }
        return;
    };
    let Some(since) = screen.since else {
        screen.since = Some(now);
        clock.paused = true;
        let dist = |i: usize| (model.state(i, clock.t).0 - ship.pos).length() / model.bodies[i].radius;
        let near = (0..model.bodies.len())
            .filter(|&i| model.bodies[i].kind != crate::world::BodyKind::Station)
            .min_by(|&a, &b| dist(a).partial_cmp(&dist(b)).unwrap())
            .map(|i| model.bodies[i].name.clone())
            .unwrap_or_default();
        let class = &crate::ships::CLASSES[ship.class];
        let text = format!("Your {} was destroyed by {by}, near {near}.\nYou got clear of it in your suit, and drift where it was, waiting for the insurer's tug.", class.name);
        spawn(&mut commands, &window, &text, &mut meshes, &mut materials, &mut images);
        return;
    };
    let age = now - since;
    for mut tr in astronaut.iter_mut() {
        // turning slowly, tipped, bobbing a little
        tr.rotation = Quat::from_rotation_y(age * 0.22) * Quat::from_rotation_x(0.25 * (age * 0.13).sin()) * Quat::from_rotation_z(0.18);
        tr.translation = Vec3::new(0.0, 0.06 * (age * 0.5).sin(), 0.0);
    }
    let dt = time.delta_secs();
    for (d, mut tr) in debris.iter_mut() {
        tr.translation += d.vel * dt;
        tr.rotate(Quat::from_scaled_axis(d.spin * dt));
    }
    if age > 0.5 && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter)) {
        carry_on(&mut ship, &model, &mut clock, &mut msg);
    }
}

/// Continue: back in a new ship, time running again.
fn carry_on(ship: &mut Ship, model: &SystemModel, clock: &mut SimClock, msg: &mut Message) {
    crate::player::recover(ship, model, clock.t, msg);
    clock.paused = false;
}

/// The death screen: its scene (camera, lights, stars, wreckage, the
/// astronaut), the image it renders into across the screen, the message,
/// the button.
fn spawn(commands: &mut Commands, window: &Window, text: &str, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) {
    let (w, h) = (window.physical_width().max(64), window.physical_height().max(64));
    let image = images.add(Image::new_target_texture(w, h, TextureFormat::Rgba8Unorm, Some(TextureFormat::Rgba8UnormSrgb)));
    let layer = RenderLayers::layer(DEATH_LAYER);
    commands.spawn((
        Camera3d::default(),
        Camera { order: -10, clear_color: ClearColorConfig::Custom(Color::srgb(0.004, 0.005, 0.012)), ..default() },
        RenderTarget::Image(image.clone().into()),
        Projection::Perspective(PerspectiveProjection { fov: 0.62, near: 0.05, ..default() }),
        AmbientLight { color: Color::srgb(0.6, 0.7, 1.0), brightness: 120.0, ..default() },
        bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
        Transform::from_xyz(1.2, 0.5, 6.4).looking_at(Vec3::new(0.3, 0.2, 0.0), Vec3::Y),
        layer.clone(),
        DeathPart,
    ));
    // the sun to one side, low; a faint glow from the wreck's fires
    commands.spawn((DirectionalLight { illuminance: 14_000.0, ..default() }, Transform::default().looking_to(Vec3::new(-0.8, -0.25, -0.5), Vec3::Y), layer.clone(), DeathPart));
    commands.spawn((DirectionalLight { illuminance: 1_500.0, color: Color::srgb(1.0, 0.55, 0.25), ..default() }, Transform::default().looking_to(Vec3::new(0.6, 0.2, 0.7), Vec3::Y), layer.clone(), DeathPart));

    // the stars, round it far off
    let star = meshes.add(Sphere::new(1.0).mesh().ico(1).unwrap());
    let mut rng = crate::rng::Rng::new(0x5EED_DEAD);
    for _ in 0..500 {
        let d = Vec3::new(rng.range(-1.0, 1.0) as f32, rng.range(-1.0, 1.0) as f32, rng.range(-1.0, 1.0) as f32);
        if d.length_squared() > 1.0 || d.length_squared() < 0.01 {
            continue;
        }
        let b = rng.range(0.25, 1.0) as f32;
        let warm = rng.range(0.0, 1.0) as f32;
        let m = materials.add(StandardMaterial { base_color: Color::srgb(b, b * (0.9 + 0.1 * warm), b * (1.0 - 0.2 * warm)), unlit: true, ..default() });
        commands.spawn((Mesh3d(star.clone()), MeshMaterial3d(m), Transform::from_translation(d.normalize() * 400.0).with_scale(Vec3::splat(rng.range(0.4, 1.1) as f32)), NotShadowCaster, layer.clone(), DeathPart));
    }

    // the wreckage: hull plates and beams, drifting off and tumbling
    let hull = materials.add(StandardMaterial { base_color: Color::srgb(0.55, 0.56, 0.58), metallic: 0.7, perceptual_roughness: 0.5, ..default() });
    let scorched = materials.add(StandardMaterial { base_color: Color::srgb(0.12, 0.1, 0.09), metallic: 0.3, perceptual_roughness: 0.8, ..default() });
    let ember = materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.4, 0.1), emissive: LinearRgba::rgb(8.0, 2.0, 0.4), ..default() });
    for k in 0..16 {
        let a = rng.range(0.0, TAU as f64) as f32;
        let e = rng.range(-0.6, 0.6) as f32;
        let out = Vec3::new(a.cos() * e.cos(), e.sin(), a.sin() * e.cos());
        // (behind and to the sides of the astronaut, not in front of it)
        let at = out * rng.range(4.0, 14.0) as f32 - Vec3::Z * rng.range(3.0, 10.0) as f32;
        let size = Vec3::new(rng.range(0.3, 1.6) as f32, rng.range(0.05, 0.5) as f32, rng.range(0.3, 1.8) as f32);
        let m = if k % 3 == 0 { scorched.clone() } else { hull.clone() };
        let rot = Quat::from_euler(EulerRot::XYZ, rng.range(0.0, 6.3) as f32, rng.range(0.0, 6.3) as f32, rng.range(0.0, 6.3) as f32);
        let piece = commands
            .spawn((
                Mesh3d(meshes.add(Cuboid::from_size(size))),
                MeshMaterial3d(m),
                Transform::from_translation(at).with_rotation(rot),
                NotShadowCaster,
                layer.clone(),
                Debris { vel: out * rng.range(0.05, 0.3) as f32, spin: Vec3::new(rng.range(-0.4, 0.4) as f32, rng.range(-0.4, 0.4) as f32, rng.range(-0.4, 0.4) as f32) },
                DeathPart,
            ))
            .id();
        // some still glowing at an edge
        if k % 4 == 1 {
            let glow = commands.spawn((Mesh3d(meshes.add(Cuboid::new(size.x * 0.6, size.y * 1.1, 0.06))), MeshMaterial3d(ember.clone()), Transform::from_xyz(0.0, 0.0, size.z * 0.5), layer.clone())).id();
            commands.entity(piece).add_child(glow);
        }
    }

    // the astronaut
    let root = commands.spawn((Transform::default(), Visibility::Visible, layer.clone(), Astronaut, DeathPart)).id();
    build_astronaut(commands, root, meshes, materials, &layer);

    // the screen: the picture behind, and over it the message and button
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), flex_direction: FlexDirection::Column, justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() },
            ImageNode::new(image),
            GlobalZIndex(50),
            DeathPart,
        ))
        .with_children(|s| {
            s.spawn((Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(10.0), margin: UiRect::top(Val::Px(60.0)), ..default() }, bevy::picking::Pickable::IGNORE)).with_children(|top| {
                top.spawn((Text::new("SHIP LOST"), TextFont::from_font_size(40.0), TextColor(RED), bevy::picking::Pickable::IGNORE));
                top.spawn((Text::new(text), TextFont::from_font_size(16.0), TextColor(DIM), TextLayout::justify(Justify::Center), bevy::picking::Pickable::IGNORE));
            });
            s.spawn((
                Node { padding: UiRect::axes(Val::Px(28.0), Val::Px(8.0)), border: UiRect::all(Val::Px(1.0)), margin: UiRect::bottom(Val::Px(80.0)), ..default() },
                BorderColor::all(GREEN),
                BackgroundColor(Color::srgba(0.05, 0.2, 0.1, 0.85)),
            ))
            .with_children(|b| {
                b.spawn((Text::new("Continue (Enter)"), TextFont::from_font_size(18.0), TextColor(GREEN), bevy::picking::Pickable::IGNORE));
            })
            .observe(|ev: On<PointerClick>, mut ship: ResMut<Ship>, model: Res<SystemModel>, mut clock: ResMut<SimClock>, mut msg: ResMut<Message>| {
                if ev.button == bevy::picking::pointer::PointerButton::Primary && ship.wrecked.is_some() {
                    carry_on(&mut ship, &model, &mut clock, &mut msg);
                }
            });
        });
}

/// An astronaut under `root`, sitting (as in a seat), facing +Z, its
/// middle at the origin: a white suit, a helmet with a gold visor, a
/// control box on its chest and a big life-support pack on its back.
fn build_astronaut(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, layer: &RenderLayers) {
    let mat = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], metallic: f32, rough: f32| {
        materials.add(StandardMaterial { base_color: Color::srgb(rgb[0], rgb[1], rgb[2]), metallic, perceptual_roughness: rough, ..default() })
    };
    let suit = mat(materials, [0.92, 0.92, 0.9], 0.0, 0.85);
    let pack = mat(materials, [0.85, 0.85, 0.83], 0.05, 0.7);
    let grey = mat(materials, [0.45, 0.46, 0.48], 0.6, 0.45);
    let dark = mat(materials, [0.1, 0.1, 0.11], 0.3, 0.6);
    let visor = mat(materials, [0.85, 0.62, 0.2], 1.0, 0.08);
    let red = mat(materials, [0.8, 0.12, 0.1], 0.0, 0.6);
    let blue = mat(materials, [0.15, 0.3, 0.75], 0.0, 0.6);
    let mut put = |commands: &mut Commands, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster, layer.clone())).id();
        commands.entity(root).add_child(e);
    };
    // a limb, a capsule from `a` to `b`
    let limb = |a: Vec3, b: Vec3, r: f32| {
        let d = b - a;
        (Mesh::from(Capsule3d::new(r, d.length())), Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize())))
    };
    // the torso and the hips
    put(commands, Capsule3d::new(0.23, 0.3).into(), &suit, Transform::from_xyz(0.0, 0.3, 0.0).with_scale(Vec3::new(1.05, 1.0, 0.85)));
    put(commands, Sphere::new(0.22).mesh().uv(20, 12), &suit, Transform::from_xyz(0.0, 0.0, 0.04).with_scale(Vec3::new(1.05, 0.7, 0.95)));
    // the neck ring and the helmet, its visor
    put(commands, Torus::new(0.12, 0.155).into(), &grey, Transform::from_xyz(0.0, 0.6, 0.0));
    put(commands, Sphere::new(0.2).mesh().uv(24, 16), &suit, Transform::from_xyz(0.0, 0.76, 0.0));
    put(commands, Sphere::new(0.17).mesh().uv(24, 16), &visor, Transform::from_xyz(0.0, 0.77, 0.07).with_scale(Vec3::new(0.95, 0.82, 0.9)));
    // the control box on the chest, its knobs
    put(commands, Cuboid::new(0.24, 0.13, 0.08).into(), &grey, Transform::from_xyz(0.0, 0.3, 0.24));
    for (x, m) in [(-0.07f32, &red), (0.0, &blue), (0.07, &dark)] {
        put(commands, Cylinder::new(0.018, 0.03).into(), m, Transform::from_xyz(x, 0.33, 0.29).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    }
    // the pack: a big box on the back, a top unit, tanks down its sides,
    // hoses round to the chest
    put(commands, Cuboid::new(0.52, 0.68, 0.3).into(), &pack, Transform::from_xyz(0.0, 0.32, -0.33));
    put(commands, Cuboid::new(0.46, 0.14, 0.24).into(), &grey, Transform::from_xyz(0.0, 0.72, -0.32));
    put(commands, Cuboid::new(0.44, 0.03, 0.26).into(), &dark, Transform::from_xyz(0.0, 0.5, -0.33));
    for x in [-0.29f32, 0.29] {
        put(commands, Capsule3d::new(0.05, 0.42).into(), &grey, Transform::from_xyz(x, 0.3, -0.36));
        let (m, tr) = limb(Vec3::new(x * 0.6, 0.14, -0.2), Vec3::new(x * 0.35, 0.24, 0.22), 0.022);
        put(commands, m, &dark, tr);
    }
    // a flag on the left shoulder
    put(commands, Cuboid::new(0.01, 0.06, 0.09).into(), &red, Transform::from_xyz(-0.3, 0.46, 0.02));
    // the legs, sitting: thighs out forward, shins down, boots
    for x in [-0.12f32, 0.12] {
        let (hip, knee, ankle) = (Vec3::new(x, 0.0, 0.06), Vec3::new(x * 1.15, 0.04, 0.48), Vec3::new(x * 1.1, -0.36, 0.56));
        let (m, tr) = limb(hip, knee, 0.105);
        put(commands, m, &suit, tr);
        put(commands, Sphere::new(0.1).mesh().uv(12, 8), &suit, Transform::from_translation(knee));
        let (m, tr) = limb(knee, ankle, 0.09);
        put(commands, m, &suit, tr);
        put(commands, Cuboid::new(0.13, 0.1, 0.26).into(), &grey, Transform::from_translation(ankle + Vec3::new(0.0, -0.06, 0.06)));
    }
    // the arms: down from the shoulders, elbows out, hands on the knees
    for x in [-1.0f32, 1.0] {
        let (shoulder, elbow, hand) = (Vec3::new(x * 0.3, 0.44, 0.0), Vec3::new(x * 0.36, 0.18, 0.14), Vec3::new(x * 0.22, 0.12, 0.4));
        put(commands, Sphere::new(0.1).mesh().uv(12, 8), &suit, Transform::from_translation(shoulder));
        let (m, tr) = limb(shoulder, elbow, 0.085);
        put(commands, m, &suit, tr);
        let (m, tr) = limb(elbow, hand, 0.075);
        put(commands, m, &suit, tr);
        put(commands, Sphere::new(0.07).mesh().uv(12, 8), &grey, Transform::from_translation(hand));
    }
}
