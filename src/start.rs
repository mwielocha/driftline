//! The start screen: one of the galaxy's stars, picked at random, glowing
//! in the dark with a few of its own worlds going round it (as they look
//! in the game), the camera drifting slowly round; over it the title and
//! a choice of how to start: Mining, Trading or Combat, each its own ship
//! and fit. Game time stands still until one is picked (a click, or 1, 2,
//! 3).
//!
//! The scene is its own: a camera rendering a layer of its own into an
//! image that fills the screen, over everything else. A dev script skips
//! the screen (starting as before), unless DRIFTLINE_START is set.

use crate::galaxy::{self, Galaxy};
use crate::player::{Message, SimClock, Ship};
use crate::world::SystemModel;
use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::picking::events::{PointerClick, PointerOut, PointerOver};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::window::PrimaryWindow;

const START_LAYER: usize = 9;
const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgba(0.55, 1.0, 0.65, 0.6);
const PANEL: Color = Color::srgba(0.0, 0.06, 0.03, 0.82);
const LIT: Color = Color::srgba(0.05, 0.22, 0.12, 0.92);

/// How a new game starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Loadout {
    Mining,
    Trading,
    Combat,
}

impl Loadout {
    const ALL: [Loadout; 3] = [Loadout::Mining, Loadout::Trading, Loadout::Combat];

    fn title(self) -> &'static str {
        match self {
            Loadout::Mining => "MINING",
            Loadout::Trading => "TRADING",
            Loadout::Combat => "COMBAT",
        }
    }

    fn blurb(self) -> &'static str {
        match self {
            Loadout::Mining => "A Sokol courier with two drones to mine asteroids for ice and ore and to salvage containers from wrecks. Autopilot to park in orbit round a rock, targeting computer, jump drive Mk1 and a point defence turret.",
            Loadout::Trading => "A Drayman freighter with a 36 t hold to haul goods between stations. Autopilot, targeting computer, jump drive Mk2 for longer trade routes, and two point defence turrets against pirates' missiles.",
            Loadout::Combat => "A Sokol courier stripped for fighting: a Mk1 railgun, a missile bay of Mk3 missiles and a point defence turret. Autopilot Mk2 to intercept ships, targeting computer, jump drive Mk1, Mk2 thrusters to turn fast.",
        }
    }
}

/// Fit the ship docked at the start for `l`.
pub fn apply(ship: &mut Ship, l: Loadout) {
    use crate::modules::Kind;
    let class_named = |name: &str| crate::ships::CLASSES.iter().position(|c| c.name == name).unwrap_or(ship.class);
    let mut fit = crate::modules::Fit::default();
    let mut bays = [[None; crate::weapons::SLOTS]; crate::weapons::MAX_BAYS];
    ship.cargo = [0; crate::market::N_GOODS];
    match l {
        Loadout::Mining => {
            ship.class = class_named("Sokol");
            for k in [Kind::Autopilot, Kind::Targeting, Kind::JumpDrive] {
                fit.set(k, 1);
            }
            fit.set(Kind::Drone, 2);
            fit.set(Kind::Pds, 1);
        }
        Loadout::Trading => {
            ship.class = class_named("Drayman");
            fit.set(Kind::Autopilot, 1);
            fit.set(Kind::Targeting, 1);
            fit.set(Kind::JumpDrive, 2);
            fit.set(Kind::Pds, 2);
        }
        Loadout::Combat => {
            ship.class = class_named("Sokol");
            fit.set(Kind::Autopilot, 2);
            fit.set(Kind::Targeting, 1);
            fit.set(Kind::JumpDrive, 1);
            fit.set(Kind::Thrusters, 2);
            fit.set(Kind::Railgun, 1);
            fit.set(Kind::MissileBay, 1);
            fit.set(Kind::Pds, 1);
            bays[0] = [Some(2); crate::weapons::SLOTS];
        }
    }
    ship.fit = fit;
    ship.bays = bays;
    ship.hull = 1.0;
}

/// The start screen: up (until a loadout is picked), when it came up
/// (real s), and its star's worlds to turn.
#[derive(Resource)]
pub struct StartScreen {
    pub open: bool,
    built: bool,
    /// a run has been played: picking starts a new one from scratch
    again: bool,
}

impl StartScreen {
    /// Up again, after a run ends.
    pub fn reopen(&mut self) {
        self.open = true;
        self.built = false;
        self.again = true;
    }
}

