//! The navigation computer: an upgrade (no external slot). Switched on in
//! its window, it works out, every moment, which way to point the ship and
//! burn to meet the target (a body, a ship, a container, a drone) and stop
//! by it: from where the target is and how it moves relative to the ship,
//! it wants the ship closing on it no faster than the engine can brake
//! away in the distance left (with a margin), and points the burn at the
//! difference between that and how the ship is moving now. So it keeps up
//! with the ship's drift and the target's motion as they change.
//!
//! A cyan diamond on the HUD marks the way to point (an arrow at the edge
//! when it is off screen), with what to do (TURN, BURN) and how long it
//! will take; when the time comes to brake it turns amber (FLIP & BRAKE,
//! BRAKE), the message says so and time drops to x1. Met (within its
//! standoff, slow), it says ON TARGET.

use crate::modules::Kind;
use crate::player::{Message, ShipCamera, SimClock, Ship};
use crate::world::{BodyKind, SystemModel};
use bevy::math::DVec3;
use bevy::prelude::*;

/// the share of the engine's push it plans to brake with
const BRAKE_MARGIN: f64 = 0.8;
/// the nose within this of the way to burn: lined up, rad
const LINED_UP: f64 = 0.17;
/// the marker's size, px
const MARK: f32 = 22.0;
const CYAN: Color = Color::srgb(0.35, 0.9, 1.0);
const AMBER: Color = Color::srgb(1.0, 0.72, 0.25);
const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);

/// What the computer is doing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// no target, or nothing to do
    Idle,
    Turn,
    Burn,
    /// time to brake: the nose round, then burn
    Flip,
    Brake,
    /// at the target, slow
    OnTarget,
}

#[derive(Resource)]
pub struct Nav {
    pub on: bool,
    pub step: Step,
    /// the way to point the nose (system frame)
    pub aim: DVec3,
    /// how far to the target's standoff, m; how fast closing on it, m/s;
    /// about how long to get there and stop, s
    pub dist: f64,
    pub closing: f64,
    pub eta: f64,
    /// the target it last said it was on (so it says so once)
    told: Option<(Option<usize>, Option<u32>)>,
}

impl Default for Nav {
    fn default() -> Self {
        Nav { on: false, step: Step::Idle, aim: DVec3::NEG_Z, dist: 0.0, closing: 0.0, eta: 0.0, told: None }
    }
}

/// How close to the target is close enough, m: off a body's surface, or
/// near a ship or a station.
fn standoff(model: &SystemModel, ship: &Ship) -> f64 {
    match (ship.target_ship, ship.target) {
        (Some(_), _) => 300.0,
        (None, Some(i)) => match model.bodies[i].kind {
            BodyKind::Station => 2_000.0,
            _ => model.bodies[i].radius * 1.3,
        },
        _ => 1_000.0,
    }
}

/// A plan to meet a target `r` away, the ship moving `u` relative to it,
/// braking at `a`, to stop `standoff` short of it.
struct Plan {
    /// the way to burn
    aim: DVec3,
    /// how much speed to change, m/s
    dv: f64,
    /// the distance left, m, and how fast closing on it, m/s
    dist: f64,
    closing: f64,
    /// about how long to get there and stop, s
    eta: f64,
    /// time to brake
    braking: bool,
}

fn plan(r: DVec3, u: DVec3, a: f64, standoff: f64) -> Plan {
    let dir = r.normalize_or(DVec3::NEG_Z);
    let dist = (r.length() - standoff).max(0.0);
    let closing = u.dot(dir);
    // the speed it can still brake from in the distance left, toward it;
    // the burn: from how it moves to that
    let want = dir * (2.0 * a * dist).sqrt();
    let dv = want - u;
    // about how long: speed up from the closing speed to the top, brake
    // from it (the same push both ways)
    let c = closing.max(0.0);
    let top = ((c * c + 2.0 * a * dist) * 0.5).sqrt();
    Plan {
        aim: dv.normalize_or(dir),
        dv: dv.length(),
        dist,
        closing,
        eta: ((top - c) + top) / a.max(1e-6),
        braking: closing > 1.0 && closing * closing >= 2.0 * a * dist * 0.97,
    }
}

