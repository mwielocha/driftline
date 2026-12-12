//! Visible damage: the worse a ship's or an object's hull, the more it
//! shows. Marks laid flat on the hull (hi-res pictures with their own
//! alpha: scorches, scratches, torn breaches; `textures::wound`), each
//! ship or object its own, always in the same places, coming in order as
//! the hull falls (scorches and scratches first, breaches later) and gone
//! again when it is mended. From the breaches sparks spit now and then,
//! the more often the worse it is; badly holed, smoke vents from them.
//! On ships the marks lie on the body's plating, clear of the external
//! slots; on objects on their body's faces.

use crate::textures::{self, Wound};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use std::collections::HashMap;

/// marks at most on a ship or an object (all of them at no hull left)
const MARKS: usize = 12;
/// the kinds of mark, in the order they come
const ORDER: [Wound; MARKS] = [
    Wound::Scorch,
    Wound::Scratches,
    Wound::Scorch,
    Wound::Breach,
    Wound::Scratches,
    Wound::Scorch,
    Wound::Breach,
    Wound::Scratches,
    Wound::Breach,
    Wound::Scorch,
    Wound::Breach,
    Wound::Breach,
];
/// pictures of each kind (marks of a kind take them in turn)
const VARIANTS: u64 = 3;
/// below this much hull, the breaches smoke
const SMOKING: f32 = 0.35;
/// at most this many sparks and puffs about at once
const MOST_BITS: usize = 500;

/// The marks' materials, made once.
#[derive(Resource, Default)]
pub struct WoundLook {
    mats: HashMap<(Wound, u64), Handle<StandardMaterial>>,
    spark: Option<(Handle<Mesh>, Handle<StandardMaterial>)>,
    puff: Option<(Handle<Mesh>, Vec<Handle<StandardMaterial>>)>,
}

impl WoundLook {
    fn mat(&mut self, kind: Wound, v: u64, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) -> Handle<StandardMaterial> {
        self.mats
            .entry((kind, v))
            .or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color_texture: Some(images.add(textures::wound(kind, 0x3A7 + v * 7919 + kind as u64 * 104_729))),
                    alpha_mode: AlphaMode::Blend,
                    metallic: if kind == Wound::Scratches { 0.7 } else { 0.1 },
                    perceptual_roughness: if kind == Wound::Scratches { 0.35 } else { 0.95 },
                    cull_mode: None,
                    ..default()
                })
            })
            .clone()
    }
}

/// A model showing its damage: which it is (its hull's owner) and the
/// marks it has so far.
#[derive(Component, Default)]
pub struct Wounds {
    marks: Vec<Entity>,
}

/// a mark on a hull; a breach spits sparks (where on its model, and which
/// way out)
#[derive(Component)]
pub struct Mark {
    breach: bool,
    at: Vec3,
    out: Vec3,
}

#[derive(Component)]
pub struct Spark {
    vel: Vec3,
    age: f32,
    life: f32,
}

#[derive(Component)]
pub struct Puff {
    vel: Vec3,
    age: f32,
    life: f32,
    size: f32,
}

/// Where a model's marks go, in its own frame, in the order they come:
/// for each the patch's mesh and its place, and the spot and way out for
/// its sparks.
struct Spot {
    mesh: Mesh,
    tr: Transform,
    at: Vec3,
    out: Vec3,
}

/// a little hash, for placing marks the same way every time
fn h(seed: u64, k: u64) -> f32 {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ k.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    (x & 0xFFFF) as f32 / 65535.0
}

