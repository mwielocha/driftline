//! Driftline: space trading in a procedural galaxy, with Newtonian flight.

mod devscript;
mod galaxy;
mod hud;
mod market;
mod player;
mod rng;
mod textures;
mod world;

use bevy::prelude::*;
use bevy::transform::TransformSystems;

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Driftline".into(),
                resolution: (1280, 800).into(),
                ..default()
            }),
            ..default()
        }))
        .add_plugins(devscript::DevScriptPlugin)
        .add_systems(Startup, (world::setup_sky, player::setup, hud::setup))
        .add_systems(
            Update,
            (
                player::controls,
                player::docking,
                player::trading,
                player::hyperspace,
                player::physics,
                player::place_visuals,
                world::spin,
                hud::update,
            )
                .chain(),
        )
        .add_systems(
            PostUpdate,
            (hud::click_select, hud::labels, hud::velocity_markers)
                .after(TransformSystems::Propagate),
        )
        .run();
}
