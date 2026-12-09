//! The Systems window (in place of the old Ship window): a wireframe
//! profile of the ship, drawn from its own 3D model (each part's outline
//! and sharp edges seen from the side), with a marker on each of its
//! systems out on the hull coloured by how whole it is; under it the
//! hull, and every system fitted with its durability, from green (whole)
//! through amber to red (wrecked); and a line of credits and cargo.

use crate::hud_window::text;
use crate::player::Ship;
use crate::systems::{self, Sys};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;

/// the profile's size on screen, px
const PW: f32 = 350.0;
const PH: f32 = 110.0;
/// the systems list's height, px (some nine lines; more scroll)
const LIST_H: f32 = 154.0;
const DIM: Color = Color::srgb(0.5, 0.65, 0.58);
const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);

#[derive(Component)]
pub struct ProfileImage;
/// a profile shown bigger than the window's (the shipyard's Repairs tab):
/// how many times
#[derive(Component)]
pub struct ProfileScale(pub f32);

/// A profile of the ship (as in the Systems window), `k` times its size,
/// with its markers.
pub fn spawn_profile(b: &mut ChildSpawnerCommands, k: f32) {
    b.spawn((Node { width: Val::Px(PW * k), height: Val::Px(PH * k), flex_shrink: 0.0, ..default() }, ProfileImage, ProfileScale(k)));
}
#[derive(Component)]
pub struct HullText;
#[derive(Component)]
pub struct HullFill;
#[derive(Component)]
pub struct SysList;
#[derive(Component)]
pub struct SysName;
#[derive(Component)]
pub struct SysFill(Sys);
#[derive(Component)]
pub struct SysPct(Sys);
#[derive(Component)]
pub struct Marker(Sys);
#[derive(Component)]
pub struct Footer;
/// a switch on the profile: a box round the engines (the main engine on
/// or off), one round the headlamps at the front (the lights)
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Switch {
    Engine,
    Lights,
}

/// The window's body, in the Systems window `b`.
pub fn spawn(b: &mut ChildSpawnerCommands) {
    // the profile, and across its top the warning bar (alarm.rs): shown
    // when fired on, hit, locked on or with missiles coming
    b.spawn(Node { width: Val::Px(PW), height: Val::Px(PH), margin: UiRect::vertical(Val::Px(4.0)), ..default() }).with_children(|p| {
        p.spawn((Node { width: Val::Px(PW), height: Val::Px(PH), ..default() }, ProfileImage));
        p.spawn((
            Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Px(PW), height: Val::Px(22.0), align_items: AlignItems::Center, justify_content: JustifyContent::Center, column_gap: Val::Px(6.0), border: UiRect::all(Val::Px(1.0)), display: Display::None, ..default() },
            BorderColor::all(Color::srgb(1.0, 0.35, 0.3)),
            BackgroundColor(Color::srgba(0.3, 0.02, 0.02, 0.8)),
            crate::alarm::WarnRow,
        ))
        .with_children(|w| {
            w.spawn((Node { width: Val::Px(18.0), height: Val::Px(16.0), ..default() }, crate::alarm::WarnIcon));
            w.spawn((Text::new(""), text(13.0, Color::srgb(1.0, 0.35, 0.3)), crate::alarm::WarnText));
        });
    })
    // a click on the ship: the ship screen (as I)
    .observe(|ev: On<bevy::picking::events::PointerClick>, mut screen: ResMut<crate::station_ui::StationScreen>| {
        if ev.button == bevy::picking::pointer::PointerButton::Primary {
            screen.ship_open = true;
            screen.open = false;
        }
    });
    // the hull
    b.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), margin: UiRect::bottom(Val::Px(4.0)), ..default() }).with_children(|r| {
        r.spawn((Text::new("HULL"), text(13.0, DIM), Node { width: Val::Px(165.0), ..default() }));
        bar(r, HullFill);
        r.spawn((Text::new(""), text(13.0, GREEN), HullText));
    });
    // the systems, scrolling in a list of fixed height (the window keeps
    // its size whatever is fitted)
    crate::scroll::scroll_box(b, Node { height: Val::Px(LIST_H), width: Val::Px(PW), flex_shrink: 0.0, ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(1.0), ..default() }, SysList, |_| {});
    b.spawn((Text::new(""), text(13.0, DIM), Node { margin: UiRect::top(Val::Px(4.0)), ..default() }, Footer));
}

