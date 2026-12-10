//! The game menu (Esc, or the taskbar's Main menu button; Esc again to
//! close), each item with its key (R or Esc, S, L, T, Q; on the slots 1
//! to 5, and B or Esc back):
//! a panel in the middle of the screen over a dimmed view, the game
//! paused while it is up: Resume, Save game (docked) and Load game (each
//! to a list of the slots), Exit to title screen (the run ends), Quit
//! game; and the sound's two volumes, music and effects (Up / Down to
//! pick one, Left / Right to turn it down or up; or a click on its bar).

use crate::player::SimClock;
use bevy::picking::Pickable;
use bevy::picking::events::{PointerClick, PointerOut, PointerOver};
use bevy::prelude::*;

const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgb(0.5, 0.65, 0.58);
const BUTTON: Color = Color::srgba(0.05, 0.16, 0.1, 1.0);
const LIT: Color = Color::srgba(0.12, 0.34, 0.2, 1.0);

/// Whether the menu is up, and whether the game was paused before it
/// came up (closing it leaves it as it was).
#[derive(Resource, Default)]
pub struct GameMenu {
    pub open: bool,
    was_paused: bool,
    /// the slots shown, to save into (true) or load from (false); None:
    /// the menu's own buttons
    slots: Option<bool>,
    /// the volume picked to set with the arrow keys: 0 music, 1 effects
    pub volume_row: usize,
}

impl GameMenu {
    pub fn toggle(&mut self, clock: &mut SimClock) {
        if self.open {
            self.close(clock);
        } else {
            self.open = true;
            self.was_paused = clock.paused;
            clock.paused = true;
        }
    }

    pub fn close(&mut self, clock: &mut SimClock) {
        self.slots = None;
        if self.open {
            self.open = false;
            clock.paused = self.was_paused;
        }
    }
}

#[derive(Component)]
pub struct MenuRoot;
/// the menu's own page, and the slots' (its title)
#[derive(Component)]
pub struct MenuMain;
#[derive(Component)]
pub struct MenuSlots;
#[derive(Component)]
pub struct MenuSlotsTitle;
/// a volume's row (0 music, 1 effects), a step of its bar, its number
#[derive(Component)]
pub struct VolumeRow(usize);
#[derive(Component)]
pub struct VolumeStep(usize, u8);
#[derive(Component)]
pub struct VolumeText(usize);

fn level(v: &crate::sound::Volumes, row: usize) -> &u8 {
    if row == 0 { &v.music } else { &v.effects }
}

/// Set volume `row` to `to` (and keep it).
fn set_volume(v: &mut crate::sound::Volumes, row: usize, to: i32) {
    let to = to.clamp(0, crate::sound::STEPS as i32) as u8;
    let l = if row == 0 { &mut v.music } else { &mut v.effects };
    if *l != to {
        *l = to;
        v.save();
    }
}

/// A volume's row: its name, a step down, its bar of ten (a click on one
/// sets it there; on the lowest lit, off), a step up, its number.
fn volume_row(p: &mut ChildSpawnerCommands, row: usize, name: &str) {
    let small = |p: &mut ChildSpawnerCommands, label: &str, by: i32| {
        menu_button(p, label).insert(Node { width: Val::Px(22.0), padding: UiRect::axes(Val::Px(0.0), Val::Px(1.0)), border: UiRect::all(Val::Px(1.0)), justify_content: JustifyContent::Center, ..default() }).observe(
            move |ev: On<PointerClick>, mut v: ResMut<crate::sound::Volumes>, mut menu: ResMut<GameMenu>| {
                if ev.button == bevy::picking::pointer::PointerButton::Primary {
                    menu.volume_row = row;
                    let now = *level(&v, row) as i32;
                    set_volume(&mut v, row, now + by);
                }
            },
        );
    };
    p.spawn((Node { align_items: AlignItems::Center, column_gap: Val::Px(6.0), padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)), ..default() }, BackgroundColor(Color::NONE), VolumeRow(row)))
        .observe(move |ev: On<PointerOver>, mut menu: ResMut<GameMenu>| {
            let _ = ev;
            menu.volume_row = row;
        })
        .with_children(|r| {
            r.spawn((Text::new(name), TextFont::from_font_size(14.0), TextColor(GREEN), Node { width: Val::Px(72.0), ..default() }, Pickable::IGNORE));
            small(r, "-", -1);
            r.spawn(Node { column_gap: Val::Px(2.0), align_items: AlignItems::Center, ..default() }).with_children(|bar| {
                for k in 1..=crate::sound::STEPS {
                    bar.spawn((Node { width: Val::Px(9.0), height: Val::Px(6.0 + k as f32), ..default() }, BackgroundColor(DIM), VolumeStep(row, k))).observe(
                        move |ev: On<PointerClick>, mut v: ResMut<crate::sound::Volumes>, mut menu: ResMut<GameMenu>| {
                            if ev.button == bevy::picking::pointer::PointerButton::Primary {
                                menu.volume_row = row;
                                // (the lowest, lit alone: off)
                                let to = if k == 1 && *level(&v, row) == 1 { 0 } else { k };
                                set_volume(&mut v, row, to as i32);
                            }
                        },
                    );
                }
            });
            small(r, "+", 1);
            r.spawn((Text::new(""), TextFont::from_font_size(14.0), TextColor(GREEN), Node { width: Val::Px(22.0), ..default() }, Pickable::IGNORE, VolumeText(row)));
        });
}

