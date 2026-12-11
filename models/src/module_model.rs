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
            let dish = p.commands.spawn((Transform::from_rotation(Quat::from_rotation_y(-2.75)), Visibility::Inherited)).id();
            p.commands.entity(p.root).add_child(dish);
            crate::ship_model::build_scanner(p.commands, dish, p.meshes, p.materials, m.mk, Vec3::NEG_X);
            1.6
        }
        Kind::Jammer => jammer(&mut p, m.mk),
        Kind::FuelTank => fuel_tank(&mut p, m.mk),
        Kind::Drone | Kind::MissileBay | Kind::Pds | Kind::Railgun => unreachable!(),
    }
}

/// The signal jammer: emitter discs round a finned core on a round
/// base, in dark weathered metal. Each disc a deep drum, its face
/// banded, a boss in its middle, held out on an arm from the core and
/// tilted up and out; between them the core's cooling fins; rod
/// antennas out past the discs on swivels. A Mk1 three discs, a Mk2
/// four, a Mk3 five and a whip up from the core's top; a band of the
/// mark's colour round the base.
fn jammer(p: &mut Parts, mk: u8) -> f32 {
    let metal = p.mat([0.16, 0.16, 0.17], 0.75, 0.5);
    let worn = p.mat([0.28, 0.28, 0.29], 0.7, 0.55);
    let dark = p.mat([0.06, 0.06, 0.07], 0.5, 0.55);
    let rust = p.mat([0.3, 0.17, 0.1], 0.4, 0.7);
    let steel = p.mat([0.55, 0.56, 0.58], 0.85, 0.35);
    let tc = crate::ship_model::TRIM;
    let stripe = p.mat(tc, 0.3, 0.5);
    let y0 = -0.75;
    // the base, dished, its band of the mark's colour, a hatch of vents
    p.lathe(&[(0.0, 0.0), (1.05, 0.0), (1.05, 0.06), (0.95, 0.12), (0.4, 0.14), (0.0, 0.14)], 48, &dark, Vec3::Y * y0, Vec3::Y);
    p.add(Torus::new(1.04, 1.07), &stripe, Transform::from_xyz(0.0, y0 + 0.04, 0.0));
    for k in 0..4 {
        p.add(Cuboid::new(0.2, 0.01, 0.02), &rust, Transform::from_xyz(0.6, y0 + 0.11, -0.2 + k as f32 * 0.04));
    }
    // the core: a post, fins all round it, a cap
    p.add(Cylinder::new(0.22, 0.9), &metal, Transform::from_xyz(0.0, y0 + 0.55, 0.0));
    for k in 0..16 {
        let a = k as f32 / 16.0 * TAU;
        p.add(Cuboid::new(0.2, 0.6, 0.025), &worn, Transform::from_xyz(a.cos() * 0.3, y0 + 0.55, a.sin() * 0.3).with_rotation(Quat::from_rotation_y(-a)));
    }
    p.add(Cylinder::new(0.3, 0.06), &dark, Transform::from_xyz(0.0, y0 + 1.02, 0.0));
    // the discs, out round it on arms, tilted up and out
    let n = mk as usize + 2;
    for k in 0..n {
        let a = (k as f32 + 0.25) / n as f32 * TAU;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let lift = 0.5 + 0.12 * (k % 2) as f32;
        let at = out * 0.62 + Vec3::Y * (y0 + lift);
        let facing = (out + Vec3::Y * 0.55).normalize();
        let q = Quat::from_rotation_arc(Vec3::Y, facing);
        // the arm from the core, a hinge at the disc's back
        p.rod(Vec3::Y * (y0 + 0.45), at - facing * 0.12, 0.045, &metal);
        p.add(Cylinder::new(0.07, 0.16), &steel, Transform::from_translation(at - facing * 0.12).with_rotation(q * Quat::from_rotation_z(FRAC_PI_2)));
        // the drum, its face's bands and boss, a rim
        p.add(Cylinder::new(0.42, 0.18).mesh().resolution(40), &metal, Transform::from_translation(at).with_rotation(q));
        p.add(Torus::new(0.4, 0.44), &worn, Transform::from_translation(at + facing * 0.09).with_rotation(q));
        for r in [0.3f32, 0.17] {
            p.add(Torus::new(r - 0.008, r + 0.008), &dark, Transform::from_translation(at + facing * 0.092).with_rotation(q));
        }
        p.add(Cylinder::new(0.06, 0.05), &worn, Transform::from_translation(at + facing * 0.11).with_rotation(q));
        // a rod antenna out past it, on a swivel
        let tip_dir = (out * 1.0 + Vec3::Y * 0.35 + Vec3::new(-a.sin(), 0.0, a.cos()) * 0.3).normalize();
        let root = at + Vec3::new(-a.sin(), 0.0, a.cos()) * 0.38;
        p.add(Sphere::new(0.04).mesh().uv(10, 6), &steel, Transform::from_translation(root));
        p.rod(root, root + tip_dir * 0.55, 0.018, &rust);
        p.add(Cylinder::new(0.03, 0.06), &dark, Transform::from_translation(root + tip_dir * 0.55).with_rotation(Quat::from_rotation_arc(Vec3::Y, tip_dir)));
    }
    if mk >= 3 {
        p.rod(Vec3::Y * (y0 + 1.04), Vec3::new(0.05, y0 + 1.9, 0.0), 0.012, &steel);
    }
    1.45
}

