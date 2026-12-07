//! The warning when you are fired on: a red banner across the top of the
//! screen, blinking, saying who is shooting (and how many missiles are
//! coming for you), and on each hit a red flash round the screen's edge.
//! The first shot after a quiet spell drops time to x1.

use crate::player::{SimClock, Ship};
use crate::weapons::{Missiles, Side};
use bevy::picking::Pickable;
use bevy::prelude::*;

const RED: Color = Color::srgb(1.0, 0.3, 0.25);
/// game seconds the banner stays up after the last shot
const SHOWN_SECS: f64 = 8.0;
/// real seconds a hit's flash takes to fade
const FLASH_SECS: f64 = 0.8;

#[derive(Component)]
pub struct AlarmBanner;

#[derive(Component)]
pub struct AlarmText;

#[derive(Component)]
pub struct HitFlash;

pub fn spawn(mut commands: Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top: Val::Percent(24.0),
                width: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                display: Display::None,
                ..default()
            },
            Pickable::IGNORE,
            GlobalZIndex(20),
            AlarmBanner,
        ))
        .with_children(|b| {
            b.spawn((
                Node { padding: UiRect::axes(Val::Px(18.0), Val::Px(6.0)), border: UiRect::all(Val::Px(2.0)), ..default() },
                BorderColor::all(RED),
                BackgroundColor(Color::srgba(0.35, 0.02, 0.02, 0.85)),
                Pickable::IGNORE,
            ))
            .with_children(|p| {
                p.spawn((Text::new(""), TextFont::from_font_size(18.0), TextColor(Color::srgb(1.0, 0.85, 0.8)), TextLayout::justify(Justify::Center), Pickable::IGNORE, AlarmText));
            });
        });
    commands.spawn((
        Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), border: UiRect::all(Val::Px(36.0)), ..default() },
        BorderColor::all(Color::NONE),
        Pickable::IGNORE,
        GlobalZIndex(19),
        HitFlash,
    ));
}

/// Show the banner while being fired on, flash on a hit, and drop time
/// to x1 at the first shot.
#[allow(clippy::type_complexity)]
pub fn update(
    time: Res<Time>,
    mut clock: ResMut<SimClock>,
    mut ship: ResMut<Ship>,
    missiles: Res<Missiles>,
    mut banner: Single<(&mut Node, &Children), (With<AlarmBanner>, Without<HitFlash>)>,
    mut panels: Query<&mut BackgroundColor, Without<HitFlash>>,
    mut text: Single<&mut Text, With<AlarmText>>,
    mut flash: Single<&mut BorderColor, With<HitFlash>>,
) {
    let t = clock.t;
    if ship.alarm.fresh {
        ship.alarm.fresh = false;
        clock.wanted = 0;
    }
    let coming = missiles.aimed_at(Side::Player);
    let since_shot = t - ship.alarm.shot_t;
    let up = ship.wrecked.is_none() && !ship.docked && (since_shot < SHOWN_SECS || coming > 0);
    let (ref mut node, children) = *banner;
    let want = if up { Display::Flex } else { Display::None };
    if node.display != want {
        node.display = want;
    }
    if up {
        let mut s = String::new();
        if since_shot < SHOWN_SECS {
            let hit = t - ship.alarm.hit_t < SHOWN_SECS;
            s = format!("{}: {}", if hit { "HIT" } else { "UNDER FIRE" }, ship.alarm.by);
            if hit {
                s += &format!("   hull {:.0}%", ship.hull * 100.0);
            }
        }
        if coming > 0 {
            if !s.is_empty() {
                s += "\n";
            }
            s += &format!("{coming} MISSILE{} INCOMING", if coming == 1 { "" } else { "S" });
        }
        if text.0 != s {
            text.0 = s;
        }
        // blinking
        let on = (time.elapsed_secs() * 3.0).fract() < 0.6;
        if let Some(mut bg) = children.first().and_then(|&c| panels.get_mut(c).ok()) {
            bg.0 = if on { Color::srgba(0.45, 0.02, 0.02, 0.9) } else { Color::srgba(0.2, 0.01, 0.01, 0.75) };
        }
    }
    // the hit's flash: by real time (game time runs faster at a higher
    // rate)
    let real = (t - ship.alarm.hit_t) / clock.accel.max(1.0);
    let a = if (0.0..FLASH_SECS).contains(&real) && ship.wrecked.is_none() { (0.55 * (1.0 - real / FLASH_SECS)) as f32 } else { 0.0 };
    let c = Color::srgba(1.0, 0.1, 0.05, a);
    if flash.top != c {
        **flash = BorderColor::all(c);
    }
}
