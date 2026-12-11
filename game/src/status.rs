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
/// a profile shown bigger than the window's (the station screen's Repairs tab):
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
/// the banner across the profile while docked: "DOCKED AT ..." (a click
/// on it undocks)
#[derive(Component)]
pub struct DockRow;
#[derive(Component)]
pub struct DockText;
const DOCK: Color = Color::srgb(0.45, 0.85, 1.0);
const DOCK_BG: Color = Color::srgba(0.02, 0.12, 0.2, 0.85);
const DOCK_HOVER: Color = Color::srgba(0.05, 0.22, 0.34, 0.95);

/// Show the docked banner while docked, with the station's name.
pub fn docked_banner(
    ship: Res<Ship>,
    model: Res<crate::world::SystemModel>,
    mut row: Single<&mut Node, With<DockRow>>,
    mut text: Single<&mut Text, With<DockText>>,
) {
    let want = if ship.docked { Display::Flex } else { Display::None };
    if row.display != want {
        row.display = want;
    }
    if ship.docked {
        let s = format!("DOCKED AT {}  -  click to undock", model.bodies[ship.station].name.to_uppercase());
        if text.0 != s {
            text.0 = s;
        }
    }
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
        // in its place while docked (no warnings then): where, and a
        // click on it undocks (as L)
        p.spawn((
            Node { position_type: PositionType::Absolute, left: Val::Px(0.0), top: Val::Px(0.0), width: Val::Px(PW), height: Val::Px(22.0), align_items: AlignItems::Center, justify_content: JustifyContent::Center, border: UiRect::all(Val::Px(1.0)), display: Display::None, ..default() },
            BorderColor::all(DOCK),
            BackgroundColor(DOCK_BG),
            DockRow,
        ))
        .with_children(|w| {
            w.spawn((Text::new(""), text(13.0, DOCK), Pickable::IGNORE, DockText));
        })
        .observe(|ev: On<bevy::picking::events::PointerClick>, mut vk: ResMut<crate::hud_window::VirtualKeys>| {
            if ev.button == bevy::picking::pointer::PointerButton::Primary {
                vk.tap(KeyCode::KeyL);
            }
        })
        .observe(|ev: On<bevy::picking::events::PointerOver>, mut q: Query<&mut BackgroundColor, With<DockRow>>| {
            if let Ok(mut b) = q.get_mut(ev.entity) {
                b.0 = DOCK_HOVER;
            }
        })
        .observe(|ev: On<bevy::picking::events::PointerOut>, mut q: Query<&mut BackgroundColor, With<DockRow>>| {
            if let Ok(mut b) = q.get_mut(ev.entity) {
                b.0 = DOCK_BG;
            }
        });
    })
    // a click on the ship: the ship screen (as I)
    .observe(|ev: On<bevy::picking::events::PointerClick>, mut screen: ResMut<crate::station_ui::StationScreen>, banner: Query<(), With<DockRow>>| {
        // (not a click on the docked banner, bubbled up)
        if ev.button == bevy::picking::pointer::PointerButton::Primary && banner.get(ev.original_event_target()).is_err() {
            screen.ship_open = true;
            screen.open = false;
        }
    });
    // the main engine's switch and the headlights', under the ship
    // (two columns of a width, whatever their words)
    b.spawn(Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::flex(2, 1.0), column_gap: Val::Px(4.0), width: Val::Px(PW), ..default() }).with_children(|r| {
        crate::hud_window::key_button_with(r, "Main engine off (0)", &[KeyCode::Digit0], false, crate::hud::EngineButton);
        crate::hud_window::key_button_with(r, "Headlights (9)", &[KeyCode::Digit9], false, crate::hud::HeadlightButton);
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
    // (the cargo overboard, all of it: a second click to be sure)
    b.spawn(Node { display: Display::Grid, grid_template_columns: RepeatedGridTrack::flex(1, 1.0), width: Val::Px(PW), ..default() }).with_children(crate::cargo_screen::hud_button);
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
    let key = (ship.class, shown, crate::ship_model::ship_marks(&ship));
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

/// Fill in the hull, the systems' list (laid out again when what is
/// fitted changes) and the markers' colours.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update(
    mut commands: Commands,
    ship: Res<Ship>,
    mut listed: Local<Vec<Sys>>,
    list: Single<(Entity, Option<&Children>), With<SysList>>,
    mut hull_text: Single<(&mut Text, &mut TextColor), (With<HullText>, Without<SysPct>, Without<SysName>, Without<Footer>)>,
    mut fills: Query<(&mut Node, &mut BackgroundColor, Option<&SysFill>, Has<HullFill>), Without<Marker>>,
    mut pcts: Query<(&SysPct, &mut Text, &mut TextColor), (Without<HullText>, Without<SysName>, Without<Footer>)>,
    mut markers: Query<(&Marker, &mut BackgroundColor), Without<SysFill>>,
    mut footer: Single<&mut Text, (With<Footer>, Without<HullText>, Without<SysPct>, Without<SysName>)>,
    mut picture: Query<&mut ImageNode, With<ProfileImage>>,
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
    let s = format!("credits {}   cargo {} / {} t", ship.credits, ship.cargo_used(), ship.capacity());
    if footer.0 != s {
        footer.0 = s;
    }
}


/// the station's repair list (the station screen's Repairs tab)
#[derive(Component)]
pub struct RepairList;

/// a repair button
#[derive(Component)]
pub struct RepairButton;

/// The repairs list, in the station screen's Repairs tab: the hull and
/// each damaged system with what mending it costs, and Repair all.
pub fn spawn_repairs(p: &mut ChildSpawnerCommands) {
    p.spawn((Text::new("NEEDS REPAIR"), text(13.0, DIM)));
    p.spawn((Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), ..default() }, RepairList));
}

