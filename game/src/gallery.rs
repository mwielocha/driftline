//! The gallery: every model in the game, page by page, four to a row and
//! two rows to a page (three to a row), each turning slowly in a picture
//! of its own (dragged to turn it, the wheel to zoom; a
//! camera of its own, on a render layer of its own, drawing into an
//! image), its name and a line on what it is under it. The ships fully
//! loaded and with no upgrades; then the modules and the missiles; the
//! objects in space (a few of each kind, each built its own way); and
//! stations of a few sizes. Opened from the title screen or the game
//! menu (Gallery, or G); arrows page through it, Esc closes it.

use crate::modules::MODULES;
use crate::objects::ObjKind;
use crate::ships::CLASSES;
use bevy::app::Propagate;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::RenderTarget;
use bevy::picking::Pickable;
use bevy::picking::events::PointerClick;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;

/// cells to a row, rows to a page
const COLS: usize = 3;
const ROWS: usize = 2;
const CELLS: usize = COLS * ROWS;
/// the first of the cells' render layers (one each)
const LAYER0: usize = 16;
/// a cell's picture, px
const PICTURE: u32 = 512;

const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgba(0.55, 1.0, 0.65, 0.6);

/// What a cell shows.
#[derive(Clone, Copy)]
enum What {
    Ship(usize),
    /// a module, or past them a missile (as `module_model::build` has them)
    Module(usize),
    Object(ObjKind, u32),
    /// a station: its seed and size
    Station(u64, f32),
    Beacon,
}

struct Entry {
    name: String,
    about: String,
    what: What,
}

