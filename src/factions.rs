//! The factions that run the galaxy: six corporations, two each mining,
//! trading and policing it, and a pirate syndicate preying on them all.
//! Every station and every ship of the traffic belongs to one, or to none
//! (unaffiliated); each has a logo. The player stands with each from
//! -100 (hated) to 100 (trusted): selling at a faction's station raises
//! it, destroying one of its ships drops it hard; a faction that
//! dislikes you is quick to attack, and its stations shut their ports to
//! you. The Factions screen (U) lists them, with the player's standing.

use bevy::prelude::*;

/// what a faction does
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Mining,
    Trading,
    Police,
    Pirate,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Mining => "mining",
            Kind::Trading => "trading",
            Kind::Police => "policing",
            Kind::Pirate => "piracy",
        }
    }
}

pub struct Faction {
    pub name: &'static str,
    /// a short tag, for the Target window
    pub tag: &'static str,
    pub kind: Kind,
    pub colour: [f32; 3],
    pub about: &'static str,
    /// where the player stands with it at the start of a run
    pub start: f32,
    /// it raids: it keeps a few remote stations (havens), and flies fast
    /// attack ships from them on scavenger runs (jump to a system near,
    /// wait by its star, fall on whatever comes, and take its cargo home)
    pub raids: bool,
}

pub const N_FACTIONS: usize = 7;
pub const PIRATES: u8 = 6;

pub const FACTIONS: [Faction; N_FACTIONS] = [
    Faction {
        name: "Deepcore Extraction",
        tag: "DCX",
        kind: Kind::Mining,
        colour: [1.0, 0.55, 0.15],
        about: "The biggest of the asteroid miners: rigs and ore haulers in every belt worth working, and a grudge against anyone who poaches its rocks.",
        start: 0.0,
        raids: false,
    },
    Faction {
        name: "Halvorsen Minerals",
        tag: "HMC",
        kind: Kind::Mining,
        colour: [0.95, 0.85, 0.3],
        about: "An old family firm of ice and metal miners, small stations on far moons, slow to trust and slow to forget.",
        start: 0.0,
        raids: false,
    },
    Faction {
        name: "Meridian Trade Combine",
        tag: "MTC",
        kind: Kind::Trading,
        colour: [0.35, 0.6, 1.0],
        about: "The great merchant house: it owns most of the orbital cities and the freighters between them, and likes a trader who keeps its markets moving.",
        start: 10.0,
        raids: false,
    },
    Faction {
        name: "Lantern Freight Lines",
        tag: "LFL",
        kind: Kind::Trading,
        colour: [0.3, 0.9, 0.85],
        about: "Haulers of everything to everywhere, fast couriers and long-haul barges; its captains talk to each other.",
        start: 0.0,
        raids: false,
    },
    Faction {
        name: "Aegis Security Directorate",
        tag: "ASD",
        kind: Kind::Police,
        colour: [0.85, 0.88, 0.95],
        about: "The corporations' police: patrols that keep the lanes open and the pirates down, and take a dim view of anyone who shoots first.",
        start: 10.0,
        raids: false,
    },
    Faction {
        name: "Vanguard Compact",
        tag: "VGC",
        kind: Kind::Police,
        colour: [0.9, 0.2, 0.2],
        about: "A navy for hire, guarding the systems that pay it; hard men in heavy ships, quicker on the trigger than Aegis.",
        start: 0.0,
        raids: false,
    },
    Faction {
        name: "Black Comet Syndicate",
        tag: "BCS",
        kind: Kind::Pirate,
        colour: [0.7, 0.3, 0.95],
        about: "Pirates: raiders who take what they want from freighters and miners alike, and see a lone ship as cargo with a crew.",
        start: 0.0,
        raids: true,
    },
];

/// a faction's colour (none: the maps' station cyan)
pub fn colour_of(f: Option<u8>) -> Color {
    f.map_or(Color::srgb(0.6, 0.95, 1.0), |f| {
        let c = FACTIONS[f as usize].colour;
        Color::srgb(c[0], c[1], c[2])
    })
}

