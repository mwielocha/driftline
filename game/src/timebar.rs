//! The time bar at the right end of the taskbar (over the maps too): a button for each speed and one
//! for pause. The speed asked for is lit (clicking it again goes back to
//! x1); one above what the ship may run at here is dimmed (it still sets
//! what is wanted, and runs as fast as allowed); Pause holds game time
//! still until it is clicked again (or Pause on the keyboard).

use crate::player::{SimClock, TIME_STEPS};
use bevy::prelude::*;

const ON: Color = Color::srgba(0.12, 0.34, 0.2, 0.95);
const OFF: Color = Color::srgba(0.02, 0.08, 0.05, 0.85);
const PAUSED: Color = Color::srgba(0.4, 0.28, 0.05, 0.95);
const LABEL: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgba(0.55, 1.0, 0.65, 0.35);
const AMBER: Color = Color::srgb(1.0, 0.8, 0.4);

/// the bar
#[derive(Component)]
pub struct TimeBarRoot;

/// Shown with the flight display, and over the maps (not on the screens
/// that hide the display, the station's and the ship's).
pub fn show(map: Res<crate::map::MapState>, hud: Single<&Visibility, (With<crate::hud::HudRoot>, Without<TimeBarRoot>)>, mut bar: Single<&mut Visibility, With<TimeBarRoot>>) {
    let want = if map.open || **hud != Visibility::Hidden { Visibility::Inherited } else { Visibility::Hidden };
    if **bar != want {
        **bar = want;
    }
}

/// how wide the time bar is, px (the taskbar leaves it room)
pub const WIDTH: f32 = 372.0;

/// a button: None for pause, else the speed's index in `TIME_STEPS`
#[derive(Component)]
pub struct TimeButton(Option<usize>);

fn name(i: usize) -> String {
    match TIME_STEPS[i] {
        r if r >= 1000.0 => format!("x{:.0}k", r / 1000.0),
        r => format!("x{r:.0}"),
    }
}

pub fn spawn(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(3.0),
                right: Val::Px(8.0),
                column_gap: Val::Px(3.0),
                align_items: AlignItems::Center,
                ..default()
            },
            // (over the map, which it shows on too)
            GlobalZIndex(6),
            bevy::picking::Pickable::IGNORE,
            crate::hud::OverScreens,
            TimeBarRoot,
        ))
        .with_children(|bar| {
            bar.spawn((Text::new("TIME"), TextFont::from_font_size(12.0), TextColor(DIM), Node { margin: UiRect::right(Val::Px(4.0)), ..default() }, bevy::picking::Pickable::IGNORE));
            let mut button = |label: String, which: Option<usize>| {
                bar.spawn((
                    Node { width: Val::Px(if which.is_none() { 58.0 } else { 44.0 }), padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)), border: UiRect::all(Val::Px(1.0)), justify_content: JustifyContent::Center, ..default() },
                    BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.5)),
                    BackgroundColor(OFF),
                    TimeButton(which),
                ))
                .with_children(|b| {
                    b.spawn((Text::new(label), TextFont::from_font_size(13.0), TextColor(LABEL), bevy::picking::Pickable::IGNORE));
                })
                .observe(move |ev: On<bevy::picking::events::PointerClick>, mut clock: ResMut<SimClock>| {
                    if ev.button != bevy::picking::pointer::PointerButton::Primary {
                        return;
                    }
                    match which {
                        None => clock.paused = !clock.paused,
                        // the speed lit: off again, back to x1
                        Some(i) if i == clock.wanted && !clock.paused => clock.wanted = 0,
                        Some(i) => {
                            clock.wanted = i;
                            clock.paused = false;
                        }
                    }
                });
            };
            button("Pause".into(), None);
            for i in 0..TIME_STEPS.len() {
                button(name(i), Some(i));
            }
        });
}

/// Light the speed asked for (and pause), dim those above what is allowed
/// here; Pause on the keyboard.
pub fn update(keys: Res<ButtonInput<KeyCode>>, mut clock: ResMut<SimClock>, mut buttons: Query<(&TimeButton, &mut BackgroundColor, &Children)>, mut labels: Query<&mut TextColor>) {
    if keys.just_pressed(KeyCode::Pause) {
        clock.paused = !clock.paused;
    }
    for (b, mut bg, children) in buttons.iter_mut() {
        let (lit, colour, label) = match b.0 {
            None => (clock.paused, PAUSED, if clock.paused { AMBER } else { LABEL }),
            Some(i) => {
                let lit = i == clock.wanted && !clock.paused;
                // (above what runs now: capped here)
                let capped = TIME_STEPS[i] > clock.cap + 0.5;
                (lit, ON, if capped { DIM } else { LABEL })
            }
        };
        let want = if lit { colour } else { OFF };
        if bg.0 != want {
            bg.0 = want;
        }
        if let Some(mut t) = children.first().and_then(|&c| labels.get_mut(c).ok()) {
            if t.0 != label {
                t.0 = label;
            }
        }
    }
}
