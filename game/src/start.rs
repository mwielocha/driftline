//! The start screen: one of the galaxy's stars, picked at random, glowing
//! in the dark with a few of its own worlds going round it (as they look
//! in the game), the camera drifting slowly round; over it the title and
//! a choice of how to start: Default (the cheapest ship, next to nothing),
//! Mining, Trading, Combat or Pirating, each its own ship and fit (and the
//! miner, the fighter and the pirate each a station of their own kind to
//! start at). Game time stands still until one is picked (a click, or 1 to 5).
//!
//! No game is loaded while it shows: picking one builds the game (the
//! app's state goes from Start to Game), and when the run ends the game is
//! torn down and the screen comes back. A dev script skips the screen
//! (starting as before), unless DRIFTLINE_START is set.

use crate::galaxy;
use crate::player::{Message, Ship};
use crate::world::SystemModel;
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::picking::events::{PointerClick, PointerOut, PointerOver};
use bevy::prelude::*;

const START_LAYER: usize = 9;
const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgba(0.55, 1.0, 0.65, 0.6);
const PANEL: Color = Color::srgba(0.0, 0.06, 0.03, 0.82);
const LIT: Color = Color::srgba(0.05, 0.22, 0.12, 0.92);

/// How a new game starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Loadout {
    Default,
    Mining,
    Trading,
    Combat,
    Pirating,
}

impl Loadout {
    const ALL: [Loadout; 5] = [Loadout::Default, Loadout::Mining, Loadout::Trading, Loadout::Combat, Loadout::Pirating];

    fn title(self) -> &'static str {
        match self {
            Loadout::Default => "DEFAULT",
            Loadout::Mining => "MINING",
            Loadout::Trading => "TRADING",
            Loadout::Combat => "COMBAT",
            Loadout::Pirating => "PIRATING",
        }
    }

    fn blurb(self) -> &'static str {
        match self {
            Loadout::Default => "The cheapest ship there is, an autopilot and a jump drive Mk1, and 100 credits to your name. Everything else you will have to earn.",
            Loadout::Mining => "A Sokol courier with two drones to mine asteroids for ice and ore and to salvage containers from wrecks. Autopilot to park in orbit round a rock, targeting computer, jump drive Mk1 and a point defence turret. You start at a mining station.",
            Loadout::Trading => "A Drayman freighter with a 36 t hold to haul goods between stations. Autopilot, targeting computer, jump drive Mk2 for longer trade routes, and two point defence turrets against pirates' missiles.",
            Loadout::Combat => "A Lancer gunboat, armoured, with six slots: a Mk1 railgun, a missile bay of Mk3 missiles, two point defence turrets and a drone to salvage the wrecks. Autopilot Mk2 to intercept ships, targeting computer, jump drive Mk1, Mk2 engines and thrusters. You start at a navy's station.",
            Loadout::Pirating => "A Kestrel patrol boat out of a pirates' haven: a scanner to see what a ship carries, a jammer against customs, a missile bay of six Mk2s and a point defence turret to take it, a drone to fetch the cargo, and a few tonnes of narcotics to sell where they are outlawed. Autopilot Mk2 to intercept, jump drive Mk1.",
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
        Loadout::Default => {
            // the cheapest class, and next to nothing to spend
            ship.class = (0..crate::ships::CLASSES.len()).min_by_key(|&c| crate::ships::CLASSES[c].price()).unwrap_or(ship.class);
            fit.set(Kind::Autopilot, 1);
            fit.set(Kind::JumpDrive, 1);
            ship.credits = 100;
            ship.run.start_credits = 100;
        }
        Loadout::Mining => {
            ship.class = class_named("Sokol");
            for k in [Kind::Autopilot, Kind::Targeting, Kind::JumpDrive] {
                fit.set(k, 1);
            }
            fit.set(Kind::Drone, 2);
            fit.set(Kind::Pds, 1);
            fit.set(Kind::FuelPump, 1);
        }
        Loadout::Trading => {
            ship.class = class_named("Drayman");
            fit.set(Kind::Autopilot, 1);
            fit.set(Kind::Targeting, 1);
            fit.set(Kind::JumpDrive, 2);
            fit.set(Kind::Pds, 2);
            fit.set(Kind::FuelPump, 1);
        }
        Loadout::Combat => {
            ship.class = class_named("Lancer");
            fit.set(Kind::Autopilot, 2);
            fit.set(Kind::Targeting, 1);
            fit.set(Kind::JumpDrive, 1);
            fit.set(Kind::Engines, 2);
            fit.set(Kind::Thrusters, 2);
            fit.set(Kind::Railgun, 1);
            fit.add_marked(Kind::MissileBay, 41);
            fit.set(Kind::Pds, 2);
            fit.set(Kind::Drone, 1);
            for t in bays[0].iter_mut().take(crate::modules::bay_tubes(41)) {
                *t = Some(2);
            }
        }
        Loadout::Pirating => {
            ship.class = class_named("Kestrel");
            fit.set(Kind::Autopilot, 2);
            for k in [Kind::Targeting, Kind::JumpDrive, Kind::Scanner, Kind::Jammer] {
                fit.set(k, 1);
            }
            fit.set(Kind::Drone, 1);
            fit.add_marked(Kind::MissileBay, 41);
            fit.add_marked(Kind::Pds, 1);
            for t in bays[0].iter_mut().take(6) {
                *t = Some(1);
            }
            // (a few tonnes of what a haven sells, to sell where it is outlawed)
            ship.cargo[crate::market::CONTRABAND] = 3;
        }
    }
    ship.fit = fit;
    ship.bays = bays;
    ship.pds_ammo = [crate::pds::MAGAZINE; 6];
    ship.hull = 1.0;
    ship.fuel = ship.fuel_cap();
}

