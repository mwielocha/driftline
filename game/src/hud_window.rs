//! HUD windows in the manner of an old desktop: each a box with a title
//! bar (its name, and an x to close it) over its contents; a taskbar along
//! the bottom lists them all, lit when open, and a click opens or closes
//! one.
//!
//! The buttons in the windows press the game's keys for it (`KeyButton`):
//! a click taps a key, or holds it while the mouse button is down (thrust,
//! turning), so every action works by mouse exactly as it does from the
//! keyboard.

use bevy::input::InputSystems;
use bevy::picking::Pickable;
use bevy::picking::events::{PointerClick, PointerOut, PointerOver, PointerPress, PointerRelease};
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use std::collections::HashSet;

pub const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgb(0.5, 0.65, 0.58);
const FRAME: Color = Color::srgba(0.55, 1.0, 0.65, 0.55);
const BODY: Color = Color::srgba(0.0, 0.05, 0.03, 0.9);
const TITLE: Color = Color::srgba(0.08, 0.3, 0.17, 0.95);
const BUTTON: Color = Color::srgba(0.04, 0.14, 0.08, 0.95);
const BUTTON_HOVER: Color = Color::srgba(0.1, 0.3, 0.18, 1.0);
const BUTTON_DOWN: Color = Color::srgba(0.2, 0.45, 0.28, 1.0);
const TASK_OPEN: Color = Color::srgba(0.16, 0.45, 0.27, 1.0);
pub const TASKBAR_H: f32 = 30.0;

/// The HUD's windows.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Win {
    Flight,
    Ship,
    Navigation,
    Autopilot,
    Target,
    Mining,
    Weapons,
    Messages,
    Help,
    Thrusters,
}

impl Win {
    pub const ALL: [Win; 10] = [Win::Flight, Win::Thrusters, Win::Ship, Win::Navigation, Win::Autopilot, Win::Target, Win::Mining, Win::Weapons, Win::Messages, Win::Help];

    pub fn title(self) -> &'static str {
        match self {
            Win::Flight => "Flight",
            Win::Ship => "Systems",
            Win::Navigation => "Navigation",
            Win::Autopilot => "Autopilot",
            Win::Target => "Target",
            Win::Mining => "Drone control",
            Win::Weapons => "Weapon control",
            Win::Messages => "Messages",
            Win::Help => "Help",
            Win::Thrusters => "Maneuvering Thrusters",
        }
    }
}

/// A window, open or closed; one that is not available (the Mining
/// window without a drone) is hidden, taskbar button and all.
#[derive(Component)]
pub struct HudWindow {
    pub id: Win,
    pub open: bool,
    pub available: bool,
    /// rolled up to its title bar
    pub collapsed: bool,
}

/// a window's body, hidden while the window is rolled up
#[derive(Component)]
pub struct WinBody(Win);

/// the label of a window's roll-up box: - when open, + when rolled up
#[derive(Component)]
pub struct CollapseLabel(Win);

/// A button that does nothing for now: drawn dimmed, clicks ignored.
#[derive(Component)]
pub struct Disabled;

const DISABLED_TEXT: Color = Color::srgba(0.55, 1.0, 0.65, 0.3);

/// the taskbar along the bottom
#[derive(Component)]
pub struct Taskbar;
#[derive(Component)]
pub struct TaskButton(Win);

/// A button that presses keys: all of them together (a modifier and a
/// key), for a frame, or for as long as it is held down.
#[derive(Component, Clone)]
pub struct KeyButton {
    pub keys: Vec<KeyCode>,
    pub hold: bool,
}

/// a button's own colour, to go back to after hovering
#[derive(Component)]
pub struct ButtonColour(pub Color);

/// Keys the HUD buttons are pressing.
#[derive(Resource, Default)]
pub struct VirtualKeys {
    held: HashSet<KeyCode>,
    taps: Vec<KeyCode>,
    /// what was pressed last frame, to let go of
    down: HashSet<KeyCode>,
}