fn bar(r: &mut ChildSpawnerCommands, fill: impl Bundle) {
    r.spawn((Node { width: Val::Px(100.0), height: Val::Px(7.0), border: UiRect::all(Val::Px(1.0)), ..default() }, BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.35)), BackgroundColor(Color::srgba(0.55, 1.0, 0.65, 0.1))))
        .with_children(|t| {
            t.spawn((Node { width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() }, BackgroundColor(GREEN), fill));
        });
}

/// How the profile maps the ship's side (z along, y up, ship frame) onto
/// the picture, px from its top left.
#[derive(Clone, Copy, Default)]
struct Mapping {
    z0: f32,
    y0: f32,
    scale: f32,
    pad: (f32, f32),
}

impl Mapping {
    fn at(&self, p: Vec3) -> Vec2 {
        Vec2::new(self.pad.0 + (p.z - self.z0) * self.scale, self.pad.1 + (self.y0 - p.y) * self.scale)
    }
}

/// The profile being drawn: what it is of, the hidden model built to
/// draw it from, and frames waited (for its parts to be placed).
#[derive(Default)]
pub struct Job {
    key: Option<(usize, usize, crate::ship_model::Marks)>,
    root: Option<Entity>,
    frames: u32,
    mapping: Mapping,
    /// the markers' systems, as built
    marked: Vec<Sys>,
}

/// A switch's box on the profile (px, top left and size), on the parts
/// between `z0` and `z1` along the ship (its whole height there).
fn switch_box(lines: &[(Vec3, Vec3, bool)], mapping: &Mapping, z0: f32, z1: f32) -> Option<(Vec2, Vec2)> {
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for (a, b, _) in lines {
        for p in [a, b] {
            if p.z >= z0 && p.z <= z1 {
                let q = mapping.at(*p);
                lo = lo.min(q);
                hi = hi.max(q);
            }
        }
    }
    // (well clear of the parts, kept in the picture)
    let pad = 8.0;
    let (lo, hi) = ((lo - Vec2::splat(pad)).max(Vec2::ZERO), (hi + Vec2::splat(pad)).min(Vec2::new(PW, PH)));
    (lo.x <= hi.x).then(|| (lo, hi - lo))
}

