//! Missiles' types and what each can do, and how many a bay's rack holds.


pub const N_MISSILES: usize = 3;
/// the most tubes a bay has (its rack's size: 8, 16 or 24)
pub const SLOTS: usize = 24;
/// the traffic's racks: eight tubes each
pub const NPC_TUBES: usize = 8;
pub struct MissileType {
    pub name: &'static str,
    /// cr each; the yard buys them back for half
    pub price: i64,
    /// m/s^2
    pub accel: f64,
    /// seconds of burn
    pub burn: f64,
    /// 0..1: how near the target's middle it aims
    pub accuracy: f64,
    /// warhead points: a hit takes this over the hull's strength off it
    pub warhead: f64,
    pub colour: [f32; 3],
    pub about: &'static str,
}

impl MissileType {
    /// how much speed its fuel gives, m/s
    pub fn delta_v(&self) -> f64 {
        self.accel * self.burn
    }

    /// The share of shots that hit a ship that holds its course: it aims
    /// up to (1 - accuracy) x SPREAD of the target's length off its
    /// middle, any way, and hits when its path passes within HIT_SHARE of
    /// it (only the miss across its path counts).
    pub fn hit_chance(&self) -> f64 {
        let r = HIT_SHARE / ((1.0 - self.accuracy) * SPREAD);
        let n = 400;
        (0..n)
            .map(|i| {
                let x = r / ((i as f64 + 0.5) / n as f64);
                if x >= 1.0 { 1.0 } else { 1.0 - (1.0 - x * x).sqrt() }
            })
            .sum::<f64>()
            / n as f64
    }
}

pub const MISSILES: [MissileType; N_MISSILES] = [
    MissileType {
        name: "Wyvern Mk1",
        price: 600,
        accel: 50.0,
        burn: 60.0,
        accuracy: 0.5,
        warhead: 30.0,
        colour: [0.75, 0.78, 0.8],
        about: "A light missile: a small engine, a minute of fuel, a small\nwarhead, and guidance that often misses. Cheap enough to fire\nin pairs.",
    },
    MissileType {
        name: "Wyvern Mk2",
        price: 1_800,
        accel: 100.0,
        burn: 90.0,
        accuracy: 0.7,
        warhead: 45.0,
        colour: [0.95, 0.7, 0.2],
        about: "A medium missile: twice the thrust, half as much fuel again,\na bigger warhead and better guidance: it hits more often\nthan not.",
    },
    MissileType {
        name: "Wyvern Mk3",
        price: 4_500,
        accel: 180.0,
        burn: 120.0,
        accuracy: 0.85,
        warhead: 65.0,
        colour: [0.9, 0.25, 0.2],
        about: "A heavy missile: a strong engine burning two minutes, the\nbiggest warhead and guidance that rarely misses a ship\nholding its course.",
    },
];

/// a missile within this share of its target's length of its middle hits
pub const HIT_SHARE: f64 = 0.3;
/// how far off the middle a missile aims, at most, for no accuracy, in
/// target lengths
pub const SPREAD: f64 = 2.5;