/// The system a run starts in for loadout `l`: a miner at the nearest
/// mining station, a fighter at the nearest navy's (Aegis, Vanguard), a
/// pirate at the nearest haven, each with a shipyard; the rest where the
/// galaxy starts (which has one).
pub fn home(galaxy: &galaxy::Galaxy, l: Loadout) -> usize {
    let fits = |info: &galaxy::SystemInfo, st: &galaxy::StationInfo| {
        let owner = crate::factions::station_owner(st);
        if !st.shipyard {
            return false;
        }
        match l {
            // (a mining world's or a mining company's station, with rocks
            // to mine about it)
            Loadout::Mining => (st.economy == galaxy::Economy::Mining || st.produce.is_some() || matches!(owner, Some(0 | 1))) && info.asteroids.iter().any(|a| a.ore.is_some()),
            Loadout::Combat => matches!(owner, Some(4 | 5)),
            Loadout::Pirating => owner == Some(crate::factions::PIRATES),
            _ => true,
        }
    };
    if matches!(l, Loadout::Default | Loadout::Trading) {
        return galaxy.start;
    }
    let from = galaxy.systems[galaxy.start].pos;
    (0..galaxy.systems.len())
        .filter(|&i| {
            let info = galaxy::generate_system(&galaxy.systems[i]);
            info.hub().is_some_and(|st| fits(&info, st))
        })
        .min_by(|&a, &b| galaxy.systems[a].pos.distance(from).partial_cmp(&galaxy.systems[b].pos.distance(from)).unwrap())
        .unwrap_or(galaxy.start)
}

/// Where the app is: the start screen (no game loaded), or a run.
#[derive(States, Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AppState {
    #[default]
    Start,
    /// the loading screen, up while the game is built
    Loading,
    Game,
}

/// The loadout picked, for the run about to begin.
#[derive(Resource, Clone, Copy)]
pub struct Chosen(pub Loadout);

