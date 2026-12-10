//! Cargo overboard: a ship (the player's, or one of the traffic) letting
//! its cargo go, by the tonne, a good at a time, or all of it.
//!
//! A freighter's containers come off its racks, the last loaded first,
//! and drift clear of the rod; a container holds up to `CONTAINER_T` t,
//! and a good's tonnes are shared out among as few as take them (14 t in
//! three: 5, 5 and 4). A small ship (no racks) puts its cargo out of the
//! hull as 1 t crates. Either kind drifts, to be fetched by a drone; all
//! of it goes with the system when the player leaves it.
//!
//! A ship of the traffic attacked unprovoked (raiders after it, or the
//! player) weighs up its attacker's firepower against its own: the more
//! outgunned, the likelier it lets all its cargo go, at once and again as
//! its hull fails; one running from raiders closing in may let it go to
//! run lighter. A ship that has let all its cargo go is let be by the
//! raiders after it: they go for the cargo instead (only raiders: not
//! ships settling a grudge, nor the station's defence). Firing on a ship
//! that has let its cargo go costs standing with its owners.

use crate::market::{GOODS, N_GOODS};
use crate::npc::Fleet;
use crate::player::{Message, Ship, SimClock};
use crate::rng::Rng;
use crate::ships::{CLASSES, CONTAINER_T};
use crate::weapons::Fx;
use bevy::math::{DQuat, DVec3};
use bevy::prelude::*;

/// Why a ship lets its cargo go.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why {
    /// by hand (the player's)
    Hand,
    /// outgunned
    Threat,
    /// to run the lighter from raiders closing in
    Lighten,
}

/// One ship's cargo going overboard: the player's (`who` None) or ship
/// `who`'s; `take` the tonnes of each good.
pub struct Order {
    pub who: Option<u32>,
    pub take: [u32; N_GOODS],
    pub why: Why,
}

/// The cargo to go overboard this frame.
#[derive(Resource, Default)]
pub struct Queue(pub Vec<Order>);

impl Queue {
    /// all of the player's cargo
    pub fn all(&mut self, ship: &Ship) {
        self.0.push(Order { who: None, take: ship.cargo, why: Why::Hand });
    }
    /// `n` t of good `g` of the player's
    pub fn some(&mut self, g: usize, n: u32) {
        let mut take = [0; N_GOODS];
        take[g] = n;
        self.0.push(Order { who: None, take, why: Why::Hand });
    }
}

/// How much firepower a ship carries: its turrets (by mark), its missile
/// bays and the missiles in them, its railgun (by mark).
pub fn threat(turrets: &[u8], bays: u32, missiles: u32, railgun: u8) -> f64 {
    turrets.iter().map(|&m| m as f64).sum::<f64>() + bays as f64 * 2.0 + missiles as f64 * 0.3 + railgun as f64 * 3.0
}

/// the player's ship's firepower
pub fn player_threat(ship: &Ship) -> f64 {
    use crate::modules::Kind;
    threat(ship.fit.marks(Kind::Pds), crate::weapons::bays(ship) as u32, crate::weapons::total(ship) as u32, ship.fit.marks(Kind::Railgun).iter().copied().max().unwrap_or(0))
}

/// How likely a ship of firepower `own` lets its cargo go to an attacker
/// of `attacker`: about even when they're matched, nearly sure the more
/// outgunned, hardly ever the better armed.
pub fn give_up_chance(attacker: f64, own: f64) -> f64 {
    (0.5 + (attacker - own) / (attacker + own + 1.0)).clamp(0.0, 0.95)
}

/// The pieces `take` goes overboard in, (good, t) each: in containers of
/// up to `CONTAINER_T` t, as few as take a good, its tonnes shared out
/// among them (with `racks`), or crates of a tonne.
pub fn split(racks: bool, take: &[u32; N_GOODS]) -> Vec<(usize, u32)> {
    let mut v = Vec::new();
    for (g, &t) in take.iter().enumerate() {
        if t == 0 {
            continue;
        }
        if racks {
            let k = t.div_ceil(CONTAINER_T);
            v.extend((0..k).map(|i| (g, t / k + u32::from(i < t % k))));
        } else {
            v.extend((0..t).map(|_| (g, 1)));
        }
    }
    v
}

