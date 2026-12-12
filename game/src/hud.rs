//! Heads-up display: windows for flight data, the ship, the controls,
//! navigation, the target, messages and help (hud_window.rs), with a
//! taskbar to open and close them; and the markers in the view: the
//! crosshair, the direction of travel, the target, labels on bodies.

use crate::galaxy::{self, Galaxy};
use crate::market;
use crate::player::{
    Message, ShipCamera, SimClock, Ship,
};
use crate::hud_window::{self as win, HudWindow, Win, key_button};
use crate::world::{BodyKind, SystemModel};
use bevy::picking::Pickable;
use bevy::prelude::*;

pub use crate::hud_window::PointerOverUi;

#[derive(Component)]
pub struct FlightText;
/// the ship window's text

/// the navigation window's text
#[derive(Component)]
pub struct PanelText;
/// the square round the locked ship
#[derive(Component)]
pub struct LockSquare;

/// Put a red square round the locked ship, if it is in view (a little
/// bigger than the target's, so both show when they are the same).
pub fn lock_marker(
    ship: Res<Ship>,
    fleet: Res<crate::npc::Fleet>,
    time: Res<Time>,
    camera: Single<(&Camera, &GlobalTransform, &Projection), With<ShipCamera>>,
    mut square: Single<&mut Node, With<LockSquare>>,
) {
    square.display = Display::None;
    let Some((p, ..)) = ship.lock.and_then(|id| crate::weapons::target_of(&fleet, &ship, id)) else { return };
    // flashing while the lock is coming
    if ship.lock_t < crate::weapons::LOCK_SECS && (time.elapsed_secs() * 6.0) as i32 % 2 == 1 {
        return;
    }
    let (cam, cam_gt, proj) = *camera;
    let rel = p - ship.pos;
    let from_cam = rel - cam_gt.translation().as_dvec3();
    if from_cam.as_vec3().dot(cam_gt.forward().as_vec3()) <= 0.0 {
        return;
    }
    let (Ok(at), Some(size)) = (crate::camera::to_viewport(cam, cam_gt, rel.as_vec3()), cam.logical_viewport_size()) else { return };
    let fov = match proj {
        Projection::Perspective(p) => p.fov,
        _ => 1.2,
    };
    let across = ship.lock.and_then(|id| fleet.npc(id)).map_or(30.0, |n| crate::ships::CLASSES[n.class].length as f64);
    let ang = ((across * 0.5) / from_cam.length().max(1e-3)).min(1.0).asin() as f32;
    let px = (ang.tan() / (fov * 0.5).tan() * size.y).clamp(SQUARE_MIN, SQUARE_MAX) + 8.0;
    square.display = Display::Flex;
    square.left = Val::Px(at.x - px * 0.5);
    square.top = Val::Px(at.y - px * 0.5);
    square.width = Val::Px(px);
    square.height = Val::Px(px);
}

/// the Navigation window's jump drive line: its row, its bar's fill, its
/// words
#[derive(Component)]
pub struct DriveRow;
#[derive(Component)]
pub struct DriveFill;
#[derive(Component)]
pub struct DriveText;

/// The jump drive's line: hidden without one; ready (and how long it takes
/// to warm up), or warming up, the bar filling as it does.
pub fn drive_status(
    ship: Res<Ship>,
    clock: Res<crate::player::SimClock>,
    mut row: Query<&mut Node, (With<DriveRow>, Without<DriveFill>)>,
    mut fill: Query<&mut Node, (With<DriveFill>, Without<DriveRow>)>,
    mut text: Query<(&mut Text, &mut TextColor), With<DriveText>>,
) {
    let mk = ship.fit.mk(Kind::JumpDrive);
    for mut n in row.iter_mut() {
        let want = if mk > 0 { Display::Flex } else { Display::None };
        if n.display != want {
            n.display = want;
        }
    }
    if mk == 0 {
        return;
    }
    let (share, s, colour) = match ship.jump_warm {
        Some((_, ready, from)) => {
            let left = (ready - clock.t).max(0.0);
            let share = ((clock.t - from) / (ready - from).max(1e-6)).clamp(0.0, 1.0);
            (share, format!("warming up: {left:.0} s"), AMBER)
        }
        None => (0.0, format!("ready, {} s to warm", crate::modules::drive_warmup(mk)), GREEN),
    };
    for mut n in fill.iter_mut() {
        let w = Val::Percent(share as f32 * 100.0);
        if n.width != w {
            n.width = w;
        }
    }
    for (mut t, mut c) in text.iter_mut() {
        if t.0 != s {
            t.0 = s.clone();
        }
        if c.0 != colour {
            c.0 = colour;
        }
    }
}

/// What a HUD button needs to do anything: without it, it is dimmed.
#[derive(Component, Clone, Copy)]
pub enum Avail {
    /// docked
    Station,
    /// a system in jump range
    NextDest,
    /// a jump can start now (or the drive is warming: to call it off)
    Jump,
    /// something the autopilot can fly to (or it is on: to turn it off)
    Autopilot,
    /// the autopilot, out of port
    Turn,
    /// that, and a target (or the order on: to turn it off)
    Face,
    FaceAway,
    Hold,
    /// a ship locked
    LockedShip,
    /// a scanner, and a ship targeted
    Scan,
    /// an Autopilot Mk2 and a ship targeted (or pursuing: to stop)
    Pursue,
}

/// Dim the HUD's buttons that can do nothing now.
#[allow(clippy::too_many_arguments)]
pub fn gate_avail(
    mut commands: Commands,
    ship: Res<Ship>,
    model: Res<SystemModel>,
    galaxy: Res<crate::galaxy::Galaxy>,
    clock: Res<crate::player::SimClock>,
    fleet: Res<crate::npc::Fleet>,
    drones: Res<crate::drone::Drones>,
    buttons: Query<(Entity, &Avail, Has<win::Disabled>)>,
) {
    let t = clock.t;
    let pilot = ship.fit.has(Kind::Autopilot) && !ship.docked;
    let target = crate::player::target_state(&model, &fleet, &ship, t).is_some();
    for (e, avail, off) in buttons.iter() {
        let on = match avail {
            Avail::Station => ship.docked,
            Avail::NextDest => !crate::galaxy::neighbours(&galaxy.systems, model.index, ship.jump_range()).is_empty(),
            Avail::Jump => ship.jump_warm.is_some() || ship.jump_dest.is_some_and(|d| crate::player::jump_ready(&galaxy, &model, &ship, &drones, d, t).is_ok()),
            Avail::Autopilot => {
                ship.autopilot.is_some()
                    || ship.intercept.is_some()
                    || (pilot
                        && match ship.target_ship {
                            Some(id) => !crate::weapons::is_missile(id) && !crate::player::is_drone(id) && ship.fit.mk(Kind::Autopilot) >= 2,
                            None => ship.target.is_some(),
                        })
            }
            Avail::Turn => pilot,
            Avail::Face => pilot && (target || ship.face),
            Avail::FaceAway => pilot && (target || ship.face_away),
            Avail::Hold => pilot && (target || ship.hold.is_some()),
            Avail::LockedShip => ship.lock.is_some_and(|id| crate::weapons::target_of(&fleet, &ship, id).is_some()),
            Avail::Scan => ship.fit.has(crate::modules::Kind::Scanner) && ship.target_ship.is_some_and(|id| fleet.npc(id).is_some()),
            Avail::Pursue => ship.intercept.as_ref().is_some_and(|ic| ic.keep.is_some()) || (pilot && ship.fit.mk(Kind::Autopilot) >= 2 && ship.target_ship.is_some_and(|id| fleet.npc(id).is_some())),
        };
        if on && off {
            commands.entity(e).remove::<win::Disabled>();
        } else if !on && !off {
            commands.entity(e).insert(win::Disabled);
        }
    }
}

/// the Navigation window's Undock button: dimmed when not docked
#[derive(Component)]
pub struct UndockButton;

pub fn undock_button(mut commands: Commands, ship: Res<Ship>, buttons: Query<(Entity, Has<win::Disabled>), With<UndockButton>>) {
    for (e, off) in buttons.iter() {
        if ship.docked && off {
            commands.entity(e).remove::<win::Disabled>();
        } else if !ship.docked && !off {
            commands.entity(e).insert(win::Disabled);
        }
    }
}

/// a target filter's chip in the Target window
#[derive(Component)]
pub struct FilterChip(crate::player::TargetFilter);
const CHIP_ON: Color = Color::srgba(0.12, 0.34, 0.2, 1.0);
const CHIP_OFF: Color = Color::srgba(0.02, 0.08, 0.05, 1.0);

/// Light the target filter in force.
pub fn filter_chips(ship: Res<Ship>, mut chips: Query<(&FilterChip, &mut BackgroundColor)>) {
    for (c, mut bg) in chips.iter_mut() {
        let want = if c.0 == ship.filter { CHIP_ON } else { CHIP_OFF };
        if bg.0 != want {
            bg.0 = want;
        }
    }
}

/// the autopilot window's text, and its warning
#[derive(Component)]
pub struct AutopilotText;
#[derive(Component)]
pub struct AutopilotWarning;

/// The Autopilot window: shown with an autopilot fitted; the orders in
/// force.
pub fn autopilot_window(
    ship: Res<Ship>,
    model: Res<SystemModel>,
    fleet: Res<crate::npc::Fleet>,
    mut windows: Query<&mut HudWindow>,
    mut text: Single<&mut Text, (With<AutopilotText>, Without<AutopilotWarning>)>,
    mut warning: Single<(&mut Text, &mut Node), With<AutopilotWarning>>,
) {
    let fitted = ship.fit.has(Kind::Autopilot);
    for mut w in windows.iter_mut() {
        if w.id == Win::Autopilot && w.available != fitted {
            w.available = fitted;
        }
    }
    let name = match ship.target_ship {
        Some(id) if crate::weapons::is_missile(id) => "the torpedo".to_string(),
        Some(id) if crate::player::is_drone(id) => format!("drone {}", crate::player::drone_index(id) + 1),
        Some(id) if crate::weapons::is_crate(id) => "the container".to_string(),
        Some(id) if crate::objects::is_object(id) => crate::objects::name(id),
        Some(id) => fleet.npc(id).map_or("the target".to_string(), |n| n.name.clone()),
        None => ship.target.map_or("no target".to_string(), |i| model.bodies[i].name.clone()),
    };
    let mut lines = Vec::new();
    if let Some(ap) = ship.autopilot {
        let round = ap.detour.filter(|_| ap.status == "going round").map_or(String::new(), |b| format!(" {}", model.bodies[b].name));
        lines.push(format!("FLYING to {}: {}{round}", model.bodies[ap.target].name, ap.status));
    }
    if let Some(ic) = &ship.intercept {
        match ic.keep {
            Some(keep) => lines.push(format!("PURSUING {name}\n{}: {} off (keeping {})", ic.status, fmt_dist(ic.gap), fmt_dist(keep))),
            None => lines.push(format!("INTERCEPTING {name}: {}\n{} to go, about {}", ic.status, fmt_dist(ic.dist), fmt_secs(ic.eta))),
        }
    }
    let w = ship.intercept.as_ref().and_then(|ic| ic.warning.clone()).unwrap_or_default();
    let (ref mut wt, ref mut wn) = *warning;
    let shown = if w.is_empty() { Display::None } else { Display::Flex };
    if wn.display != shown {
        wn.display = shown;
    }
    if wt.0 != w {
        wt.0 = w;
    }
    if ship.face {
        lines.push(format!("TURNING to face {name}"));
    }
    if ship.face_away {
        lines.push(format!("TURNING AWAY from {name}"));
    }
    if ship.hold.is_some() {
        lines.push(if ship.hold_matched { format!("HOLDING station on {name}") } else { format!("MATCHING {name}'s speed") });
    }
    if ship.reverse.is_some() {
        lines.push("TURNING ROUND".into());
    }
    let s = if lines.is_empty() { format!("standing by; target: {name}") } else { lines.join("\n") };
    if text.0 != s {
        text.0 = s;
    }
}
/// line `.0` of the message log
#[derive(Component)]
pub struct MessageLine(usize);
/// a window that shows over the map and the station screen too
#[derive(Component)]
pub struct OverScreens;
/// the target window: a box of fixed size, its text scrolling inside
#[derive(Component)]
pub struct TargetBox;
#[derive(Component)]
pub struct TargetText;