/// The pointer is over a HUD window or the taskbar: the game leaves the
/// mouse alone then (no target picking, no camera drag or zoom).
#[derive(Resource, Default)]
pub struct PointerOverUi(pub bool);

pub struct HudWindowPlugin;

impl Plugin for HudWindowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<VirtualKeys>()
            .init_resource::<PointerOverUi>()
            .add_systems(PreUpdate, press_keys.after(InputSystems))
            .add_systems(Update, (pointer_over, show_windows));
    }
}

pub fn text(size: f32, color: Color) -> (TextFont, TextColor) {
    (TextFont::from_font_size(size), TextColor(color))
}

fn left(button: PointerButton) -> bool {
    button == PointerButton::Primary
}

/// Spawn window `id` under `parent`, laid out by `node` (its size, or its
/// place when it stands alone), with `body` filling it.
pub fn window(parent: &mut ChildSpawnerCommands, id: Win, open: bool, node: Node, body: impl FnOnce(&mut ChildSpawnerCommands)) -> Entity {
    let mut w = parent.spawn((
        Node {
            flex_direction: FlexDirection::Column,
            border: UiRect::all(Val::Px(1.0)),
            display: if open { Display::Flex } else { Display::None },
            ..node
        },
        BorderColor::all(FRAME),
        BackgroundColor(BODY),
        HudWindow { id, open, available: true, collapsed: false },
    ));
    w.with_children(|w| {
        // the title bar: the name, and the close box
        w.spawn((
            Node {
                padding: UiRect::new(Val::Px(8.0), Val::Px(3.0), Val::Px(2.0), Val::Px(2.0)),
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(TITLE),
        ))
        .with_children(|t| {
            t.spawn((Text::new(id.title()), text(13.0, GREEN), Node { flex_grow: 1.0, margin: UiRect::right(Val::Px(8.0)), ..default() }, Pickable::IGNORE));
            // the roll-up box: the window down to its title bar, and back
            t.spawn((
                Node {
                    width: Val::Px(18.0),
                    height: Val::Px(16.0),
                    border: UiRect::all(Val::Px(1.0)),
                    margin: UiRect::right(Val::Px(3.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BorderColor::all(FRAME),
                BackgroundColor(BUTTON),
                ButtonColour(BUTTON),
            ))
            .with_children(|x| {
                x.spawn((Text::new("-"), text(12.0, GREEN), CollapseLabel(id), Pickable::IGNORE));
            })
            .observe(hover_in)
            .observe(hover_out)
            .observe(move |ev: On<PointerClick>, mut q: Query<&mut HudWindow>| {
                if left(ev.button) {
                    for mut w in q.iter_mut() {
                        if w.id == id {
                            w.collapsed = !w.collapsed;
                        }
                    }
                }
            });
            t.spawn((
                Node {
                    width: Val::Px(18.0),
                    height: Val::Px(16.0),
                    border: UiRect::all(Val::Px(1.0)),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BorderColor::all(FRAME),
                BackgroundColor(BUTTON),
                ButtonColour(BUTTON),
            ))
            .with_children(|x| {
                x.spawn((Text::new("x"), text(12.0, GREEN), Pickable::IGNORE));
            })
            .observe(hover_in)
            .observe(hover_out)
            .observe(move |ev: On<PointerClick>, mut q: Query<&mut HudWindow>| {
                if left(ev.button) {
                    for mut w in q.iter_mut() {
                        if w.id == id {
                            w.open = false;
                        }
                    }
                }
            });
        });
        w.spawn((Node { flex_direction: FlexDirection::Column, padding: UiRect::all(Val::Px(8.0)), row_gap: Val::Px(6.0), ..default() }, WinBody(id)))
            .with_children(body);
    });
    w.id()
}

/// A window's look without its workings (no roll-up or close box, not
/// one of the taskbar's): for a copy of a window shown elsewhere, as the
/// messages over the map.
pub fn panel(parent: &mut ChildSpawnerCommands, title: &str, node: Node, extra: impl Bundle, body: impl FnOnce(&mut ChildSpawnerCommands)) {
    parent
        .spawn((Node { flex_direction: FlexDirection::Column, border: UiRect::all(Val::Px(1.0)), ..node }, BorderColor::all(FRAME), BackgroundColor(BODY), extra))
        .with_children(|w| {
            w.spawn((Node { padding: UiRect::new(Val::Px(8.0), Val::Px(3.0), Val::Px(3.0), Val::Px(3.0)), ..default() }, BackgroundColor(TITLE)))
                .with_children(|t| {
                    t.spawn((Text::new(title), text(13.0, GREEN), Pickable::IGNORE));
                });
            w.spawn(Node { flex_direction: FlexDirection::Column, padding: UiRect::all(Val::Px(8.0)), row_gap: Val::Px(6.0), ..default() })
                .with_children(body);
        });
}

/// A row of buttons, justified: they share out the window's width.
pub fn button_row(parent: &mut ChildSpawnerCommands, f: impl FnOnce(&mut ChildSpawnerCommands)) {
    parent.spawn(Node { flex_wrap: FlexWrap::Wrap, column_gap: Val::Px(4.0), row_gap: Val::Px(4.0), ..default() }).with_children(f);
}

/// A small button, labelled `label`.
pub fn button<'a>(parent: &'a mut ChildSpawnerCommands, label: &str, extra: impl Bundle) -> EntityCommands<'a> {
    spawn_button(parent, label, extra, false)
}

/// A button; `fill`: it grows with the others in its row so the row
/// spans the window.
fn spawn_button<'a>(parent: &'a mut ChildSpawnerCommands, label: &str, extra: impl Bundle, fill: bool) -> EntityCommands<'a> {
    let mut e = parent.spawn((
        Node {
            flex_grow: if fill { 1.0 } else { 0.0 },
            padding: UiRect::axes(Val::Px(7.0), Val::Px(3.0)),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            ..default()
        },
        BorderColor::all(FRAME),
        BackgroundColor(BUTTON),
        ButtonColour(BUTTON),
        extra,
    ));
    e.with_children(|b| {
        b.spawn((Text::new(label), text(13.0, GREEN), Pickable::IGNORE));
    })
    .observe(hover_in)
    .observe(hover_out);
    e
}

/// A button that taps `keys` when clicked.
pub fn key_button(parent: &mut ChildSpawnerCommands, label: &str, keys: &[KeyCode]) {
    key_button_with(parent, label, keys, false, ());
}

/// A key button with `extra` components (a marker to find it by).
pub fn key_button_with(parent: &mut ChildSpawnerCommands, label: &str, keys: &[KeyCode], hold: bool, extra: impl Bundle) {
    key_observers(spawn_button(parent, label, (KeyButton { keys: keys.to_vec(), hold }, extra), true));
}

/// A small key button, its text smaller: filling what it is put in, its
/// label in the middle.
pub fn key_button_small(parent: &mut ChildSpawnerCommands, label: &str, keys: &[KeyCode], extra: impl Bundle) {
    let mut e = parent.spawn((
        Node { flex_grow: 1.0, padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)), border: UiRect::all(Val::Px(1.0)), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
        BorderColor::all(FRAME),
        BackgroundColor(BUTTON),
        ButtonColour(BUTTON),
        KeyButton { keys: keys.to_vec(), hold: false },
        extra,
    ));
    e.with_children(|b| {
        b.spawn((Text::new(label), text(11.0, GREEN), Pickable::IGNORE));
    })
    .observe(hover_in)
    .observe(hover_out);
    key_observers(e);
}

