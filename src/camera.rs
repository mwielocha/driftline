//! The cockpit view (forward, or with B looking back past the engine) and
//! the outside view. C switches between them. Outside,
//! the camera orbits the ship: hold the left mouse button and drag to go
//! round it, scroll to zoom. The orbit is fixed to the stars, not to the
//! ship, so you see the ship turn.

use crate::player::{Ship, ShipCamera};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;

const MIN_DIST: f32 = 7.0;
const MAX_DIST: f32 = 3_000.0;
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
    /// docking switches to the outside view (to see the ship on its port),
    /// and undocking back, if docking was what switched it
    was_docked: bool,
    auto: bool,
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
            was_docked: false,
            auto: false,
        }
    }
}

impl View {
    /// back off to fit a ship `length` metres long
    pub fn fit(&mut self, length: f32) {
        self.dist = (length * 1.5).max(26.0);
    }

    /// in the cockpit, looking back
    pub fn looking_back(&self) -> bool {
        self.rear && !self.external
    }
}

/// "REAR VIEW" across the top of the screen, while looking back.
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

pub fn controls(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    ship: Res<Ship>,
    mut view: ResMut<View>,
    map: Res<crate::map::MapState>,
) {
    let behind = |view: &mut View| {
        // behind the ship and a little above it
        let back = (ship.rot.as_quat() * Vec3::new(0.0, 0.3, 1.0)).normalize();
        view.yaw = back.x.atan2(back.z);
        view.pitch = -back.y.asin();
    };
    if keys.just_pressed(KeyCode::KeyC) {
        view.external = !view.external;
        view.auto = false;
        if view.external {
            behind(&mut view);
        }
    }
    if ship.docked != view.was_docked {
        view.was_docked = ship.docked;
        if ship.docked && !view.external {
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
        if view.external {
            view.external = false;
            view.auto = false;
            view.rear = true;
        }
    }
    if mouse.just_pressed(MouseButton::Left) {
        view.drag = 0.0;
    }
    if !view.external || map.open {
        return;
    }
    if mouse.pressed(MouseButton::Left) {
        let d = motion.delta;
        view.drag += d.length();
        view.yaw -= d.x * DRAG_TURN;
        view.pitch = (view.pitch - d.y * DRAG_TURN).clamp(-1.5, 1.5);
    }
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / 24.0,
    };
    if lines != 0.0 {
        view.dist = (view.dist * (-lines * 0.12).exp()).clamp(MIN_DIST, MAX_DIST);
    }
}

/// Place the camera: at the ship looking along its nose, or on the orbit.
pub fn place(
    ship: Res<Ship>,
    view: Res<View>,
    mut camera: Single<&mut Transform, (With<ShipCamera>, Without<FillLight>)>,
    mut fill: Single<(&mut Transform, &mut PointLight, &mut Visibility), (With<FillLight>, Without<CrosshairRoot>, Without<RearLabel>)>,
    mut crosshair: Single<&mut Visibility, (With<CrosshairRoot>, Without<RearLabel>)>,
    mut rear_label: Single<&mut Visibility, (With<RearLabel>, Without<CrosshairRoot>, Without<FillLight>)>,
) {
    **rear_label = if view.looking_back() { Visibility::Inherited } else { Visibility::Hidden };
    if view.external {
        let rot = Quat::from_euler(EulerRot::YXZ, view.yaw, view.pitch, 0.0);
        camera.translation = rot * Vec3::new(0.0, 0.0, view.dist);
        camera.rotation = rot;
        **crosshair = Visibility::Hidden;
        // lumens for FILL_LUX at the ship, whatever the zoom
        let (ref mut t, ref mut light, ref mut vis) = *fill;
        t.translation = camera.translation;
        light.intensity = FILL_LUX * 4.0 * std::f32::consts::PI * view.dist * view.dist;
        light.range = view.dist * 2.0 + 30.0;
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