/// the Target window's card: its frame, the target's name, its distance,
/// the line under it, its bars (label, fill, figure)
#[derive(Component)]
pub struct TargetCard;
#[derive(Component)]
pub struct TargetTitle;
#[derive(Component)]
pub struct TargetDist;
#[derive(Component)]
pub struct TargetSub;
#[derive(Component)]
pub struct TargetBar(usize);
#[derive(Component)]
pub struct TargetBarLabel(usize);
#[derive(Component)]
pub struct TargetBarFill(usize);
#[derive(Component)]
pub struct TargetBarValue(usize);

/// Fill the Target window's card in.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn target_card(
    model: Res<SystemModel>,
    galaxy: Res<Galaxy>,
    clock: Res<SimClock>,
    ship: Res<Ship>,
    fleet: Res<crate::npc::Fleet>,
    drones: Res<crate::drone::Drones>,
    deposits: Res<crate::drone::Deposits>,
    mut texts: Query<(&mut Text, &mut TextColor, Option<&TargetTitle>, Option<&TargetDist>, Option<&TargetSub>, Option<&TargetText>, Option<&TargetBarLabel>, Option<&TargetBarValue>)>,
    mut rows: Query<(&TargetBar, &mut Node), Without<TargetBarFill>>,
    mut fills: Query<(&TargetBarFill, &mut Node, &mut BackgroundColor), Without<TargetBar>>,
    mut card: Single<&mut BorderColor, With<TargetCard>>,
) {
    let info = target_window(&model, &galaxy, &fleet, &ship, &drones, &deposits, clock.t);
    let red = Color::srgb(1.0, 0.35, 0.3);
    let (title, colour) = match &info {
        Some(i) => (i.title.clone(), if i.hostile { red } else { GREEN }),
        None => ("NO TARGET".to_string(), Color::srgb(0.5, 0.65, 0.58)),
    };
    **card = BorderColor::all(if info.as_ref().is_some_and(|i| i.hostile) { red.with_alpha(0.7) } else { Color::srgba(0.55, 1.0, 0.65, 0.3) });
    let bars = info.as_ref().map_or(Vec::new(), |i| i.bars.clone());
    for (mut t, mut c, ti, di, si, bi, bl, bv) in texts.iter_mut() {
        let s = if ti.is_some() {
            c.0 = colour;
            title.clone()
        } else if di.is_some() {
            info.as_ref().map_or(String::new(), |i| i.dist.clone())
        } else if si.is_some() {
            info.as_ref().map_or("click a body or a ship, or Next (Tab)".to_string(), |i| i.sub.clone())
        } else if bi.is_some() {
            info.as_ref().map_or(String::new(), |i| i.body.clone())
        } else if let Some(l) = bl {
            bars.get(l.0).map_or(String::new(), |b| b.0.to_string())
        } else if let Some(v) = bv {
            if let Some(b) = bars.get(v.0) {
                c.0 = crate::systems::colour(b.1);
            }
            bars.get(v.0).map_or(String::new(), |b| b.2.clone())
        } else {
            continue;
        };
        if t.0 != s {
            t.0 = s;
        }
    }
    for (r, mut node) in rows.iter_mut() {
        let want = if r.0 < bars.len() { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    }
    for (f, mut node, mut bg) in fills.iter_mut() {
        let Some(b) = bars.get(f.0) else { continue };
        let w = Val::Percent(b.1.clamp(0.0, 1.0) * 100.0);
        if node.width != w {
            node.width = w;
        }
        bg.0 = crate::systems::colour(b.1);
    }
}


/// the yellow square round the target, its distance, and the arrow at the
/// edge of the screen when the target is off it
#[derive(Component)]
pub struct TargetSquare;
#[derive(Component)]
pub struct TargetSquareDist;
#[derive(Component)]
pub struct TargetArrow;
/// the square's size on screen, px: the target's apparent size, within these
const SQUARE_MIN: f32 = 28.0;
const SQUARE_MAX: f32 = 240.0;

/// label for body `.0`
#[derive(Component)]
pub struct Label(pub usize);
/// where the ship is travelling (prograde) and the opposite (retrograde),
/// relative to the target, or to the nearest body without one
#[derive(Component)]
pub struct Prograde;
#[derive(Component)]
pub struct Retrograde;
#[derive(Component)]
pub struct ProgradeSpeed;
#[derive(Component)]
pub struct ProgradeDot;
/// points at the prograde direction from the screen edge when it is off
/// screen
#[derive(Component)]
pub struct ProgradeArrow;

/// The flight display's root, hidden while the map is open.
#[derive(Component)]
pub struct HudRoot;

/// the Messages window's scrolling box, and how tall it is, px
#[derive(Component)]
pub struct MessageBox;
const MESSAGES_H: f32 = 120.0;

/// Scroll the message log: the wheel over it; a new message brings it
/// down to the latest.
pub fn scroll_messages(
    scroll: Res<bevy::input::mouse::AccumulatedMouseScroll>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    msg: Res<crate::player::Message>,
    mut seen: Local<(usize, u32, String)>,
    mut boxes: Query<(&ComputedNode, &UiGlobalTransform, &mut ScrollPosition), With<MessageBox>>,
) {
    // (a new message: every log down to it)
    let latest = msg.log.back().map_or((0, 0, String::new()), |(m, n, _)| (msg.log.len(), *n, m.clone()));
    let fresh = *seen != latest;
    if fresh {
        *seen = latest;
    }
    let lines = match scroll.unit {
        bevy::input::mouse::MouseScrollUnit::Line => scroll.delta.y,
        bevy::input::mouse::MouseScrollUnit::Pixel => scroll.delta.y / 18.0,
    };
    for (computed, transform, mut pos) in boxes.iter_mut() {
        let max = ((computed.content_size().y - computed.size().y) * computed.inverse_scale_factor()).max(0.0);
        if fresh {
            pos.0.y = f32::MAX;
        }
        let over = window.physical_cursor_position().is_some_and(|p| computed.contains_point(*transform, p));
        if over && lines != 0.0 {
            pos.0.y = pos.0.y.min(max) - lines * 18.0;
        }
        pos.0.y = pos.0.y.clamp(0.0, max);
    }
}

/// the Target window's scan bar: its fill, and its word
#[derive(Component)]
pub struct ScanFill;
#[derive(Component)]
pub struct ScanWord;
#[derive(Component)]
pub struct ScanRow;

/// The scan bar: how far the scan of the targeted ship has gone, or
/// whether it is scanned.
#[allow(clippy::type_complexity)]
pub fn scan_bar(ship: Res<Ship>, fleet: Res<crate::npc::Fleet>, clock: Res<crate::player::SimClock>, mut fill: Single<&mut Node, (With<ScanFill>, Without<ScanRow>)>, mut row: Single<&mut Node, (With<ScanRow>, Without<ScanFill>)>, mut word: Single<&mut Text, With<ScanWord>>) {
    let target = ship.target_ship.and_then(|id| fleet.npc(id).map(|n| (id, n.scanned)));
    // (shown with a ship targeted)
    let want = if target.is_some() { Display::Flex } else { Display::None };
    if row.display != want {
        row.display = want;
    }
    let (k, s) = match target {
        None => (0.0, "no ship targeted".to_string()),
        Some(_) if !ship.fit.has(crate::modules::Kind::Scanner) => (0.0, "no scanner".to_string()),
        Some((id, scanned)) => match crate::scan::progress(&ship, id, clock.t) {
            Some(k) => (k as f32, format!("scanning {:.0}%", k * 100.0)),
            None if scanned => (1.0, "scanned".to_string()),
            None => (0.0, "not scanned".to_string()),
        },
    };
    let w = Val::Percent(k * 100.0);
    if fill.width != w {
        fill.width = w;
    }
    if word.0 != s {
        word.0 = s;
    }
}

/// the Systems window's headlights switch (lit while they are on) and
/// main engine switch (lit amber while it is off)
#[derive(Component)]
pub struct HeadlightButton;
#[derive(Component)]
pub struct EngineButton;

/// Light the headlights switch while they are on.
pub fn headlight_button(ship: Res<Ship>, mut q: Query<(&mut BackgroundColor, &mut win::ButtonColour), With<HeadlightButton>>) {
    let want = if ship.lights { Color::srgba(0.12, 0.34, 0.2, 1.0) } else { Color::srgba(0.04, 0.14, 0.08, 0.95) };
    for (mut bg, mut c) in q.iter_mut() {
        if c.0 != want {
            c.0 = want;
            bg.0 = want;
        }
    }
}

/// The autopilot's orders that stay on (a second press turns them off):
/// their buttons lit while they are.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Fly,
    Pursue,
    Reverse,
    Face,
    FaceAway,
    Hold,
}

#[derive(Component)]
pub struct ModeButton(pub Mode);

pub fn mode_buttons(ship: Res<Ship>, mut q: Query<(&ModeButton, &mut BackgroundColor, &mut win::ButtonColour)>) {
    for (m, mut bg, mut c) in q.iter_mut() {
        let on = match m.0 {
            // (P: flying to a body, or intercepting a ship)
            Mode::Fly => ship.autopilot.is_some() || ship.intercept.as_ref().is_some_and(|ic| ic.keep.is_none()),
            Mode::Pursue => ship.intercept.as_ref().is_some_and(|ic| ic.keep.is_some()),
            Mode::Reverse => ship.reverse.is_some(),
            Mode::Face => ship.face,
            Mode::FaceAway => ship.face_away,
            Mode::Hold => ship.hold.is_some(),
        };
        let want = if on { Color::srgba(0.12, 0.34, 0.2, 1.0) } else { Color::srgba(0.04, 0.14, 0.08, 0.95) };
        if c.0 != want {
            // (the button under the pointer stays lit as it is)
            if bg.0 == c.0 {
                bg.0 = want;
            }
            c.0 = want;
        }
    }
}

/// the Maneuvering Thrusters window's line on the main engine; the stick's gate and
/// its grip
#[derive(Component)]
pub struct ThrusterLine;
#[derive(Component)]
pub struct StickGate;
#[derive(Component)]
pub struct StickKnob;
/// the ring on the stick's gate showing which way the ship turns; the
/// thrust lever's handle
#[derive(Component)]
pub struct TurnRing;
#[derive(Component)]
pub struct LeverHandle;
/// the roll control's yoke
#[derive(Component)]
pub struct RollYoke;

/// the Maneuvering Thrusters window's pictures
pub struct StickPics {
    pub gate: Handle<Image>,
    pub knob: Handle<Image>,
    pub ring: Handle<Image>,
    pub lever: Handle<Image>,
    pub handle: Handle<Image>,
    pub roll: Handle<Image>,
    pub yoke: Handle<Image>,
}

