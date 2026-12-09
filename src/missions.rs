//! Missions: work the factions give out at their stations, a board of it
//! at each, new every week (game time).
//!
//! - **Bounty hunts**, at the police's stations: hunt down a pirate (a real
//!   raider of the traffic, wherever it flies) and destroy it.
//! - **Cargo runs**, at the trading houses': take a load to a station in
//!   another system before the time is up. The cargo is loaded on
//!   accepting, against a deposit of its value (paid back on delivery);
//!   the hold must have the room.
//! - **Raids**, at the pirates' havens: bring down a freighter of the
//!   traffic (a real one, wherever it flies).
//!
//! Each says who gives it, what it is, where, what it pays and how long
//! there is. The harder (more cargo, further, a better armed target), the
//! more it pays, in credits and in standing with the faction; fail it, or
//! give it up, and the standing drops. The time allowed is what the trip
//! takes with a margin for refuelling. A target lost to someone else voids
//! the contract.

use crate::factions::{FACTIONS, PIRATES};
use crate::galaxy::{Galaxy, JUMP_RANGE};
use crate::market;
use crate::npc::Fleet;
use crate::player::{Message, SimClock, Ship};
use crate::rng::Rng;
use crate::ships::{CLASSES, Role};
use crate::world::SystemModel;
use bevy::prelude::*;

/// a week, game seconds: the boards are drawn up again every week
pub const WEEK: f64 = 7.0 * 86_400.0;
/// the most missions taken on at once
pub const MAX_ACTIVE: usize = 8;
/// the most offers a board shows
pub const MAX_OFFERS: usize = 8;
/// an hour, game seconds
const HOUR: f64 = 3600.0;

/// What a mission asks.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Task {
    /// destroy the pirate `target`
    Bounty { target: u32 },
    /// take `tonnes` of `good` to system `to`'s station; `deposit` paid on
    /// accepting, given back on delivery
    Cargo { good: usize, tonnes: u32, to: usize, deposit: i64 },
    /// destroy the freighter `target`
    Raid { target: u32 },
    /// mine `tonnes` of `good` off asteroid `rock` (a body of the giving
    /// station's system) and bring it to that station (body `station`);
    /// `got` the tonnes mined off it so far
    Mine { rock: usize, good: usize, tonnes: u32, got: u32, station: usize },
}

/// A mission, on a board or taken on.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Mission {
    pub id: u64,
    pub task: Task,
    /// who gives it, and where (its system, its station's name)
    pub faction: u8,
    pub from: usize,
    pub station: String,
    /// what it pays, cr, and in standing with the faction
    pub reward: i64,
    pub standing: f32,
    /// how hard: 1 to 3
    pub level: u8,
    /// the time allowed, s; taken on, when it runs out (game time)
    pub secs: f64,
    pub deadline: f64,
    /// the target's name (a bounty hunt's, a raid's), or the destination
    /// station's (a cargo run's)
    pub name: String,
}

/// How a mission ended.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Outcome {
    pub text: String,
    pub good: bool,
}

/// A station's board: the week it was drawn up for, and what is on it.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Board {
    pub sys: usize,
    pub station: String,
    pub week: u64,
    pub offers: Vec<Mission>,
}

/// The boards seen, the missions taken on, and how the last ones ended.
#[derive(Resource, Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Missions {
    pub boards: Vec<Board>,
    pub active: Vec<Mission>,
    pub done: Vec<Outcome>,
}