impl Default for StartScreen {
    fn default() -> Self {
        let scripted = std::env::var("DRIFTLINE_SCRIPT").is_ok() && std::env::var("DRIFTLINE_START").is_err();
        StartScreen { open: !scripted, built: false, again: false }
    }
}

#[derive(Component)]
pub struct StartPart;

#[derive(Component)]
pub struct StartCamera;

/// a world going round the star: its orbit's radius, speed (rad/s) and
/// phase
#[derive(Component)]
pub struct Circling(f32, f32, f32);

/// Bring the screen up at the start; turn the worlds and the camera while
/// it shows; 1, 2, 3 to pick.
#[allow(clippy::too_many_arguments)]
pub fn update(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<&Window, With<PrimaryWindow>>,
    galaxy: Res<Galaxy>,
    mut screen: ResMut<StartScreen>,
    mut clock: ResMut<SimClock>,
    mut worlds: Query<(&Circling, &mut Transform), Without<StartCamera>>,
    mut camera: Query<&mut Transform, With<StartCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if !screen.open {
        return;
    }
    clock.paused = true;
    if !screen.built {
        screen.built = true;
        spawn(&mut commands, &window, &galaxy, &mut meshes, &mut materials, &mut images);
        return;
    }
    let t = time.elapsed_secs();
    for (c, mut tr) in worlds.iter_mut() {
        let a = c.2 + c.1 * t;
        tr.translation = Vec3::new(a.cos(), 0.0, -a.sin()) * c.0;
    }
    for mut tr in camera.iter_mut() {
        let a = 0.4 + t * 0.03;
        *tr = Transform::from_xyz(a.sin() * 120.0, 26.0 + 6.0 * (t * 0.05).sin(), a.cos() * 120.0).looking_at(Vec3::new(0.0, -14.0, 0.0), Vec3::Y);
    }
    for (k, l) in Loadout::ALL.iter().enumerate() {
        let key = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3][k];
        if keys.just_pressed(key) {
            begin(&mut commands, &mut screen, *l);
            return;
        }
    }
}

/// Start with loadout `l`: the screen goes (`new_run` does the rest).
fn begin(commands: &mut Commands, screen: &mut StartScreen, l: Loadout) {
    if !screen.open {
        return;
    }
    screen.open = false;
    commands.run_system_cached(despawn_parts);
    commands.run_system_cached_with(new_run, (l, screen.again));
}

/// A run begins with loadout `l`: after one has ended (`again`), back to
/// the start system and a new ship, the markets as they were, nobody
/// after you; then the ship fitted, and time running.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn new_run(
    In((l, again)): In<(Loadout, bool)>,
    mut commands: Commands,
    galaxy: Res<Galaxy>,
    mut model: ResMut<SystemModel>,
    mut ship: ResMut<Ship>,
    mut clock: ResMut<SimClock>,
    mut msg: ResMut<Message>,
    mut fleet: ResMut<crate::npc::Fleet>,
    mut stocks: ResMut<crate::market::Stocks>,
    mut drones: ResMut<crate::drone::Drones>,
    old: Query<Entity, With<crate::world::SystemEntity>>,
    (mut meshes, mut materials, mut world_mats, mut atmo_mats, mut images): (
        ResMut<Assets<Mesh>>,
        ResMut<Assets<StandardMaterial>>,
        ResMut<Assets<crate::world::WorldMaterial>>,
        ResMut<Assets<crate::world::AtmosphereMaterial>>,
        ResMut<Assets<Image>>,
    ),
) {
    if again {
        if model.index != galaxy.start {
            fleet.leave_system(&model, clock.t);
            *model = crate::world::load_system(&mut commands, &galaxy, galaxy.start, &old, &mut meshes, &mut materials, &mut world_mats, &mut atmo_mats, &mut images);
            let placeholder = crate::player::new_ship(&galaxy, &model, clock.t);
            crate::npc::enter_system(&mut fleet, &mut model, &placeholder, clock.t, &mut commands, &mut meshes, &mut materials, &mut images);
        }
        fleet.calm();
        *stocks = crate::market::Stocks::default();
        drones.clear(&mut commands);
        *ship = crate::player::new_ship(&galaxy, &model, clock.t);
        msg.log.clear();
    }
    apply(&mut ship, l);
    clock.paused = false;
    clock.wanted = 0;
    let class = &crate::ships::CLASSES[ship.class];
    msg.show(format!("Docked at {} in your {} ({}). O: station screen, L: undock, F1: help.", model.bodies[ship.station].name, class.name, class.kind));
}

