//! Driftline: space trading in a procedural galaxy, with Newtonian flight.

use game_core::{galaxy, rng, ships, textures, wire};
use models::module_model;
mod alarm;
mod autopilot;
mod beacon;
mod camera;
mod scan;
mod collide;
mod jettison;
mod cargo_screen;
mod cursor;
mod damage_fx;
mod devscript;
mod drone;
mod factions;
mod death;
mod gamemenu;
mod docking;
mod gallery;
mod hud;
mod hud_window;
mod jump_fx;
mod map;
mod market;
mod modules;
mod npc;
mod objects;
mod npc_drones;
mod pds;
mod player;
mod flight_panel;
mod railgun;
mod timebar;
mod ship_model;
mod ship_screen;
mod station;
mod savegame;
mod scroll;
mod sfx;
mod sound;
mod synth;
mod music;
mod start;
mod systems;
mod table;
mod tidy;
mod status;
mod station_ui;
mod target_view;
mod weapons;
mod world;
mod missions;
mod yard;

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
        .init_resource::<gallery::Gallery>()
        .add_systems(Update, gallery::preview)
        .add_systems(PreUpdate, gallery::keys.after(bevy::input::InputSystems).after(devscript::ScriptSet).before(gamemenu::keys))
        .add_systems(Update, (gallery::show, gallery::cold_engines).chain())
        .add_plugins(bevy::core_pipeline::fullscreen_material::FullscreenMaterialPlugin::<jump_fx::JumpLens>::default())
        .add_plugins(MaterialPlugin::<world::WorldMaterial>::default())
        .add_plugins(MaterialPlugin::<world::AtmosphereMaterial>::default())
        .add_plugins(MaterialPlugin::<world::BeamMaterial>::default())
        .init_resource::<jump_fx::JumpSeq>()
        .init_resource::<camera::View>()
        .add_plugins(hud_window::HudWindowPlugin)
        .init_resource::<map::MapState>()
        .init_resource::<jettison::Queue>()
        .init_resource::<cargo_screen::CargoScreen>()
        .init_resource::<station_ui::StationScreen>()
        .init_resource::<missions::Missions>()
        .init_resource::<market::Stocks>()
        .init_resource::<drone::Drones>()
        .init_resource::<drone::Deposits>()
        .init_resource::<objects::Objects>()
        .init_resource::<objects::Here>()
        .init_resource::<npc_drones::MinerDrones>()
        .init_resource::<npc_drones::SalvageDrones>()
        .init_resource::<weapons::Missiles>()
        .init_resource::<weapons::FireRequest>()
        .init_resource::<hud::Stick>()
        .init_resource::<pds::Guns>()
        .init_resource::<table::Sorts>()
        .init_resource::<sound::Fight>()
        .init_resource::<death::DeathScreen>()
        .init_resource::<railgun::Rail>()
        .init_resource::<railgun::Kicks>()
        .init_resource::<damage_fx::WoundLook>()
        .add_systems(Update, (beacon::spawn, beacon::place).chain().after(camera::place).after(objects::place).before(hud::update).run_if(in_state(start::AppState::Game)))
        .add_systems(Update, beacon::animate)
        .add_systems(Update, (damage_fx::marks, damage_fx::sparks).chain().after(ship_model::rebuild).run_if(in_state(start::AppState::Game)))
        .init_resource::<weapons::DevCrate>()
        .init_resource::<weapons::DevKill>()
        .add_plugins(bevy::app::HierarchyPropagatePlugin::<bevy::camera::visibility::RenderLayers>::new(PostUpdate))
        .init_gizmo_group::<map::MapGizmos>()
        .init_state::<start::AppState>()
        // the start screen first (a dev script goes straight into the game,
        // unless DRIFTLINE_START is set)
        .add_systems(Startup, (start::initial_state, factions::make_logos, cursor::setup, table::setup, sound::setup))
        .add_systems(OnEnter(start::AppState::Start), start::spawn)
        .add_systems(Update, start::update.run_if(in_state(start::AppState::Start)))
        .add_systems(OnExit(start::AppState::Start), start::despawn_parts)
        // the loading screen, while the game is built
        .add_systems(OnEnter(start::AppState::Loading), start::spawn_loading)
        .add_systems(Update, start::loading.run_if(in_state(start::AppState::Loading)))
        .add_systems(OnExit(start::AppState::Loading), start::despawn_loading)
        // the game, built once a loadout is picked, and torn down when the
        // run ends
        .add_systems(OnEnter(start::AppState::Game), (world::setup_sky, player::setup, npc::setup, target_view::setup, weapons::setup, hud::setup, alarm::spawn, ship_model::spawn, camera::setup, map::setup, hud::parent_hud, station_ui::setup, ship_screen::setup, missions::spawn_screen, cargo_screen::spawn, gamemenu::spawn, factions::spawn_screen, start::begin_run).chain())
        .add_systems(OnExit(start::AppState::Game), start::teardown)
        // the saved games' slot lists (the game menu's, the title screen's)
        .add_systems(Update, savegame::slot_lists)
        // the game menu's keys, before anything else hears them
        .add_systems(PreUpdate, gamemenu::keys.after(bevy::input::InputSystems).run_if(in_state(start::AppState::Game)))
        // the scrolling boxes of the screens off the HUD
        .add_systems(Update, (scroll::update, scroll::reveal))
        .add_systems(Update, cursor::keep_visible)
        .add_systems(Update, (world::make_beams, world::update_beams).chain().run_if(in_state(start::AppState::Game)))
        .add_systems(Update, (hud::drive_status, hud::gate_avail).run_if(in_state(start::AppState::Game)))
        .add_systems(
            Update,
            (
                map::input,
                hud::scroll_target,
                camera::controls,
                player::controls,
                player::docking,
                player::hyperspace,
                player::physics,
                npc::simulate,
                player::place_visuals,
                camera::place,
                npc::place,
                (station::animate, station::port_gear),
                ship_model::rebuild,
                ship_model::sync_player,
                ship_model::animate,
                world::spin,
                world::spin_pulsars,
                hud::update,
                jump_fx::animate,
                map::draw,
            )
                .chain()
                .run_if(in_state(start::AppState::Game)),
        )
        // the objects in space: tracked, drawn, labelled
        .add_systems(Update, (objects::track, objects::place).chain().run_if(in_state(start::AppState::Game)).after(camera::place).after(world::spin).before(hud::update).before(weapons::input).before(drone::keep))
        // the drone: launched, flown, drawn, reported
        .add_systems(Update, (drone::keep, weapons::track_crates, drone::fly, drone::place, drone::flames, drone::cradles, drone::dust, drone::status, drone::auto_button).chain().run_if(in_state(start::AppState::Game)).after(camera::place).after(world::spin).before(hud::update).before(weapons::input))
        .add_systems(Update, (npc_drones::fly, npc_drones::dust, npc_drones::salvage).chain().run_if(in_state(start::AppState::Game)).after(camera::place).after(world::spin).after(npc::place))
        .add_systems(Update, devscript::frame_times)
        // the sound: made in the background, played from what happens
        .add_systems(Update, (sound::receive, sound::fight, sound::music, sound::loops).chain())
        .add_systems(Update, railgun::recoil.after(railgun::fly).run_if(in_state(start::AppState::Game)))
        .add_systems(Update, target_view::interference.after(target_view::update).run_if(in_state(start::AppState::Game)))
        .add_systems(Update, (sound::launches, sound::jump_voice).chain().after(weapons::fly).after(railgun::fire).after(sound::receive).run_if(in_state(start::AppState::Game)))
        .add_systems(Update, camera::behind_on_arrival.after(player::hyperspace).before(camera::place).run_if(in_state(start::AppState::Game)))
        .add_systems(Update, npc::contacts.after(npc::simulate).run_if(in_state(start::AppState::Game)))
        .add_systems(Update, (scan::scanning, scan::customs).after(npc::simulate).run_if(in_state(start::AppState::Game)))
        .add_systems(Update, (camera::headlight, hud::headlight_button, hud::scan_bar, ship_model::head_lamps).after(player::physics).after(objects::track).after(npc::simulate).after(drone::fly).run_if(in_state(start::AppState::Game)))
        .add_systems(Update, player::target_changed.after(player::controls).before(player::physics).run_if(in_state(start::AppState::Game)))
        .add_systems(Update, collide::collide.after(npc::simulate).before(player::place_visuals).run_if(in_state(start::AppState::Game)))
        .add_systems(Update, objects::gallery.run_if(in_state(start::AppState::Game)))
        .add_systems(Update, (weapons::input, weapons::fly, pds::guns, railgun::fire, railgun::fly, weapons::split_wrecks, weapons::place, pds::show, railgun::show, railgun::status, weapons::status, weapons::weapons_line, weapons::cards, weapons::bay_arms, weapons::turret_icons, objects::damage, objects::services, modules::gate_buttons, target_view::proxy, target_view::update).chain().run_if(in_state(start::AppState::Game)).after(camera::place).after(world::spin).before(hud::update))
        // the station screen, over the HUD
        .add_systems(Update, (missions::track, missions::screen_ui, station_ui::input, station_ui::update, station_ui::sort_lists, table::heads, missions::board_ui, station_ui::market_keys, status::repair_keys, yard::keys, yard::update, station_ui::owner_panel, station_ui::gate_buttons, station_ui::market_colours, ship_screen::update, ship_screen::slots).chain().run_if(in_state(start::AppState::Game)).after(map::draw))
        .add_systems(Update, (cargo_screen::keys, cargo_screen::update, jettison::run).chain().run_if(in_state(start::AppState::Game)).after(weapons::input))
        .add_systems(Update, (timebar::update, timebar::show, flight_panel::update.after(player::physics), hud::filter_chips, hud::target_card, hud::scroll_messages, hud::undock_button, hud::engine_button, hud::mode_buttons, hud::stick, death::update, alarm::update, systems::running, status::profile, status::update, status::docked_banner, status::repairs, gamemenu::update, factions::update, factions::grudges).run_if(in_state(start::AppState::Game)))
        .add_systems(Update, (world::finish_surfaces, world::star_glow.after(player::physics), world::update_atmospheres.after(camera::place), hud::echo_messages, hud::autopilot_window, weapons::dev_crate, weapons::dev_kill).run_if(in_state(start::AppState::Game)))
        // every text: no "-0" (before it is measured; what is written
        // later in the frame is tidied before the next layout)
        .add_systems(PostUpdate, tidy::texts.before(bevy::ui::UiSystems::Content))
        .add_systems(
            PostUpdate,
            (hud::click_select, hud::labels, (hud::velocity_markers, hud::target_marker, hud::lock_marker, railgun::lead).chain())
                .run_if(in_state(start::AppState::Game))
                .after(TransformSystems::Propagate),
        )
        .run();
}
