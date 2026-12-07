//! The game menu (the taskbar's Main menu button, again or Esc to close):
//! a panel in the middle of the screen over a dimmed view, the game
//! paused while it is up: Resume, Exit to title screen (the run ends),
//! Quit game.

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

    fn close(&mut self, clock: &mut SimClock) {
        if self.open {
            self.open = false;
            clock.paused = self.was_paused;
        }
    }
}

#[derive(Component)]
pub struct MenuRoot;

/// What a menu button does.
#[derive(Clone, Copy)]
enum Choice {
    Resume,
    Title,
    Quit,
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
            ))
            .with_children(|p| {
                p.spawn((Text::new("D R I F T L I N E"), TextFont::from_font_size(20.0), TextColor(GREEN), Node { align_self: AlignSelf::Center, ..default() }, Pickable::IGNORE));
                p.spawn((Text::new("paused"), TextFont::from_font_size(12.0), TextColor(DIM), Node { align_self: AlignSelf::Center, margin: UiRect::bottom(Val::Px(6.0)), ..default() }, Pickable::IGNORE));
                for (label, choice) in [("Resume", Choice::Resume), ("Exit to title screen", Choice::Title), ("Quit game", Choice::Quit)] {
                    p.spawn((
                        Node { padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)), border: UiRect::all(Val::Px(1.0)), justify_content: JustifyContent::Center, ..default() },
                        BorderColor::all(GREEN.with_alpha(0.6)),
                        BackgroundColor(BUTTON),
                    ))
                    .with_children(|b| {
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
                    })
                    .observe(move |ev: On<PointerClick>, mut menu: ResMut<GameMenu>, mut clock: ResMut<SimClock>, mut next: ResMut<NextState<crate::start::AppState>>, mut exit: MessageWriter<AppExit>| {
                        if ev.button != bevy::picking::pointer::PointerButton::Primary {
                            return;
                        }
                        match choice {
                            Choice::Resume => menu.close(&mut clock),
                            Choice::Title => next.set(crate::start::AppState::Start),
                            Choice::Quit => {
                                exit.write(AppExit::Success);
                            }
                        }
                    });
                }
            });
        });
}

/// Show it while it is up; Esc closes it.
pub fn update(keys: Res<ButtonInput<KeyCode>>, mut menu: ResMut<GameMenu>, mut clock: ResMut<SimClock>, mut root: Single<&mut Node, With<MenuRoot>>) {
    if menu.open && keys.just_pressed(KeyCode::Escape) {
        menu.close(&mut clock);
    }
    let want = if menu.open { Display::Flex } else { Display::None };
    if root.display != want {
        root.display = want;
    }
}