/// a key button's presses: its keys pressed (held, or tapped) while the
/// mouse button is down on it
fn key_observers(mut e: EntityCommands) {
    e.observe(|ev: On<PointerPress>, q: Query<&KeyButton, Without<Disabled>>, mut vk: ResMut<VirtualKeys>, mut bg: Query<&mut BackgroundColor>| {
            if !left(ev.button) {
                return;
            }
            let Ok(kb) = q.get(ev.entity) else { return };
            if kb.hold {
                vk.held.extend(kb.keys.iter().copied());
            } else {
                vk.taps.extend(kb.keys.iter().copied());
            }
            if let Ok(mut b) = bg.get_mut(ev.entity) {
                b.0 = BUTTON_DOWN;
            }
        })
        .observe(|ev: On<PointerRelease>, q: Query<&KeyButton>, mut vk: ResMut<VirtualKeys>, mut bg: Query<(&mut BackgroundColor, Has<Disabled>)>| {
            let_go(ev.entity, &q, &mut vk);
            if let Ok((mut b, off)) = bg.get_mut(ev.entity) {
                b.0 = if off { BUTTON } else { BUTTON_HOVER };
            }
        });
    // (a held button stays down until the mouse button comes up, even if
    // the pointer slips off it: press_keys lets go then)
}

