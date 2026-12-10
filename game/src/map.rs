//! The star maps (M), in three views:
//!
//! - Galaxy (F2): every system on a grid in light years. A circle shows how
//!   far the ship can jump (the drive's range or the fuel, whichever is
//!   less); systems inside it are bright and named. Click a system for its
//!   details; one in reach becomes the jump destination (J jumps).
//! - System (F3): the current system from above, every body on its orbit
//!   round the star (and the stations on their orbits round their worlds
//!   and rocks), and
//!   the ship. Click a body to make it the target; the Autopilot button (or
//!   P) flies there.
//! - Profile (F4): the bodies in a row, left to right by distance from the
//!   star, sized by their real size (on a compressed scale), each with its
//!   stations above it and its moons and rocks (and theirs) under it. Click one to select it, as in the system view.
//!
//! The galaxy and system views pan with a left drag and zoom with the
//! scroll wheel, about the pointer. Lines are drawn with gizmos by a second
//! camera over the scene; names, tabs and panels are UI on top.

use crate::autopilot;
use crate::galaxy::{self, Galaxy, JUMP_RANGE, Look, StarClass};
use crate::player::{Message, SimClock, Ship};
use crate::world::{BodyKind, SystemModel};
use bevy::camera::visibility::RenderLayers;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::math::{DVec2, DVec3};
use bevy::picking::events::PointerClick;
use bevy::prelude::*;
use bevy::ui::IsDefaultUiCamera;
use bevy::window::PrimaryWindow;

/// tonnes of fuel per light year (as in player.rs)
const BG: Color = Color::srgb(0.01, 0.015, 0.03);
const GRID: Color = Color::srgba(0.3, 0.6, 0.45, 0.18);
const GRID_TEXT: Color = Color::srgba(0.45, 0.8, 0.6, 0.6);
const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const AMBER: Color = Color::srgb(1.0, 0.8, 0.4);
const DIM: Color = Color::srgba(0.6, 0.7, 0.75, 0.45);
const ORBIT: Color = Color::srgba(0.5, 0.75, 0.9, 0.3);

/// room left at the foot, bottom right, for the time bar (timebar.rs)
const TIMEBAR_W: f32 = 360.0;
/// the messages panel: how far up from the foot (over the help), and how
/// tall it is all told
const MESSAGES_BOTTOM: f32 = 50.0;
const MESSAGES_PANEL_H: f32 = 165.0;

/// Whether the pointer is over one of the map's panels, which take their
/// own clicks and wheel: the tabs, the map time row, the details, the
/// messages, the time bar.
fn over_panels(mode: MapMode, cursor: Vec2, size: Vec2) -> bool {
    cursor.y < 44.0
        || (mode == MapMode::System && cursor.y < 76.0 && cursor.x < 520.0)
        || (cursor.x > size.x - 400.0 && cursor.y > size.y - 340.0)
        || (cursor.x < 14.0 + crate::hud::LEFT_W_PX + 4.0 && cursor.y > size.y - MESSAGES_BOTTOM - MESSAGES_PANEL_H)
        || (cursor.x > size.x - TIMEBAR_W && cursor.y > size.y - 30.0)
}

#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct MapGizmos;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MapMode {
    Galaxy,
    System,
    Profile,
}

#[derive(Resource)]
pub struct MapState {
    pub open: bool,
    pub mode: MapMode,
    /// galaxy view: a camera orbiting `g_target` (light years) at `g_dist`,
    /// `g_yaw` round the galactic pole and `g_pitch` above the plane
    g_target: DVec3,
    g_yaw: f64,
    g_pitch: f64,
    g_dist: f64,
    /// the galaxy system picked for details
    g_pick: Option<usize>,
    /// system view: metres (x, z) at the middle, pixels per metre; fitted
    /// afresh for each system
    s_centre: DVec2,
    s_scale: f64,
    s_fitted: Option<usize>,
    /// how far the pointer moved since the left button went down
    drag: f32,
    /// the profile row was built for this system
    profile_for: Option<usize>,
    /// star colours, worked out once
    star_colours: Vec<[f32; 3]>,
    /// where each band's name goes (a system well inside it)
    band_labels: Vec<(galaxy::Band, DVec3)>,
    /// the system picked on the galaxy map, when it is not the one the
    /// ship is in: the system and profile views show it
    remote: Option<SystemModel>,
    /// the body picked in that system, for its details
    remote_pick: Option<usize>,
    /// the autopilot was flying last frame (engaging it closes the map)
    was_flying: bool,
    /// map time: the system view can run ahead of the game clock, to show
    /// where the bodies will be; this far ahead, s
    sim_ahead: f64,
    /// how fast map time runs (an index into SIM_RATES), and whether it runs
    sim_rate: usize,
    sim_running: bool,
}

/// map time rates: game seconds per real second, and a name
const SIM_RATES: [(f64, &str); 6] = [
    (3_600.0, "1 hour/s"),
    (86_400.0, "1 day/s"),
    (7.0 * 86_400.0, "1 week/s"),
    (30.0 * 86_400.0, "1 month/s"),
    (365.25 * 86_400.0 / 4.0, "3 months/s"),
    (365.25 * 86_400.0, "1 year/s"),
];

impl Default for MapState {
    fn default() -> Self {
        MapState {
            open: false,
            mode: MapMode::Galaxy,
            g_target: DVec3::ZERO,
            g_yaw: 0.0,
            g_pitch: 0.9,
            g_dist: 0.0,
            g_pick: None,
            s_centre: DVec2::ZERO,
            s_scale: 0.0,
            s_fitted: None,
            drag: 0.0,
            profile_for: None,
            star_colours: Vec::new(),
            band_labels: Vec::new(),
            remote: None,
            remote_pick: None,
            was_flying: false,
            sim_ahead: 0.0,
            sim_rate: 2,
            sim_running: false,
        }
    }
}

#[derive(Component)]
pub struct MapCamera;
#[derive(Component)]
pub struct MapRoot;
#[derive(Component)]
pub struct MapTitle;
#[derive(Component)]
pub struct MapInfo;
#[derive(Component)]
pub struct MapInfoText;
#[derive(Component)]
pub struct AutopilotButton;
#[derive(Component)]
pub struct MapTab(MapMode);
/// the layer the per-frame labels go in
#[derive(Component)]
pub struct MapLabels;
#[derive(Component)]
pub struct MapLabel;
/// the row of bodies in the profile view
#[derive(Component)]
pub struct ProfileRow;
/// a body in the profile view; clicking selects it
#[derive(Component)]
pub struct ProfileBody(usize);
#[derive(Component)]
pub struct MapHelp;
/// the map time controls (system view)
#[derive(Component)]
pub struct TimeBar;
#[derive(Component)]
pub struct TimeText;
#[derive(Component)]
pub struct PlayText;

/// the missions' markers' colour
const MISSION: Color = Color::srgb(1.0, 0.45, 0.9);

fn text(size: f32, color: Color) -> (TextFont, TextColor) {
    (TextFont::from_font_size(size), TextColor(color))
}