/// Draw the profile anew when the ship changes (from a hidden copy of its
/// model), and place the markers.
#[allow(clippy::too_many_arguments)]
pub fn profile(
    mut commands: Commands,
    ship: Res<Ship>,
    mut job: Local<Job>,
    parts: Query<(&Mesh3d, &GlobalTransform)>,
    hidden: Query<&Visibility>,
    kids: Query<&Children>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    holders: Query<(Entity, Option<&Children>, Option<&ProfileScale>), With<ProfileImage>>,
) {
    let shown = crate::ships::CLASSES[ship.class].containers_loaded(ship.cargo_used());
    let key = (ship.class, shown, crate::ship_model::Marks::of_ship(&ship));
    // (a new window, a new run: draw again)
    let fresh = holders.iter().any(|(_, kids, _)| kids.is_none_or(|k| k.is_empty())) && job.root.is_none();
    if job.key != Some(key) || fresh {
        if let Some(r) = job.root.take() {
            commands.entity(r).despawn();
        }
        let root = commands.spawn((Transform::default(), Visibility::Hidden)).id();
        crate::ship_model::build_ship(&mut commands, root, &mut meshes, &mut materials, &mut images, key.0, key.1, key.2);
        job.key = Some(key);
        job.root = Some(root);
        job.frames = 0;
        return;
    }
    let Some(root) = job.root else { return };
    job.frames += 1;
    if job.frames < 3 {
        return;
    }
    // every part's edges, seen from the side
    let mut lines: Vec<(Vec3, Vec3, bool)> = Vec::new();
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        // (the flames and puffs, hidden till they fire, aren't the ship)
        if e != root && hidden.get(e).is_ok_and(|v| *v == Visibility::Hidden) {
            continue;
        }
        if let Ok((m, tf)) = parts.get(e) {
            if let Some(mesh) = meshes.get(&m.0) {
                edges(mesh, tf, &mut lines);
            }
        }
        if let Ok(ch) = kids.get(e) {
            stack.extend(ch.iter());
        }
    }
    commands.entity(root).despawn();
    job.root = None;
    // fit it in the picture
    let (mut lo, mut hi) = (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN));
    for (a, b, _) in &lines {
        for p in [a, b] {
            lo = lo.min(Vec2::new(p.z, p.y));
            hi = hi.max(Vec2::new(p.z, p.y));
        }
    }
    if lines.is_empty() {
        return;
    }
    let pad = 6.0;
    let scale = ((PW - 2.0 * pad) / (hi.x - lo.x).max(1.0)).min((PH - 2.0 * pad) / (hi.y - lo.y).max(1.0));
    let used = (hi - lo) * scale;
    let mapping = Mapping { z0: lo.x, y0: hi.y, scale, pad: ((PW - used.x) * 0.5, (PH - used.y) * 0.5) };
    let mut c = crate::wire::Canvas::new(PW as u32, PH as u32);
    // (the faint ones first, the outline over them)
    for strong in [false, true] {
        for (a, b, s) in &lines {
            if *s == strong {
                let (pa, pb) = (mapping.at(*a) * 2.0, mapping.at(*b) * 2.0);
                // (in greys: tinted green to red by the hull)
                c.line((pa.x, pa.y), (pb.x, pb.y), if strong { [235, 235, 235, 255] } else { [110, 110, 110, 255] });
            }
        }
    }
    let image = images.add(c.image());
    job.mapping = mapping;
    // the switches: the engine section to the tail; the front of the
    // cabin, where the headlamps are
    let lay = crate::ships::CLASSES[ship.class].spec().layout();
    let front = lo.x + (lay.cabin_end - lo.x) * 0.4;
    let switches = [(Switch::Engine, switch_box(&lines, &mapping, lay.engine_from, hi.x)), (Switch::Lights, switch_box(&lines, &mapping, lo.x, front))];
    // a marker on each system out on the hull, in each picture of it
    let fitted = ship.fitted();
    job.marked.clear();
    let ext = fitted.external_at(ship.class);
    for (s, _, _) in &ext {
        job.marked.push(*s);
    }
    for (holder, _, scale) in holders.iter() {
        let k = scale.map_or(1.0, |s| s.0);
        commands.entity(holder).insert(ImageNode { image: image.clone(), color: systems::colour(ship.hull), ..default() }).despawn_related::<Children>();
        commands.entity(holder).with_children(|h| {
            for (s, at, _) in &ext {
                let p = mapping.at(at.as_vec3()) * k;
                let size = if s.kind == crate::modules::Kind::Thrusters { 5.0 } else { 9.0 } * k.sqrt();
                h.spawn((
                    Node { position_type: PositionType::Absolute, left: Val::Px(p.x - size * 0.5), top: Val::Px(p.y - size * 0.5), width: Val::Px(size), height: Val::Px(size), border: UiRect::all(Val::Px(1.0)), ..default() },
                    BorderColor::all(Color::BLACK),
                    BackgroundColor(GREEN),
                    Marker(*s),
                ));
            }
            // (the switches in the Systems window's, not a bigger copy)
            if scale.is_none() {
                for (sw, b) in switches {
                    let Some((at, size)) = b else { continue };
                    h.spawn((
                        Node { position_type: PositionType::Absolute, left: Val::Px(at.x), top: Val::Px(at.y), width: Val::Px(size.x), height: Val::Px(size.y), ..default() },
                        BackgroundColor(Color::NONE),
                        sw,
                        SwitchHover(false),
                    ))
                    // its outline dashed: 4 px dashes, 3 px gaps
                    .with_children(|d| {
                        let dash = |d: &mut ChildSpawnerCommands, x: f32, y: f32, w: f32, h: f32| {
                            d.spawn((Node { position_type: PositionType::Absolute, left: Val::Px(x), top: Val::Px(y), width: Val::Px(w), height: Val::Px(h), ..default() }, BackgroundColor(DIM), bevy::picking::Pickable::IGNORE, SwitchDash(sw)));
                        };
                        let mut x = 0.0;
                        while x < size.x {
                            let w = 4.0f32.min(size.x - x);
                            dash(d, x, 0.0, w, 1.0);
                            dash(d, x, size.y - 1.0, w, 1.0);
                            x += 7.0;
                        }
                        let mut y = 0.0;
                        while y < size.y {
                            let h = 4.0f32.min(size.y - y);
                            dash(d, 0.0, y, 1.0, h);
                            dash(d, size.x - 1.0, y, 1.0, h);
                            y += 7.0;
                        }
                    })
                    .observe(move |mut ev: On<bevy::picking::events::PointerClick>, mut ship: ResMut<Ship>, mut msg: ResMut<crate::player::Message>| {
                        // (not the ship screen, as a click elsewhere on it)
                        ev.propagate(false);
                        if ev.button != bevy::picking::pointer::PointerButton::Primary {
                            return;
                        }
                        match sw {
                            Switch::Engine => crate::player::switch_engine(&mut ship, &mut msg),
                            Switch::Lights => crate::player::switch_lights(&mut ship, &mut msg),
                        }
                    })
                    .observe(|mut ev: On<bevy::picking::events::PointerOver>, mut q: Query<&mut SwitchHover>| {
                        ev.propagate(false);
                        if let Ok(mut hv) = q.get_mut(ev.entity) {
                            hv.0 = true;
                        }
                    })
                    .observe(|mut ev: On<bevy::picking::events::PointerOut>, mut q: Query<&mut SwitchHover>| {
                        ev.propagate(false);
                        if let Ok(mut hv) = q.get_mut(ev.entity) {
                            hv.0 = false;
                        }
                    });
                    // its word, over the box
                    let word = match sw {
                        Switch::Engine => "ENGINE",
                        Switch::Lights => "LIGHTS",
                    };
                    h.spawn((Text::new(word), text(9.0, DIM), Node { position_type: PositionType::Absolute, left: Val::Px(at.x), top: Val::Px((at.y - 11.0).max(0.0)), ..default() }, bevy::picking::Pickable::IGNORE, SwitchWord(sw)));
                }
            }
        });
    }
}

