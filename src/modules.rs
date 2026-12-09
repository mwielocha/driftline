//! Ship modules: what a ship is fitted with, all bought (and sold back)
//! in a shipyard's Upgrades tab.
//!
//! Every ship needs engines and attitude thrusters, Mk1 to Mk3: they can
//! only be exchanged for another mark. The rest are optional: without a
//! targeting computer the Target window draws nothing, without an autopilot
//! the ship is flown by hand, without a jump drive it stays in its system,
//! and without a drone it cannot mine. Modules move across to any
//! ship you change to.

use crate::player::Ship;
use crate::ships::Perf;
use bevy::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Engines,
    Thrusters,
    Targeting,
    Autopilot,
    JumpDrive,
    Drone,
    MissileBay,
    /// point defence turrets
    Pds,
    /// a railgun, firing straight ahead
    Railgun,
    /// the pump that moves fuel from the hold into the tank
    FuelPump,
    /// an extra fuel tank, in an external slot: 2, 4 or 6 t by its mark
    FuelTank,
    /// a sensor dish for scanning ships (their cargo and where they are
    /// bound): reach and speed by its mark
    Scanner,
    /// a signal jammer: scans of the ship fail the more often the better
    /// its mark
    Jammer,
}

const N_KINDS: usize = 13;

/// how far a scanner of mark `mk` reaches, m, and how long it takes to
/// scan a ship, s (game time)
pub fn scan_range(mk: u8) -> f64 {
    match mk {
        2 => 10_000.0,
        3.. => 20_000.0,
        _ => 5_000.0,
    }
}

pub fn scan_secs(mk: u8) -> f64 {
    match mk {
        2 => 7.0,
        3.. => 4.0,
        _ => 12.0,
    }
}

/// how likely a jammer of mark `mk` is to make a scan of its ship fail
/// (0: none fitted)
pub fn jam_chance(mk: u8) -> f64 {
    match mk {
        0 => 0.0,
        1 => 0.3,
        2 => 0.5,
        _ => 0.7,
    }
}

/// A missile bay's model byte holds its size as well as its mark: 41 to
/// 43 a rack of four, Mk1 to Mk3; 61 to 63 a rack of six; 1 to 3 (and
/// the factions' 4 and 5) a rack of eight.
pub fn bay_tubes(mk: u8) -> usize {
    match mk / 10 {
        4 => 4,
        6 => 6,
        _ => 8,
    }
}

/// a missile bay's mark (1 to 3, or a faction's 4 or 5), its size aside
pub fn bay_mark(mk: u8) -> u8 {
    mk % 10
}

/// what an extra fuel tank of mark `mk` holds, t
pub fn tank_t(mk: u8) -> f32 {
    2.0 * mk.clamp(1, 3) as f32
}

impl Kind {
    /// missile bays: a ship has as many as it buys (the count is kept
    /// where other kinds keep their mark)
    pub fn counted(self) -> bool {
        matches!(self, Kind::Drone | Kind::MissileBay | Kind::Pds | Kind::Railgun | Kind::FuelTank)
    }

    /// takes one of the ship's external slots (the drone, missile bays)
    pub fn external(self) -> bool {
        matches!(self, Kind::Drone | Kind::MissileBay | Kind::Pds | Kind::Railgun | Kind::FuelTank)
    }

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
            Kind::Drone => "drone",
            Kind::MissileBay => "missile bay",
            Kind::Pds => "point defence turret",
            Kind::Railgun => "railgun",
            Kind::FuelPump => "fuel pump",
            Kind::FuelTank => "fuel tank",
            Kind::Scanner => "scanner",
            Kind::Jammer => "signal jammer",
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
    /// a faction's own make: sold only at its stations, to a pilot it
    /// stands well with (`SPECIAL_STANDING`)
    pub faction: Option<u8>,
}

/// the standing with a faction its own makes are sold for
pub const SPECIAL_STANDING: f32 = 30.0;

impl Module {
    pub fn resale(&self) -> i64 {
        self.price / 2
    }
}

/// main engine (and retro) thrust by model (marks 1 to 3; 4, Meridian's
/// Tradewind; 5, Lantern's Sprint)
pub fn engine_k(mk: u8) -> f64 {
    match mk {
        2 => 1.3,
        3 => 1.65,
        4 => 1.5,
        5 => 1.95,
        _ => 1.0,
    }
}

