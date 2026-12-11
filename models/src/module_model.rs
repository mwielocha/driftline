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
    let tc = crate::modules::trim(Kind::Jammer, mk);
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

/// The targeting computer: an all-in-one terminal of the late 1970s
/// (`terminal`), cream, its green screen a sight.
fn targeting(p: &mut Parts) -> f32 {
    terminal(p)
}

/// The navigation computer: a luggable of the early 1980s (`luggable`),
/// its small amber screen a course plotted round a world.
fn autopilot(p: &mut Parts, mk: u8) -> f32 {
    luggable(p, mk)
}

/// An all-in-one terminal, front +Z: one cream shell, its big rounded
/// hood over the screen and its foot running forward under the
/// keyboard; in its front a black face, the screen sunk in it in a
/// rounded bezel with screws at its corners, the phosphor green (a sight
/// and lines of print), a lamp and two thumbwheels beside it; and below,
/// set into the face's sloping foot, the keyboard: rows of pale keys,
/// grey shift and control keys, a red return key, a long space bar, a
/// pad of keys at its right. A blue-green stripe round its base.
fn terminal(p: &mut Parts) -> f32 {
    let shell = p.mat([0.86, 0.84, 0.74], 0.05, 0.5);
    let face = p.mat([0.07, 0.07, 0.08], 0.3, 0.45);
    let keys = p.mat([0.9, 0.89, 0.84], 0.05, 0.5);
    let grey = p.mat([0.42, 0.42, 0.42], 0.05, 0.5);
    let redk = p.mat([0.75, 0.1, 0.08], 0.05, 0.5);
    let steel = p.mat([0.6, 0.6, 0.62], 0.85, 0.35);
    let teal = p.mat([0.35, 0.6, 0.62], 0.1, 0.5);
    let glass = p.materials.add(StandardMaterial { base_color: Color::srgb(0.03, 0.05, 0.04), perceptual_roughness: 0.05, reflectance: 0.9, ..default() });
    let phos = p.glow([0.4, 1.0, 0.55], 2.4);
    let faint = p.glow([0.3, 0.8, 0.45], 0.9);
    let lamp = p.glow([0.3, 1.0, 0.3], 3.0);
    let fx = Quat::from_rotation_x(FRAC_PI_2);
    // the shell: the body, its rounded hood (a half cylinder across the
    // top, squashed), its foot under the keyboard
    let (w, d) = (1.4f32, 1.2f32);
    p.add(Cuboid::new(w, 0.9, d), &shell, Transform::from_xyz(0.0, -0.1, -0.1));
    p.add(Cylinder::new(1.0, w).mesh().resolution(40), &shell, Transform::from_xyz(0.0, 0.35, -0.1).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.3, 1.0, 0.6)));
    p.add(Cuboid::new(w, 0.22, 0.6), &shell, Transform::from_xyz(0.0, -0.66, 0.75));
    p.add(Cuboid::new(w + 0.01, 0.05, d + 0.62), &teal, Transform::from_xyz(0.0, -0.76, 0.2));
    // the black face, the screen sunk in its rounded bezel
    let fz = 0.505;
    p.add(Cuboid::new(w - 0.14, 0.78, 0.02), &face, Transform::from_xyz(0.0, 0.0, fz));
    let sc = Vec3::new(-0.08, 0.06, fz + 0.005);
    p.add(Cuboid::new(0.92, 0.6, 0.02), &steel, Transform::from_translation(sc + Vec3::Z * 0.004).with_scale(Vec3::new(1.0, 1.0, 0.5)));
    p.add(Cuboid::new(0.86, 0.54, 0.02), &face, Transform::from_translation(sc + Vec3::Z * 0.008));
    p.add(Sphere::new(1.0).mesh().uv(24, 12), &glass, Transform::from_translation(sc).with_scale(Vec3::new(0.4, 0.25, 0.035)));
    for (x, y) in [(-0.5f32, -0.34f32), (0.5, -0.34), (-0.5, 0.36), (0.5, 0.36)] {
        p.add(Cylinder::new(0.012, 0.01), &steel, Transform::from_translation(sc + Vec3::new(x, y, 0.012)).with_rotation(fx));
    }
    let on = |x: f32, y: f32| Transform::from_translation(sc + Vec3::new(x, y, 0.037));
    p.add(Cuboid::new(0.5, 0.004, 0.004), &phos, on(0.0, 0.0));
    p.add(Cuboid::new(0.004, 0.36, 0.004), &phos, on(0.0, 0.0));
    p.add(Torus::new(0.1, 0.106), &phos, on(0.0, 0.0).with_rotation(fx));
    for (bw, bh, x, y) in [(0.06, 0.004, 0.0, 0.03), (0.06, 0.004, 0.0, -0.03), (0.004, 0.06, 0.03, 0.0), (0.004, 0.06, -0.03, 0.0)] {
        p.add(Cuboid::new(bw, bh, 0.004), &phos, on(0.17 + x, 0.09 + y));
    }
    p.add(Cuboid::new(0.4, 0.01, 0.004), &faint, on(0.0, 0.2));
    for k in 0..4 {
        p.add(Cuboid::new(0.1 + 0.06 * ((k * 5) % 3) as f32, 0.012, 0.004), &faint, on(-0.24, -0.1 - k as f32 * 0.03));
    }
    // the lamp and the thumbwheels at the right
    p.add(Cuboid::new(0.02, 0.012, 0.01), &lamp, Transform::from_xyz(0.52, 0.12, fz + 0.015));
    for k in 0..2 {
        p.add(Cylinder::new(0.035, 0.05).mesh().resolution(16), &steel, Transform::from_xyz(0.54, 0.02 - k as f32 * 0.08, fz + 0.02).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    }
    // the keyboard, in the sloping foot of the face
    let slope = Quat::from_rotation_x(0.35);
    let kc = Vec3::new(0.0, -0.5, 0.78);
    p.add(Cuboid::new(w - 0.14, 0.04, 0.5), &face, Transform::from_translation(kc).with_rotation(slope));
    let key = |p: &mut Parts, m: &Handle<StandardMaterial>, x: f32, z: f32, kw: f32| {
        p.add(Cuboid::new(kw, 0.035, 0.055), m, Transform::from_translation(kc).with_rotation(slope).mul_transform(Transform::from_xyz(x, 0.035, z)));
    };
    for r in 0..4 {
        for k in 0..12 {
            let x = -0.55 + k as f32 * 0.068 + r as f32 * 0.017;
            let m = if (r == 2 || r == 3) && k == 0 { &grey } else if r == 1 && k == 11 { &redk } else { &keys };
            key(p, m, x, -0.17 + r as f32 * 0.068, 0.06);
        }
    }
    key(p, &keys, -0.12, 0.13, 0.45);
    for r in 0..4 {
        for k in 0..3 {
            key(p, &keys, 0.36 + k as f32 * 0.066, -0.17 + r as f32 * 0.068, 0.058);
        }
    }
    1.45
}

