//! Goods and their prices at a station, and what each station has in
//! stock.

use crate::galaxy::Economy;
use crate::rng::Rng;
use bevy::prelude::Resource;
use std::collections::HashMap;

pub const N_GOODS: usize = 27;
pub const GOODS: [&str; N_GOODS] = [
    "Grain",
    "Machinery",
    "Medicine",
    "Alloys",
    "Ice",
    "Nickel-iron",
    "Fuel",
    "Silicates",
    "Carbonaceous",
    "Volatiles",
    "Platinum",
    "Luxury foods",
    "Meat",
    "Spirits",
    "Textiles",
    "Fertiliser",
    "Tools",
    "Mining equipment",
    "Plastics",
    "Consumer goods",
    "Computers",
    "Semiconductors",
    "Robots",
    "Narcotics",
    "Small arms",
    "Combat stims",
    "AI cores",
];

/// the first of the contraband: goods some factions outlaw (`illegal`)
pub const CONTRABAND: usize = 23;

/// what a station pays for a good that is illegal there, against its
/// usual price: the risk is paid for
pub const SMUGGLE_K: f64 = 2.5;

/// Whether good `g` is outlawed where faction `owner` holds the station
/// (None: an independent one). Each faction outlaws its own: the miners
/// narcotics and arms (Halvorsen AI cores), the traders narcotics and
/// what spoils trust (Meridian arms and AI cores, Lantern stims), Aegis
/// the lot, Vanguard what it can't control (narcotics, AI cores); an
/// independent station only narcotics; the pirates nothing.
pub fn illegal(owner: Option<u8>, g: usize) -> bool {
    if g < CONTRABAND {
        return false;
    }
    let k = g - CONTRABAND;
    // narcotics, small arms, combat stims, AI cores
    let outlaws: [bool; 4] = match owner {
        Some(0) => [true, true, false, false],
        Some(1) => [true, false, false, true],
        Some(2) => [true, true, false, true],
        Some(3) => [true, false, true, false],
        Some(4) => [true, true, true, true],
        Some(5) => [true, false, false, true],
        Some(_) => [false; 4],
        None => [true, false, false, false],
    };
    outlaws[k]
}
/// the goods asteroids are mined for, by their kind (as the astronomers
/// sort them): water ice from the icy bodies out past the frost line,
/// and from the coldest of them volatiles (ammonia and methane ices);
/// silicates from the stony S-types, the commonest in an inner belt;
/// carbonaceous material (carbon, organics, water-bearing clays) from the
/// dark C-types; nickel-iron from the metallic M-types (the cores of
/// shattered bodies), and from the richest of them the platinum-group
/// metals, rare and dear
pub const ICE: usize = 4;
pub const NICKEL_IRON: usize = 5;
/// jump fuel, by the tonne: bought into the hold, to be pumped into the
/// tank (the ship screen) on a long journey
pub const FUEL: usize = 6;
pub const SILICATES: usize = 7;
pub const CARBONACEOUS: usize = 8;
pub const VOLATILES: usize = 9;
pub const PLATINUM: usize = 10;
/// what each good is worth, cr/t, before a market's economy has its say
const BASE_PRICE: [f64; N_GOODS] = [
    20.0, 120.0, 200.0, 70.0, 55.0, 95.0, 40.0, 30.0, 60.0, 85.0, 700.0, // the first goods
    240.0, 90.0, 160.0, 60.0, 50.0, 80.0, 260.0, 70.0, 130.0, 450.0, 320.0, 950.0,
    600.0, 450.0, 380.0, 1100.0, // the contraband
];
/// how much of each good a station keeps, against the rest: the dear
/// goods are scarce everywhere
const PLENTY: [f64; N_GOODS] = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.04, 0.5, 1.0, 0.5, 1.0, 1.0, 1.0, 0.4, 1.0, 0.8, 0.3, 0.3, 0.15, 0.12, 0.15, 0.15, 0.06];

/// What a station sells at, by its buying price: what it pays for a
/// good, a share of what it asks.
pub const SELL_FACTOR: f64 = 0.95;