/// fuel burnt for the thrust, by engine model: the Tradewind sips it, the
/// Sprint gulps
pub fn engine_fuel_k(mk: u8) -> f64 {
    match mk {
        4 => 0.55,
        5 => 1.35,
        _ => 1.0,
    }
}

/// attitude thrusters: turning torque and side push, by model (4,
/// Meridian's Steadfast, built for docking; 5, Lantern's Kestrel, for
/// turning)
pub fn thruster_k(mk: u8) -> (f64, f64) {
    match mk {
        2 => (1.5, 1.5),
        3 => (2.1, 2.1),
        4 => (2.2, 3.4),
        5 => (3.2, 2.2),
        _ => (1.0, 1.0),
    }
}

/// how long a jump drive of this model takes to warm up, from the order
/// to jump to the jump, s (game): the better the quicker; the merchants'
/// own, a few seconds
pub fn drive_warmup(mk: u8) -> f64 {
    match mk {
        2 => 12.0,
        3 => 7.0,
        4 => 3.0,
        5 => 1.5,
        _ => 20.0,
    }
}

/// the colour a model of a kind is trimmed in (its stripes, bands): the
/// mark's (green, amber, red), or a faction make's, its faction's
pub fn trim(kind: Kind, mk: u8) -> [f32; 3] {
    match module(kind, mk).and_then(|m| m.faction) {
        Some(f) => crate::factions::FACTIONS[f as usize].colour,
        None => crate::module_model::mark_colour(mk % 10),
    }
}

/// the module of `kind` at mark (or model) `mk`
pub fn module(kind: Kind, mk: u8) -> Option<&'static Module> {
    MODULES.iter().find(|m| m.kind == kind && m.mk == mk)
}

/// a short name for a model: "Mk2", or a faction make's own ("Warden")
pub fn mark_label(kind: Kind, mk: u8) -> String {
    match module(kind, mk) {
        Some(m) if m.faction.is_some() => m.name.split_whitespace().nth(1).unwrap_or(m.name).to_string(),
        _ => format!("Mk{}", mk % 10),
    }
}

