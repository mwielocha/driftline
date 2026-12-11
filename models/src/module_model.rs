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
/// steel skirt, riveted, a band round its middle, two slot vents); at its
/// side two red canisters on
/// a box, their caps domed, a black ribbed hose from them to the plinth.
fn fuel_pump(p: &mut Parts) -> f32 {
    let grey = p.mat([0.55, 0.56, 0.57], 0.7, 0.45);
    let light = p.mat([0.68, 0.69, 0.7], 0.5, 0.5);
    let dark = p.mat([0.08, 0.08, 0.09], 0.5, 0.5);
    let slate = p.mat([0.24, 0.27, 0.3], 0.5, 0.55);
    let orange = p.mat([0.78, 0.4, 0.12], 0.3, 0.5);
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

/// The targeting computer: a clamshell (`clamshell`), a sight on its
/// screen.
fn targeting(p: &mut Parts) -> f32 {
    clamshell(p, Screen::Sight, false)
}

/// The navigation computer: a clamshell (`clamshell`), a course plot on
/// its screen; a Mk2 a handset on a coiled cord beside it.
fn autopilot(p: &mut Parts, mk: u8) -> f32 {
    clamshell(p, Screen::Plot, mk >= 2)
}

#[derive(Clone, Copy, PartialEq)]
enum Screen {
    Sight,
    Plot,
}

/// A clamshell computer of the early 1980s, front +Z, in black
/// magnesium: a flat base, its rear raised into the hinge block; the lid
/// hinged at the back and tilted up, a thick bezel round its amber
/// display, latches at its sides; on the base a strip of printed key
/// legends in orange and cream, the keyboard (black keys, a few grey),
/// a vent along its rear edge; a badge on the lid. `handset`: a handset
/// in a cradle beside it on a coiled cord.
fn clamshell(p: &mut Parts, screen: Screen, handset: bool) -> f32 {
    let black = p.mat([0.06, 0.06, 0.065], 0.5, 0.45);
    let body = p.mat([0.1, 0.1, 0.105], 0.55, 0.4);
    let keys = p.mat([0.04, 0.04, 0.045], 0.3, 0.5);
    let grey = p.mat([0.3, 0.3, 0.32], 0.3, 0.5);
    let orange = p.mat([0.85, 0.42, 0.1], 0.1, 0.6);
    let cream = p.mat([0.85, 0.82, 0.72], 0.05, 0.6);
    let glass = p.materials.add(StandardMaterial { base_color: Color::srgb(0.06, 0.03, 0.01), perceptual_roughness: 0.1, reflectance: 0.6, ..default() });
    let amber = p.glow([1.0, 0.5, 0.1], 2.6);
    let dim = p.glow([0.9, 0.42, 0.08], 0.8);
    let (w, d) = (1.5f32, 1.05f32);
    let y0 = -0.6;
    // the base, and the hinge block raised along its rear
    p.add(Cuboid::new(w, 0.12, d), &body, Transform::from_xyz(0.0, y0, 0.0));
    p.add(Cuboid::new(w + 0.01, 0.02, d + 0.01), &black, Transform::from_xyz(0.0, y0 - 0.05, 0.0));
    p.add(Cuboid::new(w, 0.12, 0.3), &body, Transform::from_xyz(0.0, y0 + 0.1, -d * 0.5 + 0.15));
    for k in 0..14 {
        p.add(Cuboid::new(0.05, 0.005, 0.12), &black, Transform::from_xyz(-0.5 + k as f32 * 0.075, y0 + 0.163, -d * 0.5 + 0.08));
    }
    // the legend strip, printed in orange and cream
    let ly = y0 + 0.062;
    p.add(Cuboid::new(w * 0.86, 0.004, 0.13), &black, Transform::from_xyz(0.0, ly, -0.05));
    for r in 0..3 {
        for k in 0..12 {
            let m = if (k + r) % 3 == 0 { &orange } else { &cream };
            p.add(Cuboid::new(0.06, 0.003, 0.012), m, Transform::from_xyz(-0.56 + k as f32 * 0.1, ly + 0.003, -0.09 + r as f32 * 0.035));
        }
    }
    // the keyboard
    for r in 0..5 {
        for k in 0..14 {
            let m = if (r == 0 && k > 11) || (r == 3 && k == 0) || (r == 4 && (k == 0 || k == 13)) { &grey } else { &keys };
            p.add(Cuboid::new(0.07, 0.035, 0.065), m, Transform::from_xyz(-0.6 + k as f32 * 0.085 + (r % 2) as f32 * 0.02, y0 + 0.075, 0.06 + r as f32 * 0.078));
        }
    }
    p.add(Cuboid::new(0.5, 0.035, 0.065), &keys, Transform::from_xyz(-0.05, y0 + 0.075, 0.06 + 5.0 * 0.078));
    // the lid: hinged at the back of the block, tilted up and back
    let hinge = Vec3::new(0.0, y0 + 0.16, -d * 0.5 + 0.05);
    let lid = Transform::from_translation(hinge).with_rotation(Quat::from_rotation_x(-0.28));
    let lh = 0.85;
    let at = |x: f32, y: f32, z: f32| lid.mul_transform(Transform::from_xyz(x, y, z));
    p.add(Cuboid::new(w - 0.02, lh, 0.09), &body, at(0.0, lh * 0.5, 0.0));
    p.add(Cuboid::new(w * 0.62, lh * 0.66, 0.02), &black, at(0.0, lh * 0.52, 0.05));
    let (sw, sh) = (w * 0.5, lh * 0.52);
    p.add(Cuboid::new(sw, sh, 0.01), &glass, at(0.0, lh * 0.52, 0.06));
    let on = |x: f32, y: f32| at(x, lh * 0.52 + y, 0.066);
    match screen {
        Screen::Sight => {
            p.add(Cuboid::new(sw * 0.8, 0.006, 0.003), &amber, on(0.0, 0.0));
            p.add(Cuboid::new(0.006, sh * 0.8, 0.003), &amber, on(0.0, 0.0));
            p.add(Torus::new(0.08, 0.087), &amber, on(0.0, 0.0).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
            for (bw, bh, x, y) in [(0.06, 0.005, 0.0, 0.03), (0.06, 0.005, 0.0, -0.03), (0.005, 0.06, 0.03, 0.0), (0.005, 0.06, -0.03, 0.0)] {
                p.add(Cuboid::new(bw, bh, 0.003), &amber, on(0.14 + x, 0.08 + y));
            }
            for k in 0..4 {
                p.add(Cuboid::new(0.05 + 0.04 * (k % 3) as f32, 0.012, 0.003), &dim, on(-0.25, -0.12 - k as f32 * 0.025));
            }
        }
        Screen::Plot => {
            p.add(Sphere::new(0.04).mesh().uv(12, 6), &amber, on(-0.05, 0.0).with_scale(Vec3::new(1.0, 1.0, 0.1)));
            p.add(Torus::new(0.13, 0.136), &amber, on(-0.05, 0.0).with_rotation(Quat::from_rotation_x(FRAC_PI_2)).with_scale(Vec3::new(1.35, 1.0, 0.8)));
            p.add(Cuboid::new(0.02, 0.02, 0.003), &amber, on(0.13, 0.08));
            for k in 0..7 {
                p.add(Cuboid::new(0.07 + 0.05 * ((k * 3) % 4) as f32 / 3.0, 0.012, 0.003), &dim, on(0.22, 0.13 - k as f32 * 0.035));
            }
        }
    }
    // the badge, the latches at its sides
    p.add(Cuboid::new(0.14, 0.035, 0.005), &orange, at(-w * 0.32, lh * 0.12, 0.048));
    for sx in [-1.0f32, 1.0] {
        p.add(Cuboid::new(0.04, 0.16, 0.12), &black, at(sx * (w * 0.5 + 0.01), lh * 0.85, 0.0));
        p.add(Cylinder::new(0.045, 0.05), &grey, Transform::from_translation(hinge + Vec3::new(sx * (w * 0.5 + 0.02), 0.0, 0.0)).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    }
    // a handset in its cradle beside it, on a coiled cord
    if handset {
        let c = Vec3::new(w * 0.5 + 0.35, y0 - 0.02, 0.1);
        p.add(Cuboid::new(0.3, 0.08, 0.5), &body, Transform::from_translation(c));
        p.add(Capsule3d::new(0.06, 0.34), &black, Transform::from_translation(c + Vec3::Y * 0.1).with_rotation(Quat::from_rotation_x(FRAC_PI_2)));
        for k in 0..3 {
            p.add(Cuboid::new(0.03, 0.01, 0.03), &amber, Transform::from_translation(c + Vec3::new(-0.08 + k as f32 * 0.08, 0.045, 0.2)));
        }
        for k in 0..8 {
            p.add(Torus::new(0.025, 0.035), &black, Transform::from_translation(c + Vec3::new(-0.12 - k as f32 * 0.03, 0.06, -0.25)).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
        }
    }
    1.35
}

/// A jump drive, lying along X, a compact field reactor: on an angular
/// dark base plate with a red edge, a ribbed steel drum on cradles, blue
/// lit segments in its rear ribs; its front a cone in a red band, its
/// face a fan of glowing blue slats round a dark boss, a ring of bolts
/// and red studs where it meets the drum; four capacitor towers round it
/// (boxes with vent grilles and a slot, capped, a knob on each cap), lit
/// strips at their feet; a small control box with lamps at the base's
/// front corner, cables between. A Mk2 longer with more ribs; a Mk3
/// longer still, six towers.
fn jump_drive(p: &mut Parts, mk: u8) -> f32 {
    let mk = mk.clamp(1, 3);
    let steel = p.mat([0.48, 0.5, 0.54], 0.85, 0.35);
    let grey = p.mat([0.36, 0.37, 0.4], 0.6, 0.45);
    let dark = p.mat([0.1, 0.1, 0.12], 0.5, 0.45);
    let red = p.mat([0.7, 0.1, 0.08], 0.3, 0.45);
    let blue = p.glow([0.25, 0.7, 1.0], 3.0);
    let lamp = p.glow([1.0, 0.25, 0.15], 3.0);
    let along = Quat::from_rotation_z(-FRAC_PI_2);
    let len = [1.0f32, 1.25, 1.5][(mk - 1) as usize];
    let r = 0.42;
    let y = -0.2;
    let (x0, x1) = (-len * 0.5, len * 0.5);
    let yb = -0.78;
    // the base: an angular plate, its red edge, a raised deck
    let bw = len * 0.5 + 0.85;
    p.add(Cuboid::new(bw * 2.0, 0.1, 1.7), &dark, Transform::from_xyz(0.0, yb + 0.06, 0.0));
    p.add(Cuboid::new(bw * 2.0 + 0.04, 0.03, 1.74), &red, Transform::from_xyz(0.0, yb + 0.02, 0.0));
    p.add(Cuboid::new(bw * 1.6, 0.06, 1.3), &grey, Transform::from_xyz(0.0, yb + 0.14, 0.0));
    // the cradles, the drum, its ribs (the rear ones lit blue)
    for x in [x0 + 0.2, x1 - 0.2] {
        p.add(Cuboid::new(0.18, 0.3, 0.7), &dark, Transform::from_xyz(x, yb + 0.3, 0.0));
    }
    p.add(Cylinder::new(r, len), &steel, Transform::from_xyz(0.0, y, 0.0).with_rotation(along));
    let ribs = 4 + 2 * mk as usize;
    for k in 0..ribs {
        let x = x0 + 0.05 + (len - 0.1) * k as f32 / (ribs - 1) as f32;
        p.add(Torus::new(r - 0.01, r + 0.035), &grey, Transform::from_xyz(x, y, 0.0).with_rotation(along));
    }
    for k in 0..6 {
        let a = 1.2 + k as f32 * 0.22;
        p.add(Cuboid::new(0.06, 0.02, 0.09), &blue, Transform::from_xyz(x0 + 0.12, y + a.cos() * (r + 0.03), a.sin() * (r + 0.03)).with_rotation(Quat::from_rotation_x(a - FRAC_PI_2) * Quat::from_rotation_x(FRAC_PI_2)));
    }
    p.lathe(&[(0.0, 0.0), (r * 0.9, 0.0), (r, 0.08)], 32, &grey, Vec3::new(x0, y, 0.0), Vec3::NEG_X);
    // the front: a ring of bolts and red studs, the cone in its red band,
    // the fan of blue slats, the boss
    p.add(Torus::new(r + 0.02, r + 0.08), &dark, Transform::from_xyz(x1, y, 0.0).with_rotation(along));
    for k in 0..16 {
        let a = k as f32 / 16.0 * TAU;
        let m = if k % 2 == 0 { &red } else { &steel };
        p.rod(Vec3::new(x1 - 0.06, y + a.cos() * (r + 0.06), a.sin() * (r + 0.06)), Vec3::new(x1 + 0.04, y + a.cos() * (r + 0.06), a.sin() * (r + 0.06)), 0.02, m);
    }
    p.lathe(&[(r + 0.04, 0.0), (r + 0.02, 0.12), (r * 0.75, 0.32), (r * 0.3, 0.42)], 40, &red, Vec3::new(x1, y, 0.0), Vec3::X);
    for k in 0..14 {
        let a = k as f32 / 14.0 * TAU;
        let n = Vec3::new(0.0, a.cos(), a.sin());
        // (along the cone's slope, from (r + 0.02, 0.12) to (0.75 r, 0.32),
        // standing just proud of it)
        let (ra, za, rb, zb) = (r + 0.02, 0.12f32, r * 0.75, 0.32f32);
        let a0 = Vec3::new(x1 + za, y, 0.0) + n * ra;
        let b0 = Vec3::new(x1 + zb, y, 0.0) + n * rb;
        let slope = (b0 - a0).normalize();
        let normal = (n * (zb - za) + Vec3::X * (ra - rb)).normalize();
        let mid = (a0 + b0) * 0.5 + normal * 0.012;
        let len = (b0 - a0).length();
        p.add(Cuboid::new(0.035, 0.012, len * 0.85), &blue, Transform::from_translation(mid).with_rotation(Quat::from_mat3(&Mat3::from_cols(normal.cross(slope), normal, slope))));
    }
    p.add(Cylinder::new(r * 0.3, 0.06), &dark, Transform::from_xyz(x1 + 0.41, y, 0.0).with_rotation(along));
    // the capacitor towers round it
    let mut towers = vec![(x0 - 0.2, -0.55f32), (x0 - 0.2, 0.55), (x1 + 0.2, -0.6), (x1 - 0.1, 0.62)];
    if mk >= 3 {
        towers.push((0.0, -0.66));
        towers.push((0.0, 0.66));
    }
    for (k, (x, z)) in towers.iter().enumerate() {
        let h = if k % 2 == 0 { 0.75 } else { 0.6 };
        let c = Vec3::new(*x, yb + 0.17 + h * 0.5, *z);
        p.add(Cuboid::new(0.34, h, 0.3), &grey, Transform::from_translation(c));
        p.add(Cuboid::new(0.38, 0.12, 0.34), &dark, Transform::from_translation(c - Vec3::Y * (h * 0.5 - 0.06)));
        p.add(Cuboid::new(0.36, 0.08, 0.32), &steel, Transform::from_translation(c + Vec3::Y * (h * 0.5 + 0.04)));
        p.add(Cylinder::new(0.05, 0.05), &dark, Transform::from_translation(c + Vec3::Y * (h * 0.5 + 0.1)));
        // (the vent grille and a slot on its outer face, a lit strip at
        // its foot)
        let out = z.signum();
        for g in 0..5 {
            p.add(Cuboid::new(0.24, 0.02, 0.01), &dark, Transform::from_translation(c + Vec3::new(0.0, h * 0.25 - g as f32 * 0.04, out * 0.152)));
        }
        p.add(Cuboid::new(0.14, 0.03, 0.01), &dark, Transform::from_translation(c + Vec3::new(0.0, -h * 0.12, out * 0.152)));
        p.add(Cuboid::new(0.3, 0.015, 0.01), &blue, Transform::from_translation(c + Vec3::new(0.0, -h * 0.5 + 0.13, out * 0.172)));
    }
    // the control box at the front corner, its lamps; cables
    let cb = Vec3::new(x1 + 0.45, yb + 0.25, 0.45);
    p.add(Cuboid::new(0.2, 0.15, 0.25), &dark, Transform::from_translation(cb));
    for k in 0..3 {
        p.add(Cuboid::new(0.02, 0.02, 0.01), if k == 1 { &lamp } else { &blue }, Transform::from_translation(cb + Vec3::new(-0.05 + k as f32 * 0.05, 0.03, 0.13)));
    }
    p.rod(cb - Vec3::X * 0.1, Vec3::new(x1 - 0.1, yb + 0.2, 0.3), 0.02, &dark);
    p.rod(Vec3::new(x0 - 0.05, yb + 0.25, 0.45), Vec3::new(x0 + 0.2, yb + 0.22, 0.3), 0.02, &dark);
    [1.4, 1.5, 1.6][(mk - 1) as usize]
}