/// Every model, in the gallery's order.
fn entries() -> Vec<Entry> {
    let mut v = Vec::new();
    for (c, class) in CLASSES.iter().enumerate() {
        v.push(Entry { name: class.name.to_string(), about: format!("{}: a {} t hold, {} slots", class.kind, class.capacity, class.external_slots()), what: What::Ship(c) });
    }
    for (i, m) in MODULES.iter().enumerate() {
        let whose = m.faction.map_or(String::new(), |f| format!(", {}'s own", crate::factions::FACTIONS[f as usize].name));
        v.push(Entry { name: m.name.to_string(), about: format!("{}{whose}", crate::modules::Kind::label(m.kind)), what: What::Module(i) });
    }
    for (k, ty) in crate::weapons::MISSILES.iter().enumerate() {
        v.push(Entry { name: ty.name.to_string(), about: "a homing torpedo".into(), what: What::Module(MODULES.len() + k) });
    }
    for (kind, about) in [(ObjKind::Surveillance, "watches a world from orbit"), (ObjKind::Relay, "carries signals between the systems"), (ObjKind::Telescope, "looks down on what it orbits")] {
        for n in 0..3u32 {
            let id = crate::objects::OBJECT_IDS + 977 * (n + 1) + kind as u32 * 31;
            v.push(Entry { name: format!("{} ({})", capitalise(kind.name()), n + 1), about: about.into(), what: What::Object(kind, id) });
        }
    }
    for (name, seed, size) in [("Outpost", 0x5EED_0001u64, 0.15f32), ("Station", 0x5EED_0002, 0.55), ("Orbital city", 0x5EED_0003, 0.95)] {
        v.push(Entry { name: name.into(), about: "a station: its modules built to its trade and size".into(), what: What::Station(seed, size) });
    }
    v.push(Entry { name: "Navigation beacon".into(), about: "marks a populated system's jump point".into(), what: What::Beacon });
    v
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// The gallery: open, the page shown and the one built, the cells'
/// pictures.
#[derive(Resource, Default)]
pub struct Gallery {
    pub open: bool,
    page: usize,
    built: Option<usize>,
    pictures: Vec<Handle<Image>>,
    /// each cell's view: how it is turned (yaw, pitch), its zoom, how
    /// far out its model wants the camera, and whether it has been
    /// handled (it stops turning by itself then)
    views: [CellView; CELLS],
}

impl Gallery {
    fn pages() -> usize {
        entries().len().div_ceil(CELLS)
    }
}

#[derive(Clone, Copy)]
struct CellView {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    dist: f32,
    touched: bool,
}

impl Default for CellView {
    fn default() -> Self {
        CellView { yaw: 0.55, pitch: 0.45, zoom: 1.0, dist: 10.0, touched: false }
    }
}

/// anything of the gallery's (taken away when it closes)
#[derive(Component)]
pub struct GalleryPart;
/// a model in a cell, and the cell's words
#[derive(Component)]
pub struct GalleryModel;
#[derive(Component)]
pub struct CellName(usize);
#[derive(Component)]
pub struct CellAbout(usize);
#[derive(Component)]
pub struct CellBox(usize);
#[derive(Component)]
pub struct PageWord;

/// A quick look at a model: DRIFTLINE_PREVIEW holding a piece of its
/// name (e.g. "jump drive mk2") opens the gallery on its page as the
/// game starts.
pub fn preview(mut gallery: ResMut<Gallery>, mut done: Local<bool>) {
    if *done {
        return;
    }
    *done = true;
    let Ok(want) = std::env::var("DRIFTLINE_PREVIEW") else { return };
    let want = want.to_lowercase();
    if let Some(i) = entries().iter().position(|e| e.name.to_lowercase().contains(&want)) {
        gallery.page = i / CELLS;
        gallery.open = true;
    }
}

/// Its keys, while it is open (before anything else hears them): the
/// arrows page, Esc closes; G opens it from the title screen or the game
/// menu.
pub fn keys(mut keys: ResMut<ButtonInput<KeyCode>>, mut gallery: ResMut<Gallery>, state: Res<State<crate::start::AppState>>, menu: Option<Res<crate::gamemenu::GameMenu>>) {
    if !gallery.open {
        let can = *state.get() == crate::start::AppState::Start || menu.is_some_and(|m| m.open);
        if can && keys.just_pressed(KeyCode::KeyG) {
            gallery.open = true;
            keys.reset_all();
        }
        return;
    }
    let pages = Gallery::pages();
    if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::PageDown) {
        gallery.page = (gallery.page + 1) % pages;
    }
    if keys.just_pressed(KeyCode::ArrowLeft) || keys.just_pressed(KeyCode::PageUp) {
        gallery.page = (gallery.page + pages - 1) % pages;
    }
    if keys.just_pressed(KeyCode::Escape) {
        gallery.open = false;
    }
    // (what is under it hears none of it)
    keys.reset_all();
}

