//! 3D models of the ship modules, for the shipyard's Upgrades tab: engines
//! and thrusters by mark, the targeting computer, the autopilot, the jump
//! drive and the drone. Each is built round the origin, up +Y, a
//! few metres across.

use crate::modules::{Kind, MODULES};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

/// Adds parts to a model.
struct Parts<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    root: Entity,
    meshes: &'a mut Assets<Mesh>,
    materials: &'a mut Assets<StandardMaterial>,
}

impl Parts<'_, '_, '_> {
    fn mat(&mut self, rgb: [f32; 3], metallic: f32, rough: f32) -> Handle<StandardMaterial> {
        self.materials.add(StandardMaterial {
            base_color: Color::srgb(rgb[0], rgb[1], rgb[2]),
            metallic,
            perceptual_roughness: rough,
            ..default()
        })
    }

    /// seen from inside too (nozzle bells, dishes)
    fn mat2(&mut self, rgb: [f32; 3], metallic: f32, rough: f32) -> Handle<StandardMaterial> {
        self.materials.add(StandardMaterial {
            base_color: Color::srgb(rgb[0], rgb[1], rgb[2]),
            metallic,
            perceptual_roughness: rough,
            double_sided: true,
            cull_mode: None,
            ..default()
        })
    }

    fn glow(&mut self, rgb: [f32; 3], strength: f32) -> Handle<StandardMaterial> {
        self.materials.add(StandardMaterial {
            base_color: Color::srgb(rgb[0], rgb[1], rgb[2]),
            emissive: LinearRgba::rgb(rgb[0] * strength, rgb[1] * strength, rgb[2] * strength),
            ..default()
        })
    }

    fn add(&mut self, mesh: impl Into<Mesh>, m: &Handle<StandardMaterial>, tr: Transform) {
        let e = self.commands.spawn((Mesh3d(self.meshes.add(mesh.into())), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        self.commands.entity(self.root).add_child(e);
    }

    /// a rod from `a` to `b`
    fn rod(&mut self, a: Vec3, b: Vec3, r: f32, m: &Handle<StandardMaterial>) {
        let d = b - a;
        let tr = Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize()));
        self.add(Cylinder::new(r, d.length()), m, tr);
    }

    /// a surface of revolution (see `lathe`), its axis along `dir` from `at`
    fn lathe(&mut self, profile: &[(f32, f32)], sides: usize, m: &Handle<StandardMaterial>, at: Vec3, dir: Vec3) {
        let mesh = crate::ship_model::lathe(profile, sides);
        self.add(mesh, m, Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Z, dir.normalize())));
    }
}

/// The mark's colour, on the stripes round each module of that mark.
pub(crate) fn mark_colour(mk: u8) -> [f32; 3] {
    match mk {
        1 => [0.2, 0.75, 0.35],
        2 => [0.95, 0.65, 0.15],
        _ => [0.85, 0.2, 0.15],
    }
}

