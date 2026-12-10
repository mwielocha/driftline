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
    /// repair an object of the giver's (damaged on taking it on: `primed`)
    Repair { o: ObjRef, primed: bool },
    /// hack another faction's object: it goes over to the giver's
    Hack { o: ObjRef, guards: u8, primed: bool },
    /// download another faction's object's data (`got`), and bring it back
    /// to the giving station
    Download { o: ObjRef, guards: u8, got: bool, home: usize, primed: bool },
    /// destroy another faction's object
    Destroy { o: ObjRef, guards: u8, primed: bool },
}

/// An object in space a mission is about: which, where (its system, the
/// body it orbits, by index and name), what, whose (when offered).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ObjRef {
    pub id: u32,
    pub sys: usize,
    pub parent: usize,
    pub near: String,
    pub kind: crate::objects::ObjKind,
    pub owner: u8,
}

impl ObjRef {
    /// a defence force: how many warships guard it (0: none)
    fn guards(task: &Task) -> u8 {
        match task {
            Task::Hack { guards, .. } | Task::Download { guards, .. } | Task::Destroy { guards, .. } => *guards,
            _ => 0,
        }
    }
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
    /// the mission (None in games saved before it was kept), how it ended
    /// and when (game time)
    #[serde(default)]
    pub mission: Option<Mission>,
    #[serde(default)]
    pub end: End,
    #[serde(default)]
    pub at: f64,
}

/// How a mission ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum End {
    Done,
    #[default]
    Failed,
    Abandoned,
    Void,
}

impl End {
    pub fn word(self) -> &'static str {
        match self {
            End::Done => "COMPLETED",
            End::Failed => "FAILED",
            End::Abandoned => "ABANDONED",
            End::Void => "VOID",
        }
    }
}

