//! The Flight window, laid out as an instrument panel that never changes
//! size: a header (the system, the clock), two read-outs (speed and
//! altitude, against the nearest world), bars for the engine's thrust and
//! the fuel, the time rate, and one status line (the autopilot, docking,
//! holding station, the engine), which says what it says in place.

use crate::player::{SimClock, Ship, TIME_STEPS};
use crate::world::{BodyKind, SystemModel};
use bevy::prelude::*;

const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgba(0.55, 1.0, 0.65, 0.55);
const AMBER: Color = Color::srgb(1.0, 0.8, 0.4);
const TRACK: Color = Color::srgba(0.55, 1.0, 0.65, 0.12);
const FRAME: Color = Color::srgba(0.55, 1.0, 0.65, 0.35);

/// a part of the panel to write in
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Gauge {
    System,
    Clock,
    Speed,
    SpeedRel,
    Alt,
    AltRel,
    ThrustFill,
    ThrustWord,
    FuelFill,
    FuelWord,
    Time,
    Status,
}

fn text(size: f32, c: Color) -> (TextFont, TextColor) {
    (TextFont::from_font_size(size), TextColor(c))
}

/// The panel, in the Flight window `b`.
pub fn spawn(b: &mut ChildSpawnerCommands) {
    // the header: the system, and the clock to the right
    b.spawn(Node { justify_content: JustifyContent::SpaceBetween, width: Val::Percent(100.0), ..default() }).with_children(|h| {
        h.spawn((Text::new(""), text(13.0, DIM), Gauge::System));
        h.spawn((Text::new(""), text(13.0, DIM), Gauge::Clock));
    });
    // the read-outs
    b.spawn(Node { column_gap: Val::Px(6.0), margin: UiRect::vertical(Val::Px(4.0)), width: Val::Percent(100.0), ..default() }).with_children(|row| {
        for (label, value, under) in [("SPEED", Gauge::Speed, Gauge::SpeedRel), ("ALTITUDE", Gauge::Alt, Gauge::AltRel)] {
            row.spawn((
                Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, flex_basis: Val::Px(0.0), padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
                BorderColor::all(FRAME),
                BackgroundColor(Color::srgba(0.0, 0.06, 0.03, 0.6)),
            ))
            .with_children(|c| {
                c.spawn((Text::new(label), text(10.0, DIM)));
                c.spawn((Text::new(""), text(20.0, GREEN), Node { height: Val::Px(24.0), ..default() }, value));
                c.spawn((Text::new(""), text(11.0, DIM), Node { height: Val::Px(14.0), overflow: Overflow::clip(), ..default() }, under));
            });
        }
    });
    // the bars: thrust and fuel
    let bar = |b: &mut ChildSpawnerCommands, label: &str, fill: Gauge, word: Gauge| {
        b.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(6.0), height: Val::Px(16.0), ..default() }).with_children(|r| {
            r.spawn((Text::new(label), text(10.0, DIM), Node { width: Val::Px(46.0), ..default() }));
            r.spawn((Node { width: Val::Px(180.0), height: Val::Px(8.0), border: UiRect::all(Val::Px(1.0)), ..default() }, BorderColor::all(FRAME), BackgroundColor(TRACK))).with_children(|t| {
                t.spawn((Node { width: Val::Percent(0.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(GREEN), fill));
            });
            r.spawn((Text::new(""), text(11.0, GREEN), word));
        });
    };
    bar(b, "THRUST", Gauge::ThrustFill, Gauge::ThrustWord);
    bar(b, "FUEL", Gauge::FuelFill, Gauge::FuelWord);
    b.spawn((Text::new(""), text(12.0, GREEN), Node { height: Val::Px(16.0), margin: UiRect::top(Val::Px(3.0)), ..default() }, Gauge::Time));
    // the status line, one line high whatever it says
    b.spawn((
        Node { height: Val::Px(18.0), overflow: Overflow::clip(), padding: UiRect::horizontal(Val::Px(4.0)), border: UiRect::left(Val::Px(2.0)), margin: UiRect::top(Val::Px(2.0)), ..default() },
        BorderColor::all(AMBER),
    ))
    .with_children(|s| {
        s.spawn((Text::new(""), text(12.0, AMBER), Gauge::Status));
    });
}

fn fmt_speed(v: f64) -> String {
    if v.abs() < 10_000.0 { format!("{v:.0} m/s") } else { format!("{:.1} km/s", v / 1000.0) }
}

fn fmt_clock(s: f64) -> String {
    let s = s.max(0.0) as i64;
    format!("day {} {:02}:{:02}:{:02}", s / 86400 + 1, s / 3600 % 24, s / 60 % 60, s % 60)
}

