//! Driftline's 3D models: ships (hull, racks, containers, external
//! slots), their modules, missiles, drones and their cradles, faction
//! decals. Built from the data alone (game_core); the game places and
//! animates them. It changes rarely, and builds apart from the game.

pub mod decals;
pub mod drone;
pub mod missile;
pub mod module_model;
pub mod parts;
pub mod ship_model;

// (the data, under the names the game knows it by)
pub use game_core::{factions, modules, ships, textures, weapons};
