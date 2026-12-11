//! Saved games: five slots, a file each, binary, in the player's home
//! folder (`~/.driftline/save1.bin` to `save5.bin`; an older single
//! `save.bin` becomes slot 1).
//!
//! A file starts with a header: the magic `DRIFTSAV`, then the version of
//! the game that wrote it, three little-endian u16s (x.y.z, the crate's
//! version). The game's version is x.y.z: z goes up for a small change
//! that keeps saved games working, y for one that breaks them, x for a
//! major feature (which breaks them too). A file loads only if its x and
//! y are this game's.
//!
//! The rest is the game (bincode): the ship (its class, fit, systems'
//! durability, cargo, fuel, credits, missiles, the run's figures), where
//! it is docked, the game time, the traffic (every ship's timetable,
//! cargo, hull, arms and grudges), the markets' stocks and the asteroids
//! mined. A game is saved docked, so nothing is in flight.

use crate::drone::Deposits;
use crate::market::Stocks;
use crate::npc::Npc;
use crate::player::{Message, RunStats, Ship, SimClock};
use crate::world::SystemModel;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const MAGIC: &[u8; 8] = b"DRIFTSAV";

/// This game's version, x.y.z (the crate's).
pub fn version() -> (u16, u16, u16) {
    let mut v = env!("CARGO_PKG_VERSION").split('.').map(|n| n.parse::<u16>().unwrap_or(0));
    (v.next().unwrap_or(0), v.next().unwrap_or(0), v.next().unwrap_or(0))
}

pub fn version_label() -> String {
    let (x, y, z) = version();
    format!("{x}.{y}.{z}")
}

/// The player's ship as saved.
#[derive(Serialize, Deserialize, Clone)]
pub struct SavedShip {
    pub class: usize,
    pub credits: i64,
    pub cargo: [u32; crate::market::N_GOODS],
    pub paid: [i64; crate::market::N_GOODS],
    pub fuel: f32,
    pub hull: f32,
    pub fit: crate::modules::Fit,
    pub bays: [[Option<u8>; crate::weapons::SLOTS]; crate::weapons::MAX_BAYS],
    pub pds_ammo: [u32; 6],
    pub health: crate::systems::Health,
    pub standing: [f32; crate::factions::N_FACTIONS],
    pub run: RunStats,
    pub station: usize,
    pub port: Option<usize>,
    pub jump_dest: Option<usize>,
}

/// A saved game.
#[derive(Serialize, Deserialize, Clone)]
pub struct SaveGame {
    /// which system, and the game time
    pub system: usize,
    pub t: f64,
    pub ship: SavedShip,
    pub npcs: Vec<Npc>,
    pub stocks: Stocks,
    pub deposits: Deposits,
    pub missions: crate::missions::Missions,
    /// what has become of the objects in space
    pub objects: crate::objects::Objects,
}

/// Games saved by 0.26.22 to 0.26.24, when a rack held up to 24 tubes:
/// read in as they were, and each rack cut back to its size (what was
/// loaded past it paid back in full).
const WIDE_TUBES: usize = 24;
const WIDE_FROM_Z: u16 = 22;
const WIDE_TO_Z: u16 = 24;

#[derive(Deserialize)]
struct WideShip {
    class: usize,
    credits: i64,
    cargo: [u32; crate::market::N_GOODS],
    paid: [i64; crate::market::N_GOODS],
    fuel: f32,
    hull: f32,
    fit: crate::modules::Fit,
    bays: [[Option<u8>; WIDE_TUBES]; crate::weapons::MAX_BAYS],
    pds_ammo: [u32; 6],
    health: crate::systems::Health,
    standing: [f32; crate::factions::N_FACTIONS],
    run: RunStats,
    station: usize,
    port: Option<usize>,
    jump_dest: Option<usize>,
}

#[derive(Deserialize)]
struct WideGame {
    system: usize,
    t: f64,
    ship: WideShip,
    npcs: Vec<Npc>,
    stocks: Stocks,
    deposits: Deposits,
    missions: crate::missions::Missions,
    objects: crate::objects::Objects,
}