/// The flight stick and the thrust lever in the Maneuvering Thrusters window: held
/// (the left button down on them), and where they are pushed, -1..1 (the
/// stick: x right, y up, the way the ship goes; the lever: ahead); back
/// in the middle when let go.
#[derive(Resource, Default)]
pub struct Stick {
    pub held: bool,
    pub at: Vec2,
    pub lever_held: bool,
    pub lever: f32,
    /// the roll control: held, and where it is turned, -1..1 (right)
    pub roll_held: bool,
    pub roll: f32,
}

impl Stick {
    /// any held: the mouse is theirs
    pub fn busy(&self) -> bool {
        self.held || self.lever_held || self.roll_held
    }
}

/// The line on the main engine (switched with 0, or a click on the
/// engines in the Systems window).
pub fn engine_button(ship: Res<Ship>, mut q: Query<(Entity, &mut BackgroundColor, &mut win::ButtonColour), With<EngineButton>>, children: Query<&Children>, mut texts: Query<&mut Text, Without<ThrusterLine>>, mut line: Query<&mut Text, With<ThrusterLine>>) {
    let on = ship.engine_on || ship.docked;
    let want = if on { Color::srgba(0.04, 0.14, 0.08, 0.95) } else { Color::srgba(0.45, 0.3, 0.05, 1.0) };
    let label = if on { "Main engine off (0)" } else { "Main engine on (0)" };
    for (e, mut bg, mut c) in q.iter_mut() {
        if c.0 != want {
            c.0 = want;
            bg.0 = want;
        }
        for k in children.iter_descendants(e) {
            if let Ok(mut t) = texts.get_mut(k) {
                if t.0 != label {
                    t.0 = label.into();
                }
            }
        }
    }
    let s = if on { "main engine on (0): W / S burn it" } else { "MAIN ENGINE OFF (0): W / S on the thrusters" };
    for mut t in line.iter_mut() {
        if t.0 != s {
            t.0 = s.into();
        }
    }
}

/// The flight stick and the thrust lever: while one is held, the cursor
/// is locked in place (and hidden) and the mouse's motion pushes it
/// (within its travel); let go, the cursor is back where it was and it is
/// back in the middle. Each drawn where the ship's thrusters and engine
/// are pushing it, whoever flies it (the keys, the stick, the autopilot,
/// the docking computer), and the ring where it is turning.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn stick(
    mut st: ResMut<Stick>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<bevy::input::mouse::AccumulatedMouseMotion>,
    mut cursor: Single<&mut bevy::window::CursorOptions>,
    mut grabbed: Local<bool>,
    mut knob: Single<&mut Node, (With<StickKnob>, Without<TurnRing>, Without<LeverHandle>)>,
    mut ring: Single<&mut Node, (With<TurnRing>, Without<StickKnob>, Without<LeverHandle>)>,
    mut handle: Single<&mut Node, (With<LeverHandle>, Without<StickKnob>, Without<TurnRing>)>,
    mut yoke: Single<&mut UiTransform, (With<RollYoke>, Without<StickKnob>)>,
    ship: Res<Ship>,
) {
    use bevy::window::CursorGrabMode;
    let (g, k) = (crate::wire::STICK_GATE as f32, crate::wire::STICK_KNOB as f32);
    let (lw, lh) = (crate::wire::LEVER_W as f32, crate::wire::LEVER_H as f32);
    let (hw, hh) = (crate::wire::HANDLE.0 as f32, crate::wire::HANDLE.1 as f32);
    // (the travels: to the gate's ring, 0.4 of it from the middle; the
    // lever 0.4 of its slot's height either way)
    let travel = g * 0.4;
    let lever_travel = lh * 0.4;
    if !mouse.pressed(MouseButton::Left) {
        st.held = false;
        st.lever_held = false;
        st.roll_held = false;
    }
    if st.busy() {
        if !*grabbed {
            *grabbed = true;
            cursor.grab_mode = CursorGrabMode::Locked;
            cursor.visible = false;
        } else {
            // (screen y down; the stick's up is the ship's, the lever's
            // up is ahead)
            let d = motion.delta;
            if st.held {
                st.at = (st.at + Vec2::new(d.x, -d.y) / travel).clamp_length_max(1.0);
            }
            if st.lever_held {
                st.lever = (st.lever - d.y / lever_travel).clamp(-1.0, 1.0);
            }
            // (the roll: a hand's sweep across, some 60 px, rolls it full)
            if st.roll_held {
                st.roll = (st.roll + d.x / 60.0).clamp(-1.0, 1.0);
            }
        }
    } else if *grabbed {
        *grabbed = false;
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
    if !st.held {
        st.at = Vec2::ZERO;
    }
    if !st.lever_held {
        st.lever = 0.0;
    }
    if !st.roll_held {
        st.roll = 0.0;
    }
    let set = |n: &mut Node, left: f32, top: f32| {
        // (whatever the ship's figures say, a place on the panel)
        let (left, top) = (if left.is_finite() { left } else { 0.0 }, if top.is_finite() { top } else { 0.0 });
        let (l, t) = (Val::Px(left), Val::Px(top));
        if n.left != l || n.top != t {
            n.left = l;
            n.top = t;
        }
    };
    // the thrusters across (the ship's own frame: x right, y up)
    let across = Vec2::new(ship.rcs.x as f32, ship.rcs.y as f32).clamp_length_max(1.0);
    set(&mut knob, (g - k) * 0.5 + across.x * travel, (g - k) * 0.5 - across.y * travel);
    // rolling: the knob turns the way the ship rolls, up to 60 degrees
    // at full rate (how fast it rolls against how fast it can, whoever
    // rolls it)
    let rate = (ship.spin.z / ship.perf().turn_rate.max(1e-3)).clamp(-1.0, 1.0) as f32;
    let tilt = Rot2::radians(-rate * std::f32::consts::FRAC_PI_3);
    if yoke.rotation != tilt {
        yoke.rotation = tilt;
    }
    // the turn: yaw across (left when turning left), pitch up and down
    let turn = Vec2::new(-ship.spin.y as f32, ship.spin.x as f32) / ship.perf().turn_rate.max(1e-3) as f32;
    let turn = turn.clamp_length_max(1.0);
    set(&mut ring, (g - 14.0) * 0.5 + turn.x * travel, (g - 14.0) * 0.5 - turn.y * travel);
    // ahead and astern: the thrusters fore and aft, and the main engine
    let ahead = (-ship.rcs.z as f32 + ship.thrust as f32).clamp(-1.0, 1.0);
    set(&mut handle, (lw - hw) * 0.5, (lh - hh) * 0.5 - ahead * lever_travel);
}

/// The Messages window's log, scrolling (the wheel over it), the latest
/// at the foot (in the flight display's window, and over the map).
pub fn messages_body(b: &mut ChildSpawnerCommands) {
    b.spawn((Node { height: Val::Px(MESSAGES_H), overflow: Overflow::scroll_y(), flex_direction: FlexDirection::Column, ..default() }, ScrollPosition::default(), MessageBox)).with_children(|m| {
        m.spawn((Text::new(""), text(13.0, AMBER), Node { flex_shrink: 0.0, ..default() }, Pickable::IGNORE)).with_children(|t| {
            for i in 0..crate::player::MESSAGE_LOG {
                t.spawn((TextSpan::new(""), text(13.0, AMBER), MessageLine(i)));
            }
        });
    });
}

/// width of the flight display's left windows
pub const LEFT_W_PX: f32 = LEFT_W;

/// The latest message, shown on the screens that hide the HUD (and its
/// Messages window): the station screen, the ship screen.
#[derive(Component)]
pub struct MessageEcho;

/// Keep the echoes of the latest message up to date (blank once it has
/// faded).
pub fn echo_messages(msg: Res<crate::player::Message>, mut texts: Query<(&mut Text, &mut TextColor), With<MessageEcho>>) {
    let s = if msg.remaining > 0.0 { msg.log.back().map_or(String::new(), |(m, _, _)| m.replace('\n', " ")) } else { String::new() };
    let c = if msg.log.back().is_some_and(|l| l.2) { crate::player::MISSION_BLUE } else { AMBER };
    for (mut t, mut col) in texts.iter_mut() {
        if t.0 != s {
            t.0 = s.clone();
        }
        if col.0 != c {
            col.0 = c;
        }
    }
}

/// Put the flight display's nodes under one root (all but the messages,
/// which show over the map and the station screen too).
pub fn parent_hud(
    mut commands: Commands,
    nodes: Query<Entity, (With<Node>, Without<ChildOf>, Without<OverScreens>, Without<crate::map::MapRoot>)>,
) {
    let root = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            Pickable::IGNORE,
            HudRoot,
        ))
        .id();
    for e in nodes.iter() {
        commands.entity(root).add_child(e);
    }
}

/// where the nose points (the middle of the screen)
#[derive(Component)]
pub struct Crosshair;
/// looking back with the direction of travel centred: the engine faces
/// along it, so a burn brakes
#[derive(Component)]
pub struct BrakeHint;

const MARKER: f32 = 26.0;
const ARROW: f32 = 24.0;
const CROSSHAIR: f32 = 40.0;
/// nose and direction of travel within this many pixels: aligned
const ALIGNED_PX: f32 = 5.0;
const YELLOW: Color = Color::srgb(1.0, 0.95, 0.2);
/// the target's square with something in the way
const BLOCKED: Color = Color::srgb(0.6, 0.6, 0.62);

/// The body (other than the target, and any the ship is inside of) that
/// lies across the straight line from the ship to the target at `tp`, at
/// game time `t`, nearest the ship first: flying straight there, the ship
/// would hit it.
pub fn in_the_way(model: &SystemModel, ship: &Ship, tp: bevy::math::DVec3, t: f64) -> Option<usize> {
    let a = ship.pos;
    let ab = tp - a;
    let len2 = ab.length_squared();
    if len2 < 1.0 {
        return None;
    }
    let mut best: Option<(f64, usize)> = None;
    for (i, b) in model.bodies.iter().enumerate() {
        if ship.target_ship.is_none() && ship.target == Some(i) {
            continue;
        }
        let (c, _) = model.state(i, t);
        let r = b.radius;
        // (the station it is docked at, or a body round it)
        if (c - a).length() <= r || (c - tp).length() <= r {
            continue;
        }
        let s = ((c - a).dot(ab) / len2).clamp(0.0, 1.0);
        if (a + ab * s - c).length() < r && best.is_none_or(|x| s < x.0) {
            best = Some((s, i));
        }
    }
    best.map(|b| b.1)
}
const RED: Color = Color::srgb(1.0, 0.2, 0.15);
const CROSSHAIR_COLOR: Color = Color::srgba(0.55, 1.0, 0.65, 0.7);

const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const AMBER: Color = Color::srgb(1.0, 0.8, 0.4);

const HELP: &str = "\
Flying is on the keys; the windows have buttons for the rest.

FLIGHT    W thrust   S retro   0: main engine off / on (W S then on the thrusters)
          A D: left / right thruster (the ship goes right / left)
          Z X: bottom / top thruster (the ship goes up / down)
          (held, the thrusters build up to full thrust in about a second)
          or the stick, the lever and the roll knob in the Maneuvering Thrusters window: drag them
          arrows: turn   Q E: roll
          right mouse drag: steer
          B: rear view   C: outside view (left drag: look round, scroll: zoom)
          [ ]: time slower / faster, or the TIME buttons on the taskbar (Pause: hold time)
AUTOPILOT (an upgrade) P: fly to the target (Mk2: intercept a ship)   T: face it   F: face away   V: match speed, hold station
          on it   R: turn round
