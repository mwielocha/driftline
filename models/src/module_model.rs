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
            let dish = p.commands.spawn((Transform::from_rotation(Quat::from_rotation_y(0.5 + std::f32::consts::PI)), Visibility::Inherited)).id();
            p.commands.entity(p.root).add_child(dish);
            crate::ship_model::build_scanner(p.commands, dish, p.meshes, p.materials, m.mk, Vec3::NEG_X, Vec3::NEG_Y);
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

/// The fuel pump: a round slate plinth of segments, yellow markers round
/// its edge; on it the pump's dome, painted orange (a sphere on a finned
/// steel skirt, riveted, a band round its middle, two slot vents), a
/// second, blue-grey, behind it, higher; at its side two red canisters on
/// a box, their caps domed, a black ribbed hose from them to the plinth.
fn fuel_pump(p: &mut Parts) -> f32 {
    let grey = p.mat([0.55, 0.56, 0.57], 0.7, 0.45);
    let light = p.mat([0.68, 0.69, 0.7], 0.5, 0.5);
    let dark = p.mat([0.08, 0.08, 0.09], 0.5, 0.5);
    let slate = p.mat([0.24, 0.27, 0.3], 0.5, 0.55);
    let orange = p.mat([0.78, 0.4, 0.12], 0.3, 0.5);
    let blue = p.mat([0.26, 0.4, 0.5], 0.4, 0.5);
    let red = p.mat([0.62, 0.12, 0.1], 0.3, 0.5);
    let yellow = p.mat([0.9, 0.7, 0.12], 0.2, 0.55);
    let y0 = -0.85;
    // the plinth: a ring of segments, a raised middle
    p.lathe(&[(0.0, 0.0), (1.0, 0.0), (1.0, 0.1), (0.92, 0.14), (0.0, 0.14)], 48, &slate, Vec3::Y * y0, Vec3::Y);
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU;
        p.add(Cuboid::new(0.02, 0.1, 0.2), if k % 2 == 0 { &yellow } else { &dark }, Transform::from_xyz(a.cos() * 0.995, y0 + 0.05, a.sin() * 0.995).with_rotation(Quat::from_rotation_y(-a)));
    }
    p.lathe(&[(0.0, 0.0), (0.62, 0.0), (0.62, 0.08), (0.0, 0.08)], 40, &light, Vec3::Y * (y0 + 0.14), Vec3::Y);
    // the front dome on its finned skirt
    let dome = |p: &mut Parts, c: Vec3, r: f32, paint: &Handle<StandardMaterial>| {
        p.lathe(&[(r * 0.95, 0.0), (r * 0.75, r * 0.5), (0.0, r * 0.5)], 32, &dark, c - Vec3::Y * (r * 1.25), Vec3::Y);
        for k in 0..14 {
            let a = k as f32 / 14.0 * TAU;
            p.add(Cuboid::new(0.03, r * 0.4, r * 0.25), &grey, Transform::from_xyz(c.x + a.cos() * r * 0.78, c.y - r * 1.0, c.z + a.sin() * r * 0.78).with_rotation(Quat::from_rotation_y(-a)));
        }
        p.add(Sphere::new(r).mesh().uv(32, 16), paint, Transform::from_translation(c));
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
    dome(p, Vec3::new(0.05, y0 + 0.75, 0.2), 0.42, &orange);
    dome(p, Vec3::new(-0.05, y0 + 1.05, -0.35), 0.34, &blue);
    // the canisters at the side on their box, and the hose
    let b = Vec3::new(0.75, y0 + 0.2, 0.25);
    p.add(Cuboid::new(0.4, 0.25, 0.3), &slate, Transform::from_translation(b));
    for (k, dz) in [-0.07f32, 0.12].iter().enumerate() {
        let c = b + Vec3::new(-0.05 + k as f32 * 0.12, 0.45, *dz);
        p.add(Cylinder::new(0.12, 0.5), &red, Transform::from_translation(c));
        p.add(Sphere::new(0.12).mesh().uv(16, 8), &red, Transform::from_translation(c + Vec3::Y * 0.25).with_scale(Vec3::new(1.0, 0.6, 1.0)));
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

/// The targeting computer: a wedge terminal (`wedge`), its green screen
/// a sight.
fn targeting(p: &mut Parts) -> f32 {
    wedge(p)
}

/// The navigation computer: a Mk1 a desk console (`desk`), twin green
/// screens; a Mk2 an industrial panel (`panel`), a big screen and two
/// small ones.
fn autopilot(p: &mut Parts, mk: u8) -> f32 {
    if mk >= 2 { panel(p) } else { desk(p) }
}

/// A screen: a frame of `frame` round a lit face `w` x `h`, at `at`
/// facing `q`'s +Z; the transform for drawing on its face.
fn screen(p: &mut Parts, frame: &Handle<StandardMaterial>, lit: &Handle<StandardMaterial>, at: Vec3, q: Quat, w: f32, h: f32) -> Transform {
    let t = Transform::from_translation(at).with_rotation(q);
    p.add(Cuboid::new(w + 0.08, h + 0.08, 0.05), frame, t);
    p.add(Cuboid::new(w, h, 0.01), lit, t.mul_transform(Transform::from_xyz(0.0, 0.0, 0.026)));
    t.mul_transform(Transform::from_xyz(0.0, 0.0, 0.033))
}

/// A wedge terminal, front +Z, in worn cream: a low deck in front, the
/// keyboard sunk in it and a small grey readout beside it; behind that a
/// step with a cartridge slot (a cartridge in it), a knob and a pad of
/// keys; and over it the screen's housing, its top sloping back, the
/// green screen sunk in a dark bezel (a sight on it), a badge with
/// lines of print beside it; thick black cables out of its back and
/// down its right side.
fn wedge(p: &mut Parts) -> f32 {
    let cream = p.mat([0.72, 0.7, 0.6], 0.15, 0.6);
    let worn = p.mat([0.6, 0.58, 0.5], 0.2, 0.65);
    let dark = p.mat([0.12, 0.12, 0.12], 0.4, 0.5);
    let black = p.mat([0.03, 0.03, 0.03], 0.3, 0.5);
    let keys = p.mat([0.18, 0.16, 0.14], 0.2, 0.6);
    let steel = p.mat([0.6, 0.6, 0.62], 0.85, 0.35);
    let lcd = p.glow([0.55, 0.6, 0.5], 0.5);
    let glass = p.materials.add(StandardMaterial { base_color: Color::srgb(0.03, 0.05, 0.04), perceptual_roughness: 0.05, reflectance: 0.9, ..default() });
    let phos = p.glow([0.45, 1.0, 0.5], 2.5);
    let faint = p.glow([0.3, 0.7, 0.35], 0.8);
    let fx = Quat::from_rotation_x(FRAC_PI_2);
    let (w, y0) = (1.4f32, -0.7f32);
    // the deck in front, its keyboard and readout
    p.add(Cuboid::new(w, 0.16, 0.6), &cream, Transform::from_xyz(0.0, y0, 0.45));
    p.add(Cuboid::new(w + 0.02, 0.06, 0.62), &worn, Transform::from_xyz(0.0, y0 - 0.08, 0.45));
    let deck = Transform::from_xyz(0.0, y0 + 0.08, 0.45).with_rotation(Quat::from_rotation_x(0.12));
    p.add(Cuboid::new(0.72, 0.02, 0.34), &dark, deck.mul_transform(Transform::from_xyz(-0.22, 0.0, 0.02)));
    for r in 0..4 {
        for k in 0..11 {
            p.add(Cuboid::new(0.05, 0.025, 0.05), &keys, deck.mul_transform(Transform::from_xyz(-0.5 + k as f32 * 0.057 + (r % 2) as f32 * 0.015, 0.02, -0.09 + r as f32 * 0.06)));
        }
    }
    p.add(Cuboid::new(0.3, 0.02, 0.22), &dark, deck.mul_transform(Transform::from_xyz(0.38, 0.0, 0.03)));
    p.add(Cuboid::new(0.26, 0.01, 0.18), &lcd, deck.mul_transform(Transform::from_xyz(0.38, 0.012, 0.03)));
    // the step: a slot with its cartridge, a knob, a pad of keys
    p.add(Cuboid::new(w, 0.3, 0.3), &cream, Transform::from_xyz(0.0, y0 + 0.15, 0.05));
    let sz = 0.205;
    p.add(Cuboid::new(0.5, 0.14, 0.02), &black, Transform::from_xyz(-0.3, y0 + 0.17, sz));
    p.add(Cuboid::new(0.42, 0.1, 0.12), &worn, Transform::from_xyz(-0.3, y0 + 0.17, sz + 0.03));
    p.add(Cuboid::new(0.2, 0.03, 0.005), &dark, Transform::from_xyz(-0.36, y0 + 0.19, sz + 0.093));
    for k in 0..4 {
        p.add(Cylinder::new(0.012, 0.11), &steel, Transform::from_xyz(-0.08 + k as f32 * 0.025, y0 + 0.17, sz + 0.03).with_rotation(fx));
    }
    p.add(Cylinder::new(0.06, 0.05), &black, Transform::from_xyz(0.12, y0 + 0.17, sz + 0.02).with_rotation(fx));
    p.add(Cylinder::new(0.075, 0.01), &steel, Transform::from_xyz(0.12, y0 + 0.17, sz + 0.005).with_rotation(fx));
    for r in 0..2 {
        for k in 0..3 {
            p.add(Cuboid::new(0.06, 0.05, 0.03), &black, Transform::from_xyz(0.34 + k as f32 * 0.08, y0 + 0.21 - r as f32 * 0.08, sz + 0.01));
        }
    }
    // the screen's housing: a block, its top sloping back, the bezel and
    // the screen
    p.add(Cuboid::new(w, 0.65, 0.75), &cream, Transform::from_xyz(0.0, y0 + 0.62, -0.25));
    p.add(Cuboid::new(w, 0.08, 0.62), &cream, Transform::from_xyz(0.0, y0 + 0.98, -0.32).with_rotation(Quat::from_rotation_x(0.25)));
    let fz = 0.13;
    p.add(Cuboid::new(0.84, 0.56, 0.03), &dark, Transform::from_xyz(-0.18, y0 + 0.64, fz + 0.01));
    p.add(Cuboid::new(0.7, 0.44, 0.02), &glass, Transform::from_xyz(-0.18, y0 + 0.64, fz + 0.02));
    let on = |x: f32, y: f32| Transform::from_xyz(-0.18 + x, y0 + 0.64 + y, fz + 0.033);
    p.add(Cuboid::new(0.5, 0.004, 0.004), &phos, on(0.0, 0.0));
    p.add(Cuboid::new(0.004, 0.34, 0.004), &phos, on(0.0, 0.0));
    p.add(Torus::new(0.1, 0.106), &phos, on(0.0, 0.0).with_rotation(fx));
    for k in 0..6 {
        p.add(Cuboid::new(0.004, 0.018, 0.004), &faint, on(0.0, -0.17 + k as f32 * 0.07));
    }
    p.add(Cuboid::new(0.025, 0.025, 0.004), &phos, on(0.17, 0.1));
    // the badge, its lines of print
    p.add(Cuboid::new(0.3, 0.45, 0.01), &worn, Transform::from_xyz(0.48, y0 + 0.64, fz + 0.005));
    for k in 0..6 {
        p.add(Cuboid::new(0.2 - 0.05 * (k % 2) as f32, 0.02, 0.004), &dark, Transform::from_xyz(0.48, y0 + 0.8 - k as f32 * 0.06, fz + 0.012));
    }
    // the cables, out of its back and down its right side
    for k in 0..3 {
        let x = 0.45 + k as f32 * 0.07;
        let pts = [Vec3::new(x, y0 + 0.9, -0.6), Vec3::new(x + 0.15, y0 + 0.95, -0.35), Vec3::new(w * 0.5 + 0.08 + k as f32 * 0.03, y0 + 0.7, -0.1), Vec3::new(w * 0.5 + 0.1 + k as f32 * 0.03, y0 - 0.05, 0.05)];
        for seg in pts.windows(2) {
            p.rod(seg[0], seg[1], 0.03, &black);
        }
    }
    1.35
}

/// A desk console, front +Z, in pale grey: a tall unit at its back, a
/// hood over two green screens side by side; in front of them the control
/// desk, its sloping face crowded with a lit pad of coloured keys,
/// sliders, switches, dials and a small scope; padded rests in brown at
/// its front edge either side; a keyboard on a tray pulled out under it;
/// at its left the ducts, big pipes bending down from the unit.
fn desk(p: &mut Parts) -> f32 {
    let grey = p.mat([0.7, 0.71, 0.72], 0.3, 0.5);
    let mid = p.mat([0.5, 0.51, 0.53], 0.4, 0.5);
    let dark = p.mat([0.12, 0.12, 0.13], 0.4, 0.5);
    let pad = p.mat([0.42, 0.18, 0.12], 0.0, 0.85);
    let white = p.mat([0.85, 0.85, 0.85], 0.1, 0.5);
    let glass = p.materials.add(StandardMaterial { base_color: Color::srgb(0.03, 0.05, 0.04), perceptual_roughness: 0.05, reflectance: 0.9, ..default() });
    let phos = p.glow([0.4, 1.0, 0.45], 2.2);
    let keycols = [[1.0, 0.85, 0.2], [1.0, 0.4, 0.15], [0.3, 0.7, 1.0], [0.9, 0.9, 0.85], [0.4, 1.0, 0.4]];
    let y0 = -0.6;
    // the tall unit at the back, its hood
    p.add(Cuboid::new(1.3, 1.05, 0.45), &grey, Transform::from_xyz(0.0, y0 + 0.62, -0.45));
    p.add(Cuboid::new(1.4, 0.08, 0.6), &grey, Transform::from_xyz(0.0, y0 + 1.15, -0.32));
    for sx in [-1.0f32, 1.0] {
        p.add(Cuboid::new(0.05, 0.45, 0.4), &mid, Transform::from_xyz(sx * 0.68, y0 + 0.92, -0.2));
    }
    // the two screens under the hood
    for sx in [-0.3f32, 0.3] {
        p.add(Cuboid::new(0.52, 0.38, 0.04), &dark, Transform::from_xyz(sx, y0 + 0.9, -0.2));
        p.add(Cuboid::new(0.44, 0.3, 0.02), &glass, Transform::from_xyz(sx, y0 + 0.9, -0.17));
        for k in 0..7 {
            p.add(Cuboid::new(0.08 + 0.12 * ((k * 3 + (sx > 0.0) as usize) % 4) as f32 / 3.0, 0.012, 0.004), &phos, Transform::from_xyz(sx - 0.12, y0 + 1.02 - k as f32 * 0.035, -0.157));
        }
    }
    // the desk: its body, its sloping face
    p.add(Cuboid::new(1.4, 0.4, 0.55), &grey, Transform::from_xyz(0.0, y0 + 0.12, 0.05));
    let face = Transform::from_xyz(0.0, y0 + 0.4, 0.05).with_rotation(Quat::from_rotation_x(0.35));
    p.add(Cuboid::new(1.3, 0.05, 0.5), &mid, face);
    // a lit pad of coloured keys
    for r in 0..4 {
        for k in 0..6 {
            let c = keycols[(r * 6 + k * 7) % keycols.len()];
            let m = p.glow(c, 0.8);
            p.add(Cuboid::new(0.045, 0.02, 0.04), &m, face.mul_transform(Transform::from_xyz(0.15 + k as f32 * 0.055, 0.03, -0.16 + r as f32 * 0.05)));
        }
    }
    // sliders, switches, dials, a scope
    for k in 0..6 {
        let x = -0.55 + k as f32 * 0.07;
        p.add(Cuboid::new(0.012, 0.01, 0.2), &dark, face.mul_transform(Transform::from_xyz(x, 0.03, 0.05)));
        p.add(Cuboid::new(0.04, 0.03, 0.03), &white, face.mul_transform(Transform::from_xyz(x, 0.04, 0.05 + ((k * 5) % 3) as f32 * 0.05 - 0.05)));
    }
    for k in 0..5 {
        p.add(Cylinder::new(0.022, 0.03), &dark, face.mul_transform(Transform::from_xyz(-0.15 + k as f32 * 0.055, 0.035, -0.15)));
    }
    p.add(Cuboid::new(0.16, 0.02, 0.12), &dark, face.mul_transform(Transform::from_xyz(-0.05, 0.03, 0.05)));
    p.add(Cuboid::new(0.12, 0.01, 0.08), &phos, face.mul_transform(Transform::from_xyz(-0.05, 0.042, 0.05)));
    // the padded rests at its front edge
    for sx in [-1.0f32, 1.0] {
        p.add(Cuboid::new(0.4, 0.07, 0.16), &pad, Transform::from_xyz(sx * 0.48, y0 + 0.36, 0.38));
    }
    // the keyboard on its tray under the desk
    p.add(Cuboid::new(0.5, 0.03, 0.28), &mid, Transform::from_xyz(0.0, y0 + 0.02, 0.46));
    for r in 0..3 {
        for k in 0..10 {
            p.add(Cuboid::new(0.04, 0.02, 0.04), &white, Transform::from_xyz(-0.21 + k as f32 * 0.047, y0 + 0.045, 0.38 + r as f32 * 0.055));
        }
    }
    // the ducts at its left, bending down from the unit
    for (k, z) in [-0.5f32, -0.25].iter().enumerate() {
        let r = 0.1 - 0.015 * k as f32;
        let x = -0.75;
        p.rod(Vec3::new(-0.6, y0 + 0.8, *z), Vec3::new(x - 0.1, y0 + 0.8, *z), r, &grey);
        p.add(Sphere::new(r).mesh().uv(12, 8), &grey, Transform::from_xyz(x - 0.1, y0 + 0.8, *z));
        p.rod(Vec3::new(x - 0.1, y0 + 0.8, *z), Vec3::new(x - 0.1, y0 - 0.05, *z), r, &grey);
        p.add(Torus::new(r, r + 0.025), &mid, Transform::from_xyz(x - 0.1, y0 + 0.3, *z));
    }
    1.3
}

/// An industrial panel, front +Z, in dark worn steel: a tall slab, its
/// big blue screen in a heavy frame, two small screens down its right;
/// under them rows of round knobs, a strip of LED bars, a recorder's
/// slot; a sloping desk at its foot with a keyboard and a trackball,
/// a vent grille under its right side; bundles of cable looping down its
/// left side.
fn panel(p: &mut Parts) -> f32 {
    let steel = p.mat([0.26, 0.27, 0.29], 0.7, 0.55);
    let worn = p.mat([0.38, 0.39, 0.41], 0.6, 0.6);
    let dark = p.mat([0.07, 0.07, 0.08], 0.4, 0.5);
    let black = p.mat([0.02, 0.02, 0.02], 0.3, 0.45);
    let blue = p.glow([0.5, 0.85, 1.0], 1.6);
    let red = p.glow([1.0, 0.15, 0.1], 3.0);
    let green = p.glow([0.3, 1.0, 0.35], 3.0);
    let y0 = -0.8;
    // the slab
    p.add(Cuboid::new(1.2, 1.55, 0.35), &steel, Transform::from_xyz(0.0, y0 + 0.78, -0.3));
    for x in [-0.55f32, 0.55] {
        p.add(Cuboid::new(0.05, 1.55, 0.38), &worn, Transform::from_xyz(x, y0 + 0.78, -0.3));
    }
    let fz = -0.12;
    // the big screen, two small ones
    let big = screen(p, &worn, &blue, Vec3::new(-0.15, y0 + 1.15, fz), Quat::IDENTITY, 0.55, 0.42);
    for r in 0..8 {
        p.add(Cuboid::new(0.5, 0.006, 0.002), &dark, big.mul_transform(Transform::from_xyz(0.0, -0.18 + r as f32 * 0.05, 0.0)));
    }
    for y in [1.3f32, 0.95] {
        screen(p, &worn, &blue, Vec3::new(0.37, y0 + y, fz), Quat::IDENTITY, 0.18, 0.18);
    }
    // the knobs, the LED bars, the recorder's slot
    for r in 0..2 {
        for k in 0..5 {
            p.add(Cylinder::new(0.03, 0.04), &black, Transform::from_xyz(-0.38 + k as f32 * 0.08, y0 + 0.78 - r as f32 * 0.08, fz + 0.02).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
        }
    }
    for k in 0..5 {
        for j in 0..5 {
            let m = if j >= 4 { &red } else { &green };
            p.add(Cuboid::new(0.02, 0.012, 0.006), m, Transform::from_xyz(-0.38 + k as f32 * 0.05, y0 + 0.45 + j as f32 * 0.025, fz + 0.005));
        }
    }
    p.add(Cuboid::new(0.4, 0.12, 0.03), &dark, Transform::from_xyz(0.25, y0 + 0.62, fz + 0.01));
    p.add(Cuboid::new(0.3, 0.012, 0.01), &black, Transform::from_xyz(0.25, y0 + 0.62, fz + 0.03));
    // the desk at its foot, the keyboard, the trackball, the vent
    p.add(Cuboid::new(1.2, 0.4, 0.5), &steel, Transform::from_xyz(0.0, y0 + 0.2, 0.1));
    let face = Transform::from_xyz(0.0, y0 + 0.42, 0.1).with_rotation(Quat::from_rotation_x(0.3));
    p.add(Cuboid::new(1.15, 0.04, 0.5), &worn, face);
    for r in 0..4 {
        for k in 0..12 {
            p.add(Cuboid::new(0.045, 0.025, 0.045), &black, face.mul_transform(Transform::from_xyz(-0.45 + k as f32 * 0.052 + (r % 2) as f32 * 0.013, 0.03, -0.12 + r as f32 * 0.055)));
        }
    }
    p.add(Sphere::new(0.07).mesh().uv(16, 8), &black, face.mul_transform(Transform::from_xyz(0.43, 0.05, -0.05)));
    for k in 0..7 {
        p.add(Cuboid::new(0.3, 0.015, 0.01), &black, Transform::from_xyz(0.35, y0 + 0.08 + k as f32 * 0.035, 0.355));
    }
    // the cables down its left side
    for k in 0..4 {
        let z = -0.4 + k as f32 * 0.05;
        let pts: Vec<Vec3> = (0..=8).map(|i| {
            let u = i as f32 / 8.0;
            Vec3::new(-0.62 - 0.12 * (u * std::f32::consts::PI).sin() - 0.02 * k as f32, y0 + 1.3 - 1.25 * u, z)
        }).collect();
        for seg in pts.windows(2) {
            p.rod(seg[0], seg[1], 0.022, &black);
        }
    }
    1.4
}

/// A jump drive, lying along X: a glass field chamber, a long clear
/// cylinder with rings of cyan light glowing inside it, between two
/// black end caps, the front one with a glowing core in a ring; the
/// chamber held in a black cradle, two stands up from a looped tubular
/// frame with a cyan light strip along it, a box of lamps at its foot.
/// A Mk1 three rings, a Mk2 five and a longer chamber, a Mk3 seven,
/// longer still, and a second ring round its core.
fn jump_drive(p: &mut Parts, mk: u8) -> f32 {
    // (a faction's make, past Mk3, built as a Mk3)
    let mk = mk.clamp(1, 3);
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