impl Mission {
    /// its kind, in a word
    pub fn kind_word(&self) -> &'static str {
        match self.task {
            Task::Bounty { .. } => "BOUNTY HUNT",
            Task::Cargo { .. } => "CARGO RUN",
            Task::Raid { .. } => "RAID",
            Task::Mine { .. } => "MINING",
        }
    }

    /// the target ship, if it has one
    pub fn target(&self) -> Option<u32> {
        match self.task {
            Task::Bounty { target } | Task::Raid { target } => Some(target),
            Task::Cargo { .. } | Task::Mine { .. } => None,
        }
    }

    /// Where it is to be done: the destination, or where the target is
    /// now (None: lost).
    pub fn place(&self, fleet: &Fleet) -> Option<usize> {
        match self.task {
            Task::Cargo { to, .. } => Some(to),
            Task::Mine { .. } => Some(self.from),
            Task::Bounty { target } | Task::Raid { target } => fleet.npc(target).map(|n| n.leg.sys()).filter(|&s| s != usize::MAX),
        }
    }

    /// what it is, in a line
    pub fn what(&self, galaxy: &Galaxy) -> String {
        match &self.task {
            Task::Bounty { .. } => format!("destroy the pirate {}", self.name),
            Task::Cargo { good, tonnes, to, .. } => format!("deliver {tonnes} t of {} to {}, {} system", market::GOODS[*good], self.name, galaxy.systems[*to].name),
            Task::Raid { .. } => format!("bring down the freighter {}", self.name),
            Task::Mine { good, tonnes, .. } => format!("mine {tonnes} t of {} off the asteroid {} and bring it back to {}", market::GOODS[*good].to_lowercase(), self.name, self.station),
        }
    }

    /// The board's text of it: who, what, where, what it pays, how long.
    pub fn details(&self, galaxy: &Galaxy, fleet: &Fleet, ship: &Ship, t: f64, taken: bool) -> String {
        let f = &FACTIONS[self.faction as usize];
        let mut s = format!("{}\nfor {}, {} ({})\n\n", self.kind_word(), f.name, self.station, galaxy.systems[self.from].name);
        s += &format!("{}\n", capitalise(&self.what(galaxy)));
        match &self.task {
            Task::Cargo { tonnes, deposit, to, .. } => {
                let j = jumps(galaxy, self.from, *to).unwrap_or(0);
                s += &format!("\nwhere: {} ({j} jump{} from {})\n", galaxy.systems[*to].name, if j == 1 { "" } else { "s" }, galaxy.systems[self.from].name);
                if taken {
                    s += &format!("cargo: {tonnes} t aboard\n");
                } else {
                    s += &format!("hold needed: {tonnes} t (yours: {} t free)\n", ship.capacity().saturating_sub(ship.cargo_used()));
                }
                s += &format!("deposit: {deposit} cr, paid back on delivery\n");
            }
            Task::Mine { tonnes, got, .. } => {
                s += &format!("\nwhere: the asteroid {}, {} system\n", self.name, galaxy.systems[self.from].name);
                s += &format!("bring it back to: {}, where the work was given\n", self.station);
                if taken {
                    s += &format!("mined: {} of {tonnes} t\n", (*got).min(*tonnes));
                } else {
                    s += &format!("needs: a drone, and {tonnes} t of hold (yours: {} t free{})\n", ship.capacity().saturating_sub(ship.cargo_used()), if ship.fit.has(crate::modules::Kind::Drone) { "" } else { ", no drone" });
                }
            }
            Task::Bounty { target } | Task::Raid { target } => match fleet.npc(*target) {
                Some(n) if n.leg.sys() != usize::MAX => {
                    let c = &CLASSES[n.class];
                    s += &format!("\nthe ship: a {} ({}), {}\n", c.name, c.kind, arms_word(&n.arms));
                    s += &format!("where: last seen in the {} system\n", galaxy.systems[n.leg.sys()].name);
                }
                _ => s += "\nthe ship: lost\n",
            },
        }
        s += &format!("\npays: {} cr, standing {:+.0} with {}\n", self.reward, self.standing, f.tag);
        if taken {
            let left = self.deadline - t;
            s += &format!("time left: {}", if left > 0.0 { span(left) } else { "none".into() });
        } else {
            s += &format!("time allowed: {}", span(self.secs));
        }
        s
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// a span of game time, in days and hours
pub fn span(secs: f64) -> String {
    let h = (secs / HOUR).ceil() as i64;
    match (h / 24, h % 24) {
        (0, h) => format!("{h} h"),
        (d, 0) => format!("{d} d"),
        (d, h) => format!("{d} d {h} h"),
    }
}

/// a ship's arms, in a few words
fn arms_word(a: &crate::npc::Arms) -> String {
    let mut v = Vec::new();
    if a.bays > 0 {
        v.push(format!("{} missile bay{}", a.bays, if a.bays == 1 { "" } else { "s" }));
    }
    if !a.turrets.is_empty() {
        v.push(format!("{} turret{}", a.turrets.len(), if a.turrets.len() == 1 { "" } else { "s" }));
    }
    if a.railgun > 0 {
        v.push("a railgun".into());
    }
    if v.is_empty() { "unarmed".into() } else { v.join(", ") }
}

/// how well armed a ship is (and how big), for what a mission pays
fn threat(n: &crate::npc::Npc) -> f64 {
    let a = &n.arms;
    1.0 + a.turrets.len() as f64 * 0.8 + a.bays as f64 + if a.railgun > 0 { 2.0 } else { 0.0 } + CLASSES[n.class].dry_t / 40.0
}

/// Jumps from system `a` to `b` on a Mk1 drive (None: out of reach).
pub fn jumps(galaxy: &Galaxy, a: usize, b: usize) -> Option<usize> {
    hops(galaxy, a).get(b).copied().flatten()
}

/// Jumps from system `a` to every other, on a Mk1 drive.
fn hops(galaxy: &Galaxy, a: usize) -> Vec<Option<usize>> {
    let n = galaxy.systems.len();
    let mut d = vec![None; n];
    d[a] = Some(0);
    let mut q = std::collections::VecDeque::from([a]);
    while let Some(i) = q.pop_front() {
        let k = d[i].unwrap();
        for (j, _) in crate::galaxy::neighbours(&galaxy.systems, i, JUMP_RANGE) {
            if d[j].is_none() {
                d[j] = Some(k + 1);
                q.push_back(j);
            }
        }
    }
    d
}

/// the time a trip of `n` jumps takes, with a margin for refuelling, s:
/// half a day to set out, ten hours a jump (crossing a system to its star
/// and in again), a fifth more
fn trip_secs(n: usize) -> f64 {
    let h = (16.0 + 10.0 * n as f64) * 1.2;
    (h.ceil()) * HOUR
}

fn hash(a: u64, b: u64) -> u64 {
    let mut x = a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_add(0x632B_E59B_D9B4_E019);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^ (x >> 29)
}

impl Missions {
    /// the week of game time `t`
    pub fn week(t: f64) -> u64 {
        (t / WEEK).floor().max(0.0) as u64
    }

    /// the board of the station the ship is docked at (drawn up afresh if
    /// it is a new week); None for a station that gives no work
    pub fn board(&mut self, galaxy: &Galaxy, model: &SystemModel, fleet: &Fleet, ship: &Ship, deposits: &crate::drone::Deposits, t: f64) -> Option<&Board> {
        let st = model.station_info(ship.station);
        let owner = crate::factions::station_owner(st)?;
        let week = Missions::week(t);
        let sys = model.index;
        let at = self.boards.iter().position(|b| b.sys == sys && b.station == st.name);
        if at.is_none_or(|i| self.boards[i].week != week) {
            let offers = self.draw_up(galaxy, model, fleet, deposits, owner, ship.station, st, t, week);
            let b = Board { sys, station: st.name.clone(), week, offers };
            match at {
                Some(i) => self.boards[i] = b,
                None => self.boards.push(b),
            }
            // (only this week's boards kept)
            self.boards.retain(|b| b.week == week);
        }
        self.boards.iter().find(|b| b.sys == sys && b.station == st.name)
    }

    /// What faction `owner`'s station `st` offers this week.
    #[allow(clippy::too_many_arguments)]
    fn draw_up(&self, galaxy: &Galaxy, model: &SystemModel, fleet: &Fleet, deposits: &crate::drone::Deposits, owner: u8, station: usize, st: &crate::galaxy::StationInfo, t: f64, week: u64) -> Vec<Mission> {
        let sys = model.index;
        let seed = hash(hash(sys as u64, week), st.seed);
        let mut rng = Rng::new(seed);
        let kind = FACTIONS[owner as usize].kind;
        let d = hops(galaxy, sys);
        let taken: Vec<u32> = self.active.iter().filter_map(|m| m.target()).collect();
        let mut out = Vec::new();
        let level = |x: f64, a: f64, b: f64| if x < a { 1 } else if x < b { 2 } else { 3 };
        let base = |k: usize| Mission { id: hash(seed, k as u64), task: Task::Bounty { target: 0 }, faction: owner, from: sys, station: st.name.clone(), reward: 0, standing: 0.0, level: 1, secs: 0.0, deadline: 0.0, name: String::new() };
        match kind {
            crate::factions::Kind::Police | crate::factions::Kind::Pirate => {
                // the nearest ships of the kind hunted (by jumps), a few of
                // them picked
                let pirate = kind == crate::factions::Kind::Police;
                let mut c: Vec<(usize, &crate::npc::Npc)> = fleet
                    .npcs
                    .iter()
                    .filter(|n| n.leg.sys() != usize::MAX && !taken.contains(&n.id))
                    .filter(|n| if pirate { n.raider || n.faction == Some(PIRATES) } else { !n.raider && !n.miner && n.faction != Some(PIRATES) && CLASSES[n.class].spec().role == Role::Cargo })
                    .filter_map(|n| d.get(n.leg.sys()).copied().flatten().filter(|&j| j <= 6).map(|j| (j, n)))
                    .collect();
                c.sort_by_key(|(j, n)| (*j, n.id));
                c.truncate(10);
                let n_offers = rng.int(2, 4) as usize;
                for k in 0..n_offers.min(c.len()) {
                    let pick = rng.int(0, c.len() as i64 - 1) as usize;
                    let (j, n) = c.remove(pick);
                    let th = threat(n);
                    let mut m = base(k);
                    m.name = n.name.clone();
                    m.level = level(th, 3.0, 5.5);
                    m.secs = 2.0 * 86_400.0 + trip_secs(j + 1);
                    if pirate {
                        m.task = Task::Bounty { target: n.id };
                        m.reward = ((3000.0 + 2400.0 * th) / 100.0).round() as i64 * 100 + n.bounty;
                    } else {
                        // a raid pays by the ship's guns and what it carries
                        let value: i64 = (0..market::N_GOODS).map(|g| n.cargo[g] as i64 * 80).sum();
                        m.task = Task::Raid { target: n.id };
                        m.reward = ((2500.0 + 2500.0 * th + value as f64 * 0.25) / 100.0).round() as i64 * 100;
                    }
                    m.standing = [0.0, 3.0, 5.0, 8.0][m.level as usize];
                    out.push(m);
                }
            }
            crate::factions::Kind::Trading => {
                // loads to stations a few jumps away
                let dests: Vec<(usize, usize)> = d.iter().enumerate().filter_map(|(i, j)| j.filter(|&j| (1..=5).contains(&j)).map(|j| (i, j))).filter(|&(i, _)| crate::galaxy::generate_system(&galaxy.systems[i]).hub().is_some()).collect();
                let prices = market::station_prices(st);
                let n_offers = rng.int(3, 5) as usize;
                for k in 0..n_offers.min(dests.len()) {
                    let (to, j) = dests[rng.int(0, dests.len() as i64 - 1) as usize];
                    let mut good = rng.int(0, market::N_GOODS as i64 - 1) as usize;
                    if good == market::FUEL {
                        good = (good + 1) % market::N_GOODS;
                    }
                    let tonnes = *rng.pick(&[4u32, 6, 8, 12, 16, 24, 32, 48, 64, 96]);
                    let deposit = tonnes as i64 * prices[good];
                    let mut m = base(k);
                    m.task = Task::Cargo { good, tonnes, to, deposit };
                    m.name = crate::galaxy::generate_system(&galaxy.systems[to]).hub().map_or_else(String::new, |h| h.name.clone());
                    m.level = level(tonnes as f64 / 16.0 + j as f64 * 0.6, 2.0, 4.0);
                    // (a day to find the cargo and room for it, then twice
                    // the trip: cargo runs aren't to be rushed)
                    m.secs = 86_400.0 + 2.0 * trip_secs(j);
                    m.reward = ((400.0 + tonnes as f64 * 45.0 + j as f64 * 900.0 + deposit as f64 * 0.08) / 50.0).round() as i64 * 50;
                    m.standing = [0.0, 2.0, 4.0, 6.0][m.level as usize];
                    out.push(m);
                }
            }
            crate::factions::Kind::Mining => {
                // ore off this system's asteroids: a rock with enough left,
                // so much of it as it holds
                let prices = market::station_prices(st);
                let rocks: Vec<(usize, usize, u32)> = model
                    .bodies
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.kind == crate::world::BodyKind::Asteroid)
                    .filter_map(|(i, b)| b.ore.map(|g| (i, g, deposits.left(sys, i, b.radius))))
                    .filter(|r| r.2 >= 4)
                    .collect();
                let n_offers = rng.int(2, 4) as usize;
                for k in 0..n_offers.min(rocks.len()) {
                    let (rock, good, left) = rocks[rng.int(0, rocks.len() as i64 - 1) as usize];
                    let sizes: Vec<u32> = [4u32, 6, 8, 12, 16, 24, 32].into_iter().filter(|&n| n <= left).collect();
                    let tonnes = sizes[rng.int(0, sizes.len() as i64 - 1) as usize];
                    let mut m = base(k);
                    m.task = Task::Mine { rock, good, tonnes, got: 0, station };
                    m.name = model.bodies[rock].name.clone();
                    m.level = level(tonnes as f64 / 8.0, 1.6, 3.0);
                    m.secs = 30.0 * HOUR + tonnes as f64 * HOUR;
                    // (well paid: a good deal more than the ore would sell
                    // for, the trips and the drone's time paid for)
                    m.reward = ((3000.0 + tonnes as f64 * (prices[good] as f64 * 3.0 + 150.0)) / 100.0).round() as i64 * 100;
                    m.standing = [0.0, 2.0, 3.0, 5.0][m.level as usize];
                    out.push(m);
                }
            }
        }
        let _ = t;
        out.truncate(MAX_OFFERS);
        out
    }

    /// Why offer `k` of the board here can't be taken on now (None: it
    /// can).
    pub fn cannot(&self, m: &Mission, ship: &Ship) -> Option<String> {
        if self.active.len() >= MAX_ACTIVE {
            return Some(format!("You have {MAX_ACTIVE} missions on already."));
        }
        if self.active.iter().any(|a| a.id == m.id) {
            return Some("Taken on already.".into());
        }
        if let Task::Mine { tonnes, .. } = m.task {
            if !ship.fit.has(crate::modules::Kind::Drone) {
                return Some("Mining takes a drone: fit one first (shipyard).".into());
            }
            let free = ship.capacity().saturating_sub(ship.cargo_used());
            if free < tonnes {
                return Some(format!("Not enough room in the hold: {tonnes} t needed, {free} t free."));
            }
        }
        if let Task::Cargo { tonnes, deposit, .. } = m.task {
            let free = ship.capacity().saturating_sub(ship.cargo_used());
            if free < tonnes {
                return Some(format!("Not enough room in the hold: {tonnes} t needed, {free} t free."));
            }
            if ship.credits < deposit {
                return Some(format!("Not enough credits for the deposit: {deposit} cr."));
            }
        }
        None
    }

    /// Take on offer `m`: its clock starts; a cargo run's load goes in the
    /// hold, its deposit paid. What it said.
    pub fn accept(&mut self, m: &Mission, ship: &mut Ship, t: f64, galaxy: &Galaxy) -> String {
        if let Some(why) = self.cannot(m, ship) {
            return why;
        }
        let mut m = m.clone();
        m.deadline = t + m.secs;
        if let Task::Cargo { good, tonnes, deposit, .. } = m.task {
            ship.credits -= deposit;
            ship.bought(good, tonnes, deposit);
        }
        let s = format!("Mission taken on: {} ({} to do it).", m.what(galaxy), span(m.secs));
        self.active.push(m);
        s
    }

    /// offer `k` of the board of station `station` in system `sys` (this
    /// week's, as drawn up)
    pub fn offer(&self, sys: usize, station: &str, k: usize) -> Option<&Mission> {
        self.boards.iter().find(|b| b.sys == sys && b.station == station)?.offers.get(k)
    }

    /// cargo held for the missions on: tonnes of good `g`
    pub fn reserved(&self, g: usize) -> u32 {
        self.active.iter().map(|m| match m.task {
            Task::Cargo { good, tonnes, .. } if good == g => tonnes,
            Task::Mine { good, tonnes, got, .. } if good == g => got.min(tonnes),
            _ => 0,
        }).sum()
    }

    /// Give mission `i` up: the standing it would have given, lost.
    pub fn abandon(&mut self, i: usize, ship: &mut Ship, galaxy: &Galaxy) -> String {
        if i >= self.active.len() {
            return String::new();
        }
        let m = self.active.remove(i);
        // (a little standing lost: less than failing)
        let cost = abandon_cost(&m);
        bump(ship, m.faction, -cost);
        let s = format!("Mission abandoned: {}. {} think a little less of you ({:+.0}).", m.what(galaxy), FACTIONS[m.faction as usize].name, -cost);
        self.record(s.clone(), false);
        s
    }

    fn record(&mut self, text: String, good: bool) {
        self.done.insert(0, Outcome { text, good });
        self.done.truncate(8);
    }
}

