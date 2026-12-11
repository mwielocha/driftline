//! A ship's systems and the damage they take.
//!
//! Every module fitted is a system with its own durability, 0 to 100%:
//! the internal ones (engines, thrusters, the targeting computer, the
//! autopilot, the jump drive) inside the hull, and the external ones
//! (each drone, each missile bay, each point defence turret, the railgun)
//! in their ports. A hit lands somewhere on the ship: on an external
//! system, which takes most of it (the rest goes to the hull); or on the
//! hull, which takes it all, with a chance of an internal system behind
//! it being hurt too. A damaged system may fail when used (a drone
//! doesn't launch, a missile hangs on its rail, the autopilot drops out),
//! the more likely the worse it is; at 0% it can't be used at all.
//! Stations repair them (the shipyard's Upgrades tab), for the damaged
//! share of a new one's price.

use crate::modules::Kind;
use crate::ships::{CLASSES, Design};
use bevy::math::DVec3;
use std::collections::BTreeMap;

/// One system: its kind, and which of them (drones, bays and turrets
/// count from 0; the rest are always 0).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub struct Sys {
    pub kind: Kind,
    pub i: u8,
}

impl Sys {
    pub fn new(kind: Kind, i: usize) -> Sys {
        Sys { kind, i: i as u8 }
    }

    /// a part of its own out on the ship (in a port, the engines at the
    /// stern, the thruster quads), or inside the hull
    pub fn external(self) -> bool {
        !matches!(self.kind, Kind::Targeting | Kind::Autopilot | Kind::JumpDrive)
    }

    /// a weapon (what point defence aimed at weapons goes for)
    pub fn weapon(self) -> bool {
        matches!(self.kind, Kind::MissileBay | Kind::Pds | Kind::Railgun)
    }

    /// the engines or thrusters (what point defence aimed at the engines
    /// goes for)
    pub fn drive(self) -> bool {
        matches!(self.kind, Kind::Engines | Kind::Thrusters)
    }

    /// what it is called, e.g. "Missile bay 2"
    pub fn name(self) -> String {
        let n = self.i + 1;
        match self.kind {
            Kind::Engines => "Engines".into(),
            Kind::Thrusters => "Thrusters".into(),
            Kind::Targeting => "Targeting computer".into(),
            Kind::Autopilot => "Navigation computer".into(),
            Kind::JumpDrive => "Jump drive".into(),
            Kind::Drone => format!("Drone {n}"),
            Kind::MissileBay => format!("Missile bay {n}"),
            Kind::Pds => format!("Point defence {n}"),
            Kind::Railgun => format!("Railgun {n}"),
            Kind::FuelPump => "Fuel pump".into(),
            Kind::FuelTank => format!("Fuel tank {n}"),
            Kind::Scanner => "Scanner".into(),
            Kind::Jammer => "Signal jammer".into(),
        }
    }
}

/// how many damage points take a system from whole to nothing: a direct
/// hit by a Wyvern Mk2 wrecks a rack or a turret
pub const SYS_POINTS: f64 = 40.0;
/// how much harder a point defence round hits the system it strikes than
/// its hull damage says: they are for chewing up racks, turrets and
/// engines, not hulls
pub const GUN_SYS_K: f64 = 12.0;
/// how near a hit must land to an external system to strike it, m (the
/// engines: their clusters' size)
const EXT_REACH: f64 = 1.8;
/// of a hit on an external system, the share it takes (the rest goes to
/// the hull)
const EXT_SHARE: f64 = 0.65;

/// Each system's durability, 0 to 1 (one not listed is whole).
#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
pub struct Health(BTreeMap<Sys, f32>);

impl Health {
    pub fn get(&self, s: Sys) -> f32 {
        self.0.get(&s).copied().unwrap_or(1.0)
    }

    pub fn of(&self, kind: Kind, i: usize) -> f32 {
        self.get(Sys::new(kind, i))
    }

    /// take `points` of damage: what is left
    pub fn damage(&mut self, s: Sys, points: f64) -> f32 {
        let h = (self.get(s) - (points / SYS_POINTS) as f32).max(0.0);
        self.0.insert(s, h);
        h
    }

    pub fn repair(&mut self, s: Sys) {
        self.0.remove(&s);
    }

    /// Systems renumbered or gone (one of several sold, a refit): a
    /// fresh start for those of `kind`.
    pub fn forget(&mut self, kind: Kind) {
        self.0.retain(|s, _| s.kind != kind);
    }

