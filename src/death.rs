//! The death screen: when the ship is destroyed the run is over. It
//! breaks apart, the camera circling its wreck (the HUD gone), and over
//! the scene, low on the screen, a small see-through red window says what
//! happened and sums the run up (ships shot down, money made, light years
//! jumped, time out); Continue (or Enter) goes back to the start screen
//! for a new run.

use crate::player::{SimClock, Ship};
use crate::world::SystemModel;
use bevy::picking::events::PointerClick;
use bevy::prelude::*;

const PALE: Color = Color::srgb(1.0, 0.82, 0.78);
const RED: Color = Color::srgb(1.0, 0.35, 0.3);

/// Everything the death screen spawned, despawned on Continue.
#[derive(Component)]
pub struct DeathPart;

/// When the death screen came up, real s (None: not showing), and
/// whether it has been left for the start screen.
#[derive(Resource, Default)]
pub struct DeathScreen {
    since: Option<f32>,
    done: bool,
    /// the screen up (the wreck watched)
    shown: bool,
}

/// Bring the death screen up when the ship is lost (after watching its
/// wreck tumble off for a few seconds, the camera circling it); Enter to
/// continue.
#[allow(clippy::too_many_arguments)]
pub fn update(
    mut fx: crate::weapons::Fx,
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<DeathScreen>,
    ship: Res<Ship>,
    model: Res<SystemModel>,
    mut view: ResMut<crate::camera::View>,
    mut fleet: ResMut<crate::npc::Fleet>,
    mut clock: ResMut<SimClock>,
    mut next: ResMut<NextState<crate::start::AppState>>,
    parts: Query<Entity, With<DeathPart>>,
) {
    let now = fx.time.elapsed_secs();
    let dt = fx.time.delta_secs();
    let Some(by) = ship.wrecked.clone() else {
        screen.since = None;
        screen.done = false;
        screen.shown = false;
        return;
    };
    if screen.done {
        return;
    }
    let Some(since) = screen.since else {
        screen.since = Some(now);
        // it blows up and breaks apart as any ship does, its pieces
        // tumbling off; its attackers break off
        let t = clock.t;
        let c = &crate::ships::CLASSES[ship.class];
        fx.blast(ship.pos, ship.vel, t, c.length * 0.7, 0.6);
        let mut rng = crate::rng::Rng::new((t * 1000.0) as u64 ^ 0xDEAD_5417);
        let crate::weapons::Fx { commands, meshes, materials, images, .. } = &mut fx;
        crate::weapons::wreck(commands, meshes, materials, images, &mut rng, ship.class, ship.cargo, ship.pos, ship.vel, ship.rot, t);
        fleet.stand_down();
        return;
    };
    // the camera circling the wreck all the while, time at x1
    view.circle_wreck(dt, crate::ships::CLASSES[ship.class].length);
    clock.wanted = 0;
    if !screen.shown {
        screen.shown = true;
        let dist = |i: usize| (model.state(i, clock.t).0 - ship.pos).length() / model.bodies[i].radius;
        let near = (0..model.bodies.len())
            .filter(|&i| model.bodies[i].kind != crate::world::BodyKind::Station)
            .min_by(|&a, &b| dist(a).partial_cmp(&dist(b)).unwrap())
            .map(|i| model.bodies[i].name.clone())
            .unwrap_or_default();
        let class = &crate::ships::CLASSES[ship.class];
        let r = ship.run;
        let made = ship.credits - r.start_credits;
        let days = (clock.t - r.start_t).max(0.0) / 86_400.0;
        let text = format!("Your {} was destroyed by {by}, near {near}.", class.name);
        let summary = [
            ("ships shot down", r.kills.to_string()),
            ("money made", format!("{}{} cr", if made < 0 { "-" } else { "+" }, thousands(made.abs()))),
            ("distance jumped", format!("{:.1} ly", r.ly)),
            ("time out", if days < 1.0 { format!("{:.1} hours", days * 24.0) } else { format!("{days:.1} days") }),
        ];
        spawn(&mut fx.commands, &text, &summary);
        return;
    }
    let age = now - since;
    if age > 0.5 && (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter)) {
        carry_on(&mut fx.commands, &mut screen, &mut next, &parts);
    }
}