/// A luggable, front +Z: a khaki case on its side, its keyboard the lid,
/// let down in front on its hinges; in the case's black front a small
/// screen between two floppy drives (doors, slots, lamps), vent grilles
/// over and under them, ports and two lamps along its foot, a badge
/// with stripes, latches on its sides and a handle up its flank; the
/// screen amber, a course plotted round a world. A Mk2: a modem clipped
/// to its side, its lamps lit, an antenna.
fn luggable(p: &mut Parts, mk: u8) -> f32 {
    let khaki = p.mat([0.66, 0.6, 0.42], 0.1, 0.55);
    let face = p.mat([0.08, 0.08, 0.09], 0.3, 0.45);
    let keys = p.mat([0.8, 0.74, 0.55], 0.05, 0.55);
    let grille = p.mat([0.03, 0.03, 0.03], 0.2, 0.6);
    let steel = p.mat([0.6, 0.6, 0.62], 0.85, 0.35);
    let strap = p.mat([0.12, 0.12, 0.13], 0.1, 0.8);
    let glass = p.materials.add(StandardMaterial { base_color: Color::srgb(0.03, 0.03, 0.02), perceptual_roughness: 0.05, reflectance: 0.9, ..default() });
    let phos = p.glow([1.0, 0.62, 0.15], 2.5);
    let faint = p.glow([0.9, 0.5, 0.12], 0.8);
    let red = p.glow([1.0, 0.12, 0.08], 3.0);
    let amber = p.glow([1.0, 0.6, 0.1], 3.0);
    let fx = Quat::from_rotation_x(FRAC_PI_2);
    // the case, its front sunk a little inside the rim
    let (w, h, d) = (1.6f32, 0.75f32, 0.7f32);
    let c = Vec3::new(0.0, -0.25, -0.2);
    p.add(Cuboid::new(w, h, d), &khaki, Transform::from_translation(c));
    let fz = c.z + d * 0.5 + 0.004;
    p.add(Cuboid::new(w - 0.1, h - 0.1, 0.02), &face, Transform::from_xyz(0.0, c.y, fz));
    // (the case's rim standing proud round the front)
    for (bw, bh, x, y) in [(w, 0.05, 0.0, h * 0.5 - 0.025), (w, 0.05, 0.0, -h * 0.5 + 0.025), (0.05, h, w * 0.5 - 0.025, 0.0), (0.05, h, -w * 0.5 + 0.025, 0.0)] {
        p.add(Cuboid::new(bw, bh, 0.08), &khaki, Transform::from_xyz(x, c.y + y, c.z + d * 0.5 + 0.04));
    }
    // the screen in the middle, small
    let sc = Vec3::new(0.0, c.y + 0.06, fz + 0.012);
    p.add(Cuboid::new(0.32, 0.25, 0.01), &steel, Transform::from_translation(sc));
    p.add(Cuboid::new(0.28, 0.21, 0.01), &glass, Transform::from_translation(sc + Vec3::Z * 0.006));
    let on = |x: f32, y: f32| Transform::from_translation(sc + Vec3::new(x, y, 0.013));
    p.add(Sphere::new(0.025).mesh().uv(12, 6), &phos, on(-0.02, -0.01).with_scale(Vec3::new(1.0, 1.0, 0.1)));
    p.add(Torus::new(0.07, 0.075), &phos, on(-0.02, -0.01).with_rotation(fx).with_scale(Vec3::new(1.3, 1.0, 0.8)));
    p.add(Cuboid::new(0.015, 0.015, 0.003), &phos, on(0.08, 0.04));
    for k in 0..3 {
        p.add(Cuboid::new(0.08, 0.008, 0.003), &faint, on(-0.08, 0.08 - k as f32 * 0.02));
    }
    // the drives either side: a door with its latch and lamp, a slot
    for sx in [-1.0f32, 1.0] {
        let x = sx * 0.44;
        p.add(Cuboid::new(0.5, 0.17, 0.02), &face, Transform::from_xyz(x, c.y + 0.12, fz + 0.012));
        p.add(Cuboid::new(0.4, 0.015, 0.01), &grille, Transform::from_xyz(x, c.y + 0.1, fz + 0.024));
        p.add(Cuboid::new(0.08, 0.06, 0.03), &steel, Transform::from_xyz(x + 0.12, c.y + 0.12, fz + 0.03));
        p.add(Cuboid::new(0.02, 0.012, 0.01), &red, Transform::from_xyz(x - 0.2, c.y + 0.07, fz + 0.025));
        p.add(Cuboid::new(0.45, 0.06, 0.02), &grille, Transform::from_xyz(x, c.y - 0.04, fz + 0.012));
        // (vent grilles over and under them)
        for k in 0..2 {
            let y = c.y + if k == 0 { 0.26 } else { -0.15 };
            for r in 0..3 {
                p.add(Cuboid::new(0.36, 0.012, 0.01), &grille, Transform::from_xyz(x, y + r as f32 * 0.025, fz + 0.012));
            }
        }
    }
    // ports and lamps along its foot, the badge
    for k in 0..4 {
        p.add(Cuboid::new(0.08, 0.03, 0.01), &grille, Transform::from_xyz(-0.55 + k as f32 * 0.14, c.y - 0.27, fz + 0.012));
    }
    for k in 0..2 {
        p.add(Cuboid::new(0.02, 0.02, 0.01), &amber, Transform::from_xyz(0.25 + k as f32 * 0.05, c.y - 0.2, fz + 0.015));
    }
    p.add(Cuboid::new(0.2, 0.05, 0.01), &steel, Transform::from_xyz(0.0, c.y - 0.2, fz + 0.012));
    // latches on its sides, and the handle up its left flank
    for sx in [-1.0f32, 1.0] {
        p.add(Cuboid::new(0.04, 0.1, 0.08), &steel, Transform::from_xyz(sx * (w * 0.5 + 0.02), c.y, fz - 0.02));
    }
    p.add(Cuboid::new(0.04, 0.45, 0.06), &strap, Transform::from_xyz(-w * 0.5 - 0.03, c.y, c.z));
    // the keyboard, the lid let down in front: khaki under, its keys up
    let lid = Vec3::new(0.0, c.y - h * 0.5 + 0.04, fz + 0.38);
    p.add(Cuboid::new(w - 0.04, 0.06, 0.7), &khaki, Transform::from_translation(lid));
    p.add(Cuboid::new(w - 0.14, 0.01, 0.6), &face, Transform::from_translation(lid + Vec3::Y * 0.032));
    for r in 0..4 {
        for k in 0..11 {
            p.add(Cuboid::new(0.058, 0.03, 0.055), &keys, Transform::from_translation(lid + Vec3::new(-0.6 + k as f32 * 0.066 + r as f32 * 0.016, 0.05, -0.16 + r as f32 * 0.066)));
        }
    }
    p.add(Cuboid::new(0.4, 0.03, 0.055), &keys, Transform::from_translation(lid + Vec3::new(-0.2, 0.05, 0.12)));
    for r in 0..4 {
        for k in 0..3 {
            p.add(Cuboid::new(0.055, 0.03, 0.055), &keys, Transform::from_translation(lid + Vec3::new(0.38 + k as f32 * 0.064, 0.05, -0.16 + r as f32 * 0.066)));
        }
    }
    // (the hinges, and the strap across the join)
    for sx in [-0.6f32, 0.6] {
        p.add(Cylinder::new(0.025, 0.12), &steel, Transform::from_xyz(sx, lid.y + 0.02, fz + 0.03).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    }
    p.add(Cuboid::new(0.1, 0.2, 0.04), &strap, Transform::from_xyz(0.0, c.y - 0.25, fz + 0.04));
    // a Mk2's modem on its right flank, lamps lit, an antenna
    if mk >= 2 {
        let m = Vec3::new(w * 0.5 + 0.12, c.y - 0.05, c.z);
        p.add(Cuboid::new(0.2, 0.4, 0.5), &khaki, Transform::from_translation(m));
        for k in 0..5 {
            let l = if k % 2 == 0 { &red } else { &amber };
            p.add(Cuboid::new(0.01, 0.02, 0.02), l, Transform::from_translation(m + Vec3::new(0.105, 0.12 - k as f32 * 0.05, 0.15)));
        }
        p.rod(m + Vec3::Y * 0.2, m + Vec3::new(0.05, 0.75, -0.1), 0.01, &steel);
    }
    1.5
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
