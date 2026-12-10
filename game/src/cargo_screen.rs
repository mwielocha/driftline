//! The cargo screen (G, or Cargo on the ship screen): what the hold
//! carries, a line a good, each to jettison by the tonne or all of it,
//! and Jettison all cargo at the foot (a second click to be sure, as the
//! Systems window's button). Up / Down pick a line; - jettisons a tonne
//! of it, Backspace all of it; shift+Backspace all the cargo. Not docked
//! (sell it, there).

use crate::jettison::Queue;
use crate::market::{GOODS, N_GOODS};
use crate::player::{Message, Ship};
use crate::station_ui::{button, left, text};
use bevy::picking::Pickable;
use bevy::picking::events::PointerClick;
use bevy::prelude::*;

const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgb(0.5, 0.65, 0.58);
const AMBER: Color = Color::srgb(1.0, 0.8, 0.4);
const ROW_BG: Color = Color::srgba(0.02, 0.06, 0.04, 0.9);
const ROW_PICKED: Color = Color::srgba(0.08, 0.2, 0.12, 0.95);
/// real seconds a Jettison all waits for its second click
const CONFIRM_SECS: f64 = 4.0;

#[derive(Resource, Default)]
pub struct CargoScreen {
    pub open: bool,
    /// the line picked: its place among the goods aboard
    pub at: usize,
    /// a Jettison all clicked once: until when (real time) a second click
    /// lets the cargo go
    pub confirm_until: f64,
}

impl CargoScreen {
    /// Jettison all cargo, clicked (or its key): the first time, asks to be
    /// sure; again in a moment, all of it goes.
    pub fn ask_all(&mut self, ship: &Ship, queue: &mut Queue, msg: &mut Message, now: f64) {
        if ship.cargo_used() == 0 {
            msg.show("The hold is empty: nothing to jettison.");
        } else if ship.docked {
            msg.show("Docked: undock to jettison cargo (or sell it here).");
        } else if now < self.confirm_until {
            queue.all(ship);
            self.confirm_until = 0.0;
        } else {
            self.confirm_until = now + CONFIRM_SECS;
        }
    }
}

#[derive(Component)]
pub struct CargoRoot;
/// line `k`: the `k`th good aboard
#[derive(Component)]
pub struct CargoRow(usize);
#[derive(Component)]
pub struct RowText(usize);
#[derive(Component)]
pub struct Heading;
#[derive(Component)]
pub struct Empty;
/// a Jettison all cargo button's label (the screen's, the Systems
/// window's): asks for the second click
#[derive(Component)]
pub struct AllLabel;
#[derive(Component)]
pub struct AllButton;

/// the goods aboard, in the goods' order
fn aboard(ship: &Ship) -> Vec<usize> {
    (0..N_GOODS).filter(|&g| ship.cargo[g] > 0).collect()
}

/// `n` t (all: u32::MAX) of the good on line `k`
fn jettison_line(ship: &Ship, queue: &mut Queue, msg: &mut Message, k: usize, n: u32) {
    let Some(&g) = aboard(ship).get(k) else { return };
    if ship.docked {
        msg.show("Docked: undock to jettison cargo (or sell it here).");
        return;
    }
    queue.some(g, n.min(ship.cargo[g]));
}

/// The Systems window's Jettison all cargo button.
pub fn hud_button(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            Node { padding: UiRect::axes(Val::Px(7.0), Val::Px(3.0)), border: UiRect::all(Val::Px(1.0)), justify_content: JustifyContent::Center, margin: UiRect::top(Val::Px(4.0)), ..default() },
            BorderColor::all(AMBER.with_alpha(0.6)),
            BackgroundColor(Color::srgba(0.18, 0.1, 0.0, 0.7)),
            AllButton,
        ))
        .with_children(|b| {
            b.spawn((Text::new("Jettison all cargo"), text(13.0, AMBER), Pickable::IGNORE, AllLabel));
        })
        .observe(all_clicked);
}

fn all_clicked(ev: On<PointerClick>, mut screen: ResMut<CargoScreen>, ship: Res<Ship>, mut queue: ResMut<Queue>, mut msg: ResMut<Message>, time: Res<Time<Real>>) {
    if left(&ev) {
        screen.ask_all(&ship, &mut queue, &mut msg, time.elapsed_secs_f64());
    }
}