/// Work out the way to burn, and drop time to x1 when it is time to brake.
#[allow(clippy::too_many_arguments)]
pub fn guide(model: Res<SystemModel>, fleet: Res<crate::npc::Fleet>, ship: Res<Ship>, mut nav: ResMut<Nav>, mut clock: ResMut<SimClock>, mut msg: ResMut<Message>) {
    if !ship.fit.has(Kind::NavComputer) {
        nav.on = false;
    }
    let was = nav.step;
    let Some((tp, tv)) = crate::player::target_state(&model, &fleet, &ship, clock.t).filter(|_| nav.on && !ship.docked) else {
        nav.step = Step::Idle;
        return;
    };
    let a = ship.perf().main * BRAKE_MARGIN;
    let u = ship.vel - tv;
    let p = plan(tp - ship.pos, u, a, standoff(&model, &ship));
    nav.aim = p.aim;
    nav.dist = p.dist;
    nav.closing = p.closing;
    nav.eta = p.eta;
    let fwd = ship.rot * DVec3::NEG_Z;
    let lined_up = fwd.angle_between(nav.aim) < LINED_UP;
    let braking = p.braking;
    nav.step = if p.dist <= 0.0 && u.length() < 25.0 {
        Step::OnTarget
    } else if p.dv < 1.0 {
        Step::Idle
    } else if braking {
        if lined_up { Step::Brake } else { Step::Flip }
    } else if lined_up {
        Step::Burn
    } else {
        Step::Turn
    };
    // the moment to brake: say so, and back to x1 to do it
    let brake_now = matches!(nav.step, Step::Flip | Step::Brake) && !matches!(was, Step::Flip | Step::Brake);
    if brake_now {
        clock.wanted = 0;
        clock.paused = false;
        msg.show("Navigation: time to brake: flip and burn (time x1).");
    }
    let target = Some((ship.target, ship.target_ship));
    if nav.step == Step::OnTarget && was != Step::OnTarget && nav.told != target {
        nav.told = target;
        clock.wanted = 0;
        msg.show("Navigation: on target.");
    }
}

/// the computer's window: what it is doing, and its on / off button
#[derive(Component)]
pub struct NavText;
#[derive(Component)]
pub struct NavToggle;
/// the HUD's marker, its words, and the arrow at the edge
#[derive(Component)]
pub struct NavMark;
#[derive(Component)]
pub struct NavLabel;
#[derive(Component)]
pub struct NavArrow;

/// the navigation computer's section of the Navigation window (shown with
/// one fitted)
#[derive(Component)]
pub struct NavSection;

pub fn window_body(b: &mut ChildSpawnerCommands) {
    let text = |size: f32, c: Color| (TextFont::from_font_size(size), TextColor(c));
    b.spawn((
        Node { flex_direction: FlexDirection::Column, margin: UiRect::top(Val::Px(6.0)), padding: UiRect::top(Val::Px(4.0)), border: UiRect::top(Val::Px(1.0)), ..default() },
        BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.3)),
        NavSection,
    ))
    .with_children(|b| {
    b.spawn((Text::new("NAV COMPUTER"), text(11.0, Color::srgba(0.55, 1.0, 0.65, 0.55))));
    b.spawn((Text::new(""), text(14.0, GREEN), NavText));
    b.spawn(Node { column_gap: Val::Px(6.0), margin: UiRect::top(Val::Px(4.0)), ..default() }).with_children(|r| {
        r.spawn((
            Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
            BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.6)),
            BackgroundColor(Color::srgba(0.05, 0.16, 0.1, 1.0)),
            NavToggle,
        ))
        .with_children(|b| {
            b.spawn((Text::new("Enable"), text(13.0, GREEN), bevy::picking::Pickable::IGNORE));
        })
        .observe(|ev: On<bevy::picking::events::PointerClick>, mut nav: ResMut<Nav>, mut msg: ResMut<Message>| {
            if ev.button == bevy::picking::pointer::PointerButton::Primary {
                nav.on = !nav.on;
                msg.show(if nav.on { "Navigation computer on: the cyan marker shows the way to burn." } else { "Navigation computer off." });
            }
        });
    });
    });
}