/// Fill the panel in.
#[allow(clippy::type_complexity)]
pub fn update(
    model: Res<SystemModel>,
    galaxy: Res<crate::galaxy::Galaxy>,
    clock: Res<SimClock>,
    ship: Res<Ship>,
    mut texts: Query<(&Gauge, &mut Text, &mut TextColor)>,
    mut fills: Query<(&Gauge, &mut Node, &mut BackgroundColor), Without<Text>>,
) {
    let t = clock.t;
    let sys = &galaxy.systems[model.index];
    // the nearest world, what speed and height are against
    let (near, _) = model
        .bodies
        .iter()
        .enumerate()
        .filter(|(_, b)| b.kind != BodyKind::Station)
        .map(|(i, b)| (i, (model.state(i, t).0 - ship.pos).length() / b.radius))
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap())
        .unwrap_or((0, 0.0));
    let (np, nv) = model.state(near, t);
    let name = &model.bodies[near].name;
    let wanted = TIME_STEPS[clock.wanted];
    let time = if clock.paused {
        "TIME  x0  (paused)".to_string()
    } else if clock.accel < wanted {
        let why = if clock.missile_cap { "fighting: real time" } else if clock.autopilot_cap { "autopilot turning" } else { "too close" };
        format!("TIME  x{:.0}  (x{wanted:.0}: {why})", clock.accel)
    } else {
        format!("TIME  x{:.0}", clock.accel)
    };
    let status = if ship.docked {
        "DOCKED".to_string()
    } else if let Some(d) = ship.docking {
        format!("DOCKING at port {}: {}", d.port + 1, d.status())
    } else if let Some(ic) = &ship.intercept {
        format!("INTERCEPT: {}", ic.status)
    } else if let Some(ap) = ship.autopilot {
        format!("AUTOPILOT to {}: {}", model.bodies[ap.target].name, ap.status)
    } else if ship.hold.is_some() {
        if ship.hold_matched { "HOLDING STATION".to_string() } else { "MATCHING SPEED".to_string() }
    } else if ship.face {
        "FACING THE TARGET".to_string()
    } else if ship.face_away {
        "FACING AWAY FROM THE TARGET".to_string()
    } else if ship.reverse.is_some() {
        "TURNING ROUND".to_string()
    } else if ship.push != bevy::math::DVec3::ZERO {
        let p = ship.push;
        let mut w = Vec::new();
        if p.z < 0.0 {
            w.push("forward");
        } else if p.z > 0.0 {
            w.push("back");
        }
        if p.x < 0.0 {
            w.push("left");
        } else if p.x > 0.0 {
            w.push("right");
        }
        if p.y > 0.0 {
            w.push("up");
        } else if p.y < 0.0 {
            w.push("down");
        }
        format!("THRUSTERS: {}", w.join(", "))
    } else if ship.thrust > 0.0 {
        "MAIN ENGINE".to_string()
    } else if ship.thrust < 0.0 {
        "RETRO".to_string()
    } else {
        "coasting".to_string()
    };
    for (g, mut tx, mut colour) in texts.iter_mut() {
        let (s, c) = match g {
            Gauge::System => (format!("{}  ({})", sys.name.to_uppercase(), model.info.star_label()), None),
            Gauge::Clock => (fmt_clock(t), None),
            Gauge::Speed => (if ship.docked { "--".to_string() } else { fmt_speed((ship.vel - nv).length()) }, None),
            Gauge::SpeedRel => (format!("rel. {name}"), None),
            Gauge::Alt => (crate::hud::fmt_dist((np - ship.pos).length() - model.bodies[near].radius), None),
            Gauge::AltRel => (format!("over {name}"), None),
            Gauge::ThrustWord => (
                match ship.thrust {
                    x if x > 0.0 => "MAIN".to_string(),
                    x if x < 0.0 => "RETRO".to_string(),
                    _ if ship.push != bevy::math::DVec3::ZERO => "THRUSTERS".to_string(),
                    _ if !ship.engine_on && !ship.docked => "ENGINE OFF (0)".to_string(),
                    _ => "idle".to_string(),
                },
                Some(if ship.thrust != 0.0 || ship.push != bevy::math::DVec3::ZERO { GREEN } else if !ship.engine_on && !ship.docked { AMBER } else { DIM }),
            ),
            Gauge::FuelWord => (format!("{:.1} / {:.0} t", ship.fuel, ship.fuel_cap()), None),
            Gauge::Time => (time.clone(), Some(if clock.paused { AMBER } else { GREEN })),
            Gauge::Status => (status.clone(), None),
            _ => continue,
        };
        if tx.0 != s {
            tx.0 = s;
        }
        if let Some(c) = c {
            if colour.0 != c {
                colour.0 = c;
            }
        }
    }
    for (g, mut node, mut bg) in fills.iter_mut() {
        let (share, c) = match g {
            Gauge::ThrustFill => match ship.thrust {
                // (the thrusters alone: how hard they push)
                0.0 => (ship.rcs.length().min(1.0) as f32, GREEN),
                x => (x.abs() as f32, if x < 0.0 { AMBER } else { GREEN }),
            },
            Gauge::FuelFill => {
                let k = ship.fuel / ship.fuel_cap();
                (k, if k < 0.25 { AMBER } else { GREEN })
            }
            _ => continue,
        };
        let w = Val::Percent((share * 100.0).clamp(0.0, 100.0));
        if node.width != w {
            node.width = w;
        }
        if bg.0 != c {
            bg.0 = c;
        }
    }
}