/// Build module `index` (of `MODULES`) under `root`: its size across, m,
/// to frame it.
pub fn build(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, index: usize) -> f32 {
    // past the modules: the missiles, lying across the view
    if index >= MODULES.len() {
        let e = commands.spawn((Transform::from_rotation(Quat::from_rotation_y(FRAC_PI_2)), Visibility::Inherited)).id();
        commands.entity(root).add_child(e);
        crate::weapons::build_missile(commands, e, meshes, materials, index - MODULES.len(), false);
        return 1.2;
    }
    let m = &MODULES[index];
    if m.kind == Kind::Railgun {
        // the gun, side on and a little from in front
        let gun = commands.spawn((Transform::from_xyz(0.0, 0.0, 0.5).with_rotation(Quat::from_rotation_y(0.9)), Visibility::Inherited)).id();
        commands.entity(root).add_child(gun);
        crate::ship_model::build_railgun(commands, gun, meshes, materials, m.mk);
        return 2.3 * crate::ship_model::rail_scale(m.mk);
    }
    if m.kind == Kind::MissileBay {
        // the rack, full, its open side to the viewer
        let rack = commands.spawn((Transform::from_rotation(Quat::from_rotation_y(-FRAC_PI_2 * 0.7)), Visibility::Inherited)).id();
        commands.entity(root).add_child(rack);
        crate::ship_model::build_rack(commands, rack, meshes, materials, [3, 3, 3, 2, 2, 2, 1, 1], m.mk);
        // (the short racks framed closer)
        return if crate::modules::bay_tubes(m.mk) == 8 { 2.2 } else { 1.5 };
    }
    if m.kind == Kind::Pds {
        // the ball turret up on its mount, barrels raised a little
        let rise = crate::ship_model::TURRET_RISE;
        let mount = commands.spawn((Transform::from_xyz(0.0, 0.3 - rise, 0.0), Visibility::Inherited)).id();
        commands.entity(root).add_child(mount);
        crate::ship_model::build_turret_mount(commands, mount, meshes, materials);
        let head = commands.spawn((Transform::from_xyz(0.0, 0.3, 0.0).with_rotation(Quat::from_rotation_x(0.35)), Visibility::Inherited)).id();
        commands.entity(root).add_child(head);
        crate::ship_model::build_turret(commands, head, meshes, materials, m.mk);
        return 1.6;
    }
    if m.kind == Kind::Drone {
        // the drone in its cradle (the cradle comes with it), arms up, its
        // eye on us, a little turned
        let turn = Quat::from_rotation_y(0.35) * Quat::from_rotation_x(-FRAC_PI_2);
        let pod = commands.spawn((Transform::from_xyz(0.0, 0.35, 0.0).with_rotation(turn), Visibility::Inherited)).id();
        commands.entity(root).add_child(pod);
        crate::drone::build_pod(commands, pod, meshes, materials, crate::drone::PodUse::Still, m.mk);
        let cradle = commands.spawn((Transform::from_xyz(0.0, 0.35 - crate::drone::CRADLE_DROP, 0.0).with_rotation(turn), Visibility::Inherited)).id();
        commands.entity(root).add_child(cradle);
        crate::drone::build_cradle(commands, cradle, meshes, materials, m.mk, None);
        return 1.6;
    }
    let mut p = Parts { commands, root, meshes, materials };
    match m.kind {
        Kind::Engines => engines(&mut p, m.mk),
        Kind::Thrusters => thrusters(&mut p, m.mk),
        Kind::Targeting => targeting(&mut p),
        Kind::Autopilot => autopilot(&mut p),
        Kind::JumpDrive => jump_drive(&mut p, m.mk),
        Kind::FuelPump => fuel_pump(&mut p),
        Kind::Scanner => {
            let dish = p.commands.spawn((Transform::from_rotation(Quat::from_rotation_y(0.6)), Visibility::Inherited)).id();
            p.commands.entity(p.root).add_child(dish);
            crate::ship_model::build_scanner(p.commands, dish, p.meshes, p.materials, m.mk);
            1.6
        }
        Kind::Jammer => jammer(&mut p, m.mk),
        Kind::FuelTank => fuel_tank(&mut p, m.mk),
        Kind::Drone | Kind::MissileBay | Kind::Pds | Kind::Railgun => unreachable!(),
    }
}

/// The signal jammer: a finned box, a row of whip antennas along its top
/// (more with the mark), a warning stripe in the mark's colour.
fn jammer(p: &mut Parts, mk: u8) -> f32 {
    let body = p.mat([0.22, 0.24, 0.27], 0.6, 0.45);
    let fin = p.mat([0.5, 0.51, 0.53], 0.9, 0.3);
    let stripe = p.mat(crate::module_model::mark_colour(mk), 0.3, 0.5);
    let lamp = p.glow([1.0, 0.3, 0.2], 0.6);
    p.add(Cuboid::new(1.5, 0.7, 1.0), &body, Transform::from_xyz(0.0, -0.4, 0.0));
    p.add(Cuboid::new(1.52, 0.1, 1.02), &stripe, Transform::from_xyz(0.0, -0.15, 0.0));
    for k in 0..6 {
        p.add(Cuboid::new(0.04, 0.6, 1.1), &fin, Transform::from_xyz(-0.6 + k as f32 * 0.24, -0.45, 0.0));
    }
    let n = 1 + mk.clamp(1, 3) as usize;
    for k in 0..n {
        let x = -0.5 + k as f32 * (1.0 / (n - 1).max(1) as f32);
        p.rod(Vec3::new(x, -0.05, 0.25), Vec3::new(x + 0.05, 0.9, 0.25), 0.02, &fin);
        p.add(Sphere::new(0.05), &lamp, Transform::from_xyz(x + 0.05, 0.92, 0.25));
    }
    1.8
}