pub fn spawn(mut commands: Commands) {
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), flex_direction: FlexDirection::Column, padding: UiRect::all(Val::Px(18.0)), row_gap: Val::Px(8.0), display: Display::None, ..default() },
            BackgroundColor(Color::srgb(0.0, 0.02, 0.03)),
            GlobalZIndex(30),
            CargoRoot,
        ))
        .with_children(|r| {
            r.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), ..default() }).with_children(|h| {
                h.spawn((Text::new(""), text(22.0, AMBER), Node { flex_grow: 1.0, ..default() }, Heading));
                button(h, "Ship screen (I)", ()).observe(|ev: On<PointerClick>, mut screen: ResMut<CargoScreen>, mut station: ResMut<crate::station_ui::StationScreen>| {
                    if left(&ev) {
                        screen.open = false;
                        station.ship_open = true;
                    }
                });
                button(h, "Close (G)", ()).observe(|ev: On<PointerClick>, mut screen: ResMut<CargoScreen>| {
                    if left(&ev) {
                        screen.open = false;
                    }
                });
            });
            r.spawn((
                Text::new("Jettisoned cargo drifts off: a freighter's containers come off its racks, a small ship's goes out in 1 t crates; a drone (Collect) can fetch it back, until you leave the system. Raiders after you break off if you let all of it go. Up / Down: pick a line   -: jettison a tonne of it   Backspace: all of it   shift+Backspace: all the cargo   G or Esc: close"),
                text(13.0, DIM),
            ));
            crate::scroll::scroll_box(r, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), ..default() }, (), |l| {
                l.spawn((Text::new(""), text(15.0, DIM), Node { margin: UiRect::top(Val::Px(20.0)), ..default() }, Empty));
                for k in 0..N_GOODS {
                    l.spawn((
                        Node { column_gap: Val::Px(12.0), padding: UiRect::axes(Val::Px(14.0), Val::Px(8.0)), border: UiRect::all(Val::Px(1.0)), align_items: AlignItems::Center, flex_shrink: 0.0, max_width: Val::Px(760.0), ..default() },
                        BorderColor::all(GREEN.with_alpha(0.4)),
                        BackgroundColor(ROW_BG),
                        CargoRow(k),
                    ))
                    .observe(move |ev: On<PointerClick>, mut screen: ResMut<CargoScreen>| {
                        if left(&ev) {
                            screen.at = k;
                        }
                    })
                    .with_children(|row| {
                        row.spawn((Text::new(""), text(15.0, GREEN), Node { flex_grow: 1.0, ..default() }, Pickable::IGNORE, RowText(k)));
                        button(row, "Jettison 1 t (-)", ()).observe(move |mut ev: On<PointerClick>, mut screen: ResMut<CargoScreen>, ship: Res<Ship>, mut queue: ResMut<Queue>, mut msg: ResMut<Message>| {
                            ev.propagate(false);
                            if left(&ev) {
                                screen.at = k;
                                jettison_line(&ship, &mut queue, &mut msg, k, 1);
                            }
                        });
                        button(row, "Jettison all of it (Backspace)", ()).observe(move |mut ev: On<PointerClick>, mut screen: ResMut<CargoScreen>, ship: Res<Ship>, mut queue: ResMut<Queue>, mut msg: ResMut<Message>| {
                            ev.propagate(false);
                            if left(&ev) {
                                screen.at = k;
                                jettison_line(&ship, &mut queue, &mut msg, k, u32::MAX);
                            }
                        });
                    });
                }
            });
            r.spawn(Node { column_gap: Val::Px(20.0), align_items: AlignItems::Center, ..default() }).with_children(|f| {
                f.spawn((
                    Node { padding: UiRect::axes(Val::Px(14.0), Val::Px(6.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
                    BorderColor::all(AMBER.with_alpha(0.7)),
                    BackgroundColor(Color::srgba(0.25, 0.14, 0.0, 0.8)),
                    AllButton,
                ))
                .with_children(|b| {
                    b.spawn((Text::new(""), text(15.0, AMBER), Pickable::IGNORE, AllLabel));
                })
                .observe(all_clicked);
                f.spawn((Text::new(""), text(14.0, AMBER), crate::hud::MessageEcho));
            });
        });
}

