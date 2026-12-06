//! The cockpit view (forward, or with B looking back past the engine) and
//! the outside view. C switches between them. Outside,
//! the camera orbits the ship: hold the left mouse button and drag to go
//! round it, scroll to zoom. The orbit is fixed to the stars, not to the
//! ship, so you see the ship turn. F is the target view: the same orbit,
//! round the targeted ship (or station) instead.

use crate::npc::Fleet;
use crate::player::{Ship, ShipCamera, SimClock};
use crate::world::{BodyKind, SystemModel};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;

const MIN_DIST: f32 = 7.0;
const MAX_DIST: f32 = 3_000.0;
/// the target view can back off further, for stations
const MAX_FOLLOW_DIST: f32 = 20_000.0;
/// radians per pixel of drag
const DRAG_TURN: f32 = 0.006;
/// pixels a left button press may move and still count as a click
pub const CLICK_SLOP: f32 = 4.0;

#[derive(Resource)]
pub struct View {
    pub external: bool,
    /// B: the cockpit view looks back
    pub rear: bool,
    yaw: f32,
    pitch: f32,
    dist: f32,
    /// how far the pointer has moved since the left button went down
    pub drag: f32,
    /// the left button went down on a HUD window: no camera drag, no
    /// target pick, until it comes up
    pub press_on_ui: bool,
    /// docking switches to the outside view (to see the ship on its port),
    /// and undocking back, if docking was what switched it
    was_docked: bool,
    auto: bool,
    /// F: the outside view orbits the target, at this distance; and whether
    /// the outside view was on before
    pub follow: bool,
    follow_dist: f32,
    pre_follow: bool,
}

impl Default for View {
    fn default() -> Self {
        View {
            external: false,
            rear: false,
            yaw: 0.0,
            pitch: -0.25,
            dist: 26.0,
            drag: 0.0,
            press_on_ui: false,
            was_docked: false,
            auto: false,
            follow: false,
            follow_dist: 40.0,
            pre_follow: false,
        }
    }
}

impl View {
    /// back off to fit a ship `length` metres long
    pub fn fit(&mut self, length: f32) {
        self.dist = (length * 1.5).max(26.0);
    }

    /// how far the camera is from what it orbits
    pub fn orbit_dist(&self) -> f32 {
        if self.follow { self.follow_dist } else { self.dist }
    }

    /// in the cockpit, looking back
    pub fn looking_back(&self) -> bool {
        self.rear && !self.external
    }
}

/// "REAR VIEW" in the flight window, while looking back.
#[derive(Component)]
pub struct RearLabel;

/// The crosshair's root node, hidden in the outside view.
#[derive(Component)]
pub struct CrosshairRoot;

/// A faint light from the camera in the outside view, so the ship's night
/// side is not pitch black. Its short range keeps it off everything else.
#[derive(Component)]
pub struct FillLight;

/// illuminance of the fill light on the ship, lux (sunlight is 12000)
const FILL_LUX: f32 = 250.0;

