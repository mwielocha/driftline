//! The procedural galaxy: star systems, their stars, planets and stations.
//! Pure data, no Bevy.

use crate::rng::{Rng, hash2};
use bevy::math::{DVec2, DVec3};
use bevy::prelude::Resource;

pub const AU: f64 = 1.496e11;
pub const G: f64 = 6.674e-11;
const SUN_MASS: f64 = 1.989e30;
const SUN_RADIUS: f64 = 6.96e8;

pub const GALAXY_SEED: u64 = 0x5EED_D21F;
/// how far a jump can reach, light years
pub const JUMP_RANGE: f64 = 8.0;

pub struct StarSystem {
    pub name: String,
    /// position, light years: x and y in the galactic plane, z the height
    /// above (or below) it
    pub pos: DVec3,
    pub seed: u64,
}

#[derive(Resource)]
pub struct Galaxy {
    pub systems: Vec<StarSystem>,
    /// where a new game starts
    pub start: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StarClass {
    M,
    K,
    G,
    F,
    A,
}

impl StarClass {
    pub fn label(self) -> &'static str {
        match self {
            StarClass::M => "red dwarf",
            StarClass::K => "orange star",
            StarClass::G => "yellow star",
            StarClass::F => "white star",
            StarClass::A => "blue-white star",
        }
    }
}

pub struct StarInfo {
    pub class: StarClass,
    pub radius: f64,
    /// gravitational parameter G*M, m^3/s^2
    pub mu: f64,
    pub color: [f32; 3],
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlanetKind {
    Rocky,
    Ocean,
    Ice,
    Gas,
}

pub struct PlanetInfo {
    pub name: String,
    pub kind: PlanetKind,
    pub radius: f64,
    pub mu: f64,
    pub orbit_radius: f64,
    pub phase: f64,
    pub seed: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Economy {
    Agricultural,
    Industrial,
    Mining,
    HighTech,
}

impl Economy {
    pub fn label(self) -> &'static str {
        match self {
            Economy::Agricultural => "agricultural",
            Economy::Industrial => "industrial",
            Economy::Mining => "mining",
            Economy::HighTech => "high-tech",
        }
    }
}

pub struct StationInfo {
    pub name: String,
    /// index into SystemInfo::planets
    pub planet: usize,
    pub orbit_radius: f64,
    pub phase: f64,
    pub economy: Economy,
    pub seed: u64,
    /// people on the planet the station orbits
    pub population: f64,
}

impl StationInfo {
    /// how big the station is, 0 to 1, from the population: from ten
    /// thousand people (an outpost) to ten billion (a city in orbit)
    pub fn size(&self) -> f32 {
        ((self.population.log10() - 4.0) / 6.0).clamp(0.0, 1.0) as f32
    }
}

/// e.g. "3.2 million"
pub fn fmt_population(p: f64) -> String {
    let (v, unit) = if p >= 1e9 {
        (p / 1e9, " billion")
    } else if p >= 1e6 {
        (p / 1e6, " million")
    } else if p >= 1e3 {
        (p / 1e3, " thousand")
    } else {
        (p, "")
    };
    if v < 10.0 { format!("{v:.1}{unit}") } else { format!("{v:.0}{unit}") }
}

pub struct SystemInfo {
    pub star: StarInfo,
    pub planets: Vec<PlanetInfo>,
    pub station: StationInfo,
}

const SYLLABLES: &[&str] = &[
    "ka", "lo", "ve", "ri", "tan", "sol", "mir", "ae", "dra", "no", "quel", "xi", "bar", "tes",
    "on", "yl", "ur", "ven", "sa", "tor", "el", "ith", "ma", "zan", "ce", "pol", "rha", "di",
    "gor", "un", "lis", "bek", "ora", "phe", "ny", "kas",
];

pub fn make_name(rng: &mut Rng) -> String {
    let n = rng.int(2, 3);
    let mut s = String::new();
    for _ in 0..n {
        s.push_str(rng.pick(SYLLABLES));
    }
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s,
    }
}

const ROMAN: &[&str] = &["I", "II", "III", "IV", "V", "VI", "VII", "VIII"];

pub fn generate_galaxy(seed: u64) -> Galaxy {
    let mut rng = Rng::new(seed);
    let mut systems: Vec<StarSystem> = Vec::new();
    let mut names = std::collections::HashSet::new();
    let mut tries = 0;
    while systems.len() < 120 && tries < 20000 {
        tries += 1;
        // a disc 40 ly across, denser towards the middle
        let r = 40.0 * rng.f64().powf(0.7);
        let a = rng.range(0.0, std::f64::consts::TAU);
        let flat = DVec2::new(r * a.cos(), r * a.sin());
        if systems.iter().any(|s| s.pos.truncate().distance(flat) < 2.5) {
            continue;
        }
        // the height comes from its own hash, so the layout in the plane
        // stays as it was: up to 4 ly out of the plane, less at the rim
        let h = (hash2(seed ^ 0x4E16_47, systems.len() as u64) % 10_000) as f64 / 10_000.0;
        let z = (h * 2.0 - 1.0) * 4.0 * (1.0 - 0.5 * r / 40.0);
        let pos = flat.extend(z);
        let name = make_name(&mut rng);
        if !names.insert(name.clone()) {
            continue;
        }
        systems.push(StarSystem {
            name,
            pos,
            seed: hash2(seed, systems.len() as u64),
        });
    }
    // start somewhere central with plenty of places to jump to
    let start = (0..systems.len())
        .max_by_key(|&i| {
            let n = neighbours(&systems, i, JUMP_RANGE).len() as i64;
            n * 100 - systems[i].pos.length() as i64
        })
        .unwrap_or(0);
    Galaxy { systems, start }
}