/// whether a station of `owner`'s turns a pilot of these standings away
pub fn shuts_out(standing: &[f32; N_FACTIONS], owner: Option<u8>) -> bool {
    owner.is_some_and(|f| standing[f as usize] <= REFUSE)
}

/// a faction's tag, or "IND" (independent)
pub fn tag_of(f: Option<u8>) -> &'static str {
    f.map_or("IND", |f| FACTIONS[f as usize].tag)
}

/// A faction's name, or "unaffiliated".
pub fn name(f: Option<u8>) -> &'static str {
    f.map_or("unaffiliated", |f| FACTIONS[f as usize].name)
}

/// A hash of `seed`, 0..1.
fn hash(seed: u64, salt: u64) -> f64 {
    ((seed ^ salt).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f64 / (1u64 << 24) as f64
}

/// the factions that raid
pub fn raiders() -> impl Iterator<Item = u8> {
    (0..N_FACTIONS as u8).filter(|&f| FACTIONS[f as usize].raids)
}

/// Who owns a station (from its seed, and what it is): a mining station a
/// mining corporation's (or nobody's); a world's station mostly a
/// trading house's, sometimes a navy's, now and then a raiding faction's
/// haven, or nobody's.
pub fn station_owner(st: &crate::galaxy::StationInfo) -> Option<u8> {
    let u = hash(st.seed, 0xFAC7_10);
    if st.produce.is_some() {
        if u < 0.45 {
            Some(0)
        } else if u < 0.85 {
            Some(1)
        } else {
            None
        }
    } else if u < 0.35 {
        Some(2)
    } else if u < 0.6 {
        Some(3)
    } else if u < 0.75 {
        Some(4)
    } else if u < 0.88 {
        Some(5)
    } else if u < 0.96 {
        // (a haven: of one of the raiding factions)
        let r: Vec<u8> = raiders().collect();
        (!r.is_empty()).then(|| r[(hash(st.seed, 0x4A7E_11) * r.len() as f64) as usize % r.len()])
    } else {
        None
    }
}

/// Who a ship of the traffic flies for, from a roll 0..1: a warship on
/// patrol a navy's, or its own; a freighter a trading house's mostly; a
/// miner a mining corporation's. (Raiders fly from their havens.)
pub fn ship_owner(warship: bool, miner: bool, u: f64) -> Option<u8> {
    if miner {
        if u < 0.5 {
            Some(0)
        } else if u < 0.9 {
            Some(1)
        } else {
            None
        }
    } else if warship {
        if u < 0.52 {
            Some(4)
        } else if u < 0.92 {
            Some(5)
        } else {
            None
        }
    } else if u < 0.38 {
        Some(2)
    } else if u < 0.72 {
        Some(3)
    } else {
        None
    }
}

/// at or below this standing a faction's stations turn you away
pub const REFUSE: f32 = -40.0;

/// Does station `st` refuse the player docking: what it says if so.
pub fn refuses(ship: &crate::player::Ship, model: &crate::world::SystemModel, st: usize) -> Option<String> {
    // (wanted here: its defence force after you)
    if ship.wanted == Some(model.index) && Some(st) == model.hub {
        return Some(format!("{} refuses you docking: its defence force is after you.", model.bodies[st].name));
    }
    let f = station_owner(model.station_info(st))?;
    let s = ship.standing[f as usize];
    (s <= REFUSE).then(|| format!("{} ({}) refuses you docking: your standing with it is {s:+.0}.", model.bodies[st].name, FACTIONS[f as usize].name))
}

/// Selling `value` cr of goods at a station of faction `f`: in its favour
/// a little (a point for every 2,000 cr).
pub fn on_sale(standing: &mut [f32; N_FACTIONS], f: Option<u8>, value: i64) {
    if let Some(f) = f {
        let s = &mut standing[f as usize];
        *s = (*s + value as f32 / 2000.0).min(100.0);
    }
}

/// The player has fired on a ship of faction `f` (it fights back now).
pub fn on_attack(standing: &mut [f32; N_FACTIONS], f: Option<u8>) {
    if let Some(f) = f {
        bump(standing, f, -5.0);
    }
}

/// The player has destroyed a ship of faction `f`: its own hate it for
/// it, and the police frown on it (but thank you for a pirate).
pub fn on_kill(standing: &mut [f32; N_FACTIONS], f: Option<u8>) {
    match f {
        // a raiding faction's: it the colder, the police the warmer
        Some(f) if FACTIONS[f as usize].raids => {
            bump(standing, f, -15.0);
            bump(standing, 4, 6.0);
            bump(standing, 5, 6.0);
        }
        Some(f) => {
            bump(standing, f, -25.0);
            for p in [4u8, 5] {
                if p != f {
                    bump(standing, p, -10.0);
                }
            }
        }
        None => {
            bump(standing, 4, -5.0);
            bump(standing, 5, -5.0);
        }
    }
}

/// The player has driven raiders off a ship of faction `f` (shot one down
/// while it was after it): its faction the warmer for it.
pub fn on_rescue(standing: &mut [f32; N_FACTIONS], f: Option<u8>) {
    if let Some(f) = f {
        bump(standing, f, 6.0);
    }
}

fn bump(standing: &mut [f32; N_FACTIONS], f: u8, by: f32) {
    let s = &mut standing[f as usize];
    *s = (*s + by).clamp(-100.0, 100.0);
}

/// how near an armed ship must be to take against the player, m, and how
/// often each one may (game s)
const GRUDGE_RANGE: f64 = 40_000.0;
const GRUDGE_EVERY: f64 = 30.0;

/// The traffic's armed ships near the player take against it now and
/// then, the likelier the lower its standing with their faction: a
/// warship below -20 (more and more so down to -100), a freighter only
/// when hated (below -60). One that does comes for the player as if
/// fired on.
pub fn grudges(clock: Res<crate::player::SimClock>, ship: Res<crate::player::Ship>, mut fleet: ResMut<crate::npc::Fleet>, mut msg: ResMut<crate::player::Message>, mut next: Local<f64>) {
    let t = clock.t;
    if t < *next || ship.docked || ship.wrecked.is_some() {
        return;
    }
    *next = t + GRUDGE_EVERY;
    let near: Vec<u32> = fleet.live_states().filter(|(_, p, _, _, docked)| !docked && (*p - ship.pos).length() < GRUDGE_RANGE).map(|s| s.0).collect();
    for id in near {
        let Some(n) = fleet.npc(id) else { continue };
        let Some(f) = n.faction else { continue };
        // (a pirate with a bounty on it keeps its head down)
        if fleet.quarry.contains(&id) || n.alert_until > t || !(n.arms.railgun > 0 || !n.arms.missiles.is_empty() || !n.arms.turrets.is_empty()) {
            continue;
        }
        let s = ship.standing[f as usize];
        let p = if n.is_warship() { ((-s - 20.0) / 80.0).clamp(0.0, 1.0) } else { ((-s - 60.0) / 40.0).clamp(0.0, 1.0) * 0.5 };
        if p <= 0.0 || crate::systems::roll() >= p as f64 {
            continue;
        }
        let name = n.name.clone();
        crate::weapons::alert(&mut fleet, id, t);
        msg.show(format!("{name} ({}) is coming for you!", FACTIONS[f as usize].name));
    }
}

/// The player's standing with each faction, -100 to 100.
pub fn start_standing() -> [f32; N_FACTIONS] {
    std::array::from_fn(|k| FACTIONS[k].start)
}

/// A word for a standing.
pub fn word(s: f32) -> &'static str {
    match s {
        s if s <= -60.0 => "hated",
        s if s <= -25.0 => "hostile",
        s if s < 10.0 => "neutral",
        s if s < 50.0 => "friendly",
        _ => "trusted",
    }
}