impl From<WideGame> for SaveGame {
    fn from(g: WideGame) -> SaveGame {
        let o = g.ship;
        let sizes: Vec<usize> = o.fit.marks(crate::modules::Kind::MissileBay).iter().map(|&m| crate::modules::bay_tubes(m)).collect();
        let mut bays = [[None; crate::weapons::SLOTS]; crate::weapons::MAX_BAYS];
        let mut refund = 0;
        for (b, (bay, wide)) in bays.iter_mut().zip(o.bays).enumerate() {
            let size = sizes.get(b).copied().unwrap_or(0).min(crate::weapons::SLOTS);
            // (loaded tubes kept in order, as many as the rack holds)
            let mut loaded = wide.into_iter().flatten();
            for t in bay.iter_mut().take(size) {
                *t = loaded.next();
            }
            refund += loaded.map(|k| crate::weapons::MISSILES[k as usize].price).sum::<i64>();
        }
        let ship = SavedShip {
            class: o.class,
            credits: o.credits + refund,
            cargo: o.cargo,
            paid: o.paid,
            fuel: o.fuel,
            hull: o.hull,
            fit: o.fit,
            bays,
            pds_ammo: o.pds_ammo,
            health: o.health,
            standing: o.standing,
            run: o.run,
            station: o.station,
            port: o.port,
            jump_dest: o.jump_dest,
        };
        SaveGame { system: g.system, t: g.t, ship, npcs: g.npcs, stocks: g.stocks, deposits: g.deposits, missions: g.missions, objects: g.objects }
    }
}

/// A saved game to start the game from (it is built from it).
#[derive(Resource)]
pub struct PendingLoad(pub SaveGame);

/// how many slots there are
pub const SLOTS: usize = 5;

/// the folder the games are saved in (an older single save moved into
/// slot 1)
pub(crate) fn dir() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map_or_else(|| PathBuf::from("."), PathBuf::from);
    let d = home.join(".driftline");
    let (old, first) = (d.join("save.bin"), d.join("save1.bin"));
    if old.exists() && !first.exists() {
        let _ = std::fs::rename(&old, &first);
    }
    d
}

/// where slot `slot` (from 0) is saved
pub fn path(slot: usize) -> PathBuf {
    dir().join(format!("save{}.bin", slot + 1))
}

/// What is in a slot, for the slot lists.
pub enum SlotState {
    Empty,
    /// there, but it can't be loaded: why
    Bad(String),
    /// a game: a line about it, and when it was saved
    Game(String, std::time::SystemTime),
}

/// Every slot, as it is.
pub fn slots() -> Vec<SlotState> {
    let galaxy = crate::galaxy::generate_galaxy(crate::galaxy::GALAXY_SEED);
    (0..SLOTS)
        .map(|k| {
            let p = path(k);
            let Ok(bytes) = std::fs::read(&p) else { return SlotState::Empty };
            match read_bytes(&bytes) {
                Err(e) => SlotState::Bad(e),
                Ok(g) => {
                    let when = std::fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                    let class = crate::ships::CLASSES.get(g.ship.class).map_or("?", |c| c.name);
                    let sys = galaxy.systems.get(g.system).map_or("?".to_string(), |s| s.name.clone());
                    SlotState::Game(format!("{class}, {sys}, {} cr, day {:.0}", g.ship.credits, (g.t / 86_400.0).floor() + 1.0), when)
                }
            }
        })
        .collect()
}

/// The slot saved last, that can be loaded, and a line about it.
pub fn latest() -> Option<(usize, String)> {
    slots()
        .into_iter()
        .enumerate()
        .filter_map(|(k, s)| match s {
            SlotState::Game(line, when) => Some((k, line, when)),
            _ => None,
        })
        .max_by_key(|s| s.2)
        .map(|(k, line, _)| (k, line))
}

/// how long ago `when` was, in words
fn ago(when: std::time::SystemTime) -> String {
    let s = std::time::SystemTime::now().duration_since(when).map_or(0, |d| d.as_secs());
    match s {
        s if s < 60 => "just now".into(),
        s if s < 3600 => format!("{} min ago", s / 60),
        s if s < 86_400 => format!("{} h ago", s / 3600),
        s => format!("{} days ago", s / 86_400),
    }
}

fn read_bytes(bytes: &[u8]) -> Result<SaveGame, String> {
    if bytes.len() < 14 || &bytes[..8] != MAGIC {
        return Err("not a saved game".into());
    }
    let n = |i: usize| u16::from_le_bytes([bytes[8 + i * 2], bytes[9 + i * 2]]);
    let (x, y, z) = (n(0), n(1), n(2));
    let (mx, my, _) = version();
    if (x, y) != (mx, my) {
        return Err(format!("saved by version {x}.{y}.{z}, which this one ({}) can't load", version_label()));
    }
    let damaged = |e: bincode::Error| format!("the saved game is damaged ({e})");
    // (saved while the racks were bigger: read as it was then)
    if (x, y) == (0, 26) && (WIDE_FROM_Z..=WIDE_TO_Z).contains(&z) {
        return bincode::deserialize::<WideGame>(&bytes[14..]).map(SaveGame::from).map_err(damaged);
    }
    bincode::deserialize(&bytes[14..]).map_err(damaged)
}