/// A mesh's edges worth drawing seen from the side (along X): its outline
/// (where its faces turn from the viewer to away, or end) and its sharp
/// edges on the near side; each as (from, to, outline), ship frame.
fn edges(mesh: &Mesh, tf: &GlobalTransform, out: &mut Vec<(Vec3, Vec3, bool)>) {
    use bevy::mesh::{Indices, VertexAttributeValues};
    let Some(VertexAttributeValues::Float32x3(pos)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { return };
    let pos: Vec<Vec3> = pos.iter().map(|p| tf.transform_point(Vec3::from(*p))).collect();
    // a thin part (a band, a strap, a rail, an antenna) is detail: faint
    let (lo, hi) = pos.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let thin = (hi - lo).min_element() < 0.15;
    let idx: Vec<usize> = match mesh.indices() {
        Some(Indices::U16(v)) => v.iter().map(|&i| i as usize).collect(),
        Some(Indices::U32(v)) => v.iter().map(|&i| i as usize).collect(),
        None => (0..pos.len()).collect(),
    };
    // the vertices welded by where they are (a box's corners are three
    // vertices, one a face)
    let key = |p: Vec3| ((p.x * 500.0).round() as i32, (p.y * 500.0).round() as i32, (p.z * 500.0).round() as i32);
    let mut faces: HashMap<((i32, i32, i32), (i32, i32, i32)), (Vec3, Vec3, Vec<Vec3>)> = HashMap::default();
    for t in idx.chunks_exact(3) {
        let (a, b, c) = (pos[t[0]], pos[t[1]], pos[t[2]]);
        let n = (b - a).cross(c - a);
        if n.length_squared() < 1e-12 {
            continue;
        }
        let n = n.normalize();
        for (p, q) in [(a, b), (b, c), (c, a)] {
            let (kp, kq) = (key(p), key(q));
            let k = if kp < kq { (kp, kq) } else { (kq, kp) };
            faces.entry(k).or_insert_with(|| (p, q, Vec::new())).2.push(n);
        }
    }
    for (_, (p, q, ns)) in faces {
        match ns.as_slice() {
            [_] => out.push((p, q, !thin)),
            [n1, n2] => {
                if n1.x * n2.x <= 0.0 && (n1.x.abs() > 1e-3 || n2.x.abs() > 1e-3) {
                    out.push((p, q, !thin));
                } else if n1.dot(*n2) < 0.45 && (n1.x > 0.0 || n2.x > 0.0) {
                    out.push((p, q, false));
                }
            }
            _ => {}
        }
    }
}

#[derive(Component)]
pub struct SwitchWord(Switch);
/// a dash of a switch's outline
#[derive(Component)]
pub struct SwitchDash(Switch);
/// a switch's box under the pointer
#[derive(Component)]
pub struct SwitchHover(bool);

/// A switch's colour: bright while on, dim while off (the main engine off
/// in flight: amber, as it matters).
fn switch_colour(sw: Switch, ship: &Ship) -> Color {
    match sw {
        Switch::Engine if ship.engine_on || ship.docked => GREEN,
        Switch::Engine => Color::srgb(1.0, 0.7, 0.2),
        Switch::Lights if ship.lights => GREEN,
        Switch::Lights => DIM,
    }
}

/// Fill in the hull, the systems' list (laid out again when what is
/// fitted changes) and the markers' colours.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update(
    mut commands: Commands,
    ship: Res<Ship>,
    mut listed: Local<Vec<Sys>>,
    list: Single<(Entity, Option<&Children>), With<SysList>>,
    mut hull_text: Single<(&mut Text, &mut TextColor), (With<HullText>, Without<SysPct>, Without<SysName>, Without<Footer>)>,
    mut fills: Query<(&mut Node, &mut BackgroundColor, Option<&SysFill>, Has<HullFill>), (Without<Marker>, Without<Switch>, Without<SwitchDash>)>,
    mut pcts: Query<(&SysPct, &mut Text, &mut TextColor), (Without<HullText>, Without<SysName>, Without<Footer>)>,
    mut markers: Query<(&Marker, &mut BackgroundColor), (Without<SysFill>, Without<Switch>, Without<SwitchDash>)>,
    mut footer: Single<&mut Text, (With<Footer>, Without<HullText>, Without<SysPct>, Without<SysName>)>,
    mut picture: Query<&mut ImageNode, With<ProfileImage>>,
    mut boxes: Query<(&Switch, &SwitchHover, &mut BackgroundColor), Without<SwitchDash>>,
    mut dashes: Query<(&SwitchDash, &mut BackgroundColor), Without<Switch>>,
    mut words: Query<(&SwitchWord, &mut TextColor), (Without<HullText>, Without<SysPct>, Without<SysName>)>,
) {
    let systems = ship.fitted().systems();
    // (laid out again when the systems change, or the list is new: a new
    // run's, a loaded game's)
    let (list, kids) = *list;
    if *listed != systems || kids.is_none_or(|k| k.is_empty()) {
        *listed = systems.clone();
        commands.entity(list).despawn_related::<Children>().with_children(|l| {
            for &s in &systems {
                l.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), ..default() }).with_children(|r| {
                    r.spawn((Text::new(s.name()), text(13.0, DIM), Node { width: Val::Px(165.0), ..default() }, SysName));
                    bar(r, SysFill(s));
                    r.spawn((Text::new(""), text(13.0, GREEN), SysPct(s)));
                });
            }
        });
    }
    let hull = ship.hull;
    let (ref mut ht, ref mut hc) = *hull_text;
    let s = format!("{:.0}%", hull * 100.0);
    if ht.0 != s {
        ht.0 = s;
    }
    hc.0 = systems::colour(hull);
    // the profile green to red with the hull
    for mut img in picture.iter_mut() {
        let c = systems::colour(hull);
        if img.color != c {
            img.color = c;
        }
    }
    for (mut node, mut bg, sys, is_hull) in fills.iter_mut() {
        let h = match (sys, is_hull) {
            (Some(f), _) => ship.health.get(f.0),
            (None, true) => hull,
            _ => continue,
        };
        let w = Val::Percent(h * 100.0);
        if node.width != w {
            node.width = w;
        }
        bg.0 = systems::colour(h);
    }
    for (p, mut t, mut c) in pcts.iter_mut() {
        let h = ship.health.get(p.0);
        let s = if h <= 0.0 { "wrecked".to_string() } else { format!("{:.0}%", h * 100.0) };
        if t.0 != s {
            t.0 = s;
        }
        c.0 = systems::colour(h);
    }
    for (m, mut bg) in markers.iter_mut() {
        bg.0 = systems::colour(ship.health.get(m.0));
    }
    // the switches: bright while on (the engine off: amber)
    // (a faint wash under the pointer)
    for (sw, hover, mut bg) in boxes.iter_mut() {
        let fill = if hover.0 { switch_colour(*sw, &ship).with_alpha(0.12) } else { Color::NONE };
        if bg.0 != fill {
            bg.0 = fill;
        }
    }
    for (d, mut bg) in dashes.iter_mut() {
        let c = switch_colour(d.0, &ship);
        if bg.0 != c {
            bg.0 = c;
        }
    }
    for (w, mut tc) in words.iter_mut() {
        tc.0 = switch_colour(w.0, &ship);
    }
    let s = format!("credits {}   cargo {} / {} t", ship.credits, ship.cargo_used(), ship.capacity());
    if footer.0 != s {
        footer.0 = s;
    }
}