/// what giving mission `m` up costs in standing: a little (1 or 2)
pub fn abandon_cost(m: &Mission) -> f32 {
    if m.level >= 3 { 2.0 } else { 1.0 }
}

/// a mission's colour, by how hard it is: green, amber, red
pub fn level_colour(level: u8) -> Color {
    match level {
        1 => Color::srgb(0.55, 1.0, 0.65),
        2 => Color::srgb(1.0, 0.8, 0.35),
        _ => Color::srgb(1.0, 0.45, 0.35),
    }
}

fn bump(ship: &mut Ship, f: u8, by: f32) {
    let s = &mut ship.standing[f as usize];
    *s = (*s + by).clamp(-100.0, 100.0);
}

/// See to the missions on: a target brought down by the player (done) or
/// lost to someone else (void); a cargo run's load delivered (docked at
/// the destination station with it aboard); the time running out
/// (failed).
pub fn track(
    clock: Res<SimClock>,
    galaxy: Res<Galaxy>,
    model: Res<SystemModel>,
    fleet: Res<Fleet>,
    mut ship: ResMut<Ship>,
    mut missions: ResMut<Missions>,
    mut msg: ResMut<Message>,
) {
    let t = clock.t;
    let killed = std::mem::take(&mut ship.killed);
    // the drones' loads off the rocks named
    for (sys, rock, n) in std::mem::take(&mut ship.mined) {
        for m in missions.active.iter_mut() {
            if let Task::Mine { rock: r, ref mut got, tonnes, .. } = m.task {
                if m.from == sys && r == rock && *got < tonnes {
                    *got = (*got + n).min(tonnes);
                    if *got >= tonnes {
                        msg.show(format!("Mining: {tonnes} t off {} aboard: bring it back to {}.", m.name, m.station));
                    }
                }
            }
        }
    }
    let mut i = 0;
    while i < missions.active.len() {
        let m = missions.active[i].clone();
        let f = &FACTIONS[m.faction as usize];
        let mut end: Option<(String, bool)> = None;
        match m.task {
            Task::Mine { good, tonnes, got, station, .. } => {
                let here = ship.docked && model.index == m.from && ship.station == station;
                if here && got >= tonnes && ship.cargo[good] >= tonnes {
                    ship.take_out(good, tonnes);
                    ship.credits += m.reward;
                    bump(&mut ship, m.faction, m.standing);
                    end = Some((format!("MISSION DONE: {tonnes} t of {} off {} delivered to {}. {} pay {} cr (standing {:+.0}).", market::GOODS[good].to_lowercase(), m.name, m.station, f.name, m.reward, m.standing), true));
                }
            }
            Task::Bounty { target } | Task::Raid { target } => {
                if killed.contains(&target) {
                    ship.credits += m.reward;
                    bump(&mut ship, m.faction, m.standing);
                    end = Some((format!("MISSION DONE: {} destroyed. {} pay {} cr (standing {:+.0}).", m.name, f.name, m.reward, m.standing), true));
                } else if fleet.npc(target).is_none_or(|n| n.leg.sys() == usize::MAX) {
                    end = Some((format!("Mission void: {} was lost to someone else. No harm done.", m.name), false));
                }
            }
            Task::Cargo { good, tonnes, to, deposit } => {
                let here = ship.docked && model.index == to && Some(ship.station) == model.hub;
                if here && ship.cargo[good] >= tonnes {
                    ship.take_out(good, tonnes);
                    ship.credits += deposit + m.reward;
                    bump(&mut ship, m.faction, m.standing);
                    end = Some((format!("MISSION DONE: {tonnes} t of {} delivered to {}. {} pay {} cr and your {} cr deposit back (standing {:+.0}).", market::GOODS[good], m.name, f.name, m.reward, deposit, m.standing), true));
                }
            }
        }
        if end.is_none() && t > m.deadline {
            bump(&mut ship, m.faction, -m.standing);
            end = Some((format!("MISSION FAILED: the time is up to {}. {} think the less of you ({:+.0}).", m.what(&galaxy), f.name, -m.standing), false));
        }
        match end {
            Some((s, good)) => {
                missions.active.remove(i);
                msg.show(s.clone());
                missions.record(s, good);
            }
            None => i += 1,
        }
    }
}