/// Show the gallery while it is open: its screen and cameras made when it
/// opens, the page's models built when the page changes, all taken away
/// when it closes; the cameras round the models.
#[allow(clippy::too_many_arguments)]
pub fn show(
    mut commands: Commands,
    mut gallery: ResMut<Gallery>,
    parts: Query<Entity, With<GalleryPart>>,
    models: Query<Entity, With<GalleryModel>>,
    mut names: Query<(&CellName, &mut Text), Without<CellAbout>>,
    mut abouts: Query<(&CellAbout, &mut Text), Without<CellName>>,
    mut boxes: Query<(&CellBox, &mut Visibility)>,
    mut page_word: Query<&mut Text, (With<PageWord>, Without<CellName>, Without<CellAbout>)>,
    mut cameras: Query<(&CameraFor, &mut Transform), (Without<GalleryModel>, Without<ModelFor>)>,
    mut turned: Query<(&ModelFor, &mut Transform), Without<CameraFor>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    time: Res<Time>,
) {
    if !gallery.open {
        if gallery.built.is_some() {
            for e in parts.iter() {
                commands.entity(e).despawn();
            }
            gallery.built = None;
        }
        return;
    }
    if gallery.pictures.is_empty() {
        gallery.pictures = (0..CELLS).map(|_| images.add(Image::new_target_texture(PICTURE, PICTURE, TextureFormat::Rgba8Unorm, Some(TextureFormat::Rgba8UnormSrgb)))).collect();
    }
    if parts.is_empty() && gallery.built.is_none() {
        spawn_screen(&mut commands, &gallery.pictures);
        gallery.built = Some(usize::MAX);
        return;
    }
    // each camera round its model: turning slowly by itself until it is
    // handled (dragged, zoomed)
    let dt = time.delta_secs();
    for v in gallery.views.iter_mut() {
        if !v.touched {
            v.yaw += dt * 0.35;
        }
    }
    // (the camera straight in front, the model turned the other way: as
    // if the camera went round it)
    for (c, mut tr) in cameras.iter_mut() {
        let v = gallery.views[c.0];
        *tr = Transform::from_translation(AT + Vec3::Z * v.dist * v.zoom).looking_at(AT, Vec3::Y);
    }
    for (m, mut tr) in turned.iter_mut() {
        let v = gallery.views[m.0];
        tr.rotation = Quat::from_rotation_x(v.pitch) * Quat::from_rotation_y(-v.yaw);
    }
    if gallery.built == Some(gallery.page) {
        return;
    }
    // a new page: its models built, the cameras framing them
    for e in models.iter() {
        commands.entity(e).despawn();
    }
    let all = entries();
    let pages = Gallery::pages();
    let page = gallery.page;
    for mut t in page_word.iter_mut() {
        t.0 = format!("page {} of {}   (arrows: pages, Esc: close)", page + 1, pages);
    }
    let mut sizes = [0.0f32; CELLS];
    for k in 0..CELLS {
        let entry = all.get(page * CELLS + k);
        for (n, mut t) in names.iter_mut() {
            if n.0 == k {
                t.0 = entry.map_or(String::new(), |e| e.name.clone());
            }
        }
        for (a, mut t) in abouts.iter_mut() {
            if a.0 == k {
                t.0 = entry.map_or(String::new(), |e| e.about.clone());
            }
        }
        for (b, mut v) in boxes.iter_mut() {
            if b.0 == k {
                *v = if entry.is_some() { Visibility::Inherited } else { Visibility::Hidden };
            }
        }
        let Some(entry) = entry else { continue };
        // (a turntable for it, and the model on it)
        let root = commands.spawn((Transform::from_translation(AT), Visibility::Inherited, Propagate(RenderLayers::layer(LAYER0 + k)), GalleryModel, GalleryPart, ModelFor(k))).id();
        sizes[k] = build(&mut commands, root, &mut meshes, &mut materials, &mut images, entry.what);
    }
    // (each view afresh: far enough to take its model in, from a little
    // above and to the side)
    for (k, v) in gallery.views.iter_mut().enumerate() {
        *v = CellView { dist: sizes[k].max(0.5) * 0.85 / (FOV * 0.5).tan(), ..default() };
    }
    gallery.built = Some(page);
}

/// The ships' engines are cold in the gallery: their flames hidden.
#[allow(clippy::type_complexity)]
pub fn cold_engines(gallery: Res<Gallery>, mut flames: Query<(Entity, &mut Visibility), Or<(With<crate::ship_model::MainPlume>, With<crate::ship_model::Glow>)>>, parents: Query<&ChildOf>, is_model: Query<(), With<GalleryModel>>) {
    if !gallery.open {
        return;
    }
    for (e, mut v) in flames.iter_mut() {
        if *v != Visibility::Hidden && parents.iter_ancestors(e).any(|a| is_model.contains(a)) {
            *v = Visibility::Hidden;
        }
    }
}

/// the cells' cameras' field of view, rad
const FOV: f32 = 0.6;

/// where the gallery's models stand: far off the origin, out of reach of
/// any light near it (the title screen's star is a point light there, and
/// point lights reach past their render layers)
const AT: Vec3 = Vec3::new(0.0, 20_000.0, 0.0);