pub const MODULES: [Module; 52] = [
    Module {
        kind: Kind::Engines,
        mk: 1,
        name: "Engines Mk1",
        price: 4_000,
        about: "A single regeneratively cooled bell on a gimballed thrust frame.\nThe standard fit: the thrust every ship's figures are given for.",
        faction: None,
    },
    Module {
        kind: Kind::Engines,
        mk: 2,
        name: "Engines Mk2",
        price: 14_000,
        about: "Twin chambers sharing one thrust frame and turbopump.\n30% more thrust from the main engine and the retros.",
        faction: None,
    },
    Module {
        kind: Kind::Engines,
        mk: 3,
        name: "Engines Mk3",
        price: 32_000,
        about: "A cluster of three high-pressure chambers.\n65% more thrust from the main engine and the retros.",
        faction: None,
    },
    Module {
        kind: Kind::Thrusters,
        mk: 1,
        name: "Thrusters Mk1",
        price: 2_000,
        about: "Attitude thruster quads with a propellant sphere.\nThe standard fit: turning and docking as each ship's figures say.",
        faction: None,
    },
    Module {
        kind: Kind::Thrusters,
        mk: 2,
        name: "Thrusters Mk2",
        price: 6_000,
        about: "Doubled quads on longer outriggers.\n50% more turning torque and side push: quicker turns, and docking.",
        faction: None,
    },
    Module {
        kind: Kind::Thrusters,
        mk: 3,
        name: "Thrusters Mk3",
        price: 14_000,
        about: "Four quad clusters fed from three tanks.\nTwice the turning torque and side push, and a little more.",
        faction: None,
    },
    Module {
        kind: Kind::FuelPump,
        mk: 1,
        name: "Fuel pump",
        price: 3_500,
        about: "A transfer pump and its lines between the hold and the tank.\nWithout one, fuel carried as cargo stays in the hold: with it\nthe ship screen's Refuel from hold pumps it into the tank.",
        faction: None,
    },
    Module {
        kind: Kind::Scanner,
        mk: 1,
        name: "Scanner Mk1",
        price: 7_000,
        about: "A sensor dish on the capsule's side, looking ahead. Target a\nship and Scan (the Target window): its cargo and where it is\nbound. Within 5 km, in 12 s; a docked ship is scanned anew.",
        faction: None,
    },
    Module {
        kind: Kind::Scanner,
        mk: 2,
        name: "Scanner Mk2",
        price: 15_000,
        about: "A bigger dish and a quicker processor: within 10 km, in 7 s.",
        faction: None,
    },
    Module {
        kind: Kind::Scanner,
        mk: 3,
        name: "Scanner Mk3",
        price: 30_000,
        about: "A phased dish and a military processor: within 20 km, in 4 s.",
        faction: None,
    },
    Module {
        kind: Kind::Jammer,
        mk: 1,
        name: "Signal jammer Mk1",
        price: 9_000,
        about: "Floods the scanners' bands with noise: a scan of the ship\n(a station's customs, another's) fails three times in ten.",
        faction: None,
    },
    Module {
        kind: Kind::Jammer,
        mk: 2,
        name: "Signal jammer Mk2",
        price: 20_000,
        about: "A wider band and more power: a scan fails half the time.",
        faction: None,
    },
    Module {
        kind: Kind::Jammer,
        mk: 3,
        name: "Signal jammer Mk3",
        price: 42_000,
        about: "Answers each scan with a false echo: seven in ten fail.",
        faction: None,
    },
    Module {
        kind: Kind::FuelTank,
        mk: 1,
        name: "Fuel tank 2 t",
        price: 4_000,
        about: "An extra propellant tank strapped into an external slot,\npiped to the main tanks: 2 t more fuel. Takes a slot.",
        faction: None,
    },
    Module {
        kind: Kind::FuelTank,
        mk: 2,
        name: "Fuel tank 4 t",
        price: 7_000,
        about: "An extra propellant tank strapped into an external slot,\npiped to the main tanks: 4 t more fuel. Takes a slot.",
        faction: None,
    },
    Module {
        kind: Kind::FuelTank,
        mk: 3,
        name: "Fuel tank 6 t",
        price: 11_000,
        about: "A long extra propellant tank strapped into an external slot,\npiped to the main tanks: 6 t more fuel. Takes a slot.",
        faction: None,
    },
    Module {
        kind: Kind::Targeting,
        mk: 1,
        name: "Targeting computer",
        price: 3_000,
        about: "A tracking telescope on a turret, and the computer behind it.\nIt draws whatever is targeted in the Target window: bodies,\nthe station, other ships, the drone, missiles in flight.",
        faction: None,
    },
    Module {
        kind: Kind::Autopilot,
        mk: 1,
        name: "Autopilot Mk1",
        price: 8_000,
        about: "An inertial platform and flight computer (P).\nIt flies the ship to the planet, moon or station targeted:\nburn, turn round, brake, and orbit or dock on arrival.",
        faction: None,
    },
    Module {
        kind: Kind::Autopilot,
        mk: 2,
        name: "Autopilot Mk2",
        price: 22_000,
        about: "The Mk1's flight computer with a tracking radar's feed:\nit also intercepts ships and containers (P), however they\nmove, and holds station by them; it warns when the target\naccelerates harder than the ship can.",
        faction: None,
    },
    Module {
        kind: Kind::JumpDrive,
        mk: 1,
        name: "Jump drive Mk1",
        price: 15_000,
        about: "A field core in three coils, with its capacitor banks.\nIt takes the ship to another system up to 8 ly away (J),\nending near that system's star, after 20 s warming up.\nWithout one, no jumping.",
        faction: None,
    },
    Module {
        kind: Kind::JumpDrive,
        mk: 2,
        name: "Jump drive Mk2",
        price: 32_000,
        about: "A longer core in five coils, twin capacitor banks and\na cooling jacket: jumps up to 12 ly, warming up in 12 s.",
        faction: None,
    },
    Module {
        kind: Kind::JumpDrive,
        mk: 3,
        name: "Jump drive Mk3",
        price: 60_000,
        about: "Two field cores side by side in seven coils, with their\nown radiators and a ring of capacitors: jumps up to 16 ly,\nwarming up in 7 s.",
        faction: None,
    },
    Module {
        kind: Kind::Drone,
        mk: 1,
        name: "Drone Mk1",
        price: 6_000,
        about: "A mining drone that rides in its cradle on your hull. In orbit\nround an asteroid, send it down: it mines a load of 2 t in two\nminutes and flies it back. It fetches containers within 5 km.",
        faction: None,
    },
    Module {
        kind: Kind::Drone,
        mk: 2,
        name: "Drone Mk2",
        price: 12_000,
        about: "A faster drill and a bigger tank: it mines a load in 80 s and\nfetches containers within 10 km.",
        faction: None,
    },
    Module {
        kind: Kind::Drone,
        mk: 3,
        name: "Drone Mk3",
        price: 21_000,
        about: "Twin drills and long legs: it mines a load in 50 s and fetches\ncontainers within 20 km.",
        faction: None,
    },
    Module {
        kind: Kind::MissileBay,
        mk: 41,
        name: "Missile bay (4) Mk1",
        price: 5_000,
        about: "A short open launch rack of four on the capsule. With a\ntargeting computer, arm the bay, lock a ship (K) and fire\n(Enter, or click a missile): after 0.6 s it is released,\nthrown clear, and lights its own engine. An external slot.",
        faction: None,
    },
    Module {
        kind: Kind::MissileBay,
        mk: 42,
        name: "Missile bay (4) Mk2",
        price: 8_500,
        about: "A launch rack of four with quicker release gear: a missile\nleaves 0.35 s after the order to fire.",
        faction: None,
    },
    Module {
        kind: Kind::MissileBay,
        mk: 43,
        name: "Missile bay (4) Mk3",
        price: 14_000,
        about: "A launch rack of four with fast release gear: a missile\nleaves 0.15 s after the order to fire.",
        faction: None,
    },
    Module {
        kind: Kind::MissileBay,
        mk: 61,
        name: "Missile bay (6) Mk1",
        price: 7_000,
        about: "A broad open launch rack of six, three abreast in two layers.\nA missile leaves 0.6 s after the order to fire. An external\nslot.",
        faction: None,
    },
    Module {
        kind: Kind::MissileBay,
        mk: 62,
        name: "Missile bay (6) Mk2",
        price: 12_000,
        about: "A launch rack of six with quicker release gear: a missile\nleaves 0.35 s after the order to fire.",
        faction: None,
    },
    Module {
        kind: Kind::MissileBay,
        mk: 63,
        name: "Missile bay (6) Mk3",
        price: 19_000,
        about: "A launch rack of six with fast release gear: a missile\nleaves 0.15 s after the order to fire.",
        faction: None,
    },
    Module {
        kind: Kind::MissileBay,
        mk: 1,
        name: "Missile bay (8) Mk1",
        price: 9_000,
        about: "A long open launch rack of eight, four at either end. A\nmissile leaves 0.6 s after the order to fire. An external\nslot.",
        faction: None,
    },
    Module {
        kind: Kind::MissileBay,
        mk: 2,
        name: "Missile bay (8) Mk2",
        price: 15_000,
        about: "A launch rack of eight with quicker release gear: a missile\nleaves 0.35 s after the order to fire.",
        faction: None,
    },
    Module {
        kind: Kind::MissileBay,
        mk: 3,
        name: "Missile bay (8) Mk3",
        price: 24_000,
        about: "A launch rack of eight with fast release gear: a missile\nleaves 0.15 s after the order to fire.",
        faction: None,
    },
    Module {
        kind: Kind::Pds,
        mk: 1,
        name: "Point defence Mk1",
        price: 5_000,
        about: "A gatling turret, six barrels: 10 rounds a second out to 3 km.\nLoose tracking and a wide spread; it runs hot, overheating\nin some three seconds of fire and shutting down for four.\nEach turret an external slot.",
        faction: None,
    },
    Module {
        kind: Kind::Pds,
        mk: 2,
        name: "Point defence Mk2",
        price: 9_000,
        about: "A gatling turret: 15 rounds a second, a tighter spread and\nbetter tracking of a target crossing its sights; it overheats\nin some three and a half seconds and is back in three.",
        faction: None,
    },
    Module {
        kind: Kind::Pds,
        mk: 3,
        name: "Point defence Mk3",
        price: 16_000,
        about: "A gatling turret: 22 rounds a second, the tightest spread and\nthe best tracking; it overheats in some four seconds and is\nback in two.",
        faction: None,
    },
    Module {
        kind: Kind::Railgun,
        mk: 1,
        name: "Railgun Mk1",
        price: 30_000,
        about: "Two rails along the hull, a slug driven down them at 8 km/s,\nstraight where the nose points: 95 warhead points a hit. Its\ncapacitors take 24 s to charge again. An external slot.",
        faction: None,
    },
    Module {
        kind: Kind::Railgun,
        mk: 2,
        name: "Railgun Mk2",
        price: 55_000,
        about: "A railgun with a bigger capacitor bank and a heavier slug:\n115 warhead points a hit, ready again in 15 s.",
        faction: None,
    },
    Module {
        kind: Kind::Railgun,
        mk: 3,
        name: "Railgun Mk3",
        price: 90_000,
        about: "A railgun with superconducting rails and the best capacitors:\n135 warhead points a hit, ready again in 9 s.",
        faction: None,
    },
    Module {
        kind: Kind::Engines,
        mk: 4,
        name: "Meridian Tradewind engines",
        price: 46_000,
        about: "Meridian Trade Combine's long-haul engines: two long-bell\nchambers tuned for economy. 50% more thrust than the Mk1,\nand they burn little over half the fuel for it.",
        faction: Some(2),
    },
    Module {
        kind: Kind::Engines,
        mk: 5,
        name: "Lantern Sprint engines",
        price: 58_000,
        about: "Lantern Freight Lines' courier engines: four chambers on one\nframe, run hot. 95% more thrust than the Mk1, at a third more\nfuel for it.",
        faction: Some(3),
    },
    Module {
        kind: Kind::Thrusters,
        mk: 4,
        name: "Meridian Steadfast thrusters",
        price: 22_000,
        about: "Meridian's docking quads: broad nozzles on long arms.\nOver three times the Mk1's side push, for putting a barge\ninto its port, and twice its turning torque.",
        faction: Some(2),
    },
    Module {
        kind: Kind::Thrusters,
        mk: 5,
        name: "Lantern Kestrel thrusters",
        price: 26_000,
        about: "Lantern's courier quads, paired and canted: three times the\nMk1's turning torque, twice its side push.",
        faction: Some(3),
    },
    Module {
        kind: Kind::Drone,
        mk: 4,
        name: "Deepcore Excavator drone",
        price: 34_000,
        about: "Deepcore Extraction's own, a ring of cutting teeth under a\nheavy frame: it mines a load in 30 s, and fetches containers\nwithin 10 km.",
        faction: Some(0),
    },
    Module {
        kind: Kind::Drone,
        mk: 5,
        name: "Halvorsen Longreach drone",
        price: 32_000,
        about: "Halvorsen Minerals' prospecting drone, with a survey mast:\nit fetches containers within 40 km, and mines a load in 60 s.",
        faction: Some(1),
    },
    Module {
        kind: Kind::Pds,
        mk: 4,
        name: "Aegis Bulwark turret",
        price: 30_000,
        about: "The Aegis Security Directorate's escort turret: eight barrels,\n26 rounds a second of heavier rounds, the tightest spread and\ntracking of all, and a cooling jacket: it overheats in some\nfive seconds and is back in one and a half.",
        faction: Some(4),
    },
    Module {
        kind: Kind::MissileBay,
        mk: 4,
        name: "Aegis Warden bay",
        price: 38_000,
        about: "Aegis's interceptor rack: a missile leaves 0.1 s after the\norder to fire, its warhead fused for a 30% bigger blast.",
        faction: Some(4),
    },
    Module {
        kind: Kind::MissileBay,
        mk: 5,
        name: "Vanguard Hammer bay",
        price: 42_000,
        about: "The Vanguard Compact's strike rack: it primes each warhead with\na shaped charge for a 50% bigger blast, and lets it go after\n0.3 s.",
        faction: Some(5),
    },
    Module {
        kind: Kind::Railgun,
        mk: 4,
        name: "Vanguard Lance railgun",
        price: 150_000,
        about: "Vanguard's heavy railgun: longer rails and a denser slug, 190\nwarhead points a hit; its capacitors charge in 12 s.",
        faction: Some(5),
    },
    Module {
        kind: Kind::JumpDrive,
        mk: 4,
        name: "Meridian Quickstart drive",
        price: 70_000,
        about: "Meridian Trade Combine's drive for its fast freighters: a\nprimed core that warms up in 3 s (a Mk1 takes 20), jumps up\nto 12 ly. A merchant's way out of trouble.",
        faction: Some(2),
    },
    Module {
        kind: Kind::JumpDrive,
        mk: 5,
        name: "Lantern Flashpoint drive",
        price: 64_000,
        about: "Lantern Freight Lines' courier drive: its core held hot, it\nwarms up in a second and a half; jumps up to 10 ly.",
        faction: Some(3),
    },
];