/// Read the game saved in `slot`.
pub fn read(slot: usize) -> Result<SaveGame, String> {
    let bytes = std::fs::read(path(slot)).map_err(|_| "no saved game".to_string())?;
    read_bytes(&bytes)
}

/// Write `save` into `slot` (the header, then the game).
pub fn write(slot: usize, save: &SaveGame) -> Result<(), String> {
    let mut bytes = MAGIC.to_vec();
    let (x, y, z) = version();
    for n in [x, y, z] {
        bytes.extend(n.to_le_bytes());
    }
    bytes.extend(bincode::serialize(save).map_err(|e| e.to_string())?);
    let p = path(slot);
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // (written whole, then put in place: a crash mid-write leaves the old)
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// The game as it stands, to save: only docked.
#[allow(clippy::too_many_arguments)]
pub fn capture(ship: &Ship, model: &SystemModel, clock: &SimClock, fleet: &crate::npc::Fleet, stocks: &Stocks, deposits: &Deposits, missions: &crate::missions::Missions, objects: &crate::objects::Objects) -> Result<SaveGame, String> {
    if !ship.docked || ship.wrecked.is_some() {
        return Err("Dock at a station to save the game.".into());
    }
    Ok(SaveGame {
        system: model.index,
        t: clock.t,
        ship: SavedShip {
            class: ship.class,
            credits: ship.credits,
            cargo: ship.cargo,
            paid: ship.paid,
            fuel: ship.fuel,
            hull: ship.hull,
            fit: ship.fit,
            bays: ship.bays,
            pds_ammo: ship.pds_ammo,
            health: ship.health.clone(),
            standing: ship.standing,
            run: ship.run,
            station: ship.station,
            port: ship.port,
            jump_dest: ship.jump_dest,
        },
        npcs: fleet.npcs.clone(),
        stocks: stocks.clone(),
        deposits: deposits.clone(),
        missions: missions.clone(),
        objects: objects.clone(),
    })
}

/// Save the game now into `slot` (from the game menu): what to say.
#[allow(clippy::too_many_arguments)]
pub fn save_now(slot: usize, ship: &Ship, model: &SystemModel, clock: &SimClock, fleet: &crate::npc::Fleet, stocks: &Stocks, deposits: &Deposits, missions: &crate::missions::Missions, objects: &crate::objects::Objects, msg: &mut Message) -> bool {
    match capture(ship, model, clock, fleet, stocks, deposits, missions, objects).and_then(|s| write(slot, &s)) {
        Ok(()) => {
            msg.show(format!("Game saved in slot {} (version {}).", slot + 1, version_label()));
            true
        }
        Err(e) => {
            msg.show(e);
            false
        }
    }
}

/// A list of the slots, to save into (`save`) or load from: laid out
/// (again) while not `built`.
#[derive(Component)]
pub struct SlotList {
    pub save: bool,
    pub built: bool,
}

/// a slot's row in a list
#[derive(Component)]
pub struct SlotRow;

const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgb(0.5, 0.65, 0.58);
const ROW: Color = Color::srgba(0.05, 0.16, 0.1, 1.0);
const ROW_LIT: Color = Color::srgba(0.12, 0.34, 0.2, 1.0);

/// What saving reads.
#[derive(bevy::ecs::system::SystemParam)]
pub struct SaveInputs<'w> {
    ship: Res<'w, Ship>,
    model: Res<'w, SystemModel>,
    fleet: Res<'w, crate::npc::Fleet>,
    stocks: Res<'w, Stocks>,
    deposits: Res<'w, Deposits>,
    missions: Res<'w, crate::missions::Missions>,
    objects: Res<'w, crate::objects::Objects>,
}

impl SaveInputs<'_> {
    /// docked (a game can be saved)
    pub fn docked(&self) -> bool {
        self.ship.docked && self.ship.wrecked.is_none()
    }

    /// the ship lost (the death screen up)
    pub fn wrecked(&self) -> bool {
        self.ship.wrecked.is_some()
    }

    /// Save the game into `slot` (from 0): whether it was.
    pub fn save(&self, slot: usize, clock: &SimClock, msg: &mut Message) -> bool {
        save_now(slot, &self.ship, &self.model, clock, &self.fleet, &self.stocks, &self.deposits, &self.missions, &self.objects, msg)
    }
}