/// The fuel pump: a motor driving a pump body on a base plate, its lines
/// in and out, a valve on each.
fn fuel_pump(p: &mut Parts) -> f32 {
    let body = p.mat([0.3, 0.34, 0.4], 0.6, 0.45);
    let steel = p.mat([0.6, 0.61, 0.63], 0.9, 0.3);
    let dark = p.mat([0.1, 0.1, 0.11], 0.4, 0.5);
    let red = p.mat([0.6, 0.15, 0.1], 0.3, 0.5);
    let along = Quat::from_rotation_z(FRAC_PI_2);
    p.add(Cuboid::new(1.8, 0.12, 0.9), &steel, Transform::from_xyz(0.0, -0.5, 0.0));
    // the motor, finned
    p.add(Cylinder::new(0.3, 0.8), &body, Transform::from_xyz(-0.45, -0.1, 0.0).with_rotation(along));
    for k in 0..6 {
        p.add(Cylinder::new(0.34, 0.03), &dark, Transform::from_xyz(-0.75 + k as f32 * 0.12, -0.1, 0.0).with_rotation(along));
    }
    // the pump body, its volute
    p.add(Sphere::new(0.32), &steel, Transform::from_xyz(0.25, -0.1, 0.0));
    p.add(Cylinder::new(0.2, 0.2), &body, Transform::from_xyz(0.05, -0.1, 0.0).with_rotation(along));
    // the lines in and out, a valve wheel on each
    for (x, up) in [(0.25f32, true), (0.6, false)] {
        let (y0, y1) = if up { (0.15, 0.55) } else { (-0.1, -0.1) };
        if up {
            p.add(Cylinder::new(0.08, y1 - y0), &steel, Transform::from_xyz(x, (y0 + y1) * 0.5, 0.0));
            p.add(Torus::new(0.1, 0.14), &red, Transform::from_xyz(x, 0.4, 0.0));
        } else {
            p.add(Cylinder::new(0.08, 0.6), &steel, Transform::from_xyz(x + 0.25, y0, 0.0).with_rotation(along));
            p.add(Torus::new(0.1, 0.14), &red, Transform::from_xyz(x + 0.3, y0 + 0.16, 0.0));
        }
    }
    1.4
}

/// An extra fuel tank: a banded drum (longer for more), its straps and
/// saddles, the feed line out of its end.
fn fuel_tank(p: &mut Parts, mk: u8) -> f32 {
    let (r, len) = crate::ship_model::tank_size(mk);
    let shell = p.mat([0.86, 0.86, 0.84], 0.3, 0.4);
    let dark = p.mat([0.12, 0.12, 0.14], 0.4, 0.5);
    let steel = p.mat([0.6, 0.61, 0.63], 0.9, 0.3);
    let along = Quat::from_rotation_z(FRAC_PI_2);
    p.add(Capsule3d::new(r, len - 2.0 * r), &shell, Transform::from_rotation(along));
    for k in [-0.3f32, 0.3] {
        p.add(Cylinder::new(r + 0.02, 0.12), &dark, Transform::from_xyz(k * len, 0.0, 0.0).with_rotation(along));
        p.add(Cuboid::new(0.14, 0.2, r * 1.4), &steel, Transform::from_xyz(k * len, -r - 0.05, 0.0));
    }
    p.add(Cylinder::new(0.05, 0.35), &steel, Transform::from_xyz(len * 0.5 + 0.1, 0.0, 0.0).with_rotation(along));
    len * 0.6
}

/// The missile bay: a pod, banded, with six tubes in its face (+Z) and
/// its mounting rails at the back.

