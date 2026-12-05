//! Goods and their prices at a station.

use crate::galaxy::Economy;
use crate::rng::Rng;

pub const GOODS: &[&str] = &["Grain", "Machinery", "Medicine", "Alloys"];
const BASE_PRICE: [f64; 4] = [20.0, 120.0, 200.0, 70.0];

pub const FUEL_PRICE: i64 = 40;
pub const SELL_FACTOR: f64 = 0.92;

/// what each good costs to buy at a station with this economy
pub fn prices(economy: Economy, station_seed: u64) -> [i64; 4] {
    let factor: [f64; 4] = match economy {
        Economy::Agricultural => [0.55, 1.35, 1.1, 1.25],
        Economy::Industrial => [1.3, 0.7, 1.05, 0.8],
        Economy::Mining => [1.4, 1.25, 1.2, 0.55],
        Economy::HighTech => [1.2, 0.9, 0.6, 1.15],
    };
    let mut rng = Rng::new(station_seed ^ 0x9A1C);
    let mut p = [0i64; 4];
    for i in 0..4 {
        p[i] = (BASE_PRICE[i] * factor[i] * rng.range(0.9, 1.1)).round().max(1.0) as i64;
    }
    p
}

pub fn sell_price(buy: i64) -> i64 {
    ((buy as f64) * SELL_FACTOR).floor() as i64
}