/// red (hated) through grey to green (trusted)
pub fn colour(s: f32) -> Color {
    let k = (s / 100.0).clamp(-1.0, 1.0);
    if k < 0.0 {
        Color::srgb(0.6 - 0.4 * k, 0.6 + 0.3 * k, 0.6 + 0.35 * k)
    } else {
        Color::srgb(0.6 - 0.05 * k, 0.6 + 0.4 * k, 0.6 + 0.05 * k)
    }
}

/// A faction's logo, white on clear (tinted with its colour where it is
/// shown), `LOGO` px square.
pub const LOGO: u32 = 48;

pub fn logo(f: usize) -> Image {
    logo_canvas(f).image()
}

fn logo_canvas(f: usize) -> crate::wire::Canvas {
    let mut c = crate::wire::Canvas::new(LOGO, LOGO);
    let w = c.w as f32;
    let m = w * 0.5;
    let white = [255, 255, 255, 255];
    let soft = [255, 255, 255, 150];
    let r = w * 0.42;
    // (a ring round each, but the pirates')
    if f != PIRATES as usize {
        c.arc((m, m), r, 0.0, std::f32::consts::TAU, white);
        c.arc((m, m), r - 2.0, 0.0, std::f32::consts::TAU, soft);
    }
    let pt = |a: f32, rr: f32| (m + rr * a.cos(), m + rr * a.sin());
    match f {
        // Deepcore: a pick over a cut gem
        0 => {
            for (a, b) in [((0.3, 0.45), (0.5, 0.25)), ((0.5, 0.25), (0.7, 0.45)), ((0.3, 0.45), (0.5, 0.75)), ((0.7, 0.45), (0.5, 0.75)), ((0.3, 0.45), (0.7, 0.45))] {
                c.line((w * a.0, w * a.1), (w * b.0, w * b.1), white);
            }
            c.line((w * 0.25, w * 0.75), (w * 0.62, w * 0.38), white);
            c.arc((w * 0.62, w * 0.38), w * 0.12, -2.3, 0.6, white);
        }
        // Halvorsen: twin peaks with a snow line
        1 => {
            for (a, b) in [((0.2, 0.72), (0.42, 0.3)), ((0.42, 0.3), (0.56, 0.55)), ((0.48, 0.42), (0.62, 0.38)), ((0.62, 0.38), (0.8, 0.72)), ((0.2, 0.72), (0.8, 0.72))] {
                c.line((w * a.0, w * a.1), (w * b.0, w * b.1), white);
            }
            c.line((w * 0.34, w * 0.45), (w * 0.5, w * 0.45), soft);
        }
        // Meridian: a globe, its meridian and equator, an orbit
        2 => {
            c.arc((m, m), w * 0.24, 0.0, std::f32::consts::TAU, white);
            c.line((m, m - w * 0.24), (m, m + w * 0.24), white);
            c.line((m - w * 0.24, m), (m + w * 0.24, m), white);
            for k in 0..24 {
                let a0 = k as f32 / 24.0 * std::f32::consts::TAU;
                let a1 = (k + 1) as f32 / 24.0 * std::f32::consts::TAU;
                let p = |a: f32| (m + w * 0.34 * a.cos(), m + w * 0.12 * a.sin() - w * 0.02);
                c.line(p(a0), p(a1), soft);
            }
        }
        // Lantern: three chevrons, onward
        3 => {
            for k in 0..3 {
                let x = w * (0.3 + 0.15 * k as f32);
                c.line((x, w * 0.3), (x + w * 0.14, m), white);
                c.line((x + w * 0.14, m), (x, w * 0.7), white);
            }
        }
        // Aegis: a shield with a bar
        4 => {
            let s = [(0.3, 0.28), (0.7, 0.28), (0.7, 0.5), (0.5, 0.76), (0.3, 0.5), (0.3, 0.28)];
            for k in 0..s.len() - 1 {
                c.line((w * s[k].0, w * s[k].1), (w * s[k + 1].0, w * s[k + 1].1), white);
            }
            c.line((m, w * 0.32), (m, w * 0.68), white);
            c.line((w * 0.36, w * 0.45), (w * 0.64, w * 0.45), white);
        }
        // Vanguard: a five-pointed star
        5 => {
            let pts: Vec<(f32, f32)> = (0..5).map(|k| pt(-std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU / 5.0, r * 0.72)).collect();
            for k in 0..5 {
                c.line(pts[k], pts[(k + 2) % 5], white);
            }
        }
        // the Black Comet: a comet, its head and tails, slashed across
        _ => {
            c.arc((w * 0.66, w * 0.34), w * 0.11, 0.0, std::f32::consts::TAU, white);
            for (d, col) in [(0.0f32, white), (0.08, soft), (-0.08, soft)] {
                c.line((w * 0.58, w * 0.42 + w * d * 0.5), (w * 0.18, w * 0.82 + w * d), col);
            }
            c.line((w * 0.2, w * 0.2), (w * 0.8, w * 0.8), white);
        }
    }
    c
}

