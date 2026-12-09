//! The ship screen (I, anywhere): your ship in 3D in the middle, as it is
//! fitted and loaded (drag to turn it, scroll to zoom), its figures down
//! the left (masses, hold, fuel, how it flies, what it is worth) and its
//! modules down the right, fitted or not.
//!
//! Its 3D view is one of the station screen's views (station_ui.rs), which
//! also scales both screens to the window.

use crate::market;
use crate::modules::{Kind, MODULES};
use crate::player::Ship;
use crate::ships::CLASSES;
use crate::station_ui::{OWN_VIEW, OwnImage, Preview, StationScreen, button, heading, left, spawn_view_node, text};
use bevy::picking::events::PointerClick;
use bevy::prelude::*;

const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgb(0.5, 0.65, 0.58);
const AMBER: Color = Color::srgb(1.0, 0.8, 0.4);

#[derive(Component)]
pub struct ShipScreenRoot;
#[derive(Component)]
pub struct Title;
#[derive(Component)]
pub struct Figures;
#[derive(Component)]
pub struct Under;
/// the Refuel from hold button: shown whenever there is fuel in the hold
#[derive(Component)]
pub struct RefuelButton;
/// a module's line: module, column (0 name, 1 state)
#[derive(Component)]
pub struct ModuleCell(usize, usize);

pub fn setup(mut commands: Commands, image: Res<OwnImage>) {
    let image = image.0.clone();
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(16.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(10.0),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgb(0.0, 0.02, 0.03)),
            GlobalZIndex(4),
            ShipScreenRoot,
        ))
        .with_children(|r| {
            r.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(12.0), ..default() }).with_children(|h| {
                h.spawn((Text::new(""), text(22.0, AMBER), Node { flex_grow: 1.0, ..default() }, Title));
                button(h, "Missions (Y)", ()).observe(|ev: On<PointerClick>, mut screen: ResMut<StationScreen>, mut missions: ResMut<crate::missions::MissionScreen>| {
                    if left(&ev) {
                        screen.ship_open = false;
                        missions.open = true;
                    }
                });
                button(h, "Close (I)", ()).observe(|ev: On<PointerClick>, mut screen: ResMut<StationScreen>| {
                    if left(&ev) {
                        screen.ship_open = false;
                    }
                });
            });
            r.spawn(Node { column_gap: Val::Px(14.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), ..default() }).with_children(|row| {
                // the figures
                crate::scroll::scroll_box(row, Node { width: Val::Px(300.0), flex_shrink: 0.0, padding: UiRect::all(Val::Px(12.0)), ..default() }, BackgroundColor(crate::station_ui::PANEL), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), ..default() }, (), |p| {
                        p.spawn(heading("THE SHIP"));
                        p.spawn((Text::new(""), text(14.0, GREEN), Figures));
                        button(p, "Refuel from hold", RefuelButton).observe(|ev: On<PointerClick>, mut ship: ResMut<Ship>, mut msg: ResMut<crate::player::Message>| {
                            if left(&ev) {
                                let said = ship.refuel_from_hold();
                                msg.show(said);
                            }
                        });
                });
                // the ship, and a line under it
                row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), flex_shrink: 0.0, ..default() }).with_children(|c| {
                    spawn_view_node(c, Preview::Own, image, OWN_VIEW);
                    c.spawn((Text::new(""), text(13.0, DIM), Under));
                });
                // the modules
                crate::scroll::scroll_box(row, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), padding: UiRect::all(Val::Px(12.0)), ..default() }, BackgroundColor(crate::station_ui::PANEL), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() }, (), |p| {
                        p.spawn(heading("MODULES"));
                        let mut seen = Vec::new();
                        for (i, m) in MODULES.iter().enumerate() {
                            // one line per kind (the first of it in the
                            // list): what is fitted of it
                            if seen.contains(&m.kind) {
                                continue;
                            }
                            seen.push(m.kind);
                            p.spawn(Node { flex_direction: FlexDirection::Column, margin: UiRect::top(Val::Px(6.0)), ..default() }).with_children(|l| {
                                l.spawn((Text::new(""), text(15.0, GREEN), ModuleCell(i, 0)));
                                l.spawn((Text::new(""), text(13.0, DIM), ModuleCell(i, 1)));
                            });
                        }
                        p.spawn((
                            Text::new("Modules are fitted at a station:\nshipyard, Upgrades tab."),
                            text(13.0, DIM),
                            Node { margin: UiRect::top(Val::Px(12.0)), ..default() },
                        ));
                });
            });
            r.spawn(Node { column_gap: Val::Px(20.0), ..default() }).with_children(|f| {
                f.spawn((Text::new("left drag on the ship: turn it   scroll: zoom   I or Esc: close"), text(13.0, DIM)));
                f.spawn((Text::new(""), text(14.0, AMBER), crate::hud::MessageEcho));
            });
        });
}