    /// Only the systems fitted kept (one sold goes; one bought in its
    /// place is new).
    pub fn trim(&mut self, fitted: &[Sys]) {
        self.0.retain(|s, _| fitted.contains(s));
    }
}

/// What a ship has fitted, as counts: for the player's from its fit, for
/// the traffic's from its arms.
#[derive(Clone, Copy, Default, Debug)]
pub struct Fitted {
    pub targeting: bool,
    pub autopilot: bool,
    pub jump: bool,
    pub drones: usize,
    pub bays: usize,
    pub turrets: usize,
    pub rails: usize,
    /// what sits in which external slot
    pub slots: crate::modules::Slots,
}

impl Fitted {
    pub fn of_fit(fit: &crate::modules::Fit) -> Fitted {
        Fitted {
            targeting: fit.has(Kind::Targeting),
            autopilot: fit.has(Kind::Autopilot),
            jump: fit.has(Kind::JumpDrive),
            drones: fit.mk(Kind::Drone) as usize,
            bays: fit.mk(Kind::MissileBay) as usize,
            turrets: fit.mk(Kind::Pds) as usize,
            rails: fit.mk(Kind::Railgun) as usize,
            slots: *fit.slots(),
        }
    }

    pub fn of_arms(a: &crate::npc::Arms) -> Fitted {
        Fitted { targeting: true, autopilot: true, jump: true, drones: 0, bays: a.bays as usize, turrets: a.turrets.len(), rails: (a.railgun > 0) as usize, slots: a.slots() }
    }

    /// every system, the internal ones first
    pub fn systems(&self) -> Vec<Sys> {
        let mut v = vec![Sys::new(Kind::Engines, 0), Sys::new(Kind::Thrusters, 0)];
        for (has, k) in [(self.targeting, Kind::Targeting), (self.autopilot, Kind::Autopilot), (self.jump, Kind::JumpDrive)] {
            if has {
                v.push(Sys::new(k, 0));
            }
        }
        v.extend((0..self.drones).map(|i| Sys::new(Kind::Drone, i)));
        v.extend((0..self.bays).map(|i| Sys::new(Kind::MissileBay, i)));
        v.extend((0..self.turrets).map(|i| Sys::new(Kind::Pds, i)));
        v.extend((0..self.rails).map(|i| Sys::new(Kind::Railgun, i)));
        v
    }

    /// Where the external systems sit on ship class `class` (ship frame),
    /// and how near a hit must land to strike each (a system may be in
    /// several places: the thruster quads at the bow and the stern).
    pub fn external_at(&self, class: usize) -> Vec<(Sys, DVec3, f64)> {
        let Design::Modular(f) = &CLASSES[class].design;
        let lay = f.layout();
        let mut v: Vec<(Sys, DVec3, f64)> = Vec::new();
        // the engines' bells at the stern
        let bells = (lay.cluster_ring + lay.bell_r) as f64;
        v.push((Sys::new(Kind::Engines, 0), DVec3::Z * (lay.prop_end + lay.bell_len * 0.5) as f64, bells.max(EXT_REACH)));
        // the thruster blocks: round the retro ring, and the side
        // thrusters' ring
        let r = f.cabin_r as f64 * 1.1;
        for (z, rr) in [(((lay.cabin_end + lay.retro_end) * 0.5) as f64, r), (((lay.ports_to + lay.capsule_end) * 0.5) as f64, r)] {
            for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                v.push((Sys::new(Kind::Thrusters, 0), DVec3::new(x * rr, y * rr, z), 1.2));
            }
        }
        let s = &self.slots;
        for i in 0..self.drones {
            v.push((Sys::new(Kind::Drone, i), crate::drone::mount(class, s.of(Kind::Drone, i)).0.as_dvec3(), EXT_REACH));
        }
        for b in 0..self.bays {
            v.push((Sys::new(Kind::MissileBay, b), crate::ship_model::bay_pod(f, s.of(Kind::MissileBay, b)).0.as_dvec3(), EXT_REACH));
        }
        for p in 0..self.turrets {
            v.push((Sys::new(Kind::Pds, p), crate::ship_model::turret_mount(f, s.of(Kind::Pds, p)).0.as_dvec3(), EXT_REACH));
        }
        for (i, mk) in s.marks(Kind::Railgun).enumerate() {
            v.push((Sys::new(Kind::Railgun, i), crate::ship_model::railgun_mount(f, s.of(Kind::Railgun, i), mk).0.as_dvec3(), EXT_REACH));
        }
        v
    }
}

/// What a hit did: the points the hull takes, and the systems hurt (with
/// what is left of each).
pub struct HitResult {
    pub hull_points: f64,
    pub hurt: Vec<(Sys, f32)>,
}