/// A ship's marks: on its body's segments, anywhere round them but where
/// an external slot stands.
fn ship_spots(class: usize, seed: u64) -> Vec<Spot> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let spec = crate::ships::CLASSES[class].spec();
    let rows = spec.body_rows().max(1);
    (0..MARKS)
        .map(|i| {
            // (anywhere round the body, but not on a slot's place: tried
            // until clear, else in the gap low on a flank no slot uses)
            let clear = |k: usize, z: f32, ang: f32| {
                let (_, _, rad) = spec.body_seg(k);
                (0..spec.ports).all(|p| {
                    let (at, out) = models::ship_model::hardpoint(spec, p);
                    let d = (ang - out.y.atan2(out.x)).rem_euclid(2.0 * PI);
                    d.min(2.0 * PI - d) * rad > 0.9 || (z - at.z).abs() > 1.6
                })
            };
            let mut pick = None;
            for t in 0..24u64 {
                let k = (h(seed, i as u64 * 7 + t * 1000) * rows as f32) as usize % rows;
                let (a, b, _) = spec.body_seg(k);
                let z = a + 0.5 + (b - a - 1.0).max(0.0) * h(seed, i as u64 * 7 + 1 + t * 1000);
                let ang = -PI + 2.0 * PI * h(seed, i as u64 * 7 + 2 + t * 1000);
                if clear(k, z, ang) {
                    pick = Some((k, z, ang));
                    break;
                }
            }
            let (k, z, ang) = pick.unwrap_or_else(|| {
                let k = (h(seed, i as u64 * 7) * rows as f32) as usize % rows;
                let (a, b, _) = spec.body_seg(k);
                let gap = if h(seed, i as u64 * 7 + 2) < 0.5 { -0.75 * PI } else { -0.25 * PI };
                (k, a + 0.5 + (b - a - 1.0).max(0.0) * h(seed, i as u64 * 7 + 1), gap + (h(seed, i as u64 * 7 + 3) - 0.5) * 2.0 * (0.25 * PI - 0.45))
            });
            let (a, b, rad) = spec.body_seg(k);
            // (no longer than its section, nor over its ends: a mark
            // hanging off a section's end stood out in space past a
            // narrower one)
            let size = (rad * match ORDER[i] {
                Wound::Scorch => 1.1,
                Wound::Scratches => 0.85,
                Wound::Breach => 0.5,
            })
            .min((b - a) * 0.9);
            let z = z.clamp(a + size * 0.5, (b - size * 0.5).max(a + size * 0.5));
            let r = rad + 0.03 + 0.002 * i as f32;
            let out = Vec3::new(ang.cos(), ang.sin(), 0.0);
            Spot {
                // (turned its own way on the hull by its picture, the patch
                // itself kept round the hull's axis, lying on it)
                mesh: hull_patch(r, size, h(seed, i as u64 * 7 + 5) * std::f32::consts::TAU),
                tr: Transform::from_xyz(0.0, 0.0, z).with_rotation(Quat::from_rotation_z(ang - FRAC_PI_2)),
                at: out * r + Vec3::Z * z,
                out,
            }
        })
        .collect()
}