/// `n` t picked from `cargo` at random, a tonne at a time (each good as
/// likely as it is plentiful).
pub fn sample(cargo: &[u32; N_GOODS], n: u32, rng: &mut Rng) -> [u32; N_GOODS] {
    let mut left = *cargo;
    let mut take = [0; N_GOODS];
    for _ in 0..n {
        let total: u32 = left.iter().sum();
        if total == 0 {
            break;
        }
        let mut pick = rng.int(0, total as i64 - 1) as u32;
        for g in 0..N_GOODS {
            if pick < left[g] {
                left[g] -= 1;
                take[g] += 1;
                break;
            }
            pick -= left[g];
        }
    }
    take
}

/// Put `crates` adrift from a ship of class `class` (at `pos`, moving at
/// `vel`, turned `rot`) that had `load` t aboard: a freighter's off its
/// racks (the last loaded first, from where they sat), a small ship's out
/// of its hull; `wreck`: from a ship broken up (from anywhere along it,
/// faster, tumbling).
#[allow(clippy::too_many_arguments)]
pub fn overboard(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, rng: &mut Rng, class: usize, load: u32, crates: &[(usize, u32)], pos: DVec3, vel: DVec3, rot: DQuat, t: f64, wreck: bool) {
    let c = &CLASSES[class];
    let racks = c.spec().containers() > 0;
    let gone: u32 = crates.iter().map(|k| k.1).sum();
    let jitter = |rng: &mut Rng, k: f64| DVec3::new(rng.range(-k, k), rng.range(-k, k), rng.range(-k, k));
    if racks {
        let slots = crate::ship_model::rack_slots(class);
        if slots.is_empty() {
            return;
        }
        let before = c.containers_loaded(load).min(slots.len());
        let after = c.containers_loaded(load.saturating_sub(gone)).min(before);
        // (the containers off the racks, the last loaded first; any more
        // than came off, from beside those left)
        let freed: Vec<usize> = (after..before).rev().collect();
        for (i, &(good, tons)) in crates.iter().enumerate() {
            let (slot, extra) = if wreck {
                (rng.int(0, before.max(1) as i64 - 1) as usize, 0)
            } else {
                match freed.get(i) {
                    Some(&k) => (k, 0),
                    None => (rng.int(0, before.max(1) as i64 - 1) as usize, 1 + i - freed.len()),
                }
            };
            let (at, q, colour) = slots[slot.min(slots.len() - 1)];
            let out = DVec3::new(at.x as f64, at.y as f64, 0.0).normalize_or(DVec3::X);
            let local = at.as_dvec3() + out * (crate::ships::CONTAINER_W as f64 + 0.3) * extra as f64;
            let (speed, tumble) = if wreck { (rng.range(3.0, 14.0), 0.6) } else { (rng.range(2.0, 6.0), 0.08) };
            let v = vel + rot * (out * speed + jitter(rng, if wreck { 2.0 } else { 0.3 }));
            let r = if wreck { rot * DQuat::from_euler(EulerRot::XYZ, rng.range(0.0, 6.3), rng.range(0.0, 6.3), rng.range(0.0, 6.3)) } else { rot * q.as_dquat() };
            let spin = jitter(rng, tumble);
            crate::weapons::spawn_crate(commands, meshes, materials, images, rng, good, tons, false, colour, pos + rot * local, v, r, spin, t);
        }
    } else {
        // out of the hull, round it, anywhere along it
        for &(good, tons) in crates {
            let (z, r) = c.spheres[rng.int(0, c.spheres.len() as i64 - 1) as usize];
            let a = rng.range(0.0, std::f64::consts::TAU);
            let out = DVec3::new(a.cos(), a.sin(), 0.0);
            let local = out * (r as f64 + 0.8) + DVec3::Z * z;
            let speed = if wreck { rng.range(3.0, 10.0) } else { rng.range(1.5, 4.0) };
            let v = vel + rot * (out * speed + jitter(rng, 0.4));
            let turn = rot * DQuat::from_euler(EulerRot::XYZ, rng.range(0.0, 6.3), rng.range(0.0, 6.3), rng.range(0.0, 6.3));
            let spin = jitter(rng, if wreck { 0.8 } else { 0.4 });
            let colour = rng.int(0, 5) as usize;
            crate::weapons::spawn_crate(commands, meshes, materials, images, rng, good, tons, true, colour, pos + rot * local, v, turn, spin, t);
        }
    }
}

/// "4 t of ore and 2 t of food"
pub fn list(take: &[u32; N_GOODS]) -> String {
    let parts: Vec<String> = take.iter().enumerate().filter(|(_, n)| **n > 0).map(|(g, n)| format!("{n} t of {}", GOODS[g].to_lowercase())).collect();
    match parts.len() {
        0 => "nothing".into(),
        1 => parts[0].clone(),
        n => format!("{} and {}", parts[..n - 1].join(", "), parts[n - 1]),
    }
}