/// A hit of `points` landing at `local` (ship frame) on a ship of class
/// `class` fitted as `fitted`: on an external system if it lands by one
/// (that system takes most of it), else on the hull (and, by chance, an
/// internal system behind it). `sys_k` multiplies what the systems take
/// (point defence rounds, small against a hull, chew up what they strike:
/// `GUN_SYS_K`). `roll` is a random number 0..1, `pick` another.
#[allow(clippy::too_many_arguments)]
pub fn hit(health: &mut Health, class: usize, fitted: &Fitted, local: DVec3, points: f64, sys_k: f64, roll: f64, pick: f64) -> HitResult {
    let near = fitted
        .external_at(class)
        .into_iter()
        .map(|(s, at, reach)| (s, (at - local).length() / reach))
        .filter(|(_, d)| *d < 1.0)
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    if let Some((s, _)) = near {
        let left = health.damage(s, points * EXT_SHARE * sys_k);
        return HitResult { hull_points: points * (1.0 - EXT_SHARE), hurt: vec![(s, left)] };
    }
    // through the hull: the bigger the hit, the likelier something
    // inside is hurt
    let inside: Vec<Sys> = fitted.systems().into_iter().filter(|s| !s.external()).collect();
    let chance = (points / SYS_POINTS).min(0.85);
    let mut hurt = Vec::new();
    if roll < chance && !inside.is_empty() {
        let s = inside[((pick * inside.len() as f64) as usize).min(inside.len() - 1)];
        let left = health.damage(s, points * sys_k * (0.4 + 0.6 * roll / chance.max(1e-6)) * 0.6);
        hurt.push((s, left));
    }
    HitResult { hull_points: points, hurt }
}

/// A random number, 0..1 (for the chances things go wrong: no need to
/// replay them).
pub fn roll() -> f64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static STATE: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);
    let mut z = STATE.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// Does a use of a system at durability `h` fail (`roll` random 0..1)?
/// Never when whole, always at 0, and in between likelier the worse it
/// is: at 50%, about one in four.
pub fn fails(h: f32, roll: f64) -> bool {
    if h <= 0.0 {
        return true;
    }
    roll < ((1.0 - h as f64).powf(1.5) * 0.7)
}

/// The chance, over `dt` real seconds, that a system running all the
/// while (the autopilot, say) at durability `h` drops out: at 50%, about
/// once a minute.
pub fn drops_out(h: f32, dt: f64, roll: f64) -> bool {
    if h <= 0.0 {
        return true;
    }
    let rate = (1.0 - h as f64).powi(2) * 0.07;
    roll < rate * dt
}

/// The player's systems that run all the while, damaged, dropping out
/// now and then (by real time): the main engine and the thrusters cut out
/// for a few seconds; the autopilot (flying, facing, matching, holding,
/// intercepting) fails to engage, or lets go; the targeting computer loses
/// its lock.
pub fn running(time: bevy::prelude::Res<bevy::prelude::Time>, mut ship: bevy::prelude::ResMut<crate::player::Ship>, mut msg: bevy::prelude::ResMut<crate::player::Message>, mut was_flying: bevy::prelude::Local<bool>) {
    let dt = time.delta_secs();
    if ship.wrecked.is_some() || ship.docked {
        *was_flying = false;
        return;
    }
    let fitted = ship.fitted().systems();
    ship.health.trim(&fitted);
    ship.engine_cut = (ship.engine_cut - dt).max(0.0);
    ship.rcs_cut = (ship.rcs_cut - dt).max(0.0);
    let dt = dt as f64;
    let h = |ship: &crate::player::Ship, k: Kind| ship.health.of(k, 0);
    // the main engine, while burning
    let e = h(&ship, Kind::Engines);
    if ship.thrust != 0.0 && ship.engine_cut <= 0.0 && e > 0.0 && drops_out(e, dt, roll()) {
        ship.engine_cut = 1.5 + 2.5 * roll() as f32;
        msg.show(format!("The main engine cut out ({:.0}%)!", e * 100.0));
    }
    // the thrusters, while turning
    let r = h(&ship, Kind::Thrusters);
    if ship.spin.length() > 0.02 && ship.rcs_cut <= 0.0 && r > 0.0 && drops_out(r, dt, roll()) {
        ship.rcs_cut = 1.0 + 2.0 * roll() as f32;
        msg.show(format!("The thrusters cut out ({:.0}%)!", r * 100.0));
    }
    // the autopilot, in any of its modes
    let flying = ship.autopilot.is_some() || ship.intercept.is_some() || ship.hold.is_some() || ship.face || ship.face_away || ship.reverse.is_some();
    if flying && ship.fit.has(Kind::Autopilot) {
        let a = h(&ship, Kind::Autopilot);
        let failed = if !*was_flying { fails(a, roll()) } else { drops_out(a, dt, roll()) };
        if failed {
            ship.autopilot = None;
            ship.intercept = None;
            ship.hold = None;
            ship.face = false;
            ship.face_away = false;
            ship.reverse = None;
            ship.thrust = 0.0;
            msg.show(if a <= 0.0 {
                "The navigation computer is wrecked: it won't engage.".to_string()
            } else if !*was_flying {
                format!("The navigation computer failed to engage ({:.0}%).", a * 100.0)
            } else {
                format!("The navigation computer dropped out ({:.0}%)!", a * 100.0)
            });
        }
    }
    *was_flying = ship.autopilot.is_some() || ship.intercept.is_some() || ship.hold.is_some() || ship.face || ship.face_away || ship.reverse.is_some();
    // the lock, held
    let tg = h(&ship, Kind::Targeting);
    if ship.lock.is_some() && tg < 1.0 && drops_out(tg, dt, roll()) {
        ship.lock = None;
        msg.show(format!("The targeting computer lost its lock ({:.0}%)!", tg * 100.0));
    }
}