TARGET    left click on a body or ship   Tab / shift+Tab: next / previous, of the filter's sort
          (the chips in the Target window: All, Ships, Hostile, Neutral, ...; ctrl+Tab: next filter)
          shift+K: the locked ship
          the Target window draws it, with a targeting computer (drag: turn, scroll: zoom)
DRONES    in the Drone control window give each drone an order: Mine (the asteroid the ship is
          in orbit round, until the hold is full), Collect (the targeted container), Recall
SHIP      I: the ship screen (your ship in 3D, its figures and modules)
WEAPONS   (missile bays, point defence, a targeting computer) K: lock the target; in the
          Weapon control window click a missile to fire it, set the turrets' mode
          (Off, Defence: missiles only, Offence: the locked ship only, Auto: both)
LIGHTS    9: the headlights on / off (the Flight window too)
SCAN      /: scan the targeted ship (with a scanner): its cargo and where it is bound
RAILGUN   click a gun's tile in the Weapon control window to switch it on (or All on):
          a crosshair in the middle, red while it charges, green when ready; Space or
          Fire fires the next gun charged, straight ahead
STATION   L: dock (within 5 km, under 150 m/s) / undock   O: station screen (docked)
JUMP      N: next destination   J: jump (away from planets; needs a jump drive)
UPGRADES  bought at a station: shipyard, Upgrades tab
          M: star map (F2 galaxy, F3 system, F4 profile)
WINDOWS   the taskbar opens and closes them; the x closes one   F1: this help";

use crate::hud_window::text;
use crate::modules::Kind;

/// the windows' widths, px
const LEFT_W: f32 = 370.0;
const RIGHT_W: f32 = 350.0;
/// the target window's text box height, px
const TARGET_TEXT_H: f32 = 78.0;

/// A column of windows down one side of the screen.
fn column<'a>(commands: &'a mut Commands, node: Node) -> EntityCommands<'a> {
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(8.0),
            ..node
        },
        Pickable::IGNORE,
        // over the labels on bodies and ships
        ZIndex(1),
    ))
}

/// the target view's picture height, px
const VIEW_H: f32 = 170.0;

/// The windows and the taskbar.
fn spawn_windows(commands: &mut Commands, view_image: Handle<Image>, icons: &crate::weapons::MissileIcons, pics: &StickPics, arrow: Handle<Image>) {
    use KeyCode as K;
    // (down the left, wrapping into a second column when the windows open
    // there don't fit above the taskbar)
    let left = || Node { width: Val::Px(LEFT_W), ..default() };
    column(
        commands,
        Node {
            top: Val::Px(8.0),
            left: Val::Px(8.0),
            bottom: Val::Px(win::TASKBAR_H + 8.0),
            flex_wrap: FlexWrap::Wrap,
            align_content: AlignContent::FlexStart,
            align_items: AlignItems::FlexStart,
            column_gap: Val::Px(8.0),
            ..default()
        },
    )
    .with_children(|c| {
        win::window(c, Win::Flight, true, left(), |b| {
            crate::flight_panel::spawn(b);
            b.spawn((
                Text::new("REAR VIEW: the middle is behind the engine (B: forward)"),
                text(13.0, AMBER),
                Node { display: Display::None, ..default() },
                crate::camera::RearLabel,
            ));
            b.spawn((Text::new("lined up to brake: burn W"), text(13.0, YELLOW), Node { display: Display::None, ..default() }, BrakeHint));
        });
        // the thrusters by hand: a flight stick seen from above, its grip
        // dragged any way across (the ship goes that way, the thrusters on
        // the other side firing), and beside it a thrust lever for the
        // thrusters fore and aft; both back to the middle when let go, and
        // both showing what the ship is doing, whoever flies it; the main
        // engine's switch under them
        win::window(c, Win::Thrusters, true, left(), |b| {
            let (g, k) = (crate::wire::STICK_GATE as f32, crate::wire::STICK_KNOB as f32);
            let (lw, lh) = (crate::wire::LEVER_W as f32, crate::wire::LEVER_H as f32);
            let (hw, hh) = (crate::wire::HANDLE.0 as f32, crate::wire::HANDLE.1 as f32);
            b.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(6.0), padding: UiRect::all(Val::Px(6.0)), ..default() }).with_children(|col| {
                col.spawn(Node { column_gap: Val::Px(12.0), align_items: AlignItems::Center, ..default() }).with_children(|row| {
                    row.spawn((ImageNode::new(pics.gate.clone()), Node { width: Val::Px(g), height: Val::Px(g), ..default() }, StickGate))
                        .with_children(|gate| {
                            gate.spawn((
                                ImageNode::new(pics.ring.clone()),
                                Node { position_type: PositionType::Absolute, width: Val::Px(14.0), height: Val::Px(14.0), left: Val::Px((g - 14.0) * 0.5), top: Val::Px((g - 14.0) * 0.5), ..default() },
                                Pickable::IGNORE,
                                TurnRing,
                            ));
                            gate.spawn((
                                ImageNode::new(pics.knob.clone()),
                                Node { position_type: PositionType::Absolute, width: Val::Px(k), height: Val::Px(k), left: Val::Px((g - k) * 0.5), top: Val::Px((g - k) * 0.5), ..default() },
                                Pickable::IGNORE,
                                StickKnob,
                            ));
                        })
                        .observe(|ev: On<bevy::picking::events::PointerPress>, mut st: ResMut<Stick>| {
                            if ev.button == bevy::picking::pointer::PointerButton::Primary {
                                st.held = true;
                            }
                        });
                    row.spawn((ImageNode::new(pics.lever.clone()), Node { width: Val::Px(lw), height: Val::Px(lh), ..default() }))
                        .with_children(|l| {
                            l.spawn((
                                ImageNode::new(pics.handle.clone()),
                                Node { position_type: PositionType::Absolute, width: Val::Px(hw), height: Val::Px(hh), left: Val::Px((lw - hw) * 0.5), top: Val::Px((lh - hh) * 0.5), ..default() },
                                Pickable::IGNORE,
                                LeverHandle,
                            ));
                        })
                        .observe(|ev: On<bevy::picking::events::PointerPress>, mut st: ResMut<Stick>| {
                            if ev.button == bevy::picking::pointer::PointerButton::Primary {
                                st.lever_held = true;
                            }
                        });
                    // the roll control: a ridged knob under a scale; dragged
                    // left or right it rolls the ship that way, turning as
                    // the ship rolls
                    let (rw, rh) = (crate::wire::ROLL_W as f32, crate::wire::ROLL_H as f32);
                    let (yw, yh) = (crate::wire::YOKE.0 as f32, crate::wire::YOKE.1 as f32);
                    row.spawn((ImageNode::new(pics.roll.clone()), Node { width: Val::Px(rw), height: Val::Px(rh), ..default() }))
                        .with_children(|r| {
                            r.spawn((
                                ImageNode::new(pics.yoke.clone()),
                                Node { position_type: PositionType::Absolute, width: Val::Px(yw), height: Val::Px(yh), left: Val::Px((rw - yw) * 0.5), top: Val::Px(rh * crate::wire::YOKE_AT - yh * 0.5), ..default() },
                                UiTransform::default(),
                                Pickable::IGNORE,
                                RollYoke,
                            ));
                        })
                        .observe(|ev: On<bevy::picking::events::PointerPress>, mut st: ResMut<Stick>| {
                            if ev.button == bevy::picking::pointer::PointerButton::Primary {
                                st.roll_held = true;
                            }
                        });
                });
                col.spawn((Text::new(""), text(12.0, Color::srgb(0.5, 0.65, 0.58)), ThrusterLine));
            });
        });
        win::window(c, Win::Ship, true, left(), |b| {
            crate::status::spawn(b);
        });
        // the log, scrolling (the wheel over it), the latest at the foot
        win::window(c, Win::Messages, true, left(), messages_body);
        win::window(c, Win::Mining, true, left(), |b| {
            crate::drone::window_body(b, icons.pod.clone());
        });
        win::window(c, Win::Weapons, true, left(), |b| {
            crate::weapons::window_body(b, &icons);
            win::button_row(b, |r| {
                win::key_button_with(r, "Lock (K)", &[K::KeyK], false, crate::weapons::LockButton);
            });
        });
    });

    column(commands, Node { top: Val::Px(8.0), right: Val::Px(8.0), width: Val::Px(RIGHT_W), ..default() }).with_children(|c| {
        win::window(c, Win::Navigation, true, Node::default(), |b| {
            b.spawn((Text::new(""), text(14.0, GREEN), PanelText));
            // the jump drive: ready, or warming up (a bar filling)
            b.spawn((Node { column_gap: Val::Px(8.0), align_items: AlignItems::Center, margin: UiRect::vertical(Val::Px(3.0)), overflow: Overflow::clip(), ..default() }, DriveRow)).with_children(|r| {
                r.spawn((Text::new("DRIVE"), text(11.0, Color::srgb(0.5, 0.65, 0.58))));
                r.spawn((Node { width: Val::Px(90.0), height: Val::Px(7.0), border: UiRect::all(Val::Px(1.0)), flex_shrink: 0.0, ..default() }, BorderColor::all(GREEN.with_alpha(0.4)), BackgroundColor(GREEN.with_alpha(0.06)))).with_children(|b| {
                    b.spawn((Node { height: Val::Percent(100.0), width: Val::Percent(0.0), ..default() }, BackgroundColor(AMBER), DriveFill));
                });
                // (one line: cut short rather than wrapped)
                r.spawn((Text::new(""), text(12.0, GREEN), TextLayout { linebreak: bevy::text::LineBreak::NoWrap, ..default() }, DriveText));
            });
            win::button_row(b, |r| {
                // (docking is L, or the autopilot; undocking, from here)
                win::key_button_with(r, "Undock (L)", &[K::KeyL], false, UndockButton);
                win::key_button_with(r, "Station (O)", &[K::KeyO], false, Avail::Station);
            });
            win::button_row(b, |r| {
                key_button(r, "Star map (M)", &[K::KeyM]);
                win::key_button_with(r, "Next dest. (N)", &[K::KeyN], false, Avail::NextDest);
                win::key_button_with(r, "Jump (J)", &[K::KeyJ], false, Avail::Jump);
            });
        });
        // the autopilot's orders (shown with an autopilot fitted)
        win::window(c, Win::Autopilot, true, Node::default(), |b| {
            // (a long name cut at the window's edge, never a line more)
            b.spawn(Node { width: Val::Percent(100.0), min_width: Val::Px(0.0), overflow: Overflow::clip(), ..default() }).with_children(|t| {
                t.spawn((Text::new(""), text(14.0, GREEN), TextLayout { linebreak: bevy::text::LineBreak::NoWrap, ..default() }, Node { flex_shrink: 0.0, ..default() }, AutopilotText));
            });
            b.spawn((Text::new(""), text(13.0, AMBER), Node { display: Display::None, ..default() }, AutopilotWarning));
            win::button_row(b, |r| {
                win::key_button_with(r, "Fly to target (P)", &[K::KeyP], false, (Avail::Autopilot, ModeButton(Mode::Fly)));
                win::key_button_with(r, "Reverse (R)", &[K::KeyR], false, (Avail::Turn, ModeButton(Mode::Reverse)));
            });
            win::button_row(b, |r| {
                win::key_button_with(r, "Pursue (shift+P)", &[K::ShiftLeft, K::KeyP], false, (Avail::Pursue, ModeButton(Mode::Pursue)));
            });
            win::button_row(b, |r| {
                win::key_button_with(r, "Face (T)", &[K::KeyT], false, (Avail::Face, ModeButton(Mode::Face)));
                win::key_button_with(r, "Face away (F)", &[K::KeyF], false, (Avail::FaceAway, ModeButton(Mode::FaceAway)));
                win::key_button_with(r, "Match & hold (V)", &[K::KeyV], false, (Avail::Hold, ModeButton(Mode::Hold)));
            });
        });
        // the targeting computer: what is targeted, drawn (with a targeting
        // computer fitted), and what it is
        win::window(c, Win::Target, true, Node::default(), |b| {
            crate::target_view::window_body(b, view_image.clone(), VIEW_H);
            // a card as the Drone and Weapon control's: its name (red when
            // hostile) and distance, a line under it, its bars, the rest
            b.spawn((
                Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), padding: UiRect::all(Val::Px(6.0)), border: UiRect::all(Val::Px(1.0)), margin: UiRect::top(Val::Px(4.0)), ..default() },
                BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.3)),
                BackgroundColor(Color::srgba(0.0, 0.05, 0.03, 0.92)),
                TargetCard,
            ))
            .with_children(|card| {
                card.spawn(Node { justify_content: JustifyContent::SpaceBetween, column_gap: Val::Px(8.0), height: Val::Px(17.0), overflow: Overflow::clip(), ..default() }).with_children(|h| {
                    h.spawn((Text::new(""), text(14.0, GREEN), TargetTitle));
                    h.spawn((Text::new(""), text(13.0, Color::srgb(0.5, 0.65, 0.58)), TargetDist));
                });
                card.spawn(Node { height: Val::Px(15.0), overflow: Overflow::clip(), ..default() }).with_children(|t| {
                    t.spawn((Text::new(""), text(12.0, Color::srgb(0.6, 0.75, 0.66)), TargetSub));
                });
                for k in 0..2 {
                    card.spawn((Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), display: Display::None, ..default() }, TargetBar(k))).with_children(|r| {
                        r.spawn((Text::new(""), text(12.0, Color::srgb(0.5, 0.65, 0.58)), Node { width: Val::Px(42.0), ..default() }, TargetBarLabel(k)));
                        r.spawn((Node { height: Val::Px(7.0), flex_grow: 1.0, border: UiRect::all(Val::Px(1.0)), ..default() }, BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.35)), BackgroundColor(Color::srgba(0.55, 1.0, 0.65, 0.1)))).with_children(|t| {
                            t.spawn((Node { height: Val::Percent(100.0), width: Val::Percent(100.0), ..default() }, BackgroundColor(GREEN), TargetBarFill(k)));
                        });
                        r.spawn((Text::new(""), text(12.0, GREEN), Node { width: Val::Px(44.0), ..default() }, TargetBarValue(k)));
                    });
                }
                // a ship targeted: the scan, its button and a bar filling
                // as it goes
                card.spawn((Node { column_gap: Val::Px(6.0), height: Val::Px(20.0), align_items: AlignItems::Stretch, margin: UiRect::top(Val::Px(2.0)), display: Display::None, ..default() }, ScanRow)).with_children(|r| {
                    // (the button as tall as the bar, a set width)
                    r.spawn(Node { width: Val::Px(76.0), flex_shrink: 0.0, ..default() }).with_children(|w| {
                        win::key_button_small(w, "Scan (/)", &[K::Slash], Avail::Scan);
                    });
                    r.spawn((
                        Node { flex_grow: 1.0, border: UiRect::all(Val::Px(1.0)), align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default() },
                        BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.4)),
                    ))
                    .with_children(|bar| {
                        bar.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), bottom: Val::Px(0.0), width: Val::Percent(0.0), ..default() }, BackgroundColor(Color::srgba(0.3, 0.8, 1.0, 0.45)), ScanFill));
                        bar.spawn((Text::new(""), text(11.0, Color::srgb(0.6, 0.85, 1.0)), ScanWord));
                    });
                });
                // (scrolling, with a bar, when there is more than fits)
                crate::scroll::scroll_box(
                    card,
                    Node { height: Val::Px(TARGET_TEXT_H), margin: UiRect::top(Val::Px(2.0)), ..default() },
                    (),
                    Node { flex_direction: FlexDirection::Column, ..default() },
                    TargetBox,
                    |t| {
                        t.spawn((Text::new(""), text(13.0, Color::srgb(0.6, 0.75, 0.66)), Node { flex_shrink: 0.0, ..default() }, Pickable::IGNORE, TargetText));
                    },
                );
            });
            // what Tab steps through: a chip for each sort (ctrl+Tab steps
            // them on)
            b.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(3.0), row_gap: Val::Px(3.0), margin: UiRect::vertical(Val::Px(3.0)), ..default() }).with_children(|r| {
                for f in crate::player::TargetFilter::ALL {
                    // (justified: the chips share out the row)
                    r.spawn((
                        Node { flex_grow: 1.0, justify_content: JustifyContent::Center, padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
                        BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.45)),
                        BackgroundColor(CHIP_OFF),
                        FilterChip(f),
                    ))
                    .with_children(|c| {
                        c.spawn((Text::new(f.name()), text(12.0, GREEN), Pickable::IGNORE));
                    })
                    .observe(move |ev: On<bevy::picking::events::PointerClick>, mut ship: ResMut<Ship>| {
                        if ev.button == bevy::picking::pointer::PointerButton::Primary {
                            ship.filter = f;
                        }
                    });
                }
            });
            win::button_row(b, |r| {
                key_button(r, "Previous", &[K::ShiftLeft, K::Tab]);
                key_button(r, "Next (Tab)", &[K::Tab]);
            });
            win::button_row(b, |r| {
                key_button(r, "Nearest hostile (H)", &[K::KeyH]);
                win::key_button_with(r, "Locked ship (shift+K)", &[K::ShiftLeft, K::KeyK], false, Avail::LockedShip);
            });
        });
    });

    // help, in the middle, closed to start with
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(90.0),
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Pickable::IGNORE,
            ZIndex(2),
        ))
        .with_children(|c| {
            win::window(c, Win::Help, false, Node::default(), |b| {
                b.spawn((Text::new(HELP), text(13.0, Color::srgb(0.75, 0.85, 0.8))));
            });
        });

    win::taskbar(commands, arrow);
}