/// G opens and closes the screen (Esc closes it); its keys while open.
pub fn keys(keys: Res<ButtonInput<KeyCode>>, mut screen: ResMut<CargoScreen>, mut station: ResMut<crate::station_ui::StationScreen>, ship: Res<Ship>, mut queue: ResMut<Queue>, mut msg: ResMut<Message>, time: Res<Time<Real>>, map: Res<crate::map::MapState>) {
    if keys.just_pressed(KeyCode::KeyG) && !map.open {
        screen.open = !screen.open;
        if screen.open {
            station.ship_open = false;
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        screen.open = false;
    }
    if !screen.open {
        return;
    }
    let n = aboard(&ship).len();
    let by = keys.just_pressed(KeyCode::ArrowDown) as i32 - keys.just_pressed(KeyCode::ArrowUp) as i32;
    if by != 0 && n > 0 {
        screen.at = (screen.at as i32 + by).clamp(0, n as i32 - 1) as usize;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract) {
        jettison_line(&ship, &mut queue, &mut msg, screen.at, 1);
    }
    if keys.just_pressed(KeyCode::Backspace) {
        if shift {
            screen.ask_all(&ship, &mut queue, &mut msg, time.elapsed_secs_f64());
        } else {
            jettison_line(&ship, &mut queue, &mut msg, screen.at, u32::MAX);
        }
    }
}

/// The screen as the hold stands; the Jettison all labels (asking for the
/// second click while it waits for one).
#[allow(clippy::type_complexity)]
pub fn update(
    mut screen: ResMut<CargoScreen>,
    ship: Res<Ship>,
    missions: Res<crate::missions::Missions>,
    time: Res<Time<Real>>,
    mut commands: Commands,
    mut root: Single<&mut Node, (With<CargoRoot>, Without<CargoRow>)>,
    mut rows: Query<(Entity, &CargoRow, &mut Node, &mut BorderColor, &mut BackgroundColor), Without<CargoRoot>>,
    mut texts: Query<(&mut Text, Option<&RowText>, Has<Heading>, Has<Empty>, Has<AllLabel>), Or<(With<RowText>, With<Heading>, With<Empty>, With<AllLabel>)>>,
    mut last_at: Local<usize>,
) {
    let now = time.elapsed_secs_f64();
    let asking = now < screen.confirm_until;
    let used = ship.cargo_used();
    let all_label = if asking { format!("Click again: jettison {used} t") } else if screen.open { "Jettison all cargo (shift+Backspace)".to_string() } else { "Jettison all cargo".to_string() };
    let want = if screen.open { Display::Flex } else { Display::None };
    if root.display != want {
        root.display = want;
    }
    let goods = aboard(&ship);
    if screen.at >= goods.len() {
        screen.at = goods.len().saturating_sub(1);
    }
    let moved = *last_at != screen.at;
    *last_at = screen.at;
    if screen.open {
        for (e, row, mut node, mut border, mut bg) in rows.iter_mut() {
            let want = if row.0 < goods.len() { Display::Flex } else { Display::None };
            if node.display != want {
                node.display = want;
            }
            let picked = row.0 == screen.at;
            let b = BorderColor::all(if picked { AMBER } else { GREEN.with_alpha(0.4) });
            if *border != b {
                *border = b;
            }
            let c = if picked { ROW_PICKED } else { ROW_BG };
            if bg.0 != c {
                bg.0 = c;
            }
            if picked && moved {
                commands.entity(e).insert(crate::scroll::ScrollTo);
            }
        }
    }
    for (mut t, row, heading, empty, all) in texts.iter_mut() {
        let s = if all {
            all_label.clone()
        } else if !screen.open {
            continue;
        } else if heading {
            format!("CARGO   {used} / {} t", ship.capacity())
        } else if empty {
            if goods.is_empty() {
                "The hold is empty.".into()
            } else if ship.docked {
                "Docked: jettisoning is for out in space (sell it here instead).".into()
            } else {
                String::new()
            }
        } else if let Some(&RowText(k)) = row {
            match goods.get(k) {
                Some(&g) => {
                    let held = missions.reserved(g);
                    let note = if held > 0 { format!("   ({held} t of it for a mission)") } else { String::new() };
                    format!("{:<14} {:>4} t{note}", GOODS[g], ship.cargo[g])
                }
                None => String::new(),
            }
        } else {
            continue;
        };
        if t.0 != s {
            t.0 = s;
        }
    }
}
