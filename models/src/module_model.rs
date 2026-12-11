//! 3D models of the ship modules, for the shipyard's Upgrades tab: engines
//! and thrusters by mark, the targeting computer, the navigation computer, the jump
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

/// Build module `index` (of `MODULES`) under `root`: its size across, m,
/// to frame it.
pub fn build(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, index: usize) -> f32 {
    // past the modules: the missiles, lying across the view
    if index >= MODULES.len() {
        let e = commands.spawn((Transform::from_rotation(Quat::from_rotation_y(FRAC_PI_2)), Visibility::Inherited)).id();
        commands.entity(root).add_child(e);
        crate::missile::build_missile(commands, e, meshes, materials, index - MODULES.len(), false);
        return 1.2;
    }
    let m = &MODULES[index];
    if m.kind == Kind::Railgun {
        // the gun, side on and a little from in front
        let gun = commands.spawn((Transform::from_xyz(0.0, 0.0, 0.5).with_rotation(Quat::from_rotation_y(0.9)), Visibility::Inherited)).id();
        commands.entity(root).add_child(gun);
        crate::ship_model::build_railgun(commands, gun, meshes, materials, m.mk, None);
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
    // (the computers, the jammer and the pump turned to show their
    // fronts)
    let root = if matches!(m.kind, Kind::Targeting | Kind::Autopilot | Kind::Jammer | Kind::FuelPump) {
        let e = commands.spawn((Transform::from_rotation(Quat::from_rotation_y(0.65)), Visibility::Inherited)).id();
        commands.entity(root).add_child(e);
        e
    } else {
        root
    };
    let mut p = Parts { commands, root, meshes, materials };
    match m.kind {
        Kind::Engines => engines(&mut p, m.mk),
        Kind::Thrusters => thrusters(&mut p, m.mk),
        Kind::Targeting => targeting(&mut p),
        Kind::Autopilot => autopilot(&mut p, m.mk),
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

/// The signal jammer, as 1980s rack gear: a stack of rack units in a
/// frame (more with the mark), each with its rack ears and screws. The
/// top unit two lit analogue meters (cream faces, a needle each), a
/// red LED bar graph, knobs with pointers and a row of toggle switches;
/// a Mk2's second unit a red frequency readout, push buttons and a tuning
/// dial; a Mk3's third a vent grille, more knobs and a key switch. On
/// top whip antennas on coax (more with the mark), a stripe in the
/// mark's colour.
fn jammer(p: &mut Parts, mk: u8) -> f32 {
    let frame = p.mat([0.2, 0.2, 0.21], 0.5, 0.5);
    let panel = p.mat([0.72, 0.7, 0.64], 0.25, 0.55);
    let dark = p.mat([0.08, 0.08, 0.09], 0.4, 0.5);
    let steel = p.mat([0.65, 0.66, 0.68], 0.9, 0.3);
    let black = p.mat([0.03, 0.03, 0.03], 0.2, 0.4);
    let meter = p.glow([1.0, 0.92, 0.7], 0.9);
    let needle = p.mat([0.7, 0.1, 0.08], 0.2, 0.5);
    let red = p.glow([1.0, 0.12, 0.08], 3.0);
    let amber = p.glow([1.0, 0.6, 0.1], 3.0);
    let green = p.glow([0.3, 1.0, 0.3], 2.5);
    let tc = crate::modules::trim(Kind::Jammer, mk);
    let stripe = p.mat(tc, 0.3, 0.5);
    let units = mk as usize;
    let (w, d, uh) = (1.5f32, 0.9f32, 0.42f32);
    let base = -0.8;
    let top = base + uh * units as f32 + 0.06;
    // the frame: posts at the corners, a plate under and over
    p.add(Cuboid::new(w + 0.12, 0.05, d + 0.1), &frame, Transform::from_xyz(0.0, base - 0.02, 0.0));
    p.add(Cuboid::new(w + 0.12, 0.05, d + 0.1), &frame, Transform::from_xyz(0.0, top, 0.0));
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        p.add(Cuboid::new(0.06, top - base, 0.06), &frame, Transform::from_xyz(x * (w * 0.5 + 0.03), (top + base) * 0.5, z * (d * 0.5)));
    }
    let fz = d * 0.5 + 0.02;
    for u in 0..units {
        let y = base + uh * (u as f32 + 0.5) + 0.02;
        // the unit's box, its front panel, the rack ears with two screws
        p.add(Cuboid::new(w - 0.04, uh - 0.04, d - 0.05), &dark, Transform::from_xyz(0.0, y, 0.0));
        p.add(Cuboid::new(w, uh - 0.03, 0.03), &panel, Transform::from_xyz(0.0, y, fz));
        for sx in [-1.0f32, 1.0] {
            p.add(Cuboid::new(0.1, uh - 0.03, 0.03), &panel, Transform::from_xyz(sx * (w * 0.5 + 0.06), y, fz));
            for sy in [-1.0f32, 1.0] {
                p.add(Cylinder::new(0.018, 0.02), &steel, Transform::from_xyz(sx * (w * 0.5 + 0.06), y + sy * (uh * 0.3), fz + 0.02).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
            }
            // (a handle each side)
            p.rod(Vec3::new(sx * (w * 0.5 - 0.04), y - uh * 0.3, fz + 0.08), Vec3::new(sx * (w * 0.5 - 0.04), y + uh * 0.3, fz + 0.08), 0.015, &steel);
        }
        let knob = |p: &mut Parts, x: f32, yy: f32, r: f32| {
            p.add(Cylinder::new(r, 0.06), &black, Transform::from_xyz(x, yy, fz + 0.04).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
            p.add(Cuboid::new(0.008, r * 0.8, 0.01), &steel, Transform::from_xyz(x, yy + r * 0.4, fz + 0.075));
        };
        match u {
            0 => {
                // two meters, lit, a needle each
                for (k, x) in [-0.5f32, -0.15].iter().enumerate() {
                    p.add(Cuboid::new(0.3, 0.2, 0.02), &dark, Transform::from_xyz(*x, y + 0.04, fz + 0.012));
                    p.add(Cuboid::new(0.26, 0.16, 0.01), &meter, Transform::from_xyz(*x, y + 0.04, fz + 0.022));
                    let a = if k == 0 { 0.4 } else { -0.2 };
                    p.add(Cuboid::new(0.006, 0.13, 0.006), &needle, Transform::from_xyz(*x, y + 0.0, fz + 0.03).with_rotation(Quat::from_rotation_z(a)).mul_transform(Transform::from_xyz(0.0, 0.06, 0.0)));
                }
                // the LED bar graph
                for k in 0..10 {
                    let m = if k >= 8 { &red } else if k >= 6 { &amber } else { &green };
                    p.add(Cuboid::new(0.025, 0.04, 0.01), m, Transform::from_xyz(0.1 + k as f32 * 0.035, y + 0.1, fz + 0.02));
                }
                knob(p, 0.2, y - 0.06, 0.05);
                knob(p, 0.38, y - 0.06, 0.05);
                // toggles
                for k in 0..4 {
                    let x = 0.5 + (k % 2) as f32 * 0.1;
                    let yy = y + if k < 2 { 0.08 } else { -0.06 };
                    p.add(Cylinder::new(0.02, 0.02), &steel, Transform::from_xyz(x, yy, fz + 0.02).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
                    p.rod(Vec3::new(x, yy, fz + 0.025), Vec3::new(x, yy + 0.03, fz + 0.08), 0.008, &steel);
                }
                p.add(Cuboid::new(0.02, 0.02, 0.01), &red, Transform::from_xyz(-0.68, y + 0.12, fz + 0.02));
            }
            1 => {
                // the frequency readout, buttons, the tuning dial
                p.add(Cuboid::new(0.5, 0.12, 0.02), &black, Transform::from_xyz(-0.35, y + 0.05, fz + 0.012));
                for k in 0..6 {
                    p.add(Cuboid::new(0.05, 0.07, 0.01), &red, Transform::from_xyz(-0.55 + k as f32 * 0.075, y + 0.05, fz + 0.024));
                }
                for k in 0..6 {
                    p.add(Cuboid::new(0.07, 0.05, 0.04), &panel, Transform::from_xyz(-0.55 + k as f32 * 0.085, y - 0.1, fz + 0.03));
                }
                knob(p, 0.35, y, 0.12);
                p.add(Torus::new(0.13, 0.15), &steel, Transform::from_xyz(0.35, y, fz + 0.02).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
                p.add(Cuboid::new(0.02, 0.02, 0.01), &green, Transform::from_xyz(0.6, y + 0.1, fz + 0.02));
            }
            _ => {
                // the vent, more knobs, a key switch
                for k in 0..7 {
                    p.add(Cuboid::new(0.5, 0.018, 0.01), &black, Transform::from_xyz(-0.35, y - 0.12 + k as f32 * 0.04, fz + 0.018));
                }
                for k in 0..3 {
                    knob(p, 0.15 + k as f32 * 0.17, y + 0.02, 0.055);
                }
                p.add(Cylinder::new(0.04, 0.03), &steel, Transform::from_xyz(0.62, y - 0.1, fz + 0.02).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
                p.add(Cuboid::new(0.012, 0.04, 0.01), &black, Transform::from_xyz(0.62, y - 0.1, fz + 0.04));
            }
        }
        // the mark's stripe along the unit's foot
        p.add(Cuboid::new(w * 0.95, 0.015, 0.01), &stripe, Transform::from_xyz(0.0, y - uh * 0.42, fz + 0.02));
    }
    // antennas on top, each on its foot, coax down the back
    let n = 1 + mk as usize;
    for k in 0..n {
        let x = -w * 0.4 + w * 0.8 * k as f32 / (n - 1).max(1) as f32;
        let foot = Vec3::new(x, top + 0.04, -d * 0.25);
        p.add(Cylinder::new(0.05, 0.08), &black, Transform::from_translation(foot));
        let lean = Vec3::new(x * 0.12, 1.0, -0.15).normalize();
        p.rod(foot, foot + lean * (0.8 + 0.15 * (k % 2) as f32), 0.012, &steel);
        p.rod(foot - Vec3::Y * 0.02, Vec3::new(x, base + 0.2, -d * 0.5 - 0.06), 0.02, &black);
    }
    1.3
}

/// The fuel pump, like a filling station's pump: a tall red cabinet on
/// a steel base frame, a grey cap over it with a lit sign; on its front a
/// window with two dials and a lit readout, buttons under it, a label
/// plate low down; the nozzle in its holster on the side, the hose
/// hanging in a loop down to the base; a red gas bottle strapped up its
/// other side, its valve on top; pipes out at its foot.
fn fuel_pump(p: &mut Parts) -> f32 {
    let red = p.mat([0.62, 0.1, 0.08], 0.25, 0.5);
    let grey = p.mat([0.32, 0.33, 0.35], 0.5, 0.5);
    let dark = p.mat([0.08, 0.08, 0.09], 0.4, 0.5);
    let steel = p.mat([0.62, 0.63, 0.66], 0.9, 0.3);
    let white = p.mat([0.88, 0.88, 0.85], 0.05, 0.6);
    let glass = p.materials.add(StandardMaterial { base_color: Color::srgb(0.03, 0.04, 0.05), perceptual_roughness: 0.05, reflectance: 0.9, ..default() });
    let lit = p.glow([1.0, 0.95, 0.85], 1.2);
    let digits = p.glow([0.4, 1.0, 0.5], 2.5);
    let sign = p.glow([1.0, 0.25, 0.15], 1.5);
    let (w, d, h) = (0.62f32, 0.5f32, 1.45f32);
    let y0 = -0.85;
    // the base frame, feet at its corners
    p.add(Cuboid::new(w + 0.16, 0.1, d + 0.16), &grey, Transform::from_xyz(0.0, y0 + 0.05, 0.0));
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        p.add(Cuboid::new(0.08, 0.04, 0.08), &dark, Transform::from_xyz(x * (w * 0.5 + 0.04), y0 - 0.01, z * (d * 0.5 + 0.04)));
    }
    // the cabinet, the panel seams, the cap with its sign
    let yc = y0 + 0.1 + h * 0.5;
    p.add(Cuboid::new(w, h, d), &red, Transform::from_xyz(0.0, yc, 0.0));
    for y in [y0 + 0.45, y0 + 1.1] {
        p.add(Cuboid::new(w + 0.005, 0.012, d + 0.005), &dark, Transform::from_xyz(0.0, y, 0.0));
    }
    let ytop = y0 + 0.1 + h;
    p.add(Cuboid::new(w + 0.1, 0.24, d + 0.1), &grey, Transform::from_xyz(0.0, ytop + 0.12, 0.0));
    p.add(Cuboid::new(w * 0.8, 0.12, 0.01), &sign, Transform::from_xyz(0.0, ytop + 0.12, d * 0.5 + 0.051));
    p.add(Cuboid::new(w + 0.14, 0.03, d + 0.14), &dark, Transform::from_xyz(0.0, ytop + 0.255, 0.0));
    // the window: two dials, a lit readout, buttons
    let fz = d * 0.5;
    let yw = y0 + 1.15;
    p.add(Cuboid::new(w * 0.82, 0.42, 0.02), &grey, Transform::from_xyz(0.0, yw, fz + 0.01));
    p.add(Cuboid::new(w * 0.74, 0.34, 0.01), &glass, Transform::from_xyz(0.0, yw, fz + 0.022));
    for x in [-0.13f32, 0.13] {
        p.add(Cylinder::new(0.075, 0.01), &lit, Transform::from_xyz(x, yw + 0.06, fz + 0.026).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
        p.add(Cuboid::new(0.005, 0.06, 0.004), &dark, Transform::from_xyz(x + 0.01, yw + 0.08, fz + 0.033).with_rotation(Quat::from_rotation_z(-0.6)));
    }
    p.add(Cuboid::new(0.3, 0.06, 0.008), &dark, Transform::from_xyz(0.0, yw - 0.1, fz + 0.028));
    for k in 0..5 {
        p.add(Cuboid::new(0.04, 0.04, 0.006), &digits, Transform::from_xyz(-0.1 + k as f32 * 0.05, yw - 0.1, fz + 0.033));
    }
    for k in 0..4 {
        p.add(Cuboid::new(0.06, 0.04, 0.03), &dark, Transform::from_xyz(-0.15 + k as f32 * 0.1, yw - 0.3, fz + 0.015));
    }
    // the label plate low down, lines of print on it
    p.add(Cuboid::new(w * 0.6, 0.22, 0.01), &white, Transform::from_xyz(0.0, y0 + 0.32, fz + 0.005));
    for k in 0..5 {
        p.add(Cuboid::new(w * (0.5 - 0.06 * (k % 2) as f32), 0.012, 0.004), &dark, Transform::from_xyz(0.0, y0 + 0.4 - k as f32 * 0.035, fz + 0.012));
    }
    // the holster on the right side, the nozzle in it, the hose looping
    // down to the base and back up into the cabinet
    let sx = w * 0.5;
    p.add(Cuboid::new(0.1, 0.25, 0.18), &grey, Transform::from_xyz(sx + 0.05, yw - 0.05, 0.05));
    p.add(Cuboid::new(0.08, 0.22, 0.07), &dark, Transform::from_xyz(sx + 0.13, yw - 0.02, 0.05));
    p.rod(Vec3::new(sx + 0.13, yw + 0.06, 0.05), Vec3::new(sx + 0.13, yw + 0.06, 0.25), 0.025, &steel);
    let hose: Vec<Vec3> = (0..=10).map(|k| {
        let u = k as f32 / 10.0;
        let a = u * std::f32::consts::PI;
        Vec3::new(sx + 0.15 + 0.08 * a.sin(), yw - 0.13 - 0.75 * a.sin(), 0.05 - 0.25 * u)
    }).collect();
    for seg in hose.windows(2) {
        p.rod(seg[0], seg[1], 0.03, &dark);
    }
    // the gas bottle up the left side, strapped, its valve on top
    let bx = -sx - 0.14;
    p.add(Capsule3d::new(0.12, 0.75), &red, Transform::from_xyz(bx, y0 + 0.65, 0.0));
    for y in [y0 + 0.45, y0 + 0.85] {
        p.add(Torus::new(0.12, 0.135), &dark, Transform::from_xyz(bx, y, 0.0));
    }
    p.add(Cylinder::new(0.04, 0.08), &steel, Transform::from_xyz(bx, y0 + 1.18, 0.0));
    p.add(Cylinder::new(0.06, 0.015), &dark, Transform::from_xyz(bx, y0 + 1.23, 0.0));
    p.rod(Vec3::new(bx, y0 + 1.2, 0.0), Vec3::new(-sx, y0 + 1.25, 0.0), 0.015, &steel);
    // pipes out at its foot
    for z in [-0.12f32, 0.12] {
        p.rod(Vec3::new(z, y0 + 0.18, -d * 0.5), Vec3::new(z, y0 + 0.18, -d * 0.5 - 0.25), 0.035, &steel);
    }
    1.15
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

/// The targeting computer: a late-1980s PC (`pc`), its green screen a
/// sight.
fn targeting(p: &mut Parts) -> f32 {
    pc(p, false, 1)
}

/// The navigation computer: a late-1980s PC (`pc`), its amber screen a
/// course plotted round a world.
fn autopilot(p: &mut Parts, mk: u8) -> f32 {
    pc(p, true, mk)
}

/// A ship's computer as a late-1980s PC, front +Z, in beige: the desktop
/// case, its front bezel with two 5.25" drives (slots, latches, busy
/// lamps) and a 3.5" one, a badge, a key lock, the turbo button and the
/// lamps (power, turbo, disk) with a red MHz readout, vent slots, rubber
/// feet; on it the CRT monitor on a swivel foot, its deep back tapering,
/// vents in it, its screen sunk in the bezel (green phosphor, a sight,
/// for the targeting computer; amber, a course plot, for the navigation
/// computer), the power button, a lamp and knobs under it; in front the
/// keyboard, its rows of keys, function keys across its top, a number pad
/// and three lamps, on its coiled cable; for the navigation computer a
/// mouse; a Mk2's modem beside the case, its lamps in a row.
fn pc(p: &mut Parts, nav: bool, mk: u8) -> f32 {
    let beige = p.mat([0.78, 0.74, 0.64], 0.05, 0.6);
    let bezel = p.mat([0.7, 0.66, 0.56], 0.05, 0.6);
    let keys = p.mat([0.82, 0.79, 0.7], 0.05, 0.55);
    let greyk = p.mat([0.52, 0.5, 0.46], 0.05, 0.55);
    let dark = p.mat([0.08, 0.08, 0.09], 0.3, 0.5);
    let black = p.mat([0.03, 0.03, 0.03], 0.2, 0.5);
    let steel = p.mat([0.6, 0.6, 0.62], 0.85, 0.35);
    let glass = p.materials.add(StandardMaterial { base_color: Color::srgb(0.02, 0.03, 0.03), perceptual_roughness: 0.05, reflectance: 0.9, ..default() });
    let pcol = if nav { [1.0, 0.62, 0.12] } else { [0.35, 1.0, 0.4] };
    let phos = p.glow(pcol, 2.5);
    let faint = p.glow(pcol, 0.7);
    let red = p.glow([1.0, 0.1, 0.06], 3.0);
    let green = p.glow([0.3, 1.0, 0.3], 2.5);
    let amber = p.glow([1.0, 0.6, 0.1], 2.5);
    let rainbow = [[0.2, 0.6, 0.25], [0.9, 0.8, 0.2], [0.9, 0.45, 0.1], [0.75, 0.15, 0.15], [0.45, 0.25, 0.6], [0.2, 0.4, 0.75]];
    let face = Quat::from_rotation_x(FRAC_PI_2);

    // ---- the case
    let (cw, ch, cd) = (1.5f32, 0.36f32, 1.05f32);
    let cy = -0.68;
    let fz = cd * 0.5;
    p.add(Cuboid::new(cw, ch, cd), &beige, Transform::from_xyz(0.0, cy, 0.0));
    p.add(Cuboid::new(cw - 0.02, ch - 0.02, 0.04), &bezel, Transform::from_xyz(0.0, cy, fz + 0.01));
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        p.add(Cylinder::new(0.04, 0.03), &black, Transform::from_xyz(x * (cw * 0.5 - 0.08), cy - ch * 0.5 - 0.015, z * (cd * 0.5 - 0.08)));
    }
    // (seams down its sides, where the lid comes off)
    for sx in [-1.0f32, 1.0] {
        p.add(Cuboid::new(0.005, 0.008, cd - 0.04), &dark, Transform::from_xyz(sx * (cw * 0.5 + 0.001), cy + ch * 0.3, 0.0));
    }
    // the drives, at the right: two 5.25", a 3.5" under them
    let dx = 0.38;
    for (k, y) in [cy + 0.1, cy - 0.01].iter().enumerate() {
        p.add(Cuboid::new(0.6, 0.095, 0.01), &bezel, Transform::from_xyz(dx, *y, fz + 0.035));
        p.add(Cuboid::new(0.5, 0.012, 0.01), &black, Transform::from_xyz(dx - 0.02, *y + 0.005, fz + 0.042));
        p.add(Cuboid::new(0.06, 0.035, 0.03), &greyk, Transform::from_xyz(dx + 0.24, *y - 0.015, fz + 0.045));
        p.add(Cuboid::new(0.025, 0.012, 0.01), if k == 0 { &red } else { &green }, Transform::from_xyz(dx - 0.24, *y - 0.03, fz + 0.042));
    }
    p.add(Cuboid::new(0.34, 0.06, 0.01), &dark, Transform::from_xyz(dx + 0.1, cy - 0.11, fz + 0.035));
    p.add(Cuboid::new(0.2, 0.008, 0.01), &black, Transform::from_xyz(dx + 0.08, cy - 0.105, fz + 0.042));
    p.add(Cuboid::new(0.04, 0.02, 0.02), &greyk, Transform::from_xyz(dx + 0.22, cy - 0.125, fz + 0.042));
    // the badge, its rainbow stripes; the key lock; turbo and the lamps;
    // the MHz readout
    let bx = -0.5;
    p.add(Cuboid::new(0.22, 0.07, 0.01), &dark, Transform::from_xyz(bx, cy + 0.11, fz + 0.035));
    for (k, c) in rainbow.iter().enumerate() {
        let m = p.mat(*c, 0.1, 0.5);
        p.add(Cuboid::new(0.025, 0.05, 0.006), &m, Transform::from_xyz(bx - 0.08 + k as f32 * 0.03, cy + 0.11, fz + 0.042));
    }
    p.add(Cylinder::new(0.025, 0.03), &steel, Transform::from_xyz(bx - 0.08, cy - 0.02, fz + 0.04).with_rotation(face));
    p.add(Cuboid::new(0.006, 0.02, 0.01), &black, Transform::from_xyz(bx - 0.08, cy - 0.02, fz + 0.056));
    p.add(Cuboid::new(0.06, 0.035, 0.03), &greyk, Transform::from_xyz(bx + 0.02, cy - 0.02, fz + 0.045));
    for (k, m) in [&green, &amber, &red].iter().enumerate() {
        p.add(Cuboid::new(0.018, 0.012, 0.01), m, Transform::from_xyz(bx + 0.1 + k as f32 * 0.035, cy - 0.01, fz + 0.042));
    }
    p.add(Cuboid::new(0.09, 0.05, 0.01), &black, Transform::from_xyz(bx + 0.06, cy - 0.09, fz + 0.035));
    for k in 0..2 {
        p.add(Cuboid::new(0.028, 0.035, 0.006), &red, Transform::from_xyz(bx + 0.04 + k as f32 * 0.035, cy - 0.09, fz + 0.042));
    }
    // vent slots at its lower left, and the big power switch on its side
    for k in 0..8 {
        p.add(Cuboid::new(0.012, 0.06, 0.01), &black, Transform::from_xyz(-0.68 + k as f32 * 0.025, cy - 0.1, fz + 0.035));
    }
    p.add(Cuboid::new(0.03, 0.08, 0.12), &black, Transform::from_xyz(cw * 0.5 + 0.015, cy, cd * 0.3));
    p.add(Cuboid::new(0.02, 0.05, 0.05), &red, Transform::from_xyz(cw * 0.5 + 0.03, cy, cd * 0.3 + 0.02));

    // ---- the monitor on its swivel foot
    let my = cy + ch * 0.5;
    p.add(Cylinder::new(0.32, 0.04), &bezel, Transform::from_xyz(0.0, my + 0.02, -0.05));
    p.add(Cylinder::new(0.15, 0.08), &beige, Transform::from_xyz(0.0, my + 0.08, -0.05));
    let (mw, mh) = (1.05f32, 0.8f32);
    let mc = Vec3::new(0.0, my + 0.12 + mh * 0.5, 0.12);
    p.add(Cuboid::new(mw, mh, 0.16), &beige, Transform::from_translation(mc));
    // (its back, tapering: a four-sided frustum, squared up)
    let back = Quat::from_rotation_y(std::f32::consts::PI) * Quat::from_rotation_z(std::f32::consts::FRAC_PI_4);
    let r0 = mw * 0.5 * std::f32::consts::SQRT_2 * 0.92;
    p.add(crate::ship_model::lathe(&[(r0, 0.0), (r0 * 0.55, 0.62), (0.0, 0.62)], 4), &beige, Transform::from_translation(mc - Vec3::Z * 0.08).with_rotation(back).with_scale(Vec3::new(1.0, mh / mw, 1.0)));
    for k in 0..6 {
        p.add(Cuboid::new(0.35, 0.012, 0.01), &black, Transform::from_xyz(0.0, mc.y + 0.2, mc.z - 0.3 - k as f32 * 0.05).with_rotation(Quat::from_rotation_x(-0.35)));
    }
    // the screen, sunk in the bezel, slightly curved (a shallow dome)
    let (sw, sh) = (mw * 0.78, mh * 0.72);
    let sc = Vec3::new(-0.03, mc.y + 0.04, mc.z + 0.08);
    p.add(Cuboid::new(sw + 0.06, sh + 0.06, 0.02), &dark, Transform::from_translation(sc + Vec3::Z * 0.002));
    p.add(Sphere::new(1.0).mesh().uv(24, 12), &glass, Transform::from_translation(sc - Vec3::Z * 0.0).with_scale(Vec3::new(sw * 0.5, sh * 0.5, 0.03)));
    let on = |x: f32, y: f32| Transform::from_translation(sc + Vec3::new(x, y, 0.032));
    if nav {
        // a faint grid, the world, its orbit, the ship, the course out,
        // and lines of print down the left
        for k in 0..5 {
            p.add(Cuboid::new(0.004, sh * 0.8, 0.004), &faint, on(-0.15 + k as f32 * 0.1, 0.0));
        }
        p.add(Sphere::new(0.05).mesh().uv(12, 6), &phos, on(0.05, -0.02).with_scale(Vec3::new(1.0, 1.0, 0.1)));
        p.add(Torus::new(0.15, 0.158), &phos, on(0.05, -0.02).with_rotation(face).with_scale(Vec3::new(1.3, 1.0, 0.8)));
        p.add(Cuboid::new(0.025, 0.025, 0.004), &phos, on(0.24, 0.06));
        for k in 0..6 {
            p.add(Cuboid::new(0.08 + 0.04 * ((k * 5) % 3) as f32, 0.014, 0.004), &faint, on(-0.3 + 0.03, 0.2 - k as f32 * 0.035));
        }
    } else {
        p.add(Cuboid::new(sw * 0.8, 0.005, 0.004), &phos, on(0.0, 0.0));
        p.add(Cuboid::new(0.005, sh * 0.8, 0.004), &phos, on(0.0, 0.0));
        p.add(Torus::new(0.12, 0.128), &phos, on(0.0, 0.0).with_rotation(face));
        for (w, h, x, y) in [(0.08, 0.005, 0.0, 0.04), (0.08, 0.005, 0.0, -0.04), (0.005, 0.08, 0.04, 0.0), (0.005, 0.08, -0.04, 0.0)] {
            p.add(Cuboid::new(w, h, 0.004), &phos, on(0.17 + x, 0.1 + y));
        }
        for k in 0..4 {
            p.add(Cuboid::new(0.06 + 0.05 * ((k * 7) % 3) as f32, 0.014, 0.004), &faint, on(-0.26, -0.12 - k as f32 * 0.03));
        }
    }
    // under the screen: the power button, a lamp, two knobs, the badge
    let uy = mc.y - mh * 0.5 + 0.06;
    p.add(Cuboid::new(0.07, 0.04, 0.03), &greyk, Transform::from_xyz(mw * 0.38, uy, mc.z + 0.09));
    p.add(Cuboid::new(0.02, 0.012, 0.01), &green, Transform::from_xyz(mw * 0.28, uy, mc.z + 0.082));
    for k in 0..2 {
        p.add(Cylinder::new(0.022, 0.03), &greyk, Transform::from_xyz(mw * 0.12 + k as f32 * 0.07, uy, mc.z + 0.09).with_rotation(face));
    }
    p.add(Cuboid::new(0.16, 0.03, 0.006), &dark, Transform::from_xyz(-mw * 0.3, uy, mc.z + 0.082));

    // ---- the keyboard in front, tilted, its keys, pad and lamps
    let tilt = Quat::from_rotation_x(0.08);
    let kc = Vec3::new(0.0, cy - ch * 0.5 + 0.04, fz + 0.4);
    p.add(Cuboid::new(1.4, 0.06, 0.42), &beige, Transform::from_translation(kc).with_rotation(tilt));
    let key = |p: &mut Parts, m: &Handle<StandardMaterial>, x: f32, z: f32, w: f32| {
        p.add(Cuboid::new(w, 0.03, 0.052), m, Transform::from_translation(kc).with_rotation(tilt).mul_transform(Transform::from_xyz(x, 0.045, z)));
    };
    for k in 0..12 {
        key(p, &greyk, -0.62 + k as f32 * 0.066 + (k / 4) as f32 * 0.03, -0.16, 0.058);
    }
    for r in 0..4 {
        for k in 0..13 {
            key(p, &keys, -0.62 + k as f32 * 0.066 + (r as f32) * 0.015, -0.08 + r as f32 * 0.062, 0.058);
        }
    }
    key(p, &keys, -0.2, 0.17, 0.4);
    for r in 0..4 {
        for k in 0..4 {
            key(p, &greyk, 0.42 + k as f32 * 0.062, -0.08 + r as f32 * 0.062, 0.054);
        }
    }
    for (k, m) in [&green, &amber, &green].iter().enumerate() {
        p.add(Cuboid::new(0.02, 0.008, 0.012), m, Transform::from_translation(kc).with_rotation(tilt).mul_transform(Transform::from_xyz(0.45 + k as f32 * 0.06, 0.035, -0.16)));
    }
    // its coiled cable to the case
    for k in 0..6 {
        p.add(Torus::new(0.022, 0.03), &black, Transform::from_xyz(-0.5, cy - ch * 0.5 + 0.03, fz + 0.18 - k as f32 * 0.025).with_rotation(face));
    }
    // a mouse, for the navigation computer
    if nav {
        let m = Vec3::new(0.85, cy - ch * 0.5 + 0.03, fz + 0.4);
        p.add(Cuboid::new(0.12, 0.05, 0.2), &beige, Transform::from_translation(m));
        p.add(Cuboid::new(0.05, 0.015, 0.06), &greyk, Transform::from_translation(m + Vec3::new(-0.028, 0.03, -0.06)));
        p.add(Cuboid::new(0.05, 0.015, 0.06), &greyk, Transform::from_translation(m + Vec3::new(0.028, 0.03, -0.06)));
        p.rod(m - Vec3::Z * 0.1, Vec3::new(0.7, cy - ch * 0.5 + 0.02, fz + 0.02), 0.008, &black);
    }
    // a Mk2's modem beside the case, its lamps in a row
    if mk >= 2 {
        let m = Vec3::new(-cw * 0.5 - 0.3, cy - 0.12, 0.2);
        p.add(Cuboid::new(0.45, 0.1, 0.55), &beige, Transform::from_translation(m));
        for k in 0..7 {
            let l = if k % 3 == 0 { &red } else { &green };
            p.add(Cuboid::new(0.02, 0.012, 0.01), l, Transform::from_translation(m + Vec3::new(-0.15 + k as f32 * 0.05, 0.02, 0.28)));
        }
        p.rod(m + Vec3::new(0.0, 0.0, -0.28), Vec3::new(-cw * 0.5 + 0.1, cy, -cd * 0.5 - 0.02), 0.012, &black);
    }
    1.4
}

/// A jump drive, lying along X, in bronze inlaid with glowing cyan: at
/// its front (-X) a cluster of hexagonal field tubes round a core, each
/// tube's faces inlaid, its end ringed; behind it the drive's body, a
/// drum of bronze panels; a glowing ring band round its middle, its
/// pattern broken into segments; the body tapering behind it to a crown
/// of spikes at the back. A Mk1 eight tubes, a Mk2 twelve and a second
/// band, a Mk3 a ring of twelve round an inner six, a third band, and
/// longer spikes.
fn jump_drive(p: &mut Parts, mk: u8) -> f32 {
    let bronze = p.mat([0.62, 0.4, 0.17], 0.9, 0.38);
    let bronze2 = p.mat([0.48, 0.3, 0.12], 0.9, 0.45);
    let dark = p.mat([0.12, 0.09, 0.06], 0.6, 0.5);
    let cyan = p.glow([0.2, 0.85, 1.0], 3.0);
    let cyan_dim = p.glow([0.15, 0.6, 0.8], 1.2);
    let along = Quat::from_rotation_z(-FRAC_PI_2);
    let len = [2.2f32, 2.6, 3.0][(mk - 1) as usize];
    let r = 0.62;
    let x0 = -len * 0.5;
    // the tubes at the front: hexagonal, each with inlays down its faces
    // and a glowing ring round its end
    let rings: Vec<(usize, f32, f32)> = match mk {
        1 => vec![(8, 0.4, 0.16)],
        2 => vec![(12, 0.46, 0.13)],
        _ => vec![(12, 0.48, 0.12), (6, 0.22, 0.1)],
    };
    let tl = 0.9;
    for (n, rr, tr) in &rings {
        for k in 0..*n {
            let a = k as f32 / *n as f32 * TAU;
            let at = Vec3::new(x0 + tl * 0.5 - 0.1, a.cos() * rr, a.sin() * rr);
            p.add(Cylinder::new(*tr, tl).mesh().resolution(6), &bronze, Transform::from_translation(at).with_rotation(along * Quat::from_rotation_y(a)));
            p.add(Torus::new(*tr * 0.7, *tr * 0.95), &cyan, Transform::from_translation(at - Vec3::X * (tl * 0.5 + 0.01)).with_rotation(along));
            p.add(Cylinder::new(*tr * 0.55, 0.02).mesh().resolution(6), &dark, Transform::from_translation(at - Vec3::X * (tl * 0.5 + 0.005)).with_rotation(along));
            // (an inlay down its outer face, and a band round it)
            let out = Vec3::new(0.0, a.cos(), a.sin());
            p.add(Cuboid::new(tl * 0.7, 0.012, 0.03), &cyan_dim, Transform::from_translation(at + out * (*tr * 0.88)).with_rotation(Quat::from_rotation_x(a)));
            p.add(Cylinder::new(*tr * 1.04, 0.05).mesh().resolution(6), &bronze2, Transform::from_translation(at + Vec3::X * 0.12).with_rotation(along));
        }
    }
    // the core in the middle of them, dark, its face glowing
    p.add(Cylinder::new(0.12, tl).mesh().resolution(8), &dark, Transform::from_xyz(x0 + tl * 0.5 - 0.05, 0.0, 0.0).with_rotation(along));
    p.add(Cylinder::new(0.08, 0.02).mesh().resolution(8), &cyan, Transform::from_xyz(x0 - 0.01, 0.0, 0.0).with_rotation(along));
    // the body: a drum of panels behind the tubes, its seams, and the
    // ring bands round it
    let b0 = x0 + tl - 0.15;
    let b1 = x0 + len * 0.75;
    p.lathe(&[(r * 0.8, 0.0), (r, 0.08), (r, b1 - b0)], 32, &bronze, Vec3::new(b0, 0.0, 0.0), Vec3::X);
    for k in 0..16 {
        let a = k as f32 / 16.0 * TAU;
        p.add(Cuboid::new(b1 - b0 - 0.1, 0.01, 0.012), &dark, Transform::from_xyz((b0 + b1) * 0.5, a.cos() * (r + 0.002), a.sin() * (r + 0.002)).with_rotation(Quat::from_rotation_x(a)));
    }
    for k in 0..6 {
        let x = b0 + 0.15 + k as f32 * (b1 - b0 - 0.3) / 5.0;
        p.add(Torus::new(r - 0.01, r + 0.015), &bronze2, Transform::from_xyz(x, 0.0, 0.0).with_rotation(along));
    }
    let bands = mk as usize;
    for k in 0..bands {
        let x = b0 + (b1 - b0) * (k as f32 + 1.0) / (bands as f32 + 1.0);
        p.add(Torus::new(r + 0.02, r + 0.09), &dark, Transform::from_xyz(x, 0.0, 0.0).with_rotation(along));
        for s in 0..20 {
            let a = s as f32 / 20.0 * TAU;
            let m = if s % 3 == 0 { &cyan_dim } else { &cyan };
            p.add(Cuboid::new(0.1, 0.03, 0.12), m, Transform::from_xyz(x, a.cos() * (r + 0.1), a.sin() * (r + 0.1)).with_rotation(Quat::from_rotation_x(a)));
        }
    }
    // the taper behind, and the crown of spikes at the back
    let x2 = x0 + len;
    p.lathe(&[(r, 0.0), (r * 0.85, (x2 - b1) * 0.6), (r * 0.55, x2 - b1), (0.0, x2 - b1)], 32, &bronze2, Vec3::new(b1, 0.0, 0.0), Vec3::X);
    let spikes = 10 + 2 * mk as usize;
    let sl = 0.25 + 0.08 * mk as f32;
    for k in 0..spikes {
        let a = k as f32 / spikes as f32 * TAU;
        let at = Vec3::new(x2 - 0.05, a.cos() * r * 0.45, a.sin() * r * 0.45);
        let dir = Vec3::new(1.0, a.cos() * 0.5, a.sin() * 0.5).normalize();
        p.add(Cone { radius: 0.06, height: sl }, &bronze, Transform::from_translation(at + dir * sl * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, dir)));
    }
    p.add(Cone { radius: 0.14, height: sl * 1.3 }, &cyan_dim, Transform::from_translation(Vec3::new(x2 + sl * 0.5, 0.0, 0.0)).with_rotation(Quat::from_rotation_arc(Vec3::Y, Vec3::X)));
    [1.35, 1.55, 1.75][(mk - 1) as usize]
}