/// a cell's camera: which cell
#[derive(Component)]
pub struct CameraFor(usize);
/// a cell's model's root: which cell (it turns, the camera stays put)
#[derive(Component)]
pub struct ModelFor(usize);

/// Build `what` under `root`, centred on it: how big it is across, m.
fn build(commands: &mut Commands, root: Entity, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, images: &mut Assets<Image>, what: What) -> f32 {
    match what {
        What::Ship(c) => {
            // fully loaded, nothing fitted; its length across, turned
            // side on
            let class = &CLASSES[c];
            let holder = commands.spawn((Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)), Visibility::Inherited)).id();
            commands.entity(root).add_child(holder);
            crate::ship_model::build_ship(commands, holder, meshes, materials, images, c, class.containers_loaded(class.capacity), crate::ship_model::Marks::STANDARD);
            class.length * 0.62
        }
        // (the shipyard's figure for framing it, which runs small; a
        // missile its own length)
        What::Module(i) if i >= MODULES.len() => {
            crate::module_model::build(commands, root, meshes, materials, i);
            2.6
        }
        What::Module(i) => crate::module_model::build(commands, root, meshes, materials, i) * 1.5,
        What::Object(kind, id) => {
            // (its middle: the telescope's tube hangs below its bus)
            let holder = commands.spawn((Transform::from_xyz(0.0, if kind == ObjKind::Telescope { -1.0 } else { 0.0 }, 0.0), Visibility::Inherited)).id();
            commands.entity(root).add_child(holder);
            crate::objects::build(commands, holder, meshes, materials, images, kind, id);
            kind.size() * 0.6
        }
        What::Station(seed, size) => {
            let (st, _, shape) = crate::station::build(commands, seed, size, true, meshes, materials, images);
            commands.entity(root).add_child(st);
            shape.radius * 0.75
        }
        What::Beacon => {
            crate::beacon::build(commands, root, meshes, materials, images);
            crate::beacon::HEIGHT * 0.8
        }
    }
}