/// A dev script goes straight into the game (as the Sokol it always
/// had), unless DRIFTLINE_START is set.
pub fn initial_state(mut next: ResMut<NextState<AppState>>) {
    if std::env::var("DRIFTLINE_SCRIPT").is_ok() && std::env::var("DRIFTLINE_START").is_err() {
        next.set(AppState::Game);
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

/// Turn the worlds and the camera; 1 to 5 to pick, C to continue the
/// latest game, L to the games to load (there 1 to 5 loads one, B or Esc
/// backs out), Q to quit. A game to load (from the game menu's Load
/// game): on to it at once.
#[allow(clippy::too_many_arguments)]
pub fn update(
    pending: Option<Res<crate::savegame::PendingLoad>>,
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut slots: Query<&mut Node, With<TitleSlots>>,
    mut list: Query<&mut crate::savegame::SlotList>,
    mut exit: MessageWriter<AppExit>,
    mut worlds: Query<(&Circling, &mut Transform), Without<StartCamera>>,
    mut camera: Query<&mut Transform, With<StartCamera>>,
    mut next: ResMut<NextState<AppState>>,
) {
    if pending.is_some() {
        next.set(AppState::Loading);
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
    let digits = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5];
    // the games to load, up: a digit loads one; B or Esc backs out
    if let Ok(mut panel) = slots.single_mut() {
        if panel.display != Display::None {
            if keys.just_pressed(KeyCode::Escape) || keys.just_pressed(KeyCode::KeyB) {
                panel.display = Display::None;
            } else if let Some(k) = digits.iter().take(crate::savegame::SLOTS).position(|&d| keys.just_pressed(d)) {
                if let Ok(save) = crate::savegame::read(k) {
                    commands.insert_resource(crate::savegame::PendingLoad(save));
                    next.set(AppState::Loading);
                }
            }
            return;
        }
        if keys.just_pressed(KeyCode::KeyL) && crate::savegame::slots().iter().any(|st| !matches!(st, crate::savegame::SlotState::Empty)) {
            panel.display = Display::Flex;
            for mut l in list.iter_mut() {
                l.built = false;
            }
            return;
        }
    }
    if keys.just_pressed(KeyCode::KeyC) {
        if let Some(save) = crate::savegame::latest().and_then(|(k, _)| crate::savegame::read(k).ok()) {
            commands.insert_resource(crate::savegame::PendingLoad(save));
            next.set(AppState::Loading);
            return;
        }
    }
    if keys.just_pressed(KeyCode::KeyQ) {
        exit.write(AppExit::Success);
        return;
    }
    for (k, l) in Loadout::ALL.iter().enumerate() {
        if keys.just_pressed(digits[k]) {
            pick(&mut commands, &mut next, *l);
            return;
        }
    }
}

/// Start with loadout `l`: on to the game (built then, `begin_run` fitting
/// the ship).
fn pick(commands: &mut Commands, next: &mut NextState<AppState>, l: Loadout) {
    commands.insert_resource(Chosen(l));
    next.set(AppState::Loading);
}

/// the loading screen's parts
#[derive(Component)]
pub struct LoadingPart;

/// The loading screen: what is being made ready (building the game takes
/// a moment, the screen standing still meanwhile).
pub fn spawn_loading(mut commands: Commands, chosen: Option<Res<Chosen>>, pending: Option<Res<crate::savegame::PendingLoad>>) {
    commands.spawn((Camera2d, LoadingPart));
    let what = match (&pending, &chosen) {
        (Some(_), _) => "Restoring your saved game".to_string(),
        (None, Some(c)) => format!("A new run: the {} start", c.0.title().to_lowercase()),
        _ => "A new run".to_string(),
    };
    let steps = [
        "charting the galaxy: its stars, and the jump routes between them",
        "building the system: its star, its worlds and moons, the asteroids",
        "raising the stations, and the objects in orbit",
        "putting the traffic on its routes: freighters, miners, patrols, raiders",
        "drawing up the markets and the mission boards",
        "fuelling your ship and warming her systems",
    ];
    commands
        .spawn((
            Node { width: Val::Percent(100.0), height: Val::Percent(100.0), flex_direction: FlexDirection::Column, justify_content: JustifyContent::Center, padding: UiRect::left(Val::Percent(12.0)), row_gap: Val::Px(10.0), ..default() },
            BackgroundColor(Color::srgb(0.0, 0.02, 0.03)),
            LoadingPart,
        ))
        .with_children(|r| {
            r.spawn((Text::new("DRIFTLINE"), TextFont::from_font_size(40.0), TextColor(GREEN)));
            r.spawn((Text::new(format!("{what}...")), TextFont::from_font_size(20.0), TextColor(Color::srgb(1.0, 0.8, 0.4)), Node { margin: UiRect::bottom(Val::Px(14.0)), ..default() }));
            for s in steps {
                r.spawn((Text::new(format!("-  {s}")), TextFont::from_font_size(15.0), TextColor(Color::srgb(0.6, 0.75, 0.66))));
            }
        });
}

/// Show the loading screen for a few frames (so it is on screen), then on
/// to the game, which is built in one go.
pub fn loading(mut frames: Local<u32>, mut next: ResMut<NextState<AppState>>) {
    *frames += 1;
    if *frames >= 3 {
        *frames = 0;
        next.set(AppState::Game);
    }
}

pub fn despawn_loading(mut commands: Commands, parts: Query<Entity, With<LoadingPart>>) {
    for e in parts.iter() {
        commands.entity(e).despawn();
    }
}

/// The game has just been built: fit the ship as picked (a dev script's
/// run, with none picked, keeps the Sokol it always had).
pub fn begin_run(mut commands: Commands, chosen: Option<Res<Chosen>>, pending: Option<Res<crate::savegame::PendingLoad>>, mut ship: ResMut<Ship>, model: Res<SystemModel>, mut msg: ResMut<Message>) {
    // a saved game: the markets and the asteroids as they were
    if let Some(p) = pending {
        commands.insert_resource(p.0.stocks.clone());
        commands.insert_resource(p.0.deposits.clone());
        commands.insert_resource(p.0.missions.clone());
        commands.insert_resource(p.0.objects.clone());
        commands.remove_resource::<crate::savegame::PendingLoad>();
        msg.log.clear();
        msg.show(format!("Game loaded: docked at {}.", model.bodies[ship.station].name));
        return;
    }
    let Some(c) = chosen else { return };
    apply(&mut ship, c.0);
    commands.insert_resource(crate::missions::Missions::default());
    commands.remove_resource::<Chosen>();
    let class = &crate::ships::CLASSES[ship.class];
    msg.show(format!("Docked at {} in your {} ({}). O: station screen, L: undock, F1: help.", model.bodies[ship.station].name, class.name, class.kind));
}

pub fn despawn_parts(mut commands: Commands, parts: Query<Entity, With<StartPart>>) {
    for e in parts.iter() {
        commands.entity(e).despawn();
    }
}

/// The run is over: everything of the game goes (every entity with a
/// place in the world or on the screen), and its state goes back to as
/// it was before the first run, so the next is built from scratch.
pub fn teardown(world: &mut World) {
    let doomed: Vec<Entity> = world
        .query_filtered::<Entity, (Or<(With<Transform>, With<Node>, With<GlobalTransform>)>, Without<bevy::window::Window>, Without<ChildOf>)>()
        .iter(world)
        .collect();
    for e in doomed {
        if let Ok(em) = world.get_entity_mut(e) {
            em.despawn();
        }
    }
    fn reset<T: Resource + FromWorld>(world: &mut World) {
        let v = T::from_world(world);
        world.insert_resource(v);
    }
    reset::<crate::jump_fx::JumpSeq>(world);
    reset::<crate::camera::View>(world);
    reset::<crate::map::MapState>(world);
    reset::<crate::station_ui::StationScreen>(world);
    reset::<crate::market::Stocks>(world);
    reset::<crate::drone::Drones>(world);
    reset::<crate::drone::Deposits>(world);
    reset::<crate::objects::Objects>(world);
    reset::<crate::objects::Here>(world);
    reset::<crate::weapons::Missiles>(world);
    reset::<crate::weapons::FireRequest>(world);
    reset::<crate::pds::Guns>(world);
    reset::<crate::death::DeathScreen>(world);
    reset::<crate::railgun::Rail>(world);
    reset::<crate::weapons::DevCrate>(world);
    reset::<crate::jettison::Queue>(world);
    reset::<crate::cargo_screen::CargoScreen>(world);
    world.remove_resource::<Ship>();
}

/// The screen: its scene (a random star, a few of its worlds, the sky),
/// the image it renders into across the screen, the title and the menu.
pub fn spawn(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>) {
    let (commands, meshes, materials, images) = (&mut commands, &mut *meshes, &mut *materials, &mut *images);
    let galaxy = &galaxy::generate_galaxy(galaxy::GALAXY_SEED);
    let layer = RenderLayers::layer(START_LAYER);
    // the star: one of the galaxy's, by the clock
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64);
    let mut rng = crate::rng::Rng::new(seed);
    let sys = &galaxy.systems[rng.int(0, galaxy.systems.len() as i64 - 1) as usize];
    let info = galaxy::generate_system(sys);
    let c = info.star.color;

    commands.spawn((
        Camera3d::default(),
        Camera { clear_color: ClearColorConfig::Custom(Color::BLACK), ..default() },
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
            StartPart,
        ))
        .with_children(|s| {
            // the slots to load, over the rest (Load game)
            s.spawn((
                Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, display: Display::None, ..default() },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
                GlobalZIndex(5),
                TitleSlots,
            ))
            .with_children(|o| {
                o.spawn((
                    Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), padding: UiRect::axes(Val::Px(20.0), Val::Px(16.0)), border: UiRect::all(Val::Px(1.0)), width: Val::Px(380.0), ..default() },
                    BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.6)),
                    BackgroundColor(Color::srgba(0.0, 0.06, 0.03, 0.95)),
                ))
                .with_children(|p| {
                    p.spawn((Text::new("LOAD GAME: pick a slot (1-5)"), TextFont::from_font_size(16.0), TextColor(GREEN), Node { align_self: AlignSelf::Center, ..default() }, bevy::picking::Pickable::IGNORE));
                    // (a box of its own size: a long reason a slot won't load scrolls)
                    crate::scroll::scroll_box(p, Node { height: Val::Px(300.0), flex_shrink: 0.0, ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() }, crate::savegame::SlotList { save: false, built: true }, |_| {});
                    title_button(p, "Back (B)").observe(|ev: On<PointerClick>, mut panel: Single<&mut Node, With<TitleSlots>>| {
                        if ev.button == bevy::picking::pointer::PointerButton::Primary {
                            panel.display = Display::None;
                        }
                    });
                });
            });
            s.spawn((
                Text::new(format!("version {}", crate::savegame::version_label())),
                TextFont::from_font_size(11.0),
                TextColor(DIM),
                Node { position_type: PositionType::Absolute, right: Val::Px(10.0), bottom: Val::Px(8.0), ..default() },
                bevy::picking::Pickable::IGNORE,
            ));
            s.spawn((Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(6.0), margin: UiRect::top(Val::Px(48.0)), ..default() }, bevy::picking::Pickable::IGNORE)).with_children(|top| {
                top.spawn((Text::new("D R I F T L I N E"), TextFont::from_font_size(48.0), TextColor(GREEN), bevy::picking::Pickable::IGNORE));
                top.spawn((Text::new(format!("{}  -  {}", sys.name, info.star_label())), TextFont::from_font_size(13.0), TextColor(DIM), bevy::picking::Pickable::IGNORE));
            });
            s.spawn((Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(10.0), margin: UiRect::bottom(Val::Px(48.0)), ..default() }, bevy::picking::Pickable::IGNORE)).with_children(|bottom| {
                bottom.spawn((Text::new("CHOOSE HOW TO START"), TextFont::from_font_size(14.0), TextColor(DIM), bevy::picking::Pickable::IGNORE));
                bottom.spawn((Node { column_gap: Val::Px(12.0), ..default() }, bevy::picking::Pickable::IGNORE)).with_children(|row| {
                    for (k, l) in Loadout::ALL.iter().copied().enumerate() {
                        row.spawn((
                            Node { width: Val::Px(228.0), flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), padding: UiRect::all(Val::Px(12.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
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
                        .observe(move |ev: On<PointerClick>, mut commands: Commands, mut next: ResMut<NextState<AppState>>| {
                            if ev.button == bevy::picking::pointer::PointerButton::Primary {
                                pick(&mut commands, &mut next, l);
                            }
                        });
                    }
                });
                // the saved games: Continue (the latest), Load game (any
                // slot)
                let latest = crate::savegame::latest();
                let any = crate::savegame::slots().iter().any(|st| !matches!(st, crate::savegame::SlotState::Empty));
                bottom.spawn((Node { column_gap: Val::Px(10.0), margin: UiRect::top(Val::Px(8.0)), ..default() }, bevy::picking::Pickable::IGNORE)).with_children(|row| {
                    if let Some((k, about)) = latest {
                        title_button(row, &format!("Continue (C)  {about}")).observe(move |ev: On<PointerClick>, mut commands: Commands, mut next: ResMut<NextState<AppState>>| {
                            if ev.button == bevy::picking::pointer::PointerButton::Primary {
                                if let Ok(save) = crate::savegame::read(k) {
                                    commands.insert_resource(crate::savegame::PendingLoad(save));
                                    next.set(AppState::Loading);
                                }
                            }
                        });
                    }
                    title_button(row, "Gallery (G)").observe(|ev: On<PointerClick>, mut g: ResMut<crate::gallery::Gallery>| {
                        if ev.button == bevy::picking::pointer::PointerButton::Primary {
                            g.open = true;
                        }
                    });
                    if any {
                        title_button(row, "Load game (L)").observe(|ev: On<PointerClick>, mut panel: Single<&mut Node, With<TitleSlots>>, mut list: Single<&mut crate::savegame::SlotList>| {
                            if ev.button == bevy::picking::pointer::PointerButton::Primary {
                                panel.display = Display::Flex;
                                list.built = false;
                            }
                        });
                    }
                });
                // quit the game
                bottom
                    .spawn((
                        Node { padding: UiRect::axes(Val::Px(28.0), Val::Px(6.0)), border: UiRect::all(Val::Px(1.0)), margin: UiRect::top(Val::Px(8.0)), ..default() },
                        BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.6)),
                        BackgroundColor(PANEL),
                    ))
                    .with_children(|b| {
                        b.spawn((Text::new("Quit (Q)"), TextFont::from_font_size(16.0), TextColor(GREEN), bevy::picking::Pickable::IGNORE));
                    })
                    .observe(|ev: On<PointerOver>, mut bg: Query<&mut BackgroundColor>| {
                        if let Ok(mut b) = bg.get_mut(ev.entity) {
                            b.0 = LIT;
                        }
                    })
                    .observe(|ev: On<PointerOut>, mut bg: Query<&mut BackgroundColor>| {
                        if let Ok(mut b) = bg.get_mut(ev.entity) {
                            b.0 = PANEL;
                        }
                    })
                    .observe(|ev: On<PointerClick>, mut exit: MessageWriter<AppExit>| {
                        if ev.button == bevy::picking::pointer::PointerButton::Primary {
                            exit.write(AppExit::Success);
                        }
                    });
            });
        });
}