/// Main engines: Mk1 one chamber and bell, Mk2 two, Mk3 three, hung from
/// a thrust frame with the turbopump on top, firing down.
fn engines(p: &mut Parts, mk: u8) -> f32 {
    let steel = p.mat([0.55, 0.56, 0.58], 0.85, 0.35);
    let dark = p.mat([0.16, 0.16, 0.17], 0.6, 0.5);
    let copper = p.mat([0.72, 0.42, 0.24], 0.95, 0.3);
    let bell = p.mat2([0.22, 0.2, 0.2], 0.8, 0.45);
    // (the throat's heat-tinted metal: cold, it doesn't glow)
    let hot = p.mat([0.42, 0.26, 0.18], 0.85, 0.4);
    let stripe = p.mat(crate::modules::trim(Kind::Engines, mk), 0.2, 0.55);

    // (Meridian's Tradewind: two long bells; Lantern's Sprint: four)
    let n = match mk {
        4 => 2,
        5 => 4,
        m => m as usize,
    };
    let long = if mk == 4 { 1.35 } else { 1.0 };
    let spread = match n {
        1 => 0.0,
        2 => 0.75,
        3 => 0.85,
        _ => 0.95,
    };
    let frame_r = spread + 0.75;
    // the turbopump on top to the bells' rims, centred on the origin
    let top = 0.85;
    // the thrust frame: a ring plate with the mark's stripes round its rim
    let plate = Cylinder::new(frame_r, 0.16).mesh().resolution(8).build();
    p.add(plate, &steel, Transform::from_xyz(0.0, top, 0.0).with_rotation(Quat::from_rotation_y(TAU / 16.0)));
    for k in 0..mk.min(3) {
        p.add(Torus::new(frame_r - 0.03, frame_r + 0.02), &stripe, Transform::from_xyz(0.0, top - 0.05 + k as f32 * 0.05, 0.0).with_scale(Vec3::new(1.0, 0.3, 1.0)));
    }
    // the turbopump: a turbine housing and its exhaust pipe on the plate
    p.add(Cylinder::new(0.28, 0.5), &dark, Transform::from_xyz(0.0, top + 0.33, 0.0));
    p.add(Sphere::new(0.3).mesh().uv(20, 10), &steel, Transform::from_xyz(0.0, top + 0.62, 0.0).with_scale(Vec3::new(1.0, 0.55, 1.0)));
    p.rod(Vec3::new(0.25, top + 0.35, 0.0), Vec3::new(frame_r * 0.7, top + 0.12, 0.3), 0.06, &copper);
    p.rod(Vec3::new(-0.25, top + 0.35, 0.0), Vec3::new(-frame_r * 0.7, top + 0.12, -0.3), 0.06, &copper);

    for i in 0..n {
        let a = i as f32 / n as f32 * TAU + 0.3;
        let at = Vec3::new(a.cos() * spread, 0.0, a.sin() * spread);
        // gimbal block, injector dome, combustion chamber
        p.add(Cuboid::new(0.3, 0.2, 0.3), &dark, Transform::from_translation(at + Vec3::Y * (top - 0.18)));
        p.add(Torus::new(0.2, 0.25), &steel, Transform::from_translation(at + Vec3::Y * (top - 0.3)));
        p.lathe(&[(0.05, 0.0), (0.2, 0.08), (0.24, 0.2), (0.24, 0.55), (0.14, 0.75)], 24, &copper, at + Vec3::Y * (top - 0.3), Vec3::NEG_Y);
        // the bell, cooling bands round it, glowing in its throat
        let bell_top = top - 1.05;
        p.lathe(&[(0.14, 0.0), (0.26, 0.25 * long), (0.4, 0.6 * long), (0.52, 1.0 * long), (0.58, 1.3 * long)], 32, &bell, at + Vec3::Y * bell_top, Vec3::NEG_Y);
        for (r, y) in [(0.27, 0.25), (0.41, 0.6), (0.53, 1.0)] {
            p.add(Torus::new(r - 0.01, r + 0.035), if mk > 3 { &stripe } else { &steel }, Transform::from_translation(at + Vec3::Y * (bell_top - y * long)));
        }
        p.add(Cylinder::new(0.13, 0.02), &hot, Transform::from_translation(at + Vec3::Y * (bell_top - 0.02)));
        // feed lines from the pump to the chamber
        p.rod(Vec3::new(0.0, top + 0.1, 0.0), at + Vec3::new(0.18, top - 0.55, 0.0), 0.04, &copper);
    }
    1.5 + spread * 0.5
}