/// size of a graffiti picture, px square
const SPRAY: usize = 128;

/// Faction `f`'s logo as sprayed on a hull: the lines shaky and fat, a
/// black outline round them, a haze of overspray, paint dripping from the
/// strokes' undersides and spattered about, a little askew. White paint
/// (tinted with the faction's colour where it is shown), the outline
/// black.
pub fn graffiti(f: usize) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let c = logo_canvas(f);
    let (lw, px) = (c.w as usize, c.pixels());
    let n = SPRAY;
    let hash = |x: usize, y: usize, k: usize| -> f32 {
        let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ ((k + f * 977) as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
        h ^= h >> 31;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 29;
        (h & 0xFFFF) as f32 / 65535.0
    };
    // the logo, sampled shakily (a hand's wobble) and tilted
    let tilt = (hash(1, 2, 3) - 0.5) * 0.5;
    let (ts, tc) = tilt.sin_cos();
    let mut core = vec![false; n * n];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32 - 0.5, y as f32 / n as f32 - 0.5);
            let (u, v) = (u * tc - v * ts, u * ts + v * tc);
            let wob = 0.012 * ((y as f32 * 0.13 + f as f32).sin() + (x as f32 * 0.09).cos());
            let (u, v) = ((u * 1.15 + 0.5 + wob) * lw as f32, (v * 1.15 + 0.5 - wob) * lw as f32);
            if u >= 0.0 && v >= 0.0 && (u as usize) < lw && (v as usize) < lw {
                core[y * n + x] = px[((v as usize) * lw + u as usize) * 4 + 3] > 60;
            }
        }
    }
    let grow = |m: &[bool], r: i32| -> Vec<bool> {
        let mut o = vec![false; n * n];
        for y in 0..n as i32 {
            for x in 0..n as i32 {
                'p: for dy in -r..=r {
                    for dx in -r..=r {
                        let (a, b) = (x + dx, y + dy);
                        if dx * dx + dy * dy <= r * r && a >= 0 && b >= 0 && a < n as i32 && b < n as i32 && m[b as usize * n + a as usize] {
                            o[y as usize * n + x as usize] = true;
                            break 'p;
                        }
                    }
                }
            }
        }
        o
    };
    let paint = grow(&core, 2);
    let outline = grow(&paint, 2);
    let haze = grow(&outline, 4);
    let mut img = vec![0u8; n * n * 4];
    let put = |img: &mut Vec<u8>, x: usize, y: usize, rgb: u8, a: f32| {
        let i = (y * n + x) * 4;
        let old = img[i + 3] as f32 / 255.0;
        if a > old || rgb == 255 {
            img[i..i + 3].copy_from_slice(&[rgb, rgb, rgb]);
            img[i + 3] = (a.max(old).clamp(0.0, 1.0) * 255.0) as u8;
        }
    };
    for y in 0..n {
        for x in 0..n {
            let k = y * n + x;
            if paint[k] {
                // (the edge flecked, as a can leaves it)
                let edge = !(grow_at(&paint, n, x, y));
                put(&mut img, x, y, 255, if edge { 0.6 + 0.4 * hash(x, y, 1) } else { 0.9 + 0.1 * hash(x, y, 1) });
            } else if outline[k] {
                put(&mut img, x, y, 10, 0.75 + 0.25 * hash(x, y, 2));
            } else if haze[k] && hash(x, y, 3) < 0.45 {
                put(&mut img, x, y, 255, 0.12 + 0.18 * hash(x, y, 4));
            }
        }
    }
    // drips, down from the strokes' undersides
    for y in 0..n - 1 {
        for x in 0..n {
            if paint[y * n + x] && !paint[(y + 1) * n + x] && hash(x, y, 5) < 0.05 {
                let len = 4 + (hash(x, y, 6) * 18.0) as usize;
                for d in 1..len {
                    let yy = y + d;
                    if yy >= n {
                        break;
                    }
                    let a = 0.9 * (1.0 - d as f32 / len as f32).sqrt();
                    put(&mut img, x, yy, 255, a);
                    if d + 2 < len {
                        put(&mut img, (x + 1).min(n - 1), yy, 255, a * 0.7);
                    }
                }
                // a bead at its foot
                let fy = (y + len).min(n - 1);
                put(&mut img, x, fy, 255, 0.8);
                put(&mut img, (x + 1).min(n - 1), fy, 255, 0.8);
            }
        }
    }
    // spatter
    for k in 0..90 {
        let (x, y) = ((hash(k, 0, 7) * n as f32) as usize, (hash(k, 0, 8) * n as f32) as usize);
        if haze[y.min(n - 1) * n + x.min(n - 1)] {
            let r = if hash(k, 0, 9) < 0.2 { 1 } else { 0 };
            for dy in 0..=r {
                for dx in 0..=r {
                    put(&mut img, (x + dx).min(n - 1), (y + dy).min(n - 1), 255, 0.7);
                }
            }
        }
    }
    Image::new(Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 }, TextureDimension::D2, img, TextureFormat::Rgba8UnormSrgb, bevy::asset::RenderAssetUsages::default())
}