/// The gallery's screen: a title, the grid of cells (a picture, the
/// model's name, a line on it), the page and the buttons; the cells'
/// cameras and their light.
fn spawn_screen(commands: &mut Commands, pictures: &[Handle<Image>]) {
    let text = |size: f32, c: Color| (TextFont::from_font_size(size), TextColor(c));
    // the cameras, each on its cell's layer, and a light on them all
    for (k, pic) in pictures.iter().enumerate() {
        commands.spawn((
            Camera3d::default(),
            Camera { order: 60 + k as isize, clear_color: ClearColorConfig::Custom(Color::srgb(0.015, 0.02, 0.025)), ..default() },
            RenderTarget::Image(pic.clone().into()),
            Projection::Perspective(PerspectiveProjection { fov: FOV, near: 0.05, far: 5_000.0, ..default() }),
            bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
            AmbientLight { color: Color::srgb(0.75, 0.8, 1.0), brightness: 250.0, ..default() },
            Transform::from_translation(AT + Vec3::Z * 10.0),
            RenderLayers::layer(LAYER0 + k),
            CameraFor(k),
            GalleryPart,
        ));
    }
    // (lit as the shipyard's views are: a key light from above one
    // shoulder of the cameras, a dimmer rim light from behind the other;
    // the cameras stay put and the models turn, so the side seen is lit
    // (two lights for all the cells: there may only be so many))
    let layers: Vec<usize> = (0..pictures.len()).map(|k| LAYER0 + k).collect();
    for (from, lux) in [(Vec3::new(-0.6, 0.7, 0.6), 12_000.0), (Vec3::new(0.8, -0.2, -0.7), 3_000.0)] {
        commands.spawn((DirectionalLight { illuminance: lux, ..default() }, Transform::from_translation(from).looking_at(Vec3::ZERO, Vec3::Y), RenderLayers::from_layers(&layers), GalleryPart));
    }
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), flex_direction: FlexDirection::Column, padding: UiRect::all(Val::Px(16.0)), row_gap: Val::Px(10.0), ..default() },
            BackgroundColor(Color::srgb(0.01, 0.015, 0.02)),
            GlobalZIndex(60),
            GalleryPart,
        ))
        .with_children(|s| {
            s.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, ..default() }).with_children(|t| {
                t.spawn((Text::new("GALLERY"), text(22.0, GREEN)));
                t.spawn((Text::new(""), text(13.0, DIM), PageWord));
                t.spawn(Node { column_gap: Val::Px(8.0), ..default() }).with_children(|b| {
                    for (label, step) in [("< Previous", -1i32), ("Next >", 1), ("Close (Esc)", 0)] {
                        b.spawn((
                            // (Previous and Next one width, their words in the middle)
                            Node { padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)), border: UiRect::all(Val::Px(1.0)), width: if step != 0 { Val::Px(120.0) } else { Val::Auto }, justify_content: JustifyContent::Center, ..default() },
                            BorderColor::all(GREEN.with_alpha(0.7)),
                            BackgroundColor(Color::srgba(0.0, 0.08, 0.04, 0.95)),
                        ))
                        .with_children(|b| {
                            b.spawn((Text::new(label), text(14.0, GREEN), Pickable::IGNORE));
                        })
                        .observe(move |ev: On<PointerClick>, mut g: ResMut<Gallery>| {
                            if ev.button != bevy::picking::pointer::PointerButton::Primary {
                                return;
                            }
                            let pages = Gallery::pages();
                            match step {
                                0 => g.open = false,
                                1 => g.page = (g.page + 1) % pages,
                                _ => g.page = (g.page + pages - 1) % pages,
                            }
                        });
                    }
                });
            });
            // the grid: four cells to a row, each a share of the width,
            // its picture square
            s.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(12.0), flex_grow: 1.0, ..default() }).with_children(|g| {
                for row in 0..ROWS {
                    g.spawn(Node { column_gap: Val::Px(12.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }).with_children(|r| {
                        for col in 0..COLS {
                            let k = row * COLS + col;
                            r.spawn((
                                Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), flex_direction: FlexDirection::Column, align_items: AlignItems::Center, padding: UiRect::all(Val::Px(6.0)), border: UiRect::all(Val::Px(1.0)), row_gap: Val::Px(3.0), ..default() },
                                BorderColor::all(GREEN.with_alpha(0.25)),
                                CellBox(k),
                            ))
                            .with_children(|c| {
                                // (dragged to turn it, the wheel to zoom)
                                c.spawn((ImageNode::new(pictures[k].clone()), Node { flex_grow: 1.0, aspect_ratio: Some(1.0), min_height: Val::Px(0.0), ..default() }))
                                    .observe(move |ev: On<bevy::picking::events::PointerDrag>, mut g: ResMut<Gallery>| {
                                        let v = &mut g.views[k];
                                        v.yaw -= ev.delta.x * 0.01;
                                        v.pitch = (v.pitch + ev.delta.y * 0.01).clamp(-1.4, 1.4);
                                        v.touched = true;
                                    })
                                    .observe(move |ev: On<bevy::picking::events::PointerScroll>, mut g: ResMut<Gallery>| {
                                        let lines = match ev.unit {
                                            bevy::input::mouse::MouseScrollUnit::Line => ev.y,
                                            bevy::input::mouse::MouseScrollUnit::Pixel => ev.y / 24.0,
                                        };
                                        let v = &mut g.views[k];
                                        v.zoom = (v.zoom * (1.0 - lines * 0.1)).clamp(0.2, 3.0);
                                        v.touched = true;
                                    });
                                c.spawn((Text::new(""), text(14.0, GREEN), TextLayout::justify(Justify::Center), CellName(k)));
                                c.spawn((Text::new(""), text(11.0, DIM), TextLayout::justify(Justify::Center), CellAbout(k)));
                            });
                        }
                    });
                }
            });
        });
}
