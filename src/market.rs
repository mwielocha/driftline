//! Goods and their prices at a station, and what each station has in
//! stock.

use crate::galaxy::Economy;
use crate::rng::Rng;
use bevy::prelude::Resource;
use std::collections::HashMap;

pub const N_GOODS: usize = 11;
pub const GOODS: [&str; N_GOODS] = ["Grain", "Machinery", "Medicine", "Alloys", "Ice", "Nickel-iron", "Fuel", "Silicates", "Carbonaceous", "Volatiles", "Platinum"];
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
const BASE_PRICE: [f64; N_GOODS] = [20.0, 120.0, 200.0, 70.0, 55.0, 95.0, 40.0, 30.0, 60.0, 85.0, 700.0];
/// how much of each good a station keeps, against the rest: platinum is
/// scarce everywhere
const PLENTY: [f64; N_GOODS] = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.04];

pub const SELL_FACTOR: f64 = 0.92;

/// what each economy pays for each good, relative to its base price: under
/// 1 for what it makes, over 1 for what it needs
fn factors(economy: Economy) -> [f64; N_GOODS] {
    // grain, machinery, medicine, alloys, ice, nickel-iron, fuel,
    // silicates, carbonaceous, volatiles, platinum: mining stations sell
    // what is mined cheaply; industry pays well for metal and silicates
    // (glass, ceramics) and platinum (catalysts); farms for water,
    // carbonaceous soil and volatiles (ammonia for fertiliser); high tech
    // for silicates (semiconductors) and platinum (electronics); fuel is
    // cheapest where it is refined, at mining and industrial stations
    match economy {
        Economy::Agricultural => [0.55, 1.35, 1.1, 1.25, 1.3, 1.1, 1.2, 1.1, 1.35, 1.3, 1.0],
        Economy::Industrial => [1.3, 0.7, 1.05, 0.8, 1.1, 1.4, 0.9, 1.3, 1.15, 1.1, 1.25],
        Economy::Mining => [1.4, 1.25, 1.2, 0.55, 0.7, 0.5, 0.75, 0.55, 0.6, 0.65, 0.7],
        Economy::HighTech => [1.2, 0.9, 0.6, 1.15, 1.2, 1.25, 1.1, 1.35, 1.0, 1.1, 1.45],
    }
}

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
        let usual = [100, 50, 20, 10, 5, 5, 30, 40, 40, 20, 2];
        let mut s = Stocks::default();
        assert_eq!(s.get(3, usual, 0.0), usual);
        s.change(3, usual, 0.0, [-100, 0, 0, 40, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(s.get(3, usual, 0.0), [0, 50, 20, 50, 5, 5, 30, 40, 40, 20, 2]);
        let later = s.get(3, usual, RESTOCK_SECS * 10.0);
        assert!(later[0] >= 99 && later[3] <= 11, "{later:?}");
    }
}
