//! The cockpit view (forward, or with B looking back past the engine) and
//! the outside view. C switches between them. Outside,
//! the camera orbits the ship: hold the left mouse button and drag to go
//! round it, scroll to zoom. The orbit is fixed to the stars, not to the
//! ship, so you see the ship turn. (The target has a view of its own, in
//! a HUD window: target_view.rs.)

use crate::player::{Ship, ShipCamera};
use bevy::camera::visibility::RenderLayers;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;

const MIN_DIST: f32 = 7.0;
const MAX_DIST: f32 = 3_000.0;
/// radians per pixel of drag
const DRAG_TURN: f32 = 0.006;
/// Render layers beyond the scene's own (0): atmospheres, which are drawn
/// for the main camera only (their shader is given its position); and the
/// player's ship and its drone aboard, which the cockpit view leaves out
/// but the outside view and the target view show.
pub const ATMOSPHERE_LAYER: usize = 4;
pub const OWN_SHIP_LAYER: usize = 5;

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
        }
    }
}

impl View {
    /// back off to fit a ship `length` metres long
    pub fn fit(&mut self, length: f32) {
        self.dist = (length * 1.5).max(26.0);
    }

    /// The ship destroyed: outside, circling where it was, far enough out
    /// to see its pieces go (`length`, m), turning `dt` s further round.
    pub fn circle_wreck(&mut self, dt: f32, length: f32) {
        self.external = true;
        self.auto = false;
        self.rear = false;
        self.yaw += dt * 0.45;
        self.pitch += (-0.35 - self.pitch) * (dt * 2.0).min(1.0);
        let want = (length * 3.5).max(60.0);
        self.dist += (want - self.dist) * (dt * 1.5).min(1.0);
    }

    /// Outside, behind the ship (whose nose points along `fwd`), a little
    /// above it and off to one side, looking past it the way it points.
    pub fn behind(&mut self, fwd: Vec3) {
        let f = fwd.normalize_or(Vec3::NEG_Z);
        self.yaw = (-f.x).atan2(-f.z) + 0.3;
        self.pitch = f.y.clamp(-1.0, 1.0).asin() - 0.22;
    }