/// The marker and the arrow, for the HUD.
pub fn spawn_marker(commands: &mut Commands, triangle: Handle<Image>) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(MARK),
                height: Val::Px(MARK),
                border: UiRect::all(Val::Px(2.0)),
                display: Display::None,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BorderColor::all(CYAN),
            UiTransform { rotation: Rot2::degrees(45.0), ..default() },
            bevy::picking::Pickable::IGNORE,
            NavMark,
        ))
        .with_children(|m| {
            m.spawn((Node { width: Val::Px(4.0), height: Val::Px(4.0), ..default() }, BackgroundColor(CYAN), bevy::picking::Pickable::IGNORE));
        });
    commands.spawn((
        Text::new(""),
        TextFont::from_font_size(13.0),
        TextColor(CYAN),
        Node { position_type: PositionType::Absolute, display: Display::None, ..default() },
        bevy::picking::Pickable::IGNORE,
        NavLabel,
    ));
    commands.spawn((
        ImageNode { image: triangle, color: CYAN, ..default() },
        Node { position_type: PositionType::Absolute, width: Val::Px(MARK), height: Val::Px(MARK), display: Display::None, ..default() },
        UiTransform::default(),
        bevy::picking::Pickable::IGNORE,
        NavArrow,
    ));
}

fn fmt_time(s: f64) -> String {
    let s = s.max(0.0).round() as i64;
    match s {
        s if s < 60 => format!("{s} s"),
        s if s < 3600 => format!("{}:{:02}", s / 60, s % 60),
        s => format!("{}h {:02}m", s / 3600, (s % 3600) / 60),
    }
}