/// whether all four neighbours of (x, y) are in `m` (inside, not edge)
fn grow_at(m: &[bool], n: usize, x: usize, y: usize) -> bool {
    x > 0 && y > 0 && x + 1 < n && y + 1 < n && m[y * n + x - 1] && m[y * n + x + 1] && m[(y - 1) * n + x] && m[(y + 1) * n + x]
}

/// A logo's material: the faction's colour, its lines painted on.
/// (made once a faction, and shared)
static DECALS: std::sync::Mutex<Vec<Option<Handle<StandardMaterial>>>> = std::sync::Mutex::new(Vec::new());

fn decal_material(materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, f: u8) -> Handle<StandardMaterial> {
    let mut made = DECALS.lock().unwrap();
    if made.len() < N_FACTIONS {
        made.resize(N_FACTIONS, None);
    }
    if let Some(h) = made[f as usize].as_ref().filter(|h| materials.contains(h.id())) {
        return h.clone();
    }
    let c = FACTIONS[f as usize].colour;
    // paint: matt, a touch lit so it reads in a hull's shadow
    let h = materials.add(StandardMaterial {
        base_color: Color::srgb(c[0], c[1], c[2]),
        base_color_texture: Some(images.add(graffiti(f as usize))),
        alpha_mode: AlphaMode::Blend,
        emissive: LinearRgba::rgb(c[0] * 0.12, c[1] * 0.12, c[2] * 0.12),
        perceptual_roughness: 0.9,
        cull_mode: None,
        ..default()
    });
    made[f as usize] = Some(h.clone());
    h
}