/// The places to mark on the maps for the missions on: the system, the
/// station there (a cargo run's destination) or the target ship, and a
/// short label.
/// Where on a system map a mission's mark goes.
pub enum Spot {
    /// the system's world station
    Hub,
    /// a ship of the traffic
    Ship(u32),
    /// a body: an asteroid to mine, a station to bring the ore to
    Body(usize),
}

pub fn markers(missions: &Missions, fleet: &Fleet) -> Vec<(usize, Spot, String)> {
    missions
        .active
        .iter()
        .enumerate()
        .filter_map(|(k, m)| {
            let sys = m.place(fleet)?;
            let (spot, label) = match m.task {
                Task::Cargo { .. } => (Spot::Hub, format!("M{} deliver", k + 1)),
                Task::Bounty { target } => (Spot::Ship(target), format!("M{} bounty: {}", k + 1, m.name)),
                Task::Raid { target } => (Spot::Ship(target), format!("M{} raid: {}", k + 1, m.name)),
                Task::Mine { rock, got, tonnes, station, .. } if got < tonnes => {
                    let _ = station;
                    (Spot::Body(rock), format!("M{} mine: {}", k + 1, m.name))
                }
                Task::Mine { station, .. } => (Spot::Body(station), format!("M{} bring the ore back", k + 1)),
            };
            Some((sys, spot, label))
        })
        .collect()
}

