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

/// how far a jump drive of mark `mk` reaches, ly (a Mk1's is `JUMP_RANGE`,
/// which the traffic's routes are drawn with)
pub fn drive_range(mk: u8) -> f64 {
    match mk {
        0 | 1 => JUMP_RANGE,
        2 | 4 => 12.0,
        5 => 10.0,
        _ => 16.0,
    }
}

pub struct StarSystem {
    pub name: String,
    /// position, light years: x and y in the galactic plane, z the height
    /// above (or below) it
    pub pos: DVec3,
    pub seed: u64,
    /// how settled it is: 1 at the core, where people first came from,
    /// falling to 0 out in the New Colonies; 0 in the Great Unknown
    pub settled: f32,
    /// which band of the galaxy it is in, out from the core
    pub band: Band,
}

/// The bands the galaxy's settled space lies in, out from where people
/// first came from (each the irregular shape the settlement spread in).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Band {
    /// the Foundation systems, the core: where it began; every faction's
    /// great spaceports
    Core,
    /// the wide settled band round it, where most of the galaxy lives
    Heartlands,
    /// a narrow band past it, its stations few and small, the pirates' own
    Frontier,
    /// the newest settlements, fewer still
    Colonies,
    /// no stations at all
    #[default]
    Unknown,
}

impl Band {
    pub const ALL: [Band; 5] = [Band::Core, Band::Heartlands, Band::Frontier, Band::Colonies, Band::Unknown];

    pub fn name(self) -> &'static str {
        match self {
            Band::Core => "the Foundation",
            Band::Heartlands => "the Heartlands",
            Band::Frontier => "the Frontier",
            Band::Colonies => "the New Colonies",
            Band::Unknown => "the Great Unknown",
        }
    }
}

#[derive(Resource)]
pub struct Galaxy {
    pub systems: Vec<StarSystem>,
    /// where a new game starts
    pub start: usize,
    /// the core: the system the settlement of the galaxy spread from (the
    /// first of the Foundation's)
    pub core: usize,
}

/// systems in the galaxy, and its radius, ly
pub const N_SYSTEMS: usize = 2000;
pub const GALAXY_R: f64 = 126.0;
/// the least distance between two systems, ly
const MIN_GAP: f64 = 2.5;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StarClass {
    M,
    K,
    G,
    F,
    A,
    /// a neutron star: a pulsar, sweeping two beams round the sky
    N,
}

