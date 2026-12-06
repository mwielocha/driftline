//! Ship modules: what a ship is fitted with, all bought (and sold back)
//! in a shipyard's Upgrades tab.
//!
//! Every ship needs engines and attitude thrusters, Mk1 to Mk3: they can
//! only be exchanged for another mark. The rest are optional: without a
//! targeting computer the Target view stays dark, without an autopilot
//! the ship is flown by hand, without a jump drive it stays in its system,
//! and without a mining drone it cannot mine. Modules move across to any
//! ship you change to.

use crate::player::Ship;
use crate::ships::Perf;
use bevy::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Engines,
    Thrusters,
    Targeting,
    Autopilot,
    JumpDrive,
    Drone,
}

const N_KINDS: usize = 6;

impl Kind {
    /// engines and thrusters: every ship has one mark or another
    pub fn required(self) -> bool {
        matches!(self, Kind::Engines | Kind::Thrusters)
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Engines => "engines",
            Kind::Thrusters => "thrusters",
            Kind::Targeting => "targeting computer",
            Kind::Autopilot => "autopilot",
            Kind::JumpDrive => "jump drive",
            Kind::Drone => "mining drone",
        }
    }
}

/// One module the shipyard sells: a kind at a mark (1 for the kinds that
/// come in one mark only).
pub struct Module {
    pub kind: Kind,
    pub mk: u8,
    pub name: &'static str,
    /// cr; the yard buys it back for half
    pub price: i64,
    /// what it does, for the shipyard
    pub about: &'static str,
}

impl Module {
    pub fn resale(&self) -> i64 {
        self.price / 2
    }
}

/// main engine (and retro) thrust by mark
const ENGINE_K: [f64; 3] = [1.0, 1.3, 1.65];
/// attitude thruster torque and side push by mark
const THRUSTER_K: [f64; 3] = [1.0, 1.5, 2.1];

pub const MODULES: [Module; 10] = [
    Module {
        kind: Kind::Engines,
        mk: 1,
        name: "Engines Mk1",
        price: 4_000,
        about: "A single regeneratively cooled bell on a gimballed thrust frame.\nThe standard fit: the thrust every ship's figures are given for.",
    },
    Module {
        kind: Kind::Engines,
        mk: 2,
        name: "Engines Mk2",
        price: 14_000,
        about: "Twin chambers sharing one thrust frame and turbopump.\n30% more thrust from the main engine and the retros.",
    },
    Module {
        kind: Kind::Engines,
        mk: 3,
        name: "Engines Mk3",
        price: 32_000,
        about: "A cluster of three high-pressure chambers.\n65% more thrust from the main engine and the retros.",
    },
    Module {
        kind: Kind::Thrusters,
        mk: 1,
        name: "Thrusters Mk1",
        price: 2_000,
        about: "Attitude thruster quads with a propellant sphere.\nThe standard fit: turning and docking as each ship's figures say.",
    },
    Module {
        kind: Kind::Thrusters,
        mk: 2,
        name: "Thrusters Mk2",
        price: 6_000,
        about: "Doubled quads on longer outriggers.\n50% more turning torque and side push: quicker turns, and docking.",
    },
    Module {
        kind: Kind::Thrusters,
        mk: 3,
        name: "Thrusters Mk3",
        price: 14_000,
        about: "Four quad clusters fed from three tanks.\nTwice the turning torque and side push, and a little more.",
    },
    Module {
        kind: Kind::Targeting,
        mk: 1,
        name: "Targeting computer",
        price: 3_000,
        about: "A tracking telescope on a turret, and the computer behind it.\nIt draws whatever is targeted in the Target view window:\nbodies, the station, other ships, the drone.",
    },
    Module {
        kind: Kind::Autopilot,
        mk: 1,
        name: "Autopilot",
        price: 8_000,
        about: "An inertial platform and flight computer (P).\nIt flies the ship to the planet, moon or station targeted:\nburn, turn round, brake, and orbit or dock on arrival.",
    },
    Module {
        kind: Kind::JumpDrive,
        mk: 1,
        name: "Jump drive",
        price: 15_000,
        about: "A field core in three coils, with its capacitor banks.\nIt takes the ship to another system within range (J),\nending near that system's star. Without one, no jumping.",
    },
    Module {
        kind: Kind::Drone,
        mk: 1,
        name: "Mining drone",
        price: 6_000,
        about: "A small lander that rides on the side of your cabin. In orbit\nround an asteroid, send it down (G): it lands, mines for a couple\nof minutes and flies back with a tonne of ice or iron ore.",
    },
];

/// What a ship is fitted with: a mark per kind, 0 for none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fit([u8; N_KINDS]);

impl Default for Fit {
    /// a new ship: Mk1 engines and thrusters, and nothing more
    fn default() -> Self {
        let mut f = Fit([0; N_KINDS]);
        f.0[Kind::Engines as usize] = 1;
        f.0[Kind::Thrusters as usize] = 1;
        f
    }
}

impl Fit {
    pub fn mk(&self, kind: Kind) -> u8 {
        self.0[kind as usize]
    }

    pub fn has(&self, kind: Kind) -> bool {
        self.mk(kind) > 0
    }