/// What sits in each of a ship's external slots (its body's ports, in
/// rows of three from the front): a kind and its mark, or nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Slots(pub [Option<(Kind, u8)>; SLOTS]);

/// the most external slots a ship has
pub const SLOTS: usize = crate::ships::MAX_PORTS;

impl Slots {
    /// The standard order (the traffic's ships): drones, then missile
    /// bays, then turrets (of marks `turrets`), then a railgun of mark
    /// `rail` (0: none).
    pub fn standard(drones: usize, bays: usize, turrets: &[u8], rail: u8) -> Slots {
        let mut s = Slots::default();
        let items = std::iter::repeat_n((Kind::Drone, 1), drones).chain(std::iter::repeat_n((Kind::MissileBay, 1), bays)).chain(turrets.iter().map(|&m| (Kind::Pds, m))).chain((rail > 0).then_some((Kind::Railgun, rail)));
        for (i, it) in items.take(SLOTS).enumerate() {
            s.0[i] = Some(it);
        }
        s
    }

    /// the slot the `i`th of `kind` sits in (counting from the front)
    pub fn of(&self, kind: Kind, i: usize) -> usize {
        self.0.iter().enumerate().filter(|(_, s)| s.is_some_and(|s| s.0 == kind)).nth(i).map_or(i.min(SLOTS - 1), |(k, _)| k)
    }

