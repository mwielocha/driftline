//! The game menu (Esc, or the taskbar's Main menu button; Esc again to
//! close), each item with its key (R or Esc, S, L, T, Q; on the slots 1
//! to 5, and B or Esc back):
//! a panel in the middle of the screen over a dimmed view, the game
//! paused while it is up: Resume, Save game (docked) and Load game (each
//! to a list of the slots), Exit to title screen (the run ends), Quit
//! game.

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
    if *shown != menu.slots {
        *shown = menu.slots;
        if let Some(save) = menu.slots {
            list.save = save;
            list.built = false;
            title.0 = if save { "SAVE GAME: pick a slot (1-5)".into() } else { "LOAD GAME: pick a slot (1-5)".into() };
        }
    }
}