/// A button on the menu, lit under the pointer.
fn menu_button<'a>(p: &'a mut ChildSpawnerCommands, label: &str) -> EntityCommands<'a> {
    let mut e = p.spawn((
        Node { padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)), border: UiRect::all(Val::Px(1.0)), justify_content: JustifyContent::Center, ..default() },
        BorderColor::all(GREEN.with_alpha(0.6)),
        BackgroundColor(BUTTON),
    ));
    e.with_children(|b| {
        b.spawn((Text::new(label), TextFont::from_font_size(15.0), TextColor(GREEN), Pickable::IGNORE));
    })
    .observe(|ev: On<PointerOver>, mut q: Query<&mut BackgroundColor>| {
        if let Ok(mut bg) = q.get_mut(ev.entity) {
            bg.0 = LIT;
        }
    })
    .observe(|ev: On<PointerOut>, mut q: Query<&mut BackgroundColor>| {
        if let Ok(mut bg) = q.get_mut(ev.entity) {
            bg.0 = BUTTON;
        }
    });
    e
}

/// The menu (hidden), over everything but the death screen.
pub fn spawn(mut commands: Commands) {
    commands.insert_resource(GameMenu::default());
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, display: Display::None, ..default() },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.55)),
            GlobalZIndex(40),
            MenuRoot,
        ))
        .with_children(|s| {
            s.spawn((
                Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Stretch, row_gap: Val::Px(10.0), padding: UiRect::axes(Val::Px(28.0), Val::Px(20.0)), border: UiRect::all(Val::Px(1.0)), width: Val::Px(300.0), ..default() },
                BorderColor::all(GREEN.with_alpha(0.6)),
                BackgroundColor(Color::srgba(0.0, 0.06, 0.03, 0.95)),
                MenuMain,
            ))
            .with_children(|p| {
                p.spawn((Text::new("D R I F T L I N E"), TextFont::from_font_size(20.0), TextColor(GREEN), Node { align_self: AlignSelf::Center, ..default() }, Pickable::IGNORE));
                p.spawn((Text::new("paused"), TextFont::from_font_size(12.0), TextColor(DIM), Node { align_self: AlignSelf::Center, margin: UiRect::bottom(Val::Px(6.0)), ..default() }, Pickable::IGNORE));
                let left = |ev: &PointerClick| ev.button == bevy::picking::pointer::PointerButton::Primary;
                menu_button(p, "Resume (Esc)").observe(move |ev: On<PointerClick>, mut menu: ResMut<GameMenu>, mut clock: ResMut<SimClock>| {
                    if left(&ev) {
                        menu.close(&mut clock);
                    }
                });
                // saved docked only (nothing then in flight): into a slot
                menu_button(p, "Save game (S)").observe(move |ev: On<PointerClick>, ship: Res<crate::player::Ship>, mut menu: ResMut<GameMenu>, mut clock: ResMut<SimClock>, mut msg: ResMut<crate::player::Message>| {
                    if left(&ev) {
                        if ship.docked && ship.wrecked.is_none() {
                            menu.slots = Some(true);
                        } else {
                            msg.show("Dock at a station to save the game.");
                            menu.close(&mut clock);
                        }
                    }
                });
                // (the game is built again from the save, through the
                // title screen)
                menu_button(p, "Load game (L)").observe(move |ev: On<PointerClick>, mut menu: ResMut<GameMenu>| {
                    if left(&ev) {
                        menu.slots = Some(false);
                    }
                });
                menu_button(p, "Gallery (G)").observe(move |ev: On<PointerClick>, mut g: ResMut<crate::gallery::Gallery>| {
                    if left(&ev) {
                        g.open = true;
                    }
                });
                // the sound
                p.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), margin: UiRect::vertical(Val::Px(4.0)), ..default() }).with_children(|v| {
                    v.spawn((Text::new("SOUND  (arrow keys)"), TextFont::from_font_size(12.0), TextColor(DIM), Node { align_self: AlignSelf::Center, margin: UiRect::bottom(Val::Px(2.0)), ..default() }, Pickable::IGNORE));
                    volume_row(v, 0, "Music");
                    volume_row(v, 1, "Effects");
                });
                menu_button(p, "Exit to title screen (T)").observe(move |ev: On<PointerClick>, mut next: ResMut<NextState<crate::start::AppState>>| {
                    if left(&ev) {
                        next.set(crate::start::AppState::Start);
                    }
                });
                menu_button(p, "Quit game (Q)").observe(move |ev: On<PointerClick>, mut exit: MessageWriter<AppExit>| {
                    if left(&ev) {
                        exit.write(AppExit::Success);
                    }
                });
                p.spawn((Text::new(format!("version {}", crate::savegame::version_label())), TextFont::from_font_size(11.0), TextColor(DIM), Node { align_self: AlignSelf::Center, margin: UiRect::top(Val::Px(4.0)), ..default() }, Pickable::IGNORE));
            });
            // the slots: to save into or load from
            s.spawn((
                Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Stretch, row_gap: Val::Px(8.0), padding: UiRect::axes(Val::Px(20.0), Val::Px(16.0)), border: UiRect::all(Val::Px(1.0)), width: Val::Px(380.0), display: Display::None, ..default() },
                BorderColor::all(GREEN.with_alpha(0.6)),
                BackgroundColor(Color::srgba(0.0, 0.06, 0.03, 0.95)),
                MenuSlots,
            ))
            .with_children(|p| {
                p.spawn((Text::new(""), TextFont::from_font_size(16.0), TextColor(GREEN), Node { align_self: AlignSelf::Center, ..default() }, Pickable::IGNORE, MenuSlotsTitle));
                // (a box of its own size: a long reason a slot won't load scrolls)
                crate::scroll::scroll_box(p, Node { height: Val::Px(300.0), flex_shrink: 0.0, ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() }, crate::savegame::SlotList { save: true, built: true }, |_| {});
                menu_button(p, "Back (B)").observe(|ev: On<PointerClick>, mut menu: ResMut<GameMenu>| {
                    if ev.button == bevy::picking::pointer::PointerButton::Primary {
                        menu.slots = None;
                    }
                });
            });
        });
}