pub fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>, view_image: Res<crate::target_view::TargetViewImage>, icons: Res<crate::weapons::MissileIcons>) {
    commands.spawn((
        Camera3d::default(),
        Camera {
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: 70f32.to_radians(),
            near: 0.5,
            ..default()
        }),
        bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
        bevy::post_process::bloom::Bloom::NATURAL,
        Transform::default(),
        crate::jump_fx::JumpLens::default(),
        // the scene and atmospheres; outside, the ship too (camera.rs)
        bevy::camera::visibility::RenderLayers::from_layers(&[0, crate::camera::ATMOSPHERE_LAYER]),
        ShipCamera,
    ));

    let pics = StickPics {
        gate: images.add(crate::wire::stick_gate()),
        knob: images.add(crate::wire::stick_knob()),
        ring: images.add(crate::wire::turn_ring()),
        lever: images.add(crate::wire::lever_gate()),
        handle: images.add(crate::wire::lever_handle()),
        roll: images.add(crate::wire::roll_gate()),
        yoke: images.add(crate::wire::roll_yoke()),
    };
    spawn_windows(&mut commands, view_image.0.clone(), &icons, &pics, images.add(crate::textures::triangle()));

    // velocity markers: a ring with a dot (prograde) and a ring with a
    // cross (retrograde)
    let ring = |color: Color| {
        (
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(MARKER),
                height: Val::Px(MARKER),
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::all(Val::Px(MARKER * 0.5)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..default()
            },
            BorderColor::all(color),
        )
    };
    commands.spawn((ring(GREEN), Prograde)).with_children(|r| {
        r.spawn((
            Node {
                width: Val::Px(6.0),
                height: Val::Px(6.0),
                border_radius: BorderRadius::all(Val::Px(3.0)),
                ..default()
            },
            BackgroundColor(GREEN),
            ProgradeDot,
        ));
    });
    commands.spawn((
        ImageNode {
            image: images.add(crate::textures::triangle()),
            color: GREEN,
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(ARROW),
            height: Val::Px(ARROW),
            display: Display::None,
            ..default()
        },
        UiTransform::default(),
        ProgradeArrow,
    ));
    // the time bar
    crate::timebar::spawn(&mut commands);
    commands.spawn((ring(AMBER), Retrograde)).with_children(|r| {
        r.spawn((Text::new("x"), text(16.0, AMBER)));
    });
    commands.spawn((
        Text::new(""),
        text(13.0, GREEN),
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            ..default()
        },
        ProgradeSpeed,
    ));

    // the railgun's crosshair
    crate::railgun::spawn_crosshair(&mut commands);
    crate::railgun::spawn_lead(&mut commands);

    // the locked ship: a red square round it, whatever is targeted
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            border: UiRect::all(Val::Px(2.0)),
            display: Display::None,
            ..default()
        },
        BorderColor::all(RED),
        Pickable::IGNORE,
        LockSquare,
    ));

    // the target: a square round it with its distance, or an arrow at the
    // edge of the screen pointing the way to turn
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            border: UiRect::all(Val::Px(2.0)),
            display: Display::None,
            ..default()
        },
        BorderColor::all(YELLOW),
        TargetSquare,
    ));
    commands.spawn((
        ImageNode {
            image: images.add(crate::textures::triangle()),
            color: YELLOW,
            ..default()
        },
        Node {
            position_type: PositionType::Absolute,
            width: Val::Px(ARROW),
            height: Val::Px(ARROW),
            display: Display::None,
            ..default()
        },
        UiTransform::default(),
        TargetArrow,
    ));
    commands.spawn((
        Text::new(""),
        text(13.0, YELLOW),
        Node {
            position_type: PositionType::Absolute,
            display: Display::None,
            ..default()
        },
        TargetSquareDist,
    ));

    // the crosshair: four bars around a gap, in the middle of the screen
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            Pickable::IGNORE,
            crate::camera::CrosshairRoot,
        ))
        .with_children(|c| {
            c.spawn(Node {
                width: Val::Px(CROSSHAIR),
                height: Val::Px(CROSSHAIR),
                ..default()
            })
            .with_children(|x| {
                let (len, thick) = (13.0, 2.0);
                let mid = (CROSSHAIR - thick) * 0.5;
                for (l, t, w, h) in [
                    (mid, 0.0, thick, len),
                    (mid, CROSSHAIR - len, thick, len),
                    (0.0, mid, len, thick),
                    (CROSSHAIR - len, mid, len, thick),
                ] {
                    x.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: Val::Px(l),
                            top: Val::Px(t),
                            width: Val::Px(w),
                            height: Val::Px(h),
                            ..default()
                        },
                        BackgroundColor(CROSSHAIR_COLOR),
                        Crosshair,
                    ));
                }
            });
        });
}

/// a span of time: seconds, minutes, hours
fn fmt_secs(s: f64) -> String {
    let s = s.max(0.0).round() as i64;
    match s {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{}:{:02}", s / 60, s % 60),
        s => format!("{}h {:02}m", s / 3600, (s % 3600) / 60),
    }
}

pub fn fmt_dist(m: f64) -> String {
    let m = m.abs();
    if m < 10_000.0 {
        format!("{m:.0} m")
    } else if m < 1.0e9 {
        format!("{:.0} km", m / 1000.0)
    } else {
        format!("{:.3} AU", m / galaxy::AU)
    }
}

fn fmt_speed(v: f64) -> String {
    if v.abs() < 10_000.0 {
        format!("{v:.0} m/s")
    } else {
        format!("{:.1} km/s", v / 1000.0)
    }
}