/// A mark's patch, `size` square, wrapped round a hull `r` round (as
/// decals::curved_patch, finer), its picture turned `turn` on it (what
/// falls outside the picture is its clear edge).
fn hull_patch(r: f32, size: f32, turn: f32) -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let n = 16usize;
    let span = size / r;
    let (c, s) = (turn.cos(), turn.sin());
    let (mut pos, mut nrm, mut uv, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for i in 0..=n {
        let u = i as f32 / n as f32;
        let a = (u - 0.5) * span;
        let out = Vec3::new(a.sin(), a.cos(), 0.0);
        for j in 0..=n {
            let v = j as f32 / n as f32;
            pos.push((out * r + Vec3::Z * (v - 0.5) * size).to_array());
            nrm.push(out.to_array());
            let (x, y) = (u - 0.5, v - 0.5);
            uv.push([0.5 + x * c - y * s, 0.5 + x * s + y * c]);
        }
    }
    let m = (n + 1) as u32;
    for i in 0..n as u32 {
        for j in 0..n as u32 {
            let b = i * m + j;
            idx.extend([b, b + m, b + 1, b + 1, b + m, b + m + 1]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}

/// An object's marks: flat on its body's faces round its sides.
fn object_spots(kind: crate::objects::ObjKind, id: u32) -> Vec<Spot> {
    use std::f32::consts::TAU;
    let p = models::object_model::plan(kind, id);
    let (hh, c) = (p.half, p.at);
    let seed = p.seed ^ 0xDA3A;
    (0..MARKS)
        .map(|i| {
            // (a face: a box's four sides; a prism's or drum's, round it)
            let (out, dist, width) = if p.sides == 4 {
                let f = (h(seed, i as u64 * 5) * 4.0) as usize % 4;
                let n = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z][f];
                let (d, w) = if f < 2 { (hh.x, hh.z) } else { (hh.z, hh.x) };
                (n, d, w * 2.0)
            } else {
                let f = (h(seed, i as u64 * 5) * p.sides as f32) as u32 % p.sides;
                let a = f as f32 / p.sides as f32 * TAU;
                let n = Vec3::new(a.cos(), 0.0, a.sin());
                let d = hh.x * (std::f32::consts::PI / p.sides as f32).cos();
                let w = 2.0 * hh.x * (std::f32::consts::PI / p.sides as f32).sin();
                (n, d, w)
            };
            let size = (hh.y * 1.4).min(width * 0.95) * match ORDER[i] {
                Wound::Scorch => 1.0,
                Wound::Scratches => 0.85,
                Wound::Breach => 0.6,
            };
            let across = Vec3::Y.cross(out);
            let off = across * (h(seed, i as u64 * 5 + 1) - 0.5) * (width - size).max(0.0) + Vec3::Y * (h(seed, i as u64 * 5 + 2) - 0.5) * (hh.y * 2.0 - size).max(0.0);
            let at = c + out * (dist + 0.02 + 0.002 * i as f32) + off;
            Spot {
                mesh: Rectangle::new(size, size).into(),
                tr: Transform::from_translation(at).with_rotation(Quat::from_rotation_arc(Vec3::Z, out) * Quat::from_rotation_z(h(seed, i as u64 * 5 + 3) * 6.28)),
                at,
                out,
            }
        })
        .collect()
}

/// how many marks a hull this whole shows
fn marks_for(hull: f32) -> usize {
    (((1.0 - hull.clamp(0.0, 1.0)) * MARKS as f32) + 0.3).floor() as usize
}

/// Bring each model's marks into line with its hull: the player's ship,
/// the traffic's, the objects in space.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn marks(
    mut commands: Commands,
    mut look: ResMut<WoundLook>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    ship: Res<crate::player::Ship>,
    fleet: Res<crate::npc::Fleet>,
    own: Query<(Entity, Option<&Wounds>), With<crate::ship_model::ShipModel>>,
    npcs: Query<(Entity, &crate::npc::NpcModel, Option<&Wounds>)>,
    objs: Query<(Entity, &crate::objects::ObjModel, Option<&Wounds>)>,
    alive: Query<(), With<Mark>>,
) {
    // (each model: its hull, and where its marks go)
    let mut todo: Vec<(Entity, Option<&Wounds>, f32, Box<dyn Fn() -> Vec<Spot>>)> = Vec::new();
    if let Ok((e, w)) = own.single() {
        let class = ship.class;
        todo.push((e, w, if ship.wrecked.is_some() { 1.0 } else { ship.hull }, Box::new(move || ship_spots(class, 0x5EED + class as u64))));
    }
    for (e, m, w) in npcs.iter() {
        let Some(n) = fleet.npc(m.0) else { continue };
        let (class, id) = (n.class, m.0);
        todo.push((e, w, n.hull, Box::new(move || ship_spots(class, id as u64))));
    }
    for (e, m, w) in objs.iter() {
        let Some(o) = ship.objects.iter().find(|o| o.id == m.0) else { continue };
        let (kind, id) = (o.kind, m.0);
        todo.push((e, w, o.hull, Box::new(move || object_spots(kind, id))));
    }
    for (root, wounds, hull, spots) in todo {
        let want = marks_for(hull);
        // (a model built afresh has lost its marks: start over)
        let mut have: Vec<Entity> = wounds.map_or(Vec::new(), |w| w.marks.iter().copied().filter(|&m| alive.get(m).is_ok()).collect());
        if have.len() == want && wounds.is_some_and(|w| w.marks.len() == have.len()) {
            continue;
        }
        if have.len() > want {
            for m in have.drain(want..) {
                commands.entity(m).despawn();
            }
        } else if have.len() < want {
            let spots = spots();
            for (i, s) in spots.into_iter().enumerate().take(want).skip(have.len()) {
                let kind = ORDER[i];
                let mat = look.mat(kind, i as u64 % VARIANTS, &mut materials, &mut images);
                let m = commands
                    .spawn((Mesh3d(meshes.add(s.mesh)), MeshMaterial3d(mat), s.tr, NotShadowCaster, bevy::light::NotShadowReceiver, Mark { breach: kind == Wound::Breach, at: s.at, out: s.out }))
                    .id();
                commands.entity(root).add_child(m);
                have.push(m);
            }
        }
        commands.entity(root).insert(Wounds { marks: have });
    }
}

/// Sparks spitting from the breaches, and smoke venting from them when
/// the hull is badly holed; each moving off and fading.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sparks(
    mut commands: Commands,
    time: Res<Time>,
    mut look: ResMut<WoundLook>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    ship: Res<crate::player::Ship>,
    fleet: Res<crate::npc::Fleet>,
    camera: Query<&GlobalTransform, With<crate::player::ShipCamera>>,
    globals: Query<&GlobalTransform, Without<crate::player::ShipCamera>>,
    roots: Query<(Option<&crate::ship_model::ShipModel>, Option<&crate::npc::NpcModel>, Option<&crate::objects::ObjModel>)>,
    marks: Query<(&Mark, &ChildOf)>,
    mut sparks: Query<(Entity, &mut Spark, &mut Transform), Without<Puff>>,
    mut puffs: Query<(Entity, &mut Puff, &mut Transform, &mut MeshMaterial3d<StandardMaterial>, &ChildOf), Without<Spark>>,
    mut tick: Local<u64>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    *tick = tick.wrapping_add(1);
    if look.spark.is_none() {
        look.spark = Some((
            meshes.add(Sphere::new(0.035).mesh().ico(1).unwrap()),
            materials.add(StandardMaterial { base_color: Color::srgb(1.0, 0.8, 0.4), emissive: LinearRgba::rgb(30.0, 16.0, 5.0), unlit: true, ..default() }),
        ));
        // (smoke: a soft round puff, turned to the camera, thinning as it
        // spreads)
        let soft = models::ship_model::halo_image(&mut images);
        look.puff = Some((
            meshes.add(Rectangle::new(1.0, 1.0)),
            (0..6).map(|k| materials.add(StandardMaterial { base_color: Color::srgba(0.36, 0.35, 0.34, 0.5 * (1.0 - k as f32 / 6.0)), base_color_texture: Some(soft.clone()), alpha_mode: AlphaMode::Blend, unlit: true, cull_mode: None, ..default() })).collect(),
        ));
    }
    let (spark_mesh, spark_mat) = look.spark.clone().unwrap();
    let (puff_mesh, puff_mats) = look.puff.clone().unwrap();
    // move what is out, fade it, and take it away at its end
    let mut bits = 0;
    for (e, mut s, mut tr) in sparks.iter_mut() {
        s.age += dt;
        if s.age >= s.life {
            commands.entity(e).despawn();
            continue;
        }
        bits += 1;
        tr.translation += s.vel * dt;
        tr.scale = Vec3::splat(1.0 - s.age / s.life);
    }
    let cam = camera.iter().next().map(|c| c.rotation());
    for (e, mut p, mut tr, mut mat, parent) in puffs.iter_mut() {
        p.age += dt;
        if p.age >= p.life {
            commands.entity(e).despawn();
            continue;
        }
        bits += 1;
        let u = p.age / p.life;
        tr.translation += p.vel * dt;
        tr.scale = Vec3::splat(p.size * (0.4 + 1.6 * u));
        // (face on to the camera, in its model's frame)
        if let (Some(cam), Ok(g)) = (cam, globals.get(parent.parent())) {
            tr.rotation = g.rotation().inverse() * cam;
        }
        let k = ((u * puff_mats.len() as f32) as usize).min(puff_mats.len() - 1);
        if mat.0 != puff_mats[k] {
            mat.0 = puff_mats[k].clone();
        }
    }
    // the breaches: now and then a spray of sparks, more often the worse
    // the hull; badly holed, a puff of smoke
    for (k, (m, parent)) in marks.iter().enumerate() {
        if !m.breach || bits >= MOST_BITS {
            continue;
        }
        let root = parent.parent();
        let Ok((own, npc, obj)) = roots.get(root) else { continue };
        let hull = if own.is_some() {
            ship.hull
        } else if let Some(n) = npc {
            fleet.npc(n.0).map_or(1.0, |n| n.hull)
        } else if let Some(o) = obj {
            ship.objects.iter().find(|x| x.id == o.0).map_or(1.0, |x| x.hull)
        } else {
            continue;
        };
        let worse = (1.0 - hull).clamp(0.0, 1.0);
        let r = |j: u64| h(*tick ^ (k as u64) << 20, j);
        if r(1) < dt * (0.4 + 2.6 * worse) {
            let n = 4 + (r(2) * 8.0) as usize;
            let across = m.out.any_orthonormal_vector();
            let across2 = m.out.cross(across);
            for j in 0..n {
                let j = j as u64 * 3 + 10;
                let dir = (m.out + across * (r(j) - 0.5) * 1.6 + across2 * (r(j + 1) - 0.5) * 1.6).normalize();
                let e = commands
                    .spawn((Mesh3d(spark_mesh.clone()), MeshMaterial3d(spark_mat.clone()), Transform::from_translation(m.at + m.out * 0.05), NotShadowCaster, Spark { vel: dir * (2.0 + 5.0 * r(j + 2)), age: 0.0, life: 0.25 + 0.5 * r(j + 3) }))
                    .id();
                commands.entity(root).add_child(e);
                bits += 1;
            }
        }
        if hull < SMOKING && r(4) < dt * (1.0 + 4.0 * (SMOKING - hull) / SMOKING) {
            let e = commands
                .spawn((Mesh3d(puff_mesh.clone()), MeshMaterial3d(puff_mats[0].clone()), Transform::from_translation(m.at + m.out * 0.2).with_scale(Vec3::splat(0.1)), NotShadowCaster, Puff { vel: m.out * (0.5 + 0.7 * r(5)), age: 0.0, life: 1.2 + 1.3 * r(6), size: 0.35 + 0.35 * r(7) }))
                .id();
            commands.entity(root).add_child(e);
            bits += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// More marks the worse the hull: none whole, all of them at nothing.
    #[test]
    fn marks_follow_the_hull() {
        assert_eq!(marks_for(1.0), 0);
        assert_eq!(marks_for(0.0), MARKS);
        assert!(marks_for(0.5) > marks_for(0.8));
    }

    /// Every class's marks lie clear of its external slots' places.
    #[test]
    fn marks_clear_of_the_slots() {
        use std::f32::consts::PI;
        for c in 0..crate::ships::CLASSES.len() {
            let spec = crate::ships::CLASSES[c].spec();
            for s in ship_spots(c, 42 + c as u64) {
                let a = s.out.y.atan2(s.out.x);
                for p in 0..spec.ports {
                    let (at, out) = models::ship_model::hardpoint(spec, p);
                    let d = (a - out.y.atan2(out.x)).rem_euclid(2.0 * PI);
                    let near = d.min(2.0 * PI - d) < 0.3 && (s.at.z - at.z).abs() < 1.0;
                    assert!(!near, "{}: a mark on slot {p}", crate::ships::CLASSES[c].name);
                }
            }
        }
    }
}