fn let_go(e: Entity, q: &Query<&KeyButton>, vk: &mut VirtualKeys) {
    if let Ok(kb) = q.get(e) {
        if kb.hold {
            for k in &kb.keys {
                vk.held.remove(k);
            }
        }
    }
}

fn hover_in(ev: On<PointerOver>, mut q: Query<(&mut BackgroundColor, &ButtonColour), Without<Disabled>>) {
    if let Ok((mut bg, c)) = q.get_mut(ev.entity) {
        if bg.0 == c.0 {
            bg.0 = BUTTON_HOVER;
        }
    }
}

fn hover_out(ev: On<PointerOut>, mut q: Query<(&mut BackgroundColor, &ButtonColour)>) {
    if let Ok((mut bg, c)) = q.get_mut(ev.entity) {
        bg.0 = c.0;
    }
}

/// The taskbar: a button for every window.
pub fn taskbar(commands: &mut Commands) -> Entity {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                right: Val::Px(0.0),
                bottom: Val::Px(0.0),
                height: Val::Px(TASKBAR_H),
                padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)),
                column_gap: Val::Px(4.0),
                align_items: AlignItems::Center,
                border: UiRect::top(Val::Px(1.0)),
                ..default()
            },
            BorderColor::all(FRAME),
            BackgroundColor(Color::srgba(0.0, 0.04, 0.02, 0.92)),
            // over the labels on bodies and ships
            ZIndex(1),
            Taskbar,
        ))
        .with_children(|t| {
            // the game menu: resume, back to the title screen, quit
            button(t, "Main menu", ()).observe(|ev: On<PointerClick>, mut menu: ResMut<crate::gamemenu::GameMenu>, mut clock: ResMut<crate::player::SimClock>| {
                if left(ev.button) {
                    menu.toggle(&mut clock);
                }
            });
            button(t, "Factions (U)", ()).observe(|ev: On<PointerClick>, mut screen: ResMut<crate::factions::FactionScreen>| {
                if left(ev.button) {
                    screen.open = !screen.open;
                }
            });
            t.spawn((Text::new("SYSTEMS"), text(12.0, DIM), Node { margin: UiRect::left(Val::Px(10.0)).with_right(Val::Px(6.0)), ..default() }, Pickable::IGNORE));
            // every window closed: the view clear
            button(t, "Clear", ()).observe(|ev: On<PointerClick>, mut q: Query<&mut HudWindow>| {
                if left(ev.button) {
                    for mut w in q.iter_mut() {
                        w.open = false;
                    }
                }
            });
            for id in Win::ALL {
                button(t, id.title(), TaskButton(id)).observe(move |ev: On<PointerClick>, mut q: Query<&mut HudWindow>| {
                    if left(ev.button) {
                        task_click(&mut q, id);
                    }
                });
            }
        })
        .id()
}

