//! A developer tool for testing without a keyboard: DRIFTLINE_SCRIPT holds
//! comma separated `frame:action` steps, e.g.
//!
//!   DRIFTLINE_SCRIPT="60:tap L,120:hold W,400:rel W,401:shot out.png,402:quit"
//!
//! Actions: `tap KEY`, `hold KEY`, `rel KEY` (KEY: a letter, a digit,
//! Tab, Shift, Up/Down/Left/Right, F1), `click X Y` (left click at a window
//! position), `press X Y` (the left button down there, held), `lhold` /
//! `lrel` (left button down / up), `drag DX DY` (mouse motion
//! this frame), `scroll LINES`, `warp METRES` (put the ship that far from its target,
//! on the line it is on, at rest relative to it), `tasteroid` (target the
//! nearest asteroid that can be mined), `park` (a circular orbit round the
//! target, 1.6 radii out), `drone` (fit a drone), `fitall` (fit every optional
//! module), `marks E T` (engines and thrusters of marks E and T), `system N`
//! (jump to system N, however far), `missiles` (two of each type aboard), `bays 41 62 3` (missile bays of those models: 4x = four tubes, 6x = six, x = eight), `armbays` (arm them all), `scanner N` / `jammer N` (fit one of mark N), `smuggle N` (N t of narcotics aboard), `customs` (the station's customs scan you), `tdefender` (target the station's nearest defender), `gallery` (the spy telescope designs, side by side; `gallery relays`: relays, from below), `weaken` (the targeted ship's hull to 10%), `nearship D` (D m from the
//! targeted ship, at rest relative to it, facing it), `holdoff D` (the targeted
//! ship out of its port, D m off the station), `pds N` (N point defence
//! turrets), `armpds` (arm them), `armnpc` (a missile bay and a turret for the
//! targeted ship), `drones N` (N drones), `activate` (all drones active), `crate D`
//! (a cargo container D m ahead), `tcrate` (target the nearest container), `missions` (the board taken on, one abandoned, one failed), `tobject N` (target the system's Nth object in space; `nearship D` goes to it too), `objdmg H` (its hull to H), `service repair|hack F|download` (a drone sent to it), `rail N` (a railgun Mk N,
//! switched on), `pdsmk 123` (turrets of those marks), `cargo N` (N t in the hold), `npcjet` (the targeted ship jettisons its cargo), `npcfill` (its hold filled), `tfreighter` (target the nearest freighter with racks), `winsize W H` (the window's size), `behindplanet` (behind the station's planet, targeting the star), `listobjects` (the system's objects, to stderr), `npcturrets 22` (the targeted ship's turrets, no missiles), `ship N` (fly ship class N), `shot PATH` (screenshot) and `quit`.
//! Without the variable nothing happens.

use bevy::input::InputSystems;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};

#[derive(Resource, Default)]
struct Script {
    steps: Vec<(u64, String)>,
    frame: u64,
    release_next: Vec<KeyCode>,
    /// keys pressed for real, to let go the next frame
    release_real: Vec<KeyCode>,
    release_mouse: bool,
}

pub struct DevScriptPlugin;

/// the script's steps (keys it presses go before what reads them)
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScriptSet;

impl Plugin for DevScriptPlugin {
    fn build(&self, app: &mut App) {
        let Ok(s) = std::env::var("DRIFTLINE_SCRIPT") else {
            return;
        };
        let steps = s
            .split(',')
            .filter_map(|step| {
                let (f, a) = step.split_once(':')?;
                Some((f.trim().parse().ok()?, a.trim().to_string()))
            })
            .collect();
        app.insert_resource(Script {
            steps,
            ..default()
        })
        .add_systems(PreUpdate, (run.run_if(resource_exists::<crate::player::Ship>), run_start.run_if(not(resource_exists::<crate::player::Ship>))).after(InputSystems).in_set(ScriptSet));
    }
}

fn key(name: &str) -> Option<KeyCode> {
    Some(match name {
        "Tab" => KeyCode::Tab,
        "Slash" => KeyCode::Slash,
        "Escape" => KeyCode::Escape,
        "Enter" => KeyCode::Enter,
        "Shift" => KeyCode::ShiftLeft,
        "Ctrl" => KeyCode::ControlLeft,
        "Up" => KeyCode::ArrowUp,
        "Down" => KeyCode::ArrowDown,
        "Left" => KeyCode::ArrowLeft,
        "Right" => KeyCode::ArrowRight,
        "F1" => KeyCode::F1,
        "F2" => KeyCode::F2,
        "F3" => KeyCode::F3,
        "F4" => KeyCode::F4,
        "Esc" => KeyCode::Escape,
        "Space" => KeyCode::Space,
        "BracketRight" | "]" => KeyCode::BracketRight,
        "BracketLeft" | "[" => KeyCode::BracketLeft,
        "Minus" | "-" => KeyCode::Minus,
        "Backspace" => KeyCode::Backspace,
        _ => {
            let c = name.chars().next()?;
            if name.len() != 1 {
                return None;
            }
            match c.to_ascii_uppercase() {
                'A' => KeyCode::KeyA, 'B' => KeyCode::KeyB, 'C' => KeyCode::KeyC,
                'D' => KeyCode::KeyD, 'E' => KeyCode::KeyE, 'F' => KeyCode::KeyF,
                'G' => KeyCode::KeyG, 'H' => KeyCode::KeyH, 'I' => KeyCode::KeyI,
                'J' => KeyCode::KeyJ, 'K' => KeyCode::KeyK, 'L' => KeyCode::KeyL,
                'M' => KeyCode::KeyM, 'N' => KeyCode::KeyN, 'O' => KeyCode::KeyO,
                'P' => KeyCode::KeyP, 'Q' => KeyCode::KeyQ, 'R' => KeyCode::KeyR,
                'S' => KeyCode::KeyS, 'T' => KeyCode::KeyT, 'U' => KeyCode::KeyU,
                'V' => KeyCode::KeyV, 'W' => KeyCode::KeyW, 'X' => KeyCode::KeyX,
                'Y' => KeyCode::KeyY, 'Z' => KeyCode::KeyZ,
                '1' => KeyCode::Digit1, '2' => KeyCode::Digit2, '3' => KeyCode::Digit3,
                '4' => KeyCode::Digit4, '5' => KeyCode::Digit5, '6' => KeyCode::Digit6, '7' => KeyCode::Digit7, '8' => KeyCode::Digit8, '9' => KeyCode::Digit9, '0' => KeyCode::Digit0,
                _ => return None,
            }
        }
    })
}

