//! A drone's model (the pod), and its cradle in a ship's external slot.

use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, TAU};

/// Where a drone's cradle sits in external slot `slot` of ship design
/// `f`: on the hull, turned as the drone in it is.
pub fn cradle_mount(f: &crate::ships::ShipSpec, slot: usize) -> Transform {
    let (at, out) = crate::ship_model::hardpoint(f, slot);
    Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::NEG_Z, -out))
}

/// how high a drone's cradle holds its plate off the hull, m; and from
/// the drone's middle down to the hull under it
pub const CRADLE_H: f32 = 0.2 * SCALE;
pub const CRADLE_DROP: f32 = TOP_Z + CRADLE_H;

/// A drone's cradle (part of the drone: fitted with it, left on the hull
/// while it is out): which ship model (and which of its drones) it is
/// for; its jaws (how far open), its lights, its umbilical.
#[derive(Component)]
pub struct DockJaw {
    pub owner: Entity,
    pub drone: usize,
    pub base: Quat,
    pub open: f32,
}
#[derive(Component)]
pub struct DockLamp {
    pub owner: Entity,
    pub drone: usize,
    pub green: Handle<StandardMaterial>,
    pub amber: Handle<StandardMaterial>,
}
#[derive(Component)]
pub struct DockHose {
    pub owner: Entity,
    pub drone: usize,
}