    /// which of its kind the item in slot `slot` is (its index among them)
    pub fn index(&self, slot: usize) -> Option<usize> {
        let (kind, _) = self.0.get(slot).copied().flatten()?;
        Some(self.0[..slot].iter().filter(|s| s.is_some_and(|s| s.0 == kind)).count())
    }

    /// the marks of the items of `kind`, in slot order
    pub fn marks(&self, kind: Kind) -> impl Iterator<Item = u8> + '_ {
        self.0.iter().filter_map(move |s| s.filter(|s| s.0 == kind).map(|s| s.1))
    }
}

/// What a ship is fitted with: a mark per system (0 for none), and what
/// sits in each of its external slots (drones, missile bays, turrets,
/// railguns: for those kinds, the count is kept where the others keep
/// their mark).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Fit {
    k: [u8; N_KINDS],
    slots: Slots,
    // (each external kind's marks, in slot order: kept from the slots)
    turrets: [u8; 6],
    bays: [u8; 6],
    drones: [u8; 6],
    rails: [u8; 6],
    tanks: [u8; 6],
}

impl Default for Fit {
    /// a new ship: Mk1 engines and thrusters, and nothing more
    fn default() -> Self {
        let mut f = Fit { k: [0; N_KINDS], slots: Slots::default(), turrets: [0; 6], bays: [0; 6], drones: [0; 6], rails: [0; 6], tanks: [0; 6] };
        f.k[Kind::Engines as usize] = 1;
        f.k[Kind::Thrusters as usize] = 1;
        f
    }
}