pub fn setup(mut commands: Commands, mut gizmo_config: ResMut<GizmoConfigStore>) {
    gizmo_config.config_mut::<MapGizmos>().0.render_layers = RenderLayers::layer(1);
    gizmo_config.config_mut::<MapGizmos>().0.line.width = 1.5;
    // over the 3D view; it draws the map when open, and the UI always
    commands.spawn((
        Camera2d,
        Camera {
            order: 2,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderLayers::layer(1),
        IsDefaultUiCamera,
        MapCamera,
    ));
    // the galaxy view's own 3D camera, under the map's lines and names:
    // the bands, translucent slabs over the space each takes
    commands.spawn((
        Camera3d::default(),
        Camera { order: 1, is_active: false, clear_color: ClearColorConfig::Custom(BG), ..default() },
        Projection::Perspective(PerspectiveProjection { fov: 2.0 * (0.5f32 / 0.95).atan(), near: 0.1, far: 5000.0, ..default() }),
        bevy::core_pipeline::tonemapping::Tonemapping::None,
        Transform::default(),
        RenderLayers::layer(BAND_LAYER),
        BandCamera,
    ));

    let root = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            GlobalZIndex(5),
            Visibility::Hidden,
            MapRoot,
        ))
        .id();
    commands.entity(root).with_children(|r| {
        r.spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            MapLabels,
        ));
        // the profile row, filled in when shown
        r.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Percent(28.0),
                width: Val::Percent(100.0),
                height: Val::Percent(44.0),
                justify_content: JustifyContent::SpaceEvenly,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            ProfileRow,
        ));
        // title, top left
        r.spawn((
            Text::new(""),
            text(16.0, GREEN),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                top: Val::Px(12.0),
                ..default()
            },
            MapTitle,
        ));
        // tabs, top right
        r.spawn(Node {
            position_type: PositionType::Absolute,
            right: Val::Px(14.0),
            top: Val::Px(10.0),
            column_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|t| {
            for (mode, label) in [
                (MapMode::Galaxy, "F2 galaxy"),
                (MapMode::System, "F3 system"),
                (MapMode::Profile, "F4 profile"),
            ] {
                t.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BorderColor::all(GREEN),
                    BackgroundColor(Color::NONE),
                    MapTab(mode),
                ))
                .observe(move |_: On<PointerClick>, mut map: ResMut<MapState>| map.mode = mode)
                .with_children(|b| {
                    b.spawn((Text::new(label), text(14.0, GREEN)));
                });
            }
        });
        // details of the picked object, bottom right
        r.spawn((
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(14.0),
                bottom: Val::Px(34.0),
                // (a box of its own size, the details scrolling in it)
                width: Val::Px(380.0),
                height: Val::Px(300.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                padding: UiRect::all(Val::Px(10.0)),
                border: UiRect::all(Val::Px(1.0)),
                display: Display::None,
                ..default()
            },
            BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.5)),
            BackgroundColor(Color::srgba(0.0, 0.05, 0.03, 0.85)),
            MapInfo,
        ))
        .with_children(|p| {
            crate::scroll::scroll_box(p, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, ..default() }, (), |t| {
                t.spawn((Text::new(""), text(14.0, GREEN), MapInfoText));
            });
            p.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BorderColor::all(AMBER),
                BackgroundColor(Color::srgba(0.3, 0.2, 0.0, 0.5)),
                AutopilotButton,
            ))
            .observe(
                |_: On<PointerClick>,
                 mut ship: ResMut<Ship>,
                 model: Res<SystemModel>,
                 mut msg: ResMut<Message>| { engage(&mut ship, &model, &mut msg) },
            )
            .with_children(|b| {
                b.spawn((Text::new("Autopilot (P)"), text(14.0, AMBER)));
            });
        });
        r.spawn((
            Text::new(""),
            text(13.0, Color::srgb(0.7, 0.8, 0.75)),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(14.0),
                // (short of the time bar, bottom right)
                right: Val::Px(TIMEBAR_W),
                bottom: Val::Px(8.0),
                ..default()
            },
            MapHelp,
        ));
        // the messages, as in the flight display, bottom left
        crate::hud_window::panel(
            r,
            "Messages",
            Node { position_type: PositionType::Absolute, left: Val::Px(14.0), bottom: Val::Px(MESSAGES_BOTTOM), width: Val::Px(crate::hud::LEFT_W_PX), ..default() },
            (),
            crate::hud::messages_body,
        );
        // map time: now, slower, play / pause, faster, and where it is
        r.spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(46.0),
                left: Val::Px(14.0),
                column_gap: Val::Px(6.0),
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            TimeBar,
        ))
        .with_children(|bar| {
            let button = |bar: &mut ChildSpawnerCommands, label: &str, action: fn(&mut MapState), play: bool| {
                let mut b = bar.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        min_width: Val::Px(34.0),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BorderColor::all(GREEN),
                    BackgroundColor(Color::srgba(0.0, 0.05, 0.03, 0.85)),
                ));
                b.observe(move |_: On<PointerClick>, mut map: ResMut<MapState>| action(&mut map));
                b.with_children(|t| {
                    if play {
                        t.spawn((Text::new(label), text(13.0, GREEN), PlayText));
                    } else {
                        t.spawn((Text::new(label), text(13.0, GREEN)));
                    }
                });
            };
            button(bar, "now", time_now, false);
            button(bar, "<<", time_slower, false);
            button(bar, "play", time_play, true);
            button(bar, ">>", time_faster, false);
            bar.spawn((Text::new(""), text(13.0, GREEN), TimeText));
        });
    });
}

fn time_now(map: &mut MapState) {
    map.sim_ahead = 0.0;
    map.sim_running = false;
}
fn time_slower(map: &mut MapState) {
    map.sim_rate = map.sim_rate.saturating_sub(1);
}
fn time_faster(map: &mut MapState) {
    map.sim_rate = (map.sim_rate + 1).min(SIM_RATES.len() - 1);
}
fn time_play(map: &mut MapState) {
    map.sim_running = !map.sim_running;
}

/// What the galaxy map's hover box tells of system `i`: the factions
/// with stations there, then each station (its kind, whose).
fn hover_text(galaxy: &Galaxy, i: usize) -> String {
    let info = galaxy::generate_system(&galaxy.systems[i]);
    let band = galaxy.systems[i].band.name().to_uppercase();
    if info.stations.is_empty() {
        return format!("{band}\nno stations");
    }
    let mut owners: Vec<&str> = Vec::new();
    for st in &info.stations {
        let o = crate::factions::station_owner(st).map_or("independent", |f| crate::factions::FACTIONS[f as usize].name);
        if !owners.contains(&o) {
            owners.push(o);
        }
    }
    let mut s = format!("{band}\nFACTIONS: {}\nSTATIONS", owners.join(", "));
    for st in &info.stations {
        let o = crate::factions::station_owner(st).map_or("independent", |f| crate::factions::FACTIONS[f as usize].name);
        s += &format!("\n  {}  {} ({})", st.name, station_kind(st), o);
    }
    s
}

/// Keep `map.remote` in step with the system picked on the galaxy map.
fn ensure_remote(map: &mut MapState, galaxy: &Galaxy, model: &SystemModel) {
    match map.g_pick.filter(|&i| i != model.index) {
        None => map.remote = None,
        Some(i) => {
            if map.remote.as_ref().map(|r| r.index) != Some(i) {
                map.remote = Some(SystemModel::new(galaxy, i));
                map.remote_pick = None;
            }
        }
    }
}

/// screen position (logical px, top left origin) to gizmo coordinates
fn to_gizmo(p: Vec2, size: Vec2) -> Vec2 {
    Vec2::new(p.x - size.x * 0.5, size.y * 0.5 - p.y)
}

fn star_colour(class: StarClass) -> [f32; 3] {
    match class {
        StarClass::M => [1.0, 0.55, 0.4],
        StarClass::K => [1.0, 0.75, 0.5],
        StarClass::G => [1.0, 0.95, 0.75],
        StarClass::F => [0.95, 0.97, 1.0],
        StarClass::A => [0.75, 0.85, 1.0],
        StarClass::N => [0.6, 0.75, 1.0],
    }
}

fn look_colour(look: Option<Look>) -> Color {
    match look.unwrap_or(Look::Rock) {
        Look::Terran => Color::srgb(0.3, 0.55, 0.85),
        Look::Barren => Color::srgb(0.6, 0.55, 0.5),
        Look::Desert => Color::srgb(0.85, 0.62, 0.38),
        Look::Lava => Color::srgb(0.85, 0.3, 0.1),
        Look::Toxic => Color::srgb(0.85, 0.78, 0.45),
        Look::Ice => Color::srgb(0.82, 0.9, 0.97),
        Look::Jovian => Color::srgb(0.85, 0.68, 0.48),
        Look::Saturnian => Color::srgb(0.9, 0.82, 0.62),
        Look::IceGiant => Color::srgb(0.45, 0.72, 0.85),
        Look::Rock => Color::srgb(0.6, 0.5, 0.42),
        Look::Carbonaceous => Color::srgb(0.3, 0.28, 0.27),
        Look::Metallic => Color::srgb(0.7, 0.72, 0.76),
    }
}

/// a moon or rock round a planet (not the star)
/// The stations orbiting body `i`.
fn stations_of(model: &SystemModel, i: usize) -> Vec<usize> {
    model.stations.iter().copied().filter(|&st| model.bodies[st].orbit.is_some_and(|o| o.parent == i)).collect()
}

/// A station's kind in a word or two: "station", "shipyard", "mining
/// station".
fn station_kind(st: &galaxy::StationInfo) -> &'static str {
    if st.produce.is_some() {
        "mining station"
    } else if st.shipyard {
        "station, shipyard"
    } else {
        "station"
    }
}

fn is_satellite(b: &crate::world::Body) -> bool {
    matches!(b.kind, BodyKind::Moon | BodyKind::Asteroid) && b.orbit.is_some_and(|o| o.parent != crate::world::CENTRE)
}

/// how far the ship can jump now: the drive's range, or the fuel's
fn reach(ship: &Ship) -> f64 {
    ship.jump_range().min(ship.fuel_reach())
}