/// One attitude thruster quad: a block with four nozzles, up, down and to
/// either side, on a mounting stalk from `base` out along `out`.
fn quad(p: &mut Parts, base: Vec3, out: Vec3, steel: &Handle<StandardMaterial>, dark: &Handle<StandardMaterial>, nozzle: &Handle<StandardMaterial>) {
    let at = base + out * 0.6;
    p.rod(base, at, 0.06, steel);
    p.add(Cuboid::new(0.3, 0.3, 0.3), dark, Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::X, out)));
    let side = out.cross(Vec3::Y).normalize_or(Vec3::Z);
    for d in [Vec3::Y, Vec3::NEG_Y, side, -side] {
        p.lathe(&[(0.04, 0.0), (0.06, 0.06), (0.11, 0.22)], 14, nozzle, at + d * 0.15, d);
    }
}

/// Attitude thrusters: Mk1 one quad and one propellant sphere, Mk2 two
/// quads and two, Mk3 four and three, on a cross-shaped mount.
fn thrusters(p: &mut Parts, mk: u8) -> f32 {
    let steel = p.mat([0.6, 0.61, 0.63], 0.85, 0.35);
    let dark = p.mat([0.2, 0.21, 0.23], 0.5, 0.5);
    let nozzle = p.mat2([0.3, 0.27, 0.25], 0.8, 0.4);
    let tank = p.mat([0.86, 0.86, 0.84], 0.3, 0.4);
    let stripe = p.mat(crate::modules::trim(Kind::Thrusters, mk), 0.2, 0.55);

    // the mount: a hub with a stripe per mark
    p.add(Cylinder::new(0.4, 0.5).mesh().resolution(6).build(), &steel, Transform::default());
    for k in 0..mk.min(3) {
        p.add(Torus::new(0.39, 0.44), &stripe, Transform::from_xyz(0.0, 0.12 - k as f32 * 0.1, 0.0).with_scale(Vec3::new(1.0, 0.4, 1.0)));
    }
    // (Meridian's Steadfast: four quads on long arms; Lantern's Kestrel:
    // eight, paired and canted)
    let d = std::f32::consts::FRAC_1_SQRT_2;
    let arms: &[Vec3] = match mk {
        1 => &[Vec3::X],
        2 => &[Vec3::X, Vec3::NEG_X],
        5 => &[Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z, Vec3::new(d, 0.0, d), Vec3::new(-d, 0.0, d), Vec3::new(d, 0.0, -d), Vec3::new(-d, 0.0, -d)],
        _ => &[Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z],
    };
    let reach = match mk {
        1 => 0.6,
        4 => 1.3,
        _ => 0.9,
    };
    for &a in arms {
        let base = a * 0.35;
        p.rod(base, a * reach, 0.07, &steel);
        quad(p, a * reach, a, &steel, &dark, &nozzle);
    }
    // propellant spheres on top, piped to the hub
    let n = match mk {
        4 => 2,
        5 => 3,
        m => m as usize,
    };
    for i in 0..n {
        let ang = i as f32 / n as f32 * TAU + 0.8;
        let at = if n == 1 { Vec3::Y * 0.75 } else { Vec3::new(ang.cos() * 0.45, 0.72, ang.sin() * 0.45) };
        p.add(Sphere::new(0.32).mesh().uv(24, 12), &tank, Transform::from_translation(at));
        p.add(Torus::new(0.31, 0.35), &steel, Transform::from_translation(at));
        p.rod(at - Vec3::Y * 0.3, Vec3::Y * 0.2, 0.03, &steel);
    }
    reach + 0.55
}