/// The menu's keys, read before the game's (it takes them all while it is
/// up, the game paused under it): Esc opens it when no screen is up to
/// close first (the station screen, the ship screen, the map, the
/// Factions screen), or the death screen is showing; up, R or Esc
/// resumes, S saves (docked), L loads, T exits to the title screen, Q
/// quits; on the slots, 1 to 5 picks one, B or Esc backs out.
#[allow(clippy::too_many_arguments)]
pub fn keys(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut menu: ResMut<GameMenu>,
    mut clock: ResMut<SimClock>,
    map: Res<crate::map::MapState>,
    station: Res<crate::station_ui::StationScreen>,
    factions: Res<crate::factions::FactionScreen>,
    missions: Option<Res<crate::missions::MissionScreen>>,
    cargo: Res<crate::cargo_screen::CargoScreen>,
    game: crate::savegame::SaveInputs,
    mut msg: ResMut<crate::player::Message>,
    mut next: ResMut<NextState<crate::start::AppState>>,
    mut exit: MessageWriter<AppExit>,
    mut volumes: ResMut<crate::sound::Volumes>,
    mut commands: Commands,
) {
    let press = |k: KeyCode| keys.just_pressed(k);
    if !menu.open {
        // (Esc closes a screen up first; the menu only over the view)
        let covered = map.open || station.covers() || factions.open || missions.is_some_and(|m| m.open) || cargo.open || game.wrecked();
        if press(KeyCode::Escape) && !covered {
            menu.toggle(&mut clock);
            keys.reset_all();
        }
        return;
    }
    match menu.slots {
        None => {
            if press(KeyCode::Escape) || press(KeyCode::KeyR) {
                menu.close(&mut clock);
            } else if press(KeyCode::KeyS) {
                if game.docked() {
                    menu.slots = Some(true);
                } else {
                    msg.show("Dock at a station to save the game.");
                    menu.close(&mut clock);
                }
            } else if press(KeyCode::KeyL) {
                menu.slots = Some(false);
            } else if press(KeyCode::KeyT) {
                next.set(crate::start::AppState::Start);
            } else if press(KeyCode::KeyQ) {
                exit.write(AppExit::Success);
            } else if press(KeyCode::ArrowUp) || press(KeyCode::ArrowDown) {
                menu.volume_row = 1 - menu.volume_row.min(1);
            } else if press(KeyCode::ArrowLeft) || press(KeyCode::ArrowRight) {
                let row = menu.volume_row;
                let by = if press(KeyCode::ArrowLeft) { -1 } else { 1 };
                let now = *level(&volumes, row) as i32;
                set_volume(&mut volumes, row, now + by);
            }
        }
        Some(save) => {
            if press(KeyCode::Escape) || press(KeyCode::KeyB) {
                menu.slots = None;
            }
            let digits = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5];
            if let Some(k) = digits.iter().take(crate::savegame::SLOTS).position(|&d| press(d)) {
                if save {
                    game.save(k, &clock, &mut msg);
                    menu.close(&mut clock);
                } else {
                    match crate::savegame::read(k) {
                        Ok(save) => {
                            commands.insert_resource(crate::savegame::PendingLoad(save));
                            next.set(crate::start::AppState::Start);
                        }
                        Err(why) => msg.show(format!("Slot {}: {why}", k + 1)),
                    }
                }
            }
        }
    }
    // (the game under it hears none of it)
    keys.reset_all();
}