/// What each economy (agricultural, industrial, mining, high tech) pays
/// for each good, against its base price: well under 1 for what it makes
/// (cheap, plenty), well over for what it needs (dear, scarce). Each good
/// runs from where it is made to where it is wanted:
/// - grain, meat, luxury foods and spirits from the farms, to the miners
///   (who grow nothing) and the cities of high tech and industry;
/// - water ice and volatiles and the carbon-rich C-type dust (soil) from
///   the mines to the farms; nickel-iron and silicates and platinum to
///   industry (and silicates and platinum on to high tech, for chips and
///   catalysts);
/// - from industry, fertiliser to the farms; machinery, tools, mining
///   equipment, plastics, textiles and consumer goods to the farms and the
///   mines; alloys to the mines and high tech; computers to high tech and
///   the mines;
/// - from high tech, medicine to everyone, semiconductors to industry and
///   robots to industry and the mines.
const FACTORS: [[f64; 4]; N_GOODS] = [
    [0.45, 1.5, 1.6, 1.3],  // grain
    [1.45, 0.55, 1.4, 1.0], // machinery
    [1.3, 1.2, 1.5, 0.5],   // medicine
    [1.3, 0.5, 1.2, 1.4],   // alloys
    [1.4, 1.1, 0.6, 1.2],   // ice
    [1.1, 1.6, 0.45, 1.25], // nickel-iron
    [1.4, 0.8, 0.55, 1.2],  // fuel
    [1.1, 1.4, 0.5, 1.5],   // silicates
    [1.5, 1.1, 0.55, 1.0],  // carbonaceous
    [1.5, 1.1, 0.6, 1.1],   // volatiles
    [1.0, 1.3, 0.65, 1.6],  // platinum
    [0.5, 1.4, 1.7, 1.7],   // luxury foods
    [0.5, 1.5, 1.6, 1.3],   // meat
    [0.55, 1.4, 1.7, 1.5],  // spirits
    [0.7, 0.55, 1.5, 1.3],  // textiles
    [1.7, 0.5, 1.2, 1.2],   // fertiliser
    [1.4, 0.5, 1.5, 1.2],   // tools
    [1.3, 0.55, 1.8, 1.3],  // mining equipment
    [1.3, 0.5, 1.3, 1.4],   // plastics
    [1.4, 0.55, 1.6, 1.1],  // consumer goods
    [1.5, 0.55, 1.5, 1.7],  // computers
    [1.3, 1.6, 1.4, 0.5],   // semiconductors
    [1.6, 1.6, 1.7, 0.55],  // robots
    // (the contraband: much the same everywhere it is sold openly; the
    // money is in selling it where it is outlawed)
    [0.9, 1.1, 1.2, 1.0],   // narcotics
    [1.1, 0.8, 1.2, 1.1],   // small arms
    [1.1, 1.0, 1.2, 0.85],  // combat stims
    [1.2, 1.1, 1.2, 0.8],   // AI cores
];

/// what each economy pays for each good, relative to its base price
fn factors(economy: Economy) -> [f64; N_GOODS] {
    let col = match economy {
        Economy::Agricultural => 0,
        Economy::Industrial => 1,
        Economy::Mining => 2,
        Economy::HighTech => 3,
    };
    std::array::from_fn(|g| FACTORS[g][col])
}

/// A line about each good, for the market.
pub const ABOUT: [&str; N_GOODS] = [
    "staple grain: farms to the mines and the cities",
    "heavy machinery: industry to the farms and mines",
    "medicine: high tech to everyone",
    "structural alloys: industry to the mines and high tech",
    "water ice: mined, to the farms",
    "nickel-iron ore: mined, to industry",
    "jump and engine fuel: refined at the mines",
    "silicate rock: mined, to industry and high tech",
    "carbon-rich dust: mined, soil for the farms",
    "ammonia and methane ices: mined, fertiliser for the farms",
    "platinum-group metals: mined, to industry and high tech",
    "luxury foods: farms to the rich cities and the mines",
    "meat: farms to the mines and industry",
    "spirits: farms to the mines and high tech",
    "textiles: industry to the mines and high tech",
    "fertiliser: industry to the farms",
    "tools: industry to the mines and farms",
    "mining equipment: industry to the mines",
    "plastics: industry to high tech and the farms",
    "consumer goods: industry to the mines and farms",
    "computers: industry to high tech and the mines",
    "semiconductors: high tech to industry",
    "robots: high tech to industry and the mines",
    "narcotics: outlawed nearly everywhere; dear where they are",
    "small arms: outlawed by Deepcore, Meridian and Aegis",
    "combat stims: outlawed by Lantern and Aegis",
    "AI cores, unlicensed: outlawed by Halvorsen, Meridian, Aegis, Vanguard",
];

