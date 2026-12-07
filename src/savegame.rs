//! Saved games: one file, binary, in the player's home folder
//! (`~/.driftline/save.bin`).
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
    pub fuel: f32,
    pub hull: f32,
    pub fit: crate::modules::Fit,
    pub bays: [[Option<u8>; crate::weapons::SLOTS]; crate::weapons::MAX_BAYS],
    pub health: crate::systems::Health,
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
}

/// A saved game to start the game from (it is built from it).
#[derive(Resource)]
pub struct PendingLoad(pub SaveGame);

/// where the game is saved
pub fn path() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map_or_else(|| PathBuf::from("."), PathBuf::from);
    home.join(".driftline").join("save.bin")
}

/// Is there a saved game, and can it be loaded: its version and a line
/// about it, or why not.
pub fn peek() -> Option<Result<String, String>> {
    let bytes = std::fs::read(path()).ok()?;
    Some(read_bytes(&bytes).map(|s| {
        let days = s.t / 86_400.0;
        format!("{} cr, day {:.0}", s.ship.credits, days.floor() + 1.0)
    }))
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
    bincode::deserialize(&bytes[14..]).map_err(|e| format!("the saved game is damaged ({e})"))
}

/// Read the saved game.
pub fn read() -> Result<SaveGame, String> {
    let bytes = std::fs::read(path()).map_err(|_| "no saved game".to_string())?;
    read_bytes(&bytes)
}

/// Write `save` (the header, then the game).
pub fn write(save: &SaveGame) -> Result<(), String> {
    let mut bytes = MAGIC.to_vec();
    let (x, y, z) = version();
    for n in [x, y, z] {
        bytes.extend(n.to_le_bytes());
    }
    bytes.extend(bincode::serialize(save).map_err(|e| e.to_string())?);
    let p = path();
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // (written whole, then put in place: a crash mid-write leaves the old)
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
}

/// The game as it stands, to save: only docked.
pub fn capture(ship: &Ship, model: &SystemModel, clock: &SimClock, fleet: &crate::npc::Fleet, stocks: &Stocks, deposits: &Deposits) -> Result<SaveGame, String> {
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
            fuel: ship.fuel,
            hull: ship.hull,
            fit: ship.fit,
            bays: ship.bays,
            health: ship.health.clone(),
            run: ship.run,
            station: ship.station,
            port: ship.port,
            jump_dest: ship.jump_dest,
        },
        npcs: fleet.npcs.clone(),
        stocks: stocks.clone(),
        deposits: deposits.clone(),
    })
}

/// Save the game now (from the game menu): what to say.
pub fn save_now(ship: &Ship, model: &SystemModel, clock: &SimClock, fleet: &crate::npc::Fleet, stocks: &Stocks, deposits: &Deposits, msg: &mut Message) -> bool {
    match capture(ship, model, clock, fleet, stocks, deposits).and_then(|s| write(&s)) {
        Ok(()) => {
            msg.show(format!("Game saved (version {}).", version_label()));
            true
        }
        Err(e) => {
            msg.show(e);
            false
        }
    }
}

/// The ship as saved, onto a new one (docked where it was saved).
pub fn restore_ship(ship: &mut Ship, s: &SavedShip) {
    ship.class = s.class;
    ship.credits = s.credits;
    ship.cargo = s.cargo;
    ship.fuel = s.fuel;
    ship.hull = s.hull;
    ship.fit = s.fit;
    ship.bays = s.bays;
    ship.health = s.health.clone();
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