/// Show it while it is up, its own page or the slots (listed afresh each
/// time they come up).
#[allow(clippy::type_complexity)]
pub fn update(
    menu: Res<GameMenu>,
    mut shown: Local<Option<bool>>,
    mut root: Single<&mut Node, (With<MenuRoot>, Without<MenuMain>, Without<MenuSlots>)>,
    mut main: Single<&mut Node, (With<MenuMain>, Without<MenuRoot>, Without<MenuSlots>)>,
    mut slots: Single<&mut Node, (With<MenuSlots>, Without<MenuRoot>, Without<MenuMain>)>,
    mut title: Single<&mut Text, With<MenuSlotsTitle>>,
    mut list: Single<&mut crate::savegame::SlotList>,
    volumes: Res<crate::sound::Volumes>,
    mut rows: Query<(&VolumeRow, &mut BackgroundColor), Without<VolumeStep>>,
    mut steps: Query<(&VolumeStep, &mut BackgroundColor), Without<VolumeRow>>,
    mut numbers: Query<(&VolumeText, &mut Text), Without<MenuSlotsTitle>>,
) {
    let show = |n: &mut Node, on: bool| {
        let want = if on { Display::Flex } else { Display::None };
        if n.display != want {
            n.display = want;
        }
    };
    show(&mut root, menu.open);
    show(&mut main, menu.slots.is_none());
    show(&mut slots, menu.slots.is_some());
    // the volumes: the row picked lit, each bar lit up to its level
    for (r, mut bg) in rows.iter_mut() {
        let c = if r.0 == menu.volume_row { LIT } else { Color::NONE };
        if bg.0 != c {
            bg.0 = c;
        }
    }
    for (st, mut bg) in steps.iter_mut() {
        let c = if st.1 <= *level(&volumes, st.0) { GREEN } else { DIM.with_alpha(0.35) };
        if bg.0 != c {
            bg.0 = c;
        }
    }
    for (n, mut t) in numbers.iter_mut() {
        let s = level(&volumes, n.0).to_string();
        if t.0 != s {
            t.0 = s;
        }
    }
    if *shown != menu.slots {
        *shown = menu.slots;
        if let Some(save) = menu.slots {
            list.save = save;
            list.built = false;
            title.0 = if save { "SAVE GAME: pick a slot (1-5)".into() } else { "LOAD GAME: pick a slot (1-5)".into() };
        }
    }
}