impl Fit {
    /// a system's mark; an external kind's count
    pub fn mk(&self, kind: Kind) -> u8 {
        self.k[kind as usize]
    }

    pub fn has(&self, kind: Kind) -> bool {
        self.mk(kind) > 0
    }

    /// the kinds fitted in the external slots, several times over, each
    /// with its own mark
    pub fn marked(kind: Kind) -> bool {
        kind.external()
    }

    /// what sits in the external slots
    pub fn slots(&self) -> &Slots {
        &self.slots
    }

    /// the slot the `i`th of `kind` sits in
    pub fn slot_of(&self, kind: Kind, i: usize) -> usize {
        self.slots.of(kind, i)
    }

    /// the caches and counts again, from the slots
    fn sync(&mut self) {
        for kind in [Kind::Drone, Kind::MissileBay, Kind::Pds, Kind::Railgun, Kind::FuelTank] {
            let mut a = [0u8; 6];
            let mut n = 0;
            for (i, m) in self.slots.marks(kind).enumerate() {
                a[i] = m;
                n = i + 1;
            }
            match kind {
                Kind::Drone => self.drones = a,
                Kind::MissileBay => self.bays = a,
                Kind::Pds => self.turrets = a,
                Kind::FuelTank => self.tanks = a,
                _ => self.rails = a,
            }
            self.k[kind as usize] = n as u8;
        }
    }