impl StarClass {
    pub fn label(self) -> &'static str {
        match self {
            StarClass::M => "red dwarf",
            StarClass::K => "orange star",
            StarClass::G => "yellow star",
            StarClass::F => "white star",
            StarClass::A => "blue-white star",
            StarClass::N => "pulsar",
        }
    }

    /// mass (suns), radius (suns), colour, luminosity (suns)
    fn params(self) -> (f64, f64, [f32; 3], f32) {
        match self {
            StarClass::M => (0.35, 0.45, [1.0, 0.45, 0.25], 0.05),
            StarClass::K => (0.7, 0.8, [1.0, 0.7, 0.45], 0.4),
            StarClass::G => (1.0, 1.0, [1.0, 0.93, 0.8], 1.0),
            StarClass::F => (1.3, 1.3, [0.95, 0.96, 1.0], 2.5),
            StarClass::A => (2.0, 1.8, [0.75, 0.82, 1.0], 12.0),
            // 12 km across: hot and blue, but tiny, its light faint
            StarClass::N => (1.4, 12_000.0 / SUN_RADIUS, [0.62, 0.75, 1.0], 0.002),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StarInfo {
    pub class: StarClass,
    pub radius: f64,
    /// gravitational parameter G*M, m^3/s^2
    pub mu: f64,
    pub color: [f32; 3],
    /// how bright it is, suns
    pub lum: f32,
    /// the size things keep their distance by (jumps, the autopilot): its
    /// radius, but for a neutron star, which is crushingly dense for its
    /// size, that of a small sun
    pub standoff: f64,
    pub pulsar: Option<Pulsar>,
}

impl StarInfo {
    fn of(class: StarClass, rng: &mut Rng) -> StarInfo {
        let (mass, radius, color, lum) = class.params();
        let radius = radius * SUN_RADIUS;
        StarInfo {
            class,
            radius,
            mu: G * mass * SUN_MASS,
            color,
            lum,
            standoff: if class == StarClass::N { 0.5 * SUN_RADIUS } else { radius },
            pulsar: (class == StarClass::N).then(|| Pulsar {
                period: rng.range(0.8, 2.5) as f32,
                axis: [rng.range(-0.4, 0.4) as f32, 1.0, rng.range(-0.4, 0.4) as f32],
                tilt: rng.range(0.35, 0.9) as f32,
            }),
        }
    }
}

/// A pulsar's beams: they turn with it, about its spin axis.
#[derive(Clone, Copy, Debug)]
pub struct Pulsar {
    /// seconds a turn (real time: faster would only flicker)
    pub period: f32,
    /// the spin axis (system frame, not normalised)
    pub axis: [f32; 3],
    /// the beams' angle off the spin axis, rad
    pub tilt: f32,
}

/// A second star.
#[derive(Clone, Debug)]
pub struct Companion {
    pub name: String,
    pub star: StarInfo,
    /// round the primary, m
    pub orbit_radius: f64,
    pub phase: f64,
    /// close: inside the planets' orbits, which go round both stars; or
    /// wide, out beyond them
    pub close: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlanetKind {
    Rocky,
    Ocean,
    Ice,
    Gas,
}

/// What a world looks like: its surface or cloud tops.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    /// oceans, green land, ice caps
    Terran,
    /// grey-brown cratered rock
    Barren,
    /// dunes and dry seabeds
    Desert,
    /// black crust split by glowing lava
    Lava,
    /// wrapped in yellow-brown cloud
    Toxic,
    /// cracked ice
    Ice,
    /// tan and cream belts, red storms
    Jovian,
    /// pale butterscotch bands, softer
    Saturnian,
    /// blue-green haze with faint bands
    IceGiant,
    /// a lump of rock: asteroids (the stony S-types)
    Rock,
    /// a near-black lump: a carbonaceous C-type asteroid
    Carbonaceous,
    /// a lump of metal: a metallic M-type asteroid
    Metallic,
}

impl Look {
    pub fn label(self) -> &'static str {
        match self {
            Look::Terran => "ocean world",
            Look::Barren => "barren rock",
            Look::Desert => "desert world",
            Look::Lava => "lava world",
            Look::Toxic => "cloud-wrapped world",
            Look::Ice => "ice world",
            Look::Jovian | Look::Saturnian => "gas giant",
            Look::IceGiant => "ice giant",
            Look::Rock => "stony asteroid (S-type)",
            Look::Carbonaceous => "carbonaceous asteroid (C-type)",
            Look::Metallic => "metallic asteroid (M-type)",
        }
    }

    /// Its air, if any: colour, how thick (a share of the radius) and how
    /// bright it glows.
    pub fn atmosphere(self) -> Option<([f32; 3], f32, f32)> {
        match self {
            Look::Terran => Some(([0.3, 0.55, 1.0], 0.04, 2.2)),
            Look::Toxic => Some(([0.95, 0.75, 0.4], 0.07, 1.8)),
            Look::Desert => Some(([0.95, 0.68, 0.5], 0.025, 1.0)),
            Look::Lava => Some(([1.0, 0.5, 0.3], 0.015, 0.4)),
            Look::Jovian | Look::Saturnian => Some(([0.92, 0.82, 0.62], 0.03, 1.1)),
            Look::IceGiant => Some(([0.5, 0.85, 1.0], 0.04, 1.5)),
            _ => None,
        }
    }
}

/// A ring system round a planet's equator, in planet radii.
#[derive(Clone, Copy, Debug)]
pub struct Rings {
    pub inner: f64,
    pub outer: f64,
    pub seed: u64,
}

/// A moon, or an asteroid, on a circular orbit round a planet or the star.
pub struct Satellite {
    pub name: String,
    pub look: Look,
    pub radius: f64,
    pub mu: f64,
    pub orbit_radius: f64,
    pub phase: f64,
    pub seed: u64,
    /// a small irregular body rather than a round moon
    pub asteroid: bool,
    /// what an asteroid can be mined for (a good: market::ICE,
    /// NICKEL_IRON, SILICATES, CARBONACEOUS, VOLATILES or PLATINUM)
    pub ore: Option<usize>,
}

/// What an asteroid is made of, from its seed and where it is, after the
/// astronomers' kinds: in the warm inner system (a belt between the rocky
/// worlds and the giants) mostly stony S-types (silicates) and dark
/// C-types (carbonaceous), some metallic M-types (nickel-iron, the
/// richest platinum) and a few icy ones; out past the frost line (round
/// the giants, far out) mostly icy (water ice, the coldest volatiles) and
/// C-types, few stony or metal. (A hash of the seed, so the generators'
/// sequences, and everything else in the galaxy, stay as they were.)
fn asteroid_ore(seed: u64, cold: bool) -> usize {
    use crate::market::{CARBONACEOUS, ICE, NICKEL_IRON, PLATINUM, SILICATES, VOLATILES};
    let h = |salt: u64| ((seed ^ salt).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f64 / (1u64 << 24) as f64;
    let (u, v) = (h(0x0E5_1CE), h(0x7A1_0E5));
    // (shares: icy, carbonaceous, stony; the rest metallic)
    let (icy, c, s) = if cold { (0.55, 0.32, 0.08) } else { (0.08, 0.35, 0.45) };
    if u < icy {
        if cold && v < 0.3 { VOLATILES } else { ICE }
    } else if u < icy + c {
        CARBONACEOUS
    } else if u < icy + c + s {
        SILICATES
    } else if v < 0.15 {
        PLATINUM
    } else {
        NICKEL_IRON
    }
}

/// how an asteroid made of `ore` looks: icy bodies as ice, C-types
/// near black, M-types metal grey, S-types stony
fn ore_look(ore: usize) -> Look {
    use crate::market::{CARBONACEOUS, ICE, NICKEL_IRON, PLATINUM, VOLATILES};
    match ore {
        ICE | VOLATILES => Look::Ice,
        CARBONACEOUS => Look::Carbonaceous,
        NICKEL_IRON | PLATINUM => Look::Metallic,
        _ => Look::Rock,
    }
}

pub struct PlanetInfo {
    pub name: String,
    pub kind: PlanetKind,
    pub look: Look,
    pub radius: f64,
    pub mu: f64,
    pub orbit_radius: f64,
    pub phase: f64,
    pub seed: u64,
    /// the equator's tilt from the orbital plane, rad, and which way it
    /// leans (an angle round the plane's normal); rings and moons lie in it
    pub tilt: f64,
    pub tilt_dir: f64,
    pub rings: Option<Rings>,
    pub moons: Vec<Satellite>,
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

/// What a station orbits: a planet, a moon of one, or a rock of the belt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StationParent {
    Planet(usize),
    Moon(usize, usize),
    Belt(usize),
}

#[derive(Clone, Debug)]
pub struct StationInfo {
    pub name: String,
    /// what it orbits
    pub parent: StationParent,
    /// the planet it is by (its own, or its moon's), for a station of a
    /// world; the nearest planet's index otherwise
    pub planet: usize,
    pub orbit_radius: f64,
    pub phase: f64,
    pub economy: Economy,
    pub seed: u64,
    /// people on the planet the station orbits (aboard, for a mining
    /// station)
    pub population: f64,
    /// a shipyard: only the big stations of worlds
    pub shipyard: bool,
    /// the band of the galaxy its system is in
    pub band: Band,
    /// whose it is, when that is settled by where it is (the Foundation's
    /// spaceports): None, by its seed (factions.rs)
    pub owner: Option<u8>,
    /// a mining station's: the good it ships (what its rock is), cheap
    /// and plentiful there
    pub produce: Option<usize>,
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
    /// a binary's second star
    pub companion: Option<Companion>,
    pub planets: Vec<PlanetInfo>,
    /// the stations: the main one of the most habitable world first (if
    /// there is one), then the small mining stations of moons and rocks;
    /// none in some systems
    pub stations: Vec<StationInfo>,
    /// an asteroid belt's larger rocks, round the star
    pub asteroids: Vec<Satellite>,
}

impl SystemInfo {
    /// the station the traffic comes to: the first (if any)
    pub fn hub(&self) -> Option<&StationInfo> {
        self.stations.first()
    }

    /// "yellow star", or "binary: yellow star and red dwarf"
    pub fn star_label(&self) -> String {
        match &self.companion {
            Some(c) => format!("binary: {} and {}", self.star.class.label(), c.star.class.label()),
            None => self.star.class.label().to_string(),
        }
    }

    /// the G*M the planets go round: both stars of a close binary
    pub fn central_mu(&self) -> f64 {
        self.star.mu + self.companion.as_ref().filter(|c| c.close).map_or(0.0, |c| c.star.mu)
    }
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
    generate_galaxy_shaped(seed, Z_MAX, N_SYSTEMS, GALAXY_R)
}

/// how far out of the galactic plane a system lies at most (at the
/// middle; half that at the rim), ly
const Z_MAX: f64 = 12.0;

fn generate_galaxy_shaped(seed: u64, z_max: f64, n_systems: usize, galaxy_r: f64) -> Galaxy {
    let mut rng = Rng::new(seed);
    let mut systems: Vec<StarSystem> = Vec::new();
    let mut names = std::collections::HashSet::new();
    // (a grid of cells `MIN_GAP` across, for the spacing check)
    let cell = |p: DVec2| ((p.x / MIN_GAP).floor() as i64, (p.y / MIN_GAP).floor() as i64);
    let mut grid: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    let mut tries = 0;
    while systems.len() < n_systems && tries < n_systems * 60 {
        tries += 1;
        // a disc, denser towards the middle
        let r = galaxy_r * rng.f64().powf(0.7);
        let a = rng.range(0.0, std::f64::consts::TAU);
        let flat = DVec2::new(r * a.cos(), r * a.sin());
        // the height comes from its own hash: up to `z_max` out of the
        // plane, half that at the rim
        let h = (hash2(seed ^ 0x4E16_47, tries as u64) % 10_000) as f64 / 10_000.0;
        let z = (h * 2.0 - 1.0) * z_max * (1.0 - 0.5 * r / galaxy_r);
        let pos = flat.extend(z);
        // (no two closer than `MIN_GAP`, in space: one may lie over another)
        let (cx, cy) = cell(flat);
        let crowded = (-1..=1).any(|dx| (-1..=1).any(|dy| grid.get(&(cx + dx, cy + dy)).is_some_and(|v| v.iter().any(|&j| systems[j].pos.distance(pos) < MIN_GAP))));
        if crowded {
            continue;
        }
        let name = make_name(&mut rng);
        if !names.insert(name.clone()) {
            continue;
        }
        grid.entry((cx, cy)).or_default().push(systems.len());
        systems.push(StarSystem {
            name,
            pos,
            seed: hash2(seed, systems.len() as u64),
            settled: 0.0,
            band: Band::Unknown,
        });
    }
    let core = settle(&mut systems, seed);
    // start somewhere well settled (not the crowded core itself), at a
    // station with a shipyard, with plenty of places to jump to
    let start = (0..systems.len())
        .filter(|&i| (0.55..0.8).contains(&systems[i].settled))
        .filter(|&i| generate_system(&systems[i]).hub().is_some_and(|h| h.shipyard))
        .max_by_key(|&i| {
            let n = neighbours(&systems, i, JUMP_RANGE).len() as i64;
            n * 100 - (systems[i].settled * 50.0) as i64
        })
        .unwrap_or(core);
    Galaxy { systems, start, core }
}

/// the Foundation's systems
pub const CORE_SYSTEMS: usize = 5;
/// how much of the galaxy each band out to the New Colonies takes (the
/// rest the Great Unknown): the Heartlands half of it, the Frontier a
/// narrow tenth, the New Colonies an eighth
const BAND_SHARE: [f64; 3] = [0.48, 0.10, 0.12];

fn settle(systems: &mut [StarSystem], seed: u64) -> usize {
    let mut rng = Rng::new(seed ^ 0x5E77_1ED0);
    let off = DVec2::new(rng.range(-0.15, 0.15), rng.range(-0.15, 0.15)) * GALAXY_R;
    let core = (0..systems.len()).min_by(|&a, &b| systems[a].pos.truncate().distance(off).total_cmp(&systems[b].pos.truncate().distance(off))).unwrap_or(0);
    // the broad lie of the galaxy round the core: easier going some ways
    let lobes: Vec<(f64, f64, f64)> = (2..=5).map(|k| (k as f64, rng.range(0.18, 0.4) / (k as f64).sqrt(), rng.range(0.0, std::f64::consts::TAU))).collect();
    let c = systems[core].pos.truncate();
    let lie = |p: DVec2| {
        let a = (p - c).to_angle();
        1.0 + lobes.iter().map(|&(k, amp, ph)| amp * (k * a + ph).sin()).sum::<f64>()
    };
    // how welcoming each system is (each its own)
    let welcome: Vec<f64> = systems.iter().map(|s| 0.8 + 0.4 * ((s.seed ^ 0x3E1C_0FE5).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 11) as f64 / (1u64 << 53) as f64).collect();
    // the cheapest way to each system from the core (Dijkstra, along the
    // jumps a first drive makes)
    let links: Vec<Vec<(usize, f64)>> = (0..systems.len()).map(|i| neighbours(systems, i, JUMP_RANGE)).collect();
    let mut cost = vec![f64::INFINITY; systems.len()];
    cost[core] = 0.0;
    let mut heap = std::collections::BinaryHeap::new();
    heap.push((std::cmp::Reverse(0u64), core));
    while let Some((std::cmp::Reverse(k), i)) = heap.pop() {
        let ci = k as f64 / 1000.0;
        if ci > cost[i] + 1e-6 {
            continue;
        }
        for &(j, d) in &links[i] {
            let step = d * welcome[j] * lie(systems[j].pos.truncate()).max(0.3);
            let cj = cost[i] + step;
            if cj < cost[j] {
                cost[j] = cj;
                heap.push((std::cmp::Reverse((cj * 1000.0) as u64), j));
            }
        }
    }
    // the bands, by how dear each system was to reach: the Foundation the
    // first few, then shares of the galaxy; how settled each is falling
    // through them (1 at the core; the Heartlands from 0.95 to 0.4, the
    // Frontier to 0.2, the New Colonies to 0.05)
    let mut order: Vec<usize> = (0..systems.len()).filter(|&i| cost[i].is_finite()).collect();
    order.sort_by(|&a, &b| cost[a].total_cmp(&cost[b]));
    let n = systems.len() as f64;
    let ends = [
        CORE_SYSTEMS,
        CORE_SYSTEMS + (BAND_SHARE[0] * n) as usize,
        CORE_SYSTEMS + ((BAND_SHARE[0] + BAND_SHARE[1]) * n) as usize,
        CORE_SYSTEMS + ((BAND_SHARE[0] + BAND_SHARE[1] + BAND_SHARE[2]) * n) as usize,
    ];
    let span = [(1.0, 1.0), (0.95, 0.4), (0.35, 0.2), (0.17, 0.05)];
    for (rank, &i) in order.iter().enumerate() {
        let k = ends.iter().position(|&e| rank < e).unwrap_or(4);
        let s = &mut systems[i];
        s.band = Band::ALL[k];
        s.settled = if k < 4 {
            let from = if k == 0 { 0 } else { ends[k - 1] };
            let f = (rank - from) as f64 / (ends[k] - from).max(1) as f64;
            (span[k].0 + (span[k].1 - span[k].0) * f) as f32
        } else {
            0.0
        };
    }
    core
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
    // neutron stars and binaries come from a generator of their own, so
    // the rest of the system stays as it was
    let mut xr = Rng::new(sys.seed ^ 0x0B1A_57A2);
    let class = if xr.f64() < 0.09 { StarClass::N } else { class };
    let star = StarInfo::of(class, &mut xr);
    // planets are laid out by how bright the star was before it collapsed
    let lum = if class == StarClass::N { 0.6 } else { star.lum };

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
            look: Look::Barren,
            radius,
            mu: sphere_mu(radius, density),
            orbit_radius: orbit,
            phase: rng.range(0.0, std::f64::consts::TAU),
            seed: rng.next_u64(),
            tilt: 0.0,
            tilt_dir: 0.0,
            rings: None,
            moons: Vec::new(),
        });
        orbit *= rng.range(1.5, 2.1);
    }
    // round a pulsar, no oceans: its wind has stripped them
    if class == StarClass::N {
        for p in planets.iter_mut().filter(|p| p.kind == PlanetKind::Ocean) {
            p.kind = PlanetKind::Rocky;
        }
    }
    // one system in three or so is a binary: a second, smaller star, the
    // two going round each other in the middle of the system and the
    // planets round both (round their centre of mass). The planets keep
    // ten times the stars' distance apart from that centre or more:
    // closer in, the pair's pull swings as they turn, and what coasts
    // there (a ship at the jump point) is pulled off its orbit; that far
    // out, the two pull as one star. Where the pair would crowd the first
    // planet, the planets' orbits are widened to make room.
    let companion = (xr.f64() < 0.3).then(|| {
        let class = *xr.pick(&[StarClass::M, StarClass::M, StarClass::K, StarClass::K, StarClass::G, StarClass::F]);
        let c = StarInfo::of(class, &mut xr);
        let apart = (planets[0].orbit_radius * xr.range(0.12, 0.2)).max((star.standoff + c.radius) * 6.0);
        let room = apart / (planets[0].orbit_radius * 0.1);
        if room > 1.0 {
            for p in planets.iter_mut() {
                p.orbit_radius *= room;
            }
        }
        // (the old "wide" binaries' draw, kept so the rest stays as it was)
        let _ = xr.f64();
        Companion { name: format!("{} B", sys.name), star: c, orbit_radius: apart, phase: xr.range(0.0, std::f64::consts::TAU), close: true }
    });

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
    // (the more settled the system, the more people: a hundredfold
    // between the frontier and the core)
    let settled = sys.settled as f64;
    let shift = match sys.band {
        // (the Foundation's worlds: billions, every one)
        Band::Core => 3.0,
        // (the Frontier's and the New Colonies': a few thousand to a few
        // hundred thousand)
        Band::Frontier => -2.5,
        Band::Colonies => -3.5,
        _ => (settled - 0.55) * 2.6,
    };
    let population = 10f64.powf(prng.range(lo + shift, hi + shift).clamp(4.0, 10.3));
    let station = StationInfo {
        name: format!("{} {}", make_name(&mut rng), suffix),
        parent: StationParent::Planet(planet),
        planet,
        orbit_radius: planets[planet].radius * rng.range(1.8, 2.6),
        phase: rng.range(0.0, std::f64::consts::TAU),
        economy,
        seed: rng.next_u64(),
        population,
        shipyard: false,
        band: sys.band,
        owner: None,
        produce: None,
    };
    let shipyard = station.size() >= 0.82;
    let station = StationInfo { shipyard, ..station };

    // Looks, rings, moons and asteroids come from generators of their own,
    // seeded from each planet's seed and the system's, so everything above
    // stays as it was.
    let station_planet = station.planet;
    for (i, p) in planets.iter_mut().enumerate() {
        dress_planet(p, i == station_planet, station.orbit_radius, star.mu, temperate);
    }
    let asteroids = belt(sys.seed, &planets);

    // Which stations there are, from a generator of their own: none past
    // the frontier; within it the main one (always by a settled ocean
    // world; elsewhere the likelier the more settled the system), and up
    // to three small mining stations round moons and rocks, more the more
    // settled.
    let mut srng = Rng::new(sys.seed ^ 0x57A7_10E5);
    let mut stations = Vec::new();
    let roll = srng.f64();
    let main = match sys.band {
        Band::Core => true,
        Band::Heartlands => planets[station.planet].kind == PlanetKind::Ocean || roll < 0.3 + 0.65 * settled,
        // (the Frontier's and the New Colonies' stations few and far
        // between)
        Band::Frontier => roll < 0.45,
        Band::Colonies => roll < 0.22,
        Band::Unknown => false,
    };
    if main {
        stations.push(station);
    }
    // the rocks and moons a mining station could work: asteroids with ore,
    // moons of ice or bare rock
    let mut sites: Vec<(StationParent, f64, usize, Option<usize>)> = Vec::new();
    for (k, p) in planets.iter().enumerate() {
        for (m, s) in p.moons.iter().enumerate() {
            let good = s.ore.or(match s.look {
                Look::Ice => Some(crate::market::ICE),
                Look::Barren => Some(crate::market::NICKEL_IRON),
                _ => None,
            });
            if good.is_some() {
                sites.push((StationParent::Moon(k, m), s.radius, k, good));
            }
        }
    }
    for (a, s) in asteroids.iter().enumerate() {
        if s.ore.is_some() {
            // (the planet nearest its orbit)
            let near = (0..planets.len()).min_by(|&x, &y| (planets[x].orbit_radius - s.orbit_radius).abs().partial_cmp(&(planets[y].orbit_radius - s.orbit_radius).abs()).unwrap()).unwrap_or(0);
            sites.push((StationParent::Belt(a), s.radius, near, s.ore));
        }
    }
    let wanted = match sys.band {
        Band::Unknown => 0,
        Band::Colonies => (srng.f64() < 0.15) as usize,
        Band::Frontier => (srng.f64() < 0.35) as usize,
        _ => (settled * 2.6 + srng.f64() * 0.9 - 0.35).floor().clamp(0.0, 3.0) as usize,
    };
    for _ in 0..wanted.min(sites.len()) {
        let k = srng.int(0, sites.len() as i64 - 1) as usize;
        let (parent, radius, planet, produce) = sites.remove(k);
        let suffix = *srng.pick(&["Mining Station", "Mine", "Rig", "Works", "Outpost"]);
        stations.push(StationInfo {
            name: format!("{} {}", make_name(&mut srng), suffix),
            parent,
            planet,
            orbit_radius: radius * srng.range(2.2, 3.0),
            phase: srng.range(0.0, std::f64::consts::TAU),
            economy: Economy::Mining,
            seed: srng.next_u64(),
            population: 10f64.powf(srng.range(3.0, 4.6)),
            shipyard: false,
            band: sys.band,
            owner: None,
            produce,
        });
    }

    // a raiders' haven has a yard of its own (what it sells, it took)
    if let Some(main) = stations.first_mut() {
        if main.produce.is_none() && crate::factions::station_owner(main).is_some_and(|f| crate::factions::raiders().any(|r| r == f)) {
            main.shipyard = true;
        }
    }
    // the Foundation: every corporation's great spaceports, two or three
    // to a system (the main station one of them), round its other worlds
    if sys.band == Band::Core {
        let mut frng = Rng::new(sys.seed ^ 0xF0_0DA7);
        let corps = crate::factions::corporations();
        let k = (sys.seed % corps.len() as u64) as usize;
        if let Some(main) = stations.first_mut() {
            main.owner = Some(corps[k]);
            main.shipyard = true;
        }
        let hub_planet = stations.first().map_or(usize::MAX, |s| s.planet);
        let mut worlds: Vec<usize> = (0..planets.len()).filter(|&p| p != hub_planet).collect();
        for (j, step) in [2usize, 4].into_iter().enumerate() {
            let planet = if worlds.is_empty() { hub_planet.min(planets.len() - 1) } else { worlds.remove(frng.int(0, worlds.len() as i64 - 1) as usize) };
            let suffix = *frng.pick(&["Spaceport", "Starport", "Gate", "Hub"]);
            stations.push(StationInfo {
                name: format!("{} {}", make_name(&mut frng), suffix),
                parent: StationParent::Planet(planet),
                planet,
                // (round the same world as the main one: further out)
                orbit_radius: planets[planet].radius * if planet == hub_planet { 3.6 + j as f64 } else { frng.range(1.8, 2.6) },
                phase: frng.range(0.0, std::f64::consts::TAU),
                economy,
                seed: frng.next_u64(),
                population: 10f64.powf(frng.range(9.4, 10.2)),
                shipyard: true,
                band: Band::Core,
                owner: Some(corps[(k + step) % corps.len()]),
                produce: None,
            });
        }
    }

    SystemInfo {
        star,
        companion,
        planets,
        stations,
        asteroids,
    }
}

