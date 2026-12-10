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

/// customs try a scan of a ship coming within this of the station, m;
/// another chance once it has been this far off
pub const CUSTOMS_RANGE: f64 = 10_000.0;
const CUSTOMS_RESET: f64 = 25_000.0;
/// the station's defence force comes for the player fighting within this
/// of it, m (a ship leaving can still be caught before it jumps, well out)
pub const DEFENCE_RANGE: f64 = 15_000.0;
/// customs take this long to scan a ship, s
const CUSTOMS_SECS: f64 = 6.0;

/// How likely the customs are to scan a ship whose owner the player
/// stands at `s` with: a third or so at nothing, less the better liked,
/// never none.
pub fn customs_chance(s: f32) -> f64 {
    (0.35 - s as f64 / 250.0).clamp(0.08, 0.6)
}

/// The station's customs: a ship coming in may be scanned (by the
/// station's standing with the player, while it has a defence force out);
/// contraband found, the force comes for it.
pub fn customs(clock: Res<SimClock>, mut ship: ResMut<Ship>, mut fleet: ResMut<Fleet>, model: Res<crate::world::SystemModel>, mut msg: ResMut<Message>, mut seed: Local<u64>) {
    let t = clock.t;
    // (wanted here while the defence force is after you)
    let roused = fleet.defence_roused(t);
    if roused {
        ship.wanted = Some(model.index);
    } else if ship.wanted.is_some() {
        ship.wanted = None;
    }
    let Some(hub) = model.hub else { return };
    if ship.docked || ship.wrecked.is_some() {
        ship.customs_rolled = false;
        ship.customs_due = None;
        return;
    }
    let st = model.station_info(hub);
    let owner = crate::factions::station_owner(st);
    let d = (model.station_frame(hub, t).0 - ship.pos).length();
    if d > CUSTOMS_RESET {
        ship.customs_rolled = false;
    }
    *seed = seed.wrapping_add(1);
    let mut rng = Rng::new((t * 977.0) as u64 ^ *seed ^ 0xC057);
    if !ship.customs_rolled && d < CUSTOMS_RANGE && fleet.defence_here() {
        ship.customs_rolled = true;
        let s = owner.map_or(0.0, |f| ship.standing[f as usize]);
        if rng.f64() < customs_chance(s) {
            ship.customs_due = Some(t + CUSTOMS_SECS);
            msg.show(format!("{} customs are scanning your ship...", st.name));
        }
    }
    let Some(due) = ship.customs_due else { return };
    if t < due {
        return;
    }
    ship.customs_due = None;
    // (your jammer may foil it)
    if rng.f64() < modules::jam_chance(ship.fit.mk(Kind::Jammer)) {
        msg.show(format!("{} customs' scan failed: your jammer held it off.", st.name));
        return;
    }
    let found: Vec<String> = (0..crate::market::N_GOODS).filter(|&g| ship.cargo[g] > 0 && crate::market::illegal(owner, g)).map(|g| format!("{} t {}", ship.cargo[g], crate::market::GOODS[g])).collect();
    if found.is_empty() {
        msg.show(format!("{} customs: scanned, nothing outlawed aboard. Fly safe.", st.name));
        return;
    }
    crate::factions::on_attack(&mut ship.standing, owner);
    fleet.rouse_defence(t, &format!("{} customs found contraband aboard ({}).", st.name, found.join(", ")));
}

/// The player fighting near the station (`at`, where its shot landed):
/// its defence force comes for it.
/// (A pirate fired on is fair game, unless it is the station's own.)
pub fn misbehaving(fleet: &mut Fleet, model: &crate::world::SystemModel, at: bevy::math::DVec3, t: f64, target: u32) {
    let Some(hub) = model.hub else { return };
    if let Some(n) = fleet.npc(target) {
        let owner = crate::factions::station_owner(model.station_info(hub));
        if n.raider && n.faction != owner {
            return;
        }
    }
    if (model.station_frame(hub, t).0 - at).length() > DEFENCE_RANGE {
        return;
    }
    // (already on their way: no more said)
    if fleet.defence_roused(t) {
        return;
    }
    let name = model.bodies[hub].name.clone();
    fleet.rouse_defence(t, &format!("You opened fire near {name}."));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Customs scan more often the worse the player stands, but never
    /// never, nor always.
    #[test]
    fn customs_chance_by_standing() {
        assert!(customs_chance(-100.0) > customs_chance(0.0));
        assert!(customs_chance(0.0) > customs_chance(50.0));
        assert!(customs_chance(100.0) >= 0.08);
        assert!(customs_chance(-100.0) <= 0.6);
    }
}