fn despawn_parts(mut commands: Commands, parts: Query<Entity, With<StartPart>>) {
    for e in parts.iter() {
        commands.entity(e).despawn();
    }
}

/// The screen: its scene (a random star, a few of its worlds, the sky),
/// the image it renders into across the screen, the title and the menu.
fn spawn(commands: &mut Commands, window: &Window, galaxy: &Galaxy, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) {
    let (w, h) = (window.physical_width().max(64), window.physical_height().max(64));
    let image = images.add(Image::new_target_texture(w, h, TextureFormat::Rgba8Unorm, Some(TextureFormat::Rgba8UnormSrgb)));
    let layer = RenderLayers::layer(START_LAYER);
    // the star: one of the galaxy's, by the clock
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64);
    let mut rng = crate::rng::Rng::new(seed);
    let sys = &galaxy.systems[rng.int(0, galaxy.systems.len() as i64 - 1) as usize];
    let info = galaxy::generate_system(sys);
    let c = info.star.color;

    commands.spawn((
        Camera3d::default(),
        Camera { order: -12, clear_color: ClearColorConfig::Custom(Color::BLACK), ..default() },
        RenderTarget::Image(image.clone().into()),
        Projection::Perspective(PerspectiveProjection { fov: 0.75, near: 0.5, far: 5000.0, ..default() }),
        AmbientLight { color: Color::WHITE, brightness: 25.0, ..default() },
        bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
        bevy::post_process::bloom::Bloom::NATURAL,
        Transform::from_xyz(0.0, 26.0, 120.0).looking_at(Vec3::ZERO, Vec3::Y),
        layer.clone(),
        StartCamera,
        StartPart,
    ));
    // the sky, as in the game
    let sky = materials.add(StandardMaterial { base_color_texture: Some(images.add(crate::textures::starfield(0x57A2))), unlit: true, cull_mode: None, ..default() });
    commands.spawn((Mesh3d(meshes.add(Sphere::new(1.0).mesh().uv(64, 32))), MeshMaterial3d(sky), Transform::from_scale(Vec3::splat(2000.0)), NotShadowCaster, layer.clone(), StartPart));
    // the star, glowing as in the game (a neutron star small and hot)
    let size = if info.star.class == galaxy::StarClass::N { 2.0 } else { 9.0 + 4.0 * (info.star.radius / 6.96e8).clamp(0.3, 2.0) as f32 };
    let glow = materials.add(StandardMaterial { base_color: Color::srgb(c[0], c[1], c[2]), emissive: LinearRgba::rgb(c[0] * 40.0, c[1] * 40.0, c[2] * 40.0), unlit: true, ..default() });
    commands.spawn((Mesh3d(meshes.add(Sphere::new(size).mesh().uv(64, 32))), MeshMaterial3d(glow), NotShadowCaster, layer.clone(), StartPart));
    // its glow round it, fading out
    // (many faint shells, so it fades smoothly)
    for n in 0..24 {
        let f = n as f32 / 24.0;
        let (k, a) = (1.02 + 2.2 * f * f, 0.07 * (1.0 - f).powi(2));
        let m = materials.add(StandardMaterial { base_color: Color::srgba(c[0], c[1], c[2], a), unlit: true, alpha_mode: AlphaMode::Add, ..default() });
        commands.spawn((Mesh3d(meshes.add(Sphere::new(size * k).mesh().uv(48, 24))), MeshMaterial3d(m), NotShadowCaster, layer.clone(), StartPart));
    }
    // a binary's other star, off to the side
    if let Some(comp) = &info.companion {
        let cc = comp.star.color;
        let m = materials.add(StandardMaterial { base_color: Color::srgb(cc[0], cc[1], cc[2]), emissive: LinearRgba::rgb(cc[0] * 40.0, cc[1] * 40.0, cc[2] * 40.0), unlit: true, ..default() });
        commands.spawn((Mesh3d(meshes.add(Sphere::new(size * 0.35).mesh().uv(32, 16))), MeshMaterial3d(m), Transform::from_xyz(-size * 6.0, size * 1.5, -size * 8.0), NotShadowCaster, layer.clone(), StartPart));
    }
    commands.spawn((
        PointLight { color: Color::srgb(c[0], c[1], c[2]), intensity: 6.0e8, range: 3000.0, shadow_maps_enabled: false, ..default() },
        Transform::default(),
        layer.clone(),
        StartPart,
    ));
    // a few of its worlds, nearest first, spread out to be seen, each with
    // its surface as in the game
    for (k, p) in info.planets.iter().take(4).enumerate() {
        let r = match p.kind {
            galaxy::PlanetKind::Gas => 4.5,
            galaxy::PlanetKind::Ice => 2.6,
            _ => 2.0,
        };
        let surf = crate::textures::surface(p.look, p.seed, 256, 256);
        let m = materials.add(StandardMaterial {
            base_color_texture: Some(images.add(surf.albedo)),
            normal_map_texture: surf.normal.map(|n| images.add(n)),
            perceptual_roughness: 0.85,
            ..default()
        });
        let radius = 30.0 + 22.0 * k as f32;
        let speed = 0.12 / (1.0 + k as f32);
        commands.spawn((
            Mesh3d(meshes.add(Sphere::new(r).mesh().uv(48, 24).with_generated_tangents().unwrap())),
            MeshMaterial3d(m),
            Transform::from_xyz(radius, 0.0, 0.0),
            NotShadowCaster,
            layer.clone(),
            Circling(radius, speed, p.phase as f32),
            StartPart,
        ));
    }

    // the screen: the picture, the title, the choices
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                ..default()
            },
            ImageNode::new(image),
            GlobalZIndex(60),
            StartPart,
        ))
        .with_children(|s| {
            s.spawn((Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(6.0), margin: UiRect::top(Val::Px(48.0)), ..default() }, bevy::picking::Pickable::IGNORE)).with_children(|top| {
                top.spawn((Text::new("D R I F T L I N E"), TextFont::from_font_size(48.0), TextColor(GREEN), bevy::picking::Pickable::IGNORE));
                top.spawn((Text::new(format!("{}  -  {}", sys.name, info.star_label())), TextFont::from_font_size(13.0), TextColor(DIM), bevy::picking::Pickable::IGNORE));
            });
            s.spawn((Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(10.0), margin: UiRect::bottom(Val::Px(48.0)), ..default() }, bevy::picking::Pickable::IGNORE)).with_children(|bottom| {
                bottom.spawn((Text::new("CHOOSE HOW TO START"), TextFont::from_font_size(14.0), TextColor(DIM), bevy::picking::Pickable::IGNORE));
                bottom.spawn((Node { column_gap: Val::Px(16.0), ..default() }, bevy::picking::Pickable::IGNORE)).with_children(|row| {
                    for (k, l) in Loadout::ALL.iter().copied().enumerate() {
                        row.spawn((
                            Node { width: Val::Px(280.0), flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), padding: UiRect::all(Val::Px(14.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
                            BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.6)),
                            BackgroundColor(PANEL),
                            StartCard,
                        ))
                        .with_children(|card| {
                            card.spawn((Text::new(format!("{}  {}", k + 1, l.title())), TextFont::from_font_size(20.0), TextColor(GREEN), bevy::picking::Pickable::IGNORE));
                            card.spawn((Text::new(l.blurb()), TextFont::from_font_size(12.0), TextColor(DIM), bevy::picking::Pickable::IGNORE));
                        })
                        .observe(|ev: On<PointerOver>, mut bg: Query<&mut BackgroundColor, With<StartCard>>| {
                            if let Ok(mut b) = bg.get_mut(ev.entity) {
                                b.0 = LIT;
                            }
                        })
                        .observe(|ev: On<PointerOut>, mut bg: Query<&mut BackgroundColor, With<StartCard>>| {
                            if let Ok(mut b) = bg.get_mut(ev.entity) {
                                b.0 = PANEL;
                            }
                        })
                        .observe(move |ev: On<PointerClick>, mut commands: Commands, mut screen: ResMut<StartScreen>| {
                            if ev.button == bevy::picking::pointer::PointerButton::Primary {
                                begin(&mut commands, &mut screen, l);
                            }
                        });
                    }
                });
            });
        });
}

/// a choice on the menu, lit under the pointer
#[derive(Component)]
pub struct StartCard;