/// how dense a small body of this look is, kg/m^3: icy bodies light,
/// carbonaceous ones lighter still (porous), stony ones middling, metal
/// ones heavy
fn density(look: Look) -> f64 {
    match look {
        Look::Ice => 1800.0,
        Look::Rock => 2700.0,
        Look::Carbonaceous => 1700.0,
        Look::Metallic => 5300.0,
        _ => 3200.0,
    }
}

/// a body's G*M from its size and density
fn body(radius: f64, density: f64) -> f64 {
    sphere_mu(radius, density)
}

/// A planet's look, tilt, rings and moons.
fn dress_planet(p: &mut PlanetInfo, has_station: bool, station_orbit: f64, star_mu: f64, temperate: f64) {
    let mut rng = Rng::new(p.seed ^ 0xD8E5_5ED0);
    let rel = p.orbit_radius / temperate;
    p.look = match p.kind {
        PlanetKind::Ocean => Look::Terran,
        PlanetKind::Ice => Look::Ice,
        PlanetKind::Gas => {
            let r = rng.f64();
            if rel > 4.0 && r < 0.5 {
                Look::IceGiant
            } else if r < 0.55 {
                Look::Jovian
            } else if r < 0.8 {
                Look::Saturnian
            } else {
                Look::IceGiant
            }
        }
        PlanetKind::Rocky => {
            let r = rng.f64();
            if rel < 0.45 && r < 0.5 {
                Look::Lava
            } else if r < 0.35 {
                Look::Desert
            } else if r < 0.5 && !has_station {
                Look::Toxic
            } else {
                Look::Barren
            }
        }
    };
    let giant = p.kind == PlanetKind::Gas;
    p.tilt = if giant { rng.range(0.15, 0.5) } else { rng.range(0.0, 0.35) };
    p.tilt_dir = rng.range(0.0, std::f64::consts::TAU);
    // rings: most gas giants, now and then an ice world
    let ringed = match p.look {
        Look::Saturnian => true,
        _ if giant => rng.f64() < 0.45,
        Look::Ice => rng.f64() < 0.15,
        _ => false,
    };
    if ringed {
        let inner = rng.range(1.3, 1.6);
        p.rings = Some(Rings {
            inner,
            outer: inner + rng.range(0.6, 1.3),
            seed: rng.next_u64(),
        });
    }
    // moons, and small captured asteroids, out to a third of the Hill
    // sphere; clear of the rings and the station
    let hill = p.orbit_radius * (p.mu / (3.0 * star_mu)).cbrt();
    let limit = hill * 0.35;
    let (n_moons, n_rocks) = match p.kind {
        PlanetKind::Gas => (rng.int(1, 5), rng.int(0, 3)),
        PlanetKind::Ice => (rng.int(0, 2), rng.int(0, 1)),
        _ => (rng.int(0, 2), rng.int(0, 2)),
    };
    let mut r = p.radius * rng.range(3.5, 5.0);
    if let Some(rings) = p.rings {
        r = r.max(p.radius * rings.outer * 1.5);
    }
    if has_station {
        r = r.max(station_orbit * 2.5);
    }
    let mut kinds: Vec<bool> = (0..n_moons).map(|_| false).chain((0..n_rocks).map(|_| true)).collect();
    // rocks mixed in among the moons
    for k in (1..kinds.len()).rev() {
        let j = rng.int(0, k as i64) as usize;
        kinds.swap(k, j);
    }
    for asteroid in kinds {
        if r > limit {
            break;
        }
        let (radius, look) = if asteroid {
            (10f64.powf(rng.range(3.3, 4.6)), Look::Rock)
        } else {
            let max = (p.radius * 0.3).min(2.6e6);
            let radius = rng.range(0.15, 1.0) * max;
            let look = if p.kind == PlanetKind::Gas {
                *rng.pick(&[Look::Ice, Look::Ice, Look::Barren, Look::Lava, Look::Toxic])
            } else if rel > 1.6 {
                Look::Ice
            } else {
                Look::Barren
            };
            (radius.max(1.5e5), look)
        };
        let name = if asteroid { format!("{} {}", make_name(&mut rng), rng.int(100, 9999)) } else { make_name(&mut rng) };
        // (drawn in the order the fields used to be)
        let phase = rng.range(0.0, std::f64::consts::TAU);
        let seed = rng.next_u64();
        let ore = asteroid.then(|| asteroid_ore(seed, rel > 1.6 || p.kind == PlanetKind::Gas));
        let look = ore.map_or(look, ore_look);
        p.moons.push(Satellite {
            name,
            look,
            radius,
            mu: body(radius, density(look)),
            orbit_radius: r,
            phase,
            seed,
            asteroid,
            ore,
        });
        r *= rng.range(1.4, 2.0);
    }
}