// ------------------------------------------------------------------ UI

use crate::station_ui::{AMBER, DIM, GREEN, Gate, Page, StationScreen, Tab, button, left, panel, text};
use bevy::picking::Pickable;
use bevy::picking::events::PointerClick;

/// a line of the board (offer `k`), its text; the details; the board's
/// heading
#[derive(Component)]
pub struct OfferRow(usize);
#[derive(Component)]
pub struct OfferText(usize);
#[derive(Component)]
pub struct OfferDetails;
#[derive(Component)]
pub struct BoardHeading;

/// The station screen's mission board: the offers listed, the one picked
/// told in full, and Accept.
pub fn page(pages: &mut ChildSpawnerCommands) {
    pages
        .spawn((Node { display: Display::None, column_gap: Val::Px(14.0), flex_grow: 1.0, min_height: Val::Px(0.0), ..default() }, Page(Tab::Missions)))
        .with_children(|row| {
            row.spawn(panel(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), padding: UiRect::all(Val::Px(12.0)), width: Val::Px(560.0), flex_shrink: 0.0, min_height: Val::Px(0.0), ..default() })).with_children(|l| {
                l.spawn((Text::new(""), text(14.0, AMBER), BoardHeading));
                crate::scroll::scroll_box(l, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() }, (), |l| {
                    for k in 0..MAX_OFFERS {
                        l.spawn((Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)), border: UiRect::all(Val::Px(1.0)), ..default() }, BackgroundColor(Color::NONE), BorderColor::all(Color::NONE), OfferRow(k)))
                            .with_children(|r| {
                                r.spawn((Text::new(""), text(13.0, GREEN), Pickable::IGNORE, OfferText(k)));
                            })
                            .observe(move |ev: On<PointerClick>, mut screen: ResMut<StationScreen>| {
                                if left(&ev) {
                                    screen.mission = k;
                                }
                            });
                    }
                });
                l.spawn((Text::new("Green: easy, amber: harder, red: hard. New work every week. Taken on, a mission's clock starts; see the missions on from the ship screen (Y)."), text(12.0, DIM), Node { margin: UiRect::top(Val::Px(8.0)), ..default() }));
            });
            row.spawn(panel(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), padding: UiRect::all(Val::Px(14.0)), flex_grow: 1.0, min_height: Val::Px(0.0), ..default() })).with_children(|d| {
                d.spawn(Node { flex_shrink: 0.0, ..default() }).with_children(|b| {
                    button(b, "Accept", Gate::MissionAccept).observe(
                        |ev: On<PointerClick>, screen: Res<StationScreen>, mut missions: ResMut<Missions>, mut ship: ResMut<Ship>, model: Res<SystemModel>, galaxy: Res<Galaxy>, clock: Res<SimClock>, mut msg: ResMut<Message>| {
                            if !left(&ev) || !ship.docked {
                                return;
                            }
                            let st = model.station_info(ship.station).name.clone();
                            if let Some(m) = missions.offer(model.index, &st, screen.mission).cloned() {
                                let s = missions.accept(&m, &mut ship, clock.t, &galaxy);
                                msg.show(s);
                            }
                        },
                    );
                });
                crate::scroll::scroll_box(d, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, ..default() }, (), |t| {
                    t.spawn((Text::new(""), text(15.0, GREEN), OfferDetails));
                });
            });
        });
}