/// A patch of a cylinder's side (radius `r`, round Z), `w` wide round it
/// and `h` long, centred on +Y, facing out: a decal on a round hull.
fn curved_patch(r: f32, w: f32, h: f32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let n = 10;
    let span = w / r;
    let (mut pos, mut nrm, mut uv, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let a = (u - 0.5) * span;
        let out = Vec3::new(a.sin(), a.cos(), 0.0);
        for (v, z) in [(0.0f32, -h * 0.5), (1.0, h * 0.5)] {
            pos.push((out * r + Vec3::Z * z).to_array());
            nrm.push(out.to_array());
            uv.push([u, v]);
        }
    }
    for i in 0..n as u32 {
        let b = i * 2;
        idx.extend([b, b + 2, b + 1, b + 1, b + 2, b + 3]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

/// A ship of faction `f`'s logo, under its model `root`: on top of its
/// cabin's port section (its ports are at the sides and the keel),
/// wrapped round the hull.
pub fn ship_decal(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, class: usize, f: u8) {
    let spec = crate::ships::CLASSES[class].spec();
    let lay = spec.layout();
    let r = spec.cabin.section_r(spec.cabin_r);
    let len = lay.ports_to - lay.ports_from;
    let size = (r * 1.1).min(len * 0.8);
    let m = decal_material(materials, images, f);
    let e = commands
        .spawn((
            Mesh3d(meshes.add(curved_patch(r + 0.03, size, size))),
            MeshMaterial3d(m),
            // (sprayed a little off the top, to one side or the other)
            Transform::from_xyz(0.0, 0.0, (lay.ports_from + lay.ports_to) * 0.5).with_rotation(Quat::from_rotation_z(if class % 2 == 0 { 0.35 } else { -0.35 })),
            bevy::light::NotShadowCaster,
        ))
        .id();
    commands.entity(root).add_child(e);
}

/// A station of faction `f`'s tag: sprayed on a module's hull (radius
/// `r`) where `at` puts it, `size` across.
#[allow(clippy::too_many_arguments)]
pub fn station_decal(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, f: u8, at: Transform, r: f32, size: f32) {
    let m = decal_material(materials, images, f);
    let e = commands.spawn((Mesh3d(meshes.add(curved_patch(r, size, size))), MeshMaterial3d(m), at, bevy::light::NotShadowCaster)).id();
    commands.entity(root).add_child(e);
}

/// The factions' logos, made once.
#[derive(Resource)]
pub struct Logos(pub Vec<Handle<Image>>);

pub fn make_logos(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(Logos((0..N_FACTIONS).map(|f| images.add(logo(f))).collect()));
}

/// The Factions screen (U): open or not.
#[derive(Resource, Default)]
pub struct FactionScreen {
    pub open: bool,
}

#[derive(Component)]
pub struct FactionRoot;
/// a faction's standing on the screen: its bar, its figure
#[derive(Component)]
pub struct StandingFill(usize);
#[derive(Component)]
pub struct StandingText(usize);

const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgb(0.5, 0.65, 0.58);

/// The screen (hidden): a card for each faction, its logo, name, what it
/// does, a line about it, and where the player stands with it.
pub fn spawn_screen(mut commands: Commands, logos: Res<Logos>) {
    commands.insert_resource(FactionScreen::default());
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(18.0)),
                row_gap: Val::Px(8.0),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgb(0.0, 0.02, 0.03)),
            GlobalZIndex(30),
            FactionRoot,
        ))
        .with_children(|r| {
            r.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|h| {
                h.spawn((Text::new("FACTIONS"), TextFont::from_font_size(22.0), TextColor(Color::srgb(1.0, 0.8, 0.4))));
                h.spawn((Text::new("U or Esc: close"), TextFont::from_font_size(13.0), TextColor(DIM)));
            });
            r.spawn((Text::new("Six corporations run the galaxy, two each mining, trading and policing it; the pirates prey on them all. Selling at a faction's station raises your standing with it; destroying its ships drops it hard. Those who dislike you are quick to attack, and their stations turn you away."), TextFont::from_font_size(13.0), TextColor(DIM)));
            // (the cards in a box of the screen's size, scrolling on a small
            // window)
            crate::scroll::scroll_box(r, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), ..default() }, (), |r| {
            for (k, f) in FACTIONS.iter().enumerate() {
                let col = Color::srgb(f.colour[0], f.colour[1], f.colour[2]);
                r.spawn((
                    Node { column_gap: Val::Px(14.0), align_items: AlignItems::Center, padding: UiRect::all(Val::Px(8.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
                    BorderColor::all(col.with_alpha(0.5)),
                    BackgroundColor(Color::srgba(0.0, 0.05, 0.03, 0.92)),
                ))
                .with_children(|c| {
                    c.spawn((ImageNode { image: logos.0[k].clone(), color: col, ..default() }, Node { width: Val::Px(LOGO as f32), height: Val::Px(LOGO as f32), flex_shrink: 0.0, ..default() }));
                    c.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }).with_children(|t| {
                        t.spawn(Node { column_gap: Val::Px(10.0), ..default() }).with_children(|n| {
                            n.spawn((Text::new(f.name), TextFont::from_font_size(16.0), TextColor(col)));
                            n.spawn((Text::new(format!("{} - {}", f.tag, f.kind.label())), TextFont::from_font_size(13.0), TextColor(DIM)));
                        });
                        t.spawn((Text::new(f.about), TextFont::from_font_size(12.0), TextColor(Color::srgb(0.6, 0.75, 0.66))));
                    });
                    // the standing: a bar from -100 to 100, a mark at 0
                    c.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), width: Val::Px(230.0), flex_shrink: 0.0, ..default() }).with_children(|s| {
                        s.spawn((Text::new(""), TextFont::from_font_size(13.0), TextColor(GREEN), StandingText(k)));
                        s.spawn((Node { height: Val::Px(8.0), border: UiRect::all(Val::Px(1.0)), ..default() }, BorderColor::all(GREEN.with_alpha(0.35)), BackgroundColor(GREEN.with_alpha(0.08)))).with_children(|b| {
                            b.spawn((Node { position_type: PositionType::Absolute, left: Val::Percent(50.0), top: Val::Px(0.0), height: Val::Percent(100.0), width: Val::Percent(0.0), ..default() }, BackgroundColor(GREEN), StandingFill(k)));
                            b.spawn((Node { position_type: PositionType::Absolute, left: Val::Percent(50.0), top: Val::Px(-2.0), width: Val::Px(1.0), height: Val::Px(10.0), ..default() }, BackgroundColor(DIM)));
                        });
                    });
                });
            }
            });
        });
}