/// M opens and closes the map, the left and right arrows step through its
/// views, F2-F4 pick one; the pointer pans, zooms
/// and picks.
#[allow(clippy::too_many_arguments)]
pub fn input(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    window: Single<&Window, With<PrimaryWindow>>,
    galaxy: Res<Galaxy>,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    mut ship: ResMut<Ship>,
    mut map: ResMut<MapState>,
    mut msg: ResMut<Message>,
) {
    // the autopilot engaged (P, or the button): the map closes, to watch
    // it fly
    let flying = ship.autopilot.is_some() || ship.intercept.is_some();
    if flying && !map.was_flying {
        map.open = false;
    }
    map.was_flying = flying;
    // M opens and closes the map (it opens on the view last shown); open,
    // the left and right arrows step through its views: galaxy, system,
    // profile, round again
    if keys.just_pressed(KeyCode::KeyM) {
        map.open = !map.open;
    }
    let step = keys.just_pressed(KeyCode::ArrowRight) as i32 - keys.just_pressed(KeyCode::ArrowLeft) as i32;
    if map.open && step != 0 {
        const VIEWS: [MapMode; 3] = [MapMode::Galaxy, MapMode::System, MapMode::Profile];
        let at = VIEWS.iter().position(|&m| m == map.mode).unwrap_or(0) as i32;
        map.mode = VIEWS[(at + step).rem_euclid(3) as usize];
    }
    if keys.just_pressed(KeyCode::Escape) {
        map.open = false;
    }
    for (key, mode) in [(KeyCode::F2, MapMode::Galaxy), (KeyCode::F3, MapMode::System), (KeyCode::F4, MapMode::Profile)] {
        if keys.just_pressed(key) {
            map.open = true;
            map.mode = mode;
        }
    }
    if !map.open {
        return;
    }
    // map time keys (system view): , slower, . faster, / play or pause,
    // backspace back to now
    if map.mode == MapMode::System {
        if keys.just_pressed(KeyCode::Comma) {
            time_slower(&mut map);
        }
        if keys.just_pressed(KeyCode::Period) {
            time_faster(&mut map);
        }
        if keys.just_pressed(KeyCode::Slash) {
            time_play(&mut map);
        }
        if keys.just_pressed(KeyCode::Backspace) {
            time_now(&mut map);
        }
    }

    let size = window.size();
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    // the panels and tabs take their own clicks
    let over_ui = over_panels(map.mode, cursor, size);
    if mouse.just_pressed(MouseButton::Left) {
        map.drag = 0.0;
    }
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 24.0,
    } as f64;
    let zoom = if over_ui { 1.0 } else { (lines * 0.15).exp() };
    let drag = if mouse.pressed(MouseButton::Left) && !over_ui { motion.delta } else { Vec2::ZERO };
    map.drag += drag.length();
    let clicked = mouse.just_released(MouseButton::Left) && map.drag <= 4.0 && !over_ui;
    let from_mid = (cursor - size * 0.5).as_dvec2();

    match map.mode {
        MapMode::Galaxy => {
            fit_galaxy(&mut map, &galaxy, &model);
            // left drag turns the view; right drag, middle drag or shift and
            // a left drag slide it across the plane; the wheel zooms
            let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
            if !shift {
                map.g_yaw -= drag.x as f64 * 0.006;
                map.g_pitch = (map.g_pitch + drag.y as f64 * 0.006).clamp(0.08, 1.55);
            }
            let sliding = mouse.pressed(MouseButton::Right) || mouse.pressed(MouseButton::Middle) || (shift && mouse.pressed(MouseButton::Left));
            if sliding && !over_ui {
                let d = motion.delta.as_dvec2() * map.g_dist * 0.0016;
                let (sy, cy) = map.g_yaw.sin_cos();
                let right = DVec3::new(cy, -sy, 0.0);
                let ahead = DVec3::new(sy, cy, 0.0);
                map.g_target -= right * d.x - ahead * d.y;
            }
            map.g_dist = (map.g_dist / zoom).clamp(3.0, 420.0);
            if clicked {
                let view = galaxy_view(&map, size);
                let near = galaxy
                    .systems
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| view.project(s.pos).map(|(p, _)| (i, p.distance(cursor))))
                    .filter(|(_, d)| *d < 14.0)
                    .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
                map.g_pick = near.map(|n| n.0);
                if let Some(i) = map.g_pick {
                    let ly = galaxy.systems[i].pos.distance(galaxy.systems[model.index].pos);
                    if i != model.index && ly <= reach(&ship) {
                        ship.jump_dest = Some(i);
                        msg.show(format!("Jump destination: {} (J to jump).", galaxy.systems[i].name));
                    }
                }
            }
        }
        MapMode::System => {
            ensure_remote(&mut map, &galaxy, &model);
            let remote = map.remote.take();
            let shown = remote.as_ref().unwrap_or(&*model);
            fit_system(&mut map, shown, size);
            let k = map.s_scale;
            map.s_centre -= DVec2::new(drag.x as f64, drag.y as f64) / k;
            if zoom != 1.0 {
                let under = map.s_centre + from_mid / map.s_scale;
                map.s_scale = (map.s_scale * zoom).clamp(1e-12, 1e-2);
                map.s_centre = under - from_mid / map.s_scale;
            }
            if clicked {
                let spots = system_spots(&map, shown, &ship, clock.t + map.sim_ahead, size);
                let near = spots
                    .iter()
                    .map(|(i, p, _)| (*i, p.distance(cursor)))
                    .filter(|(_, d)| *d < 16.0)
                    .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
                if let Some((i, _)) = near {
                    if remote.is_some() {
                        map.remote_pick = Some(i);
                    } else {
                        select(&mut ship, &model, i, &mut msg);
                    }
                }
            }
            map.remote = remote;
        }
        MapMode::Profile => {}
    }
}

/// clicking a body in the profile view selects it (or, in a system the
/// ship is not in, just shows its details)
fn pick_body(i: usize) -> impl FnMut(On<PointerClick>, ResMut<Ship>, Res<SystemModel>, ResMut<Message>, ResMut<MapState>) {
    move |_, mut ship, model, mut msg, mut map| {
        if map.remote.is_some() {
            map.remote_pick = Some(i);
        } else {
            select(&mut ship, &model, i, &mut msg)
        }
    }
}

fn select(ship: &mut Ship, model: &SystemModel, i: usize, msg: &mut Message) {
    if ship.target != Some(i) || ship.target_ship.is_some() {
        ship.target = Some(i);
        ship.target_ship = None;
        msg.show(format!("Target: {}", model.bodies[i].name));
    }
}

fn engage(ship: &mut Ship, model: &SystemModel, msg: &mut Message) {
    if !ship.fit.has(crate::modules::Kind::Autopilot) {
        msg.show("No autopilot fitted: a shipyard can fit one (Upgrades).");
    } else if ship.docked {
        msg.show("Undock first (L).");
    } else if let Some(t) = ship.target {
        crate::player::engage_autopilot(ship, t);
        msg.show(format!("Autopilot: flying to {}.", model.bodies[t].name));
    }
}

fn fit_galaxy(map: &mut MapState, galaxy: &Galaxy, model: &SystemModel) {
    if map.g_dist == 0.0 {
        // looking down at an angle on where the ship is, the jump range
        // filling a good part of the screen
        map.g_target = galaxy.systems[model.index].pos;
        map.g_dist = JUMP_RANGE * 3.6;
        map.g_pitch = 0.9;
        map.g_yaw = 0.0;
    }
}

/// The galaxy view's camera, for projecting points onto the screen.
struct GalaxyView {
    eye: DVec3,
    right: DVec3,
    up: DVec3,
    back: DVec3,
    focal: f64,
    mid: Vec2,
}

impl GalaxyView {
    /// a point (light years) on the screen, and how far in front it is
    fn project(&self, p: DVec3) -> Option<(Vec2, f64)> {
        let rel = p - self.eye;
        let depth = -rel.dot(self.back);
        if depth < 0.1 {
            return None;
        }
        let x = rel.dot(self.right) / depth * self.focal;
        let y = rel.dot(self.up) / depth * self.focal;
        Some((self.mid + Vec2::new(x as f32, -y as f32), depth))
    }
}

fn galaxy_view(map: &MapState, size: Vec2) -> GalaxyView {
    let (sy, cy) = map.g_yaw.sin_cos();
    let (sp, cp) = map.g_pitch.sin_cos();
    // galactic z is up; at yaw 0 looking straight down, +y is up the screen,
    // as on a flat map
    let back = DVec3::new(-cp * sy, -cp * cy, sp);
    let right = DVec3::new(cy, -sy, 0.0);
    let up = back.cross(right);
    GalaxyView {
        eye: map.g_target + back * map.g_dist,
        right,
        up,
        back,
        focal: size.y as f64 * 0.95,
        mid: size * 0.5,
    }
}

fn fit_system(map: &mut MapState, model: &SystemModel, size: Vec2) {
    if map.s_fitted != Some(model.index) {
        let extent = model
            .bodies
            .iter()
            .filter_map(|b| b.orbit.filter(|o| o.parent == crate::world::CENTRE && b.kind != BodyKind::Star).map(|o| o.radius))
            .fold(1.0e9, f64::max);
        map.s_scale = size.y.min(size.x) as f64 * 0.46 / extent;
        map.s_centre = DVec2::ZERO;
        map.s_fitted = Some(model.index);
    }
}

/// a system position (x, z in metres) on the screen; seen from above
fn system_screen(map: &MapState, x: f64, z: f64, size: Vec2) -> Vec2 {
    let d = (DVec2::new(x, z) - map.s_centre) * map.s_scale;
    size * 0.5 + Vec2::new(d.x as f32, d.y as f32)
}

/// Where each body is drawn in the system view, and its drawn radius. A
/// station too close to its planet to see apart is drawn just beside it.
fn system_spots(map: &MapState, model: &SystemModel, ship: &Ship, t: f64, size: Vec2) -> Vec<(usize, Vec2, f32)> {
    let _ = ship;
    let mut spots: Vec<(usize, Vec2, f32)> = Vec::new();
    for (i, b) in model.bodies.iter().enumerate() {
        let (p, _) = model.state(i, t);
        let mut s = system_screen(map, p.x, p.z, size);
        let r = match b.kind {
            BodyKind::Star => (b.radius * map.s_scale).max(8.0) as f32,
            BodyKind::Planet => (b.radius * map.s_scale).max(4.0) as f32,
            BodyKind::Moon => (b.radius * map.s_scale).max(2.5) as f32,
            BodyKind::Asteroid => 2.0,
            BodyKind::Station => 3.0,
        };
        // moons and rocks show once zoomed in enough to see them apart
        // from their planet
        if is_satellite(b) {
            let parent = b.orbit.unwrap().parent;
            if let Some(&(_, ps, pr)) = spots.iter().find(|(j, _, _)| *j == parent) {
                if s.distance(ps) < pr + 8.0 {
                    continue;
                }
            }
        }
        if b.kind == BodyKind::Station {
            // beside what it orbits, or, that not drawn apart, beside its
            // planet; several stacked down
            let mut parent = b.orbit.unwrap().parent;
            if !spots.iter().any(|(j, _, _)| *j == parent) {
                if let Some(o) = model.bodies[parent].orbit {
                    parent = o.parent;
                }
            }
            if let Some(&(_, ps, pr)) = spots.iter().find(|(j, _, _)| *j == parent) {
                if s.distance(ps) < pr + 10.0 {
                    let stacked = spots.iter().filter(|(j, _, _)| model.bodies[*j].kind == BodyKind::Station && model.bodies[*j].orbit.is_some_and(|o| o.parent == parent || model.bodies[o.parent].orbit.is_some_and(|oo| oo.parent == parent))).count() as f32;
                    s = ps + Vec2::new(pr + 9.0, -(pr + 9.0)) * std::f32::consts::FRAC_1_SQRT_2 + Vec2::new(0.0, 16.0 * stacked);
                }
            }
        }
        spots.push((i, s, r));
    }
    spots
}