    /// Put `kind` of mark `mk` in slot `slot`, in place of what was
    /// there: what was there.
    pub fn put(&mut self, slot: usize, kind: Kind, mk: u8) -> Option<(Kind, u8)> {
        let old = self.slots.0[slot].replace((kind, mk));
        self.sync();
        old
    }

    /// Empty slot `slot`: what was there.
    pub fn take(&mut self, slot: usize) -> Option<(Kind, u8)> {
        let old = self.slots.0[slot].take();
        self.sync();
        old
    }

    /// Move what sits past the first `n` slots into the first free ones
    /// (in order: each kind's keep theirs), for a ship with `n` slots.
    pub fn compact(&mut self, n: usize) {
        let n = n.min(SLOTS);
        let items: Vec<(Kind, u8)> = self.slots.0.iter().flatten().copied().collect();
        if items.len() > n || self.slots.0[n..].iter().all(|s| s.is_none()) {
            return;
        }
        // (the order kept: every item moves up past the gaps)
        self.slots = Slots::default();
        for (i, it) in items.into_iter().enumerate() {
            self.slots.0[i] = Some(it);
        }
        self.sync();
    }

    /// the first slot free, of the ship's `n`
    pub fn free_slot(&self, n: usize) -> Option<usize> {
        (0..n.min(SLOTS)).find(|&i| self.slots.0[i].is_none())
    }

    /// the marks of the turrets, bays, drones or railguns fitted, in
    /// their slots' order
    pub fn marks(&self, kind: Kind) -> &[u8] {
        let n = (self.mk(kind) as usize).min(6);
        match kind {
            Kind::Pds => &self.turrets[..n],
            Kind::Drone => &self.drones[..n],
            Kind::Railgun => &self.rails[..n],
            Kind::FuelTank => &self.tanks[..n],
            _ => &self.bays[..n],
        }
    }

    /// the drones' marks, in their slots' order
    pub fn drone_marks(&self) -> &[u8] {
        self.marks(Kind::Drone)
    }

    /// fuel the extra tanks hold, t
    pub fn extra_fuel(&self) -> f32 {
        self.marks(Kind::FuelTank).iter().map(|&m| tank_t(m)).sum()
    }

    /// the engines' fuel burn, against the standard engines'
    pub fn fuel_k(&self) -> f64 {
        engine_fuel_k(self.mk(Kind::Engines))
    }

    /// A system's mark; for an external kind, how many (new ones Mk1, in
    /// the first slots free; the last ones taken off).
    pub fn set(&mut self, kind: Kind, mk: u8) {
        if Fit::marked(kind) {
            while self.mk(kind) > mk {
                let last = (0..SLOTS).rev().find(|&i| self.slots.0[i].is_some_and(|s| s.0 == kind)).unwrap();
                self.take(last);
            }
            while self.mk(kind) < mk {
                let Some(i) = self.free_slot(SLOTS) else { break };
                self.put(i, kind, 1);
            }
        } else {
            self.k[kind as usize] = mk;
        }
    }

    /// the point defence turrets' marks, in their slots' order
    pub fn turrets(&self) -> &[u8] {
        self.marks(Kind::Pds)
    }

    /// add one of `kind`, mark `mk`, in the first slot free
    pub fn add_marked(&mut self, kind: Kind, mk: u8) {
        if let Some(i) = self.free_slot(SLOTS) {
            self.put(i, kind, mk);
        }
    }

    pub fn add_turret(&mut self, mk: u8) {
        self.add_marked(Kind::Pds, mk);
    }

    /// the last of `kind` of mark `mk`: which it is
    pub fn last_marked(&self, kind: Kind, mk: u8) -> Option<usize> {
        self.marks(kind).iter().rposition(|&t| t == mk)
    }

    /// take off the last of `kind` of mark `mk`, if there is one: which
    /// it was
    pub fn remove_marked(&mut self, kind: Kind, mk: u8) -> Option<usize> {
        let i = self.last_marked(kind, mk)?;
        self.take(self.slot_of(kind, i));
        Some(i)
    }