/// An asteroid belt, in about half the systems: its larger rocks, between
/// the last rocky world and the next one out (or beyond the last).
fn belt(seed: u64, planets: &[PlanetInfo]) -> Vec<Satellite> {
    let mut rng = Rng::new(seed ^ 0xBE17_A57E);
    if rng.f64() < 0.45 {
        return Vec::new();
    }
    let k = planets.iter().rposition(|p| matches!(p.kind, PlanetKind::Rocky | PlanetKind::Ocean)).unwrap_or(0);
    let centre = match planets.get(k + 1) {
        Some(next) => (planets[k].orbit_radius * next.orbit_radius).sqrt(),
        None => planets[k].orbit_radius * 1.6,
    };
    let n = rng.int(3, 7);
    (0..n)
        .map(|_| {
            let radius = 10f64.powf(rng.range(3.8, 5.6));
            let name = format!("{} {}", make_name(&mut rng), rng.int(100, 9999));
            let orbit_radius = centre * rng.range(0.9, 1.1);
            let phase = rng.range(0.0, std::f64::consts::TAU);
            let seed = rng.next_u64();
            let ore = asteroid_ore(seed, false);
            Satellite {
                name,
                look: ore_look(ore),
                radius,
                mu: body(radius, density(ore_look(ore))),
                orbit_radius,
                phase,
                seed,
                asteroid: true,
                ore: Some(ore),
            }
        })
        .collect()
}