/// The drone's cradle under `root` (at the hull, the drone's frame: out
/// along +Z): a low eight-sided plinth trimmed in the model's colour,
/// status lights round it (green, the drone aboard; amber, out); a
/// receiving collar its plate drops into; four jointed arms with pistons
/// out on the diagonals to the cage's lower corners, their jaws closing
/// over them (open while it is away); an umbilical (fuel and power) to a
/// coupling on its leg. `owner`, its ship model and which drone: for the
/// jaws, the lights and the hose to follow it.
pub fn build_cradle(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, mk: u8, owner: Option<(Entity, usize)>) {
    let mk = mk.clamp(1, 5);
    let mat = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], metallic: f32, rough: f32| {
        materials.add(StandardMaterial { base_color: Color::srgb(rgb[0], rgb[1], rgb[2]), metallic, perceptual_roughness: rough, ..default() })
    };
    let trim = mat(materials, crate::modules::trim(crate::modules::Kind::Drone, mk), 0.4, 0.45);
    let steel = mat(materials, [0.7, 0.71, 0.74], 0.45, 0.35);
    let dark = mat(materials, [0.22, 0.23, 0.25], 0.5, 0.45);
    let black = mat(materials, [0.04, 0.04, 0.05], 0.3, 0.6);
    let arm_m = mat(materials, [0.05, 0.05, 0.06], 0.5, 0.45);
    let green = materials.add(StandardMaterial { base_color: Color::srgb(0.05, 0.2, 0.08), emissive: LinearRgba::rgb(0.2, 1.6, 0.4), ..default() });
    let amber = materials.add(StandardMaterial { base_color: Color::srgb(0.2, 0.12, 0.02), emissive: LinearRgba::rgb(1.6, 0.9, 0.1), ..default() });
    let model = commands.spawn((Transform::from_scale(Vec3::splat(SCALE)), Visibility::Inherited)).id();
    commands.entity(root).add_child(model);
    let (owner_e, drone) = owner.unwrap_or((Entity::PLACEHOLDER, usize::MAX));
    let mut add = |commands: &mut Commands, parent: Entity, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr)).id();
        commands.entity(parent).add_child(e);
        e
    };
    // (designed Y up, out from the hull; here out is +Z)
    let g = |v: Vec3| Vec3::new(v.x, -v.z, v.y);
    let rod = |a: Vec3, b: Vec3, rad: f32| {
        let (a, b) = (g(a), g(b));
        let d = b - a;
        (Mesh::from(Cylinder::new(rad, d.length())), Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize())))
    };
    let upright = Quat::from_rotation_x(FRAC_PI_2);
    let at = |v: Vec3| Transform::from_translation(g(v));
    // the drone's middle over the hull, and its plate's height
    let dock_y = 0.2 + TOP_Z / SCALE;

    // the plinth (sunk into the hull, for its curve), its trim, its lights
    add(commands, model, ConicalFrustum { radius_top: 0.48, radius_bottom: 0.55, height: 0.44 }.mesh().resolution(8).build(), &dark, at(Vec3::new(0.0, -0.06, 0.0)).with_rotation(upright * Quat::from_rotation_y(std::f32::consts::PI / 8.0)));
    add(commands, model, Mesh::from(Torus::new(0.485, 0.51)), &trim, at(Vec3::new(0.0, 0.12, 0.0)).with_rotation(upright));
    for k in 0..4 {
        let a = k as f32 / 4.0 * TAU + TAU / 8.0;
        let p = Vec3::new(a.cos() * 0.5, 0.06, a.sin() * 0.5);
        let e = add(commands, model, Mesh::from(Cuboid::new(0.06, 0.03, 0.03)), &green, Transform::from_translation(g(p)).looking_at(g(Vec3::new(0.0, 0.06, 0.0)), Vec3::Z));
        commands.entity(e).insert(DockLamp { owner: owner_e, drone, green: green.clone(), amber: amber.clone() });
    }
    // the receiving collar: a ring, the dark well the plate drops into
    add(commands, model, Mesh::from(Cylinder::new(0.32, 0.06)), &steel, at(Vec3::new(0.0, 0.19, 0.0)).with_rotation(upright));
    add(commands, model, Mesh::from(Cylinder::new(0.235, 0.02)), &black, at(Vec3::new(0.0, 0.215, 0.0)).with_rotation(upright));
    add(commands, model, Mesh::from(Torus::new(0.254, 0.286)), &dark, at(Vec3::new(0.0, 0.22, 0.0)).with_rotation(upright));

    // the cradle arms, to the cage's lower corners (the die's cube corners)
    const S: f32 = 0.44;
    for (x, z) in [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        let c = Vec3::new(x * S, dock_y - S, z * S);
        let out = Vec3::new(x, 0.0, z).normalize();
        let h = (c.x * c.x + c.z * c.z).sqrt();
        let foot = out * 0.46 + Vec3::Y * 0.12;
        let knee = out * (h + 0.16) + Vec3::Y * (c.y - 0.22);
        let top = out * (h + 0.07) + Vec3::Y * (c.y - 0.02);
        add(commands, model, Mesh::from(Cuboid::new(0.1, 0.08, 0.14)), &dark, Transform::from_translation(g(foot + Vec3::Y * 0.02)).looking_to(g(out), Vec3::Z));
        let (m, t) = rod(foot, knee, 0.026);
        add(commands, model, m, &arm_m, t);
        let (m, t) = rod(knee, top, 0.022);
        add(commands, model, m, &arm_m, t);
        let (m, t) = rod(foot.lerp(knee, 0.15) + Vec3::Y * 0.02, knee.lerp(top, 0.4), 0.012);
        add(commands, model, m, &steel, t);
        add(commands, model, Sphere::new(0.035).mesh().uv(12, 8), &dark, at(knee));
        // the jaw: hinged at the arm's top, a cup and a lip closing over
        // the corner (turned back, open)
        let base = Transform::from_translation(g(top)).looking_to(g(-out), Vec3::Z).rotation;
        let jaw = commands.spawn((Transform::from_translation(g(top)).with_rotation(base), Visibility::Inherited, DockJaw { owner: owner_e, drone, base, open: 0.0 })).id();
        commands.entity(model).add_child(jaw);
        add(commands, jaw, Mesh::from(Cuboid::new(0.11, 0.05, 0.12)), &trim, Transform::from_xyz(0.0, 0.0, -0.05));
        add(commands, jaw, Mesh::from(Cuboid::new(0.11, 0.09, 0.025)), &dark, Transform::from_xyz(0.0, 0.04, -0.11));
    }

    // the umbilical: a hose off the plinth up to a coupling on the leg
    let pts = [Vec3::new(-0.38, 0.16, 0.18), Vec3::new(-0.42, 0.38, 0.12), Vec3::new(-0.2, 0.45, 0.06), Vec3::new(-0.07, dock_y - 0.712 + 0.12, 0.0)];
    for w in pts.windows(2) {
        let (m, t) = rod(w[0], w[1], 0.022);
        let e = add(commands, model, m, &black, t);
        commands.entity(e).insert(DockHose { owner: owner_e, drone });
        let e = add(commands, model, Sphere::new(0.022).mesh().uv(8, 6), &black, at(w[1]));
        commands.entity(e).insert(DockHose { owner: owner_e, drone });
    }
    let e = add(commands, model, Mesh::from(Cylinder::new(0.035, 0.06)), &trim, at(pts[3]).with_rotation(Quat::from_rotation_z(FRAC_PI_2)));
    commands.entity(e).insert(DockHose { owner: owner_e, drone });
}