/// the station's repair list (the shipyard's Upgrades tab)
#[derive(Component)]
pub struct RepairList;

/// a repair button
#[derive(Component)]
pub struct RepairButton;

/// The repairs list, in the shipyard's Repairs tab: the hull and each
/// damaged system with what mending it costs, and Repair all.
pub fn spawn_repairs(p: &mut ChildSpawnerCommands) {
    p.spawn((Text::new("NEEDS REPAIR"), text(13.0, DIM)));
    p.spawn((Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), ..default() }, RepairList));
}

/// Mend system `s` (or all), for the damaged share of a new one's price.
fn repair(ship: &mut Ship, which: Option<Sys>, msg: &mut crate::player::Message) {
    let damaged: Vec<(Sys, f32)> = ship.fitted().systems().into_iter().map(|s| (s, ship.health.get(s))).filter(|(s, h)| *h < 1.0 && which.is_none_or(|w| w == *s)).collect();
    if damaged.is_empty() {
        msg.show("Nothing to repair.");
        return;
    }
    let cost: i64 = damaged.iter().map(|(s, h)| systems::repair_cost(&ship.fit, *s, *h)).sum();
    if ship.credits < cost {
        msg.show(format!("Not enough credits: the repair costs {cost} cr."));
        return;
    }
    ship.credits -= cost;
    for (s, _) in &damaged {
        ship.health.repair(*s);
    }
    msg.show(match which {
        Some(s) => format!("{} repaired for {cost} cr.", s.name()),
        None => format!("{} systems repaired for {cost} cr.", damaged.len()),
    });
}