/// The fuel pump, in grey steel: a round plinth of segments, on it the
/// pump's dome (a sphere on a finned skirt, riveted, a band round its
/// middle, two slot vents), a second dome behind it, higher, and over
/// that a long capsule tank lying across, banded, with a handle loop on
/// top; at its side two upright canisters on a box, their caps domed, a
/// ribbed hose from them to the plinth.
fn fuel_pump(p: &mut Parts) -> f32 {
    let grey = p.mat([0.55, 0.56, 0.57], 0.6, 0.5);
    let light = p.mat([0.68, 0.69, 0.7], 0.5, 0.5);
    let dark = p.mat([0.2, 0.2, 0.22], 0.6, 0.5);
    let y0 = -0.85;
    // the plinth: a ring of segments, a raised middle
    p.lathe(&[(0.0, 0.0), (1.0, 0.0), (1.0, 0.1), (0.92, 0.14), (0.0, 0.14)], 48, &grey, Vec3::Y * y0, Vec3::Y);
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU;
        p.add(Cuboid::new(0.02, 0.1, 0.2), &dark, Transform::from_xyz(a.cos() * 0.97, y0 + 0.06, a.sin() * 0.97).with_rotation(Quat::from_rotation_y(-a)));
    }
    p.lathe(&[(0.0, 0.0), (0.62, 0.0), (0.62, 0.08), (0.0, 0.08)], 40, &light, Vec3::Y * (y0 + 0.14), Vec3::Y);
    // the front dome on its finned skirt
    let dome = |p: &mut Parts, c: Vec3, r: f32| {
        p.lathe(&[(r * 0.95, 0.0), (r * 0.75, r * 0.5), (0.0, r * 0.5)], 32, &dark, c - Vec3::Y * (r * 1.25), Vec3::Y);
        for k in 0..14 {
            let a = k as f32 / 14.0 * TAU;
            p.add(Cuboid::new(0.03, r * 0.4, r * 0.25), &grey, Transform::from_xyz(c.x + a.cos() * r * 0.78, c.y - r * 1.0, c.z + a.sin() * r * 0.78).with_rotation(Quat::from_rotation_y(-a)));
        }
        p.add(Sphere::new(r).mesh().uv(32, 16), &light, Transform::from_translation(c));
        p.add(Torus::new(r * 0.99, r * 1.04), &grey, Transform::from_translation(c));
        for k in 0..16 {
            let a = k as f32 / 16.0 * TAU;
            for h in [0.35f32, -0.35] {
                let rr = r * (1.0 - h * h).sqrt();
                p.add(Sphere::new(0.018).mesh().uv(6, 4), &dark, Transform::from_translation(c + Vec3::new(a.cos() * rr, h * r, a.sin() * rr)));
            }
        }
        for sx in [-0.3f32, 0.3] {
            p.add(Cuboid::new(0.05, 0.14, 0.02), &dark, Transform::from_translation(c + Vec3::new(sx * r, 0.35 * r, r * 0.88)).with_rotation(Quat::from_rotation_x(-0.4)));
        }
    };
    dome(p, Vec3::new(0.05, y0 + 0.75, 0.2), 0.42);
    dome(p, Vec3::new(-0.05, y0 + 1.05, -0.35), 0.34);
    // the capsule tank across the top, banded, its handle
    let t = Vec3::new(-0.05, y0 + 1.5, -0.4);
    p.add(Capsule3d::new(0.2, 0.9), &light, Transform::from_translation(t).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    for x in [-0.35f32, -0.12, 0.12, 0.35] {
        p.add(Torus::new(0.19, 0.22), &grey, Transform::from_translation(t + Vec3::X * x).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    }
    p.add(Cuboid::new(0.3, 0.25, 0.3), &grey, Transform::from_translation(t - Vec3::Y * 0.25));
    for x in [-0.12f32, 0.12] {
        p.rod(t + Vec3::new(x, 0.2, 0.0), t + Vec3::new(x, 0.38, 0.0), 0.03, &dark);
    }
    p.rod(t + Vec3::new(-0.12, 0.38, 0.0), t + Vec3::new(0.12, 0.38, 0.0), 0.03, &dark);
    // the canisters at the side on their box, and the hose
    let b = Vec3::new(0.75, y0 + 0.2, 0.25);
    p.add(Cuboid::new(0.4, 0.25, 0.3), &grey, Transform::from_translation(b));
    for (k, dz) in [-0.07f32, 0.12].iter().enumerate() {
        let c = b + Vec3::new(-0.05 + k as f32 * 0.12, 0.45, *dz);
        p.add(Cylinder::new(0.12, 0.5), &light, Transform::from_translation(c));
        p.add(Sphere::new(0.12).mesh().uv(16, 8), &light, Transform::from_translation(c + Vec3::Y * 0.25).with_scale(Vec3::new(1.0, 0.6, 1.0)));
        for h in [-0.15f32, 0.15] {
            p.add(Torus::new(0.115, 0.135), &grey, Transform::from_translation(c + Vec3::Y * h));
        }
    }
    let pts: Vec<Vec3> = (0..=12).map(|k| {
        let u = k as f32 / 12.0;
        let a = Vec3::new(0.55, y0 + 0.15, 0.25);
        let z = Vec3::new(0.35, y0 + 0.35, 0.45);
        a.lerp(z, u) + Vec3::Y * (0.15 * (u * std::f32::consts::PI).sin())
    }).collect();
    for (k, seg) in pts.windows(2).enumerate() {
        p.rod(seg[0], seg[1], 0.035, &dark);
        if k % 2 == 0 {
            p.add(Torus::new(0.03, 0.045), &grey, Transform::from_translation(seg[0]).with_rotation(Quat::from_rotation_arc(Vec3::Y, (seg[1] - seg[0]).normalize())));
        }
    }
    1.35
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
    let stripe = p.mat(crate::ship_model::TRIM, 0.2, 0.55);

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
    let stripe = p.mat(crate::ship_model::TRIM, 0.2, 0.55);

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

/// The targeting computer: a command console (`console`), its screens
/// a sight, a radar sweep and a scope.
fn targeting(p: &mut Parts) -> f32 {
    console(p)
}

/// The navigation computer: a pedestal console (`pedestal`), its screens
/// a course plot and its readouts.
fn autopilot(p: &mut Parts, mk: u8) -> f32 {
    pedestal(p, mk)
}

/// A screen: a frame of `frame` round a lit face `w` x `h`, at `at`
/// facing `q`'s +Z; its picture drawn by `draw` in the face's frame.
fn screen(p: &mut Parts, frame: &Handle<StandardMaterial>, lit: &Handle<StandardMaterial>, at: Vec3, q: Quat, w: f32, h: f32) -> Transform {
    let t = Transform::from_translation(at).with_rotation(q);
    p.add(Cuboid::new(w + 0.08, h + 0.08, 0.05), frame, t);
    p.add(Cuboid::new(w, h, 0.01), lit, t.mul_transform(Transform::from_xyz(0.0, 0.0, 0.026)));
    t.mul_transform(Transform::from_xyz(0.0, 0.0, 0.033))
}

/// A command console, front +Z (no stand: it sits on what it is fitted
/// to): a desk, black, between two raised wings
/// in hexagonal plating with a cyan light strip down each; on the desk a
/// keyboard on a lit pad, a dial panel, a yellow-traced circuit panel, a
/// row of switches, a trackball; over the back of the desk a wide screen
/// (a blue grid, a sight on it) between two screens angled in (a radar
/// sweep; a scope's rings), and a narrow one above.
fn console(p: &mut Parts) -> f32 {
    let steel = p.mat([0.62, 0.63, 0.66], 0.7, 0.4);
    let hexm = p.mat([0.5, 0.52, 0.56], 0.6, 0.45);
    let black = p.mat([0.05, 0.05, 0.06], 0.4, 0.4);
    let dark = p.mat([0.12, 0.12, 0.14], 0.5, 0.45);
    let yellow = p.glow([1.0, 0.85, 0.2], 1.2);
    let blue = p.glow([0.25, 0.55, 1.0], 1.4);
    let cyan = p.glow([0.3, 0.9, 1.0], 3.0);
    let line = p.glow([0.6, 0.9, 1.0], 3.5);
    let white = p.mat([0.85, 0.87, 0.9], 0.1, 0.5);
    let (w, d) = (1.8f32, 0.9f32);
    let y0 = -0.8;
    // the desk, black, and the wings either side with hex plating and a
    // cyan strip
    let dy = y0 + 0.53;
    p.add(Cuboid::new(w - 0.5, 0.06, d), &black, Transform::from_xyz(0.0, dy, 0.0));
    for sx in [-1.0f32, 1.0] {
        let wing = Transform::from_xyz(sx * (w * 0.5 - 0.12), dy + 0.2, 0.0).with_rotation(Quat::from_rotation_z(sx * 0.25));
        p.add(Cuboid::new(0.26, 0.42, d), &hexm, wing);
        for r in 0..3 {
            for k in 0..5 {
                let hz = -0.35 + k as f32 * 0.17 + (r % 2) as f32 * 0.085;
                if hz > 0.4 {
                    continue;
                }
                p.add(Cylinder::new(0.07, 0.01).mesh().resolution(6), &steel, wing.mul_transform(Transform::from_xyz(0.0, 0.212, hz).with_translation(Vec3::new(-0.08 + r as f32 * 0.08, 0.212, hz))));
            }
        }
        p.add(Cuboid::new(0.02, 0.3, 0.06), &cyan, wing.mul_transform(Transform::from_xyz(-sx * 0.135, 0.0, d * 0.5 - 0.06)));
    }
    // on the desk: the keyboard's lit pad and keys, the dial panel, the
    // circuit panel, switches, a trackball
    let on = |x: f32, z: f32| Vec3::new(x, dy + 0.035, z);
    p.add(Cuboid::new(0.5, 0.01, 0.28), &blue, Transform::from_translation(on(0.0, 0.18)));
    for r in 0..4 {
        for k in 0..10 {
            p.add(Cuboid::new(0.04, 0.012, 0.04), &white, Transform::from_translation(on(-0.21 + k as f32 * 0.047, 0.09 + r as f32 * 0.055) + Vec3::Y * 0.01));
        }
    }
    p.add(Cuboid::new(0.3, 0.02, 0.3), &steel, Transform::from_translation(on(-0.45, -0.05)));
    for (x, z) in [(-0.5f32, -0.1f32), (-0.4, -0.1), (-0.5, 0.02), (-0.4, 0.02)] {
        p.add(Cylinder::new(0.035, 0.03), &dark, Transform::from_translation(on(x, z) + Vec3::Y * 0.02));
    }
    p.add(Cuboid::new(0.28, 0.02, 0.24), &black, Transform::from_translation(on(0.45, -0.05)));
    for k in 0..6 {
        p.add(Cuboid::new(0.2 - 0.02 * (k % 3) as f32, 0.004, 0.008), &yellow, Transform::from_translation(on(0.45, -0.14 + k as f32 * 0.035) + Vec3::Y * 0.012));
    }
    for k in 0..8 {
        p.add(Cuboid::new(0.025, 0.03, 0.04), &dark, Transform::from_translation(on(-0.16 + k as f32 * 0.045, -0.12)));
    }
    p.add(Sphere::new(0.04).mesh().uv(12, 6), &white, Transform::from_translation(on(0.5, 0.25)));
    // the screens: the wide one in the middle, the two angled in at its
    // sides, a narrow one over it
    let back = -d * 0.5 + 0.05;
    let sy = dy + 0.55;
    let mid = screen(p, &black, &blue, Vec3::new(0.0, sy, back), Quat::from_rotation_x(-0.08), 0.9, 0.5);
    for k in 0..7 {
        p.add(Cuboid::new(0.004, 0.46, 0.002), &line, mid.mul_transform(Transform::from_xyz(-0.39 + k as f32 * 0.13, 0.0, 0.0)));
    }
    for k in 0..4 {
        p.add(Cuboid::new(0.86, 0.004, 0.002), &line, mid.mul_transform(Transform::from_xyz(0.0, -0.18 + k as f32 * 0.12, 0.0)));
    }
    p.add(Torus::new(0.08, 0.088), &cyan, mid.mul_transform(Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2))));
    for sx in [-1.0f32, 1.0] {
        let t = screen(p, &black, &blue, Vec3::new(sx * 0.68, sy - 0.02, back + 0.18), Quat::from_rotation_y(-sx * 0.55), 0.36, 0.48);
        if sx < 0.0 {
            p.add(Torus::new(0.13, 0.136), &line, t.mul_transform(Transform::from_rotation(Quat::from_rotation_x(FRAC_PI_2))));
            p.add(Cuboid::new(0.13, 0.006, 0.002), &cyan, t.mul_transform(Transform::from_rotation(Quat::from_rotation_z(0.7)).with_translation(Vec3::new(0.045, 0.045, 0.0))));
        } else {
            for r in [0.06f32, 0.1, 0.14] {
                p.add(Torus::new(r, r + 0.006), &line, t.mul_transform(Transform::from_xyz(0.0, -0.06, 0.0).with_rotation(Quat::from_rotation_x(FRAC_PI_2)).with_scale(Vec3::new(1.0, 1.0, 0.4))));
            }
        }
    }
    let top = screen(p, &black, &blue, Vec3::new(0.0, sy + 0.42, back - 0.02), Quat::from_rotation_x(0.15), 0.6, 0.16);
    for k in 0..5 {
        p.add(Cuboid::new(0.03, 0.03 + 0.02 * (k % 3) as f32, 0.002), &line, top.mul_transform(Transform::from_xyz(0.1 + k as f32 * 0.04, -0.03, 0.0)));
    }
    // the screens' posts
    p.add(Cuboid::new(0.08, 0.3, 0.06), &dark, Transform::from_xyz(0.0, dy + 0.18, back - 0.03));
    1.65
}