/// On the start screen (no game yet): keys, screenshots and quitting.
fn run_start(
    mut script: ResMut<Script>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut windows: Query<(Entity, &mut Window)>,
    mut window_events: MessageWriter<bevy::window::WindowEvent>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    script.frame += 1;
    let frame = script.frame;
    for k in std::mem::take(&mut script.release_next) {
        keys.release(k);
    }
    if std::mem::take(&mut script.release_mouse) {
        for (e, _) in windows.iter() {
            window_events.write(bevy::window::WindowEvent::MouseButtonInput(bevy::input::mouse::MouseButtonInput { button: MouseButton::Left, state: bevy::input::ButtonState::Released, window: e }));
        }
    }
    let due: Vec<String> = script.steps.iter().filter(|(f, _)| *f == frame).map(|(_, a)| a.clone()).collect();
    for a in due {
        let (verb, arg) = a.split_once(' ').unwrap_or((a.as_str(), ""));
        match verb {
            "tap" => {
                if let Some(k) = key(arg) {
                    keys.press(k);
                    script.release_next.push(k);
                }
            }
            "shot" => {
                commands.spawn(Screenshot::primary_window()).observe(save_to_disk(arg.to_string()));
            }
            "quit" => {
                exit.write(AppExit::Success);
            }
            // a left click at window position "X Y", as window events
            "click" => {
                let mut it = arg.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
                if let (Some(x), Some(y)) = (it.next(), it.next()) {
                    for (e, mut w) in windows.iter_mut() {
                        w.set_cursor_position(Some(Vec2::new(x, y)));
                        window_events.write(bevy::window::WindowEvent::CursorMoved(bevy::window::CursorMoved { window: e, position: Vec2::new(x, y), delta: None }));
                        window_events.write(bevy::window::WindowEvent::MouseButtonInput(bevy::input::mouse::MouseButtonInput { button: MouseButton::Left, state: bevy::input::ButtonState::Pressed, window: e }));
                    }
                    script.release_mouse = true;
                }
            }
            _ => warn!("devscript: {a} needs a game (pick on the start screen first)"),
        }
    }
}

