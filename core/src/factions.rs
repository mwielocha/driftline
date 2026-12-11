//! The factions: who they are, their colours and logos, whose stations
//! and ships are whose, and how the player's standing with them moves.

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
pub fn hash(seed: u64, salt: u64) -> f64 {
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
    use crate::galaxy::Band;
    if st.owner.is_some() {
        return st.owner;
    }
    let u = hash(st.seed, 0xFAC7_10);
    // the raiders' havens out on the Frontier (and now and then in the New
    // Colonies), none further in
    let haven = match st.band {
        Band::Frontier => 0.45,
        Band::Colonies => 0.15,
        _ => 0.0,
    };
    if st.produce.is_none() && hash(st.seed, 0x4A7E_12) < haven {
        let r: Vec<u8> = raiders().collect();
        return (!r.is_empty()).then(|| r[(hash(st.seed, 0x4A7E_11) * r.len() as f64) as usize % r.len()]);
    }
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
    } else {
        None
    }
}

/// the corporations: every faction but the raiders
pub fn corporations() -> Vec<u8> {
    (0..N_FACTIONS as u8).filter(|f| !raiders().any(|r| r == *f)).collect()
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

pub fn bump(standing: &mut [f32; N_FACTIONS], f: u8, by: f32) {
    let s = &mut standing[f as usize];
    *s = (*s + by).clamp(-100.0, 100.0);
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

pub fn logo_canvas(f: usize) -> crate::wire::Canvas {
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
pub const SPRAY: usize = 128;

/// Faction `f`'s logo as sprayed on a hull: the lines shaky and fat, a
/// black outline round them, a haze of overspray, paint dripping from the
/// strokes' undersides and spattered about, a little askew. White paint
/// (tinted with the faction's colour where it is shown), the outline
/// black.
pub fn graffiti(f: usize) -> Image {
    spray(&logo_canvas(f), f)
}

/// A port's number as sprayed by its door: the digits in fat shaky
/// strokes, as a faction's tag is (`spray`).
pub fn port_number(n: usize) -> Image {
    let mut c = crate::wire::Canvas::new(LOGO, LOGO);
    let w = c.w as f32;
    let s = n.to_string();
    let k = s.len() as f32;
    // each digit in a cell, 0..1 across and down, the cells side by side
    let (dw, dh) = ((w * 0.78 / k).min(w * 0.42), w * 0.62);
    let x0 = (w - dw * k) * 0.5;
    let y0 = (w - dh) * 0.5;
    let white = [255, 255, 255, 255];
    for (i, ch) in s.chars().enumerate() {
        let ox = x0 + dw * i as f32;
        let at = |p: (f32, f32)| (ox + dw * (0.12 + 0.76 * p.0), y0 + dh * p.1);
        for stroke in digit_strokes(ch) {
            for seg in stroke.windows(2) {
                // (thickened: a few lines side by side)
                for d in [-1.5f32, 0.0, 1.5] {
                    let (a, b) = (at(seg[0]), at(seg[1]));
                    c.line((a.0 + d, a.1), (b.0 + d, b.1), white);
                    c.line((a.0, a.1 + d), (b.0, b.1 + d), white);
                }
            }
        }
    }
    spray(&c, 31 + n)
}

/// A docking port's label, sprayed on: "DOCKING PORT n" three times over
/// along a strip (to run round the port), white paint with a black
/// outline, overspray and drips, on clear.
pub fn port_label(n: usize) -> Image {
    let text: String = (0..3).map(|_| format!("DOCKING PORT {n}   ")).collect();
    let cells = text.chars().count();
    let (cw, ch) = (28u32, 40u32);
    let mut c = crate::wire::Canvas::new(cw * cells as u32, ch);
    let white = [255, 255, 255, 255];
    let (w, h) = ((cw * 2) as f32, (ch * 2) as f32);
    for (i, chr) in text.chars().enumerate() {
        let ox = w * i as f32;
        // (by hand: each letter a little up or down, leaning its own way)
        let jig = ((i * 7919 + n * 31) % 97) as f32 / 97.0 - 0.5;
        let lean = ((i * 104_729 + n * 17) % 89) as f32 / 89.0 - 0.5;
        let at = |p: (f32, f32)| (ox + w * (0.14 + 0.72 * p.0) + lean * 0.25 * w * (0.5 - p.1), h * (0.14 + 0.62 * p.1 + 0.08 * jig));
        for stroke in letter_strokes(chr) {
            for seg in stroke.windows(2) {
                let (a, b) = (at(seg[0]), at(seg[1]));
                for d in [-1.0f32, 0.0, 1.0] {
                    c.line((a.0 + d, a.1), (b.0 + d, b.1), white);
                    c.line((a.0, a.1 + d), (b.0, b.1 + d), white);
                }
            }
        }
    }
    // sprayed: the strokes fattened, a black outline round them, a haze of
    // overspray, paint dripping from their undersides, spatter
    let (pw, ph) = (c.w as usize, c.h as usize);
    let hash = |x: usize, y: usize, k: usize| -> f32 {
        let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F) ^ ((k + n * 131) as u64).wrapping_mul(0x1656_67B1_9E37_79F9);
        h ^= h >> 31;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= h >> 29;
        (h & 0xFFFF) as f32 / 65535.0
    };
    let core: Vec<bool> = (0..pw * ph).map(|k| c.px[k * 4 + 3] > 0).collect();
    let grow = |m: &[bool], r: i32| -> Vec<bool> {
        let mut o = vec![false; pw * ph];
        for y in 0..ph as i32 {
            for x in 0..pw as i32 {
                'p: for dy in -r..=r {
                    for dx in -r..=r {
                        let (a, b) = (x + dx, y + dy);
                        if dx * dx + dy * dy <= r * r && a >= 0 && b >= 0 && a < pw as i32 && b < ph as i32 && m[b as usize * pw + a as usize] {
                            o[y as usize * pw + x as usize] = true;
                            break 'p;
                        }
                    }
                }
            }
        }
        o
    };
    let paint = grow(&core, 3);
    let outline = grow(&paint, 3);
    let haze = grow(&outline, 5);
    let mut img = vec![0u8; pw * ph * 4];
    let put = |img: &mut Vec<u8>, x: usize, y: usize, rgb: u8, a: f32| {
        let i = (y * pw + x) * 4;
        let old = img[i + 3] as f32 / 255.0;
        if a > old || rgb == 255 {
            img[i..i + 3].copy_from_slice(&[rgb, rgb, rgb]);
            img[i + 3] = (a.max(old).clamp(0.0, 1.0) * 255.0) as u8;
        }
    };
    for y in 0..ph {
        for x in 0..pw {
            let k = y * pw + x;
            if paint[k] {
                put(&mut img, x, y, 255, 0.82 + 0.18 * hash(x, y, 1));
            } else if outline[k] {
                put(&mut img, x, y, 10, 0.75 + 0.25 * hash(x, y, 2));
            } else if haze[k] && hash(x, y, 3) < 0.4 {
                put(&mut img, x, y, 255, 0.1 + 0.15 * hash(x, y, 4));
            }
        }
    }
    for y in 0..ph - 1 {
        for x in 0..pw {
            if paint[y * pw + x] && !paint[(y + 1) * pw + x] && hash(x, y, 5) < 0.03 {
                let len = 3 + (hash(x, y, 6) * 14.0) as usize;
                for d in 1..len {
                    let yy = y + d;
                    if yy >= ph {
                        break;
                    }
                    let a = 0.9 * (1.0 - d as f32 / len as f32).sqrt();
                    put(&mut img, x, yy, 255, a);
                    put(&mut img, (x + 1).min(pw - 1), yy, 255, a * 0.7);
                }
            }
        }
    }
    c.px = img;
    c.image()
}

/// a capital letter's or a digit's strokes (as `digit_strokes`), for the
/// letters a port's label needs
fn letter_strokes(ch: char) -> Vec<Vec<(f32, f32)>> {
    use std::f32::consts::PI;
    let arc = |cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32| -> Vec<(f32, f32)> {
        (0..=12).map(|k| {
            let a = a0 + (a1 - a0) * k as f32 / 12.0;
            (cx + rx * a.cos(), cy + ry * a.sin())
        }).collect()
    };
    match ch {
        'D' => vec![vec![(0.0, 0.0), (0.0, 1.0)], vec![(0.0, 0.0), (0.55, 0.0), (0.9, 0.25), (0.9, 0.75), (0.55, 1.0), (0.0, 1.0)]],
        'O' => vec![arc(0.5, 0.5, 0.45, 0.5, 0.0, 2.0 * PI)],
        'C' => vec![arc(0.5, 0.5, 0.45, 0.5, 0.25 * PI, 1.75 * PI)],
        'K' => vec![vec![(0.0, 0.0), (0.0, 1.0)], vec![(0.9, 0.0), (0.0, 0.6)], vec![(0.3, 0.4), (0.9, 1.0)]],
        'I' => vec![vec![(0.5, 0.0), (0.5, 1.0)], vec![(0.2, 0.0), (0.8, 0.0)], vec![(0.2, 1.0), (0.8, 1.0)]],
        'N' => vec![vec![(0.0, 1.0), (0.0, 0.0), (0.9, 1.0), (0.9, 0.0)]],
        'G' => {
            // (round from the top right, down the left and up to the
            // middle of the right side, then in along a bar)
            let mut a = arc(0.5, 0.5, 0.45, 0.5, -0.3 * PI, -2.0 * PI);
            a.push((0.55, 0.5));
            vec![a]
        }
        'P' => vec![vec![(0.0, 1.0), (0.0, 0.0), (0.65, 0.0), (0.9, 0.15), (0.9, 0.4), (0.65, 0.55), (0.0, 0.55)]],
        'R' => vec![vec![(0.0, 1.0), (0.0, 0.0), (0.65, 0.0), (0.9, 0.15), (0.9, 0.4), (0.65, 0.55), (0.0, 0.55)], vec![(0.4, 0.55), (0.9, 1.0)]],
        'T' => vec![vec![(0.0, 0.0), (1.0, 0.0)], vec![(0.5, 0.0), (0.5, 1.0)]],
        c if c.is_ascii_digit() => digit_strokes(c),
        _ => vec![],
    }
}

/// a digit's strokes, as runs of points in its cell (0..1 across, 0..1
/// down)
fn digit_strokes(ch: char) -> Vec<Vec<(f32, f32)>> {
    let arc = |cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32| -> Vec<(f32, f32)> {
        (0..=12).map(|k| {
            let a = a0 + (a1 - a0) * k as f32 / 12.0;
            (cx + rx * a.cos(), cy + ry * a.sin())
        }).collect()
    };
    use std::f32::consts::PI;
    match ch {
        '0' => vec![arc(0.5, 0.5, 0.45, 0.5, 0.0, 2.0 * PI)],
        '1' => vec![vec![(0.25, 0.2), (0.55, 0.0), (0.55, 1.0)], vec![(0.25, 1.0), (0.85, 1.0)]],
        '2' => {
            let mut a = arc(0.5, 0.28, 0.42, 0.28, PI, 2.0 * PI + 0.6);
            a.extend([(0.05, 1.0), (0.95, 1.0)]);
            vec![a]
        }
        '3' => vec![arc(0.47, 0.25, 0.4, 0.25, -PI * 0.9, PI * 0.5), arc(0.47, 0.73, 0.45, 0.27, -PI * 0.5, PI * 0.9)],
        '4' => vec![vec![(0.7, 1.0), (0.7, 0.0), (0.05, 0.7), (0.95, 0.7)]],
        '5' => {
            let mut a = vec![(0.9, 0.0), (0.15, 0.0), (0.1, 0.45)];
            a.extend(arc(0.48, 0.68, 0.45, 0.32, -PI * 0.75, PI * 0.85));
            vec![a]
        }
        '6' => {
            let mut a = arc(0.55, 0.45, 0.45, 0.45, -PI * 0.35, -PI);
            a.extend(arc(0.5, 0.7, 0.42, 0.3, PI, 3.0 * PI));
            vec![a]
        }
        '7' => vec![vec![(0.05, 0.0), (0.95, 0.0), (0.4, 1.0)], vec![(0.3, 0.5), (0.8, 0.5)]],
        '8' => vec![arc(0.5, 0.24, 0.36, 0.24, 0.0, 2.0 * PI), arc(0.5, 0.74, 0.45, 0.26, 0.0, 2.0 * PI)],
        _ => {
            // 9
            let mut a = arc(0.5, 0.3, 0.42, 0.3, 0.0, 2.0 * PI);
            a.extend(arc(0.45, 0.45, 0.47, 0.55, 0.0, PI * 0.65));
            vec![a]
        }
    }
}

/// `c`'s white lines as sprayed on a hull: the lines shaky and fat, a
/// black outline round them, overspray, drips and spatter, a little
/// askew (`f` picks the hand's wobble).
pub fn spray(c: &crate::wire::Canvas, f: usize) -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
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
pub fn grow_at(m: &[bool], n: usize, x: usize, y: usize) -> bool {
    x > 0 && y > 0 && x + 1 < n && y + 1 < n && m[y * n + x - 1] && m[y * n + x + 1] && m[(y - 1) * n + x] && m[(y + 1) * n + x]
}