/// The board as it stands: drawn up for the week, its offers listed (the
/// ones taken on marked), the one picked told.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn board_ui(
    mut commands: Commands,
    mut screen: ResMut<StationScreen>,
    keys: Res<ButtonInput<KeyCode>>,
    map: Res<crate::map::MapState>,
    mut missions: ResMut<Missions>,
    galaxy: Res<Galaxy>,
    model: Res<SystemModel>,
    fleet: Res<Fleet>,
    ship: Res<Ship>,
    clock: Res<SimClock>,
    deposits: Res<crate::drone::Deposits>,
    mut rows: Query<(Entity, &OfferRow, &mut Node, &mut BackgroundColor, &mut BorderColor)>,
    mut texts: Query<(&mut Text, &mut TextColor, Option<&OfferText>, Has<OfferDetails>, Has<BoardHeading>)>,
) {
    if !screen.shown(&map) || !screen.on_missions() || !ship.docked {
        return;
    }
    let st = model.station_info(ship.station);
    let owner = crate::factions::station_owner(st);
    let offers: Vec<Mission> = missions.board(&galaxy, &model, &fleet, &ship, &deposits, clock.t).map_or_else(Vec::new, |b| b.offers.clone());
    // (up and down the board with the arrow keys)
    let by = keys.just_pressed(KeyCode::ArrowDown) as i32 - keys.just_pressed(KeyCode::ArrowUp) as i32;
    if by != 0 && !offers.is_empty() {
        screen.mission = (screen.mission as i32 + by).clamp(0, offers.len() as i32 - 1) as usize;
    }
    if screen.mission >= offers.len() {
        screen.mission = 0;
    }
    let taken = |m: &Mission| missions.active.iter().any(|a| a.id == m.id);
    for (e, r, mut node, mut bg, mut border) in rows.iter_mut() {
        let want = if r.0 < offers.len() { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
        let picked = r.0 == screen.mission;
        // (the board scrolled to the one the keys picked)
        if picked && by != 0 {
            commands.entity(e).insert(crate::scroll::ScrollTo);
        }
        let c = if picked { crate::station_ui::SELECTED } else { Color::NONE };
        if bg.0 != c {
            bg.0 = c;
        }
        let b = if picked { AMBER } else { Color::NONE };
        if *border != BorderColor::all(b) {
            *border = BorderColor::all(b);
        }
    }
    let heading = match owner {
        Some(f) => format!("WORK FOR {} at {}", FACTIONS[f as usize].name.to_uppercase(), st.name),
        None => format!("{}: an independent station, no work on offer", st.name),
    };
    let none_here = owner.is_some() && offers.is_empty();
    for (mut t, mut c, row, details, head) in texts.iter_mut() {
        let (s, col) = if head {
            (if none_here { format!("{heading}\nnothing this week") } else { heading.clone() }, AMBER)
        } else if details {
            match offers.get(screen.mission) {
                Some(m) => {
                    let mut s = m.details(&galaxy, &fleet, &ship, clock.t, false);
                    if taken(m) {
                        s += "\n\nTAKEN ON";
                    } else if let Some(why) = missions.cannot(m, &ship) {
                        s += &format!("\n\n{why}");
                    }
                    (s, level_colour(m.level))
                }
                None => (String::new(), GREEN),
            }
        } else if let Some(r) = row {
            let Some(m) = offers.get(r.0) else { continue };
            let pay = format!("{} cr", m.reward);
            let s = format!("{:<12} {}\n   {}{}", m.kind_word(), pay, m.what(&galaxy), if taken(m) { "  [taken on]" } else { "" });
            (s, if taken(m) { DIM } else { level_colour(m.level) })
        } else {
            continue;
        };
        if t.0 != s {
            t.0 = s;
        }
        if c.0 != col {
            c.0 = col;
        }
    }
}

// ------------------------------------------------ the missions on (Y)

/// the missions screen: open
#[derive(Resource, Default)]
pub struct MissionScreen {
    pub open: bool,
    /// the card picked (with the arrow keys)
    pub at: usize,
}

#[derive(Component)]
pub struct MissionRoot;
/// a mission's card (the `k`th on), its text
#[derive(Component)]
pub struct ActiveCard(usize);
#[derive(Component)]
pub struct ActiveText(usize);
/// how the last ones ended; the heading
#[derive(Component)]
pub struct DoneText;
#[derive(Component)]
pub struct ActiveHeading;

/// The missions screen: each mission on, told in full with the time
/// left, a button to give it up; how the last ones ended.
pub fn spawn_screen(mut commands: Commands) {
    commands.insert_resource(MissionScreen::default());
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), flex_direction: FlexDirection::Column, padding: UiRect::all(Val::Px(18.0)), row_gap: Val::Px(8.0), display: Display::None, ..default() },
            BackgroundColor(Color::srgb(0.0, 0.02, 0.03)),
            GlobalZIndex(30),
            MissionRoot,
        ))
        .with_children(|r| {
            r.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }).with_children(|h| {
                h.spawn((Text::new(""), text(22.0, AMBER), ActiveHeading));
                button(h, "Close (Y)", ()).observe(|ev: On<PointerClick>, mut screen: ResMut<MissionScreen>| {
                    if left(&ev) {
                        screen.open = false;
                    }
                });
            });
            r.spawn((Text::new("Missions are taken on at the stations' mission boards (station screen, Missions). Their places are marked on the maps (M). Green: easy, amber: harder, red: hard. Abandoning one costs a little standing; failing it, more. Arrows: up and down the list."), text(13.0, DIM)));
            crate::scroll::scroll_box(r, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), ..default() }, (), |l| {
                for k in 0..MAX_ACTIVE {
                    l.spawn((
                        Node { column_gap: Val::Px(14.0), padding: UiRect::all(Val::Px(10.0)), border: UiRect::all(Val::Px(1.0)), align_items: AlignItems::FlexStart, ..default() },
                        BorderColor::all(GREEN.with_alpha(0.4)),
                        BackgroundColor(Color::srgba(0.0, 0.05, 0.03, 0.92)),
                        ActiveCard(k),
                    ))
                    .observe(move |ev: On<PointerClick>, mut screen: ResMut<MissionScreen>| {
                        if left(&ev) {
                            screen.at = k;
                        }
                    })
                    .with_children(|c| {
                        c.spawn((Text::new(""), text(14.0, GREEN), Node { flex_grow: 1.0, ..default() }, ActiveText(k)));
                        button(c, "Abandon", ()).observe(move |ev: On<PointerClick>, mut missions: ResMut<Missions>, mut ship: ResMut<Ship>, galaxy: Res<Galaxy>, mut msg: ResMut<Message>| {
                            if left(&ev) {
                                let s = missions.abandon(k, &mut ship, &galaxy);
                                msg.show(s);
                            }
                        });
                    });
                }
                l.spawn((Text::new(""), text(13.0, DIM), Node { margin: UiRect::top(Val::Px(10.0)), ..default() }, DoneText));
            });
        });
}