fn run(
    mut script: ResMut<Script>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut windows: Query<(Entity, &mut Window)>,
    mut window_events: MessageWriter<bevy::window::WindowEvent>,
    mut motion: ResMut<AccumulatedMouseMotion>,
    mut scroll: ResMut<AccumulatedMouseScroll>,
    mut ship: ResMut<crate::player::Ship>,
    mut model: ResMut<crate::world::SystemModel>,
    clock: Res<crate::player::SimClock>,
    mut fleet: Option<ResMut<crate::npc::Fleet>>,
    mut seq: Option<ResMut<crate::jump_fx::JumpSeq>>,
    mut guns: ResMut<crate::pds::Guns>,
    mut extra: (ResMut<crate::drone::Drones>, ResMut<crate::weapons::DevCrate>, ResMut<crate::railgun::Rail>, ResMut<crate::station_ui::StationScreen>, MessageWriter<bevy::input::keyboard::KeyboardInput>, ResMut<crate::weapons::DevKill>, Query<&mut Node, With<crate::hud::HudRoot>>, ResMut<crate::missions::Missions>, Res<crate::galaxy::Galaxy>, Res<crate::drone::Deposits>, ResMut<crate::objects::Objects>, ResMut<crate::weapons::Missiles>),
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    script.frame += 1;
    let frame = script.frame;
    for k in std::mem::take(&mut script.release_next) {
        keys.release(k);
    }
    if let Some((e, _)) = windows.iter().next() {
        for k in std::mem::take(&mut script.release_real) {
            extra.4.write(bevy::input::keyboard::KeyboardInput { key_code: k, logical_key: bevy::input::keyboard::Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified), state: bevy::input::ButtonState::Released, text: None, repeat: false, window: e });
        }
    }
    if std::mem::take(&mut script.release_mouse) {
        mouse.release(MouseButton::Left);
        // and as a window event, for UI picking
        for (e, _) in windows.iter() {
            window_events.write(bevy::window::WindowEvent::MouseButtonInput(bevy::input::mouse::MouseButtonInput {
                button: MouseButton::Left,
                state: bevy::input::ButtonState::Released,
                window: e,
            }));
        }
    }
    let due: Vec<String> = script
        .steps
        .iter()
        .filter(|(f, _)| *f == frame)
        .map(|(_, a)| a.clone())
        .collect();
    for a in due {
        let (verb, arg) = a.split_once(' ').unwrap_or((a.as_str(), ""));
        match verb {
            "tap" => {
                if let Some(k) = key(arg) {
                    keys.press(k);
                    script.release_next.push(k);
                }
            }
            "hold" => {
                if let Some(k) = key(arg) {
                    keys.press(k);
                }
            }
            "rel" => {
                if let Some(k) = key(arg) {
                    keys.release(k);
                }
            }
            "shot" => {
                commands
                    .spawn(Screenshot::primary_window())
                    .observe(save_to_disk(arg.to_string()));
            }
            // the window W by H (logical pixels)
            "winsize" => {
                let v: Vec<f32> = arg.split_whitespace().filter_map(|n| n.parse().ok()).collect();
                if let ([w, h], Some((_, mut win))) = (v.as_slice(), windows.iter_mut().next()) {
                    win.resolution.set(*w, *h);
                }
            }
            "click" | "press" => {
                // left click at window position "X Y" (logical pixels); a
                // press holds the button down until `lrel`
                let mut it = arg.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
                if let (Some(x), Some(y)) = (it.next(), it.next()) {
                    for (e, mut w) in windows.iter_mut() {
                        w.set_cursor_position(Some(Vec2::new(x, y)));
                        // as window events too, which UI picking listens to
                        window_events.write(bevy::window::WindowEvent::CursorMoved(bevy::window::CursorMoved {
                            window: e,
                            position: Vec2::new(x, y),
                            delta: None,
                        }));
                        window_events.write(bevy::window::WindowEvent::MouseButtonInput(bevy::input::mouse::MouseButtonInput {
                            button: MouseButton::Left,
                            state: bevy::input::ButtonState::Pressed,
                            window: e,
                        }));
                    }
                    mouse.press(MouseButton::Left);
                    script.release_mouse = verb == "click";
                }
            }
            "lhold" => mouse.press(MouseButton::Left),
            "lrel" => script.release_mouse = true,
            "drag" => {
                let v: Vec<f32> = arg.split_whitespace().filter_map(|v| v.parse().ok()).collect();
                if v.len() == 2 {
                    motion.delta = Vec2::new(v[0], v[1]);
                }
            }
            // the cursor moved to X Y (no click)
            "hover" => {
                let mut it = arg.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
                if let (Some(x), Some(y)) = (it.next(), it.next()) {
                    for (e, mut w) in windows.iter_mut() {
                        w.set_cursor_position(Some(Vec2::new(x, y)));
                        window_events.write(bevy::window::WindowEvent::CursorMoved(bevy::window::CursorMoved { window: e, position: Vec2::new(x, y), delta: None }));
                    }
                }
            }
            "scroll" => {
                if let Ok(n) = arg.trim().parse::<f32>() {
                    scroll.unit = MouseScrollUnit::Line;
                    scroll.delta = Vec2::new(0.0, n);
                }
            }
            // D m off the targeted body's night side (away from the star),
            // at rest with it, facing it: `shadow D`
            "shadow" => {
                if let (Ok(d), Some(t)) = (arg.trim().parse::<f64>(), ship.target) {
                    let (tp, tv) = model.state(t, clock.t);
                    let (sp, _) = model.state(0, clock.t);
                    let away = (tp - sp).try_normalize().unwrap_or(bevy::math::DVec3::X);
                    ship.docked = false;
                    ship.port = None;
                    ship.pos = tp + away * (model.bodies[t].radius + d);
                    ship.vel = tv;
                    ship.rot = bevy::math::DQuat::from_rotation_arc(bevy::math::DVec3::NEG_Z, -away);
                }
            }
            "warp" => {
                if let (Ok(d), Some(t)) = (arg.trim().parse::<f64>(), ship.target) {
                    let (tp, tv) = model.state(t, clock.t);
                    let from = (ship.pos - tp).try_normalize().unwrap_or(bevy::math::DVec3::Y);
                    ship.docked = false;
                    ship.port = None;
                    ship.pos = tp + from * d;
                    ship.vel = tv;
                }
            }
            // mining: target the nearest asteroid that can be mined
            "tasteroid" => {
                let near = (0..model.bodies.len())
                    .filter(|&i| model.bodies[i].ore.is_some())
                    .min_by(|&a, &b| {
                        let d = |i: usize| (model.state(i, clock.t).0 - ship.pos).length();
                        d(a).partial_cmp(&d(b)).unwrap()
                    });
                if let Some(i) = near {
                    ship.target = Some(i);
                    ship.target_ship = None;
                    info!("devscript: target {} (radius {:.0} m)", model.bodies[i].name, model.bodies[i].radius);
                }
            }
            // park in a circular orbit round the target, 1.6 radii out, sunward
            "park" => {
                if let Some(t) = ship.target {
                    let b = &model.bodies[t];
                    let (tp, tv) = model.state(t, clock.t);
                    let d = b.radius * 1.6;
                    // on the sunlit side (the star is at the origin), a little off
                    // the line to it
                    let sun = (-tp).normalize_or(bevy::math::DVec3::X);
                    let out = (sun + sun.any_orthonormal_vector() * 0.4 + bevy::math::DVec3::Y * 0.2).normalize();
                    let side = out.cross(bevy::math::DVec3::Y).normalize();
                    ship.docked = false;
                    ship.port = None;
                    ship.pos = tp + out * d;
                    ship.vel = tv + side * (b.mu / d).sqrt();
                    ship.rot = bevy::math::DQuat::from_rotation_arc(bevy::math::DVec3::NEG_Z, -out);
                }
            }
            // fit a drone
            // a drone (of mark N, 1 by default) in slot 2
            // a scanner (or a jammer) of mark N: `scanner 3`, `jammer 2`
            "scanner" | "jammer" => {
                let k = if verb == "scanner" { crate::modules::Kind::Scanner } else { crate::modules::Kind::Jammer };
                ship.fit.set(k, arg.trim().parse().unwrap_or(1));
            }
            "drone" => {
                ship.fit.put(1, crate::modules::Kind::Drone, arg.trim().parse().unwrap_or(1));
            }
            // every optional module
            "fitall" => {
                for k in [crate::modules::Kind::Targeting, crate::modules::Kind::Autopilot, crate::modules::Kind::JumpDrive, crate::modules::Kind::Drone, crate::modules::Kind::MissileBay] {
                    ship.fit.set(k, 1);
                }
                // missile bays in the external slots the drone leaves
                let free = crate::ships::CLASSES[ship.class].external_slots().saturating_sub(1).max(1);
                ship.fit.set(crate::modules::Kind::MissileBay, free as u8);
            }
            // engines and thrusters of marks E and T
            "marks" => {
                let v: Vec<u8> = arg.split_whitespace().filter_map(|v| v.parse().ok()).collect();
                if let [e, t] = v[..] {
                    ship.fit.set(crate::modules::Kind::Engines, e.clamp(1, 3));
                    ship.fit.set(crate::modules::Kind::Thrusters, t.clamp(1, 3));
                }
            }
            // put the ship D m from the targeted ship, at rest relative to it
            // (off its side), facing it
            "nearship" => {
                if let (Ok(d), Some(id), Some(f)) = (arg.trim().parse::<f64>(), ship.target_ship, fleet.as_ref()) {
                    // (an object in space as well as a ship)
                    let obj = ship.objects.iter().find(|o| o.id == id).map(|o| (o.pos, o.vel, o.rot));
                    if let Some((p, v, q)) = obj.or_else(|| f.state(id)) {
                        let side = q * bevy::math::DVec3::new(0.6, 0.5, 0.3).normalize();
                        ship.docked = false;
                        ship.port = None;
                        ship.pos = p + side * d;
                        ship.vel = v;
                        ship.rot = bevy::math::DQuat::from_rotation_arc(bevy::math::DVec3::NEG_Z, -side);
                    }
                }
            }
            // the targeted object's hull down to H (0..1)
            "objdmg" => {
                if let (Ok(h), Some(id)) = (arg.trim().parse::<f32>(), ship.target_ship) {
                    extra.10.get_mut(id).hull = h;
                }
            }
            // a drone sent to the targeted object: `service repair` (or
            // hack, for faction F: `service hack 2`; download)
            "service" => {
                let mut w = arg.split_whitespace();
                let sv = match (w.next(), w.next().and_then(|f| f.parse::<u8>().ok())) {
                    (Some("hack"), f) => crate::drone::Service::Hack(f.unwrap_or(0)),
                    (Some("download"), _) => crate::drone::Service::Download,
                    _ => crate::drone::Service::Repair,
                };
                if let Some(id) = ship.target_ship {
                    let s = crate::drone::send_to_object(&mut extra.0, &ship, id, sv);
                    eprintln!("{s}");
                }
            }
            // a mission on the targeted object, from the station docked at
            // (or last docked at): `objmission repair|hack|download|destroy`
            "objmission" => {
                if let Some(o) = ship.target_ship.and_then(|id| ship.objects.iter().find(|o| o.id == id)) {
                    use crate::missions::{Mission, ObjRef, Task};
                    let r = ObjRef { id: o.id, sys: model.index, parent: o.parent, near: model.bodies[o.parent].name.clone(), kind: o.kind, owner: o.owner };
                    // (and a defence force of G: `objmission hack 3`)
                    let mut w = arg.split_whitespace();
                    let (what, g) = (w.next().unwrap_or(""), w.next().and_then(|g| g.parse::<u8>().ok()).unwrap_or(0));
                    let task = match what {
                        "hack" => Task::Hack { o: r, guards: g, primed: false },
                        "download" => Task::Download { o: r, guards: g, got: false, home: ship.station, primed: false },
                        "destroy" => Task::Destroy { o: r, guards: g, primed: false },
                        _ => Task::Repair { o: r, primed: false },
                    };
                    let faction = (o.owner + 1) % 6;
                    let m = Mission { id: 77, task, faction, from: model.index, station: model.station_info(ship.station).name.clone(), reward: 5000, standing: 3.0, level: 1, secs: 86_400.0, deadline: clock.t + 86_400.0, name: o.name.clone() };
                    extra.7.active.push(m);
                }
            }
            // target the system's Nth object in space (from 0)
            // target the first drone
            "tdrone" => ship.target_ship = Some(crate::player::drone_id(0)),
            // (to stderr) the objects in this system, by index
            "listobjects" => {
                for (k, o) in ship.objects.iter().enumerate() {
                    eprintln!("object {k}: {} {:?} {:.0} km", o.name, o.kind, (o.pos - ship.pos).length() / 1000.0);
                }
            }
            "tobject" => {
                let k = arg.trim().parse::<usize>().unwrap_or(0);
                if let Some(o) = ship.objects.get(k) {
                    ship.target_ship = Some(o.id);
                }
            }
            // the targeted ship out of its port, D m off the station
            "holdoff" => {
                if let (Ok(d), Some(id), Some(f)) = (arg.trim().parse::<f64>(), ship.target_ship, fleet.as_mut()) {
                    f.dev_hold_off(id, &mut model, clock.t, d);
                }
            }
            // N point defence turrets (in place of missile bays, if the
            // slots run out)
            "pds" => {
                if let Ok(n) = arg.trim().parse::<u8>() {
                    let slots = crate::ships::CLASSES[ship.class].external_slots() as u8;
                    let other = ship.fit.has(crate::modules::Kind::Drone) as u8;
                    let n = n.min(slots - other);
                    let bays = ship.fit.mk(crate::modules::Kind::MissileBay).min(slots - other - n);
                    ship.fit.set(crate::modules::Kind::Pds, n);
                    ship.fit.set(crate::modules::Kind::MissileBay, bays);
                }
            }
            // N drones (in place of other things, if the slots run
            // out), and all of them active
            "drones" => {
                if let Ok(n) = arg.trim().parse::<u8>() {
                    let slots = crate::ships::CLASSES[ship.class].external_slots() as u8;
                    let n = n.min(slots);
                    ship.fit.set(crate::modules::Kind::Drone, n);
                    let left = slots - n;
                    let pds = ship.fit.mk(crate::modules::Kind::Pds).min(left);
                    ship.fit.set(crate::modules::Kind::Pds, pds);
                    let bays = ship.fit.mk(crate::modules::Kind::MissileBay).min(left - pds);
                    ship.fit.set(crate::modules::Kind::MissileBay, bays);
                }
            }
            // orders: with a container targeted, the first drone collects
            // it; else all mine
            "activate" => {
                let container = ship.target_ship.filter(|&id| crate::weapons::is_crate(id));
                for (k, u) in extra.0.units.iter_mut().enumerate() {
                    u.order = match container {
                        Some(id) if k == 0 => crate::drone::Order::Collect(id),
                        Some(_) => crate::drone::Order::Idle,
                        None => crate::drone::Order::Mine,
                    };
                }
            }
            // the drones on auto
            "autodrones" => extra.0.auto = true,
            // target the nearest container
            "tcrate" => {
                let near = ship.crates.iter().min_by(|a, b| (a.pos - ship.pos).length().partial_cmp(&(b.pos - ship.pos).length()).unwrap()).map(|c| c.id);
                if let Some(id) = near {
                    ship.target_ship = Some(id);
                }
            }
            // turrets of the marks given, e.g. `pdsmk 123` (in place of the
            // turrets fitted, bays giving way if the slots run out)
            "pdsmk" => {
                use crate::modules::Kind;
                let marks: Vec<u8> = arg.trim().chars().filter_map(|c| c.to_digit(10)).map(|d| d.clamp(1, 3) as u8).collect();
                ship.fit.set(Kind::Pds, 0);
                let slots = crate::ships::CLASSES[ship.class].external_slots() as u8;
                let other = ship.fit.has(Kind::Drone) as u8 + ship.fit.has(Kind::Railgun) as u8;
                let n = (marks.len() as u8).min(slots.saturating_sub(other));
                let bays = ship.fit.mk(Kind::MissileBay).min(slots.saturating_sub(other + n));
                ship.fit.set(Kind::MissileBay, bays);
                for &m in marks.iter().take(n as usize) {
                    ship.fit.add_turret(m);
                }
            }
            // undocked, D m off a free port of the station, nose to it,
            // closing at V m/s: `nearport D V`
            "nearport" => {
                let v: Vec<f64> = arg.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                if let (Some(&d), Some(&sp)) = (v.first(), v.get(1)) {
                    let st = ship.station;
                    let t = clock.t;
                    let dock = model.dock(st);
                    let i = (0..dock.ports.len()).rev().find(|&i| dock.occupied.get(i).is_none_or(|o| o.is_none())).unwrap_or(0);
                    let (face, dir) = model.port_frame(st, i, t);
                    let (_, sv, _) = model.station_frame(st, t);
                    let nose = crate::ships::CLASSES[ship.class].nose;
                    ship.docked = false;
                    ship.port = None;
                    ship.pos = face + dir * (d + nose);
                    ship.vel = sv - dir * sp;
                    ship.rot = bevy::math::DQuat::from_rotation_arc(bevy::math::DVec3::NEG_Z, -dir);
                    ship.spin = bevy::math::DVec3::ZERO;
                }
            }
            // the star targeted
            "tstar" => {
                ship.target = Some(0);
                ship.target_ship = None;
            }
            // the standing with every faction at S: `standing -50`
            "standing" => {
                if let Ok(v) = arg.trim().parse::<f32>() {
                    ship.standing = [v; crate::factions::N_FACTIONS];
                }
            }
            // the hull at F (0 to 1)
            "hull" => {
                if let Ok(h) = arg.trim().parse::<f32>() {
                    ship.hull = h;
                }
            }
            // every system down to F (0 to 1): `sysdmg 0.4`
            "sysdmg" => {
                if let Ok(h) = arg.trim().parse::<f64>() {
                    for sys in ship.fitted().systems() {
                        let now = ship.health.get(sys) as f64;
                        ship.health.damage(sys, (now - h).max(0.0) * crate::systems::SYS_POINTS);
                    }
                }
            }
            // the board's offers taken on (the hold aside), then the
            // last abandoned and the one before failed (the missions screen)
            "missions" => {
                let (missions, galaxy, deposits, objects) = (&mut extra.7, &extra.8, &extra.9, &extra.10);
                if let Some(f) = fleet.as_deref() {
                    let offers = missions.board(galaxy, &model, f, &ship, deposits, objects, clock.t).map_or_else(Vec::new, |b| b.offers.clone());
                    // (copies of the first, if the board is short; put on
                    // whatever the hold)
                    for (k, m) in offers.iter().cycle().take(4.max(offers.len())).enumerate() {
                        let mut m = m.clone();
                        m.id += 1000 * k as u64;
                        m.deadline = clock.t + m.secs;
                        missions.active.push(m);
                    }
                    let n = missions.active.len();
                    if n >= 2 {
                        missions.abandon(n - 1, &mut ship, galaxy, clock.t);
                        missions.active[n - 2].deadline = clock.t - 1.0;
                    }
                }
            }
            // the ship destroyed (the death screen)
            "die" => crate::player::lost(&mut ship, "a test"),
            // the tank at N t, and M t of fuel in the hold: `fuel N M`
            "fuel" => {
                let v: Vec<f32> = arg.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                if let Some(&n) = v.first() {
                    ship.fuel = n;
                }
                if let Some(&m) = v.get(1) {
                    ship.cargo[crate::market::FUEL] = m as u32;
                }
            }
            // target the system's Nth station
            // behind the station's planet, seen from the star, facing the
            // star and targeting it (the planet in the way)
            "behindplanet" => {
                let planet = model.hub.and_then(|h| model.bodies[h].orbit).map_or(1, |o| o.parent);
                let (pp, pv) = model.state(planet, clock.t);
                let (sp, _) = model.state(0, clock.t);
                let out = (pp - sp).normalize();
                ship.docked = false;
                ship.port = None;
                ship.pos = pp + out * model.bodies[planet].radius * 4.0;
                ship.vel = pv;
                ship.rot = bevy::math::DQuat::from_rotation_arc(bevy::math::DVec3::NEG_Z, -out);
                ship.target = Some(0);
                ship.target_ship = None;
            }
            "tstation" => {
                if let Some(&b) = arg.trim().parse::<usize>().ok().and_then(|k| model.stations.get(k)) {
                    ship.target = Some(b);
                    ship.target_ship = None;
                }
            }
            // target the nearest warship flying here
            // N t of narcotics aboard (outlawed near everywhere)
            // the hold filled: N t, shared among the first goods (3 at most)
            "cargo" => {
                let n: u32 = arg.trim().parse().unwrap_or(10);
                ship.cargo = [0; crate::market::N_GOODS];
                for (i, k) in [0usize, 2, 4].iter().enumerate() {
                    ship.cargo[*k] = n / 3 + u32::from((i as u32) < n % 3);
                }
            }
            // the targeted ship lets all its cargo go
            "npcjet" => {
                if let (Some(id), Some(f)) = (ship.target_ship, fleet.as_mut()) {
                    f.jettisons.push((id, crate::jettison::Why::Threat));
                }
            }
            // the targeted ship's hold filled
            "npcfill" => {
                if let (Some(id), Some(f)) = (ship.target_ship, fleet.as_mut()) {
                    if let Some(n) = f.npc_mut(id) {
                        let cap = crate::ships::CLASSES[n.class].capacity;
                        n.cargo = [0; crate::market::N_GOODS];
                        n.cargo[1] = cap;
                    }
                }
            }
            "smuggle" => {
                ship.cargo[crate::market::CONTRABAND] = arg.trim().parse().unwrap_or(5);
            }
            // the station's customs scan the ship now
            "customs" => {
                ship.customs_rolled = true;
                ship.customs_due = Some(clock.t + 1.0);
            }
            // target the nearest of the station's defence force
            "tdefender" => {
                if let Some(f) = fleet.as_ref() {
                    let near = f.live_states().filter(|s| f.npc(s.0).is_some_and(|n| n.post)).min_by(|a, b| (a.1 - ship.pos).length().partial_cmp(&(b.1 - ship.pos).length()).unwrap()).map(|s| s.0);
                    ship.target_ship = near;
                }
            }
            "twarship" => {
                if let Some(f) = fleet.as_ref() {
                    let near = f.live_states().filter(|s| f.npc(s.0).is_some_and(|n| n.is_warship())).min_by(|a, b| (a.1 - ship.pos).length().partial_cmp(&(b.1 - ship.pos).length()).unwrap()).map(|s| s.0);
                    ship.target_ship = near;
                }
            }
            // undocked, D m off the station's truss centre, facing it
            // docked at the system's Kth station, there and then
            "dockst" => {
                let k: usize = arg.trim().parse().unwrap_or(0);
                if let Some(h) = (0..model.bodies.len()).filter(|&i| model.bodies[i].kind == crate::world::BodyKind::Station).nth(k) {
                    ship.station = h;
                    ship.docked = true;
                    ship.port = Some(0);
                    ship.target = Some(h);
                    ship.vel = model.station_frame(h, clock.t).1;
                }
            }
            // docked at the system's world station, there and then
            "dockhub" => {
                if let Some(h) = model.hub {
                    ship.station = h;
                    ship.docked = true;
                    ship.port = Some(0);
                    ship.target = Some(h);
                    ship.vel = model.station_frame(h, clock.t).1;
                }
            }
            "nearstation" => {
                if let Ok(d) = arg.trim().parse::<f64>() {
                    let (sp, sv, sq) = model.station_frame(ship.station, clock.t);
                    let at = sp + sq * bevy::math::DVec3::new(0.0, -9.0, d);
                    ship.docked = false;
                    ship.port = None;
                    ship.pos = at;
                    ship.vel = sv;
                    ship.rot = bevy::math::DQuat::from_rotation_arc(bevy::math::DVec3::NEG_Z, (sp + sq * bevy::math::DVec3::new(0.0, -9.0, 0.0) - at).normalize());
                    ship.spin = bevy::math::DVec3::ZERO;
                }
            }
            // the station screen on the shipyard's upgrades, item N
            "yard" => {
                if let Ok(k) = arg.trim().parse::<usize>() {
                    extra.3.dev_upgrades(k);
                }
            }
            // a key pressed for real (through the input, as a keyboard
            // sends it: what reads keys before the game hears it), and
            // let go the next frame
            "key" => {
                if let (Some(k), Some((e, _))) = (key(arg), windows.iter().next()) {
                    for state in [bevy::input::ButtonState::Pressed] {
                        extra.4.write(bevy::input::keyboard::KeyboardInput { key_code: k, logical_key: bevy::input::keyboard::Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified), state, text: None, repeat: false, window: e });
                    }
                    script.release_real.push(k);
                }
            }
            // the station screen on page N (0 station, 1 market, 2 ships,
            // 3 upgrades)
            "page" => {
                if let Ok(k) = arg.trim().parse::<usize>() {
                    extra.3.dev_page(k);
                }
            }
            // the HUD hidden (for a clear view)
            "nohud" => {
                for mut n in extra.6.iter_mut() {
                    n.display = Display::None;
                }
            }
            // a raider after another ship brought down, as if by the player
            "killraider" => extra.5.0 = Some(u32::MAX),
            // the shipyard's ships, class N picked
            "pick" => {
                if let Ok(k) = arg.trim().parse::<usize>() {
                    extra.3.dev_ship(k);
                }
            }
            // every station sells everything
            "yardall" => crate::station_ui::DEV_ALL.store(true, std::sync::atomic::Ordering::Relaxed),
            // a faction's standing set: "F S"
            "standwith" => {
                let mut it = arg.split_whitespace().filter_map(|w| w.parse::<f32>().ok());
                if let (Some(f), Some(s)) = (it.next(), it.next()) {
                    if let Some(x) = ship.standing.get_mut(f as usize) {
                        *x = s;
                    }
                }
            }
            // three raiders lying in wait by the star here, and the ship
            // where jumps end (among them)
            "raiders" => {
                if let Some(f) = fleet.as_mut() {
                    // ("raiders station": off the station, the ship left where
                    // it is; "raiders away": by the star, the same)
                    f.dev_raiders(&mut model, clock.t, arg.trim() == "station");
                    if arg.trim() == "away" || arg.trim() == "station" {
                        continue;
                    }
                    let (p, v) = crate::player::arrival_point(&model, clock.t);
                    ship.docked = false;
                    ship.port = None;
                    ship.pos = p;
                    ship.vel = v;
                    ship.rot = bevy::math::DQuat::from_rotation_arc(bevy::math::DVec3::NEG_Z, (-p).normalize());
                    ship.spin = bevy::math::DVec3::ZERO;
                }
            }
            // the nearest freighter caught by the raiders here
            "ambush" => {
                if let Some(f) = fleet.as_mut() {
                    f.dev_ambush(&model, ship.pos, clock.t);
                }
            }
            // the nearest miner set to work at its rock, the ship D m off
            // it (on the far side from the rock), looking past it at the
            // rock
            "nearminer" => {
                if let (Some(f), Ok(d)) = (fleet.as_mut(), arg.trim().parse::<f64>()) {
                    if let Some((mp, rock)) = f.dev_mine(&mut model, ship.pos, clock.t) {
                        let (rp, rv) = model.state(rock, clock.t);
                        let out = (mp - rp).normalize();
                        let side = out.any_orthonormal_vector();
                        let at = mp + (out * 2.0 + side).normalize() * d;
                        ship.docked = false;
                        ship.port = None;
                        ship.pos = at;
                        // (moving as the miner does, turning with its rock)
                        ship.vel = rv + crate::world::rock_omega(&model, rock).cross(mp - rp);
                        // (looking between the miner and the rock's
                        // surface under it)
                        let look = mp + (rp - mp).normalize() * d * 0.3;
                        ship.rot = bevy::math::DQuat::from_rotation_arc(bevy::math::DVec3::NEG_Z, (look - at).normalize());
                        ship.spin = bevy::math::DVec3::ZERO;
                    }
                }
            }
            // the nearest miner targeted
            "tminer" => {
                if let Some(f) = fleet.as_ref() {
                    let near = f.live_states().filter(|s| f.npc(s.0).is_some_and(|n| n.miner)).min_by(|a, b| (a.1 - ship.pos).length().partial_cmp(&(b.1 - ship.pos).length()).unwrap()).map(|s| s.0);
                    ship.target_ship = near;
                }
            }
            // the nearest ship of the traffic targeted, whatever it is
            // the nearest freighter with container racks
            "tfreighter" => {
                if let Some(f) = fleet.as_ref() {
                    let near = f.live_states().filter(|s| f.npc(s.0).is_some_and(|n| crate::ships::CLASSES[n.class].spec().containers() > 0)).min_by(|a, b| (a.1 - ship.pos).length().total_cmp(&(b.1 - ship.pos).length())).map(|s| s.0);
                    ship.target_ship = near;
                }
            }
            "tship" => {
                if let Some(f) = fleet.as_ref() {
                    let near = f.live_states().min_by(|a, b| (a.1 - ship.pos).length().partial_cmp(&(b.1 - ship.pos).length()).unwrap()).map(|s| s.0);
                    ship.target_ship = near;
                }
            }
            // the ship `d` m (150 by default) off the navigation beacon, a
            // little above, on its sunlit side, facing it
            "tobeacon" => {
                let d = arg.trim().parse::<f64>().unwrap_or(150.0);
                let (bp, bv, bq) = crate::beacon::state(&model, clock.t);
                let from = ((-bp).normalize() + bq * bevy::math::DVec3::new(0.5, 0.3, 0.0)).normalize();
                ship.docked = false;
                ship.port = None;
                ship.pos = bp + from * d;
                ship.vel = bv;
                ship.rot = bevy::math::DQuat::from_rotation_arc(bevy::math::DVec3::NEG_Z, -from);
            }
            // the ship at this system's jump point, as out of a jump
            "tojump" => {
                let (p, v) = crate::player::arrival_spot(&model, clock.t, 1);
                ship.docked = false;
                ship.port = None;
                ship.pos = p;
                ship.vel = v;
            }
            // drone 1 sent to mine the targeted asteroid
            "dmine" => {
                let mut m = crate::player::Message::default();
                crate::drone::give_order(&mut extra.0, 0, 0, &model, &ship, &extra.9, clock.t, &mut m);
            }
            // the farthest ship in flight targeted
            "tfar" => {
                if let Some(f) = fleet.as_ref() {
                    ship.target_ship = f.live_states().filter(|s| !s.4).max_by(|a, b| (a.1 - ship.pos).length().total_cmp(&(b.1 - ship.pos).length())).map(|s| s.0);
                }
            }
            // the targeted ship fired on (the warships near take up the hunt)
            "provoke" => {
                if let (Some(id), Some(f)) = (ship.target_ship, fleet.as_mut()) {
                    crate::weapons::alert(f, id, clock.t);
                }
            }
            // an Autopilot Mk2
            "ap2" => ship.fit.set(crate::modules::Kind::Autopilot, 2),
            // a railgun of mark N (in place of a turret, if the slots run
            // out), switched on
            "rail" => {
                if let Ok(n) = arg.trim().parse::<u8>() {
                    use crate::modules::Kind;
                    ship.fit.set(Kind::Railgun, 0);
                    while ship.fit.externals() >= crate::ships::CLASSES[ship.class].external_slots() && ship.fit.mk(Kind::Pds) > 0 {
                        let k = ship.fit.mk(Kind::Pds) - 1;
                        ship.fit.set(Kind::Pds, k);
                    }
                    ship.fit.set(Kind::Railgun, n.min(3));
                    extra.2.on = [true; crate::railgun::GUNS];
                }
            }
            // every railgun fitted made mark M
            "railmk" => {
                if let Ok(m) = arg.trim().parse::<u8>() {
                    for slot in 0..crate::modules::SLOTS {
                        if let Some((crate::modules::Kind::Railgun, _)) = ship.fit.slots().0[slot] {
                            ship.fit.put(slot, crate::modules::Kind::Railgun, m);
                        }
                    }
                }
            }
            // every turret's magazine at N rounds
            "ammo" => {
                if let Ok(n) = arg.trim().parse::<u32>() {
                    ship.pds_ammo = [n; 6];
                }
            }
            // a cargo container D m ahead
            "crate" => {
                if let Ok(d) = arg.trim().parse::<f64>() {
                    extra.1.0 = Some(d);
                }
            }
            // arm the turrets
            "armpds" => guns.mode = crate::pds::PdsMode::Auto,
            // where the turrets aim on the locked ship: hull, weapons, engines
            "pdsmode" => {
                if let Some(m) = crate::pds::PdsMode::ALL.into_iter().find(|m| m.label().eq_ignore_ascii_case(arg.trim())) {
                    guns.mode = m;
                }
            }
            "pdsaim" => {
                if let Some(a) = crate::pds::PdsAim::ALL.into_iter().find(|a| a.label().eq_ignore_ascii_case(arg.trim())) {
                    guns.aim = a;
                }
            }
            // the targeted ship gets a missile bay (full) and a turret
            // the targeted ship's turrets, by mark (`npcturrets 22`: two
            // Mk2s), and no missiles of its own: a point defence to fire at
            "npcturrets" => {
                if let (Some(id), Some(f)) = (ship.target_ship, fleet.as_mut()) {
                    if let Some(n) = f.npc_mut(id) {
                        n.arms.turrets = arg.trim().chars().filter_map(|c| c.to_digit(10)).map(|d| d.clamp(1, 4) as u8).collect();
                        n.arms.missiles.clear();
                    }
                }
            }
            "armnpc" => {
                if let (Some(id), Some(f)) = (ship.target_ship, fleet.as_mut()) {
                    if let Some(n) = f.npc_mut(id) {
                        n.arms.bays = 1;
                        n.arms.turrets = vec![2];
                        n.arms.missiles = vec![0, 0, 1, 1, 1, 2];
                    }
                }
            }
            // the targeted ship's hull down to a tenth
            "weaken" => {
                if let (Some(id), Some(f)) = (ship.target_ship, fleet.as_mut()) {
                    let left = f.npc(id).map_or(0.0, |n| n.hull);
                    f.damage(id, left - 0.1);
                }
            }
            // a full missile bay: two of each type
            // the missile bays, by model (41: four tubes Mk1, 62: six Mk2,
            // 3: eight Mk3), in place of those fitted: `bays 41 62 3`
            "bays" => {
                use crate::modules::Kind;
                ship.fit.set(Kind::MissileBay, 0);
                for m in arg.split_whitespace().filter_map(|v| v.parse::<u8>().ok()) {
                    ship.fit.add_marked(Kind::MissileBay, m);
                }
                ship.bays = [[None; crate::weapons::SLOTS]; crate::weapons::MAX_BAYS];
            }
            // the spy telescope designs side by side, over the view
            "gallery" => {
                crate::objects::GALLERY_RELAYS.store(arg.trim() == "relays", std::sync::atomic::Ordering::Relaxed);
                crate::objects::GALLERY.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            // arm all the missile bays
            "armbays" => {
                let n = crate::weapons::bays(&ship);
                extra.11.armed = [true; crate::weapons::MAX_BAYS];
                extra.11.armed[n.min(crate::weapons::MAX_BAYS)..].fill(false);
            }
            "missiles" => {
                let fitted = crate::weapons::bays(&ship);
                let sizes: Vec<usize> = (0..fitted).map(|b| crate::weapons::tubes_of(&ship, b)).collect();
                for (b, bay) in ship.bays.iter_mut().enumerate().take(fitted) {
                    let size = sizes[b];
                    for (s, slot) in bay.iter_mut().enumerate().take(size) {
                        *slot = Some(((b * crate::weapons::SLOTS + s) / 2 % crate::weapons::N_MISSILES) as u8);
                    }
                }
            }
            // jump to system N, however far
            "system" => {
                if let (Ok(n), Some(seq)) = (arg.trim().parse::<usize>(), seq.as_mut()) {
                    ship.docked = false;
                    ship.port = None;
                    seq.stage = crate::jump_fx::Stage::Collapse(n);
                    seq.t = 0.0;
                }
            }
            // fly ship class N (ships.rs, smallest first)
            "ship" => {
                if let Ok(n) = arg.trim().parse::<usize>() {
                    ship.class = n.min(crate::ships::CLASSES.len() - 1);
                }
            }
            // NPC traffic: the docked ships leave now; the arriving ones are
            // brought to the station
            "npcgo" => {
                if let Some(f) = fleet.as_mut() {
                    f.dev_hurry(clock.t);
                }
            }
            "npcin" => {
                if let Some(f) = fleet.as_mut() {
                    f.dev_bring_in(&model, clock.t);
                }
            }
            "quit" => {
                exit.write(AppExit::Success);
            }
            _ => warn!("devscript: unknown action {a}"),
        }
    }
}

/// (Dev: with DRIFTLINE_FPS set, the frame time logged every 60 frames:
/// the average and the worst, ms.)
pub fn frame_times(time: Res<Time>, clock: Option<Res<crate::player::SimClock>>, mut acc: Local<(u32, f32, f32)>) {
    if std::env::var_os("DRIFTLINE_FPS").is_none() {
        return;
    }
    let ms = time.delta_secs() * 1000.0;
    acc.0 += 1;
    acc.1 += ms;
    acc.2 = acc.2.max(ms);
    if acc.0 == 60 {
        eprintln!("frame: {:.1} ms avg, {:.1} ms worst, time x{}", acc.1 / 60.0, acc.2, clock.map_or(0.0, |c| c.accel));
        *acc = (0, 0.0, 0.0);
    }
}