/// The map time controls.
#[derive(bevy::ecs::system::SystemParam)]
pub struct TimeUi<'w, 's> {
    bar: Single<'w, 's, &'static mut Node, (With<TimeBar>, Without<MapInfo>, Without<AutopilotButton>, Without<ProfileRow>)>,
    text: Single<'w, 's, &'static mut Text, (With<TimeText>, Without<PlayText>, Without<MapTitle>, Without<MapHelp>, Without<MapInfoText>)>,
    play: Single<'w, 's, &'static mut Text, (With<PlayText>, Without<TimeText>, Without<MapTitle>, Without<MapHelp>, Without<MapInfoText>)>,
}

/// The map's UI pieces.
#[derive(bevy::ecs::system::SystemParam)]
pub struct MapUi<'w, 's> {
    root: Single<'w, 's, &'static mut Visibility, With<MapRoot>>,
    hud: Single<'w, 's, &'static mut Visibility, (With<crate::hud::HudRoot>, Without<MapRoot>)>,
    labels_layer: Single<'w, 's, Entity, With<MapLabels>>,
    old_labels: Query<'w, 's, Entity, With<MapLabel>>,
    title: Single<'w, 's, &'static mut Text, (With<MapTitle>, Without<MapInfoText>, Without<MapHelp>)>,
    help: Single<'w, 's, &'static mut Text, (With<MapHelp>, Without<MapInfoText>, Without<MapTitle>)>,
    info: Single<'w, 's, &'static mut Node, (With<MapInfo>, Without<ProfileRow>, Without<AutopilotButton>)>,
    info_text: Single<'w, 's, &'static mut Text, (With<MapInfoText>, Without<MapTitle>, Without<MapHelp>)>,
    ap_button: Single<'w, 's, &'static mut Node, (With<AutopilotButton>, Without<MapInfo>, Without<ProfileRow>)>,
    tabs: Query<'w, 's, (&'static MapTab, &'static mut BackgroundColor)>,
    row: Single<'w, 's, (Entity, &'static mut Node), (With<ProfileRow>, Without<MapInfo>, Without<AutopilotButton>)>,
    profile_bodies: Query<'w, 's, (&'static ProfileBody, &'static mut BorderColor)>,
}

/// Draw the open map: lines, labels, the title, the details panel.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    mut commands: Commands,
    mut gizmos: Gizmos<MapGizmos>,
    window: Single<&Window, With<PrimaryWindow>>,
    galaxy: Res<Galaxy>,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    ship: Res<Ship>,
    mut map: ResMut<MapState>,
    mut camera: Single<&mut Camera, With<MapCamera>>,
    time: Res<Time>,
    mut time_ui: TimeUi,
    ui: MapUi,
    mission_info: (Res<crate::missions::Missions>, Res<crate::npc::Fleet>),
    mut hover_cache: Local<Option<(usize, String)>>,
) {
    // the missions on: where each is to be done, marked
    let (missions, fleet) = mission_info;
    let marks = crate::missions::markers(&missions, &fleet);
    let diamond = |gizmos: &mut Gizmos<MapGizmos>, g: Vec2, h: f32| {
        let (n, e, so, w) = (g + Vec2::new(0.0, h), g + Vec2::new(h, 0.0), g + Vec2::new(0.0, -h), g + Vec2::new(-h, 0.0));
        for (a, b) in [(n, e), (e, so), (so, w), (w, n)] {
            gizmos.line_2d(a, b, MISSION);
        }
    };
    let MapUi {
        mut root,
        mut hud,
        labels_layer,
        old_labels,
        mut title,
        mut help,
        mut info,
        mut info_text,
        mut ap_button,
        mut tabs,
        mut row,
        mut profile_bodies,
    } = ui;
    for e in old_labels.iter() {
        commands.entity(e).despawn();
    }
    // closed, it clears to transparent: it has an image of its own, laid
    // over the scene, which would otherwise keep showing the last map
    // (the galaxy view's background is the bands' camera's: band_slabs)
    camera.clear_color = ClearColorConfig::Custom(if map.open && map.mode != MapMode::Galaxy { BG } else { Color::NONE });
    **root = if map.open { Visibility::Inherited } else { Visibility::Hidden };
    // (hidden too while the wreck of the ship is watched)
    **hud = if map.open || ship.wrecked.is_some() { Visibility::Hidden } else { Visibility::Inherited };
    if !map.open {
        return;
    }
    if map.band_labels.is_empty() {
        map.band_labels = band_labels(&galaxy);
    }
    if map.star_colours.len() != galaxy.systems.len() {
        map.star_colours = galaxy
            .systems
            .iter()
            .map(|s| star_colour(galaxy::generate_system(s).star.class))
            .collect();
    }
    for (tab, mut bg) in tabs.iter_mut() {
        bg.0 = if tab.0 == map.mode { Color::srgba(0.55, 1.0, 0.65, 0.25) } else { Color::NONE };
    }
    let size = window.size();
    let t = clock.t;
    // map time runs on while playing, and never falls behind the game
    if map.sim_running {
        map.sim_ahead += SIM_RATES[map.sim_rate].0 * time.delta_secs_f64();
    }
    map.sim_ahead = map.sim_ahead.max(0.0);
    let t_map = t + map.sim_ahead;
    time_ui.bar.display = if map.mode == MapMode::System { Display::Flex } else { Display::None };
    time_ui.play.0 = if map.sim_running { "pause".into() } else { "play".into() };
    time_ui.text.0 = format!(
        "{}   map time {}",
        SIM_RATES[map.sim_rate].1,
        if map.sim_ahead < 1.0 { "now".to_string() } else { format!("now + {}", fmt_span(map.sim_ahead)) }
    );
    let layer = *labels_layer;
    let label = |commands: &mut Commands, at: Vec2, s: String, size: f32, color: Color| {
        let e = commands
            .spawn((
                Text::new(s),
                text(size, color),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(at.x),
                    top: Val::Px(at.y),
                    ..default()
                },
                MapLabel,
            ))
            .id();
        commands.entity(layer).add_child(e);
    };
    row.1.display = if map.mode == MapMode::Profile { Display::Flex } else { Display::None };
    // the system and profile views show the system picked on the galaxy
    // map, or the ship's own
    ensure_remote(&mut map, &galaxy, &model);
    let remote = map.remote.take();
    let shown: &SystemModel = remote.as_ref().unwrap_or(&*model);
    let picked = if remote.is_some() { map.remote_pick } else { ship.target };
    let away = if remote.is_some() {
        let ly = galaxy.systems[shown.index].pos.distance(galaxy.systems[model.index].pos);
        format!("   {ly:.1} ly away: jump there to fly to these")
    } else {
        String::new()
    };

    let mut details: Option<String> = None;
    let mut can_fly = false;
    match map.mode {
        MapMode::Galaxy => {
            fit_galaxy(&mut map, &galaxy, &model);
            help.0 = "the bands out from the Foundation, each a translucent slab (key, top left)   left drag: turn   right or middle drag, or shift + left drag: move   scroll: zoom   click: pick a system (in reach: jump destination, J jumps)   arrows: next map   M: close".into();
            let here = galaxy.systems[model.index].pos;
            let reach = reach(&ship);
            let view = galaxy_view(&map, size);
            let line3 = |gizmos: &mut Gizmos<MapGizmos>, a: DVec3, b: DVec3, c: Color| {
                if let (Some((pa, _)), Some((pb, _))) = (view.project(a), view.project(b)) {
                    gizmos.line_2d(to_gizmo(pa, size), to_gizmo(pb, size), c);
                }
            };
            // the grid on the galactic plane round the point looked at, at a
            // spacing that suits the zoom, numbered along two edges
            let step = [1.0, 2.0, 5.0, 10.0, 20.0]
                .into_iter()
                .find(|s| *s >= map.g_dist / 8.0)
                .unwrap_or(50.0);
            let span = (map.g_dist * 1.3 / step).ceil() * step;
            let cx = (map.g_target.x / step).round() * step;
            let cy = (map.g_target.y / step).round() * step;
            let n = (span / step) as i32;
            for k in -n..=n {
                let x = cx + k as f64 * step;
                let y = cy + k as f64 * step;
                line3(&mut gizmos, DVec3::new(x, cy - span, 0.0), DVec3::new(x, cy + span, 0.0), GRID);
                line3(&mut gizmos, DVec3::new(cx - span, y, 0.0), DVec3::new(cx + span, y, 0.0), GRID);
                // each line numbered where it first comes into view
                let on_screen = |p: Vec2| p.x > 30.0 && p.x < size.x - 40.0 && p.y > 50.0 && p.y < size.y - 40.0;
                let first_seen = |from: DVec3, to: DVec3| {
                    (0..=60)
                        .filter_map(|j| view.project(from.lerp(to, j as f64 / 60.0)).map(|(p, _)| p))
                        .find(|p| on_screen(*p))
                };
                if let Some(p) = first_seen(DVec3::new(x, cy - span, 0.0), DVec3::new(x, cy + span, 0.0)) {
                    label(&mut commands, p + Vec2::new(3.0, 2.0), format!("x {x:.0}"), 11.0, GRID_TEXT);
                }
                if let Some(p) = first_seen(DVec3::new(cx - span, y, 0.0), DVec3::new(cx + span, y, 0.0)) {
                    label(&mut commands, p + Vec2::new(3.0, -15.0), format!("y {y:.0}"), 11.0, GRID_TEXT);
                }
            }
            // how far the ship can jump: a sphere round it, drawn as its
            // outline and its equator; and the drive's limit, if the fuel is
            // what holds it back
            let ring = |gizmos: &mut Gizmos<MapGizmos>, a: DVec3, b: DVec3, r: f64, c: Color| {
                let mut last: Option<DVec3> = None;
                for k in 0..=96 {
                    let t = k as f64 / 96.0 * std::f64::consts::TAU;
                    let p = here + (a * t.cos() + b * t.sin()) * r;
                    if let Some(l) = last {
                        line3(gizmos, l, p, c);
                    }
                    last = Some(p);
                }
            };
            ring(&mut gizmos, view.right, view.up, reach, GREEN);
            ring(&mut gizmos, DVec3::X, DVec3::Y, reach, Color::srgba(0.55, 1.0, 0.65, 0.35));
            if reach < ship.jump_range() {
                ring(&mut gizmos, view.right, view.up, ship.jump_range(), Color::srgba(0.55, 1.0, 0.65, 0.2));
            }
            if let Some((p, _)) = view.project(here + view.up * reach) {
                label(&mut commands, p + Vec2::new(-30.0, -20.0), format!("reach {reach:.1} ly"), 12.0, GREEN);
            }
            if let Some(d) = ship.jump_dest {
                line3(&mut gizmos, here, galaxy.systems[d].pos, AMBER);
            }
            // the bands (their slabs: band_slabs); their names; the
            // Foundation's systems ringed in gold; a key, top left
            for &(band, at) in &map.band_labels {
                if let Some((p, _)) = view.project(at) {
                    label(&mut commands, p + Vec2::new(-40.0, -8.0), band.name().to_uppercase(), 13.0, band_colour(band));
                }
            }
            for s in galaxy.systems.iter().filter(|s| s.band == galaxy::Band::Core) {
                if let Some((p, _)) = view.project(s.pos) {
                    gizmos.circle_2d(to_gizmo(p, size), 9.0, band_colour(galaxy::Band::Core)).resolution(20);
                }
            }
            for (k, band) in galaxy::Band::ALL.into_iter().enumerate() {
                let at = Vec2::new(16.0, 52.0 + k as f32 * 16.0);
                gizmos.line_2d(to_gizmo(at + Vec2::new(0.0, 8.0), size), to_gizmo(at + Vec2::new(14.0, 8.0), size), band_colour(band));
                label(&mut commands, at + Vec2::new(20.0, 0.0), band.name().to_string(), 12.0, band_colour(band));
            }
            for (i, s) in galaxy.systems.iter().enumerate() {
                let Some((p, depth)) = view.project(s.pos) else {
                    continue;
                };
                if p.x < -20.0 || p.y < -20.0 || p.x > size.x + 20.0 || p.y > size.y + 20.0 {
                    continue;
                }
                let ly = s.pos.distance(here);
                let in_reach = ly <= reach || i == model.index;
                // (zoomed out, each star in its band's colour: the bands at a
                // glance; closer in, its own)
                let c = if map.g_dist > 45.0 { band_colour(s.band).to_srgba().to_f32_array_no_alpha() } else { map.star_colours[i] };
                // (out in the Great Unknown, the stars fainter)
                let alpha = if in_reach { 1.0 } else if s.band != galaxy::Band::Unknown { 0.55 } else { 0.25 };
                let col = Color::srgba(c[0], c[1], c[2], alpha);
                // a stalk down (or up) to the plane, with a foot on it, to
                // show how high the star is
                let foot = DVec3::new(s.pos.x, s.pos.y, 0.0);
                let stalk = Color::srgba(c[0], c[1], c[2], alpha * 0.35);
                line3(&mut gizmos, s.pos, foot, stalk);
                if let Some((f, _)) = view.project(foot) {
                    gizmos.circle_2d(to_gizmo(f, size), 1.5, stalk).resolution(8);
                }
                // nearer stars a little bigger
                let base = if in_reach { 4.0 } else if s.band != galaxy::Band::Unknown { 3.0 } else { 2.0 };
                let r = (base * (map.g_dist / depth).sqrt().clamp(0.6, 1.6)) as f32;
                for k in 0..r.ceil() as i32 {
                    gizmos.circle_2d(to_gizmo(p, size), r - k as f32, col).resolution(12);
                }
                if i == model.index {
                    gizmos.circle_2d(to_gizmo(p, size), r + 4.0, GREEN);
                }
                if Some(i) == ship.jump_dest {
                    gizmos.circle_2d(to_gizmo(p, size), r + 5.0, AMBER);
                }
                if map.g_pick == Some(i) {
                    gizmos.rect_2d(to_gizmo(p, size), Vec2::splat(2.0 * r + 12.0), Color::WHITE);
                }
                if in_reach || map.g_dist < 16.0 || map.g_pick == Some(i) {
                    let color = if i == model.index {
                        GREEN
                    } else if Some(i) == ship.jump_dest {
                        AMBER
                    } else if in_reach {
                        Color::srgb(0.85, 0.95, 0.9)
                    } else {
                        DIM
                    };
                    let name = if i == model.index { format!("{} (here)", s.name) } else { s.name.clone() };
                    label(&mut commands, p + Vec2::new(r + 4.0, -7.0), name, 12.0, color);
                }
            }
            // the star under the pointer: a box of who keeps stations
            // there, and each station (what it is, whose, whether it lets
            // the ship dock)
            if let Some(cursor) = window.cursor_position() {
                let over_ui = over_panels(map.mode, cursor, size);
                let near = galaxy
                    .systems
                    .iter()
                    .enumerate()
                    .filter_map(|(i, s)| view.project(s.pos).map(|(p, _)| (i, p.distance(cursor))))
                    .filter(|(_, d)| *d < 14.0)
                    .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
                    .filter(|_| !over_ui);
                if let Some((i, _)) = near {
                    if hover_cache.as_ref().map(|c| c.0) != Some(i) {
                        *hover_cache = Some((i, hover_text(&galaxy, i)));
                    }
                    let s = &galaxy.systems[i];
                    let ly = s.pos.distance(here);
                    let how_far = if i == model.index { "you are here".to_string() } else { format!("{ly:.1} ly{}", if ly <= reach { ", in reach" } else { "" }) };
                    let mut body = hover_cache.as_ref().map_or(String::new(), |c| c.1.clone());
                    // (the stations that shut the ship out, by its standing now)
                    for st in galaxy::generate_system(s).stations.iter().filter(|st| crate::factions::shuts_out(&ship.standing, crate::factions::station_owner(st))) {
                        body = body.replace(&format!("{}  ", st.name), &format!("{}  NO DOCKING  ", st.name));
                    }
                    let mut node = Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px((cursor.y + 14.0).min(size.y - 220.0).max(48.0)),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(3.0),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        max_width: Val::Px(560.0),
                        ..default()
                    };
                    if cursor.x > size.x * 0.6 {
                        node.right = Val::Px(size.x - cursor.x + 14.0);
                    } else {
                        node.left = Val::Px(cursor.x + 16.0);
                    }
                    let b = commands
                        .spawn((node, BackgroundColor(Color::srgba(0.0, 0.05, 0.04, 0.94)), BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.5)), GlobalZIndex(40), MapLabel))
                        .with_children(|b| {
                            b.spawn((Text::new(format!("{}   {how_far}", s.name)), text(14.0, AMBER)));
                            b.spawn((Text::new(body), text(12.0, GREEN)));
                        })
                        .id();
                    commands.entity(layer).add_child(b);
                }
            }
            // the missions' places: a diamond round the star, their labels
            // stacked under it
            let mut seen: Vec<(usize, usize)> = Vec::new();
            for (sys, _, label_s) in &marks {
                let Some((p, _)) = view.project(galaxy.systems[*sys].pos) else { continue };
                let k = seen.iter().find(|s| s.0 == *sys).map_or(0, |s| s.1);
                match seen.iter_mut().find(|s| s.0 == *sys) {
                    Some(s) => s.1 += 1,
                    None => seen.push((*sys, 1)),
                }
                if k == 0 {
                    diamond(&mut gizmos, to_gizmo(p, size), 11.0);
                }
                label(&mut commands, p + Vec2::new(-10.0, 10.0 + 14.0 * k as f32), format!("{label_s} ({})", galaxy.systems[*sys].name), 11.0, MISSION);
            }
            title.0 = format!(
                "GALAXY   {} systems   you are at {}   fuel {:.1} t: reach {:.1} ly",
                galaxy.systems.len(),
                galaxy.systems[model.index].name,
                ship.fuel,
                reach
            );
            if let Some(i) = map.g_pick {
                let s = &galaxy.systems[i];
                let info = galaxy::generate_system(s);
                let ly = s.pos.distance(here);
                let mut d = format!(
                    "{}\n{} at ({:.1}, {:.1}, {:.1})\n{} planets\n{}",
                    s.name,
                    info.star_label(),
                    s.pos.x,
                    s.pos.y,
                    s.pos.z,
                    info.planets.len(),
                    match info.hub() {
                        Some(h) => format!(
                            "{} economy, {} people\n{}",
                            h.economy.label(),
                            galaxy::fmt_population(h.population),
                            info.stations.iter().map(|st| format!("  {} ({}, {}){}\n", st.name, station_kind(st), crate::factions::station_owner(st).map_or("independent", |f| crate::factions::FACTIONS[f as usize].name), if crate::factions::shuts_out(&ship.standing, crate::factions::station_owner(st)) { ": NO DOCKING" } else { "" })).collect::<String>()
                        ),
                        None if !info.stations.is_empty() => format!("no world station\n{}", info.stations.iter().map(|st| format!("  {} ({}, {}){}\n", st.name, station_kind(st), crate::factions::station_owner(st).map_or("independent", |f| crate::factions::FACTIONS[f as usize].name), if crate::factions::shuts_out(&ship.standing, crate::factions::station_owner(st)) { ": NO DOCKING" } else { "" })).collect::<String>()),
                        None => "no stations\n".to_string(),
                    }
                );
                if i == model.index {
                    d += "\nyou are here";
                } else {
                    d += &format!("\n{ly:.1} ly away, {:.1} t of fuel\n", ship.jump_fuel(ly));
                    d += if ly <= reach {
                        if Some(i) == ship.jump_dest { "jump destination: J to jump" } else { "in reach" }
                    } else if ly <= ship.jump_range() {
                        "not enough fuel"
                    } else {
                        "out of the drive's range"
                    };
                }
                details = Some(d);
            }
        }
        MapMode::System => {
            fit_system(&mut map, shown, size);
            help.0 = if remote.is_some() { "drag: pan   scroll: zoom   click: details   (jump here to fly to these)   map time: , . / backspace   F2: galaxy   arrows: next map   M: close".into() } else { "drag: pan   scroll: zoom   click: select a target   P or the button: autopilot   map time: , slower  . faster  / play  backspace: now   arrows: next map   M: close".into() };
            let spots = system_spots(&map, shown, &ship, t_map, size);
            // orbits
            for (i, b) in shown.bodies.iter().enumerate() {
                if let Some(o) = b.orbit {
                    let (pp, _) = shown.state(o.parent, t_map);
                    let c = system_screen(&map, pp.x, pp.z, size);
                    let r = (o.radius * map.s_scale) as f32;
                    if b.kind == BodyKind::Station && r < 6.0 {
                        continue;
                    }
                    if is_satellite(b) {
                        let pr = (shown.bodies[o.parent].radius * map.s_scale).max(4.0) as f32;
                        if r < pr + 8.0 {
                            continue;
                        }
                    }
                    let col = if Some(i) == picked { Color::srgba(1.0, 0.8, 0.4, 0.5) } else { ORBIT };
                    gizmos.circle_2d(to_gizmo(c, size), r, col).resolution(160);
                    // a fading trail over the last tenth of an orbit, to show
                    // which way it goes
                    let period = std::f64::consts::TAU / o.omega;
                    let mut last: Option<Vec2> = None;
                    for k in 0..=16 {
                        let (bp, _) = shown.state(i, t_map - period * 0.1 * k as f64 / 16.0);
                        let (pp, _) = shown.state(o.parent, t_map - period * 0.1 * k as f64 / 16.0);
                        // drawn round the parent where it is now
                        let (pn, _) = shown.state(o.parent, t_map);
                        let q = system_screen(&map, bp.x - pp.x + pn.x, bp.z - pp.z + pn.z, size);
                        if let Some(l) = last {
                            let a = 0.9 * (1.0 - k as f32 / 16.0);
                            gizmos.line_2d(to_gizmo(l, size), to_gizmo(q, size), Color::srgba(0.75, 0.9, 1.0, a));
                        }
                        last = Some(q);
                    }
                }
            }
            for &(i, s, r) in &spots {
                let b = &shown.bodies[i];
                let col = match b.kind {
                    BodyKind::Star => {
                        let c = shown.star_info(i).color;
                        Color::srgb(c[0], c[1], c[2])
                    }
                    BodyKind::Planet | BodyKind::Moon | BodyKind::Asteroid => look_colour(b.look),
                    // a station in its owner's colour
                    BodyKind::Station => crate::factions::colour_of(crate::factions::station_owner(shown.station_info(i))),
                };
                // rings: two circles at their edges (seen from above)
                if let Some(rg) = b.rings {
                    let pr = (b.radius * map.s_scale) as f32;
                    if pr * rg.outer as f32 > r + 2.0 {
                        let rc = Color::srgba(0.9, 0.85, 0.7, 0.6);
                        gizmos.circle_2d(to_gizmo(s, size), pr * rg.inner as f32, rc).resolution(64);
                        gizmos.circle_2d(to_gizmo(s, size), pr * rg.outer as f32, rc).resolution(64);
                    } else {
                        gizmos.line_2d(to_gizmo(s, size) - Vec2::new(r * 2.0, 0.0), to_gizmo(s, size) + Vec2::new(r * 2.0, 0.0), Color::srgba(0.9, 0.85, 0.7, 0.8));
                    }
                }
                if b.kind == BodyKind::Station {
                    gizmos.rect_2d(to_gizmo(s, size), Vec2::splat(6.0), col);
                    gizmos.rect_2d(to_gizmo(s, size), Vec2::splat(3.0), col);
                    // one that would turn you away: crossed out in red
                    if crate::factions::shuts_out(&ship.standing, crate::factions::station_owner(shown.station_info(i))) {
                        let red = Color::srgb(1.0, 0.3, 0.25);
                        let c = to_gizmo(s, size);
                        gizmos.line_2d(c + Vec2::new(-6.0, -6.0), c + Vec2::new(6.0, 6.0), red);
                        gizmos.line_2d(c + Vec2::new(-6.0, 6.0), c + Vec2::new(6.0, -6.0), red);
                    }
                } else {
                    let rings = (r.min(40.0) as i32).max(1);
                    for k in 0..rings {
                        gizmos.circle_2d(to_gizmo(s, size), r - k as f32, col).resolution(48);
                    }
                }
                if Some(i) == picked {
                    gizmos.circle_2d(to_gizmo(s, size), r + 6.0, AMBER);
                }
                let color = if Some(i) == picked { AMBER } else if b.kind == BodyKind::Station { col } else { Color::srgb(0.85, 0.95, 0.9) };
                // (a station's owner's tag after its name)
                let owner = (b.kind == BodyKind::Station).then(|| crate::factions::station_owner(shown.station_info(i))).flatten();
                let shut = b.kind == BodyKind::Station && crate::factions::shuts_out(&ship.standing, owner);
                let name = if b.kind == BodyKind::Station { format!("{} ({}){}", b.name, crate::factions::tag_of(owner), if shut { "  NO DOCKING" } else { "" }) } else { b.name.clone() };
                let color = if shut && Some(i) != picked { Color::srgb(1.0, 0.3, 0.25) } else { color };
                label(&mut commands, s + Vec2::new(r + 5.0, -7.0), name, 12.0, color);
            }
            // the ship, and a line to its target
            if remote.is_none() && map.sim_ahead < 1.0 {
            let ss = system_screen(&map, ship.pos.x, ship.pos.z, size);
            let g = to_gizmo(ss, size);
            gizmos.line_2d(g + Vec2::new(-6.0, 0.0), g + Vec2::new(6.0, 0.0), GREEN);
            gizmos.line_2d(g + Vec2::new(0.0, -6.0), g + Vec2::new(0.0, 6.0), GREEN);
            label(&mut commands, ss + Vec2::new(6.0, 4.0), "you".into(), 11.0, GREEN);
            if let Some(ti) = ship.target {
                if let Some(&(_, ts, _)) = spots.iter().find(|(j, _, _)| *j == ti) {
                    gizmos.line_2d(g, to_gizmo(ts, size), Color::srgba(1.0, 0.8, 0.4, 0.4));
                }
            }
            }
            // the missions to be done here: the destination station, the
            // target ship (where the traffic is flown for real)
            for (sys, spot, label_s) in &marks {
                if *sys != shown.index {
                    continue;
                }
                use crate::missions::Spot;
                let body = |b: usize| spots.iter().find(|(j, ..)| *j == b).map(|&(_, s, _)| s);
                let at = match spot {
                    Spot::Ship(id) if remote.is_none() => fleet.state(*id).map(|(p, ..)| system_screen(&map, p.x, p.z, size)),
                    Spot::Ship(_) => None,
                    Spot::Hub => shown.hub.and_then(body),
                    Spot::Body(b) => body(*b),
                };
                if let Some(at) = at {
                    diamond(&mut gizmos, to_gizmo(at, size), 12.0);
                    label(&mut commands, at + Vec2::new(14.0, 6.0), label_s.clone(), 11.0, MISSION);
                }
            }
            // a scale bar (right of the messages)
            let bar_m = nice_length(120.0 / map.s_scale);
            let bar_px = (bar_m * map.s_scale) as f32;
            let a = Vec2::new(14.0 + crate::hud::LEFT_W_PX + 20.0, size.y - 60.0);
            gizmos.line_2d(to_gizmo(a, size), to_gizmo(a + Vec2::new(bar_px, 0.0), size), GREEN);
            label(&mut commands, a + Vec2::new(0.0, -18.0), crate::hud::fmt_dist(bar_m), 11.0, GREEN);
            title.0 = format!(
                "SYSTEM   {}   {}   {} planets{}",
                galaxy.systems[shown.index].name,
                shown.info.star_label(),
                shown.info.planets.len(),
                away
            );
        }
        MapMode::Profile => {
            help.0 = if remote.is_some() { "click: details   (jump here to fly to these)   F2: back to the galaxy   arrows: next map   M: close".into() } else { "click: select a target   P or the button: autopilot   arrows: next map   M: close".into() };
            title.0 = format!(
                "PROFILE   {}   bodies by distance from the star{}",
                galaxy.systems[shown.index].name,
                away
            );
            if map.profile_for != Some(shown.index) {
                build_profile(&mut commands, row.0, shown, &ship.standing);
                map.profile_for = Some(shown.index);
            }
            for (b, mut border) in profile_bodies.iter_mut() {
                let c = if Some(b.0) == picked { AMBER } else { Color::NONE };
                *border = BorderColor::all(c);
            }
        }
    }
    if map.mode != MapMode::Galaxy {
        if let Some(ti) = picked {
            details = Some(body_details(shown, &ship, ti, t, remote.is_none()));
            can_fly = !ship.docked && remote.is_none();
        }
    }
    map.remote = remote;
    info.display = if details.is_some() { Display::Flex } else { Display::None };
    info_text.0 = details.unwrap_or_default();
    ap_button.display = if can_fly { Display::Flex } else { Display::None };
}