/// Continue: the death screen goes, the start screen comes up.
fn carry_on(commands: &mut Commands, screen: &mut DeathScreen, next: &mut NextState<crate::start::AppState>, parts: &Query<Entity, With<DeathPart>>) {
    screen.done = true;
    for e in parts.iter() {
        commands.entity(e).despawn();
    }
    next.set(crate::start::AppState::Start);
}

/// The death screen: black, and in its middle a red-framed window with
/// the message and the button.
fn spawn(commands: &mut Commands, text: &str, summary: &[(&str, String)]) {
    commands
        .spawn((
            // (low on the screen, over the wreck)
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), flex_direction: FlexDirection::Column, justify_content: JustifyContent::FlexEnd, align_items: AlignItems::Center, padding: UiRect::bottom(Val::Px(50.0)), ..default() },
            bevy::picking::Pickable::IGNORE,
            GlobalZIndex(50),
            DeathPart,
        ))
        .with_children(|s| {
            s.spawn((
                Node { flex_direction: FlexDirection::Column, align_items: AlignItems::Center, row_gap: Val::Px(8.0), padding: UiRect::axes(Val::Px(20.0), Val::Px(12.0)), border: UiRect::all(Val::Px(1.0)), max_width: Val::Px(420.0), ..default() },
                BorderColor::all(RED.with_alpha(0.7)),
                BackgroundColor(Color::srgba(0.16, 0.02, 0.02, 0.55)),
            ))
            .with_children(|w| {
                w.spawn((Text::new("SHIP LOST"), TextFont::from_font_size(22.0), TextColor(RED), bevy::picking::Pickable::IGNORE));
                w.spawn((Text::new(text), TextFont::from_font_size(13.0), TextColor(PALE), TextLayout::justify(Justify::Center), bevy::picking::Pickable::IGNORE));
                // the run, summed up
                w.spawn((Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), width: Val::Px(260.0), ..default() }, bevy::picking::Pickable::IGNORE)).with_children(|t| {
                    for (label, value) in summary {
                        t.spawn((Node { justify_content: JustifyContent::SpaceBetween, ..default() }, bevy::picking::Pickable::IGNORE)).with_children(|row| {
                            row.spawn((Text::new(label.to_uppercase()), TextFont::from_font_size(11.0), TextColor(Color::srgba(1.0, 0.82, 0.78, 0.65)), bevy::picking::Pickable::IGNORE));
                            row.spawn((Text::new(value.clone()), TextFont::from_font_size(13.0), TextColor(PALE), bevy::picking::Pickable::IGNORE));
                        });
                    }
                });
                w.spawn((
                    Node { padding: UiRect::axes(Val::Px(20.0), Val::Px(5.0)), border: UiRect::all(Val::Px(1.0)), margin: UiRect::top(Val::Px(2.0)), ..default() },
                    BorderColor::all(RED),
                    BackgroundColor(Color::srgba(0.35, 0.05, 0.04, 0.75)),
                ))
                .with_children(|b| {
                    b.spawn((Text::new("Continue (Enter)"), TextFont::from_font_size(14.0), TextColor(PALE), bevy::picking::Pickable::IGNORE));
                })
                .observe(|ev: On<PointerClick>, mut commands: Commands, mut screen: ResMut<DeathScreen>, mut next: ResMut<NextState<crate::start::AppState>>, parts: Query<Entity, With<DeathPart>>| {
                    if ev.button == bevy::picking::pointer::PointerButton::Primary && !screen.done {
                        carry_on(&mut commands, &mut screen, &mut next, &parts);
                    }
                });
            });
        });
}

/// `n` with its thousands apart: 1,234,567
fn thousands(n: i64) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (k, ch) in d.chars().enumerate() {
        if k > 0 && (d.len() - k) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}
