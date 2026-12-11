//! The warning, a bar across the top of the Systems window's profile,
//! with a warning sign (a triangle with a "!"): UNDER FIRE when anyone shoots at you, HIT (with
//! the hull left) when something strikes home, LOCKED ON while a hostile
//! ship has you in its weapons' reach, and how many missiles are coming;
//! blinking, red (amber for a lock alone). The first shot after a quiet
//! spell drops time to x1.

use crate::player::{SimClock, Ship};
use crate::weapons::{Missiles, Side};
use bevy::prelude::*;

const RED: Color = Color::srgb(1.0, 0.35, 0.3);
const AMBER: Color = Color::srgb(1.0, 0.8, 0.4);
/// game seconds the warning holds after the last shot
const SHOWN_SECS: f64 = 8.0;

/// the Flight window's warning line, its sign and its words
#[derive(Component)]
pub struct WarnRow;
#[derive(Component)]
pub struct WarnIcon;
#[derive(Component)]
pub struct WarnText;

/// The warning sign's picture.
pub fn spawn(mut commands: Commands, mut images: ResMut<Assets<Image>>, icons: Query<Entity, With<WarnIcon>>) {
    let sign = images.add(crate::wire::warning());
    for e in icons.iter() {
        commands.entity(e).insert(ImageNode { image: sign.clone(), color: RED, ..default() });
    }
}

/// Is a hostile ship holding the player in its weapons' reach: one that
/// is after you, out of port, armed, near enough for what it carries.
pub(crate) fn locked_on(fleet: &crate::npc::Fleet, ship: &Ship, t: f64) -> bool {
    fleet.live_states().any(|(id, p, _, _, docked)| {
        let Some(n) = fleet.npc(id) else { return false };
        if docked || n.alert_until <= t {
            return false;
        }
        let d = (p - ship.pos).length();
        (!n.arms.missiles.is_empty() && d < crate::pds::NPC_FIRE_RANGE) || (n.arms.railgun > 0 && d < crate::railgun::NPC_RAIL_RANGE) || (!n.arms.turrets.is_empty() && d < crate::pds::PDS_RANGE)
    })
}

/// Fill in the warning line, and drop time to x1 at the first shot.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update(
    time: Res<Time>,
    clock: Res<SimClock>,
    mut ship: ResMut<Ship>,
    missiles: Res<Missiles>,
    fleet: Res<crate::npc::Fleet>,
    mut icon: Single<(&mut Visibility, &mut ImageNode), With<WarnIcon>>,
    mut row: Single<(&mut Node, &mut BorderColor), With<WarnRow>>,
    mut text: Single<(&mut Text, &mut TextColor), With<WarnText>>,
) {
    let t = clock.t;
    // (fired on: time is held at x1 while the fight lasts, and the rate
    // picked comes back after; nothing to change here)
    if ship.alarm.fresh {
        ship.alarm.fresh = false;
    }
    let quiet = ship.wrecked.is_some() || ship.docked;
    let coming = if quiet { 0 } else { missiles.aimed_at(Side::Player) };
    let fired = !quiet && t - ship.alarm.shot_t < SHOWN_SECS;
    let hit = fired && t - ship.alarm.hit_t < SHOWN_SECS;
    let lock = !quiet && locked_on(&fleet, &ship, t);
    let mut parts: Vec<String> = Vec::new();
    if hit {
        parts.push(format!("HIT  hull {:.0}%", ship.hull * 100.0));
    } else if fired {
        parts.push("UNDER FIRE".into());
    }
    if coming > 0 {
        parts.push(format!("{coming} TORPEDO{} INCOMING", if coming == 1 { "" } else { "ES" }));
    }
    if lock && parts.is_empty() {
        parts.push("LOCKED ON".into());
    }
    let s = parts.join("  |  ");
    // red when shot at, amber for a lock alone; blinking
    let colour = if fired || coming > 0 { RED } else { AMBER };
    let on = !s.is_empty() && (time.elapsed_secs() * 2.5).fract() < 0.65;
    let (ref mut tx, ref mut tc) = *text;
    if tx.0 != s {
        tx.0 = s.clone();
    }
    let c = if on { colour } else { colour.with_alpha(0.35) };
    if tc.0 != c {
        tc.0 = c;
    }
    // the bar: shown with anything to say, its frame the warning's colour
    let (ref mut rnode, ref mut rborder) = *row;
    let want = if s.is_empty() { Display::None } else { Display::Flex };
    if rnode.display != want {
        rnode.display = want;
    }
    **rborder = BorderColor::all(colour);
    let (ref mut vis, ref mut img) = *icon;
    let want = if s.is_empty() { Visibility::Hidden } else { Visibility::Inherited };
    if **vis != want {
        **vis = want;
    }
    if img.color != c {
        img.color = c;
    }
}