/// A pedestal console, front +Z (no stand: it sits on what it is fitted
/// to): a curved control desk, its face moulded with panels and
/// rows of keys and a lit strip, two small angled panels either side;
/// over it a big framed screen (a course plotted round a world), two
/// smaller ones on arms beside it angled in, cables looping from their
/// backs. A Mk2: a third small screen up on a mast, and a fourth.
fn pedestal(p: &mut Parts, mk: u8) -> f32 {
    let steel = p.mat([0.42, 0.44, 0.47], 0.7, 0.4);
    let panel = p.mat([0.3, 0.32, 0.36], 0.6, 0.45);
    let dark = p.mat([0.08, 0.08, 0.1], 0.5, 0.45);
    let frame = p.mat([0.55, 0.57, 0.6], 0.7, 0.35);
    let face = p.glow([0.75, 0.82, 0.85], 0.9);
    let trace = p.glow([0.3, 0.65, 1.0], 2.5);
    let amber = p.glow([1.0, 0.62, 0.15], 2.5);
    let y0 = -0.85;
    // the desk: a curved slab (a ring's sector), its face tilted to the
    // operator, panels and keys on it, a lit strip along its front
    let dy = y0 + 0.95;
    let n = 9;
    for k in 0..n {
        let a = -0.75 + 1.5 * k as f32 / (n - 1) as f32;
        let at = Vec3::new(a.sin() * 0.55, dy, a.cos() * 0.55 - 0.3);
        let q = Quat::from_rotation_y(a) * Quat::from_rotation_x(-0.5);
        p.add(Cuboid::new(0.19, 0.06, 0.4), &panel, Transform::from_translation(at).with_rotation(q));
        let t = Transform::from_translation(at).with_rotation(q);
        p.add(Cuboid::new(0.15, 0.01, 0.28), &dark, t.mul_transform(Transform::from_xyz(0.0, 0.032, -0.02)));
        if k % 2 == 0 {
            for r in 0..3 {
                p.add(Cuboid::new(0.12, 0.012, 0.03), &frame, t.mul_transform(Transform::from_xyz(0.0, 0.04, -0.1 + r as f32 * 0.07)));
            }
        } else {
            p.add(Cylinder::new(0.05, 0.012), &trace, t.mul_transform(Transform::from_xyz(0.0, 0.04, -0.05)));
            p.add(Cuboid::new(0.1, 0.012, 0.02), &amber, t.mul_transform(Transform::from_xyz(0.0, 0.04, 0.08)));
        }
        p.add(Cuboid::new(0.17, 0.02, 0.02), &trace, t.mul_transform(Transform::from_xyz(0.0, 0.0, 0.2)));
    }
    p.add(Cylinder::new(0.22, 0.12), &steel, Transform::from_xyz(0.0, dy - 0.08, -0.15));
    // the side panels, small, angled
    for sx in [-1.0f32, 1.0] {
        let t = Transform::from_xyz(sx * 0.75, dy - 0.02, 0.1).with_rotation(Quat::from_rotation_y(-sx * 0.9) * Quat::from_rotation_x(-0.6));
        p.add(Cuboid::new(0.22, 0.04, 0.16), &frame, t);
        p.add(Cuboid::new(0.18, 0.01, 0.12), &face, t.mul_transform(Transform::from_xyz(0.0, 0.022, 0.0)));
    }
    // the big screen over the desk, a course on it, and its arm
    let sy = dy + 0.55;
    p.add(Cuboid::new(0.08, 0.5, 0.08), &steel, Transform::from_xyz(0.0, dy + 0.2, -0.4));
    let big = screen(p, &frame, &face, Vec3::new(0.0, sy, -0.35), Quat::from_rotation_x(-0.15), 0.75, 0.5);
    p.add(Sphere::new(0.05).mesh().uv(12, 6), &amber, big.mul_transform(Transform::from_xyz(-0.08, 0.0, 0.0).with_scale(Vec3::new(1.0, 1.0, 0.1))));
    p.add(Torus::new(0.17, 0.177), &dark, big.mul_transform(Transform::from_xyz(-0.08, 0.0, 0.0).with_rotation(Quat::from_rotation_x(FRAC_PI_2)).with_scale(Vec3::new(1.35, 1.0, 0.8))));
    p.add(Cuboid::new(0.025, 0.025, 0.003), &amber, big.mul_transform(Transform::from_xyz(0.16, 0.1, 0.0)));
    for k in 0..4 {
        p.add(Cuboid::new(0.12, 0.01, 0.003), &dark, big.mul_transform(Transform::from_xyz(0.24, -0.08 - k as f32 * 0.03, 0.0)));
    }
    // the smaller ones on arms, angled in, cables from their backs
    let mut smalls = vec![(Vec3::new(-0.6, sy + 0.05, -0.15), 0.6f32), (Vec3::new(0.6, sy - 0.05, -0.15), -0.6)];
    if mk >= 2 {
        smalls.push((Vec3::new(0.45, sy + 0.42, -0.3), -0.3));
        smalls.push((Vec3::new(-0.75, sy - 0.25, 0.05), 0.9));
    }
    for (at, turn) in smalls {
        let t = screen(p, &frame, &face, at, Quat::from_rotation_y(turn) * Quat::from_rotation_x(-0.1), 0.32, 0.24);
        for k in 0..3 {
            p.add(Cuboid::new(0.2, 0.01, 0.003), &trace, t.mul_transform(Transform::from_xyz(0.0, 0.06 - k as f32 * 0.05, 0.0)));
        }
        p.rod(Vec3::new(at.x * 0.3, sy - 0.1, -0.38), at - Vec3::Z * 0.05, 0.02, &steel);
        // (a cable looping from its back down to the column)
        let back = at - Vec3::Z * 0.06;
        let pts: Vec<Vec3> = (0..=6).map(|k| {
            let u = k as f32 / 6.0;
            back.lerp(Vec3::new(0.0, dy - 0.2, -0.2), u) + Vec3::new(0.0, -0.25 * (u * std::f32::consts::PI).sin(), -0.1 * (u * std::f32::consts::PI).sin())
        }).collect();
        for seg in pts.windows(2) {
            p.rod(seg[0], seg[1], 0.012, &dark);
        }
    }
    1.2
}