/// Let the cargo asked for go: the player's (by hand) and the traffic's
/// (outgunned, or to run lighter); the raiders after a ship that let it
/// all go after the cargo instead.
#[allow(clippy::too_many_arguments)]
pub fn run(mut fx: Fx, clock: Res<SimClock>, model: Res<crate::world::SystemModel>, mut ship: ResMut<Ship>, mut fleet: ResMut<Fleet>, mut queue: ResMut<Queue>, mut msg: ResMut<Message>, mut rng: Local<Option<Rng>>) {
    let t = clock.t;
    let rng = rng.get_or_insert_with(|| Rng::new(0x7E77_150E));
    let mut orders = std::mem::take(&mut queue.0);
    orders.extend(fleet.jettisons.drain(..).map(|(id, why)| Order { who: Some(id), take: [u32::MAX; N_GOODS], why }));
    for o in orders {
        let Fx { commands, meshes, materials, images, .. } = &mut fx;
        match o.who {
            None => {
                if ship.docked {
                    msg.show("Docked: undock to jettison cargo (or sell it here).");
                    continue;
                }
                let mut take = [0; N_GOODS];
                for g in 0..N_GOODS {
                    take[g] = o.take[g].min(ship.cargo[g]);
                }
                if take.iter().sum::<u32>() == 0 {
                    continue;
                }
                let load = ship.cargo_used();
                for (g, &n) in take.iter().enumerate() {
                    ship.take_out(g, n);
                }
                let racks = CLASSES[ship.class].spec().containers() > 0;
                let crates = split(racks, &take);
                overboard(commands, meshes, materials, images, rng, ship.class, load, &crates, ship.pos, ship.vel, ship.rot, t, false);
                let pieces = if racks { format!("{} container{}", crates.len(), if crates.len() == 1 { "" } else { "s" }) } else { format!("{} crate{}", crates.len(), if crates.len() == 1 { "" } else { "s" }) };
                msg.show(format!("Jettisoned {} ({pieces}).", list(&take)));
                if ship.cargo_used() == 0 {
                    let sp = model.hub.map(|h| model.station_frame(h, t).0);
                    for name in fleet.player_gave_up(t, sp) {
                        msg.show(format!("{name} breaks off: it goes for your cargo instead."));
                    }
                }
            }
            Some(id) => {
                let Some((pos, vel, rot)) = fleet.state(id) else { continue };
                let Some(n) = fleet.npc_mut(id) else { continue };
                let take = n.cargo;
                let load: u32 = take.iter().sum();
                if load == 0 {
                    continue;
                }
                n.cargo = [0; N_GOODS];
                let (class, name) = (n.class, n.name.clone());
                let racks = CLASSES[class].spec().containers() > 0;
                let crates = split(racks, &take);
                overboard(commands, meshes, materials, images, rng, class, load, &crates, pos, vel, rot, t, false);
                if (pos - ship.pos).length() < crate::npc::SENSOR_RANGE {
                    let why = match o.why {
                        Why::Lighten => ", to run the lighter",
                        _ => "",
                    };
                    msg.show(format!("JETTISON: {name} dumps its cargo ({load} t){why}."));
                }
                for raider in fleet.gave_up(id, t) {
                    if (pos - ship.pos).length() < crate::npc::SENSOR_RANGE {
                        msg.show(format!("{raider} breaks off from {name}: it goes for the cargo."));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A good's tonnes go in as few containers as take them, shared out;
    /// crates of a tonne without racks.
    #[test]
    fn loads_are_shared_out() {
        let mut take = [0; N_GOODS];
        take[0] = 14;
        take[2] = 2;
        let c = split(true, &take);
        assert_eq!(c, vec![(0, 5), (0, 5), (0, 4), (2, 2)]);
        assert!(c.iter().all(|k| k.1 <= CONTAINER_T));
        let s = split(false, &take);
        assert_eq!(s.len(), 16);
        assert!(s.iter().all(|k| k.1 == 1));
    }

    /// Outgunned, likelier to give up; never quite sure.
    #[test]
    fn the_outgunned_give_up() {
        assert!(give_up_chance(10.0, 0.0) > 0.9);
        assert!((give_up_chance(5.0, 5.0) - 0.5).abs() < 1e-9);
        assert!(give_up_chance(0.0, 10.0) < 0.05);
        assert!(give_up_chance(100.0, 0.0) <= 0.95);
    }
}