    /// is module `m` fitted (external kinds: one of its mark)
    pub fn fitted(&self, m: &Module) -> bool {
        if Fit::marked(m.kind) { self.marks(m.kind).contains(&m.mk) } else { self.mk(m.kind) == m.mk }
    }

    /// how many of module `m` are fitted (external kinds)
    pub fn count(&self, m: &Module) -> usize {
        if Fit::marked(m.kind) { self.marks(m.kind).iter().filter(|&&t| t == m.mk).count() } else { self.mk(m.kind) as usize }
    }

    /// What the external upgrades fitted weigh, t: each drone (and its
    /// cradle), missile bay (its rack, empty), point defence turret (its
    /// mount) and railgun, heavier with the mark.
    pub fn mass(&self) -> f64 {
        self.slots.0.iter().flatten().map(|&(kind, m)| item_mass(kind, m)).sum()
    }

    /// external slots taken
    pub fn externals(&self) -> usize {
        self.slots.0.iter().flatten().count()
    }

    /// the module of `kind` fitted, if any
    pub fn current(&self, kind: Kind) -> Option<&'static Module> {
        MODULES.iter().find(|m| m.kind == kind && self.fitted(m))
    }

    /// How a ship flies with these engines and thrusters, from how it
    /// flies with the standard Mk1s.
    pub fn apply(&self, p: Perf) -> Perf {
        let e = engine_k(self.mk(Kind::Engines));
        let (torque, push) = thruster_k(self.mk(Kind::Thrusters));
        let ang = p.ang * torque;
        Perf { main: p.main * e, retro: p.retro * e, rcs: p.rcs * push, ang, turn_rate: crate::ships::turn_rate(ang, torque.sqrt()) }
    }
}

/// what an external upgrade of `kind` and mark `mk` weighs, t
pub fn item_mass(kind: Kind, mk: u8) -> f64 {
    let (base, per) = match kind {
        Kind::Drone => (1.2, 0.2),
        // (a rack's frame by its size; its gear by its mark)
        Kind::MissileBay => return 1.5 * bay_tubes(mk) as f64 / 8.0 + 0.3 * bay_mark(mk) as f64,
        Kind::Pds => (0.8, 0.2),
        Kind::Railgun => (3.0, 0.8),
        // (an empty tank's shell and straps)
        Kind::FuelTank => (0.1, 0.5),
        _ => (0.0, 0.0),
    };
    base + per * mk as f64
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
    if m.kind.counted() {
        return m.price;
    }
    m.price - fit.current(m.kind).map_or(0, |c| c.resale())
}

/// Buy module `m`, in place of what is fitted of its kind: the message
/// to show, and whether it was bought.
pub fn buy(fit: &mut Fit, credits: &mut i64, m: &Module) -> (String, bool) {
    if m.kind.counted() {
        if Fit::marked(m.kind) && fit.mk(m.kind) >= 6 {
            return (format!("No room for another {}.", m.kind.label()), false);
        }
        if *credits < m.price {
            return (format!("Not enough credits: {} costs {} cr.", m.name, m.price), false);
        }
        *credits -= m.price;
        if Fit::marked(m.kind) {
            fit.add_marked(m.kind, m.mk);
        } else {
            fit.set(m.kind, fit.mk(m.kind) + 1);
        }
        return (format!("{} fitted for {} cr: {} now.", m.name, m.price, fit.count(m)), true);
    }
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
    } else if m.kind.counted() {
        if Fit::marked(m.kind) {
            fit.remove_marked(m.kind, m.mk);
        } else {
            fit.set(m.kind, fit.mk(m.kind) - 1);
        }
        *credits += m.resale();
        format!("{} sold for {} cr: {} left.", m.name, m.resale(), fit.count(m))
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

    /// Extra tanks take slots and add their fuel; the pump is a system.
    #[test]
    fn fuel_tanks_add_fuel() {
        let mut fit = Fit::default();
        fit.put(0, Kind::FuelTank, 1);
        fit.put(2, Kind::FuelTank, 3);
        assert_eq!(fit.extra_fuel(), 8.0);
        assert_eq!(fit.externals(), 2);
        assert!(fit.mass() > 0.0);
        fit.take(0);
        assert_eq!(fit.extra_fuel(), 6.0);
        assert!(!Kind::FuelPump.external() && Kind::FuelTank.external());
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