/// Open window `id` if closed, close it if open.
pub fn toggle(q: &mut Query<&mut HudWindow>, id: Win) {
    for mut w in q.iter_mut() {
        if w.id == id {
            w.open = !w.open;
            w.collapsed = false;
        }
    }
}

/// The taskbar's click: a closed window opens, a rolled-up one unrolls,
/// an open one closes.
pub fn task_click(q: &mut Query<&mut HudWindow>, id: Win) {
    for mut w in q.iter_mut() {
        if w.id == id {
            if !w.open {
                w.open = true;
                w.collapsed = false;
            } else if w.collapsed {
                w.collapsed = false;
            } else {
                w.open = false;
            }
        }
    }
}

/// Show the open windows, and light their taskbar buttons; hide what is
/// not available.
#[allow(clippy::type_complexity)]
fn show_windows(
    windows: Query<(&HudWindow, &mut Node), Changed<HudWindow>>,
    mut buttons: Query<(&TaskButton, &mut BackgroundColor, &mut ButtonColour, &mut Node), Without<HudWindow>>,
    all: Query<&HudWindow>,
    disabled: Query<(Entity, &Children, Has<Disabled>), With<KeyButton>>,
    mut labels: Query<&mut TextColor>,
    mut bodies: Query<(&WinBody, &mut Node), (Without<HudWindow>, Without<TaskButton>)>,
    mut collapse_labels: Query<(&CollapseLabel, &mut Text)>,
) {
    for (w, mut node) in windows {
        node.display = if w.open && w.available { Display::Flex } else { Display::None };
        for (b, mut bn) in bodies.iter_mut() {
            if b.0 == w.id {
                bn.display = if w.collapsed { Display::None } else { Display::Flex };
            }
        }
        for (l, mut t) in collapse_labels.iter_mut() {
            if l.0 == w.id {
                t.0 = if w.collapsed { "+".into() } else { "-".into() };
            }
        }
    }
    for (b, mut bg, mut c, mut node) in buttons.iter_mut() {
        let available = all.iter().any(|w| w.id == b.0 && w.available);
        let want = if available { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
        let open = all.iter().any(|w| w.id == b.0 && w.open);
        let want = if open { TASK_OPEN } else { BUTTON };
        if c.0 != want {
            c.0 = want;
            bg.0 = want;
        }
    }
    // disabled buttons: their labels dimmed
    for (_, children, off) in disabled.iter() {
        for ch in children.iter() {
            if let Ok(mut col) = labels.get_mut(ch) {
                let want = if off { DISABLED_TEXT } else { GREEN };
                if col.0 != want {
                    col.0 = want;
                }
            }
        }
    }
}

/// Is the pointer over an open window or the taskbar?
fn pointer_over(
    window: Single<&Window, With<bevy::window::PrimaryWindow>>,
    boxes: Query<(&ComputedNode, &UiGlobalTransform, &InheritedVisibility, &Node), Or<(With<HudWindow>, With<Taskbar>)>>,
    mut over: ResMut<PointerOverUi>,
) {
    let Some(p) = window.physical_cursor_position() else {
        over.0 = false;
        return;
    };
    over.0 = boxes.iter().any(|(c, t, vis, node)| vis.get() && node.display != Display::None && c.contains_point(*t, p));
}

/// Press the keys the HUD buttons ask for: taps for a frame, held keys
/// for as long as they are held.
fn press_keys(mut vk: ResMut<VirtualKeys>, mut keys: ResMut<ButtonInput<KeyCode>>, mouse: Res<ButtonInput<MouseButton>>) {
    // a held button is let go of with the mouse button, wherever it is
    if !mouse.pressed(MouseButton::Left) {
        vk.held.clear();
    }
    let mut now: HashSet<KeyCode> = vk.held.clone();
    now.extend(std::mem::take(&mut vk.taps));
    for k in vk.down.difference(&now) {
        keys.release(*k);
    }
    for k in &now {
        if !keys.pressed(*k) {
            keys.press(*k);
        }
    }
    vk.down = now;
}