    /// how far the camera is from the ship it orbits
    pub fn orbit_dist(&self) -> f32 {
        self.dist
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

/// The ship's headlights: a spotlight from its nose, straight ahead, to
/// see the rocks and the objects in space by, out of the sun.
#[derive(Component)]
pub struct HeadLight;

/// its light (bright enough to light a rock's night side plainly at a few
/// hundred metres, dimly at a couple of km), its reach, m, and its cone,
/// rad (half angle)
const HEAD_LUMENS: f32 = 4.0e12;
const HEAD_RANGE: f32 = 6_000.0;
const HEAD_CONE: f32 = 0.26;

/// the headlights' power for each square metre of the distance to the
/// nearest thing in the beam (light falls off as the square of the
/// distance: so whatever it falls on is lit the same, a wall close by not
/// burnt white nor a rock far off lost in the dark): for the man-made (a
/// station's hull, a ship's, an object's), some 3,000 lux, a quarter of
/// sunlight; the worlds and rocks, drawn by their own shader, take far
/// more to show (found by eye: a rock's night side plainly lit)
const HEAD_K: f32 = 3_000.0 * 4.0 * std::f32::consts::PI;
const HEAD_K_WORLD: f32 = 1.2e7;

/// Keep the headlights at the ship's nose, pointing ahead, on or off (9),
/// their power set for how far off the nearest thing in the beam is.
#[allow(clippy::too_many_arguments)]
pub fn headlight(
    keys: Res<ButtonInput<KeyCode>>,
    mut ship: ResMut<Ship>,
    mut msg: ResMut<crate::player::Message>,
    mut light: Single<(&mut Transform, &mut Visibility, &mut SpotLight), With<HeadLight>>,
    model: Res<crate::world::SystemModel>,
    fleet: Res<crate::npc::Fleet>,
    clock: Res<crate::player::SimClock>,
    drones: Res<crate::drone::Drones>,
) {
    if keys.just_pressed(KeyCode::Digit9) {
        crate::player::switch_lights(&mut ship, &mut msg);
    }
    let (ref mut tr, ref mut vis, ref mut spot) = *light;
    let on = ship.lights && ship.wrecked.is_none();
    let want = if on { Visibility::Inherited } else { Visibility::Hidden };
    if **vis != want {
        **vis = want;
    }
    let nose = crate::ships::CLASSES[ship.class].nose as f32;
    let rot = ship.rot.as_quat();
    tr.translation = rot * Vec3::new(0.0, 0.0, -nose - 1.0);
    tr.rotation = rot;
    if !on {
        return;
    }
    // the nearest surface in the beam: the stations, the worlds and
    // rocks, the ships, the objects in space (each a ball round it)
    let t = clock.t;
    let fwd = ship.rot * bevy::math::DVec3::NEG_Z;
    // (the beam's edge generously: what is only at its fringe, lit, must
    // count, or it is burnt white by a beam meant for the dark far off)
    let cone = (HEAD_CONE as f64 * 1.5).tan();
    // what each thing in the beam can take before it is burnt white, by
    // how far off it is (a world or a rock: its rough surface only
    // roughly known, so its power follows the distance more gently, as
    // set right at 300 m): the least of them, the beam's power, so
    // nothing in it is blown out, whether in its middle or at its edge
    let power = |d: f64, world: bool| -> f32 {
        let d = d.max(4.0) as f32;
        if world { HEAD_K_WORLD * 300.0 * d } else { HEAD_K * d * d }
    };
    let mut want = HEAD_LUMENS;
    // (a ball `r` round `c`: how far off its surface is, if any of it is
    // in the beam)
    let ball = |c: bevy::math::DVec3, r: f64| -> Option<f64> {
        let rel = c - ship.pos;
        let along = rel.dot(fwd);
        let side = (rel - fwd * along).length();
        if along <= -r || side > r + along.max(0.0) * cone || rel.length() - r > HEAD_RANGE as f64 {
            return None;
        }
        Some(rel.length() - r)
    };
    for (i, b) in model.bodies.iter().enumerate() {
        if b.kind == crate::world::BodyKind::Station {
            // (a station: out along the beam, step by step, to the first
            // of its parts the beam meets)
            let (p, _, q) = model.station_frame(i, t);
            let shape = &model.dock(i).shape;
            if (p - ship.pos).length() > shape.radius as f64 + HEAD_RANGE as f64 {
                continue;
            }
            let sun = model.sun_at_station(i, t);
            let mut d = 4.0f64;
            while d < HEAD_RANGE as f64 {
                let at = ship.pos + fwd * d;
                let local = (q.inverse() * (at - p)).as_vec3();
                if shape.contact(local, (d * cone).max(1.0) as f32, sun).is_some() {
                    want = want.min(power(d, false));
                    break;
                }
                d *= 1.15;
            }
        } else if let Some(d) = ball(model.state(i, t).0, b.radius) {
            want = want.min(power(d, true));
        }
    }
    for (id, p) in fleet.positions() {
        let r = fleet.npc(id).map_or(20.0, |n| crate::ships::CLASSES[n.class].length as f64 * 0.6);
        if let Some(d) = ball(p, r) {
            want = want.min(power(d, false));
        }
    }
    // (a drone of the ship's own, out: a few metres across)
    for p in drones.out_positions() {
        if let Some(d) = ball(p, 3.0) {
            want = want.min(power(d, false));
        }
    }
    // (an object: its wings and dishes reach well out from its middle)
    for o in &ship.objects {
        if let Some(d) = ball(o.pos, o.kind.size() as f64) {
            want = want.min(power(d, false));
        }
    }
    if (spot.intensity - want).abs() > want * 0.02 {
        spot.intensity = want;
    }
}

pub fn setup(mut commands: Commands) {
    commands.spawn((
        SpotLight { intensity: HEAD_LUMENS, range: HEAD_RANGE, outer_angle: HEAD_CONE, inner_angle: HEAD_CONE * 0.6, shadow_maps_enabled: false, color: Color::srgb(1.0, 0.96, 0.88), ..default() },
        Transform::default(),
        Visibility::Hidden,
        // (on the scene, not the ship's own hull behind it)
        RenderLayers::layer(0),
        HeadLight,
    ));
    commands.spawn((
        PointLight {
            intensity: 0.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::default(),
        Visibility::Hidden,
        RenderLayers::from_layers(&[0, OWN_SHIP_LAYER]),
        FillLight,
    ));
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
    over_ui: Res<crate::hud::PointerOverUi>,
    stick: Res<crate::hud::Stick>,
    screen: Res<crate::station_ui::StationScreen>,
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
        // (docked, the cockpit view is the port's camera: `place`;
        // undocking keeps the view as it is)
        view.was_docked = ship.docked;
        view.auto = false;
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
        view.press_on_ui = over_ui.0;
    }
    // the station screen's 3D views take the mouse while it is open
    if !view.external || map.open || screen.covers() {
        return;
    }
    // (the Thrusters window's stick held: the mouse is its)
    if mouse.pressed(MouseButton::Left) && !view.press_on_ui && !stick.busy() {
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
        view.dist = (view.dist * k).clamp(MIN_DIST, MAX_DIST);
    }
}

/// Place the camera: at the ship looking along its nose, or on the orbit.
#[allow(clippy::too_many_arguments)]
/// The docking port's camera, taking over the view (and the controls
/// locked) through the last of docking and the first seconds after
/// undocking: whether it is on, which station and port it is on, and
/// until when it holds after undocking (app clock, s).
#[derive(Resource, Default)]
pub struct PortCam {
    pub on: bool,
    pub port: Option<(usize, usize)>,
    until: f32,
    was_docked: bool,
}

/// how near the port the docking computer brings the nose before the
/// port's camera takes over, m; how long it holds after undocking, s
const PORT_CAM_GAP: f64 = 8.0;
const PORT_CAM_UNDOCK: f32 = 2.5;

/// Decide the port camera's turn: the docking computer closing in, the
/// nose within a few metres of the port; docked (the cockpit view); the
/// first seconds after undocking.
pub fn port_cam(time: Res<Time>, ship: Res<Ship>, model: Res<crate::world::SystemModel>, clock: Res<crate::player::SimClock>, mut pc: ResMut<PortCam>) {
    let now = time.elapsed_secs();
    if ship.docked {
        pc.port = ship.port.map(|p| (ship.station, p));
    } else if pc.was_docked {
        pc.until = now + PORT_CAM_UNDOCK;
    }
    pc.was_docked = ship.docked;
    let mut closing = false;
    if let Some(d) = ship.docking.filter(|d| d.phase == crate::docking::Phase::CloseIn) {
        if d.port < model.dock(d.station).ports.len() {
            let (face, dir) = model.port_frame(d.station, d.port, clock.t);
            let nose = ship.pos + ship.rot * bevy::math::DVec3::NEG_Z * crate::ships::CLASSES[ship.class].nose;
            if (nose - face).dot(dir) < PORT_CAM_GAP {
                closing = true;
                pc.port = Some((d.station, d.port));
            }
        }
    }
    let on = ship.wrecked.is_none() && (closing || (!ship.docked && now < pc.until)) && pc.port.is_some_and(|(s, p)| p < model.dock(s).ports.len());
    if pc.on != on {
        pc.on = on;
    }
}

/// the cockpit view's lens, and the docking port camera's wide one, rad
const COCKPIT_FOV: f32 = 70.0 * std::f32::consts::PI / 180.0;
const PORT_FOV: f32 = 80.0 * std::f32::consts::PI / 180.0;

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn place(
    ship: Res<Ship>,
    view: Res<View>,
    model: Res<crate::world::SystemModel>,
    clock: Res<crate::player::SimClock>,
    pc: Res<PortCam>,
    mut projection: Single<&mut Projection, With<ShipCamera>>,
    mut camera: Single<(&mut Transform, &mut RenderLayers), (With<ShipCamera>, Without<FillLight>)>,
    mut fill: Single<(&mut Transform, &mut PointLight, &mut Visibility), (With<FillLight>, Without<CrosshairRoot>, Without<RearLabel>)>,
    mut crosshair: Single<&mut Visibility, (With<CrosshairRoot>, Without<RearLabel>)>,
    mut rear_label: Single<&mut Node, (With<RearLabel>, Without<CrosshairRoot>, Without<FillLight>)>,
) {
    // docked, the cockpit view is a camera by the docking port's
    // floodlight, on its rim, looking back at the ship held in the clamps
    // through a wide lens
    let port_cam = pc.on || (ship.docked && !view.external && ship.port.is_some_and(|p| p < model.dock(ship.station).ports.len()));
    let fov = if port_cam { PORT_FOV } else { COCKPIT_FOV };
    if let Projection::Perspective(p) = &mut **projection {
        if p.fov != fov {
            p.fov = fov;
        }
    }
    let want = if view.looking_back() && !port_cam { Display::Flex } else { Display::None };
    if rear_label.display != want {
        rear_label.display = want;
    }
    let (ref mut camera, ref mut layers) = *camera;
    // the ship's own model is seen only from outside (from inside, the
    // camera would be in it)
    let want = if view.external || port_cam { RenderLayers::from_layers(&[0, ATMOSPHERE_LAYER, OWN_SHIP_LAYER]) } else { RenderLayers::from_layers(&[0, ATMOSPHERE_LAYER]) };
    if **layers != want {
        **layers = want;
    }
    if port_cam {
        use bevy::math::DVec3;
        let (st, i) = pc.port.filter(|_| pc.on).unwrap_or((ship.station, ship.port.unwrap_or(0)));
        let t = clock.t;
        let (face, dir) = model.port_frame(st, i, t);
        // (the port's own frame, as its gear's: Z out along it, the first
        // floodlight on its X)
        // (above the ship, as it sits, and off to one side, a little out
        // from the port, looking down along it)
        let up = ship.rot * DVec3::Y;
        let right = ship.rot * DVec3::X;
        let at = face - ship.pos + up * 4.5 + right * 2.2 + dir * 1.2;
        let nose = crate::ships::CLASSES[ship.class].nose;
        let look = face - ship.pos + dir * (nose * 0.8);
        **camera = Transform::from_translation(at.as_vec3()).looking_at(look.as_vec3(), up.as_vec3());
        **crosshair = Visibility::Hidden;
        // (a little fill, so the ship's shadowed side shows)
        let d = (look - at).length() as f32;
        let (ref mut tr, ref mut light, ref mut vis) = *fill;
        tr.translation = camera.translation;
        light.intensity = FILL_LUX * 4.0 * std::f32::consts::PI * d * d;
        light.range = d * 2.0 + 30.0;
        **vis = Visibility::Inherited;
        return;
    }
    if view.external {
        let rot = Quat::from_euler(EulerRot::YXZ, view.yaw, view.pitch, 0.0);
        let dist = view.orbit_dist();
        camera.translation = rot * Vec3::new(0.0, 0.0, dist);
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
        // (at the capsule's tip, where its windows are)
        let nose = crate::ships::CLASSES[ship.class].nose as f32;
        camera.rotation = ship.rot.as_quat();
        camera.translation = camera.rotation * Vec3::new(0.0, 0.0, -(nose - 0.4).max(0.0));
        if view.rear {
            camera.rotation *= Quat::from_rotation_y(std::f32::consts::PI);
        }
        **crosshair = Visibility::Inherited;
    }
}

/// A jump arriving, the outside view on: the camera put behind the ship
/// (turned to the star), so the star is seen rushing in past it.
pub fn behind_on_arrival(seq: Res<crate::jump_fx::JumpSeq>, ship: Res<Ship>, mut view: ResMut<View>, mut was: Local<bool>) {
    let arriving = seq.stage == crate::jump_fx::Stage::Arrive;
    if arriving && !*was && view.external {
        view.behind((ship.rot * bevy::math::DVec3::NEG_Z).as_vec3());
    }
    *was = arriving;
}

/// Where `p` (relative to the ship, as the camera's transform is) falls on
/// the screen, logical pixels, for a point in front of the camera; at any
/// distance. (Bevy's own `world_to_viewport` gives up past the camera's
/// far plane, a thousand km or so out: names and clicks on what is further
/// off went missing. The point's direction alone is projected, so even a
/// star AUs away comes out where it is.)
pub fn to_viewport(cam: &Camera, cam_gt: &GlobalTransform, p: Vec3) -> Result<Vec2, ()> {
    let view = cam_gt.affine().inverse().transform_point3(p);
    let len = view.length();
    if len <= 0.0 || view.z / len >= -1e-6 {
        return Err(());
    }
    let dir = view / len;
    let clip = cam.clip_from_view() * dir.extend(1.0);
    if clip.w <= 0.0 {
        return Err(());
    }
    let ndc = clip.truncate().truncate() / clip.w;
    let rect = cam.logical_viewport_rect().ok_or(())?;
    Ok(rect.min + Vec2::new((ndc.x + 1.0) * 0.5 * rect.width(), (1.0 - ndc.y) * 0.5 * rect.height()))
}