/// The drone's main engine's flame, and an attitude jet's puff (which
/// way its exhaust goes, in the drone's frame); which drone.
#[derive(Component)]
pub struct DronePlume(pub usize);
#[derive(Component)]
pub struct DronePuff(pub usize, pub Vec3);

/// How a drone's model is built: a working drone's (which, with its
/// flames), or a still one (a picture of one).
#[derive(Clone, Copy)]
pub enum PodUse {
    Live(usize),
    Still,
}

/// from the drone's middle to its flat top (the docking plate it pushes a
/// container with, and turns to the rock it mines), m
pub const TOP_Z: f32 = 0.8 * SCALE;
/// the drone's size against the design it is built to (its parts' sizes
/// below)
pub const SCALE: f32 = 0.81;

/// A drone under `root`: its middle at the origin, its docking plate at
/// -Z, its arms up +Z, its eye looking out along -Y and a little down.
/// Worked live, with its thrusters' flames (hidden until they fire).
///
/// A dark sphere with one dark red eye, caged in a steel wire twelve-sided
/// die (a dodecahedron, its edges doubled, a node at each corner); a hub on
/// top of the sphere, and from it four dark lattice arms, tapering, out
/// through the die's four upper corners on the diagonals, each ending in a
/// thruster block that fires every way (out, both sides, up and down: the
/// up ones its main push, plate first); the docking plate under the die on
/// a mast off the sphere; an antenna up off the hub. The eye looks out
/// through the middle of one of the die's faces. The arms' trim is the
/// model's colour.
pub fn build_pod(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, use_: PodUse, mk: u8) {
    // (built at full size under a child scaled down to the drone's own)
    let model = commands.spawn((Transform::from_scale(Vec3::splat(SCALE)), Visibility::Inherited)).id();
    commands.entity(root).add_child(model);
    const PLATE: f32 = TOP_Z / SCALE;
    use std::f32::consts::PI;
    let mk = mk.clamp(1, 5);
    let mat = |materials: &mut Assets<StandardMaterial>, rgb: [f32; 3], metallic: f32, rough: f32| {
        materials.add(StandardMaterial { base_color: Color::srgb(rgb[0], rgb[1], rgb[2]), metallic, perceptual_roughness: rough, ..default() })
    };
    // (a faction's own make in its colours: Deepcore's orange, Halvorsen's
    // yellow, on the thruster blocks)
    let body = match mk {
        4 => [0.95, 0.62, 0.38],
        5 => [0.95, 0.88, 0.55],
        _ => [0.88, 0.88, 0.86],
    };
    let hull = mat(materials, body, 0.15, 0.55);
    let trim = {
        let c = crate::modules::trim(crate::modules::Kind::Drone, mk);
        mat(materials, c, 0.4, 0.45)
    };
    let graphite = mat(materials, [0.16, 0.17, 0.18], 0.75, 0.38);
    let steel = mat(materials, [0.7, 0.71, 0.74], 0.45, 0.35);
    let dark = mat(materials, [0.22, 0.23, 0.25], 0.5, 0.45);
    let black = mat(materials, [0.04, 0.04, 0.05], 0.3, 0.6);
    let arm_m = mat(materials, [0.05, 0.05, 0.06], 0.5, 0.45);
    let brace_m = mat(materials, [0.03, 0.03, 0.035], 0.4, 0.5);
    let eye_m = materials.add(StandardMaterial {
        base_color: Color::srgb(0.2, 0.01, 0.015),
        emissive: LinearRgba::rgb(0.05, 0.0, 0.0),
        metallic: 0.2,
        perceptual_roughness: 0.1,
        clearcoat: 1.0,
        clearcoat_perceptual_roughness: 0.05,
        ..default()
    });
    let pupil_m = materials.add(StandardMaterial { base_color: Color::srgb(0.05, 0.0, 0.0), emissive: LinearRgba::rgb(0.18, 0.0, 0.0), perceptual_roughness: 0.2, ..default() });
    let mut add_to = |commands: &mut Commands, parent: Entity, mesh: Mesh, m: &Handle<StandardMaterial>, tr: Transform| {
        let e = commands.spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(m.clone()), tr, NotShadowCaster)).id();
        commands.entity(parent).add_child(e);
    };
    // (designed Y up, the eye out along +Z; here up is +Z, the eye -Y)
    let g = |v: Vec3| Vec3::new(v.x, -v.z, v.y);
    let rod = |a: Vec3, b: Vec3, rad: f32| {
        let (a, b) = (g(a), g(b));
        let d = b - a;
        (Mesh::from(Cylinder::new(rad, d.length())), Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize())))
    };
    // a cylinder or ring standing on the design's Y (up)
    let upright = Quat::from_rotation_x(FRAC_PI_2);
    let at = |v: Vec3| Transform::from_translation(g(v));

    // ---- the sphere: a seam round its middle, panel rings
    const R: f32 = 0.4;
    add_to(commands, model, Sphere::new(R).mesh().uv(40, 24), &graphite, Transform::default());
    add_to(commands, model, Mesh::from(Torus::new(R - 0.01, R + 0.012)), &black, Transform::default().with_rotation(upright));
    for y in [-0.22f32, 0.22] {
        let rr = (R * R - y * y).sqrt();
        add_to(commands, model, Mesh::from(Torus::new(rr - 0.004, rr + 0.008)), &black, at(Vec3::new(0.0, y, 0.0)).with_rotation(upright));
    }

    // ---- the cage: the die's corners (turned so a face looks out the
    // front, down at 32 degrees: the eye's window)
    const PHI: f32 = 1.618_034;
    const S: f32 = 0.44;
    let turn = Quat::from_axis_angle(Vec3::Y, -FRAC_PI_2);
    let mut die: Vec<Vec3> = Vec::new();
    for a in [-1.0f32, 1.0] {
        for b in [-1.0f32, 1.0] {
            die.push(Vec3::new(0.0, a / PHI, b * PHI));
            die.push(Vec3::new(a / PHI, b * PHI, 0.0));
            die.push(Vec3::new(a * PHI, 0.0, b / PHI));
            for c in [-1.0f32, 1.0] {
                die.push(Vec3::new(a, b, c));
            }
        }
    }
    let die: Vec<Vec3> = die.into_iter().map(|v| turn * (v * S)).collect();
    let edge = 2.0 * S / PHI;
    for i in 0..die.len() {
        for j in i + 1..die.len() {
            if (die[i].distance(die[j]) - edge).abs() < 1e-3 {
                let (m, tr) = rod(die[i], die[j], 0.016);
                add_to(commands, model, m, &steel, tr);
                // a finer wire just inside, the edge doubled
                let mid = (die[i] + die[j]) * 0.5;
                let (m, tr) = rod(die[i].lerp(mid, 0.12) * 0.93, die[j].lerp(mid, 0.12) * 0.93, 0.007);
                add_to(commands, model, m, &dark, tr);
            }
        }
    }
    for &v in &die {
        add_to(commands, model, Sphere::new(0.042).mesh().ico(0).unwrap(), &dark, at(v));
        // (spokes from the corners round its waist to the sphere)
        if v.y.abs() < 1e-3 {
            let (m, tr) = rod(v.normalize() * (R - 0.01), v, 0.014);
            add_to(commands, model, m, &dark, tr);
        }
    }
    let low = PHI * S;

    // ---- the eye: out through the middle of that face, a socket, the
    // dark red lens, its pupil
    {
        let look = g(Vec3::new(0.0, -1.0, PHI).normalize());
        let eye = commands.spawn((Transform::from_rotation(Quat::from_rotation_arc(Vec3::Z, look)), Visibility::Inherited)).id();
        commands.entity(model).add_child(eye);
        let flat = Quat::from_rotation_x(FRAC_PI_2);
        add_to(commands, eye, crate::ship_model::lathe(&[(0.125, R - 0.06), (0.13, R + 0.02)], 32), &dark, Transform::default());
        add_to(commands, eye, Mesh::from(Torus::new(0.112, 0.135)), &steel, Transform::from_xyz(0.0, 0.0, R + 0.02).with_rotation(flat));
        add_to(commands, eye, Mesh::from(Cylinder::new(0.12, 0.01)), &black, Transform::from_xyz(0.0, 0.0, R - 0.03).with_rotation(flat));
        add_to(commands, eye, Sphere::new(0.095).mesh().uv(24, 14), &eye_m, Transform::from_xyz(0.0, 0.0, R - 0.025).with_scale(Vec3::new(1.0, 1.0, 0.55)));
        add_to(commands, eye, Sphere::new(0.032).mesh().uv(16, 10), &pupil_m, Transform::from_xyz(0.0, 0.0, R + 0.02).with_scale(Vec3::new(1.0, 1.0, 0.3)));
        add_to(commands, eye, Mesh::from(Torus::new(0.048, 0.054)), &black, Transform::from_xyz(0.0, 0.0, R + 0.022).with_rotation(flat));
    }

    // ---- the docking plate under the die, on a mast off the sphere; its
    // latches
    {
        let (m, tr) = rod(Vec3::new(0.0, -R + 0.02, 0.0), Vec3::new(0.0, -PLATE + 0.04, 0.0), 0.06);
        add_to(commands, model, m, &dark, tr);
        add_to(commands, model, Mesh::from(Cylinder::new(0.22, 0.05)), &steel, at(Vec3::new(0.0, -PLATE + 0.03, 0.0)).with_rotation(upright));
        add_to(commands, model, Mesh::from(Torus::new(0.155, 0.185)), &black, at(Vec3::new(0.0, -PLATE + 0.005, 0.0)).with_rotation(upright));
        for k in 0..3 {
            let a = k as f32 / 3.0 * TAU;
            add_to(commands, model, Mesh::from(Cuboid::new(0.05, 0.05, 0.035)), &trim, at(Vec3::new(a.cos() * 0.19, -PLATE + 0.01, a.sin() * 0.19)));
        }
        // (Deepcore's Excavator: a ring of cutting teeth round the mast)
        if mk == 4 {
            add_to(commands, model, Mesh::from(Torus::new(0.26, 0.3)), &trim, at(Vec3::new(0.0, -low + 0.02, 0.0)).with_rotation(upright));
            for k in 0..10 {
                let a = k as f32 / 10.0 * TAU;
                let p = Vec3::new(a.cos() * 0.28, -low + 0.02, a.sin() * 0.28);
                add_to(commands, model, crate::ship_model::lathe(&[(0.03, 0.0), (0.0, 0.1)], 8), &steel, Transform::from_translation(g(p)).with_rotation(Quat::from_rotation_arc(Vec3::Z, Vec3::NEG_Z)));
            }
        }
    }

    // ---- the hub on top of the sphere
    const HUB: f32 = 0.17;
    add_to(commands, model, Mesh::from(ConicalFrustum { radius_top: HUB, radius_bottom: HUB + 0.02, height: 0.13 }), &arm_m, at(Vec3::new(0.0, S - 0.005, 0.0)).with_rotation(upright));
    add_to(commands, model, Mesh::from(Cylinder::new(HUB - 0.02, 0.03)), &dark, at(Vec3::new(0.0, S + 0.075, 0.0)).with_rotation(upright));
    add_to(commands, model, Mesh::from(Cylinder::new(HUB + 0.005, 0.02)), &trim, at(Vec3::new(0.0, S - 0.03, 0.0)).with_rotation(upright));
    {
        let (m, tr) = rod(Vec3::new(0.0, R - 0.06, 0.0), Vec3::new(0.0, S - 0.05, 0.0), 0.11);
        add_to(commands, model, m, &dark, tr);
    }
    // the antenna off it (longer, the better the model), a dish on a
    // Longreach's
    let ant = [0.0, 0.7, 0.85, 1.0, 0.85, 1.4][mk as usize];
    {
        let foot = Vec3::new(0.0, S + 0.09, -0.06);
        let tip = foot + Vec3::new(0.0, ant, -0.15 * ant);
        let (m, tr) = rod(foot, tip, 0.007);
        add_to(commands, model, m, &steel, tr);
        add_to(commands, model, Sphere::new(0.02).mesh().uv(8, 6), &trim, at(tip));
        if mk == 5 {
            add_to(commands, model, crate::ship_model::lathe(&[(0.02, 0.0), (0.14, 0.04), (0.2, 0.09)], 20), &steel, at(tip - Vec3::new(0.0, 0.25, -0.04)));
        }
        if mk >= 2 && mk != 5 {
            // a small dish on the hub's side
            let p = Vec3::new(0.0, S + 0.04, HUB + 0.05);
            add_to(commands, model, crate::ship_model::lathe(&[(0.015, 0.0), (0.08, 0.025), (0.11, 0.055)], 16), &steel, Transform::from_translation(g(p)).with_rotation(Quat::from_rotation_arc(Vec3::Z, g(Vec3::new(0.0, 0.6, 1.0).normalize()))));
        }
    }

    // ---- the arms: out from the hub through the die's upper corners
    let mut plumes: Vec<(Vec3, Vec3)> = Vec::new();
    let mut jets: Vec<(Vec3, Vec3)> = Vec::new();
    let reach = PHI * S + 0.8;
    let up = Vec3::Y;
    for &v in die.iter().filter(|v| (v.y - S).abs() < 1e-3) {
        let out = Vec3::new(v.x, 0.0, v.z).normalize();
        let side = Vec3::new(-out.z, 0.0, out.x);
        let from = out * (HUB - 0.04) + up * S;
        let to = out * reach + up * S;
        let face = |p: Vec3| Transform::from_translation(g(p)).looking_to(g(out), g(up));
        // the shoulder: a knuckle across, trim caps, cheek plates
        {
            let k = from + out * 0.05;
            add_to(commands, model, Mesh::from(Cylinder::new(0.055, 0.17)), &dark, Transform::from_translation(g(k)).with_rotation(Quat::from_rotation_arc(Vec3::Y, g(side))));
            for sgn in [-1.0f32, 1.0] {
                add_to(commands, model, Mesh::from(Cylinder::new(0.035, 0.02)), &trim, Transform::from_translation(g(k + side * sgn * 0.09)).with_rotation(Quat::from_rotation_arc(Vec3::Y, g(side))));
                add_to(commands, model, Mesh::from(Cuboid::new(0.018, 0.15, 0.2)), &arm_m, face(from + out * 0.11 + side * sgn * 0.072));
            }
        }
        // the truss: three longerons, tapering, a frame at each bay, zigzag
        // braces on its faces
        let a0 = from + out * 0.16;
        let a1 = to - out * 0.08;
        let corner = |t: f32, c: usize| {
            let w = 0.15 + (0.08 - 0.15) * t;
            let p = a0.lerp(a1, t);
            match c {
                0 => p + side * (w / 2.0) + up * (w * 0.3),
                1 => p - side * (w / 2.0) + up * (w * 0.3),
                _ => p - up * (w * 0.6),
            }
        };
        for c in 0..3 {
            let (m, tr) = rod(corner(0.0, c), corner(1.0, c), 0.013);
            add_to(commands, model, m, &arm_m, tr);
        }
        const BAYS: usize = 6;
        for i in 0..=BAYS {
            let t = i as f32 / BAYS as f32;
            for c in 0..3 {
                let (m, tr) = rod(corner(t, c), corner(t, (c + 1) % 3), 0.007);
                add_to(commands, model, m, &black, tr);
            }
            if i < BAYS {
                let t2 = (i + 1) as f32 / BAYS as f32;
                for c in 0..3 {
                    let (p, q) = if i % 2 == 1 { (c, (c + 1) % 3) } else { ((c + 1) % 3, c) };
                    let (m, tr) = rod(corner(t, p), corner(t2, q), 0.006);
                    add_to(commands, model, m, &brace_m, tr);
                }
            }
        }
        // its root faired, a trim stripe over it; a clamp where it runs
        // through the die's corner; a feed line under it; the block's collar
        let f = a0 + out * 0.04 - up * 0.02;
        add_to(commands, model, Mesh::from(Cuboid::new(0.17, 0.16, 0.2)), &arm_m, face(f));
        add_to(commands, model, Mesh::from(Cuboid::new(0.172, 0.03, 0.12)), &trim, face(f + up * 0.07));
        {
            let t = (v - a0).dot(out) / (a1 - a0).dot(out);
            let w = 0.15 + (0.08 - 0.15) * t + 0.04;
            add_to(commands, model, Mesh::from(Cuboid::new(w, w * 0.95, 0.06)), &dark, face(a0.lerp(a1, t) - up * (w * 0.12)));
        }
        let (m, tr) = rod(corner(0.0, 2) - up * 0.03, corner(1.0, 2) - up * 0.03, 0.011);
        add_to(commands, model, m, &black, tr);
        let (m, tr) = rod(to - out * 0.08, to, 0.065);
        add_to(commands, model, m, &dark, tr);

        // the block: its housing, a trim band round it, dark corner posts,
        // and a thruster on each face but the arm's
        let c = to + out * 0.08;
        let block = commands.spawn((face(c).looking_to(g(-out), g(up)), Visibility::Inherited)).id();
        commands.entity(model).add_child(block);
        // (in the block's frame: +Z out, +Y up)
        add_to(commands, block, Mesh::from(Cuboid::new(0.2, 0.2, 0.2)), &hull, Transform::default());
        add_to(commands, block, Mesh::from(Cuboid::new(0.206, 0.04, 0.206)), &trim, Transform::default());
        for (x, z) in [(-1.0f32, -1.0f32), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            add_to(commands, block, Mesh::from(Cuboid::new(0.03, 0.21, 0.03)), &dark, Transform::from_xyz(x * 0.1, 0.0, z * 0.1));
        }
        let nozzle = crate::ship_model::lathe(&(0..=8).map(|i| { let t = i as f32 / 8.0; (0.016 + 0.026 * t * t, t * 0.07) }).collect::<Vec<_>>(), 16);
        let block_rot = Transform::from_translation(g(c)).looking_to(g(-out), g(up)).rotation;
        for d in [Vec3::Z, Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
            let q = Quat::from_rotation_arc(Vec3::Z, d);
            add_to(commands, block, Mesh::from(Cylinder::new(0.045, 0.02)), &dark, Transform::from_translation(d * 0.105).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)));
            add_to(commands, block, nozzle.clone(), &steel, Transform::from_translation(d * 0.11).with_rotation(q));
            // (where its flame starts, and which way, in the drone's frame)
            let tip = g(c) + block_rot * (d * 0.18);
            let dir = block_rot * d;
            if d == Vec3::Y { plumes.push((tip, dir)) } else { jets.push((tip, dir)) }
        }
    }
    let _ = PI;

    let PodUse::Live(drone) = use_ else { return };
    let puff = meshes.add(crate::ship_model::puff());
    let flame_mat = crate::ship_model::flame_material(materials);
    for (p, d) in plumes {
        let e = commands
            .spawn((Mesh3d(puff.clone()), MeshMaterial3d(flame_mat.clone()), Transform::from_translation(p).with_rotation(Quat::from_rotation_arc(Vec3::Z, d)), Visibility::Hidden, NotShadowCaster, DronePlume(drone)))
            .id();
        commands.entity(model).add_child(e);
    }
    for (p, d) in jets {
        let e = commands
            .spawn((Mesh3d(puff.clone()), MeshMaterial3d(flame_mat.clone()), Transform::from_translation(p).with_rotation(Quat::from_rotation_arc(Vec3::Z, d)), Visibility::Hidden, NotShadowCaster, DronePuff(drone, d)))
            .id();
        commands.entity(model).add_child(e);
    }
}
