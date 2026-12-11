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

/// The targeting computer: one battered monitor on an arm, a stack of
/// drive trays under it (`crt`, `trays`, `arm`).
fn targeting(p: &mut Parts) -> f32 {
    let k = Kit::new(p);
    crt(p, &k, Vec3::new(-0.1, 0.25, 0.0), 1.0, 0.15, true);
    trays(p, &k, Vec3::new(0.0, -0.45, 0.05), 3);
    arm(p, &k, Vec3::new(0.62, 0.25, -0.1), Vec3::new(0.7, 1.0, -0.5));
    hub(p, &k, Vec3::new(0.6, -0.2, 0.15), Vec3::X);
    1.45
}

/// The navigation computer: a Mk1 two battered monitors, one up and one
/// down beside it, on arms, drive trays under the upper; a Mk2 three, the
/// third small at their foot, more trays.
fn autopilot(p: &mut Parts, mk: u8) -> f32 {
    let k = Kit::new(p);
    crt(p, &k, Vec3::new(-0.45, 0.35, -0.1), 0.85, 0.2, false);
    crt(p, &k, Vec3::new(0.45, 0.05, 0.1), 0.85, -0.15, false);
    trays(p, &k, Vec3::new(-0.45, -0.3, -0.05), 2 + (mk >= 2) as usize);
    arm(p, &k, Vec3::new(0.05, 0.5, -0.4), Vec3::new(0.3, 1.1, -0.8));
    hub(p, &k, Vec3::new(0.95, 0.15, 0.0), Vec3::X);
    hub(p, &k, Vec3::new(0.05, 0.35, -0.05), Vec3::X);
    if mk >= 2 {
        crt(p, &k, Vec3::new(0.5, -0.6, 0.25), 0.55, -0.3, true);
        arm(p, &k, Vec3::new(0.95, -0.4, 0.1), Vec3::new(1.15, 0.6, -0.3));
    }
    1.6
}

/// The battered kit's paint: worn dark steel, rust, orange, the screens'
/// orange and green, paper labels, black.
struct Kit {
    steel: Handle<StandardMaterial>,
    edge: Handle<StandardMaterial>,
    rust: Handle<StandardMaterial>,
    orange: Handle<StandardMaterial>,
    black: Handle<StandardMaterial>,
    paper: Handle<StandardMaterial>,
    glass: Handle<StandardMaterial>,
    text: Handle<StandardMaterial>,
    green: Handle<StandardMaterial>,
    lamp: Handle<StandardMaterial>,
}

impl Kit {
    fn new(p: &mut Parts) -> Kit {
        Kit {
            steel: p.mat([0.12, 0.13, 0.13], 0.6, 0.65),
            edge: p.mat([0.3, 0.31, 0.3], 0.7, 0.55),
            rust: p.mat([0.4, 0.17, 0.07], 0.3, 0.85),
            orange: p.mat([0.82, 0.28, 0.08], 0.3, 0.6),
            black: p.mat([0.03, 0.03, 0.03], 0.3, 0.5),
            paper: p.mat([0.85, 0.83, 0.75], 0.0, 0.8),
            glass: p.materials.add(StandardMaterial { base_color: Color::srgb(0.02, 0.05, 0.05), perceptual_roughness: 0.08, reflectance: 0.9, ..default() }),
            text: p.glow([1.0, 0.32, 0.08], 2.8),
            green: p.glow([0.3, 1.0, 0.65], 2.4),
            lamp: p.glow([1.0, 0.15, 0.1], 3.0),
        }
    }
}