/// Whether system `s` can be mended where the ship is docked: one inside
/// the hull (targeting computer, autopilot, jump drive), and the engines
/// and thrusters, at any station; what is in its external slots only at a
/// shipyard. (So a ship is never stuck without its drive or its engines.)
fn mendable(s: Sys, yard: bool) -> bool {
    yard || !s.external() || s.drive()
}

/// Whether the station the ship is docked at has a shipyard.
fn yard_here(ship: &Ship, model: &crate::world::SystemModel) -> bool {
    ship.docked && crate::station_ui::has_yard(model.station_info(ship.station))
}

/// A line of the repair list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Line {
    Hull,
    System(Sys),
    /// everything that can be mended here
    All,
}

/// The repair list's lines, the hull first (if it needs it), then the
/// damaged systems, then Repair all: each with what it costs and whether
/// it can be mended here.
fn lines(ship: &Ship, yard: bool) -> Vec<(Line, i64, bool)> {
    let mut v = Vec::new();
    let hull = crate::station_ui::repair_cost(ship);
    if hull > 0 {
        v.push((Line::Hull, hull, yard));
    }
    for s in ship.fitted().systems() {
        let h = ship.health.get(s);
        if h < 1.0 {
            v.push((Line::System(s), systems::repair_cost(&ship.fit, s, h), mendable(s, yard)));
        }
    }
    let here: i64 = v.iter().filter(|l| l.2).map(|l| l.1).sum();
    if here > 0 {
        v.push((Line::All, here, true));
    }
    v
}

/// Mend what `line` is, if it can be here and the credits run to it.
fn repair(ship: &mut Ship, line: Line, yard: bool, msg: &mut crate::player::Message) {
    let all = lines(ship, yard);
    let Some(&(_, cost, ok)) = all.iter().find(|l| l.0 == line) else {
        msg.show("Nothing to repair.");
        return;
    };
    if !ok {
        msg.show("That's mended at a shipyard: the hull and what is in the external slots.");
        return;
    }
    if ship.credits < cost {
        msg.show(format!("Not enough credits: the repair costs {cost} cr."));
        return;
    }
    match line {
        Line::Hull => crate::station_ui::repair(ship, msg),
        Line::System(s) => {
            ship.credits -= cost;
            ship.health.repair(s);
            msg.show(format!("{} repaired for {cost} cr.", s.name()));
        }
        Line::All => {
            ship.credits -= cost;
            let mut n = 0;
            for (l, _, ok) in &all {
                match (l, ok) {
                    (Line::Hull, true) => ship.hull = 1.0,
                    (Line::System(s), true) => {
                        ship.health.repair(*s);
                        n += 1;
                    }
                    _ => {}
                }
            }
            let left = all.iter().filter(|l| !l.2 && l.0 != Line::All).count();
            let what = match (all.iter().any(|l| l.0 == Line::Hull && l.2), n) {
                (true, 0) => "The hull".to_string(),
                (true, n) => format!("The hull and {n} system{}", if n == 1 { "" } else { "s" }),
                (false, n) => format!("{n} system{}", if n == 1 { "" } else { "s" }),
            };
            let rest = if left > 0 { format!(" ({left} more need a shipyard.)") } else { String::new() };
            msg.show(format!("{what} repaired for {cost} cr.{rest}"));
        }
    }
}