/// Y opens and closes the missions screen (Esc closes it); its cards.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn screen_ui(
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<MissionScreen>,
    missions: Res<Missions>,
    galaxy: Res<Galaxy>,
    fleet: Res<Fleet>,
    ship: Res<Ship>,
    clock: Res<SimClock>,
    mut root: Single<&mut Node, (With<MissionRoot>, Without<ActiveCard>)>,
    mut commands: Commands,
    mut cards: Query<(Entity, &ActiveCard, &mut Node, &mut BorderColor), Without<MissionRoot>>,
    mut texts: Query<(&mut Text, &mut TextColor, Option<&ActiveText>, Has<DoneText>, Has<ActiveHeading>)>,
) {
    if keys.just_pressed(KeyCode::KeyY) {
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
    let n = missions.active.len();
    // (up and down the cards with the arrow keys)
    let by = keys.just_pressed(KeyCode::ArrowDown) as i32 - keys.just_pressed(KeyCode::ArrowUp) as i32;
    if by != 0 && n > 0 {
        screen.at = (screen.at as i32 + by).clamp(0, n as i32 - 1) as usize;
    }
    if screen.at >= n {
        screen.at = n.saturating_sub(1);
    }
    for (e, c, mut node, mut border) in cards.iter_mut() {
        let want = if c.0 < n { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
        let picked = c.0 == screen.at;
        let b = BorderColor::all(if picked { AMBER } else { GREEN.with_alpha(0.4) });
        if *border != b {
            *border = b;
        }
        if picked && by != 0 {
            commands.entity(e).insert(crate::scroll::ScrollTo);
        }
    }
    for (mut t, mut col, card, done, head) in texts.iter_mut() {
        let (s, c) = if head {
            (format!("MISSIONS ON   {n} of {MAX_ACTIVE}"), AMBER)
        } else if done {
            let mut s = if missions.done.is_empty() { String::new() } else { "LATELY\n".to_string() };
            for o in &missions.done {
                s += &format!("{} {}\n", if o.good { "+" } else { "-" }, o.text);
            }
            if n == 0 {
                s.insert_str(0, "No missions on.\n\n");
            }
            (s, DIM)
        } else if let Some(a) = card {
            let Some(m) = missions.active.get(a.0) else { continue };
            let left = m.deadline - clock.t;
            let s = format!("M{}  {}", a.0 + 1, m.details(&galaxy, &fleet, &ship, clock.t, true));
            let _ = left;
            (s, level_colour(m.level))
        } else {
            continue;
        };
        if t.0 != s {
            t.0 = s;
        }
        if col.0 != c {
            col.0 = c;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (lists systems whose world station a police or pirate faction owns,
    /// to look at their boards)
    #[test]
    #[ignore]
    fn dump_boards() {
        let g = crate::galaxy::generate_galaxy(crate::galaxy::GALAXY_SEED);
        for (i, s) in g.systems.iter().enumerate() {
            let info = crate::galaxy::generate_system(s);
            for (k, st) in info.stations.iter().enumerate() {
                if let Some(f) = crate::factions::station_owner(st).filter(|&f| FACTIONS[f as usize].kind == crate::factions::Kind::Mining) {
                    println!("MINING {i} {} station {k} {} {}", s.name, st.name, FACTIONS[f as usize].tag);
                }
            }
            if let Some(f) = info.hub().and_then(crate::factions::station_owner) {
                if matches!(FACTIONS[f as usize].kind, crate::factions::Kind::Police | crate::factions::Kind::Pirate) {
                    println!("{i} {} {} {:?}", s.name, FACTIONS[f as usize].tag, jumps(&g, g.start, i));
                }
            }
        }
    }

    /// Trips take longer the more jumps, and always some time.
    #[test]
    fn trips_allow_time() {
        assert!(trip_secs(0) >= 16.0 * HOUR);
        assert!(trip_secs(3) > trip_secs(1));
        assert_eq!(span(26.0 * HOUR), "1 d 2 h");
    }
}