/// the most ended missions kept
pub const MAX_DONE: usize = 12;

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
            Task::Repair { .. } => "REPAIR",
            Task::Hack { .. } => "HACK",
            Task::Download { .. } => "DATA THEFT",
            Task::Destroy { .. } => "SABOTAGE",
        }
    }

    /// the object in space it is about, if any
    pub fn obj(&self) -> Option<&ObjRef> {
        match &self.task {
            Task::Repair { o, .. } | Task::Hack { o, .. } | Task::Download { o, .. } | Task::Destroy { o, .. } => Some(o),
            _ => None,
        }
    }

    /// the object in space it is about, if any (its id)
    pub fn object(&self) -> Option<u32> {
        self.obj().map(|o| o.id)
    }

    /// the target ship, if it has one
    pub fn target(&self) -> Option<u32> {
        match self.task {
            Task::Bounty { target } | Task::Raid { target } => Some(target),
            _ => None,
        }
    }

    /// Where it is to be done: the destination, or where the target is
    /// now (None: lost).
    pub fn place(&self, fleet: &Fleet) -> Option<usize> {
        match &self.task {
            Task::Cargo { to, .. } => Some(*to),
            Task::Mine { .. } => Some(self.from),
            Task::Download { got: true, .. } => Some(self.from),
            Task::Repair { o, .. } | Task::Hack { o, .. } | Task::Download { o, .. } | Task::Destroy { o, .. } => Some(o.sys),
            Task::Bounty { target } | Task::Raid { target } => fleet.npc(*target).map(|n| n.leg.sys()).filter(|&s| s != usize::MAX),
        }
    }

    /// what it is, in a line
    pub fn what(&self, galaxy: &Galaxy) -> String {
        match &self.task {
            Task::Bounty { .. } => format!("destroy the pirate {}", self.name),
            Task::Cargo { good, tonnes, to, .. } => format!("deliver {tonnes} t of {} to {}, {} system", market::GOODS[*good], self.name, galaxy.systems[*to].name),
            Task::Raid { .. } => format!("bring down the freighter {}", self.name),
            Task::Mine { good, tonnes, .. } => format!("mine {tonnes} t of {} off the asteroid {} and bring it back to {}", market::GOODS[*good].to_lowercase(), self.name, self.station),
            Task::Repair { o, .. } => format!("repair {} (a {}) round {}, {} system", self.name, o.kind.name(), o.near, galaxy.systems[o.sys].name),
            Task::Hack { o, .. } => format!("hack {}, {}'s {} round {}, {} system", self.name, FACTIONS[o.owner as usize].tag, o.kind.name(), o.near, galaxy.systems[o.sys].name),
            Task::Download { o, .. } => format!("download the data of {}, {}'s {} round {}, {} system, and bring it back to {}", self.name, FACTIONS[o.owner as usize].tag, o.kind.name(), o.near, galaxy.systems[o.sys].name, self.station),
            Task::Destroy { o, .. } => format!("destroy {}, {}'s {} round {}, {} system", self.name, FACTIONS[o.owner as usize].tag, o.kind.name(), o.near, galaxy.systems[o.sys].name),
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
            Task::Repair { o, .. } | Task::Hack { o, .. } | Task::Download { o, .. } | Task::Destroy { o, .. } => {
                let j = jumps(galaxy, self.from, o.sys).unwrap_or(0);
                s += &format!("\nwhere: round {}, {} system ({j} jump{} from {})\n", o.near, galaxy.systems[o.sys].name, if j == 1 { "" } else { "s" }, galaxy.systems[self.from].name);
                s += &format!("the object: a {}, {}'s\n", o.kind.name(), FACTIONS[o.owner as usize].name);
                let g = ObjRef::guards(&self.task);
                s += &match g {
                    0 => "guarded: no word of a defence force\n".to_string(),
                    1 => "guarded: a warship stands by it\n".to_string(),
                    n => format!("guarded: a defence force of {n} warships stands by it\n"),
                };
                s += match &self.task {
                    Task::Repair { .. } => "needs: a drone, to dock and repair it\n",
                    Task::Hack { .. } => "needs: a drone, to dock and hack it (it goes over to us)\n",
                    Task::Download { got: true, .. } => "the data: aboard\n",
                    Task::Download { .. } => "needs: a drone, to dock and copy its data; then back here\n",
                    _ => "needs: weapons enough to bring it down\n",
                };
                if !taken && !matches!(self.task, Task::Destroy { .. }) && !ship.fit.has(crate::modules::Kind::Drone) {
                    s += "(you have no drone)\n";
                }
            }
            Task::Bounty { target } | Task::Raid { target } => match fleet.npc(*target) {
                Some(n) if n.leg.sys() != usize::MAX => {
                    let c = &CLASSES[n.class];
                    s += &format!("\nthe ship: a {} ({}), {}\n", c.name, c.kind, arms_word(&n.arms));
                    s += &format!("where: last seen in the {} system\n", galaxy.systems[n.leg.sys()].name);
                    match n.leg {
                        crate::npc::Leg::Lurking { station: true, .. } => s += "lying in wait off the station, in sensor range of it, for ships leaving: it won't come in; fly out to it\n",
                        crate::npc::Leg::Lurking { station: false, .. } => s += "lying in wait by the star, a few km from where jumps end, for ships jumping in\n",
                        _ => {}
                    }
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

/// the time a trip of `n` jumps takes, s, with room for the stops on the
/// way: two days to set out; thirty hours a jump (crossing a system to
/// its star, the drive warming, and in again); a stop every second jump,
/// a day, to refuel and see to repairs at a station on the way; and half
/// as much again for what goes wrong. The farther, the more it allows.
/// The time a mining run takes, s, in ship `ship`: out from the station
/// to the asteroid and back as the autopilot flies (flat out, turning
/// round halfway to brake), laden, as many round trips as the hold
/// needs; the drone's mining, two hours a tonne; docking and setting out,
/// two hours a trip; half as much again for what goes wrong, and two days
/// to set out. (The station and the rock where they are at `t`: they
/// move little in the days a run takes.)
pub(crate) fn mining_secs(model: &SystemModel, ship: &Ship, station: usize, rock: usize, tonnes: u32, t: f64) -> f64 {
    let d = (model.state(rock, t).0 - model.state(station, t).0).length();
    let c = &crate::ships::CLASSES[ship.class];
    let full = c.dry_t + ship.fit.mass() + c.capacity as f64 + c.fuel_cap as f64;
    let a = ship.fit.apply(c.perf_at(full)).main.max(1.0);
    let cross = 2.0 * (d / a).sqrt();
    let trips = tonnes.div_ceil(c.capacity.max(1)) as f64;
    let h = trips * (2.0 * cross / HOUR + 2.0) + tonnes as f64 * 2.0;
    (48.0 + h * 1.5).ceil() * HOUR
}

fn trip_secs(n: usize) -> f64 {
    let stops = n.div_ceil(2) as f64;
    let h = (48.0 + 30.0 * n as f64 + 24.0 * stops) * 1.5;
    h.ceil() * HOUR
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
    #[allow(clippy::too_many_arguments)]
    pub fn board(&mut self, galaxy: &Galaxy, model: &SystemModel, fleet: &Fleet, ship: &Ship, deposits: &crate::drone::Deposits, objects: &crate::objects::Objects, t: f64) -> Option<&Board> {
        let st = model.station_info(ship.station);
        let owner = crate::factions::station_owner(st)?;
        let week = Missions::week(t);
        let sys = model.index;
        let at = self.boards.iter().position(|b| b.sys == sys && b.station == st.name);
        if at.is_none_or(|i| self.boards[i].week != week) {
            let mut offers = self.draw_up(galaxy, model, fleet, deposits, ship, owner, ship.station, st, t, week);
            offers.extend(self.object_offers(galaxy, model, objects, owner, ship.station, st, week));
            offers.truncate(MAX_OFFERS);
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

    /// The work with the objects in space faction `owner`'s station `st`
    /// offers this week (any faction but the pirates): its own to repair,
    /// others' to hack, steal the data of or destroy, within three jumps.
    /// The harder (further, a defence force), the better paid.
    #[allow(clippy::too_many_arguments)]
    fn object_offers(&self, galaxy: &Galaxy, model: &SystemModel, objects: &crate::objects::Objects, owner: u8, station: usize, st: &crate::galaxy::StationInfo, week: u64) -> Vec<Mission> {
        if owner == PIRATES {
            return Vec::new();
        }
        let sys = model.index;
        let mut rng = Rng::new(hash(hash(sys as u64 ^ 0x0B1E, week), st.seed));
        let d = hops(galaxy, sys);
        let taken: Vec<u32> = self.active.iter().filter_map(|m| m.object()).collect();
        // the objects near: how far, which, whose now, round what
        let mut near: Vec<(usize, crate::objects::Spec, u8, String)> = Vec::new();
        for (i, j) in d.iter().enumerate().filter_map(|(i, j)| j.filter(|&j| j <= 3).map(|j| (i, j))) {
            let other = (i != sys).then(|| SystemModel::new(galaxy, i));
            let m = other.as_ref().unwrap_or(model);
            for s in crate::objects::generate(m) {
                if objects.get(s.id).destroyed || taken.contains(&s.id) {
                    continue;
                }
                let whose = objects.owner(&s);
                let round = m.bodies[s.parent].name.clone();
                near.push((j, s, whose, round));
            }
        }
        near.sort_by_key(|(j, s, ..)| (*j, s.id));
        let mut out = Vec::new();
        let level = |x: f64| if x < 1.0 { 1 } else if x < 3.0 { 2 } else { 3 };
        for k in 0..rng.int(1, 3) as usize {
            // what: a repair of its own, or a blow at another faction's
            let what = rng.int(0, 3);
            let pool: Vec<usize> = (0..near.len()).filter(|&i| if what == 0 { near[i].2 == owner } else { near[i].2 != owner && near[i].2 != PIRATES }).collect();
            if pool.is_empty() {
                continue;
            }
            let (j, s, whose, round) = near.remove(pool[rng.int(0, pool.len() as i64 - 1) as usize]);
            let o = ObjRef { id: s.id, sys: s.id_system(), parent: s.parent, near: round, kind: s.kind, owner: whose };
            let guards = if what == 0 { 0 } else { *rng.pick(&[0u8, 0, 1, 1, 2, 3, 4, 5]) };
            let (jf, g) = (j as f64, guards as f64);
            let (task, reward, secs) = match what {
                0 => (Task::Repair { o, primed: false }, 2000.0 + 700.0 * jf, 86_400.0 + trip_secs(j)),
                1 => (Task::Hack { o, guards, primed: false }, 6500.0 + 900.0 * jf + 3200.0 * g, 86_400.0 + trip_secs(j)),
                2 => (Task::Download { o, guards, got: false, home: station, primed: false }, 4500.0 + 1300.0 * jf + 2800.0 * g, 86_400.0 + 2.0 * trip_secs(j)),
                _ => (Task::Destroy { o, guards, primed: false }, 4000.0 + 800.0 * jf + 2800.0 * g + s.kind.strength() as f64 * 20.0, 86_400.0 + trip_secs(j)),
            };
            let lv = level(g + jf * 0.5);
            out.push(Mission {
                id: hash(hash(st.seed, week), 0x0B1E_0000 + k as u64),
                task,
                faction: owner,
                from: sys,
                station: st.name.clone(),
                reward: (reward / 100.0).round() as i64 * 100,
                standing: if what == 0 { [0.0, 2.0, 3.0, 5.0][lv as usize] } else { [0.0, 3.0, 5.0, 8.0][lv as usize] },
                level: lv,
                secs,
                deadline: 0.0,
                name: s.name.clone(),
            });
        }
        out
    }

    /// What faction `owner`'s station `st` offers this week.
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    fn draw_up(&self, galaxy: &Galaxy, model: &SystemModel, fleet: &Fleet, deposits: &crate::drone::Deposits, ship: &Ship, owner: u8, station: usize, st: &crate::galaxy::StationInfo, t: f64, week: u64) -> Vec<Mission> {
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
                    let mut good = rng.int(0, market::CONTRABAND as i64 - 1) as usize;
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
                    // (out to the rock and back, as often as the hold needs)
                    m.secs = mining_secs(model, ship, station, rock, tonnes, t);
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
        if matches!(m.task, Task::Repair { .. } | Task::Hack { .. } | Task::Download { .. }) && !ship.fit.has(crate::modules::Kind::Drone) {
            return Some("This work takes a drone, to dock at the object: fit one first (shipyard).".into());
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
    pub fn accept(&mut self, m: &Mission, ship: &mut Ship, t: f64, galaxy: &Galaxy, model: &SystemModel) -> String {
        if let Some(why) = self.cannot(m, ship) {
            return why;
        }
        let mut m = m.clone();
        // (a mining run timed for the ship you have now, if it is slower
        // or holds less than the one the board was drawn up for)
        if let Task::Mine { rock, tonnes, station, .. } = m.task {
            m.secs = m.secs.max(mining_secs(model, ship, station, rock, tonnes, t));
        }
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
        self.boards.iter().find(|b| b.sys == sys && b.station == station)?.offers.iter().filter(|m| self.open(m)).nth(k)
    }

    /// An offer still to be had: not taken on, nor taken on and ended
    /// (done, failed, abandoned) this week; the board shows only these.
    pub fn open(&self, m: &Mission) -> bool {
        !self.active.iter().any(|a| a.id == m.id) && !self.done.iter().any(|o| o.mission.as_ref().is_some_and(|d| d.id == m.id))
    }

    /// A mission on to hack object `id`: for whom (the faction it is to go
    /// over to).
    pub fn hack_for(&self, id: u32) -> Option<u8> {
        self.active.iter().find(|m| matches!(&m.task, Task::Hack { o, .. } if o.id == id)).map(|m| m.faction)
    }

    /// a mission on to download object `id`'s data (not yet aboard)
    pub fn download_for(&self, id: u32) -> bool {
        self.active.iter().any(|m| matches!(&m.task, Task::Download { o, got: false, .. } if o.id == id))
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
    pub fn abandon(&mut self, i: usize, ship: &mut Ship, galaxy: &Galaxy, t: f64) -> String {
        if i >= self.active.len() {
            return String::new();
        }
        let m = self.active.remove(i);
        // (a little standing lost: less than failing)
        let cost = abandon_cost(&m);
        bump(ship, m.faction, -cost);
        let s = format!("Mission abandoned: {}. {} think a little less of you ({:+.0}).", m.what(galaxy), FACTIONS[m.faction as usize].name, -cost);
        self.record(s.clone(), End::Abandoned, m, t);
        s
    }

    fn record(&mut self, text: String, end: End, m: Mission, t: f64) {
        self.done.insert(0, Outcome { text, good: end == End::Done, mission: Some(m), end, at: t });
        self.done.truncate(MAX_DONE);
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
#[allow(clippy::too_many_arguments)]
pub fn track(
    clock: Res<SimClock>,
    galaxy: Res<Galaxy>,
    mut model: ResMut<SystemModel>,
    mut fleet: ResMut<Fleet>,
    mut ship: ResMut<Ship>,
    mut missions: ResMut<Missions>,
    mut msg: ResMut<Message>,
    mut objects: ResMut<crate::objects::Objects>,
) {
    let t = clock.t;
    // (the pirates with a bounty on them: not hostile till provoked)
    let quarry: Vec<u32> = missions.active.iter().filter_map(|m| match m.task {
        Task::Bounty { target } => Some(target),
        _ => None,
    }).collect();
    if fleet.quarry != quarry {
        fleet.quarry = quarry;
    }
    let killed = std::mem::take(&mut ship.killed);
    let destroyed = std::mem::take(&mut ship.objects_destroyed);
    let done = std::mem::take(&mut ship.object_done);
    use crate::drone::Service;
    // the objects to repair damaged as the missions are taken on; the
    // data downloaded aboard
    for m in missions.active.iter_mut() {
        match &mut m.task {
            Task::Repair { o, primed } if !*primed => {
                *primed = true;
                let st = objects.get_mut(o.id);
                st.hull = st.hull.min(0.65);
            }
            Task::Download { o, got, .. } if !*got && done.contains(&(o.id, Service::Download)) => {
                *got = true;
                msg.mission(format!("Data of {} aboard: bring it back to {}.", m.name, m.station));
            }
            _ => {}
        }
        // the defence force posted round the object, as the work is taken
        // on (its owners got wind of it)
        if let Task::Hack { o, guards, primed } | Task::Download { o, guards, primed, .. } | Task::Destroy { o, guards, primed } = &mut m.task {
            if !*primed {
                *primed = true;
                if *guards > 0 {
                    fleet.post_guards(&mut model, o.sys, o.id, o.owner, *guards, m.deadline, t, m.id);
                }
            }
        }
    }
    // the drones' loads off the rocks named
    for (sys, rock, n) in std::mem::take(&mut ship.mined) {
        for m in missions.active.iter_mut() {
            if let Task::Mine { rock: r, ref mut got, tonnes, .. } = m.task {
                if m.from == sys && r == rock && *got < tonnes {
                    *got = (*got + n).min(tonnes);
                    if *got >= tonnes {
                        msg.mission(format!("Mining: {tonnes} t off {} aboard: bring it back to {}.", m.name, m.station));
                    }
                }
            }
        }
    }
    let mut i = 0;
    while i < missions.active.len() {
        let m = missions.active[i].clone();
        let f = &FACTIONS[m.faction as usize];
        let mut end: Option<(String, End)> = None;
        match m.task {
            Task::Mine { good, tonnes, got, station, .. } => {
                let here = ship.docked && model.index == m.from && ship.station == station;
                if here && got >= tonnes && ship.cargo[good] >= tonnes {
                    ship.take_out(good, tonnes);
                    ship.credits += m.reward;
                    bump(&mut ship, m.faction, m.standing);
                    end = Some((format!("MISSION DONE: {tonnes} t of {} off {} delivered to {}. {} pay {} cr (standing {:+.0}).", market::GOODS[good].to_lowercase(), m.name, m.station, f.name, m.reward, m.standing), End::Done));
                }
            }
            Task::Bounty { target } | Task::Raid { target } => {
                if killed.contains(&target) {
                    ship.credits += m.reward;
                    bump(&mut ship, m.faction, m.standing);
                    end = Some((format!("MISSION DONE: {} destroyed. {} pay {} cr (standing {:+.0}).", m.name, f.name, m.reward, m.standing), End::Done));
                } else if fleet.npc(target).is_none_or(|n| n.leg.sys() == usize::MAX) {
                    end = Some((format!("Mission void: {} was lost to someone else. No harm done.", m.name), End::Void));
                }
            }
            Task::Repair { ref o, .. } | Task::Hack { ref o, .. } | Task::Destroy { ref o, .. } | Task::Download { ref o, .. } => {
                let gone = objects.get(o.id).destroyed;
                let pay = |ship: &mut Ship, what: &str| {
                    ship.credits += m.reward;
                    bump(ship, m.faction, m.standing);
                    format!("MISSION DONE: {} {what}. {} pay {} cr (standing {:+.0}).", m.name, f.name, m.reward, m.standing)
                };
                match &m.task {
                    Task::Repair { .. } if done.contains(&(o.id, Service::Repair)) => end = Some((pay(&mut ship, "repaired"), End::Done)),
                    Task::Hack { .. } if done.contains(&(o.id, Service::Hack(m.faction))) => {
                        // (its old owners take it ill)
                        bump(&mut ship, o.owner, -6.0);
                        end = Some((pay(&mut ship, &format!("hacked: it is {}'s now", f.tag)), End::Done));
                    }
                    Task::Destroy { .. } if destroyed.contains(&o.id) => end = Some((pay(&mut ship, "destroyed"), End::Done)),
                    Task::Download { got: true, .. } => {
                        let here = ship.docked && model.index == m.from && model.station_info(ship.station).name == m.station;
                        if here {
                            bump(&mut ship, o.owner, -4.0);
                            end = Some((pay(&mut ship, "data handed over"), End::Done));
                        }
                    }
                    _ if gone && destroyed.contains(&o.id) => {
                        bump(&mut ship, m.faction, -m.standing);
                        end = Some((format!("MISSION FAILED: you destroyed {}. {} think the less of you ({:+.0}).", m.name, f.name, -m.standing), End::Failed));
                    }
                    _ if gone => end = Some((format!("Mission void: {} is gone. No harm done.", m.name), End::Void)),
                    // (hacked over to the giver some other way: nothing
                    // left to hack)
                    Task::Hack { .. } if objects.get(o.id).owner == Some(m.faction) => end = Some((format!("Mission void: {} is {}'s already.", m.name, f.tag), End::Void)),
                    _ => {}
                }
            }
            Task::Cargo { good, tonnes, to, deposit } => {
                let here = ship.docked && model.index == to && Some(ship.station) == model.hub;
                if here && ship.cargo[good] >= tonnes {
                    ship.take_out(good, tonnes);
                    ship.credits += deposit + m.reward;
                    bump(&mut ship, m.faction, m.standing);
                    end = Some((format!("MISSION DONE: {tonnes} t of {} delivered to {}. {} pay {} cr and your {} cr deposit back (standing {:+.0}).", market::GOODS[good], m.name, f.name, m.reward, deposit, m.standing), End::Done));
                }
            }
        }
        if end.is_none() && t > m.deadline {
            bump(&mut ship, m.faction, -m.standing);
            end = Some((format!("MISSION FAILED: the time is up to {}. {} think the less of you ({:+.0}).", m.what(&galaxy), f.name, -m.standing), End::Failed));
        }
        match end {
            Some((s, how)) => {
                let m = missions.active.remove(i);
                msg.mission(s.clone());
                missions.record(s, how, m, t);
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
            let (spot, label) = match &m.task {
                Task::Download { got: true, home, .. } => (Spot::Body(*home), format!("M{} bring the data back", k + 1)),
                Task::Repair { o, .. } => (Spot::Body(o.parent), format!("M{} repair: {}", k + 1, m.name)),
                Task::Hack { o, .. } => (Spot::Body(o.parent), format!("M{} hack: {}", k + 1, m.name)),
                Task::Download { o, .. } => (Spot::Body(o.parent), format!("M{} data: {}", k + 1, m.name)),
                Task::Destroy { o, .. } => (Spot::Body(o.parent), format!("M{} destroy: {}", k + 1, m.name)),
                Task::Cargo { .. } => (Spot::Hub, format!("M{} deliver", k + 1)),
                Task::Bounty { target } => (Spot::Ship(*target), format!("M{} bounty: {}", k + 1, m.name)),
                Task::Raid { target } => (Spot::Ship(*target), format!("M{} raid: {}", k + 1, m.name)),
                Task::Mine { rock, got, tonnes, .. } if got < tonnes => (Spot::Body(*rock), format!("M{} mine: {}", k + 1, m.name)),
                Task::Mine { station, .. } => (Spot::Body(*station), format!("M{} bring the ore back", k + 1)),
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
                l.spawn((Text::new("Green: easy, amber: harder, red: hard. New work every week (a game week). Taken on, a mission leaves the board and its clock starts; see the missions on from the ship screen (Y)."), text(12.0, DIM), Node { margin: UiRect::top(Val::Px(8.0)), ..default() }));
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
                                let s = missions.accept(&m, &mut ship, clock.t, &galaxy, &model);
                                msg.mission(s);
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
    objects: Res<crate::objects::Objects>,
    mut rows: Query<(Entity, &OfferRow, &mut Node, &mut BackgroundColor, &mut BorderColor)>,
    mut texts: Query<(&mut Text, &mut TextColor, Option<&OfferText>, Has<OfferDetails>, Has<BoardHeading>)>,
) {
    if !screen.shown(&map) || !screen.on_missions() || !ship.docked {
        return;
    }
    let st = model.station_info(ship.station);
    let owner = crate::factions::station_owner(st);
    let offers: Vec<Mission> = missions.board(&galaxy, &model, &fleet, &ship, &deposits, &objects, clock.t).map_or_else(Vec::new, |b| b.offers.clone());
    // (those taken on, or done with, gone from it)
    let offers: Vec<Mission> = offers.into_iter().filter(|m| missions.open(m)).collect();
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
    /// the ended missions (completed, failed, abandoned, void) hidden
    pub hide_ended: bool,
}

#[derive(Component)]
pub struct MissionRoot;
/// card `k`: the missions on first, then the ones ended, the latest first
#[derive(Component)]
pub struct ActiveCard(usize);
/// a card's Abandon button
#[derive(Component)]
pub struct AbandonButton(usize);
/// a text of the screen: a part of card `k`, the heading, the filter's
/// label, the line when there is nothing to show
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Part {
    /// the kind (BOUNTY HUNT), M1
    Kind(usize),
    /// ON, COMPLETED, FAILED, ...
    Badge(usize),
    /// what it asks, in a line
    What(usize),
    /// who gives it, where
    From(usize),
    /// the particulars, a label and a value a line
    Labels(usize),
    Values(usize),
    /// what it pays; the time left, or when it ended
    Pays(usize),
    Time(usize),
    /// how it ended, in a sentence
    Note(usize),
    Heading,
    Filter,
    Empty,
}

/// a greyed-out card's colour
const ENDED: Color = Color::srgb(0.42, 0.47, 0.45);
const CARD_BG: Color = Color::srgba(0.0, 0.05, 0.03, 0.92);
const CARD_BG_ENDED: Color = Color::srgba(0.03, 0.035, 0.035, 0.92);
const RED: Color = Color::srgb(1.0, 0.45, 0.35);

/// The missions screen: each mission on as a card (what it asks, where,
/// what it pays, the time left, a button to give it up), then the ones
/// ended, greyed out, saying how.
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
            r.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(10.0), ..default() }).with_children(|h| {
                h.spawn((Text::new(""), text(22.0, AMBER), Node { flex_grow: 1.0, ..default() }, Part::Heading));
                button(h, "", ())
                    .with_children(|b| {
                        b.spawn((Text::new(""), text(14.0, GREEN), Pickable::IGNORE, Part::Filter));
                    })
                    .observe(|ev: On<PointerClick>, mut screen: ResMut<MissionScreen>| {
                        if left(&ev) {
                            screen.hide_ended = !screen.hide_ended;
                        }
                    });
                button(h, "Close (Y)", ()).observe(|ev: On<PointerClick>, mut screen: ResMut<MissionScreen>| {
                    if left(&ev) {
                        screen.open = false;
                    }
                });
            });
            r.spawn((Text::new("Taken on at the stations' mission boards (station screen, Missions); marked on the maps (M). Green: easy, amber: harder, red: hard. Abandoning one costs a little standing, failing it more. Arrows: up and down the list. Esc or Y: close."), text(13.0, DIM)));
            crate::scroll::scroll_box(r, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), ..default() }, (), |l| {
                l.spawn((Text::new(""), text(15.0, DIM), Node { margin: UiRect::top(Val::Px(20.0)), ..default() }, Part::Empty));
                for k in 0..MAX_ACTIVE + MAX_DONE {
                    l.spawn((
                        Node { column_gap: Val::Px(18.0), padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)), border: UiRect::all(Val::Px(1.0)), flex_shrink: 0.0, ..default() },
                        BorderColor::all(GREEN.with_alpha(0.4)),
                        BackgroundColor(CARD_BG),
                        ActiveCard(k),
                    ))
                    .observe(move |ev: On<PointerClick>, mut screen: ResMut<MissionScreen>| {
                        if left(&ev) {
                            screen.at = k;
                        }
                    })
                    .with_children(|c| {
                        // the left: what, for whom, the particulars
                        c.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), flex_grow: 1.0, ..default() }).with_children(|m| {
                            m.spawn(Node { column_gap: Val::Px(12.0), align_items: AlignItems::Center, ..default() }).with_children(|h| {
                                h.spawn((Text::new(""), text(17.0, GREEN), Pickable::IGNORE, Part::Kind(k)));
                                h.spawn((Text::new(""), text(12.0, GREEN), Node { padding: UiRect::axes(Val::Px(6.0), Val::Px(1.0)), border: UiRect::all(Val::Px(1.0)), ..default() }, BorderColor::all(GREEN.with_alpha(0.5)), Pickable::IGNORE, Part::Badge(k)));
                            });
                            m.spawn((Text::new(""), text(16.0, Color::WHITE), Pickable::IGNORE, Part::What(k)));
                            m.spawn((Text::new(""), text(13.0, DIM), Pickable::IGNORE, Part::From(k)));
                            m.spawn(Node { column_gap: Val::Px(12.0), margin: UiRect::top(Val::Px(4.0)), ..default() }).with_children(|f| {
                                f.spawn((Text::new(""), text(14.0, DIM), Node { width: Val::Px(110.0), flex_shrink: 0.0, ..default() }, Pickable::IGNORE, Part::Labels(k)));
                                f.spawn((Text::new(""), text(14.0, GREEN), Pickable::IGNORE, Part::Values(k)));
                            });
                            m.spawn((Text::new(""), text(14.0, GREEN), Pickable::IGNORE, Part::Note(k)));
                        });
                        // the right: the pay, the time, Abandon
                        c.spawn(Node { flex_direction: FlexDirection::Column, align_items: AlignItems::FlexEnd, row_gap: Val::Px(6.0), width: Val::Px(220.0), flex_shrink: 0.0, ..default() }).with_children(|m| {
                            m.spawn((Text::new(""), text(18.0, AMBER), TextLayout::justify(Justify::Right), Pickable::IGNORE, Part::Pays(k)));
                            m.spawn((Text::new(""), text(15.0, GREEN), TextLayout::justify(Justify::Right), Pickable::IGNORE, Part::Time(k)));
                            m.spawn(Node { flex_grow: 1.0, min_height: Val::Px(6.0), ..default() });
                            button(m, "Abandon", AbandonButton(k)).observe(move |ev: On<PointerClick>, mut missions: ResMut<Missions>, mut ship: ResMut<Ship>, galaxy: Res<Galaxy>, clock: Res<SimClock>, mut msg: ResMut<Message>| {
                                if left(&ev) && k < missions.active.len() {
                                    let s = missions.abandon(k, &mut ship, &galaxy, clock.t);
                                    msg.mission(s);
                                }
                            });
                        });
                    });
                }
            });
        });
}

/// a day and time of game time
fn when(t: f64) -> String {
    let s = t.max(0.0) as i64;
    format!("day {} {:02}:{:02}", s / 86400 + 1, s / 3600 % 24, s / 60 % 60)
}

impl Mission {
    /// The particulars, for its card: a label and a value each.
    fn particulars(&self, galaxy: &Galaxy, fleet: &Fleet, live: bool) -> Vec<(&'static str, String)> {
        let sys = |i: usize| galaxy.systems[i].name.clone();
        let mut v = Vec::new();
        match &self.task {
            Task::Cargo { good, tonnes, to, deposit } => {
                let j = jumps(galaxy, self.from, *to).unwrap_or(0);
                v.push(("deliver to", format!("{}, {} system", self.name, sys(*to))));
                v.push(("distance", format!("{j} jump{} from {}", if j == 1 { "" } else { "s" }, sys(self.from))));
                v.push(("cargo", format!("{tonnes} t of {}", market::GOODS[*good].to_lowercase())));
                v.push(("deposit", format!("{deposit} cr, back on delivery")));
            }
            Task::Mine { good, tonnes, got, .. } => {
                v.push(("asteroid", format!("{}, {} system", self.name, sys(self.from))));
                v.push(("bring it to", self.station.clone()));
                v.push(("mined", format!("{} of {tonnes} t of {}", (*got).min(*tonnes), market::GOODS[*good].to_lowercase())));
            }
            Task::Bounty { target } | Task::Raid { target } => match fleet.npc(*target) {
                Some(n) if n.leg.sys() != usize::MAX => {
                    let c = &CLASSES[n.class];
                    v.push(("target", format!("{}, a {} ({})", self.name, c.name, c.kind)));
                    v.push(("armed with", arms_word(&n.arms)));
                    if live {
                        v.push(("last seen", format!("{} system", sys(n.leg.sys()))));
                    }
                }
                _ => v.push(("target", format!("{} (gone)", self.name))),
            },
            Task::Repair { o, .. } | Task::Hack { o, .. } | Task::Download { o, .. } | Task::Destroy { o, .. } => {
                let j = jumps(galaxy, self.from, o.sys).unwrap_or(0);
                v.push(("object", format!("{}, a {}", self.name, o.kind.name())));
                v.push(("whose", FACTIONS[o.owner as usize].name.to_string()));
                v.push(("where", format!("round {}, {} system", o.near, sys(o.sys))));
                v.push(("distance", format!("{j} jump{} from {}", if j == 1 { "" } else { "s" }, sys(self.from))));
                let g = ObjRef::guards(&self.task);
                if g > 0 {
                    v.push(("guarded by", format!("{g} warship{}", if g == 1 { "" } else { "s" })));
                }
                match &self.task {
                    Task::Download { got, .. } => v.push(("the data", if *got { format!("aboard: back to {}", self.station) } else { "not yet".into() })),
                    Task::Repair { .. } | Task::Hack { .. } => v.push(("with", "a drone, docked at it".into())),
                    _ => {}
                }
            }
        }
        v
    }
}

/// Y opens and closes the missions screen (Esc closes it); its cards.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn screen_ui(
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<MissionScreen>,
    missions: Res<Missions>,
    galaxy: Res<Galaxy>,
    fleet: Res<Fleet>,
    clock: Res<SimClock>,
    mut root: Single<&mut Node, (With<MissionRoot>, Without<ActiveCard>, Without<AbandonButton>)>,
    mut commands: Commands,
    mut cards: Query<(Entity, &ActiveCard, &mut Node, &mut BorderColor, &mut BackgroundColor), (Without<MissionRoot>, Without<AbandonButton>)>,
    mut abandon: Query<(&AbandonButton, &mut Node), (Without<MissionRoot>, Without<ActiveCard>)>,
    mut texts: Query<(&Part, &mut Text, &mut TextColor, Option<&mut BorderColor>), Without<ActiveCard>>,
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
    let ended = if screen.hide_ended { 0 } else { missions.done.len() };
    let shown = n + ended;
    // (up and down the cards with the arrow keys)
    let by = keys.just_pressed(KeyCode::ArrowDown) as i32 - keys.just_pressed(KeyCode::ArrowUp) as i32;
    if by != 0 && shown > 0 {
        screen.at = (screen.at as i32 + by).clamp(0, shown as i32 - 1) as usize;
    }
    if screen.at >= shown {
        screen.at = shown.saturating_sub(1);
    }
    for (e, c, mut node, mut border, mut bg) in cards.iter_mut() {
        let want = if c.0 < shown { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
        let live = c.0 < n;
        let picked = c.0 == screen.at;
        let b = BorderColor::all(if picked { AMBER } else if live { GREEN.with_alpha(0.4) } else { ENDED.with_alpha(0.35) });
        if *border != b {
            *border = b;
        }
        let want = if live { CARD_BG } else { CARD_BG_ENDED };
        if bg.0 != want {
            bg.0 = want;
        }
        if picked && by != 0 {
            commands.entity(e).insert(crate::scroll::ScrollTo);
        }
    }
    for (a, mut node) in abandon.iter_mut() {
        let want = if a.0 < n { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
    }
    for (part, mut t, mut col, border) in texts.iter_mut() {
        let (s, c) = match *part {
            Part::Heading => (format!("MISSIONS   {n} of {MAX_ACTIVE} on"), AMBER),
            Part::Filter => ((if screen.hide_ended { "Show ended" } else { "Hide ended" }).to_string(), GREEN),
            Part::Empty => (
                match (n, missions.done.len()) {
                    (0, 0) => "No missions yet: the stations' mission boards have work.".to_string(),
                    (0, _) if screen.hide_ended => "No missions on (the ended ones hidden).".to_string(),
                    _ => String::new(),
                },
                DIM,
            ),
            Part::Kind(k) | Part::Badge(k) | Part::What(k) | Part::From(k) | Part::Labels(k) | Part::Values(k) | Part::Pays(k) | Part::Time(k) | Part::Note(k) => {
                // the card's mission: on, or ended (and how)
                let (m, out) = if k < n {
                    (Some(&missions.active[k]), None)
                } else if k < shown {
                    let o = &missions.done[k - n];
                    (o.mission.as_ref(), Some(o))
                } else {
                    continue;
                };
                let live = out.is_none();
                let tint = |c: Color| if live { c } else { ENDED };
                match *part {
                    Part::Kind(_) => match m {
                        Some(m) if live => (format!("M{}  {}", k + 1, m.kind_word()), level_colour(m.level)),
                        Some(m) => (m.kind_word().to_string(), ENDED),
                        None => ("MISSION".into(), ENDED),
                    },
                    Part::Badge(_) => {
                        let (s, c) = match out {
                            None => {
                                let late = m.is_some_and(|m| m.deadline - clock.t < m.secs * 0.25);
                                ("ON".to_string(), if late { AMBER } else { GREEN })
                            }
                            Some(o) => (o.end.word().to_string(), match o.end {
                                End::Done => GREEN.with_alpha(0.7),
                                End::Failed => RED.with_alpha(0.8),
                                End::Abandoned | End::Void => ENDED,
                            }),
                        };
                        if let Some(mut b) = border {
                            *b = BorderColor::all(c.with_alpha(0.6));
                        }
                        (s, c)
                    }
                    Part::What(_) => (m.map_or(String::new(), |m| capitalise(&m.what(&galaxy))), tint(Color::WHITE)),
                    Part::From(_) => (
                        m.map_or(String::new(), |m| format!("for {}, at {} ({} system)", FACTIONS[m.faction as usize].name, m.station, galaxy.systems[m.from].name)),
                        DIM,
                    ),
                    Part::Labels(_) | Part::Values(_) => {
                        let rows = m.map_or_else(Vec::new, |m| m.particulars(&galaxy, &fleet, live));
                        let labels = matches!(part, Part::Labels(_));
                        let s = rows.iter().map(|(l, v)| if labels { l.to_string() } else { v.clone() }).collect::<Vec<_>>().join("\n");
                        (s, if labels { DIM } else { tint(GREEN) })
                    }
                    Part::Pays(_) => (
                        m.map_or(String::new(), |m| format!("{} cr\nstanding {:+.0}", m.reward, m.standing)),
                        tint(AMBER),
                    ),
                    Part::Time(_) => match (m, out) {
                        (Some(m), None) => {
                            let left = m.deadline - clock.t;
                            let c = if left < m.secs * 0.25 { AMBER } else { GREEN };
                            (format!("{} left\nof {}", if left > 0.0 { span(left) } else { "no time".into() }, span(m.secs)), c)
                        }
                        (_, Some(o)) if o.at > 0.0 => (format!("ended {}", when(o.at)), ENDED),
                        _ => (String::new(), ENDED),
                    },
                    Part::Note(_) => match out {
                        Some(o) => (o.text.clone(), match o.end {
                            End::Done => GREEN.with_alpha(0.6),
                            End::Failed => RED.with_alpha(0.65),
                            End::Abandoned | End::Void => AMBER.with_alpha(0.55),
                        }),
                        None => (String::new(), GREEN),
                    },
                    _ => continue,
                }
            }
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

    /// Boards offer work with the objects in space, quickly enough.
    #[test]
    fn object_offers() {
        let g = crate::galaxy::generate_galaxy(crate::galaxy::GALAXY_SEED);
        let model = SystemModel::new(&g, g.start);
        let st = model.info.hub().unwrap().clone();
        let objects = crate::objects::Objects::default();
        let m = Missions::default();
        let t0 = std::time::Instant::now();
        let mut n = 0;
        for week in 0..10 {
            let o = m.object_offers(&g, &model, &objects, 1, model.hub.unwrap(), &st, week);
            n += o.len();
            for x in &o {
                println!("{} {} {} cr", x.kind_word(), x.name, x.reward);
            }
        }
        println!("{:?} for 10 boards", t0.elapsed());
        assert!(n > 5);
    }

    /// A mining run in the same system leaves time to get there and back
    /// however far the rock lies, laden, as often as the hold needs, in
    /// the smallest hold and the biggest.
    #[test]
    fn mining_runs_allow_the_flight() {
        let g = crate::galaxy::generate_galaxy(crate::galaxy::GALAXY_SEED);
        let (mut lo, mut hi) = (f64::MAX, 0.0f64);
        let mut n = 0;
        for i in 0..g.systems.len() {
            let info = crate::galaxy::generate_system(&g.systems[i]);
            let mining = info.hub().and_then(crate::factions::station_owner).is_some_and(|f| FACTIONS[f as usize].kind == crate::factions::Kind::Mining);
            if !mining {
                continue;
            }
            let model = SystemModel::new(&g, i);
            let mut ship = crate::player::new_ship(&g, &model, 0.0);
            let st = model.hub.unwrap();
            for class in [0, ship.class] {
                ship.class = class;
                let c = &crate::ships::CLASSES[class];
                let a = c.perf_at(c.dry_t + c.capacity as f64 + c.fuel_cap as f64).main;
                for (rock, b) in model.bodies.iter().enumerate().filter(|(_, b)| b.kind == crate::world::BodyKind::Asteroid && b.ore.is_some()) {
                    let _ = b;
                    for tonnes in [4, 32] {
                        let secs = mining_secs(&model, &ship, st, rock, tonnes, 0.0);
                        let d = (model.state(rock, 0.0).0 - model.state(st, 0.0).0).length();
                        let flight = tonnes.div_ceil(c.capacity) as f64 * 2.0 * 2.0 * (d / a).sqrt();
                        assert!(secs > flight * 1.3 + tonnes as f64 * HOUR, "{}: {:.1} AU, {tonnes} t in a {}: {:.0} h for {:.0} h of flight", g.systems[i].name, d / 1.496e11, c.name, secs / HOUR, flight / HOUR);
                        lo = lo.min(secs);
                        hi = hi.max(secs);
                        n += 1;
                    }
                }
            }
            if n > 400 {
                break;
            }
        }
        println!("{n} runs: {:.1} to {:.1} days", lo / 86_400.0, hi / 86_400.0);
        assert!(n > 20);
    }

    /// Trips take longer the more jumps, and always some time.
    #[test]
    fn trips_allow_time() {
        assert!(trip_secs(0) >= 72.0 * HOUR);
        assert!(trip_secs(3) > trip_secs(1));
        // a jump away: some six and a half days; five: seventeen
        assert!((trip_secs(1) / 86_400.0 - 6.4).abs() < 0.1, "{}", trip_secs(1) / 86_400.0);
        assert!((trip_secs(5) / 86_400.0 - 16.9).abs() < 0.1, "{}", trip_secs(5) / 86_400.0);
        assert_eq!(span(26.0 * HOUR), "1 d 2 h");
    }
}