/// U opens and closes the screen (Esc closes it); fill in the standings.
#[allow(clippy::type_complexity)]
pub fn update(
    keys: Res<ButtonInput<KeyCode>>,
    ship: Res<crate::player::Ship>,
    mut screen: ResMut<FactionScreen>,
    mut root: Single<&mut Node, (With<FactionRoot>, Without<StandingFill>)>,
    mut fills: Query<(&StandingFill, &mut Node, &mut BackgroundColor), Without<FactionRoot>>,
    mut texts: Query<(&StandingText, &mut Text, &mut TextColor)>,
) {
    if keys.just_pressed(KeyCode::KeyU) {
        screen.open = !screen.open;
    }
    if keys.just_pressed(KeyCode::Escape) {
        screen.open = false;
    }
    let want = if screen.open { Display::Flex } else { Display::None };
    if root.display != want {
        root.display = want;
    }
    if !screen.open {
        return;
    }
    for (f, mut node, mut bg) in fills.iter_mut() {
        let s = ship.standing[f.0];
        let k = (s / 100.0).clamp(-1.0, 1.0);
        // (from the middle out: right for good, left for bad)
        let (left, width) = if k >= 0.0 { (50.0, k * 50.0) } else { (50.0 + k * 50.0, -k * 50.0) };
        node.left = Val::Percent(left);
        node.width = Val::Percent(width);
        bg.0 = colour(s);
    }
    for (f, mut t, mut c) in texts.iter_mut() {
        let s = ship.standing[f.0];
        let line = format!("{:+.0}  {}", s, word(s));
        if t.0 != line {
            t.0 = line;
        }
        c.0 = colour(s);
    }
}

#[cfg(test)]
mod dump {
    /// (writes the graffiti out, to look at)
    #[test]
    #[ignore]
    fn dump_graffiti() {
        for k in 0..super::N_FACTIONS {
            let img = super::graffiti(k);
            std::fs::write(format!("{}/g{k}.rgba", std::env::var("OUT").unwrap()), img.data.unwrap()).unwrap();
        }
    }
}