#[allow(clippy::too_many_arguments)]
pub fn update(
    keys: Res<ButtonInput<KeyCode>>,
    model: Res<SystemModel>,
    galaxy: Res<Galaxy>,
    ship: Res<Ship>,
    time: Res<Time>,
    mut msg: ResMut<Message>,
    mut panel: Single<&mut Text, (With<PanelText>, Without<FlightText>)>,
    mut lines: Query<(&MessageLine, &mut TextSpan, &mut TextColor)>,
    mut windows: Query<&mut HudWindow>,
) {
    if keys.just_pressed(KeyCode::F1) {
        win::toggle(&mut windows, Win::Help);
    }

    // where the ship is, and where it can jump to
    let mut p = String::new();
    if ship.docked {
        p += &format!("docked at {}, port {}\n", model.bodies[ship.station].name, ship.port.map_or(0, |p| p + 1));
    }
    match ship.jump_dest {
        Some(j) => {
            let d = galaxy.systems[j].pos.distance(galaxy.systems[model.index].pos);
            p += &format!("jump to {}: {:.1} ly, {:.1} t of fuel", galaxy.systems[j].name, d, d * 0.45);
        }
        None => p += "no jump destination: N or the star map (M) picks one",
    }
    panel.0 = p;

    // the message log, the latest bright while it is new
    msg.remaining -= time.delta_secs();
    let n = msg.log.len();
    for (l, mut span, mut colour) in lines.iter_mut() {
        let Some((m, count, mission)) = msg.log.get(l.0) else {
            span.0 = String::new();
            continue;
        };
        let line = if *count > 1 { format!("{m} (x{count})") } else { m.clone() };
        span.0 = if l.0 + 1 < n { format!("{line}\n") } else { line };
        // (the missions' in bright blue, new or old; the latest of the
        // rest amber while new)
        colour.0 = match (*mission, l.0 + 1 == n && msg.remaining > 0.0) {
            (true, true) => Color::srgb(0.6, 0.87, 1.0),
            (true, false) => crate::player::MISSION_BLUE,
            (false, true) => AMBER,
            (false, false) => Color::srgb(0.6, 0.7, 0.62),
        };
    }
}

/// A new target: the target window's text back at the top (the wheel
/// scrolls it, as any scrolling box).
pub fn scroll_target(ship: Res<Ship>, mut shown: Local<(Option<usize>, Option<u32>)>, mut q: Single<&mut ScrollPosition, With<TargetBox>>) {
    let target = (ship.target, ship.target_ship);
    if *shown != target {
        *shown = target;
        q.0.y = 0.0;
    }
}

/// The target window: what the target is, and how it moves relative to us.
#[allow(clippy::too_many_arguments)]
/// What the Target window says about the target: its name (and how to
/// colour it), a line under it, its distance, bars (hull, fuel: label,
/// share, figure), and the rest.
struct TargetInfo {
    title: String,
    hostile: bool,
    sub: String,
    dist: String,
    bars: Vec<(&'static str, f32, String)>,
    body: String,
}

fn target_window(model: &SystemModel, galaxy: &Galaxy, fleet: &crate::npc::Fleet, ship: &Ship, drones: &crate::drone::Drones, deposits: &crate::drone::Deposits, t: f64) -> Option<TargetInfo> {
    let (tp, tv) = crate::player::target_state(model, fleet, ship, t)?;
    let mut s;
    let (title, sub);
    let mut hostile = false;
    let mut bars: Vec<(&'static str, f32, String)> = Vec::new();
    // how far to its surface
    let mut surface = (tp - ship.pos).length();
    if let Some(id) = ship.target_ship.filter(|&id| crate::player::is_drone(id)) {
        let i = crate::player::drone_index(id);
        title = format!("DRONE {}", i + 1);
        sub = "yours, a pod 1.1 m across".to_string();
        s = format!("{}\n", drones.units.get(i).map_or(String::new(), |u| u.doing(model, t)));
    } else if let Some(c) = ship.target_ship.and_then(|id| ship.crates.iter().find(|c| c.id == id)) {
        title = "CARGO CONTAINER".to_string();
        sub = "from a wreck, adrift".to_string();
        s = format!("{} t of {}\na drone ordered to Collect brings it in\n", c.tons, market::GOODS[c.good].to_lowercase());
    } else if let Some(o) = ship.target_ship.and_then(|id| ship.objects.iter().find(|o| o.id == id)) {
        title = format!("{}{}", o.name, if ship.lock == Some(o.id) { "  LOCKED" } else { "" });
        sub = format!("{}, {}", o.kind.name(), crate::factions::FACTIONS[o.owner as usize].name);
        bars.push(("HULL", o.hull, format!("{:.0}%", o.hull * 100.0)));
        s = format!(
            "in orbit round {}\nmass {:.0} t, {:.0} m across\na drone docking port: a drone can repair it, hack it or download its data\n",
            model.bodies.get(o.parent).map_or("?", |b| b.name.as_str()),
            o.kind.size() * 0.6,
            o.kind.size()
        );
    } else if let Some(m) = ship.target_ship.and_then(|id| ship.tracks.iter().find(|m| m.id == id)) {
        let ty = &crate::weapons::MISSILES[m.kind];
        title = format!("{} TORPEDO", ty.name.to_uppercase());
        bars.push(("FUEL", (m.fuel / ty.burn) as f32, format!("{:.0} s", m.fuel)));
        use crate::weapons::Side;
        let who = |side: Side| match side {
            Side::Player => "you".to_string(),
            Side::Npc(id) => fleet.npc(id).map_or("a ship gone".to_string(), |n| n.name.clone()),
        };
        hostile = m.owner != Side::Player;
        sub = match m.owner {
            Side::Player => "yours, 3.3 m long".to_string(),
            Side::Npc(_) => format!("hostile, fired by {}", who(m.owner)),
        };
        s = String::new();
        s += &format!("after {}{}\n", who(m.target), if m.misses > 0 { format!(", missed {} time{}: coming round", m.misses, if m.misses == 1 { "" } else { "s" }) } else { String::new() });
        let tgt = match m.target {
            Side::Player => Some((ship.pos, ship.vel)),
            Side::Npc(id) => fleet.state(id).map(|(p, v, _)| (p, v)),
        };
        if let Some((p, v)) = tgt {
            s += &format!("{} to go, closing {:.0} m/s\n", fmt_dist((p - m.pos).length()), -(v - m.vel).dot((p - m.pos).normalize_or_zero()));
        }
    } else if let Some(id) = ship.target_ship {
        let n = fleet.npc(id)?;
        let c = &crate::ships::CLASSES[n.class];
        let load: u32 = n.cargo.iter().sum();
        title = format!("{}{}", n.name, if ship.lock == Some(id) { "  LOCKED" } else { "" });
        hostile = ship.lock == Some(id) || n.alert_until > t;
        sub = format!("{}, {}, {}", c.name, c.kind, crate::factions::name(n.faction));
        bars.push(("HULL", n.hull, format!("{:.0}%", n.hull * 100.0)));
        s = String::new();
        // its systems hurt
        let hurt: Vec<String> = crate::systems::Fitted::of_arms(&n.arms)
            .systems()
            .into_iter()
            .filter_map(|sys| {
                let h = n.health.get(sys);
                (h < 0.995).then(|| if h <= 0.0 { format!("{} wrecked", sys.name()) } else { format!("{} {:.0}%", sys.name(), h * 100.0) })
            })
            .collect();
        if !hurt.is_empty() {
            s += &format!("DAMAGED {}\n", hurt.join(", "));
        }
        s += &format!("ARMS {}\n", arms(&n.arms, n.alert_until > t));
        if n.bounty > 0 {
            s += &format!("BOUNTY {} cr\n", n.bounty);
        }
        // (what it carries and where it is bound: known once scanned)
        let known = n.scanned;
        if known {
            s += &format!("mass {:.0} t ({:.0} t + {load} t cargo)\n", c.mass(load), c.dry_t);
        } else {
            s += &format!("mass {:.0} t and its cargo\n", c.dry_t);
        }
        if let Some((what, bound)) = fleet.activity(id) {
            s += &format!("{what}\n");
            match bound {
                _ if !known => {}
                Some(to) => {
                    let ly = galaxy.systems[to].pos.distance(galaxy.systems[model.index].pos);
                    s += &format!("bound for {} ({ly:.1} ly)\n", galaxy.systems[to].name);
                }
                None if !fleet.is_docked(id) => s += &format!("bound for {}\n", model.hub.map_or("the station".to_string(), |h| model.bodies[h].name.clone())),
                None => {}
            }
        }
        if known {
            let goods: Vec<String> = (0..market::N_GOODS).filter(|&g| n.cargo[g] > 0).map(|g| format!("{} t {}", n.cargo[g], market::GOODS[g])).collect();
            s += &if goods.is_empty() { "hold empty\n".to_string() } else { format!("cargo {}\n", goods.join(", ")) };
        } else {
            s += "cargo and destination unknown: scan it\n";
        }
    } else {
        let i = ship.target?;
        let b = &model.bodies[i];
        title = b.name.clone();
        s = String::new();
        let kind;
        match b.kind {
            BodyKind::Station => {
                let st = model.station_info(i);
                let dock = model.dock(i);
                let free = (0..dock.ports.len())
                    .filter(|&p| dock.occupied.get(p).is_some_and(|o| o.is_none()) && !(ship.docked && ship.station == i && ship.port == Some(p)))
                    .count();
                let people = if st.produce.is_some() { format!("{} aboard", galaxy::fmt_population(st.population)) } else { format!("{} below", galaxy::fmt_population(st.population)) };
                kind = format!("{}, {} economy{}, {}", if st.produce.is_some() { "mining station" } else { "station" }, st.economy.label(), if st.shipyard { ", shipyard" } else { "" }, crate::factions::name(crate::factions::station_owner(st)));
                s += &format!("{people}\ndocking ports: {} of {} free\n", free, dock.ports.len());
            }
            _ => {
                surface -= b.radius;
                kind = model.describe(i);
                if b.ore.is_some() {
                    match deposits.left(model.index, i, b.radius) {
                        0 => s += "mined out\n",
                        n => s += &format!("deposit: {n} t left\n"),
                    }
                }
            }
        }
        sub = kind;
    }
    let info = |body: String, dist: String| TargetInfo { title: title.clone(), hostile, sub: sub.clone(), dist, bars: bars.clone(), body: body.trim_end().to_string() };
    if ship.docked && (ship.target == Some(ship.station) && ship.target_ship.is_none()) {
        return Some(info(s, "docked".into()));
    }
    let d = tp - ship.pos;
    let rel = ship.vel - tv;
    let closing = if d.length() > 0.0 { rel.dot(d.normalize()) } else { 0.0 };
    s += &format!("rel. speed {}, closing {}", fmt_speed(rel.length()), fmt_speed(closing));
    if closing > 1.0 {
        s += &format!("\narrival in {}", fmt_eta(surface.max(0.0) / closing));
    }
    Some(info(s, fmt_dist(surface)))
}

fn fmt_eta(s: f64) -> String {
    if s < 120.0 {
        format!("{s:.0} s")
    } else if s < 7200.0 {
        format!("{:.0} min", s / 60.0)
    } else if s < 172_800.0 {
        format!("{:.1} h", s / 3600.0)
    } else {
        format!("{:.1} days", s / 86400.0)
    }
}

/// The prograde and retrograde markers. When the prograde direction is off
/// screen, an arrow at the screen edge points the way to turn. When the nose
/// (the crosshair) lines up with the direction of travel, both turn yellow.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn velocity_markers(
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    ship: Res<Ship>,
    view: Res<crate::camera::View>,
    camera: Single<(&Camera, &GlobalTransform), With<ShipCamera>>,
    mut pro: Single<(&mut Node, &mut BorderColor), (With<Prograde>, Without<Retrograde>, Without<ProgradeSpeed>, Without<ProgradeArrow>)>,
    mut dot: Single<&mut BackgroundColor, (With<ProgradeDot>, Without<Crosshair>)>,
    mut arrow: Single<(&mut Node, &mut UiTransform), (With<ProgradeArrow>, Without<Prograde>, Without<Retrograde>, Without<ProgradeSpeed>)>,
    mut retro: Single<&mut Node, (With<Retrograde>, Without<Prograde>, Without<ProgradeSpeed>, Without<ProgradeArrow>)>,
    mut speed: Single<(&mut Node, &mut Text, &mut TextColor), (With<ProgradeSpeed>, Without<Prograde>, Without<Retrograde>, Without<ProgradeArrow>)>,
    mut crosshair: Query<&mut BackgroundColor, (With<Crosshair>, Without<ProgradeDot>)>,
    mut brake_hint: Single<&mut Node, (With<BrakeHint>, Without<Prograde>, Without<Retrograde>, Without<ProgradeSpeed>, Without<ProgradeArrow>)>,
    fleet: Res<crate::npc::Fleet>,
) {
    let (cam, cam_gt) = *camera;
    let t = clock.t;
    pro.0.display = Display::None;
    arrow.0.display = Display::None;
    retro.display = Display::None;
    speed.0.display = Display::None;
    let mut aligned = false;

    let set_colours = |aligned: bool,
                       pro: &mut BorderColor,
                       dot: &mut BackgroundColor,
                       crosshair: &mut Query<&mut BackgroundColor, (With<Crosshair>, Without<ProgradeDot>)>,
                       speed: &mut TextColor| {
        let c = if aligned { YELLOW } else { GREEN };
        *pro = BorderColor::all(c);
        dot.0 = c;
        speed.0 = c;
        for mut bar in crosshair.iter_mut() {
            bar.0 = if aligned { YELLOW } else { CROSSHAIR_COLOR };
        }
    };

    'markers: {
        // (directions: shown in the outside view too, seen from the camera;
        // lining the nose up with one is for the cockpit)
        if ship.docked {
            break 'markers;
        }
        // velocity relative to the target, or the nearest body
        let frame_vel = match crate::player::target_state(&model, &fleet, &ship, t) {
            Some((_, v)) => v,
            None => model.state(crate::player::velocity_frame(&model, &ship, t), t).1,
        };
        let rel = ship.vel - frame_vel;
        let v = rel.length();
        if v < 0.5 {
            break 'markers;
        }
        let dir = (rel / v).as_vec3();
        let Some(size) = cam.logical_viewport_size() else {
            break 'markers;
        };
        let centre = size * 0.5;
        let inv = cam_gt.rotation().inverse();

        let on_screen = |d: Vec3| -> Option<Vec2> {
            if (inv * d).z >= 0.0 {
                return None; // behind
            }
            let p = crate::camera::to_viewport(cam, cam_gt, cam_gt.translation() + d * 100_000.0).ok()?;
            let m = MARKER * 0.5;
            (p.x >= m && p.y >= m && p.x <= size.x - m && p.y <= size.y - m).then_some(p)
        };

        // where the speed goes, next to the ring or the arrow
        let label_at;
        match on_screen(dir) {
            Some(p) => {
                pro.0.display = Display::Flex;
                pro.0.left = Val::Px(p.x - MARKER * 0.5);
                pro.0.top = Val::Px(p.y - MARKER * 0.5);
                aligned = !view.external && (p - centre).length() <= ALIGNED_PX;
                label_at = p;
            }
            None => {
                // an arrow at the edge, pointing the way to turn
                let local = inv * dir;
                let s = Vec2::new(local.x, -local.y);
                let s = if s.length() < 1e-4 { Vec2::Y } else { s.normalize() };
                let half = centre - Vec2::splat(ARROW);
                let k = (half.x / s.x.abs().max(1e-6)).min(half.y / s.y.abs().max(1e-6));
                let p = centre + s * k;
                arrow.0.display = Display::Flex;
                arrow.0.left = Val::Px(p.x - ARROW * 0.5);
                arrow.0.top = Val::Px(p.y - ARROW * 0.5);
                // the triangle points up (screen -y); turn it towards s
                arrow.1.rotation = Rot2::radians(s.x.atan2(-s.y));
                label_at = p;
            }
        }
        let (ref mut node, ref mut text, _) = *speed;
        node.display = Display::Flex;
        node.left = Val::Px(label_at.x + MARKER * 0.5 + 4.0);
        node.top = Val::Px(label_at.y - 8.0);
        text.0 = fmt_speed(v);
        if label_at.x > size.x - 120.0 {
            node.left = Val::Px(label_at.x - MARKER * 0.5 - 90.0);
        }
        if let Some(r) = on_screen(-dir) {
            retro.display = Display::Flex;
            retro.left = Val::Px(r.x - MARKER * 0.5);
            retro.top = Val::Px(r.y - MARKER * 0.5);
        }
    }
    set_colours(aligned, &mut pro.1, &mut dot, &mut crosshair, &mut speed.2);
    let want = if aligned && view.looking_back() { Display::Flex } else { Display::None };
    if brake_hint.display != want {
        brake_hint.display = want;
    }
}