/// Draw the marker where the nose should point (cockpit view), and keep
/// the window up to date.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn show(
    ship: Res<Ship>,
    nav: Res<Nav>,
    view: Res<crate::camera::View>,
    camera: Single<(&Camera, &GlobalTransform), With<ShipCamera>>,
    mut mark: Single<(&mut Node, &mut BorderColor, &Children), (With<NavMark>, Without<NavLabel>, Without<NavArrow>)>,
    mut dots: Query<&mut BackgroundColor, Without<NavToggle>>,
    mut label: Single<(&mut Node, &mut Text, &mut TextColor), (With<NavLabel>, Without<NavMark>, Without<NavArrow>, Without<NavText>)>,
    mut arrow: Single<(&mut Node, &mut UiTransform, &mut ImageNode), (With<NavArrow>, Without<NavMark>, Without<NavLabel>)>,
    mut window_text: Single<&mut Text, (With<NavText>, Without<NavLabel>)>,
    toggle: Single<(&mut BackgroundColor, &Children), With<NavToggle>>,
    mut words: Query<&mut Text, (Without<NavText>, Without<NavLabel>)>,
    mut section: Single<&mut Node, (With<NavSection>, Without<NavMark>, Without<NavLabel>, Without<NavArrow>)>,
) {
    let fitted = ship.fit.has(Kind::NavComputer);
    let want = if fitted { Display::Flex } else { Display::None };
    if section.display != want {
        section.display = want;
    }
    let (ref mut m_node, ref mut m_border, m_children) = *mark;
    let (ref mut l_node, ref mut l_text, ref mut l_colour) = *label;
    let (ref mut a_node, ref mut a_tr, ref mut a_img) = *arrow;
    m_node.display = Display::None;
    l_node.display = Display::None;
    a_node.display = Display::None;
    // the window
    let (what, colour) = match nav.step {
        Step::Turn => ("TURN to the marker", CYAN),
        Step::Burn => ("BURN (W)", CYAN),
        Step::Flip => ("FLIP & BRAKE: turn to the amber marker", AMBER),
        Step::Brake => ("BRAKE: burn (W)", AMBER),
        Step::OnTarget => ("ON TARGET", GREEN),
        Step::Idle => ("", CYAN),
    };
    let s = if !nav.on {
        "off".to_string()
    } else if nav.step == Step::Idle && ship.target.is_none() && ship.target_ship.is_none() {
        "on: no target".to_string()
    } else if nav.step == Step::Idle {
        "on: standing by".to_string()
    } else {
        format!("{what}\n{} to go, closing {:.0} m/s\nthere and stopped in about {}", crate::hud::fmt_dist(nav.dist), nav.closing, fmt_time(nav.eta))
    };
    if window_text.0 != s {
        window_text.0 = s;
    }
    let (mut bg, children) = toggle.into_inner();
    let c = if nav.on { Color::srgba(0.12, 0.34, 0.2, 1.0) } else { Color::srgba(0.05, 0.16, 0.1, 1.0) };
    if bg.0 != c {
        bg.0 = c;
    }
    if let Some(mut t) = children.first().and_then(|&e| words.get_mut(e).ok()) {
        let want = if nav.on { "Disable" } else { "Enable" };
        if t.0 != want {
            t.0 = want.into();
        }
    }
    // the marker: cockpit view, flying, something to do
    // (in the outside view too: a direction, seen from the camera)
    let _ = &view;
    if !nav.on || ship.docked || matches!(nav.step, Step::Idle | Step::OnTarget) {
        return;
    }
    let (cam, cam_gt) = *camera;
    let Some(size) = cam.logical_viewport_size() else { return };
    let centre = size * 0.5;
    let inv = cam_gt.rotation().inverse();
    let dir = nav.aim.as_vec3();
    **m_border = BorderColor::all(colour);
    for c in m_children.iter() {
        if let Ok(mut d) = dots.get_mut(c) {
            d.0 = colour;
        }
    }
    l_colour.0 = colour;
    a_img.color = colour;
    let short = match nav.step {
        Step::Turn => "TURN",
        Step::Burn => "BURN",
        Step::Flip => "FLIP & BRAKE",
        _ => "BRAKE",
    };
    let label_text = format!("{short}  {}", fmt_time(nav.eta));
    let far = cam_gt.translation() + dir * 100_000.0;
    let on_screen = (inv * dir).z < 0.0 && cam.world_to_viewport(cam_gt, far).ok().filter(|p| p.x >= MARK && p.y >= MARK && p.x <= size.x - MARK && p.y <= size.y - MARK).is_some();
    let at = if on_screen {
        let p = cam.world_to_viewport(cam_gt, far).unwrap();
        m_node.display = Display::Flex;
        m_node.left = Val::Px(p.x - MARK * 0.5);
        m_node.top = Val::Px(p.y - MARK * 0.5);
        p
    } else {
        // an arrow at the edge, pointing the way to turn
        let local = inv * dir;
        let s = Vec2::new(local.x, -local.y);
        let s = if s.length() < 1e-4 { Vec2::Y } else { s.normalize() };
        let half = centre - Vec2::splat(MARK * 2.0);
        let k = (half.x / s.x.abs().max(1e-6)).min(half.y / s.y.abs().max(1e-6));
        let p = centre + s * k;
        a_node.display = Display::Flex;
        a_node.left = Val::Px(p.x - MARK * 0.5);
        a_node.top = Val::Px(p.y - MARK * 0.5);
        a_tr.rotation = Rot2::radians(s.x.atan2(-s.y));
        p
    };
    l_node.display = Display::Flex;
    l_node.left = Val::Px((at.x - 40.0).clamp(4.0, size.x - 160.0));
    l_node.top = Val::Px((at.y + MARK * 0.7).min(size.y - 40.0));
    if l_text.0 != label_text {
        l_text.0 = label_text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Far off and still: burn straight at it, no braking. Closing too
    /// fast for the distance: brake, the burn pointing back. Drifting
    /// across: the burn leans against the drift.
    #[test]
    fn plans_the_burn() {
        let a = 10.0;
        let p = plan(DVec3::new(0.0, 0.0, -100_000.0), DVec3::ZERO, a, 1_000.0);
        assert!(!p.braking);
        assert!(p.aim.dot(DVec3::NEG_Z) > 0.99);
        // 2 km/s closing, 100 km to go: stopping takes 200 km at 10 m/s2
        let p = plan(DVec3::new(0.0, 0.0, -100_000.0), DVec3::new(0.0, 0.0, -2_000.0), a, 1_000.0);
        assert!(p.braking);
        assert!(p.aim.dot(DVec3::Z) > 0.9, "burns back: {:?}", p.aim);
        // drifting sideways at 300 m/s: the burn has a share against it
        let p = plan(DVec3::new(0.0, 0.0, -100_000.0), DVec3::new(300.0, 0.0, 0.0), a, 1_000.0);
        assert!(!p.braking);
        assert!(p.aim.x < -0.1 && p.aim.z < -0.5, "{:?}", p.aim);
    }
}