pub fn setup(mut commands: Commands) {
    commands.spawn((
        PointLight {
            intensity: 0.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::default(),
        Visibility::Hidden,
        FillLight,
    ));
}

/// What the target view orbits: where it is relative to the ship, its
/// attitude (ships), and its size (to fit it in). None if the target is
/// not a ship or a station.
pub fn follow_target(ship: &Ship, fleet: &Fleet, model: &SystemModel, t: f64) -> Option<(Vec3, Option<Quat>, f32)> {
    if let Some(id) = ship.target_ship {
        let (p, _, q) = fleet.state(id)?;
        let len = fleet.npc(id).map_or(30.0, |n| crate::ships::CLASSES[n.class].length);
        return Some(((p - ship.pos).as_vec3(), Some(q.as_quat()), len));
    }
    let i = ship.target?;
    if model.bodies[i].kind != BodyKind::Station {
        return None;
    }
    let (p, _) = model.state(i, t);
    Some(((p - ship.pos).as_vec3(), None, model.shape.radius * 2.0))
}

#[allow(clippy::too_many_arguments)]
pub fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    ship: Res<Ship>,
    mut view: ResMut<View>,
    map: Res<crate::map::MapState>,
    fleet: Res<Fleet>,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    mut msg: ResMut<crate::player::Message>,
    over_ui: Res<crate::hud::PointerOverUi>,
    screen: Res<crate::station_ui::StationScreen>,
) {
    // F: the target view on and off; it ends when the target goes
    let target = follow_target(&ship, &fleet, &model, clock.t);
    if keys.just_pressed(KeyCode::KeyF) && !map.open {
        if view.follow {
            view.follow = false;
            view.external = view.pre_follow;
        } else if let Some((_, rot, size)) = target {
            view.pre_follow = view.external;
            view.follow = true;
            view.external = true;
            view.auto = false;
            view.follow_dist = (size * 1.6).clamp(26.0, MAX_FOLLOW_DIST);
            if let Some(q) = rot {
                // behind it, off to one side and a little above, so its
                // profile shows
                let back = (q * Vec3::new(0.8, 0.35, 1.0)).normalize();
                view.yaw = back.x.atan2(back.z);
                view.pitch = -back.y.asin();
            }
        } else {
            msg.show("Target view: select a ship or the station first.");
        }
    }
    if view.follow && target.is_none() {
        view.follow = false;
        view.external = view.pre_follow;
    }
    let behind = |view: &mut View| {
        // behind the ship and a little above it
        let back = (ship.rot.as_quat() * Vec3::new(0.0, 0.3, 1.0)).normalize();
        view.yaw = back.x.atan2(back.z);
        view.pitch = -back.y.asin();
    };
    if keys.just_pressed(KeyCode::KeyC) {
        if view.follow {
            // back to the ship's own outside view
            view.follow = false;
            view.external = false;
        }
        view.external = !view.external;
        view.auto = false;
        if view.external {
            behind(&mut view);
        }
    }
    if ship.docked != view.was_docked {
        view.was_docked = ship.docked;
        if view.follow {
            // the target view stays
        } else if ship.docked && !view.external {
            view.external = true;
            view.auto = true;
            view.dist = view.dist.max(40.0);
            behind(&mut view);
        } else if !ship.docked && view.auto {
            view.external = false;
            view.auto = false;
        }
    }
    if keys.just_pressed(KeyCode::KeyB) {
        view.rear = !view.rear;
        view.follow = false;
        if view.external {
            view.external = false;
            view.auto = false;
            view.rear = true;
        }
    }
    if mouse.just_pressed(MouseButton::Left) {
        view.drag = 0.0;
        view.press_on_ui = over_ui.0;
    }
    // the station screen's 3D views take the mouse while it is open
    if !view.external || map.open || screen.open {
        return;
    }
    if mouse.pressed(MouseButton::Left) && !view.press_on_ui {
        let d = motion.delta;
        view.drag += d.length();
        view.yaw -= d.x * DRAG_TURN;
        view.pitch = (view.pitch - d.y * DRAG_TURN).clamp(-1.5, 1.5);
    }
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 24.0,
    };
    if lines != 0.0 && !over_ui.0 {
        let k = (-lines * 0.12).exp();
        if view.follow {
            view.follow_dist = (view.follow_dist * k).clamp(MIN_DIST, MAX_FOLLOW_DIST);
        } else {
            view.dist = (view.dist * k).clamp(MIN_DIST, MAX_DIST);
        }
    }
}

/// Place the camera: at the ship looking along its nose, or on the orbit.
#[allow(clippy::too_many_arguments)]
pub fn place(
    ship: Res<Ship>,
    view: Res<View>,
    fleet: Res<Fleet>,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    mut camera: Single<&mut Transform, (With<ShipCamera>, Without<FillLight>)>,
    mut fill: Single<(&mut Transform, &mut PointLight, &mut Visibility), (With<FillLight>, Without<CrosshairRoot>, Without<RearLabel>)>,
    mut crosshair: Single<&mut Visibility, (With<CrosshairRoot>, Without<RearLabel>)>,
    mut rear_label: Single<&mut Node, (With<RearLabel>, Without<CrosshairRoot>, Without<FillLight>)>,
) {
    let want = if view.looking_back() { Display::Flex } else { Display::None };
    if rear_label.display != want {
        rear_label.display = want;
    }
    if view.external {
        let rot = Quat::from_euler(EulerRot::YXZ, view.yaw, view.pitch, 0.0);
        let centre = if view.follow {
            follow_target(&ship, &fleet, &model, clock.t).map_or(Vec3::ZERO, |f| f.0)
        } else {
            Vec3::ZERO
        };
        let dist = view.orbit_dist();
        camera.translation = centre + rot * Vec3::new(0.0, 0.0, dist);
        camera.rotation = rot;
        **crosshair = Visibility::Hidden;
        // lumens for FILL_LUX at the ship, whatever the zoom
        let (ref mut t, ref mut light, ref mut vis) = *fill;
        t.translation = camera.translation;
        light.intensity = FILL_LUX * 4.0 * std::f32::consts::PI * dist * dist;
        light.range = dist * 2.0 + 30.0;
        **vis = Visibility::Inherited;
    } else {
        *fill.2 = Visibility::Hidden;
        camera.translation = Vec3::ZERO;
        camera.rotation = ship.rot.as_quat();
        if view.rear {
            camera.rotation *= Quat::from_rotation_y(std::f32::consts::PI);
        }
        **crosshair = Visibility::Inherited;
    }
}