/// What a ship carries to fight with, in a line: its missile bays and
/// what is left in them, by mark, and its turrets; and whether it is
/// fighting back.
fn arms(a: &crate::npc::Arms, hostile: bool) -> String {
    let mut parts = Vec::new();
    if a.bays > 0 {
        let marks: Vec<String> = (0..crate::weapons::N_MISSILES)
            .rev()
            .filter_map(|k| {
                let n = a.missiles.iter().filter(|&&m| m as usize == k).count();
                (n > 0).then(|| format!("{n} Mk{}", k + 1))
            })
            .collect();
        let left = if marks.is_empty() { "empty".to_string() } else { marks.join(", ") };
        parts.push(format!("{} torpedo bay{} ({left})", a.bays, if a.bays == 1 { "" } else { "s" }));
    }
    if !a.turrets.is_empty() {
        let marks: Vec<String> = a.turrets.iter().map(|m| format!("Mk{m}")).collect();
        parts.push(format!("point defence {}", marks.join(", ")));
    }
    if a.railgun > 0 {
        parts.push(format!("railgun Mk{}", a.railgun));
    }
    if a.drones > 0 {
        parts.push(format!("{} drone{}", a.drones, if a.drones == 1 { "" } else { "s" }));
    }
    let mut s = if parts.is_empty() { "none".to_string() } else { parts.join(", ") };
    if hostile {
        s += "  HOSTILE";
    }
    s
}

/// A bar of ten blocks, `share` (0..1) of them full.

/// how big the target is, m (across), and how far its surface is
fn target_size(model: &SystemModel, fleet: &crate::npc::Fleet, ship: &Ship, centre_dist: f64) -> (f64, f64) {
    if ship.target_ship.is_some_and(crate::player::is_drone) {
        return (1.1, centre_dist);
    }
    if ship.target_ship.is_some_and(crate::weapons::is_crate) {
        return (3.2, centre_dist);
    }
    if ship.target_ship.is_some_and(crate::weapons::is_missile) {
        return (3.3, centre_dist);
    }
    if let Some(id) = ship.target_ship {
        let len = fleet.npc(id).map_or(30.0, |n| crate::ships::CLASSES[n.class].length as f64);
        return (len, centre_dist);
    }
    match ship.target {
        Some(i) if model.bodies[i].kind == BodyKind::Station => (model.dock(i).shape.radius as f64 * 2.0, centre_dist),
        Some(i) => (model.bodies[i].radius * 2.0, centre_dist - model.bodies[i].radius),
        None => (0.0, centre_dist),
    }
}

/// The yellow square round the target, with its distance; when the target
/// is off screen (or behind), a yellow arrow at the edge pointing the way to
/// turn, with the distance next to it.
#[allow(clippy::type_complexity)]
pub fn target_marker(
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    ship: Res<Ship>,
    fleet: Res<crate::npc::Fleet>,
    camera: Single<(&Camera, &GlobalTransform, &Projection), With<ShipCamera>>,
    mut square: Single<(&mut Node, &mut BorderColor), (With<TargetSquare>, Without<TargetArrow>, Without<TargetSquareDist>, Without<ProgradeArrow>)>,
    mut arrow: Single<(&mut Node, &mut UiTransform), (With<TargetArrow>, Without<TargetSquare>, Without<TargetSquareDist>, Without<ProgradeArrow>)>,
    mut dist: Single<(&mut Node, &mut Text, &mut TextColor), (With<TargetSquareDist>, Without<TargetSquare>, Without<TargetArrow>, Without<ProgradeArrow>)>,
    time: Res<Time>,
    green: Single<&Node, (With<ProgradeArrow>, Without<TargetArrow>, Without<TargetSquare>, Without<TargetSquareDist>)>,
) {
    // a ship locked on goes red; locking on, it flashes; something in the
    // way, straight between the ship and it (a planet come round into
    // the path, say), grey
    let lock = ship.lock.filter(|&id| ship.target_ship == Some(id));
    let blocker = crate::player::target_state(&model, &fleet, &ship, clock.t).and_then(|(tp, _)| in_the_way(&model, &ship, tp, clock.t));
    let colour = match lock {
        Some(_) if ship.lock_t >= crate::weapons::LOCK_SECS => RED,
        Some(_) if (time.elapsed_secs() * 6.0) as i32 % 2 == 0 => RED,
        _ if blocker.is_some() => BLOCKED,
        _ => YELLOW,
    };
    if square.1.top != colour {
        *square.1 = BorderColor::all(colour);
    }
    if dist.2.0 != colour {
        dist.2.0 = colour;
    }
    let square = &mut square.0;
    square.display = Display::None;
    arrow.0.display = Display::None;
    dist.0.display = Display::None;
    let (cam, cam_gt, proj) = *camera;
    let Some((tp, _)) = crate::player::target_state(&model, &fleet, &ship, clock.t) else {
        return;
    };
    // docked, the station is all round: no square for it
    if ship.docked && ship.target_ship.is_none() && ship.target == Some(ship.station) {
        return;
    }
    let Some(size) = cam.logical_viewport_size() else {
        return;
    };
    let rel = tp - ship.pos;
    let from_cam = rel - cam_gt.translation().as_dvec3();
    let (across, surface) = target_size(&model, &fleet, &ship, rel.length());
    let label = match blocker {
        Some(b) => format!("{}  {} in the way", fmt_dist(surface.max(0.0)), model.bodies[b].name),
        None => fmt_dist(surface.max(0.0)),
    };
    let inv = cam_gt.rotation().inverse();
    let local = inv * from_cam.as_vec3();
    let in_front = local.z < 0.0;
    let at = if in_front { crate::camera::to_viewport(cam, cam_gt, rel.as_vec3()).ok() } else { None };
    let margin = 4.0;
    match at.filter(|p| p.x >= margin && p.y >= margin && p.x <= size.x - margin && p.y <= size.y - margin) {
        Some(p) => {
            // its apparent size, within limits
            let fov = match proj {
                Projection::Perspective(p) => p.fov,
                _ => 1.2,
            };
            let d = from_cam.length().max(1e-3);
            let ang = ((across * 0.5) / d).min(1.0).asin() as f32;
            let px = (ang.tan() / (fov * 0.5).tan() * size.y).clamp(SQUARE_MIN, SQUARE_MAX);
            square.display = Display::Flex;
            square.left = Val::Px(p.x - px * 0.5);
            square.top = Val::Px(p.y - px * 0.5);
            square.width = Val::Px(px);
            square.height = Val::Px(px);
            let (ref mut node, ref mut text, _) = *dist;
            node.display = Display::Flex;
            node.left = Val::Px(p.x - px * 0.5);
            node.top = Val::Px(p.y + px * 0.5 + 3.0);
            text.0 = label;
        }
        None => {
            // which way to turn: the target's direction on the screen plane
            let centre = size * 0.5;
            let s = Vec2::new(local.x, -local.y);
            let s = if s.length() < 1e-4 { Vec2::Y } else { s.normalize() };
            let half = centre - Vec2::splat(ARROW * 1.5);
            let k = (half.x / s.x.abs().max(1e-6)).min(half.y / s.y.abs().max(1e-6));
            let mut p = centre + s * k;
            // the green direction-of-travel arrow there too: step aside
            // along the edge
            if green.display != Display::None {
                let px = |v: Val| if let Val::Px(x) = v { x } else { 0.0 };
                let g = Vec2::new(px(green.left), px(green.top)) + Vec2::splat(ARROW * 0.5);
                let gap = ARROW * 1.6;
                if p.distance(g) < gap {
                    let along = Vec2::new(-s.y, s.x);
                    // on the top and bottom edges, to the left: the green
                    // arrow's speed reads to its right
                    let side = if along.x.abs() > 0.5 {
                        -along.x.signum()
                    } else if (p - g).dot(along) >= 0.0 {
                        1.0
                    } else {
                        -1.0
                    };
                    p = g + along * side * gap;
                    p = p.clamp(centre - half, centre + half);
                    // pushed into a corner: the other way
                    if p.distance(g) < gap * 0.9 {
                        p = (g - along * side * gap).clamp(centre - half, centre + half);
                    }
                }
            }
            arrow.0.display = Display::Flex;
            arrow.0.left = Val::Px(p.x - ARROW * 0.5);
            arrow.0.top = Val::Px(p.y - ARROW * 0.5);
            arrow.1.rotation = Rot2::radians(s.x.atan2(-s.y));
            // the distance on the inside of the arrow
            let (ref mut node, ref mut text, _) = *dist;
            node.display = Display::Flex;
            let inward = p - s * (ARROW + 10.0);
            node.left = Val::Px((inward.x - 30.0).clamp(4.0, size.x - 110.0));
            node.top = Val::Px((inward.y - 8.0).clamp(4.0, size.y - 20.0));
            text.0 = label;
        }
    }
}