/// systems within `range` light years of system `i`, nearest first
pub fn neighbours(systems: &[StarSystem], i: usize, range: f64) -> Vec<(usize, f64)> {
    let mut v: Vec<(usize, f64)> = systems
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != i)
        .map(|(j, s)| (j, s.pos.distance(systems[i].pos)))
        .filter(|(_, d)| *d <= range)
        .collect();
    v.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
    v
}

fn sphere_mu(radius: f64, density: f64) -> f64 {
    G * 4.0 / 3.0 * std::f64::consts::PI * radius.powi(3) * density
}

pub fn generate_system(sys: &StarSystem) -> SystemInfo {
    let mut rng = Rng::new(sys.seed);

    let class = *rng.pick(&[
        StarClass::M,
        StarClass::M,
        StarClass::K,
        StarClass::K,
        StarClass::G,
        StarClass::G,
        StarClass::F,
        StarClass::A,
    ]);
    let (mass, radius, color, lum) = match class {
        StarClass::M => (0.35, 0.45, [1.0, 0.45, 0.25], 0.05),
        StarClass::K => (0.7, 0.8, [1.0, 0.7, 0.45], 0.4),
        StarClass::G => (1.0, 1.0, [1.0, 0.93, 0.8], 1.0),
        StarClass::F => (1.3, 1.3, [0.95, 0.96, 1.0], 2.5),
        StarClass::A => (2.0, 1.8, [0.75, 0.82, 1.0], 12.0),
    };
    let star = StarInfo {
        class,
        radius: radius * SUN_RADIUS,
        mu: G * mass * SUN_MASS,
        color,
    };

    // planets on widening orbits; temperate around sqrt(luminosity) AU
    let temperate = (lum as f64).sqrt() * AU;
    let n = rng.int(2, 6) as usize;
    let mut orbit = rng.range(0.25, 0.5) * temperate;
    let mut planets = Vec::new();
    for i in 0..n {
        let rel = orbit / temperate;
        let kind = if rel < 0.7 {
            PlanetKind::Rocky
        } else if rel < 1.6 {
            if rng.f64() < 0.6 {
                PlanetKind::Ocean
            } else {
                PlanetKind::Rocky
            }
        } else if rng.f64() < 0.6 {
            PlanetKind::Gas
        } else {
            PlanetKind::Ice
        };
        let (radius, density) = match kind {
            PlanetKind::Rocky => (rng.range(2.5e6, 6.5e6), 5500.0),
            PlanetKind::Ocean => (rng.range(5.0e6, 7.5e6), 5000.0),
            PlanetKind::Ice => (rng.range(3.0e6, 2.4e7), 1800.0),
            PlanetKind::Gas => (rng.range(2.5e7, 7.0e7), 1300.0),
        };
        planets.push(PlanetInfo {
            name: format!("{} {}", sys.name, ROMAN[i]),
            kind,
            radius,
            mu: sphere_mu(radius, density),
            orbit_radius: orbit,
            phase: rng.range(0.0, std::f64::consts::TAU),
            seed: rng.next_u64(),
        });
        orbit *= rng.range(1.5, 2.1);
    }

    // the station orbits the most habitable world
    let planet = planets
        .iter()
        .position(|p| p.kind == PlanetKind::Ocean)
        .or_else(|| {
            planets
                .iter()
                .enumerate()
                .filter(|(_, p)| p.kind == PlanetKind::Rocky)
                .min_by(|a, b| {
                    let da = (a.1.orbit_radius / temperate).ln().abs();
                    let db = (b.1.orbit_radius / temperate).ln().abs();
                    da.partial_cmp(&db).unwrap()
                })
                .map(|(i, _)| i)
        })
        .unwrap_or(0);
    let economy = match planets[planet].kind {
        PlanetKind::Ocean => {
            if rng.f64() < 0.7 {
                Economy::Agricultural
            } else {
                Economy::HighTech
            }
        }
        PlanetKind::Rocky => {
            if rng.f64() < 0.5 {
                Economy::Mining
            } else {
                Economy::Industrial
            }
        }
        _ => {
            if rng.f64() < 0.5 {
                Economy::Industrial
            } else {
                Economy::HighTech
            }
        }
    };
    let suffix = *rng.pick(&["Station", "Port", "Orbital", "Hub", "Spire", "Gate"]);
    // population, log-uniform in a range set by how habitable the world is;
    // drawn from its own generator so the rest of the galaxy stays the same
    let mut prng = Rng::new(rng.clone().next_u64() ^ 0x9090_5EED);
    let (lo, hi) = match planets[planet].kind {
        PlanetKind::Ocean => (8.0, 10.3),
        PlanetKind::Rocky => (5.5, 9.7),
        _ => (4.0, 8.0),
    };
    let population = 10f64.powf(prng.range(lo, hi));
    let station = StationInfo {
        name: format!("{} {}", make_name(&mut rng), suffix),
        planet,
        orbit_radius: planets[planet].radius * rng.range(1.8, 2.6),
        phase: rng.range(0.0, std::f64::consts::TAU),
        economy,
        seed: rng.next_u64(),
        population,
    };

    SystemInfo {
        star,
        planets,
        station,
    }
}