/// what each good costs to buy at a station with this economy
pub fn prices(economy: Economy, station_seed: u64) -> [i64; N_GOODS] {
    let factor = factors(economy);
    let mut rng = Rng::new(station_seed ^ 0x9A1C);
    let mut p = [0i64; N_GOODS];
    for i in 0..N_GOODS {
        p[i] = (BASE_PRICE[i] * factor[i] * rng.range(0.9, 1.1)).round().max(1.0) as i64;
    }
    p
}

pub fn sell_price(buy: i64) -> i64 {
    ((buy as f64) * SELL_FACTOR).floor() as i64
}

/// How many tonnes of each good a station keeps when left alone: lots of
/// what its economy makes, little of what it needs, more for a big station
/// (`size` 0 to 1).
pub fn usual_stock(economy: Economy, size: f32) -> [i64; N_GOODS] {
    let f = factors(economy);
    let scale = 30.0 + 570.0 * size as f64;
    std::array::from_fn(|i| {
        let k = if f[i] < 0.8 { 3.0 } else if f[i] < 1.15 { 1.0 } else { 0.35 };
        (scale * k * PLENTY[i]).round() as i64
    })
}

/// the usual stock of station body `b` of the system the ship is in: by
/// its economy and size, and plenty of what a mining station ships
pub fn usual_stock_at(model: &crate::world::SystemModel, b: usize) -> [i64; N_GOODS] {
    let st = model.station_info(b);
    let mut s = usual_stock(st.economy, st.size());
    if let Some(g) = st.produce {
        s[g] = s[g].max(200) * 3;
    }
    // (none of what is outlawed here)
    let owner = crate::factions::station_owner(st);
    for (g, n) in s.iter_mut().enumerate() {
        if illegal(owner, g) {
            *n = 0;
        }
    }
    s
}

/// the key a station's stock is kept by: its system, and which of its
/// stations it is
pub fn stock_key(sys: usize, station: usize) -> usize {
    sys * 8 + station
}

/// what station `st`'s goods cost: by its economy; what a mining station
/// ships, cheaper still
pub fn station_prices(st: &crate::galaxy::StationInfo) -> [i64; N_GOODS] {
    let mut p = prices(st.economy, st.seed);
    if let Some(g) = st.produce {
        p[g] = ((p[g] as f64) * 0.6).round().max(1.0) as i64;
    }
    // (what is outlawed here, sold on the quiet, fetches far more)
    let owner = crate::factions::station_owner(st);
    for (g, x) in p.iter_mut().enumerate() {
        if illegal(owner, g) {
            *x = ((*x as f64) * SMUGGLE_K).round() as i64;
        }
    }
    p
}

/// game seconds for a station's stock to get two thirds of the way back
/// to its usual level, as it makes and uses goods
const RESTOCK_SECS: f64 = 6.0 * 3600.0;

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Stock {
    qty: [f64; N_GOODS],
    /// the game time it was brought up to
    t: f64,
}

/// What each station (by system index) has in its warehouses. A station is
/// stocked at its usual level the first time it is asked about; trade
/// moves it, and in time it drifts back.
#[derive(Resource, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Stocks {
    by_system: HashMap<usize, Stock>,
}

impl Stocks {
    fn bring_up(&mut self, sys: usize, usual: [i64; N_GOODS], t: f64) -> &mut Stock {
        let s = self.by_system.entry(sys).or_insert(Stock { qty: usual.map(|q| q as f64), t });
        let dt = (t - s.t).max(0.0);
        if dt > 0.0 {
            let k = 1.0 - (-dt / RESTOCK_SECS).exp();
            for i in 0..N_GOODS {
                s.qty[i] += (usual[i] as f64 - s.qty[i]) * k;
            }
            s.t = t;
        }
        s
    }