/// What a module of `kind` does for this ship, fitted or not.
fn module_lines(ship: &Ship, kind: Kind) -> (String, String, bool) {
    let mk = ship.fit.mk(kind);
    // (several missile bays, of their sizes: told in the line under)
    let name = if kind == Kind::MissileBay && mk > 0 { "Missile bays".to_string() } else { ship.fit.current(kind).map_or_else(|| kind.label().to_string(), |m| m.name.to_string()) };
    let what = match kind {
        Kind::Engines => format!("main engine and retros x{:.2}, fuel x{:.2}", crate::modules::engine_k(mk), crate::modules::engine_fuel_k(mk)),
        Kind::Thrusters => {
            let (t, p) = crate::modules::thruster_k(mk);
            format!("turning x{t:.1}, side push x{p:.1}")
        }
        Kind::Targeting => "draws the target in the Target window".to_string(),
        Kind::Autopilot => "flies to the target (P)".to_string(),
        Kind::JumpDrive => format!("jumps to other systems (J), {:.0} ly", ship.jump_range()),
        Kind::Drone => {
            let marks: Vec<String> = ship.fit.drone_marks().iter().map(|&m| crate::modules::mark_label(Kind::Drone, m)).collect();
            if marks.is_empty() { "mines asteroids (G)".to_string() } else { format!("{} fitted ({}): mine asteroids (G)", marks.len(), marks.join(", ")) }
        }
        Kind::MissileBay => {
            let racks: Vec<String> = ship.fit.marks(Kind::MissileBay).iter().map(|&m| format!("{} of {}", crate::modules::mark_label(Kind::MissileBay, m), crate::modules::bay_tubes(m))).collect();
            if racks.is_empty() { "fires missiles (Enter), once armed".to_string() } else { format!("{} fitted ({}): {} / {} missiles aboard", racks.len(), racks.join(", "), crate::weapons::total(ship), crate::weapons::capacity(ship)) }
        }
        Kind::Pds => "shoots down missiles, and the locked ship near".to_string(),
        Kind::Railgun => "a slug straight ahead (Space, when on)".to_string(),
        Kind::FuelPump => "pumps fuel from the hold into the tank".to_string(),
        Kind::Scanner => format!("scans ships (the Target window): within {}, in {:.0} s", crate::hud::fmt_dist(crate::modules::scan_range(mk.max(1))), crate::modules::scan_secs(mk.max(1))),
        Kind::Jammer => format!("a scan of the ship fails {:.0}% of the time", crate::modules::jam_chance(mk.max(1)) * 100.0),
        Kind::FuelTank => format!("{:.0} t more fuel in its tanks", ship.fit.extra_fuel()),
    };
    if mk > 0 {
        (name, what, true)
    } else {
        (format!("{}: not fitted", capitalise(kind.label())), format!("would give: {what}"), false)
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}

pub fn update(
    screen: Res<StationScreen>,
    map: Res<crate::map::MapState>,
    ship: Res<Ship>,
    mut root: Single<&mut Node, (With<ShipScreenRoot>, Without<RefuelButton>)>,
    mut refuel: Single<&mut Node, (With<RefuelButton>, Without<ShipScreenRoot>)>,
    mut texts: Query<(&mut Text, &mut TextColor, Option<&Title>, Option<&Figures>, Option<&Under>, Option<&ModuleCell>)>,
) {
    let shown = screen.ship_shown(&map);
    let want = if shown { Display::Flex } else { Display::None };
    if root.display != want {
        root.display = want;
    }
    if !shown {
        return;
    }
    // (whenever there is fuel in the hold: a full tank says so)
    let can = ship.cargo[crate::market::FUEL] > 0 && ship.fit.has(Kind::FuelPump);
    let want = if can { Display::Flex } else { Display::None };
    if refuel.display != want {
        refuel.display = want;
    }
    let c = &CLASSES[ship.class];
    let load = ship.cargo_used();
    // (its mass as fitted: empty with a full tank, now, and full)
    let rigged = c.dry_t + ship.fit.mass();
    let perf = |m: f64| ship.fit.apply(c.perf_at(m));
    let (m_empty, m_now, m_full) = (rigged + ship.fuel_cap() as f64, ship.mass(), rigged + c.capacity as f64 + ship.fuel_cap() as f64);
    let (now, empty, full) = (perf(m_now), perf(m_empty), perf(m_full));
    let g = |a: f64| a / 9.81;
    let mut cargo = String::new();
    for (i, &n) in ship.cargo.iter().enumerate() {
        if n > 0 {
            cargo += &format!("\n  {:<10}{n} t", market::GOODS[i]);
        }
    }
    if cargo.is_empty() {
        cargo = "\n  empty".to_string();
    }
    let reach = ship.fuel_reach().min(ship.jump_range());
    let figures = format!(
        "{}, {}\nlength {:.0} m\nhull {:.0}%, strength {:.0}\n\nMASS now {:.0} t\nhull {:.0} t, fitted {:.1} t\nfull (fuel, cargo) {:.0} t\n\nHOLD {} / {} t{}\n\nFUEL {:.1} / {:.0} t\n{}\n\nMAIN ENGINE\nnow {:.2} g\nempty {:.2} g, full {:.2} g\nretros {:.2} g\n\nTURNING\nnow {:.0} deg/s\nempty {:.0}, full {:.0} deg/s\nside push {:.2} m/s2\n\ncredits {} cr\nthe yard gives {} cr for her",
        c.name,
        c.kind,
        c.length,
        ship.hull * 100.0,
        c.hull_strength(),
        m_now,
        c.dry_t,
        ship.fit.mass(),
        m_full,
        load,
        c.capacity,
        cargo,
        ship.fuel,
        ship.fuel_cap(),
        if ship.fit.has(Kind::JumpDrive) { format!("jumps up to {reach:.1} ly on it") } else { "no jump drive".to_string() },
        g(now.main),
        g(empty.main),
        g(full.main),
        g(now.retro),
        now.turn_rate.to_degrees(),
        empty.turn_rate.to_degrees(),
        full.turn_rate.to_degrees(),
        now.rcs,
        ship.credits,
        c.trade_in(),
    );
    let title = format!("YOUR SHIP  -  {} ({})", c.name, c.kind);
    let under = format!(
        "as she is: {} container{} aboard, engines {} and thrusters {}{}",
        c.containers_loaded(load),
        if c.containers_loaded(load) == 1 { "" } else { "s" },
        crate::modules::mark_label(Kind::Engines, ship.fit.mk(Kind::Engines)),
        crate::modules::mark_label(Kind::Thrusters, ship.fit.mk(Kind::Thrusters)),
        if ship.fit.has(Kind::Drone) { ", the drone on her cabin" } else { "" },
    );
    for (mut t, mut col, title_m, fig_m, under_m, cell) in texts.iter_mut() {
        let (s, colour) = if title_m.is_some() {
            (title.clone(), None)
        } else if fig_m.is_some() {
            (figures.clone(), None)
        } else if under_m.is_some() {
            (under.clone(), None)
        } else if let Some(&ModuleCell(i, column)) = cell {
            let (name, what, on) = module_lines(&ship, MODULES[i].kind);
            if column == 0 {
                (name, Some(if on { GREEN } else { DIM }))
            } else {
                (what, None)
            }
        } else {
            continue;
        };
        if t.0 != s {
            t.0 = s;
        }
        if let Some(c) = colour {
            if col.0 != c {
                col.0 = c;
            }
        }
    }
}