/// the title screen's slots to load (Load game)
#[derive(Component)]
pub struct TitleSlots;

/// A button on the title screen, lit under the pointer.
fn title_button<'a>(p: &'a mut ChildSpawnerCommands, label: &str) -> EntityCommands<'a> {
    let mut e = p.spawn((
        Node { padding: UiRect::axes(Val::Px(22.0), Val::Px(6.0)), border: UiRect::all(Val::Px(1.0)), justify_content: JustifyContent::Center, ..default() },
        BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.8)),
        BackgroundColor(PANEL),
    ));
    e.with_children(|b| {
        b.spawn((Text::new(label), TextFont::from_font_size(16.0), TextColor(GREEN), bevy::picking::Pickable::IGNORE));
    })
    .observe(|ev: On<PointerOver>, mut bg: Query<&mut BackgroundColor>| {
        if let Ok(mut b) = bg.get_mut(ev.entity) {
            b.0 = LIT;
        }
    })
    .observe(|ev: On<PointerOut>, mut bg: Query<&mut BackgroundColor>| {
        if let Ok(mut b) = bg.get_mut(ev.entity) {
            b.0 = PANEL;
        }
    });
    e
}

/// a choice on the menu, lit under the pointer
#[derive(Component)]
pub struct StartCard;

#[cfg(test)]
mod tests {
    use super::*;

    /// Each start at a station of its kind: the miner's a mining one, the
    /// fighter's a navy's, the pirate's a haven; the rest where the galaxy
    /// starts.
    #[test]
    fn careers_start_at_their_kind_of_station() {
        let g = galaxy::generate_galaxy(galaxy::GALAXY_SEED);
        assert_eq!(home(&g, Loadout::Default), g.start);
        assert_eq!(home(&g, Loadout::Trading), g.start);
        let hub = |l| galaxy::generate_system(&g.systems[home(&g, l)]).hub().cloned().expect("a station");
        // (every start with a shipyard)
        for l in Loadout::ALL {
            assert!(hub(l).shipyard, "{l:?}");
        }
        let m = hub(Loadout::Mining);
        assert!(m.economy == galaxy::Economy::Mining || m.produce.is_some() || matches!(crate::factions::station_owner(&m), Some(0 | 1)));
        assert_ne!(home(&g, Loadout::Mining), g.start);
        assert!(matches!(crate::factions::station_owner(&hub(Loadout::Combat)), Some(4 | 5)));
        assert_eq!(crate::factions::station_owner(&hub(Loadout::Pirating)), Some(crate::factions::PIRATES));
    }
}