/// A battered monitor at `at`, `w` wide, turned `turn` about Y, front +Z:
/// a boxy case of worn dark steel, its edges rubbed bright, rust breaking
/// through; a deep hood over the screen; on the screen a word in orange
/// and green bars under it; a paper label and a stencilled number on its
/// side; a handle bar on top; `rust_patch` a rusted plate bolted on.
fn crt(p: &mut Parts, k: &Kit, at: Vec3, w: f32, turn: f32, rust_patch: bool) {
    let q = Quat::from_rotation_y(turn);
    let t = Transform::from_translation(at).with_rotation(q);
    let (h, d) = (w * 0.78, w * 0.85);
    let on = |x: f32, y: f32, z: f32| t.mul_transform(Transform::from_xyz(x, y, z));
    p.add(Cuboid::new(w, h, d), &k.steel, t);
    // (edges rubbed bright, a seam round it)
    for (x, y) in [(-1.0f32, 1.0f32), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        p.add(Cuboid::new(0.025, 0.025, d + 0.005), &k.edge, on(x * w * 0.5, y * h * 0.5, 0.0));
    }
    p.add(Cuboid::new(w + 0.01, 0.012, 0.01), &k.black, on(0.0, 0.0, -d * 0.2));
    // the hood over the screen, the bezel, the screen, its picture
    p.add(Cuboid::new(w + 0.04, 0.04, 0.16), &k.steel, on(0.0, h * 0.5 - 0.01, d * 0.5 + 0.07));
    p.add(Cuboid::new(w * 0.86, h * 0.8, 0.03), &k.black, on(0.0, 0.0, d * 0.5 + 0.005));
    let (sw, sh) = (w * 0.72, h * 0.62);
    p.add(Cuboid::new(sw, sh, 0.02), &k.glass, on(0.0, 0.02, d * 0.5 + 0.012));
    let face = d * 0.5 + 0.024;
    // (a word, as blocks of light, a line over it, bars under it)
    for (kx, wd) in [(-0.3f32, 0.09f32), (-0.18, 0.07), (-0.07, 0.1), (0.05, 0.08), (0.16, 0.09)] {
        p.add(Cuboid::new(wd * w, sh * 0.2, 0.004), &k.text, on(kx * w, 0.06 * w, face));
    }
    p.add(Cuboid::new(sw * 0.5, 0.01, 0.004), &k.text, on(-0.08 * w, 0.17 * w, face));
    for r in 0..2 {
        p.add(Cuboid::new(sw * (0.3 - 0.1 * r as f32), 0.025 * w, 0.004), &k.green, on(0.15 * w, -0.08 * w - r as f32 * 0.05 * w, face));
    }
    // a label and a number on the side, a lamp, the handle on top
    p.add(Cuboid::new(0.005, h * 0.3, d * 0.25), &k.paper, on(w * 0.5 + 0.003, h * 0.15, d * 0.15));
    for r in 0..3 {
        p.add(Cuboid::new(0.004, 0.012, d * 0.18), &k.black, on(w * 0.5 + 0.007, h * 0.24 - r as f32 * 0.04, d * 0.15));
    }
    p.add(Cuboid::new(0.004, h * 0.07, d * 0.2), &k.paper, on(w * 0.5 + 0.003, -h * 0.15, d * 0.15));
    p.add(Cylinder::new(0.025, 0.02), &k.lamp, on(w * 0.5 + 0.01, -h * 0.3, -d * 0.2).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    for x in [-w * 0.3, w * 0.3] {
        p.add(Cuboid::new(0.03, 0.1, 0.03), &k.edge, on(x, h * 0.5 + 0.05, -d * 0.1));
    }
    p.add(Cuboid::new(w * 0.6 + 0.03, 0.03, 0.03), &k.edge, on(0.0, h * 0.5 + 0.1, -d * 0.1));
    // rust where the paint has gone, and maybe a rusted plate
    for (x, y, z, sx, sy) in [(-0.45f32, -0.35f32, 0.2f32, 0.12f32, 0.06f32), (0.3, 0.42, -0.1, 0.2, 0.03), (-0.2, 0.39, 0.3, 0.08, 0.02)] {
        p.add(Cuboid::new(sx * w, sy * w, 0.01), &k.rust, on(x * w, y * h, d * 0.5 * z.signum() * 0.0 + z * d));
    }
    if rust_patch {
        p.add(Cuboid::new(0.01, h * 0.45, d * 0.3), &k.rust, on(w * 0.5 + 0.006, -h * 0.05, -d * 0.22));
        for (y, z) in [(-0.2f32, -0.32f32), (0.12, -0.32), (-0.2, -0.12), (0.12, -0.12)] {
            p.add(Cylinder::new(0.012, 0.01), &k.edge, on(w * 0.5 + 0.012, y * h, z * d).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
        }
    }
}

/// A stack of `n` drive trays at `at`: slotted drawers in dark steel, a lit
/// orange strip in each, its handle; on a frame.
fn trays(p: &mut Parts, k: &Kit, at: Vec3, n: usize) {
    let (w, h, d) = (0.75f32, 0.13f32, 0.55f32);
    for i in 0..n {
        let y = at.y - i as f32 * (h + 0.02);
        let c = Vec3::new(at.x + 0.02 * (i % 2) as f32, y, at.z + 0.03 * i as f32);
        p.add(Cuboid::new(w, h, d), &k.steel, Transform::from_translation(c));
        p.add(Cuboid::new(w * 0.7, h * 0.3, 0.01), &k.black, Transform::from_translation(c + Vec3::new(-0.03, 0.0, d * 0.5 + 0.003)));
        p.add(Cuboid::new(w * 0.6, h * 0.12, 0.008), &k.text, Transform::from_translation(c + Vec3::new(-0.03, 0.0, d * 0.5 + 0.008)));
        p.add(Cuboid::new(0.08, 0.03, 0.04), &k.edge, Transform::from_translation(c + Vec3::new(w * 0.4, 0.0, d * 0.5 + 0.015)));
        p.add(Cuboid::new(0.04, 0.03, 0.006), &k.paper, Transform::from_translation(c + Vec3::new(w * 0.42, h * 0.3, d * 0.5 + 0.003)));
    }
    let bottom = at.y - (n as f32 - 0.5) * (h + 0.02);
    for x in [-w * 0.5 - 0.02, w * 0.5 + 0.02] {
        p.rod(Vec3::new(at.x + x, at.y + h * 0.5, at.z + d * 0.4), Vec3::new(at.x + x, bottom, at.z + d * 0.4), 0.018, &k.edge);
    }
}

/// An orange joint hub at `at`, facing `n`: a toothed disc, a ring, a dark
/// boss with a red lamp in it.
fn hub(p: &mut Parts, k: &Kit, at: Vec3, n: Vec3) {
    let q = Quat::from_rotation_arc(Vec3::Y, n);
    p.add(Cylinder::new(0.17, 0.08), &k.orange, Transform::from_translation(at).with_rotation(q));
    for i in 0..8 {
        let a = i as f32 / 8.0 * TAU;
        let off = q * Vec3::new(a.cos() * 0.19, 0.0, a.sin() * 0.19);
        p.add(Cuboid::new(0.05, 0.07, 0.05), &k.orange, Transform::from_translation(at + off).with_rotation(q * Quat::from_rotation_y(-a)));
    }
    p.add(Torus::new(0.1, 0.12), &k.steel, Transform::from_translation(at + n * 0.045).with_rotation(q));
    p.add(Cylinder::new(0.08, 0.1), &k.steel, Transform::from_translation(at + n * 0.03).with_rotation(q));
    p.add(Cylinder::new(0.03, 0.02), &k.lamp, Transform::from_translation(at + n * 0.085).with_rotation(q));
}

/// A mechanical arm from `a` up and back to `b`: two dark segments, a joint
/// between them, hoses looping along it.
fn arm(p: &mut Parts, k: &Kit, a: Vec3, b: Vec3) {
    let mid = (a + b) * 0.5 + Vec3::new(0.0, 0.15, 0.1);
    p.rod(a, mid, 0.07, &k.steel);
    p.rod(mid, b, 0.06, &k.steel);
    p.add(Sphere::new(0.1).mesh().uv(14, 8), &k.orange, Transform::from_translation(mid));
    p.add(Sphere::new(0.08).mesh().uv(12, 6), &k.edge, Transform::from_translation(a));
    for off in [0.09f32, -0.09] {
        let o = Vec3::new(0.0, 0.0, off);
        let pts: Vec<Vec3> = (0..=6).map(|i| {
            let u = i as f32 / 6.0;
            a.lerp(b, u) + o + Vec3::new(0.0, 0.12 * (u * std::f32::consts::PI).sin(), 0.0)
        }).collect();
        for seg in pts.windows(2) {
            p.rod(seg[0], seg[1], 0.018, &k.black);
        }
    }
}





/// A jump drive, lying along X: a long drum of dark steel plates, seams
/// round it and along it, on four feet; its front (+X) a heavy ring, a
/// grille of ribs in it and behind that the field core glowing orange,
/// deep inside; round vents and hatches on its flanks, small lit panels
/// (orange, red), pipes running along its top past their clamps, a rail
/// along its crest, cable bundles where the front ring meets the drum.
/// A Mk1 short, a Mk2 longer with a second band of panels, a Mk3 longer
/// still and a third.
fn jump_drive(p: &mut Parts, mk: u8) -> f32 {
    let mk = mk.clamp(1, 3);
    let steel = p.mat([0.3, 0.31, 0.33], 0.85, 0.35);
    let plate = p.mat([0.38, 0.39, 0.41], 0.8, 0.4);
    let dark = p.mat([0.08, 0.08, 0.09], 0.6, 0.45);
    let bright = p.mat([0.62, 0.63, 0.66], 0.9, 0.3);
    let rail = p.mat([0.8, 0.5, 0.15], 0.4, 0.5);
    let core = p.glow([1.0, 0.38, 0.06], 2.2);
    let glow = p.glow([1.0, 0.42, 0.08], 1.8);
    let red = p.glow([1.0, 0.12, 0.08], 3.0);
    let along = Quat::from_rotation_z(-FRAC_PI_2);
    let len = [2.0f32, 2.4, 2.8][(mk - 1) as usize];
    let r = 0.52;
    let (x0, x1) = (-len * 0.5, len * 0.5);
    // the drum, its seams round and along it, its rear cap
    p.lathe(&[(0.0, 0.0), (r * 0.8, 0.0), (r, 0.12), (r, len - 0.3)], 40, &steel, Vec3::X * x0, Vec3::X);
    let bands = 3 + mk as usize;
    for k in 0..bands {
        let x = x0 + 0.15 + (len - 0.5) * k as f32 / (bands - 1) as f32;
        p.add(Torus::new(r - 0.01, r + 0.02), &dark, Transform::from_xyz(x, 0.0, 0.0).with_rotation(along));
    }
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU;
        p.add(Cuboid::new(len - 0.45, 0.008, 0.012), &dark, Transform::from_xyz(-0.07, a.cos() * (r + 0.002), a.sin() * (r + 0.002)).with_rotation(Quat::from_rotation_x(a)));
    }
    // a band of raised panels on its flank (one a mark)
    for k in 0..mk {
        let x = x0 + 0.5 + k as f32 * 0.7;
        for a in [0.3f32, -0.5, 2.6] {
            p.add(Cuboid::new(0.4, 0.02, 0.26), &plate, Transform::from_xyz(x, a.cos() * (r + 0.01), a.sin() * (r + 0.01)).with_rotation(Quat::from_rotation_x(a - FRAC_PI_2) * Quat::from_rotation_x(FRAC_PI_2)));
        }
    }
    // the front: the drum flaring to a heavy ring, ribs across its mouth,
    // the core glowing deep inside
    let f = x1 - 0.3;
    p.lathe(&[(r, 0.0), (r + 0.08, 0.1), (r + 0.1, 0.28), (r * 0.78, 0.3), (r * 0.72, 0.22)], 48, &bright, Vec3::X * f, Vec3::X);
    p.add(Torus::new(r + 0.07, r + 0.12), &dark, Transform::from_xyz(f + 0.2, 0.0, 0.0).with_rotation(along));
    for k in 0..24 {
        let a = k as f32 / 24.0 * TAU;
        p.add(Cuboid::new(0.04, 0.03, 0.03), &bright, Transform::from_xyz(f + 0.29, a.cos() * (r + 0.09), a.sin() * (r + 0.09)));
    }
    p.add(Cylinder::new(r * 0.7, 0.02), &core, Transform::from_xyz(f + 0.02, 0.0, 0.0).with_rotation(along));
    for k in 0..7 {
        let y = -0.3 + k as f32 * 0.1;
        let half = (r * 0.72 * r * 0.72 - y * y).max(0.0).sqrt();
        p.add(Cuboid::new(0.03, 0.025, half * 2.0), &dark, Transform::from_xyz(f + 0.2, y, 0.0));
    }
    p.add(Torus::new(r * 0.5, r * 0.55), &glow, Transform::from_xyz(f + 0.1, 0.0, 0.0).with_rotation(along));
    // round vents and a hatch on its flanks, lit panels
    for (x, a) in [(f - 0.15, 1.0f32), (f - 0.15, -1.2)] {
        let n = Vec3::new(0.0, a.cos(), a.sin());
        p.add(Cylinder::new(0.08, 0.03), &dark, Transform::from_translation(Vec3::X * x + n * r).with_rotation(Quat::from_rotation_arc(Vec3::Y, n)));
        for k in 0..3 {
            p.add(Cuboid::new(0.1, 0.035, 0.012), &steel, Transform::from_translation(Vec3::X * x + n * (r + 0.016) + Vec3::X * 0.0).with_rotation(Quat::from_rotation_arc(Vec3::Y, n)).mul_transform(Transform::from_xyz(0.0, 0.0, -0.04 + k as f32 * 0.04)));
        }
    }
    for (k, (x, a)) in [(x0 + 0.6, 0.2f32), (x0 + 1.0, 0.5), (0.2, -0.1)].iter().enumerate() {
        let n = Vec3::new(0.0, a.cos(), a.sin());
        let m = if k == 1 { &red } else { &glow };
        p.add(Cuboid::new(0.08, 0.01, 0.04), m, Transform::from_translation(Vec3::X * *x + n * (r + 0.005)).with_rotation(Quat::from_rotation_arc(Vec3::Y, n)));
    }
    p.add(Cuboid::new(len * 0.35, 0.006, 0.015), &glow, Transform::from_xyz(-0.05, -0.15, r - 0.02).with_rotation(Quat::from_rotation_x(-0.3)));
    // pipes along its top past their clamps, the rail on its crest
    for z in [-0.18f32, 0.18] {
        let y = (r * r - z * z).sqrt() + 0.05;
        p.rod(Vec3::new(x0 + 0.2, y, z), Vec3::new(f - 0.05, y, z), 0.03, &bright);
        for k in 0..4 {
            let x = x0 + 0.35 + k as f32 * (len - 0.9) / 3.0;
            p.add(Cuboid::new(0.05, 0.06, 0.08), &dark, Transform::from_xyz(x, y - 0.01, z));
        }
    }
    p.add(Cuboid::new(len * 0.4, 0.03, 0.03), &rail, Transform::from_xyz(-0.1, r + 0.16, 0.0));
    for x in [-0.1 - len * 0.18, -0.1 + len * 0.18] {
        p.add(Cuboid::new(0.03, 0.12, 0.03), &rail, Transform::from_xyz(x, r + 0.1, 0.0));
    }
    // cable bundles where the front ring meets the drum
    for a in [0.8f32, 2.3, -0.9] {
        let n = Vec3::new(0.0, a.cos(), a.sin());
        p.rod(Vec3::X * (f - 0.35) + n * (r + 0.03), Vec3::X * (f + 0.05) + n * (r + 0.1), 0.025, &dark);
    }
    // the feet
    for x in [x0 + 0.35, x1 - 0.5] {
        for z in [-0.3f32, 0.3] {
            p.rod(Vec3::new(x, -r * 0.7, z * 0.7), Vec3::new(x, -r - 0.22, z), 0.035, &dark);
            p.add(Cuboid::new(0.16, 0.03, 0.12), &plate, Transform::from_xyz(x, -r - 0.23, z));
        }
    }
    [1.5, 1.7, 1.9][(mk - 1) as usize]
}