/// Lay out the slot lists not yet built: a row for each slot (what is
/// in it, when it was saved); a click saves into it, or loads it.
pub fn slot_lists(mut commands: Commands, mut lists: Query<(Entity, &mut SlotList)>) {
    for (e, mut list) in lists.iter_mut() {
        if list.built {
            continue;
        }
        list.built = true;
        let save = list.save;
        let states = slots();
        commands.entity(e).despawn_related::<Children>().with_children(|l| {
            for (k, st) in states.into_iter().enumerate() {
                // (loading: only a game that loads; saving: any slot)
                let (line, when, usable) = match st {
                    SlotState::Empty => ("empty".to_string(), String::new(), save),
                    SlotState::Bad(why) => (why, String::new(), save),
                    SlotState::Game(line, at) => (line, ago(at), true),
                };
                let colour = if usable { GREEN } else { DIM };
                let mut row = l.spawn((
                    Node { flex_direction: FlexDirection::Column, padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
                    BorderColor::all(colour.with_alpha(if usable { 0.6 } else { 0.25 })),
                    BackgroundColor(ROW),
                    SlotRow,
                ));
                row.with_children(|r| {
                    r.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|h| {
                        h.spawn((Text::new(format!("SLOT {}", k + 1)), TextFont::from_font_size(13.0), TextColor(colour), bevy::picking::Pickable::IGNORE));
                        h.spawn((Text::new(when), TextFont::from_font_size(11.0), TextColor(DIM), bevy::picking::Pickable::IGNORE));
                    });
                    r.spawn((Text::new(line), TextFont::from_font_size(12.0), TextColor(if usable { Color::srgb(0.6, 0.75, 0.66) } else { DIM }), bevy::picking::Pickable::IGNORE));
                });
                if !usable {
                    continue;
                }
                row.observe(|ev: On<bevy::picking::events::PointerOver>, mut q: Query<&mut BackgroundColor, With<SlotRow>>| {
                    if let Ok(mut bg) = q.get_mut(ev.entity) {
                        bg.0 = ROW_LIT;
                    }
                })
                .observe(|ev: On<bevy::picking::events::PointerOut>, mut q: Query<&mut BackgroundColor, With<SlotRow>>| {
                    if let Ok(mut bg) = q.get_mut(ev.entity) {
                        bg.0 = ROW;
                    }
                });
                if save {
                    row.observe(move |ev: On<bevy::picking::events::PointerClick>, game: SaveInputs, mut msg: ResMut<Message>, mut clock: ResMut<SimClock>, mut menu: ResMut<crate::gamemenu::GameMenu>| {
                        if ev.button == bevy::picking::pointer::PointerButton::Primary {
                            save_now(k, &game.ship, &game.model, &clock, &game.fleet, &game.stocks, &game.deposits, &game.missions, &game.objects, &mut msg);
                            // (back to the game, where the message says how it went)
                            menu.close(&mut clock);
                        }
                    });
                } else {
                    row.observe(move |ev: On<bevy::picking::events::PointerClick>, mut commands: Commands, state: Res<State<crate::start::AppState>>, mut next: ResMut<NextState<crate::start::AppState>>| {
                        if ev.button != bevy::picking::pointer::PointerButton::Primary {
                            return;
                        }
                        if let Ok(save) = read(k) {
                            commands.insert_resource(PendingLoad(save));
                            // (from a game, through the title screen: it is
                            // torn down and built again from the save)
                            next.set(if *state.get() == crate::start::AppState::Game { crate::start::AppState::Start } else { crate::start::AppState::Game });
                        }
                    });
                }
            }
        });
    }
}

/// The ship as saved, onto a new one (docked where it was saved).
pub fn restore_ship(ship: &mut Ship, s: &SavedShip) {
    ship.class = s.class;
    ship.credits = s.credits;
    ship.cargo = s.cargo;
    ship.paid = s.paid;
    ship.fuel = s.fuel;
    ship.hull = s.hull;
    ship.fit = s.fit;
    ship.bays = s.bays;
    ship.pds_ammo = s.pds_ammo;
    ship.health = s.health.clone();
    ship.standing = s.standing;
    ship.run = s.run;
    ship.docked = true;
    ship.station = s.station;
    ship.port = s.port;
    ship.target = Some(s.station);
    ship.jump_dest = s.jump_dest;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_guards_the_version() {
        let (x, y, z) = version();
        let mut bytes = MAGIC.to_vec();
        for n in [x, y + 1, z] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend([0u8; 8]);
        assert!(matches!(read_bytes(&bytes), Err(e) if e.contains("can't load")));
        assert!(read_bytes(b"nonsense, not a save").is_err());
    }
}

