//! Scanning: a scanner (an internal upgrade, its dish on the cabin's
//! side) reads a ship's cargo and where it is bound. The player starts a
//! scan from the Target window (or /): it takes a while, the ship kept in
//! the scanner's reach meanwhile, and a jammer aboard the other ship may
//! make it fail. What a scan learns holds until the ship next docks.

use crate::modules::{self, Kind};
use crate::npc::Fleet;
use crate::player::{Message, Ship, SimClock};
use crate::rng::Rng;
use bevy::prelude::*;

/// Begin scanning ship `id`: what to say.
pub fn start(ship: &mut Ship, fleet: &Fleet, id: u32, t: f64) -> String {
    let mk = ship.fit.mk(Kind::Scanner);
    let Some(n) = fleet.npc(id) else { return "Target a ship to scan it.".into() };
    if mk == 0 {
        return "No scanner fitted: a shipyard sells them.".into();
    }
    if ship.health.of(Kind::Scanner, 0) <= 0.0 {
        return "The scanner is wrecked.".into();
    }
    let Some((p, ..)) = fleet.state(id) else { return format!("{} is not in reach.", n.name) };
    let range = modules::scan_range(mk);
    let d = (p - ship.pos).length();
    if d > range {
        return format!("{} is {} off: the scanner reaches {}.", n.name, crate::hud::fmt_dist(d), crate::hud::fmt_dist(range));
    }
    if ship.scan.is_some_and(|s| s.0 == id) {
        ship.scan = None;
        return format!("Scan of {} called off.", n.name);
    }
    let secs = modules::scan_secs(mk);
    ship.scan = Some((id, t, t + secs));
    format!("Scanning {}: {secs:.0} s.", n.name)
}

/// How far a scan of ship `id` has gone, 0..1, if one is going on.
pub fn progress(ship: &Ship, id: u32, t: f64) -> Option<f64> {
    let (sid, from, to) = ship.scan?;
    (sid == id).then(|| ((t - from) / (to - from).max(1e-6)).clamp(0.0, 1.0))
}

/// The scan going on: the ship kept in reach, done when its time is up
/// (unless its jammer foils it).
pub fn scanning(keys: Res<ButtonInput<KeyCode>>, clock: Res<SimClock>, mut ship: ResMut<Ship>, mut fleet: ResMut<Fleet>, mut msg: ResMut<Message>, mut seed: Local<u64>) {
    let t = clock.t;
    // (/: scan the targeted ship, or call the scan off)
    if keys.just_pressed(KeyCode::Slash) {
        let s = match ship.target_ship {
            Some(id) => start(&mut ship, &fleet, id, t),
            None => "Target a ship to scan it.".to_string(),
        };
        msg.show(s);
    }
    let Some((id, _, done)) = ship.scan else { return };
    let mk = ship.fit.mk(Kind::Scanner);
    let name = fleet.npc(id).map_or("the ship".to_string(), |n| n.name.clone());
    let Some((p, ..)) = fleet.state(id) else {
        ship.scan = None;
        msg.show(format!("Scan of {name} lost: it is gone."));
        return;
    };
    if mk == 0 || (p - ship.pos).length() > modules::scan_range(mk) {
        ship.scan = None;
        msg.show(format!("Scan of {name} lost: out of the scanner's reach."));
        return;
    }
    if t < done {
        return;
    }
    ship.scan = None;
    *seed = seed.wrapping_add(1);
    let mut rng = Rng::new((t * 1000.0) as u64 ^ *seed ^ id as u64);
    let jam = fleet.npc(id).map_or(0, |n| n.arms.jammer);
    if rng.f64() < modules::jam_chance(jam) {
        msg.show(format!("Scan of {name} failed: its signals are jammed. Try again."));
        return;
    }
    if let Some(n) = fleet.npc_mut(id) {
        n.scanned = true;
    }
    let goods: Vec<String> = fleet.npc(id).map_or(Vec::new(), |n| (0..crate::market::N_GOODS).filter(|&g| n.cargo[g] > 0).map(|g| format!("{} t {}", n.cargo[g], crate::market::GOODS[g])).collect());
    msg.show(format!("Scan of {name} done: {}.", if goods.is_empty() { "its hold empty".to_string() } else { goods.join(", ") }));
}
