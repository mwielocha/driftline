//! Goods and their prices at a station, and what each station has in
//! stock.

pub use game_core::market::*;
use bevy::prelude::Resource;
use std::collections::HashMap;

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