/// Mend the hull and every system, if the credits run to it all.
fn repair_all(ship: &mut Ship, msg: &mut crate::player::Message) {
    let all = crate::station_ui::repair_cost(ship) + ship.fitted().systems().into_iter().map(|s| systems::repair_cost(&ship.fit, s, ship.health.get(s))).sum::<i64>();
    if all == 0 {
        msg.show("Nothing to repair.");
        return;
    }
    if ship.credits < all {
        msg.show(format!("Not enough credits: the repairs cost {all} cr."));
        return;
    }
    if crate::station_ui::repair_cost(ship) > 0 {
        crate::station_ui::repair(ship, msg);
    }
    if ship.fitted().systems().into_iter().any(|s| ship.health.get(s) < 1.0) {
        repair(ship, None, msg);
    }
    msg.show(format!("All repaired, for {all} cr."));
}

/// a line of the repair list: its place (the hull, if it needs it, then
/// the systems, then Repair all)
#[derive(Component)]
pub struct RepairRow(pub usize);

/// The repair list by the keys: up and down its lines (lit, scrolled to),
/// Enter mends the one picked.
#[allow(clippy::too_many_arguments)]
pub fn repair_keys(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<crate::station_ui::StationScreen>,
    map: Res<crate::map::MapState>,
    mut ship: ResMut<Ship>,
    mut msg: ResMut<crate::player::Message>,
    mut rows: Query<(Entity, &RepairRow, &mut BackgroundColor)>,
) {
    if !screen.shown(&map) || !ship.docked || !screen.on_repairs() {
        return;
    }
    let n = rows.iter().count();
    if n == 0 {
        return;
    }
    let by = keys.just_pressed(KeyCode::ArrowDown) as i32 - keys.just_pressed(KeyCode::ArrowUp) as i32;
    screen.repair = ((screen.repair as i32 + by).max(0) as usize).min(n - 1);
    for (e, r, mut bg) in rows.iter_mut() {
        let picked = r.0 == screen.repair;
        let c = if picked { crate::station_ui::SELECTED } else { Color::NONE };
        if bg.0 != c {
            bg.0 = c;
        }
        if picked && by != 0 {
            commands.entity(e).insert(crate::scroll::ScrollTo);
        }
    }
    if keys.just_pressed(KeyCode::Enter) {
        let hull = crate::station_ui::repair_cost(&ship) > 0;
        let damaged: Vec<Sys> = ship.fitted().systems().into_iter().filter(|&s| ship.health.get(s) < 1.0).collect();
        let k = screen.repair;
        if hull && k == 0 {
            crate::station_ui::repair(&mut ship, &mut msg);
        } else if let Some(&s) = damaged.get(k - hull as usize) {
            repair(&mut ship, Some(s), &mut msg);
        } else {
            repair_all(&mut ship, &mut msg);
        }
    }
}