    /// whole tonnes of each good at system `sys`'s station at game time `t`
    pub fn get(&mut self, sys: usize, usual: [i64; N_GOODS], t: f64) -> [i64; N_GOODS] {
        self.bring_up(sys, usual, t).qty.map(|q| q.max(0.0).floor() as i64)
    }

    /// goods brought in (positive) or taken away (negative)
    pub fn change(&mut self, sys: usize, usual: [i64; N_GOODS], t: f64, delta: [i64; N_GOODS]) {
        let s = self.bring_up(sys, usual, t);
        for i in 0..N_GOODS {
            s.qty[i] = (s.qty[i] + delta[i] as f64).max(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the asteroids hold, across the galaxy: every kind found, the
    /// icy ones commoner out where it is cold, platinum rare.
    #[test]
    fn asteroids_hold_their_kinds() {
        let g = crate::galaxy::generate_galaxy(crate::galaxy::GALAXY_SEED);
        let mut count = [0usize; N_GOODS];
        for sys in &g.systems {
            let info = crate::galaxy::generate_system(sys);
            for a in info.asteroids.iter().chain(info.planets.iter().flat_map(|p| p.moons.iter())) {
                if let Some(o) = a.ore {
                    count[o] += 1;
                }
            }
        }
        for good in [ICE, NICKEL_IRON, SILICATES, CARBONACEOUS, VOLATILES, PLATINUM] {
            assert!(count[good] > 0, "no {} anywhere: {count:?}", GOODS[good]);
        }
        assert!(count[PLATINUM] * 5 < count[NICKEL_IRON], "{count:?}");
    }

    #[test]
    fn stock_drifts_back() {
        let mut usual = [10; N_GOODS];
        usual[0] = 100;
        let mut s = Stocks::default();
        assert_eq!(s.get(3, usual, 0.0), usual);
        let mut delta = [0; N_GOODS];
        delta[0] = -100;
        delta[3] = 40;
        s.change(3, usual, 0.0, delta);
        let mut want = usual;
        want[0] = 0;
        want[3] = 50;
        assert_eq!(s.get(3, usual, 0.0), want);
        let later = s.get(3, usual, RESTOCK_SECS * 10.0);
        assert!(later[0] >= 99 && later[3] <= 11, "{later:?}");
    }

    /// Every good runs somewhere: made cheap at one kind of station, wanted
    /// dear at another, enough to pay for the run (the contraband's money
    /// is in selling it where it is outlawed: below).
    #[test]
    fn every_good_has_a_run() {
        for g in 0..CONTRABAND {
            let f = FACTORS[g];
            let lo = f.iter().cloned().fold(f64::MAX, f64::min);
            let hi = f.iter().cloned().fold(0.0, f64::max);
            assert!(hi * SELL_FACTOR > lo * 1.8, "{}: {f:?}", GOODS[g]);
        }
    }

    /// Each piece of contraband is outlawed somewhere and legal somewhere
    /// (to buy it); the pirates outlaw nothing; and selling it where it is
    /// outlawed pays for the run.
    #[test]
    fn contraband_runs_pay() {
        for g in CONTRABAND..N_GOODS {
            let owners: Vec<Option<u8>> = (0..crate::factions::N_FACTIONS as u8).map(Some).chain([None]).collect();
            assert!(owners.iter().any(|&o| illegal(o, g)), "{}", GOODS[g]);
            assert!(owners.iter().any(|&o| !illegal(o, g)), "{}", GOODS[g]);
            assert!(!illegal(Some(crate::factions::PIRATES), g));
            let f = FACTORS[g];
            let lo = f.iter().cloned().fold(f64::MAX, f64::min);
            assert!(lo * SMUGGLE_K * SELL_FACTOR > lo * 1.8);
        }
        assert!((0..CONTRABAND).all(|g| (0..7).all(|o| !illegal(Some(o), g))));
    }
}