/// a line of the repair list that can be mended here: its place among
/// those (the arrow keys move among them)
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
    model: Res<crate::world::SystemModel>,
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
        let yard = yard_here(&ship, &model);
        let here: Vec<Line> = lines(&ship, yard).into_iter().filter(|l| l.2).map(|l| l.0).collect();
        if let Some(&line) = here.get(screen.repair) {
            repair(&mut ship, line, yard, &mut msg);
        }
    }
}

/// Keep the repair list to what is damaged (laid out again when it, or
/// whether there is a shipyard, changes).
pub fn repairs(mut commands: Commands, ship: Res<Ship>, model: Res<crate::world::SystemModel>, list: Query<(Entity, Option<&Children>), With<RepairList>>, mut shown: Local<(bool, Vec<(Line, i64, bool)>, Vec<f32>)>) {
    let Ok((list, kids)) = list.single() else { return };
    // (a new list, a new run's or a loaded game's: laid out whatever it
    // showed before)
    let fresh = kids.is_none_or(|k| k.is_empty());
    let yard = yard_here(&ship, &model);
    let all = lines(&ship, yard);
    let healths: Vec<f32> = all.iter().map(|l| match l.0 {
        Line::Hull => ship.hull,
        Line::System(s) => ship.health.get(s),
        Line::All => 0.0,
    }).collect();
    let now = (yard, all.clone(), healths);
    if *shown == now && !fresh {
        return;
    }
    *shown = now;
    commands.entity(list).despawn_related::<Children>().with_children(|l| {
        if all.is_empty() {
            l.spawn((Text::new("Nothing needs repair: the hull and every system are whole."), text(13.0, DIM)));
            return;
        }
        if !yard && all.iter().any(|x| !x.2) {
            l.spawn((
                Text::new("No shipyard here: the engines, thrusters and what is inside the hull (targeting computer, navigation computer, jump drive) are mended here; the hull, and what is in the external slots, at a shipyard."),
                text(12.0, DIM),
                Node { margin: UiRect::bottom(Val::Px(4.0)), max_width: Val::Px(520.0), ..default() },
            ));
        }
        let mut row = 0;
        for &(line, cost, ok) in &all {
            let (name, h) = match line {
                Line::Hull => ("Hull".to_string(), ship.hull),
                Line::System(s) => (s.name(), ship.health.get(s)),
                Line::All => (String::new(), 1.0),
            };
            let node = Node { align_items: AlignItems::Center, column_gap: Val::Px(8.0), padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)), margin: UiRect::top(Val::Px(if line == Line::All { 4.0 } else { 0.0 })), ..default() };
            let mut e = l.spawn((node, BackgroundColor(Color::NONE)));
            if ok {
                e.insert(RepairRow(row));
                row += 1;
            }
            e.with_children(|r| {
                let click = move |ev: On<bevy::picking::events::PointerClick>, mut ship: ResMut<Ship>, model: Res<crate::world::SystemModel>, mut msg: ResMut<crate::player::Message>| {
                    if crate::station_ui::left(&ev) && ship.docked {
                        let yard = yard_here(&ship, &model);
                        repair(&mut ship, line, yard, &mut msg);
                    }
                };
                if line == Line::All {
                    let label = if all.iter().any(|x| !x.2) { format!("Repair all that can be here: {cost} cr") } else { format!("Repair all: {cost} cr") };
                    crate::station_ui::button_sized(r, &label, None, RepairButton).observe(click);
                    return;
                }
                // (the name taking what is left of the row; the buttons all
                // one width, lined up)
                let c = systems::colour(h);
                let state = if h <= 0.0 { "wrecked".to_string() } else { format!("{:.0}%", h * 100.0) };
                r.spawn((Text::new(name), text(13.0, if ok { c } else { c.with_alpha(0.5) }), Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }));
                r.spawn((Text::new(state), text(13.0, if ok { c } else { c.with_alpha(0.5) }), Node { width: Val::Px(56.0), flex_shrink: 0.0, ..default() }));
                if ok {
                    crate::station_ui::button_sized(r, &format!("{cost} cr"), Some(96.0), RepairButton).observe(click);
                } else {
                    r.spawn((Text::new(format!("{cost} cr: shipyard")), text(12.0, DIM), Node { width: Val::Px(150.0), flex_shrink: 0.0, ..default() }));
                }
            });
        }
    });
}