/// Left click on a body (its disc, a small area around it, or its label)
/// makes it the navigation target.
pub fn click_select(
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    mut ship: ResMut<Ship>,
    mut msg: ResMut<Message>,
    view: Res<crate::camera::View>,
    camera: Single<(&Camera, &GlobalTransform, &Projection), With<ShipCamera>>,
    map: Res<crate::map::MapState>,
    fleet: Res<crate::npc::Fleet>,
    screen: Res<crate::station_ui::StationScreen>,
    over_ui: Res<PointerOverUi>,
) {
    if map.open || screen.covers() || over_ui.0 || view.press_on_ui {
        return;
    }
    // outside, left drag turns the camera: select on a release that did not drag
    let clicked = if view.external {
        mouse.just_released(MouseButton::Left) && view.drag <= crate::camera::CLICK_SLOP
    } else {
        mouse.just_pressed(MouseButton::Left)
    };
    if !clicked {
        return;
    }
    let Some(cursor) = window.cursor_position() else {
        return;
    };
    let (cam, cam_gt, proj) = *camera;
    let fov = match proj {
        Projection::Perspective(p) => p.fov,
        _ => 1.2,
    };
    let half_h = cam.logical_viewport_size().map_or(400.0, |s| s.y * 0.5);
    let t = clock.t;

    // Hits: near a body's centre or on its label first (the nearest centre
    // wins), then anywhere on a body's disc (the body in front wins, as it
    // hides the others there).
    let mut best: Option<(Result<usize, u32>, (u8, f32))> = None;
    for (i, b) in model.bodies.iter().enumerate() {
        if ship.docked && i == ship.station {
            continue;
        }
        let (p, _) = model.state(i, t);
        // from the camera, which is off the ship in the outside view
        let rel = p - ship.pos;
        let rel_cam = rel - cam_gt.translation().as_dvec3();
        let d = rel_cam.length();
        if rel_cam.as_vec3().dot(cam_gt.forward().as_vec3()) <= 0.0 {
            continue;
        }
        let Ok(v) = crate::camera::to_viewport(cam, cam_gt, rel.as_vec3()) else {
            continue;
        };
        // apparent radius in pixels
        let ang = (b.radius / d.max(b.radius * 1.0001)).asin() as f32;
        let r_px = ang.tan() / (fov * 0.5).tan() * half_h;
        let centre = (cursor - v).length();
        // the label, to the right of the body
        let label_w = 8.0 * (b.name.len() as f32 + 12.0);
        let on_label =
            cursor.x >= v.x && cursor.x <= v.x + 8.0 + label_w && (cursor.y - v.y).abs() <= 12.0;
        let score = if centre <= 20.0 || on_label {
            (0, centre)
        } else if centre <= r_px {
            (1, d as f32)
        } else {
            continue;
        };
        if best.is_none_or(|(_, s)| score < s) {
            best = Some((Ok(i), score));
        }
    }
    // ships in sensor range, and the drone while it is out: on
    // them, or on their label
    let tracks: Vec<(u32, bevy::math::DVec3)> = ship
        .tracks
        .iter()
        .map(|m| (m.id, m.pos))
        .chain(ship.drones_out.iter().map(|d| (d.0, d.1)))
        .chain(ship.crates.iter().map(|c| (c.id, c.pos)))
        .chain(ship.objects.iter().map(|o| (o.id, o.pos)))
        .collect();
    for (id, p) in fleet.positions().chain(tracks) {
        let rel = p - ship.pos;
        // (objects in space are charted, as the bodies are: picked at any
        // distance; ships and the rest in sensor range)
        let named_far = crate::objects::is_object(id);
        if (rel.length() > crate::npc::SENSOR_RANGE && !named_far) || (ship.docked && fleet.is_docked(id) && rel.length() > 400.0) {
            continue;
        }
        let rel_cam = rel - cam_gt.translation().as_dvec3();
        if rel_cam.as_vec3().dot(cam_gt.forward().as_vec3()) <= 0.0 {
            continue;
        }
        let Ok(v) = crate::camera::to_viewport(cam, cam_gt, rel.as_vec3()) else {
            continue;
        };
        let centre = (cursor - v).length();
        let on_label = cursor.x >= v.x + 6.0 && cursor.x <= v.x + 300.0 && (cursor.y - (v.y + 14.0)).abs() <= 10.0;
        if centre <= 20.0 || on_label {
            let score = (0, centre);
            if best.is_none_or(|(_, s)| score < s) {
                best = Some((Err(id), score));
            }
        }
    }
    if let Some((Err(id), _)) = best {
        crate::player::select_ship(&mut ship, &fleet, id, &mut msg);
    } else if let Some((Ok(i), _)) = best {
        if ship.target != Some(i) || ship.target_ship.is_some() {
            ship.target = Some(i);
            ship.target_ship = None;
            msg.show(format!("Target: {}", model.bodies[i].name));
        }
    }
}

/// Names and distances next to every body, in screen space.
pub fn labels(
    mut commands: Commands,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    ship: Res<Ship>,
    camera: Single<(&Camera, &GlobalTransform), With<ShipCamera>>,
    mut q: Query<(Entity, &Label, &mut Text, &mut Node, &mut TextColor)>,
    root: Single<Entity, With<HudRoot>>,
) {
    let (cam, cam_gt) = *camera;
    let t = clock.t;
    let n = model.bodies.len();

    // where each body's label would go; the target and nearer bodies win
    // when labels would overlap
    let mut spots: Vec<Option<(Vec2, f64)>> = vec![None; n];
    for (i, b) in model.bodies.iter().enumerate() {
        if ship.docked && i == ship.station {
            continue;
        }
        let (p, _) = model.state(i, t);
        let rel = (p - ship.pos).as_vec3();
        if rel.dot(cam_gt.forward().as_vec3()) <= 0.0 {
            continue;
        }
        if let Ok(v) = crate::camera::to_viewport(cam, cam_gt, rel) {
            let d = (p - ship.pos).length()
                - if b.kind == BodyKind::Station { 0.0 } else { b.radius };
            spots[i] = Some((v, d));
        }
    }
    let mut order: Vec<usize> = (0..n).filter(|&i| spots[i].is_some()).collect();
    order.sort_by(|&a, &b| {
        let pa = (Some(a) != ship.target, spots[a].unwrap().1);
        let pb = (Some(b) != ship.target, spots[b].unwrap().1);
        pa.partial_cmp(&pb).unwrap()
    });
    let mut placed: Vec<Vec2> = Vec::new();
    let mut show = vec![false; n];
    for i in order {
        let v = spots[i].unwrap().0;
        if placed.iter().all(|p| (p.y - v.y).abs() > 16.0 || (p.x - v.x).abs() > 220.0) {
            placed.push(v);
            show[i] = true;
        }
    }

    let mut seen = vec![false; n];
    for (e, l, mut text, mut node, mut color) in q.iter_mut() {
        if l.0 >= n {
            commands.entity(e).despawn();
            continue;
        }
        seen[l.0] = true;
        if !show[l.0] {
            node.display = Display::None;
            continue;
        }
        let (v, d) = spots[l.0].unwrap();
        node.display = Display::Flex;
        node.left = Val::Px(v.x + 8.0);
        node.top = Val::Px(v.y - 8.0);
        text.0 = format!("{}  {}", model.bodies[l.0].name, fmt_dist(d));
        color.0 = if Some(l.0) == ship.target && ship.target_ship.is_none() {
            AMBER
        } else {
            Color::srgba(0.55, 1.0, 0.65, 0.75)
        };
    }
    for (i, s) in seen.iter().enumerate() {
        if !s {
            let e = commands
                .spawn((
                    Text::new(""),
                    text(13.0, GREEN),
                    Node {
                        position_type: PositionType::Absolute,
                        display: Display::None,
                        ..default()
                    },
                    Label(i),
                ))
                .id();
            commands.entity(*root).add_child(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A planet straight between the ship and its target (the star) is in
    /// the way; looking away from it, nothing is; nor the target itself.
    #[test]
    fn something_in_the_way() {
        let g = crate::galaxy::generate_galaxy(crate::galaxy::GALAXY_SEED);
        let model = SystemModel::new(&g, g.start);
        let mut ship = crate::player::new_ship(&g, &model, 0.0);
        ship.docked = false;
        let t = 0.0;
        let planet = (0..model.bodies.len()).find(|&i| model.bodies[i].kind == crate::world::BodyKind::Planet).unwrap();
        let (pp, _) = model.state(planet, t);
        let (sp, _) = model.state(0, t);
        let out = (pp - sp).normalize();
        // just behind the planet, as seen from the star
        ship.pos = pp + out * model.bodies[planet].radius * 3.0;
        ship.target = Some(0);
        ship.target_ship = None;
        assert_eq!(in_the_way(&model, &ship, sp, t), Some(planet));
        // the planet itself targeted: nothing in the way
        ship.target = Some(planet);
        assert_eq!(in_the_way(&model, &ship, pp, t), None);
        // a point out the other way: clear
        ship.target = None;
        assert_eq!(in_the_way(&model, &ship, ship.pos + out * 1e9, t), None);
    }
}