    pub fn set(&mut self, kind: Kind, mk: u8) {
        self.0[kind as usize] = mk;
    }

    /// is module `m` fitted
    pub fn fitted(&self, m: &Module) -> bool {
        self.mk(m.kind) == m.mk
    }

    /// the module of `kind` fitted, if any
    pub fn current(&self, kind: Kind) -> Option<&'static Module> {
        MODULES.iter().find(|m| m.kind == kind && self.fitted(m))
    }

    /// How a ship flies with these engines and thrusters, from how it
    /// flies with the standard Mk1s.
    pub fn apply(&self, p: Perf) -> Perf {
        let e = ENGINE_K[(self.mk(Kind::Engines).max(1) - 1) as usize];
        let t = THRUSTER_K[(self.mk(Kind::Thrusters).max(1) - 1) as usize];
        let ang = p.ang * t;
        Perf { main: p.main * e, retro: p.retro * e, rcs: p.rcs * t, ang, turn_rate: crate::ships::turn_rate(ang, t.sqrt()) }
    }

    /// what is fitted, in a line or two
    pub fn summary(&self) -> String {
        let mut s = format!("engines Mk{}, thrusters Mk{}", self.mk(Kind::Engines), self.mk(Kind::Thrusters));
        for k in [Kind::Targeting, Kind::Autopilot, Kind::JumpDrive, Kind::Drone] {
            if self.has(k) {
                s += ", ";
                s += k.label();
            }
        }
        s
    }
}

/// A HUD button that does nothing without a module of this kind fitted.
#[derive(Component)]
pub struct Needs(pub Kind);

/// Dim the buttons for modules not fitted.
pub fn gate_buttons(mut commands: Commands, ship: Res<Ship>, buttons: Query<(Entity, &Needs, Has<crate::hud_window::Disabled>)>) {
    for (e, needs, off) in buttons.iter() {
        let want = !ship.fit.has(needs.0);
        if want && !off {
            commands.entity(e).insert(crate::hud_window::Disabled);
        } else if !want && off {
            commands.entity(e).remove::<crate::hud_window::Disabled>();
        }
    }
}

/// What buying module `m` costs now, what is fitted of its kind going back
/// to the yard for half (negative: the yard pays).
pub fn exchange_cost(fit: &Fit, m: &Module) -> i64 {
    m.price - fit.current(m.kind).map_or(0, |c| c.resale())
}

/// Buy module `m`, in place of what is fitted of its kind: the message
/// to show, and whether it was bought.
pub fn buy(fit: &mut Fit, credits: &mut i64, m: &Module) -> (String, bool) {
    if fit.fitted(m) {
        return (format!("{} fitted already.", m.name), false);
    }
    let cost = exchange_cost(fit, m);
    if *credits < cost {
        return (format!("Not enough credits: {} costs {cost} cr.", m.name), false);
    }
    *credits -= cost;
    let old = fit.current(m.kind);
    fit.set(m.kind, m.mk);
    let s = match old {
        Some(o) if cost >= 0 => format!("{} fitted for {cost} cr, {} in part exchange.", m.name, o.name),
        Some(o) => format!("{} fitted in place of {}; the yard paid you {} cr.", m.name, o.name, -cost),
        None => format!("{} fitted for {cost} cr.", m.name),
    };
    (s, true)
}

/// Sell module `m` back: the message to show.
pub fn sell(fit: &mut Fit, credits: &mut i64, m: &Module) -> String {
    if !fit.fitted(m) {
        format!("No {} fitted.", m.name)
    } else if m.kind.required() {
        format!("The ship needs its {}: buy another mark to exchange them.", m.kind.label())
    } else {
        fit.set(m.kind, 0);
        *credits += m.resale();
        format!("{} sold for {} cr.", m.name, m.resale())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exchange_and_sell() {
        let mut fit = Fit::default();
        let mut cr = 100_000;
        let mk2 = &MODULES[1];
        assert_eq!(exchange_cost(&fit, mk2), 14_000 - 2_000);
        assert!(buy(&mut fit, &mut cr, mk2).1);
        assert_eq!((fit.mk(Kind::Engines), cr), (2, 88_000));
        // engines cannot go, only be exchanged
        sell(&mut fit, &mut cr, mk2);
        assert_eq!(fit.mk(Kind::Engines), 2);
        let drive = MODULES.iter().find(|m| m.kind == Kind::JumpDrive).unwrap();
        assert!(buy(&mut fit, &mut cr, drive).1);
        sell(&mut fit, &mut cr, drive);
        assert!(!fit.has(Kind::JumpDrive));
        assert_eq!(cr, 88_000 - drive.price + drive.resale());
    }

    #[test]
    fn better_marks_fly_better() {
        let p = crate::ships::CLASSES[0].perf(0);
        let mut fit = Fit::default();
        let base = fit.apply(p);
        fit.set(Kind::Engines, 3);
        fit.set(Kind::Thrusters, 3);
        let best = fit.apply(p);
        assert!(best.main > base.main * 1.5 && best.ang > base.ang * 2.0);
        assert!(best.turn_rate >= base.turn_rate);
    }
}