/// e.g. "3 days", "1.2 years"
fn fmt_span(s: f64) -> String {
    let d = s / 86_400.0;
    if d < 1.0 {
        format!("{:.0} h", s / 3_600.0)
    } else if d < 60.0 {
        format!("{d:.0} days")
    } else if d < 730.0 {
        format!("{:.1} months", d / 30.44)
    } else {
        format!("{:.1} years", d / 365.25)
    }
}

/// a round length for a scale bar about `m` long
fn nice_length(m: f64) -> f64 {
    let p = 10f64.powf(m.log10().floor());
    [1.0, 2.0, 5.0, 10.0].into_iter().map(|k| k * p).filter(|v| *v <= m).fold(p, f64::max)
}

/// The profile row: the star at the left edge, then each planet (with its
/// station beside it) in order of distance, sized on a compressed scale.
fn build_profile(commands: &mut Commands, row: Entity, model: &SystemModel, standing: &[f32; crate::factions::N_FACTIONS]) {
    commands.entity(row).despawn_related::<Children>();
    let size_px = |r: f64| -> f32 { (6.0 * (r / 1.0e6).max(0.3).powf(0.45)).clamp(10.0, 120.0) as f32 };
    let star = model.info.star.color;
    // the planets, and the belt's rocks, round the star
    let mut planets: Vec<usize> = (0..model.bodies.len())
        .filter(|&i| {
            let b = &model.bodies[i];
            b.kind != BodyKind::Station && b.kind != BodyKind::Star && b.orbit.is_some_and(|o| o.parent == crate::world::CENTRE)
        })
        .collect();
    planets.sort_by(|&a, &b| {
        let ra = model.bodies[a].orbit.unwrap().radius;
        let rb = model.bodies[b].orbit.unwrap().radius;
        ra.partial_cmp(&rb).unwrap()
    });
    let station_chip = |c: &mut ChildSpawnerCommands, s: usize| {
        c.spawn((
            Node { flex_direction: FlexDirection::Row, align_items: AlignItems::Center, column_gap: Val::Px(4.0), padding: UiRect::all(Val::Px(2.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
            BorderColor::all(Color::NONE),
            ProfileBody(s),
        ))
        .observe(pick_body(s))
        .with_children(|st| {
            let info = model.station_info(s);
            let owner = crate::factions::station_owner(info);
            let col = crate::factions::colour_of(owner);
            let w = if info.shipyard { 11.0 } else if info.produce.is_some() { 6.0 } else { 8.0 };
            st.spawn((Node { width: Val::Px(w), height: Val::Px(w), ..default() }, BackgroundColor(col)));
            let tag = if info.shipyard { " (shipyard)" } else if info.produce.is_some() { " (mining)" } else { "" };
            st.spawn((Text::new(format!("{}{tag} {}", model.bodies[s].name, crate::factions::tag_of(owner))), text(10.0, col)));
            // (it would turn you away)
            if crate::factions::shuts_out(standing, owner) {
                st.spawn((Text::new("NO DOCKING"), text(10.0, Color::srgb(1.0, 0.3, 0.25))));
            }
        });
    };
    let column = |c: &mut ChildSpawnerCommands, i: usize, disc: f32, colour: Color, under: String, stations: Vec<usize>, moons: Vec<usize>| {
        c.spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(6.0),
            ..default()
        })
        .with_children(|col| {
            // its stations, above it
            for s in stations {
                station_chip(col, s);
            }
            col.spawn((
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(6.0),
                    padding: UiRect::all(Val::Px(4.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BorderColor::all(Color::NONE),
                ProfileBody(i),
            ))
            .observe(pick_body(i))
            .with_children(|b| {
                b.spawn((
                    Node {
                        width: Val::Px(disc),
                        height: Val::Px(disc),
                        border_radius: BorderRadius::all(Val::Px(disc * 0.5)),
                        ..default()
                    },
                    BackgroundColor(colour),
                ));
                b.spawn((Text::new(model.bodies[i].name.clone()), text(12.0, Color::srgb(0.85, 0.95, 0.9))));
                b.spawn((Text::new(under), text(11.0, GRID_TEXT)));
            });
            // its moons and rocks, nearest first, under it
            for m in moons {
                let mb = &model.bodies[m];
                let d = (size_px(mb.radius) * 0.5).clamp(6.0, 22.0);
                col.spawn((
                    Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(5.0),
                        padding: UiRect::all(Val::Px(2.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BorderColor::all(Color::NONE),
                    ProfileBody(m),
                ))
                .observe(pick_body(m))
                .with_children(|r| {
                    let round = if mb.kind == BodyKind::Asteroid { d * 0.25 } else { d * 0.5 };
                    r.spawn((
                        Node {
                            width: Val::Px(d),
                            height: Val::Px(d),
                            border_radius: BorderRadius::all(Val::Px(round)),
                            ..default()
                        },
                        BackgroundColor(look_colour(mb.look)),
                    ));
                    r.spawn((Text::new(mb.name.clone()), text(10.0, GRID_TEXT)));
                });
                // a station round it, under it
                for s in stations_of(model, m) {
                    station_chip(col, s);
                }
            }
        });
    };
    commands.entity(row).with_children(|r| {
        column(
            r,
            0,
            150.0,
            Color::srgb(star[0], star[1], star[2]),
            model.info.star_label(),
            Vec::new(),
            Vec::new(),
        );
        for &p in &planets {
            let b = &model.bodies[p];
            let stations = stations_of(model, p);
            let mut moons: Vec<usize> = (0..model.bodies.len())
                .filter(|&m| model.bodies[m].kind != BodyKind::Station && model.bodies[m].orbit.is_some_and(|o| o.parent == p))
                .collect();
            moons.sort_by(|&a, &b| model.bodies[a].orbit.unwrap().radius.partial_cmp(&model.bodies[b].orbit.unwrap().radius).unwrap());
            let mut under = format!("{:.2} AU", b.orbit.unwrap().radius / galaxy::AU);
            if b.rings.is_some() {
                under += ", rings";
            }
            column(r, p, size_px(b.radius), look_colour(b.look), under, stations, moons);
        }
    });
}

/// A few lines about body `i`.
fn body_details(model: &SystemModel, ship: &Ship, i: usize, t: f64, here: bool) -> String {
    let b = &model.bodies[i];
    let (p, _) = model.state(i, t);
    let dist = (p - ship.pos).length();
    let mut s = format!("{}\n", b.name);
    match b.kind {
        BodyKind::Star => {
            let st = model.star_info(i);
            s += &if st.class == galaxy::StarClass::N {
                format!("{}\nradius {}, spinning once in {:.1} s\n", st.class.label(), crate::hud::fmt_dist(b.radius), st.pulsar.map_or(0.0, |p| p.period))
            } else {
                format!("{}\nradius {:.2} suns\n", st.class.label(), b.radius / 6.96e8)
            };
            if let Some(c) = &model.info.companion {
                let other = if i == 0 { &c.name } else { &model.bodies[0].name };
                s += &format!("round each other with {other}, {:.3} AU apart, once in {}\n", c.orbit_radius / galaxy::AU, b.orbit.map_or(String::new(), |o| fmt_span(std::f64::consts::TAU / o.omega)));
            }
        }
        BodyKind::Planet => {
            let o = b.orbit.unwrap();
            let g = b.mu / (b.radius * b.radius) / 9.81;
            s += &format!(
                "{}\nsurface gravity {:.2} g\norbit {:.2} AU, year {:.0} days\n",
                model.describe(i),
                g,
                o.radius / galaxy::AU,
                std::f64::consts::TAU / o.omega / 86_400.0
            );
            let mine = stations_of(model, i);
            if let Some(&st) = mine.iter().find(|&&st| model.station_info(st).produce.is_none()) {
                s += &format!("{} people\n", galaxy::fmt_population(model.station_info(st).population));
            }
            for st in mine {
                s += &format!("{}: {}\n", station_kind(model.station_info(st)), model.bodies[st].name);
            }
        }
        BodyKind::Moon | BodyKind::Asteroid => {
            let o = b.orbit.unwrap();
            let g = b.mu / (b.radius * b.radius) / 9.81;
            let gravity = if g >= 0.01 { format!("{g:.2} g") } else { format!("{:.2} mm/s²", g * 9810.0) };
            let around = if o.parent == crate::world::CENTRE { format!("{:.2} AU", o.radius / galaxy::AU) } else { crate::hud::fmt_dist(o.radius) };
            s += &format!(
                "{}\nsurface gravity {gravity}\norbit {around}, once in {}\n",
                model.describe(i),
                fmt_span(std::f64::consts::TAU / o.omega)
            );
            for st in stations_of(model, i) {
                s += &format!("{}: {}\n", station_kind(model.station_info(st)), model.bodies[st].name);
            }
        }
        BodyKind::Station => {
            let st = model.station_info(i);
            let o = b.orbit.unwrap();
            let parent = &model.bodies[o.parent];
            let ports = if here { format!("{} docking ports", model.dock(i).ports.len()) } else { "docking ports: go and see".into() };
            s += &format!(
                "{}, {} economy{}\nrun by {}\n{}\norbits {} at {:.0} km\n{} people {}\n",
                if st.produce.is_some() { "mining station" } else { "station" },
                st.economy.label(),
                if st.shipyard { ", shipyard" } else { "" },
                match crate::factions::station_owner(st) {
                    None => "no one (independent)".to_string(),
                    Some(f) if crate::factions::shuts_out(&ship.standing, Some(f)) => format!("{}: NO DOCKING for you (standing {:+.0})", crate::factions::FACTIONS[f as usize].name, ship.standing[f as usize]),
                    Some(f) => crate::factions::FACTIONS[f as usize].name.to_string(),
                },
                ports,
                parent.name,
                (o.radius - parent.radius) / 1000.0,
                galaxy::fmt_population(st.population),
                if st.produce.is_some() { "aboard" } else { "below" }
            );
        }
    }
    if !here {
        return s;
    }
    s += &format!("\n{} from you\n", crate::hud::fmt_dist(dist));
    s += &format!("autopilot stops {}", match b.kind {
        BodyKind::Station => "at docking range and docks".to_string(),
        _ => format!("in orbit {} up", crate::hud::fmt_dist(autopilot::stop_distance(model, i) - b.radius)),
    });
    s
}

/// A band's colour on the galaxy map.
fn band_colour(b: galaxy::Band) -> Color {
    match b {
        galaxy::Band::Core => Color::srgb(1.0, 0.82, 0.4),
        galaxy::Band::Heartlands => Color::srgb(0.4, 0.85, 0.75),
        galaxy::Band::Frontier => Color::srgb(1.0, 0.5, 0.28),
        galaxy::Band::Colonies => Color::srgb(0.72, 0.55, 1.0),
        galaxy::Band::Unknown => Color::srgb(0.55, 0.58, 0.62),
    }
}

/// Where each band's name goes: a system of it well inside, each band's
/// toward its own side of the galaxy so the names stand apart.
fn band_labels(galaxy: &Galaxy) -> Vec<(galaxy::Band, DVec3)> {
    let flat = |p: DVec3| DVec3::new(p.x, p.y, 0.0);
    let core = galaxy.systems[galaxy.core].pos;
    let mut labels = Vec::new();
    for (k, band) in galaxy::Band::ALL.into_iter().enumerate() {
        let of: Vec<&galaxy::StarSystem> = galaxy.systems.iter().filter(|s| s.band == band).collect();
        if of.is_empty() {
            continue;
        }
        let mut r: Vec<f64> = of.iter().map(|s| flat(s.pos - core).length()).collect();
        r.sort_by(f64::total_cmp);
        let median = r[r.len() / 2];
        let a = 0.6 + k as f64 * 1.3;
        let want = flat(core) + DVec3::new(a.cos(), a.sin(), 0.0) * median;
        let at = of.iter().min_by(|x, y| flat(x.pos).distance(want).total_cmp(&flat(y.pos).distance(want))).map(|s| flat(s.pos)).unwrap();
        labels.push((band, at));
    }
    labels
}

/// the galaxy view's bands' render layer
const BAND_LAYER: usize = 10;

#[derive(Component)]
pub struct BandCamera;

/// The bands on the galaxy view: each a translucent slab over the space
/// its systems take (a few light years thick, the stars within it), with
/// see-through walls round its edge; built once, from a grid over the
/// galactic plane (each point the band of the nearest system, near
/// enough), its edges cut smooth across the grid's cells; seen by a
/// camera of its own, placed as the view looks.
pub fn band_slabs(
    mut commands: Commands,
    galaxy: Res<Galaxy>,
    map: Res<MapState>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut camera: Single<(&mut Camera, &mut Transform), With<BandCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut built: Local<bool>,
) {
    let on = map.open && map.mode == MapMode::Galaxy;
    if camera.0.is_active != on {
        camera.0.is_active = on;
    }
    if !on {
        return;
    }
    // the camera as the view: at its eye, looking as it does
    let view = galaxy_view(&map, window.size());
    let eye = view.eye.as_vec3();
    *camera.1 = Transform::from_translation(eye).looking_to(-view.back.as_vec3(), view.up.as_vec3());
    if *built {
        return;
    }
    *built = true;
    for (band, faces, walls) in band_meshes(&galaxy) {
        let c = band_colour(band).to_srgba();
        let k = if band == galaxy::Band::Unknown { 0.5 } else { 1.0 };
        let mat = |a: f32| StandardMaterial { base_color: Color::srgba(c.red, c.green, c.blue, a * k), unlit: true, alpha_mode: AlphaMode::Blend, double_sided: true, cull_mode: None, ..default() };
        commands.spawn((Mesh3d(meshes.add(faces)), MeshMaterial3d(materials.add(mat(0.09))), Transform::default(), RenderLayers::layer(BAND_LAYER)));
        commands.spawn((Mesh3d(meshes.add(walls)), MeshMaterial3d(materials.add(mat(0.22))), Transform::default(), RenderLayers::layer(BAND_LAYER)));
    }
}

/// the grid the bands are laid out on, ly; how far a system's band
/// reaches round it; half a slab's thickness
const BAND_STEP: f64 = 1.5;
const BAND_REACH: f64 = 6.5;
const BAND_HALF: f32 = 3.0;

/// Each band's slab: its faces (top and bottom) and its walls round the
/// edge, in light years (z up).
fn band_meshes(galaxy: &Galaxy) -> Vec<(galaxy::Band, Mesh, Mesh)> {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let r = galaxy::GALAXY_R + 10.0;
    let n = (2.0 * r / BAND_STEP) as i64 + 1;
    let at = |i: i64, j: i64| DVec2::new(-r + i as f64 * BAND_STEP, -r + j as f64 * BAND_STEP);
    // the systems, in cells as big as a band's reach
    let mut cells: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    let key = |p: DVec2| ((p.x / BAND_REACH).floor() as i64, (p.y / BAND_REACH).floor() as i64);
    for (k, s) in galaxy.systems.iter().enumerate() {
        cells.entry(key(s.pos.truncate())).or_default().push(k);
    }
    let band_at = |p: DVec2| -> Option<galaxy::Band> {
        let (cx, cy) = key(p);
        let mut best: Option<(f64, galaxy::Band)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for &k in cells.get(&(cx + dx, cy + dy)).map_or(&[][..], |v| v.as_slice()) {
                    let d = galaxy.systems[k].pos.truncate().distance(p);
                    if d < BAND_REACH && best.is_none_or(|b| d < b.0) {
                        best = Some((d, galaxy.systems[k].band));
                    }
                }
            }
        }
        best.map(|b| b.1)
    };
    let grid: Vec<Option<galaxy::Band>> = (0..n * n).map(|k| band_at(at(k % n, k / n))).collect();
    let g = |i: i64, j: i64| grid[(j * n + i) as usize];
    let mut out = Vec::new();
    for band in galaxy::Band::ALL {
        let (mut fp, mut fi): (Vec<[f32; 3]>, Vec<u32>) = (Vec::new(), Vec::new());
        let (mut wp, mut wi): (Vec<[f32; 3]>, Vec<u32>) = (Vec::new(), Vec::new());
        for j in 0..n - 1 {
            for i in 0..n - 1 {
                // the cell's corners round it, and which are the band's
                let c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
                let inside: Vec<bool> = c.iter().map(|&(a, b)| g(a, b) == Some(band)).collect();
                if !inside.iter().any(|&x| x) {
                    continue;
                }
                // the part of the cell inside: its corners in the band, and
                // where an edge crosses out of it (halfway along)
                let mut poly: Vec<(DVec2, bool)> = Vec::new();
                for k in 0..4 {
                    let (p, q) = (at(c[k].0, c[k].1), at(c[(k + 1) % 4].0, c[(k + 1) % 4].1));
                    if inside[k] {
                        poly.push((p, false));
                    }
                    if inside[k] != inside[(k + 1) % 4] {
                        poly.push(((p + q) * 0.5, true));
                    }
                }
                // its top and bottom, fanned
                for z in [-BAND_HALF, BAND_HALF] {
                    let base = fp.len() as u32;
                    fp.extend(poly.iter().map(|(p, _)| [p.x as f32, p.y as f32, z]));
                    for k in 1..poly.len() as u32 - 1 {
                        fi.extend([base, base + k, base + k + 1]);
                    }
                }
                // its edge, where two crossings meet: a wall
                for k in 0..poly.len() {
                    let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
                    if a.1 && b.1 {
                        let base = wp.len() as u32;
                        wp.extend([[a.0.x as f32, a.0.y as f32, -BAND_HALF], [b.0.x as f32, b.0.y as f32, -BAND_HALF], [b.0.x as f32, b.0.y as f32, BAND_HALF], [a.0.x as f32, a.0.y as f32, BAND_HALF]]);
                        wi.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
                    }
                }
            }
        }
        let mesh = |p: Vec<[f32; 3]>, i: Vec<u32>| {
            let normals = vec![[0.0, 0.0, 1.0]; p.len()];
            Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals).with_inserted_indices(Indices::U32(i))
        };
        out.push((band, mesh(fp, fi), mesh(wp, wi)));
    }
    out
}