/// What a new one of system `s` costs, as fitted (its mark).
pub fn new_price(fit: &crate::modules::Fit, s: Sys) -> i64 {
    let mk = match s.kind {
        Kind::Pds | Kind::MissileBay => fit.marks(s.kind).get(s.i as usize).copied().unwrap_or(1),
        Kind::Drone => 1,
        k => fit.mk(k).max(1),
    };
    crate::modules::MODULES.iter().find(|m| m.kind == s.kind && m.mk == mk).map_or(0, |m| m.price)
}

/// What mending system `s` at durability `h` costs: the damaged share of
/// a new one, cr.
pub fn repair_cost(fit: &crate::modules::Fit, s: Sys, h: f32) -> i64 {
    ((1.0 - h.clamp(0.0, 1.0) as f64) * new_price(fit, s) as f64).round() as i64
}

/// A colour from green (whole) through amber to red (wrecked).
pub fn colour(h: f32) -> bevy::color::Color {
    let h = h.clamp(0.0, 1.0);
    if h > 0.5 {
        let k = (h - 0.5) * 2.0;
        bevy::color::Color::srgb(1.0 - 0.45 * k, 0.8 + 0.2 * k, 0.4 + 0.25 * k)
    } else {
        let k = h * 2.0;
        bevy::color::Color::srgb(1.0, 0.3 + 0.5 * k, 0.25 + 0.15 * k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_land_where_they_land() {
        let class = crate::ships::CLASSES.iter().position(|c| c.name == "Lancer").unwrap();
        let f = Fitted { targeting: true, autopilot: true, jump: true, drones: 1, bays: 1, turrets: 2, rails: 1, slots: crate::modules::Slots::standard(1, 1, &[1, 1], 1) };
        let mut h = Health::default();
        // on the bay
        let bay = f.external_at(class).into_iter().find(|(s, ..)| s.kind == Kind::MissileBay).unwrap().1;
        let r = hit(&mut h, class, &f, bay, 30.0, 1.0, 0.5, 0.5);
        assert_eq!(r.hurt.len(), 1);
        assert_eq!(r.hurt[0].0.kind, Kind::MissileBay);
        assert!(r.hull_points < 30.0);
        assert!(h.of(Kind::MissileBay, 0) < 1.0);
        // on the engines
        let eng = f.external_at(class).into_iter().find(|(s, ..)| s.kind == Kind::Engines).unwrap().1;
        let r = hit(&mut h, class, &f, eng, 30.0, 1.0, 0.5, 0.5);
        assert_eq!(r.hurt[0].0.kind, Kind::Engines);
        // on the hull, on top of the reactor, away from any part: the
        // hull takes it all
        let lay = crate::ships::CLASSES[class].spec().layout();
        let mid = DVec3::new(0.0, lay.half_width as f64, ((lay.spine_end + lay.reactor_end) * 0.5) as f64);
        let r = hit(&mut h, class, &f, mid, 30.0, 1.0, 0.99, 0.5);
        assert_eq!(r.hull_points, 30.0);
        assert!(r.hurt.is_empty());
        // wrecked: never works; whole: always
        assert!(fails(0.0, 0.99));
        assert!(!fails(1.0, 0.0));
    }
}