/// The targeting computer: an avionics box with cooling fins and a lit
/// display, a turret on top holding the tracking telescope in a yoke.
fn targeting(p: &mut Parts) -> f32 {
    let body = p.mat([0.32, 0.34, 0.36], 0.6, 0.45);
    let fin = p.mat([0.55, 0.56, 0.58], 0.9, 0.3);
    let dark = p.mat([0.08, 0.08, 0.09], 0.3, 0.4);
    let lens = p.materials.add(StandardMaterial { base_color: Color::srgb(0.05, 0.1, 0.2), perceptual_roughness: 0.05, reflectance: 1.0, metallic: 0.2, ..default() });
    // (a screen's and a lamp's faint light, no more)
    let screen = p.glow([0.3, 1.0, 0.45], 0.25);
    let red = p.glow([1.0, 0.25, 0.15], 0.5);

    // the box, fins down both sides
    p.add(Cuboid::new(1.6, 0.8, 1.1), &body, Transform::from_xyz(0.0, -0.5, 0.0));
    for k in 0..7 {
        let z = -0.45 + k as f32 * 0.15;
        for x in [-0.84, 0.84] {
            p.add(Cuboid::new(0.08, 0.7, 0.04), &fin, Transform::from_xyz(x, -0.5, z));
        }
    }
    // the front: a display with a crosshair and range ticks, and a red lamp
    p.add(Cuboid::new(0.9, 0.45, 0.02), &dark, Transform::from_xyz(-0.15, -0.48, 0.56));
    p.add(Cuboid::new(0.6, 0.015, 0.01), &screen, Transform::from_xyz(-0.15, -0.48, 0.575));
    p.add(Cuboid::new(0.015, 0.33, 0.01), &screen, Transform::from_xyz(-0.15, -0.48, 0.575));
    p.add(Torus::new(0.1, 0.115), &screen, Transform::from_xyz(-0.15, -0.48, 0.575).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    p.add(Sphere::new(0.05).mesh().uv(12, 6), &red, Transform::from_xyz(0.55, -0.35, 0.56));
    // the turret: a turntable, a yoke, the telescope tube with its lens
    // and sunshade, and a small ranging dish beside it
    p.add(Cylinder::new(0.45, 0.14), &fin, Transform::from_xyz(0.0, -0.03, 0.0));
    p.add(Cylinder::new(0.3, 0.2), &body, Transform::from_xyz(0.0, 0.14, 0.0));
    for x in [-0.42, 0.42] {
        p.add(Cuboid::new(0.08, 0.6, 0.25), &body, Transform::from_xyz(x, 0.45, 0.0));
    }
    let tilt = Quat::from_rotation_x(-0.35);
    let axis = tilt * Vec3::Z;
    let mid = Vec3::Y * 0.58;
    p.lathe(&[(0.3, -0.55), (0.3, 0.4), (0.33, 0.42), (0.36, 0.75)], 28, &dark, mid, axis);
    p.add(Cylinder::new(0.31, 0.2), &body, Transform::from_translation(mid).with_rotation(Quat::from_rotation_arc(Vec3::Y, axis)));
    p.add(Cylinder::new(0.26, 0.02), &lens, Transform::from_translation(mid + axis * 0.4).with_rotation(Quat::from_rotation_arc(Vec3::Y, axis)));
    p.add(Cylinder::new(0.3, 0.04), &body, Transform::from_translation(mid - axis * 0.56).with_rotation(Quat::from_rotation_arc(Vec3::Y, axis)));
    p.rod(Vec3::new(0.46, 0.6, 0.0), Vec3::new(0.7, 0.8, 0.0), 0.025, &fin);
    let dish = p.mat2([0.8, 0.8, 0.78], 0.6, 0.35);
    p.lathe(&[(0.02, 0.0), (0.14, 0.04), (0.2, 0.09)], 20, &dish, Vec3::new(0.7, 0.8, 0.0), tilt * Vec3::new(0.3, 0.2, 1.0));
    1.4
}

/// The autopilot: a flight computer in a rack, and on it the inertial
/// platform, a gyro sphere held in three gimbal rings, under a frame.
fn autopilot(p: &mut Parts) -> f32 {
    let body = p.mat([0.18, 0.22, 0.3], 0.5, 0.5);
    let steel = p.mat([0.62, 0.63, 0.65], 0.9, 0.3);
    let gold = p.mat([0.85, 0.65, 0.3], 0.95, 0.3);
    let dark = p.mat([0.07, 0.07, 0.08], 0.3, 0.4);
    let green = p.glow([0.3, 1.0, 0.45], 0.5);
    let amber = p.glow([1.0, 0.7, 0.2], 0.5);
    let blue = p.glow([0.3, 0.6, 1.0], 0.4);

    // the rack: a base and three computer cards standing in it, handles
    // and status lamps on their fronts
    p.add(Cuboid::new(1.8, 0.2, 1.2), &steel, Transform::from_xyz(0.0, -0.9, 0.0));
    for k in 0..3 {
        let x = -0.55 + k as f32 * 0.55;
        p.add(Cuboid::new(0.45, 0.6, 1.0), &body, Transform::from_xyz(x, -0.5, 0.0));
        p.add(Cuboid::new(0.3, 0.05, 0.06), &steel, Transform::from_xyz(x, -0.3, 0.53));
        for j in 0..3 {
            let lamp = if (j + k) % 3 == 0 { &amber } else { &green };
            p.add(Cuboid::new(0.06, 0.04, 0.02), lamp, Transform::from_xyz(x - 0.12 + j as f32 * 0.12, -0.6, 0.51));
        }
    }
    // cables from the cards up to the platform
    for x in [-0.55, 0.0, 0.55] {
        p.rod(Vec3::new(x, -0.2, -0.3), Vec3::new(x * 0.4, 0.05, -0.2), 0.03, &dark);
    }
    // the platform: a frame of four posts, three rings round each other at
    // angles, the gyro sphere in the middle with a lit band
    p.add(Cylinder::new(0.65, 0.08), &steel, Transform::from_xyz(0.0, -0.15, 0.0));
    for (x, z) in [(-0.5f32, -0.5f32), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
        p.rod(Vec3::new(x * 0.9, -0.15, z * 0.9), Vec3::new(x * 0.9, 1.0, z * 0.9), 0.03, &steel);
    }
    let c = Vec3::Y * 0.45;
    p.add(Torus::new(0.52, 0.57), &steel, Transform::from_translation(c).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
    p.add(Torus::new(0.43, 0.48), &gold, Transform::from_translation(c).with_rotation(Quat::from_rotation_z(0.5) * Quat::from_rotation_x(FRAC_PI_2) * Quat::from_rotation_z(FRAC_PI_2)));
    p.add(Torus::new(0.34, 0.39), &steel, Transform::from_translation(c).with_rotation(Quat::from_rotation_x(0.6)));
    p.add(Sphere::new(0.27).mesh().uv(32, 16), &dark, Transform::from_translation(c));
    p.add(Torus::new(0.265, 0.285), &blue, Transform::from_translation(c).with_rotation(Quat::from_rotation_x(0.6)));
    p.rod(c - Vec3::Y * 0.55, c - Vec3::Y * 0.3, 0.04, &steel);
    1.3
}

/// A jump drive, lying along X. A Mk1: one field core (violet) in three
/// copper coils between eight-sided end caps, its capacitor banks below.
/// A Mk2: longer, five coils, a finned cooling jacket round its middle,
/// its field cyan. A Mk3: two cores side by side, seven coils each, its
/// field amber, radiator panels over them and a ring of capacitors round
/// their middle.
fn jump_drive(p: &mut Parts, mk: u8) -> f32 {
    // (the merchants' own: a Mk2's build, its field their colour)
    let raw = mk;
    let mk = if raw > 3 { 2 } else { mk.clamp(1, 3) };
    let steel = p.mat([0.58, 0.6, 0.63], 0.9, 0.3);
    let dark = p.mat([0.12, 0.12, 0.14], 0.5, 0.5);
    let copper = p.mat([0.75, 0.42, 0.22], 0.95, 0.28);
    let cap = p.mat([0.25, 0.3, 0.45], 0.4, 0.5);
    let radiator = p.mat([0.82, 0.83, 0.85], 0.3, 0.45);
    let field = if raw > 3 { crate::modules::trim(Kind::JumpDrive, raw) } else { [[0.55, 0.35, 1.0], [0.3, 0.75, 1.0], [1.0, 0.6, 0.25]][(mk - 1) as usize] };
    let core = p.glow(field, 0.8);
    let along = Quat::from_rotation_z(FRAC_PI_2); // Y to X: the drive lies along X
    let (len, coils, cores, k): (f32, usize, &[f32], f32) = match mk {
        1 => (2.4, 3, &[0.0], 1.0),
        2 => (3.2, 5, &[0.0], 1.0),
        _ => (3.6, 7, &[-0.62, 0.62], 0.72),
    };
    for &z in cores {
        // the core, faintly lit
        p.add(Cylinder::new(0.18 * k, len), &core, Transform::from_xyz(0.0, 0.0, z).with_rotation(along));
        // end caps, the field glowing through a ring of windows in each,
        // and rods between them
        for x in [-len * 0.5, len * 0.5] {
            p.add(Cylinder::new(0.75 * k, 0.16).mesh().resolution(8).build(), &steel, Transform::from_xyz(x, 0.0, z).with_rotation(along * Quat::from_rotation_y(TAU / 16.0)));
            p.add(Cylinder::new(0.3 * k, 0.3), &dark, Transform::from_xyz(x * 1.1, 0.0, z).with_rotation(along));
            p.add(Torus::new(0.42 * k, 0.5 * k), &core, Transform::from_xyz(x * 1.07, 0.0, z).with_rotation(along));
        }
        for r in 0..6 {
            let a = r as f32 / 6.0 * TAU;
            let (s, c) = a.sin_cos();
            p.rod(Vec3::new(-len * 0.5, c * 0.62 * k, z + s * 0.62 * k), Vec3::new(len * 0.5, c * 0.62 * k, z + s * 0.62 * k), 0.03, &steel);
        }
        // the coils: wound copper rings with steel clamps
        for c in 0..coils {
            let x = -len * 0.32 + len * 0.64 * c as f32 / (coils - 1) as f32;
            p.add(Torus::new(0.38 * k, 0.6 * k), &copper, Transform::from_xyz(x, 0.0, z).with_rotation(along).with_scale(Vec3::new(1.0, 1.6, 1.0)));
            for r in 0..4 {
                let a = r as f32 / 4.0 * TAU + 0.4;
                p.add(Cuboid::new(0.22, 0.12 * k, 0.12 * k), &steel, Transform::from_xyz(x, a.cos() * 0.6 * k, z + a.sin() * 0.6 * k));
            }
        }
    }
    let width = cores.len() as f32 * 0.6 + 0.4;
    // capacitor banks below, cabled to the end caps
    for z in [-width, width] {
        p.add(Cuboid::new(len * 0.8, 0.12, 0.4), &steel, Transform::from_xyz(0.0, -0.85, z));
        let n = (len / 0.45) as usize;
        for c in 0..n {
            let x = -len * 0.38 + c as f32 * len * 0.76 / (n - 1) as f32;
            p.add(Cylinder::new(0.13, 0.45), &cap, Transform::from_xyz(x, -0.55, z));
            p.add(Cylinder::new(0.08, 0.05), &steel, Transform::from_xyz(x, -0.3, z));
        }
        p.rod(Vec3::new(-len * 0.5, -0.6, z * 0.6), Vec3::new(-len * 0.5 + 0.1, -0.85, z), 0.04, &dark);
        p.rod(Vec3::new(len * 0.5, -0.6, z * 0.6), Vec3::new(len * 0.5 - 0.1, -0.85, z), 0.04, &dark);
    }
    if mk == 2 {
        // the cooling jacket: fins round the middle, between the coils
        for f in 0..9 {
            let x = -0.6 + f as f32 * 0.15;
            p.add(Cylinder::new(0.5, 0.025).mesh().resolution(16).build(), &dark, Transform::from_xyz(x, 0.0, 0.0).with_rotation(along));
        }
        p.add(Cylinder::new(0.26, 1.3), &steel, Transform::from_rotation(along));
    }
    if mk == 3 {
        // radiators over the cores, on struts, ribbed
        for side in [-1.0f32, 1.0] {
            let y = 0.95;
            let z = side * 0.75;
            p.add(Cuboid::new(len * 0.7, 0.03, 0.9), &radiator, Transform::from_xyz(0.0, y, z).with_rotation(Quat::from_rotation_x(side * 0.35)));
            for r in 0..6 {
                let x = -len * 0.3 + r as f32 * len * 0.12;
                p.add(Cuboid::new(0.03, 0.05, 0.9), &dark, Transform::from_xyz(x, y + 0.03, z).with_rotation(Quat::from_rotation_x(side * 0.35)));
            }
            for x in [-len * 0.25, len * 0.25] {
                p.rod(Vec3::new(x, 0.45, side * 0.62), Vec3::new(x, y, z), 0.03, &steel);
            }
        }
        // the ring of capacitors round their middle
        for r in 0..12 {
            let a = r as f32 / 12.0 * TAU;
            let (s, c) = a.sin_cos();
            p.add(Cylinder::new(0.09, 0.5), &cap, Transform::from_xyz(0.0, c * 1.25, s * 1.25).with_rotation(along));
        }
        p.add(Torus::new(1.12, 1.18), &steel, Transform::from_rotation(along));
    }
    [1.7, 2.2, 2.7][(mk - 1) as usize]
}