/// A jump drive, lying along X: a glass field chamber, a long clear
/// cylinder with rings of cyan light glowing inside it, between two
/// black end caps, the front one with a glowing core in a ring; the
/// chamber held in a black cradle, two stands up from a looped tubular
/// frame with a cyan light strip along it, a box of lamps at its foot.
/// A Mk1 three rings, a Mk2 five and a longer chamber, a Mk3 seven,
/// longer still, and a second ring round its core.
fn jump_drive(p: &mut Parts, mk: u8) -> f32 {
    let black = p.mat([0.03, 0.035, 0.04], 0.6, 0.25);
    let dark = p.mat([0.08, 0.09, 0.1], 0.6, 0.35);
    let glass = p.materials.add(StandardMaterial { base_color: Color::srgba(0.6, 0.85, 0.9, 0.18), alpha_mode: AlphaMode::Blend, perceptual_roughness: 0.05, reflectance: 0.9, double_sided: true, cull_mode: None, ..default() });
    let cyan = p.glow([0.25, 0.9, 1.0], 4.0);
    let core = p.glow([0.8, 1.0, 1.0], 10.0);
    let along = Quat::from_rotation_z(-FRAC_PI_2);
    let len = [1.6f32, 1.9, 2.2][(mk - 1) as usize];
    let r = 0.5;
    let y = -0.05;
    let (x0, x1) = (-len * 0.5, len * 0.5);
    // the chamber, its glass, the rings of light inside
    p.add(Cylinder::new(r, len), &glass, Transform::from_xyz(0.0, y, 0.0).with_rotation(along));
    let n = 1 + 2 * mk as usize;
    for k in 0..n {
        let x = x0 + 0.2 + (len - 0.4) * k as f32 / (n - 1) as f32;
        p.add(Torus::new(r * 0.7, r * 0.76), &cyan, Transform::from_xyz(x, y, 0.0).with_rotation(along));
    }
    p.add(Cylinder::new(0.05, len - 0.1), &dark, Transform::from_xyz(0.0, y, 0.0).with_rotation(along));
    // the end caps, black; the front one's core in its ring(s)
    for (x, s) in [(x0, -1.0f32), (x1, 1.0)] {
        p.lathe(&[(r + 0.04, 0.0), (r + 0.06, 0.06), (r + 0.04, 0.2), (r * 0.6, 0.28), (0.0, 0.3)], 40, &black, Vec3::new(x - s * 0.04, y, 0.0), Vec3::X * s);
        p.add(Torus::new(r + 0.0, r + 0.03), &cyan, Transform::from_xyz(x + s * 0.02, y, 0.0).with_rotation(along));
    }
    let f = Vec3::new(x1 + 0.27, y, 0.0);
    p.add(Torus::new(0.17, 0.2), &cyan, Transform::from_translation(f).with_rotation(along));
    if mk >= 3 {
        p.add(Torus::new(0.26, 0.28), &cyan, Transform::from_translation(f - Vec3::X * 0.04).with_rotation(along));
    }
    p.add(Sphere::new(0.09).mesh().uv(16, 8), &core, Transform::from_translation(f + Vec3::X * 0.02).with_scale(Vec3::new(0.5, 1.0, 1.0)));
    // the cradle: two stands from the frame up to the chamber's ends
    let fy = -0.85;
    for x in [x0 + 0.15, x1 - 0.15] {
        p.add(Cuboid::new(0.14, 0.6, 0.5), &black, Transform::from_xyz(x, fy + 0.35, 0.0));
        p.add(Torus::new(r + 0.01, r + 0.09), &black, Transform::from_xyz(x, y, 0.0).with_rotation(along).with_scale(Vec3::new(1.0, 1.4, 1.0)));
    }
    // the looped frame round the foot, a light strip along it
    let (fw, fd) = (len * 0.5 + 0.3, 0.55f32);
    let loop_pts: Vec<Vec3> = (0..=24).map(|k| {
        let a = k as f32 / 24.0 * TAU;
        Vec3::new(a.cos() * fw, fy, a.sin() * fd)
    }).collect();
    for seg in loop_pts.windows(2) {
        p.rod(seg[0], seg[1], 0.06, &black);
        p.rod(seg[0] + Vec3::Y * 0.055, seg[1] + Vec3::Y * 0.055, 0.012, &cyan);
    }
    for x in [x0 + 0.15, x1 - 0.15] {
        p.add(Cuboid::new(0.14, 0.06, fd * 2.0), &black, Transform::from_xyz(x, fy, 0.0));
    }
    // the box of lamps at its foot
    p.add(Cuboid::new(0.3, 0.2, 0.25), &dark, Transform::from_xyz(x0 - 0.2, fy + 0.08, fd * 0.7));
    for k in 0..3 {
        p.add(Cuboid::new(0.04, 0.03, 0.01), &cyan, Transform::from_xyz(x0 - 0.28 + k as f32 * 0.07, fy + 0.12, fd * 0.7 + 0.13));
    }
    [1.45, 1.6, 1.75][(mk - 1) as usize]
}

