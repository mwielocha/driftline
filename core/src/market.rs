//! The goods traded, and what they fetch: the prices by a station's
//! economy, what is outlawed where, the stock a station usually keeps.

use crate::galaxy::Economy;
use crate::rng::Rng;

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
pub const BASE_PRICE: [f64; N_GOODS] = [
    20.0, 120.0, 200.0, 70.0, 55.0, 95.0, 40.0, 30.0, 60.0, 85.0, 700.0, // the first goods
    240.0, 90.0, 160.0, 60.0, 50.0, 80.0, 260.0, 70.0, 130.0, 450.0, 320.0, 950.0,
    600.0, 450.0, 380.0, 1100.0, // the contraband
];
/// how much of each good a station keeps, against the rest: the dear
/// goods are scarce everywhere
pub const PLENTY: [f64; N_GOODS] = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.04, 0.5, 1.0, 0.5, 1.0, 1.0, 1.0, 0.4, 1.0, 0.8, 0.3, 0.3, 0.15, 0.12, 0.15, 0.15, 0.06];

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
pub const FACTORS: [[f64; 4]; N_GOODS] = [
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
pub fn factors(economy: Economy) -> [f64; N_GOODS] {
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