#[cfg(test)]
mod survey {
    use super::*;

    /// Prints what the galaxy holds: `cargo test survey -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn survey() {
        let g = generate_galaxy(GALAXY_SEED);
        let (mut rings, mut moons, mut rocks, mut belts) = (0, 0, 0, 0);
        let mut looks = std::collections::BTreeMap::new();
        for (i, s) in g.systems.iter().enumerate() {
            let info = generate_system(s);
            for p in &info.planets {
                *looks.entry(format!("{:?}", p.look)).or_insert(0) += 1;
                rings += p.rings.is_some() as usize;
                moons += p.moons.iter().filter(|m| !m.asteroid).count();
                rocks += p.moons.iter().filter(|m| m.asteroid).count();
            }
            belts += (!info.asteroids.is_empty()) as usize;
            let d = s.pos.distance(g.systems[g.start].pos);
            if d < 8.0 {
                let desc: Vec<String> = info
                    .planets
                    .iter()
                    .map(|p| format!("{:?}{}{}", p.look, if p.rings.is_some() { "+R" } else { "" }, if p.moons.is_empty() { String::new() } else { format!("({})", p.moons.len()) }))
                    .collect();
                println!("{i:3} {:12} {d:4.1} ly  belt {}  {}", s.name, info.asteroids.len(), desc.join(" "));
            }
        }
        println!("{looks:?}\nrings {rings}, moons {moons}, captured rocks {rocks}, belts {belts}");
    }

    /// Neutron stars and binaries turn up, but the start stays an ordinary
    /// star with an inhabited world.
    #[test]
    fn neutron_stars_and_binaries() {
        let g = generate_galaxy(GALAXY_SEED);
        let infos: Vec<SystemInfo> = g.systems.iter().map(generate_system).collect();
        let neutron = infos.iter().filter(|i| i.star.class == StarClass::N).count();
        let binary = infos.iter().filter(|i| i.companion.is_some()).count();
        let close = infos.iter().filter(|i| i.companion.as_ref().is_some_and(|c| c.close)).count();
        assert!(neutron >= 4 && binary >= 20 && close >= 5, "{neutron} neutron, {binary} binary, {close} close");
        assert_ne!(infos[g.start].star.class, StarClass::N);
        for i in &infos {
            if let Some(c) = i.companion.as_ref().filter(|c| c.close) {
                // inside the first planet's orbit, well clear of the star
                assert!(c.orbit_radius < i.planets[0].orbit_radius * 0.5 && c.orbit_radius > i.star.standoff * 3.0);
            }
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// Some systems have no station, many a mining station or two round
    /// moons and rocks; the start has its main station; only big stations
    /// of worlds (and the raiders' havens) have shipyards, and a mining station ships what its rock
    /// is.
    #[test]
    fn stations_vary_by_system() {
        let g = generate_galaxy(GALAXY_SEED);
        assert!(generate_system(&g.systems[g.start]).hub().is_some_and(|h| h.shipyard));
        let (mut none, mut mining, mut yards) = (0, 0, 0);
        for sys in &g.systems {
            let info = generate_system(sys);
            if info.stations.is_empty() {
                none += 1;
            }
            for st in &info.stations {
                if st.produce.is_some() {
                    mining += 1;
                    assert!(!st.shipyard && st.economy == Economy::Mining);
                }
                if st.shipyard {
                    yards += 1;
                    // (a big station's, or a raiders' haven's)
                    let haven = crate::factions::station_owner(st).is_some_and(|f| crate::factions::raiders().any(|r| r == f));
                    assert!((st.size() >= 0.82 || haven) && matches!(st.parent, StationParent::Planet(_)));
                }
            }
        }
        assert!(none > 0 && mining > 0 && yards > 0, "{none} without, {mining} mining, {yards} yards");
        eprintln!("{} systems: {none} without a station, {mining} mining stations, {yards} shipyards", g.systems.len());
    }
}