/// Keep the repair list to the damaged systems (laid out again when
/// they change).
pub fn repairs(mut commands: Commands, ship: Res<Ship>, list: Query<(Entity, Option<&Children>), With<RepairList>>, mut shown: Local<(i64, Vec<(Sys, i64)>)>) {
    let Ok((list, kids)) = list.single() else { return };
    // (a new list, a new run's or a loaded game's: laid out whatever it
    // showed before)
    let fresh = kids.is_none_or(|k| k.is_empty());
    let damaged: Vec<(Sys, i64)> = ship.fitted().systems().into_iter().filter_map(|s| {
        let h = ship.health.get(s);
        (h < 1.0).then(|| (s, systems::repair_cost(&ship.fit, s, h)))
    }).collect();
    let hull_cost = crate::station_ui::repair_cost(&ship);
    if *shown == (hull_cost, damaged.clone()) && !fresh {
        return;
    }
    *shown = (hull_cost, damaged.clone());
    let click = |which: Option<Sys>| move |ev: On<bevy::picking::events::PointerClick>, mut ship: ResMut<Ship>, mut msg: ResMut<crate::player::Message>| {
        if crate::station_ui::left(&ev) && ship.docked {
            repair(&mut ship, which, &mut msg);
        }
    };
    commands.entity(list).despawn_related::<Children>().with_children(|l| {
        if damaged.is_empty() && hull_cost == 0 {
            l.spawn((Text::new("Nothing needs repair: the hull and every system are whole."), text(13.0, DIM)));
            return;
        }
        // the hull first
        let mut row = 0;
        if hull_cost > 0 {
            let h = ship.hull;
            row += 1;
            l.spawn((Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)), ..default() }, BackgroundColor(Color::NONE), RepairRow(row - 1))).with_children(|r| {
                r.spawn((Text::new("Hull"), text(13.0, systems::colour(h)), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }));
                r.spawn((Text::new(format!("{:.0}%", h * 100.0)), text(13.0, systems::colour(h)), Node { width: Val::Px(56.0), flex_shrink: 0.0, ..default() }));
                crate::station_ui::button_sized(r, &format!("{hull_cost} cr"), Some(96.0), RepairButton).observe(|ev: On<bevy::picking::events::PointerClick>, mut ship: ResMut<Ship>, mut msg: ResMut<crate::player::Message>| {
                    if crate::station_ui::left(&ev) && ship.docked {
                        crate::station_ui::repair(&mut ship, &mut msg);
                    }
                });
            });
        }
        for &(s, cost) in &damaged {
            let h = ship.health.get(s);
            // (the name taking what is left of the row; the buttons all one
            // width, lined up)
            row += 1;
            l.spawn((Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)), ..default() }, BackgroundColor(Color::NONE), RepairRow(row - 1))).with_children(|r| {
                r.spawn((Text::new(s.name()), text(13.0, systems::colour(h)), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }));
                r.spawn((Text::new(if h <= 0.0 { "wrecked".to_string() } else { format!("{:.0}%", h * 100.0) }), text(13.0, systems::colour(h)), Node { width: Val::Px(56.0), flex_shrink: 0.0, ..default() }));
                crate::station_ui::button_sized(r, &format!("{cost} cr"), Some(96.0), RepairButton).observe(click(Some(s)));
            });
        }
        let total: i64 = damaged.iter().map(|d| d.1).sum::<i64>() + hull_cost;
        l.spawn((Node { margin: UiRect::top(Val::Px(4.0)), padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)), ..default() }, BackgroundColor(Color::NONE), RepairRow(row))).with_children(|r| {
            crate::station_ui::button_sized(r, &format!("Repair all: {total} cr"), None, RepairButton).observe(
                |ev: On<bevy::picking::events::PointerClick>, mut ship: ResMut<Ship>, mut msg: ResMut<crate::player::Message>| {
                    if crate::station_ui::left(&ev) && ship.docked {
                        repair_all(&mut ship, &mut msg);
                    }
                },
            );
        });
    });
}
