//! The death screen: when the ship is destroyed, game time stops and the
//! screen goes black, a red message window in its middle saying what
//! happened; Continue (or Enter) puts you back in a new ship
//! (`player::recover`).

use crate::player::{Message, SimClock, Ship};
use crate::world::SystemModel;
use bevy::picking::events::PointerClick;
use bevy::prelude::*;

const PALE: Color = Color::srgb(1.0, 0.82, 0.78);
const RED: Color = Color::srgb(1.0, 0.35, 0.3);

/// Everything the death screen spawned, despawned on Continue.
#[derive(Component)]
pub struct DeathPart;

/// When the death screen came up, real s (None: not showing).
#[derive(Resource, Default)]
pub struct DeathScreen {
    since: Option<f32>,
}

/// Bring the death screen up when the ship is lost; Enter to continue.
#[allow(clippy::too_many_arguments)]
pub fn update(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<DeathScreen>,
    mut ship: ResMut<Ship>,
    model: Res<SystemModel>,
    mut clock: ResMut<SimClock>,
    mut msg: ResMut<Message>,
    parts: Query<Entity, With<DeathPart>>,
) {
    let now = time.elapsed_secs();
    let Some(by) = ship.wrecked.clone() else {
        if screen.since.is_some() {
            screen.since = None;
            for e in parts.iter() {
                commands.entity(e).despawn();
            }
        }
        return;
    };
    let Some(since) = screen.since else {
        screen.since = Some(now);
        clock.paused = true;
        let dist = |i: usize| (model.state(i, clock.t).0 - ship.pos).length() / model.bodies[i].radius;
        let near = (0..model.bodies.len())
            .filter(|&i| model.bodies[i].kind != crate::world::BodyKind::Station)
            .min_by(|&a, &b| dist(a).partial_cmp(&dist(b)).unwrap())
            .map(|i| model.bodies[i].name.clone())
            .unwrap_or_default();
        let class = &crate::ships::CLASSES[ship.class];
        let text = format!("Your {} was destroyed by {by}, near {near}.\nYou got clear of it in your suit and drifted until the insurer's tug found you.", class.name);
        spawn(&mut commands, &text);
        return;
    };
    let age = now - since;
    if age > 0.5 && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter)) {
        carry_on(&mut ship, &model, &mut clock, &mut msg);
    }
}

/// Continue: back in a new ship, time running again.
fn carry_on(ship: &mut Ship, model: &SystemModel, clock: &mut SimClock, msg: &mut Message) {
    crate::player::recover(ship, model, clock.t, msg);
    clock.paused = false;
}

/// The death screen: black, and in its middle a red-framed window with
/// the message and the button.
fn spawn(commands: &mut Commands, text: &str) {
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), justify_content: JustifyContent::Center, align_items: AlignItems::Center, ..default() },
            BackgroundColor(Color::BLACK),
            GlobalZIndex(50),
            DeathPart,
        ))
        .with_children(|s| {
            s.spawn((
                Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(14.0), padding: UiRect::axes(Val::Px(32.0), Val::Px(22.0)), border: UiRect::all(Val::Px(2.0)), max_width: Val::Px(560.0), ..default() },
                BorderColor::all(RED),
                BackgroundColor(Color::srgba(0.16, 0.02, 0.02, 0.95)),
            ))
            .with_children(|w| {
                w.spawn((Text::new("SHIP LOST"), TextFont::from_font_size(32.0), TextColor(RED), bevy::picking::Pickable::IGNORE));
                w.spawn((Text::new(text), TextFont::from_font_size(15.0), TextColor(PALE), TextLayout::justify(Justify::Center), bevy::picking::Pickable::IGNORE));
                w.spawn((
                    Node { padding: UiRect::axes(Val::Px(28.0), Val::Px(7.0)), border: UiRect::all(Val::Px(1.0)), margin: UiRect::top(Val::Px(6.0)), ..default() },
                    BorderColor::all(RED),
                    BackgroundColor(Color::srgba(0.35, 0.05, 0.04, 0.9)),
                ))
                .with_children(|b| {
                    b.spawn((Text::new("Continue (Enter)"), TextFont::from_font_size(17.0), TextColor(PALE), bevy::picking::Pickable::IGNORE));
                })
                .observe(|ev: On<PointerClick>, mut ship: ResMut<Ship>, model: Res<SystemModel>, mut clock: ResMut<SimClock>, mut msg: ResMut<Message>| {
                    if ev.button == bevy::picking::pointer::PointerButton::Primary && ship.wrecked.is_some() {
                        carry_on(&mut ship, &model, &mut clock, &mut msg);
                    }
                });
            });
        });
}
