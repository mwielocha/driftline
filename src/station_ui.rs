//! The station screen, open while docked (O, and on docking): tabs for the
//! station itself (a 3D model to turn with the mouse, facts about the
//! station and the system, the ships docked), the market (buy and sell
//! goods, refuel) and the shipyard (ships for sale, each shown in 3D;
//! upgrades to come).
//!
//! The 3D views are cameras rendering into images shown in the UI, each
//! looking at its own model on its own render layer, lit by its own lights.

use crate::galaxy::{self, Galaxy, JUMP_RANGE};
use crate::market::{self, Stocks};
use crate::modules::{self, MODULES};
use crate::npc::Fleet;
use crate::player::{Message, SimClock, Ship};
use crate::ships::CLASSES;
use crate::world::{BodyKind, SystemModel};
use bevy::app::Propagate;
use bevy::camera::RenderTarget;
use bevy::camera::visibility::RenderLayers;
use bevy::input::mouse::MouseScrollUnit;
use bevy::picking::Pickable;
use bevy::picking::events::{PointerClick, PointerDrag, PointerOut, PointerOver, PointerScroll};
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureFormat};
use bevy::window::PrimaryWindow;

const STATION_LAYER: usize = 2;
const SHIP_LAYER: usize = 3;
const MODULE_LAYER: usize = 6;
const OWN_LAYER: usize = 7;
/// The screen is laid out for a window this big, logical px, and scaled
/// with the window (keeping its proportions) to fill it.
const DESIGN_SIZE: Vec2 = Vec2::new(1280.0, 800.0);
/// the 3D views on screen at the design size, logical px (their images
/// follow their size on screen, in physical pixels)
const STATION_VIEW: Vec2 = Vec2::new(560.0, 360.0);
const SHIP_VIEW: Vec2 = Vec2::new(440.0, 300.0);
const MODULE_VIEW: Vec2 = Vec2::new(480.0, 300.0);
pub(crate) const OWN_VIEW: Vec2 = Vec2::new(600.0, 560.0);
const VIEW_FOV: f32 = 0.6;
/// drag: radians per pixel
const DRAG_TURN: f32 = 0.008;
/// after a drag, the view stands still this long before it turns by
/// itself again, s
const IDLE_SECS: f32 = 4.0;

const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgb(0.5, 0.65, 0.58);
const AMBER: Color = Color::srgb(1.0, 0.8, 0.4);
pub(crate) const PANEL: Color = Color::srgba(0.02, 0.06, 0.04, 0.9);
const BUTTON: Color = Color::srgba(0.05, 0.16, 0.1, 1.0);
const BUTTON_HOVER: Color = Color::srgba(0.1, 0.3, 0.18, 1.0);
const SELECTED: Color = Color::srgba(0.12, 0.34, 0.2, 1.0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Station,
    Market,
    Shipyard,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Yard {
    Ships,
    Upgrades,
}

/// A 3D view's orbit round its model.
#[derive(Clone, Copy)]
pub struct Orbit {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    /// seconds since it was last dragged
    idle: f32,
}

impl Default for Orbit {
    fn default() -> Self {
        Orbit { yaw: 0.7, pitch: 0.35, zoom: 1.0, idle: IDLE_SECS }
    }
}

#[derive(Resource)]
pub struct StationScreen {
    pub open: bool,
    /// the ship screen (ship_screen.rs), open instead
    pub ship_open: bool,
    tab: Tab,
    yard: Yard,
    /// the ship class picked in the shipyard
    pick: usize,
    /// the module picked in the upgrades list (modules.rs)
    module: usize,
    station_orbit: Orbit,
    ship_orbit: Orbit,
    module_orbit: Orbit,
    own_orbit: Orbit,
    was_docked: bool,
}

impl StationScreen {
    /// (dev) open on page `k`: the station, the market, the shipyard's
    /// ships, its upgrades
    pub fn dev_page(&mut self, k: usize) {
        self.open = true;
        self.tab = [Tab::Station, Tab::Market, Tab::Shipyard, Tab::Shipyard][k.min(3)];
        self.yard = if k == 3 { Yard::Upgrades } else { Yard::Ships };
    }

    /// (dev) open on the shipyard's ships, class `k` picked
    pub fn dev_ship(&mut self, k: usize) {
        self.open = true;
        self.tab = Tab::Shipyard;
        self.yard = Yard::Ships;
        self.pick = k;
    }

    /// (dev) open on the shipyard's upgrades, item `k` picked
    pub fn dev_upgrades(&mut self, k: usize) {
        self.open = true;
        self.tab = Tab::Shipyard;
        self.yard = Yard::Upgrades;
        self.module = k;
    }
}

impl Default for StationScreen {
    fn default() -> Self {
        StationScreen {
            open: false,
            ship_open: false,
            tab: Tab::Station,
            yard: Yard::Ships,
            pick: 0,
            module: 0,
            station_orbit: Orbit::default(),
            ship_orbit: Orbit::default(),
            module_orbit: Orbit::default(),
            own_orbit: Orbit::default(),
            // the game starts docked, with the screen closed
            was_docked: true,
        }
    }
}

#[derive(Component)]
pub struct ScreenRoot;
/// the image the ship screen's view renders into
#[derive(Resource)]
pub struct OwnImage(pub Handle<Image>);
#[derive(Component)]
pub struct TabButton(Tab);
#[derive(Component)]
pub struct YardButton(Yard);
#[derive(Component)]
pub struct Page(Tab);
#[derive(Component)]
pub struct YardPage(Yard);
#[derive(Component)]
pub struct TitleText;
#[derive(Component)]
pub struct StatusText;
#[derive(Component)]
pub struct StationInfoText;
/// the station page's owner panel: logo, name, its line, the standing
#[derive(Component)]
pub struct OwnerLogo;
#[derive(Component)]
pub struct OwnerName;
#[derive(Component)]
pub struct OwnerAbout;
#[derive(Component)]
pub struct OwnerStanding;

/// Fill the station page's owner panel: whose the station the ship is at
/// is (or nobody's), and where the player stands with them.
#[allow(clippy::type_complexity)]
pub fn owner_panel(
    ship: Res<Ship>,
    model: Res<SystemModel>,
    logos: Res<crate::factions::Logos>,
    mut logo: Query<(&mut ImageNode, &mut Visibility), With<OwnerLogo>>,
    mut texts: ParamSet<(
        Query<(&mut Text, &mut TextColor), With<OwnerName>>,
        Query<&mut Text, With<OwnerAbout>>,
        Query<(&mut Text, &mut TextColor), With<OwnerStanding>>,
    )>,
) {
    if model.bodies.get(ship.station).is_none_or(|b| b.kind != BodyKind::Station) {
        return;
    }
    let owner = crate::factions::station_owner(model.station_info(ship.station));
    let fac = owner.map(|f| &crate::factions::FACTIONS[f as usize]);
    for (mut img, mut vis) in logo.iter_mut() {
        match owner {
            Some(f) => {
                let c = crate::factions::FACTIONS[f as usize].colour;
                img.image = logos.0[f as usize].clone();
                img.color = Color::srgb(c[0], c[1], c[2]);
                *vis = Visibility::Inherited;
            }
            None => *vis = Visibility::Hidden,
        }
    }
    for (mut t, mut col) in texts.p0().iter_mut() {
        t.0 = match fac {
            Some(f) => format!("{}\n{} - {}", f.name, f.tag, f.kind.label()),
            None => "Independent\nno corporation".into(),
        };
        col.0 = fac.map_or(GREEN, |f| Color::srgb(f.colour[0], f.colour[1], f.colour[2]));
    }
    for mut t in texts.p1().iter_mut() {
        t.0 = match fac {
            Some(f) => f.about.to_string(),
            None => "Run by its own people, answering to no corporation: anyone may dock here.".into(),
        };
    }
    for (mut t, mut col) in texts.p2().iter_mut() {
        match owner {
            Some(f) => {
                let s = ship.standing[f as usize];
                let refuse = if s <= crate::factions::REFUSE { "\nthey will refuse you docking" } else { "" };
                t.0 = format!("your standing: {:+.0} ({}){refuse}", s, crate::factions::word(s));
                col.0 = crate::factions::colour(s);
            }
            None => {
                t.0 = String::new();
            }
        }
    }
}
#[derive(Component)]
pub struct DockedList;
/// a cell of the docked ships list: row, column
#[derive(Component)]
pub struct DockedCell(usize, usize);
/// a cell of the market: good (4 is fuel), column
#[derive(Component)]
pub struct MarketCell(usize, usize);
/// a row of the shipyard's list: ship class
#[derive(Component)]
pub struct ShipRow(usize);
#[derive(Component)]
pub struct ShipInfoText;
/// a button's own colour when not hovered
#[derive(Component)]
pub struct ButtonColour(Color);

/// Which 3D view: the station's, the shipyard's ships' or its modules'.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum Preview {
    Station,
    Ship,
    Module,
    /// your own ship, on the ship screen
    Own,
}
#[derive(Component)]
pub struct PreviewCamera(Preview);
#[derive(Component)]
pub struct PreviewLight(Preview, Vec3);
/// a 3D view's model, and the thing it was built for (system or class)
#[derive(Component)]
pub struct PreviewModel {
    which: Preview,
    of: usize,
    /// its size, m, to frame it
    size: f32,
    /// built this frame: its render layer is not on its parts yet
    fresh: bool,
}

pub(crate) fn text(size: f32, color: Color) -> (TextFont, TextColor) {
    (TextFont::from_font_size(size), TextColor(color))
}

/// A box of text `width` px wide (0: as wide as its text).
pub(crate) fn cell(width: f32, s: &str, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(s),
        text(size, color),
        Node {
            width: if width > 0.0 { Val::Px(width) } else { Val::Auto },
            flex_shrink: 0.0,
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// the market's line about the good under the pointer
#[derive(Component)]
pub struct MarketAbout;

/// What a button of the market or the shipyard does, to tell whether it
/// can be done now (else the button is dimmed, and can't be clicked).
#[derive(Component, Clone, Copy)]
pub enum Gate {
    MarketBuy(usize),
    MarketSell(usize),
    /// the ship picked in the shipyard, bought
    Ship,
    /// the module (or missile) picked in the upgrades list, bought or sold
    ModuleBuy,
    ModuleSell,
    Repair,
    /// the tank filled from the market
    Refuel,
}

const DIMMED_TEXT: Color = Color::srgba(0.55, 1.0, 0.65, 0.3);
const DIMMED_BORDER: Color = Color::srgba(0.55, 1.0, 0.65, 0.15);

/// Whether the ship can buy a tonne of good `g` here: some in stock, room
/// in the hold, credits for it.
fn can_buy_good(ship: &Ship, model: &SystemModel, stocks: &mut Stocks, t: f64, g: usize) -> bool {
    if !ship.docked {
        return false;
    }
    let here = ship.station;
    let price = market::station_prices(model.station_info(here))[g];
    let usual = market::usual_stock_at(model, here);
    let stock = stocks.get(market::stock_key(model.index, model.station_no(here)), usual, t)[g];
    stock > 0 && ship.capacity() > ship.cargo_used() && ship.credits >= price
}

/// Whether the ship can change to ship class `class` (as `buy_ship`).
fn can_buy_ship(ship: &Ship, class: usize) -> bool {
    let c = &CLASSES[class];
    ship.docked && class != ship.class && ship.cargo_used() <= c.capacity && ship.fit.externals() <= c.external_slots() && ship.credits >= exchange_cost(ship, class)
}

/// Whether item `k` of the upgrades list (a module, or past them a
/// missile) can be bought now (as the Buy button's click has it).
fn can_buy_module(ship: &Ship, k: usize) -> bool {
    if !ship.docked {
        return false;
    }
    let Some(m) = MODULES.get(k) else {
        let ty = &crate::weapons::MISSILES[k - MODULES.len()];
        let n = crate::weapons::bays(ship);
        let free = (0..n).any(|b| ship.bays[b].iter().any(|t| t.is_none()));
        return n > 0 && free && ship.credits >= ty.price;
    };
    if m.kind.external() && (m.kind.counted() || !ship.fit.has(m.kind)) && ship.fit.externals() >= CLASSES[ship.class].external_slots() {
        return false;
    }
    if m.faction.is_some_and(|f| ship.standing[f as usize] < modules::SPECIAL_STANDING) {
        return false;
    }
    if m.kind.counted() {
        return !(modules::Fit::marked(m.kind) && ship.fit.mk(m.kind) >= 6) && ship.credits >= m.price;
    }
    !ship.fit.fitted(m) && ship.credits >= modules::exchange_cost(&ship.fit, m)
}

/// Whether item `k` of the upgrades list can be sold back now: fitted (a
/// missile: aboard), not one the ship can't do without, a bay emptied.
fn can_sell_module(ship: &Ship, k: usize) -> bool {
    if !ship.docked {
        return false;
    }
    let Some(m) = MODULES.get(k) else {
        return crate::weapons::count(ship, k - MODULES.len()) > 0;
    };
    if !ship.fit.fitted(m) || m.kind.required() {
        return false;
    }
    match (m.kind, ship.fit.last_marked(m.kind, m.mk)) {
        (modules::Kind::MissileBay, Some(i)) => ship.bays[i].iter().all(|t| t.is_none()),
        _ => true,
    }
}

/// Dim the market's and the shipyard's buttons for what can't be done
/// now (no credits for it, no stock, no room, no slot, standing too low,
/// nothing to sell...): dimmed, they take no clicks.
#[allow(clippy::too_many_arguments)]
pub fn gate_buttons(
    mut commands: Commands,
    screen: Res<StationScreen>,
    ship: Res<Ship>,
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    mut stocks: ResMut<Stocks>,
    mut buttons: Query<(Entity, &Gate, &Children, &mut BackgroundColor, &mut BorderColor, &ButtonColour, Option<&Pickable>)>,
    mut labels: Query<&mut TextColor>,
) {
    if !screen.open || !ship.docked {
        return;
    }
    for (e, gate, kids, mut bg, mut border, colour, pick) in buttons.iter_mut() {
        let on = match *gate {
            Gate::MarketBuy(g) => can_buy_good(&ship, &model, &mut stocks, clock.t, g),
            Gate::MarketSell(g) => ship.cargo[g] > 0,
            Gate::Ship => can_buy_ship(&ship, screen.pick),
            Gate::ModuleBuy => can_buy_module(&ship, screen.module),
            Gate::ModuleSell => can_sell_module(&ship, screen.module),
            Gate::Repair => {
                let cost = repair_cost(&ship);
                cost > 0 && ship.credits >= cost
            }
            Gate::Refuel => {
                let here = ship.station;
                let price = market::station_prices(model.station_info(here))[market::FUEL];
                let stock = stocks.get(market::stock_key(model.index, model.station_no(here)), market::usual_stock_at(&model, here), clock.t)[market::FUEL];
                matches!(refuel_amount(&ship, price, stock), (t, false) if t > 0.0)
            }
        };
        let was_on = pick.is_none_or(|p| p.is_hoverable);
        if on != was_on {
            if on {
                commands.entity(e).remove::<Pickable>();
            } else {
                commands.entity(e).insert(Pickable { should_block_lower: true, is_hoverable: false });
                bg.0 = colour.0;
            }
        }
        let want = if on { Color::srgba(0.55, 1.0, 0.65, 0.6) } else { DIMMED_BORDER };
        if *border != BorderColor::all(want) {
            *border = BorderColor::all(want);
        }
        for &k in kids {
            if let Ok(mut c) = labels.get_mut(k) {
                let want = if on { GREEN } else { DIMMED_TEXT };
                if c.0 != want {
                    c.0 = want;
                }
            }
        }
    }
}

/// A button's frame; its label goes inside.
fn button_node(colour: Color) -> impl Bundle {
    (
        Node {
            padding: UiRect::axes(Val::Px(12.0), Val::Px(5.0)),
            border: UiRect::all(Val::Px(1.0)),
            justify_content: JustifyContent::Center,
            ..default()
        },
        BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.6)),
        BackgroundColor(colour),
        ButtonColour(colour),
    )
}

/// A button of a set width (`width`, or the row's whole width for None),
/// so a column of them lines up whatever their labels.
pub(crate) fn button_sized<'a>(parent: &'a mut ChildSpawnerCommands, label: &str, width: Option<f32>, extra: impl Bundle) -> EntityCommands<'a> {
    let mut e = button(parent, label, extra);
    e.insert(Node {
        padding: UiRect::axes(Val::Px(12.0), Val::Px(5.0)),
        border: UiRect::all(Val::Px(1.0)),
        justify_content: JustifyContent::Center,
        width: width.map_or(Val::Percent(100.0), Val::Px),
        flex_shrink: 0.0,
        ..default()
    });
    e
}

/// Spawn a button labelled `label`; the caller adds what a click does.
pub(crate) fn button<'a>(parent: &'a mut ChildSpawnerCommands, label: &str, extra: impl Bundle) -> EntityCommands<'a> {
    let mut e = parent.spawn((button_node(BUTTON), extra));
    e.with_children(|b| {
        b.spawn((Text::new(label), text(14.0, GREEN), Pickable::IGNORE));
    })
    .observe(hover_in)
    .observe(hover_out);
    e
}

fn hover_in(ev: On<PointerOver>, mut q: Query<(&mut BackgroundColor, &ButtonColour)>) {
    if let Ok((mut bg, c)) = q.get_mut(ev.entity) {
        if bg.0 == c.0 {
            bg.0 = BUTTON_HOVER;
        }
    }
}

fn hover_out(ev: On<PointerOut>, mut q: Query<(&mut BackgroundColor, &ButtonColour)>) {
    if let Ok((mut bg, c)) = q.get_mut(ev.entity) {
        bg.0 = c.0;
    }
}

pub(crate) fn left(ev: &PointerClick) -> bool {
    ev.button == PointerButton::Primary
}

fn shift(keys: &ButtonInput<KeyCode>) -> bool {
    keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight)
}

/// An image a 3D view renders into.
fn view_image(images: &mut Assets<Image>, size: Vec2) -> Handle<Image> {
    images.add(Image::new_target_texture(
        (size.x * 2.0) as u32,
        (size.y * 2.0) as u32,
        TextureFormat::Rgba8Unorm,
        Some(TextureFormat::Rgba8UnormSrgb),
    ))
}

/// A camera and lights for a 3D view, rendering layer `layer` into `image`.
fn spawn_view(commands: &mut Commands, which: Preview, layer: usize, image: Handle<Image>, order: isize) {
    let layers = RenderLayers::layer(layer);
    commands.spawn((
        Camera3d::default(),
        Camera {
            order,
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::srgb(0.01, 0.015, 0.03)),
            ..default()
        },
        RenderTarget::Image(image.into()),
        Projection::Perspective(PerspectiveProjection { fov: VIEW_FOV, near: 0.5, ..default() }),
        AmbientLight { color: Color::srgb(0.75, 0.8, 1.0), brightness: 350.0, ..default() },
        bevy::core_pipeline::tonemapping::Tonemapping::TonyMcMapface,
        Transform::default(),
        layers.clone(),
        PreviewCamera(which),
    ));
    // a key light from above one shoulder of the camera, and a dimmer rim
    // light from behind the other
    for (dir, lux) in [(Vec3::new(-0.6, 0.7, 0.6), 12_000.0), (Vec3::new(0.8, -0.2, -0.7), 3_000.0)] {
        commands.spawn((
            DirectionalLight { illuminance: lux, ..default() },
            Transform::default(),
            layers.clone(),
            PreviewLight(which, dir.normalize()),
        ));
    }
}

pub fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let station_image = view_image(&mut images, STATION_VIEW);
    let ship_image = view_image(&mut images, SHIP_VIEW);
    let module_image = view_image(&mut images, MODULE_VIEW);
    spawn_view(&mut commands, Preview::Station, STATION_LAYER, station_image.clone(), -2);
    spawn_view(&mut commands, Preview::Ship, SHIP_LAYER, ship_image.clone(), -1);
    spawn_view(&mut commands, Preview::Module, MODULE_LAYER, module_image.clone(), -4);
    let own_image = view_image(&mut images, OWN_VIEW);
    spawn_view(&mut commands, Preview::Own, OWN_LAYER, own_image.clone(), -5);
    commands.insert_resource(OwnImage(own_image));

    let root = commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(16.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(10.0),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgb(0.0, 0.02, 0.03)),
            GlobalZIndex(4),
            ScreenRoot,
        ))
        .id();
    commands.entity(root).with_children(|r| {
        // the title, what the ship has, and the way out
        r.spawn(Node { align_items: AlignItems::Center, column_gap: Val::Px(12.0), ..default() }).with_children(|h| {
            h.spawn((Text::new(""), text(22.0, AMBER), Node { flex_grow: 1.0, ..default() }, TitleText));
            button(h, "Undock (L)", ()).observe(|ev: On<PointerClick>, model: Res<SystemModel>, clock: Res<SimClock>, mut ship: ResMut<Ship>, mut msg: ResMut<Message>| {
                if left(&ev) && ship.docked {
                    crate::player::undock(&model, clock.t, &mut ship, &mut msg);
                }
            });
            button(h, "", (DynLabel::Repair, Gate::Repair)).observe(|ev: On<PointerClick>, mut ship: ResMut<Ship>, mut msg: ResMut<Message>| {
                if left(&ev) && ship.docked {
                    repair(&mut ship, &mut msg);
                }
            });
            button(h, "Your ship (I)", ()).observe(|ev: On<PointerClick>, mut screen: ResMut<StationScreen>| {
                if left(&ev) {
                    screen.open = false;
                    screen.ship_open = true;
                }
            });
            button(h, "Close (O)", ()).observe(|ev: On<PointerClick>, mut screen: ResMut<StationScreen>| {
                if left(&ev) {
                    screen.open = false;
                }
            });
        });

        // the tabs, and what the ship has at the far end of their row
        r.spawn(Node { column_gap: Val::Px(6.0), align_items: AlignItems::Center, ..default() }).with_children(|t| {
            for (tab, label) in [(Tab::Station, "Station"), (Tab::Market, "Market"), (Tab::Shipyard, "Shipyard")] {
                button(t, label, TabButton(tab)).observe(move |ev: On<PointerClick>, mut screen: ResMut<StationScreen>| {
                    if left(&ev) {
                        screen.tab = tab;
                    }
                });
            }
            t.spawn((Text::new(""), text(15.0, GREEN), Node { margin: UiRect::left(Val::Auto), ..default() }, StatusText));
        });

        // the pages
        r.spawn(Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), flex_direction: FlexDirection::Column, ..default() }).with_children(|pages| {
            station_page(pages, station_image);
            market_page(pages);
            shipyard_page(pages, ship_image, module_image);
        });
        r.spawn(Node { column_gap: Val::Px(20.0), ..default() }).with_children(|f| {
            f.spawn((Text::new("left drag on a view: turn it   scroll: zoom   O: close   L: undock"), text(13.0, DIM)));
            // the latest message (the Messages window is hidden here)
            f.spawn((Text::new(""), text(14.0, AMBER), crate::hud::MessageEcho));
        });
    });
}

/// A 3D view on screen: drag to turn it, scroll to zoom.
pub(crate) fn spawn_view_node(parent: &mut ChildSpawnerCommands, which: Preview, image: Handle<Image>, size: Vec2) {
    parent
        .spawn((
            ImageNode::new(image),
            Node {
                width: Val::Px(size.x),
                height: Val::Px(size.y),
                flex_shrink: 0.0,
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.4)),
            which,
        ))
        .observe(move |ev: On<PointerDrag>, mut screen: ResMut<StationScreen>| {
            let o = screen.orbit_mut(which);
            o.yaw -= ev.delta.x * DRAG_TURN;
            o.pitch = (o.pitch + ev.delta.y * DRAG_TURN).clamp(-1.45, 1.45);
            o.idle = 0.0;
        })
        .observe(move |ev: On<PointerScroll>, mut screen: ResMut<StationScreen>| {
            let lines = match ev.unit {
                MouseScrollUnit::Line => ev.y,
                MouseScrollUnit::Pixel => ev.y / 24.0,
            };
            let o = screen.orbit_mut(which);
            o.zoom = (o.zoom * (-lines * 0.1).exp()).clamp(0.35, 2.5);
        });
}

impl StationScreen {
    fn orbit_mut(&mut self, which: Preview) -> &mut Orbit {
        match which {
            Preview::Station => &mut self.station_orbit,
            Preview::Ship => &mut self.ship_orbit,
            Preview::Module => &mut self.module_orbit,
            Preview::Own => &mut self.own_orbit,
        }
    }

    /// the screen shows (it gives way to the star map)
    pub fn shown(&self, map: &crate::map::MapState) -> bool {
        self.open && !map.open
    }

    /// the ship screen shows
    pub fn ship_shown(&self, map: &crate::map::MapState) -> bool {
        self.ship_open && !map.open
    }

    /// either screen is open, covering the view
    pub fn covers(&self) -> bool {
        self.open || self.ship_open
    }
}

/// a dark box laid out as `node`
pub(crate) fn panel(node: Node) -> impl Bundle {
    (node, BackgroundColor(PANEL))
}

pub(crate) fn heading(s: &str) -> impl Bundle {
    (Text::new(s), text(13.0, DIM))
}

fn station_page(pages: &mut ChildSpawnerCommands, image: Handle<Image>) {
    pages
        .spawn((
            Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(12.0), flex_grow: 1.0, min_height: Val::Px(0.0), ..default() },
            Page(Tab::Station),
        ))
        .with_children(|p| {
            // (as tall as the view, whatever is said beside it)
            p.spawn(Node { column_gap: Val::Px(14.0), height: Val::Px(STATION_VIEW.y + 2.0), flex_shrink: 0.0, ..default() }).with_children(|row| {
                spawn_view_node(row, Preview::Station, image, STATION_VIEW);
                crate::scroll::scroll_box(row, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), padding: UiRect::all(Val::Px(12.0)), ..default() }, BackgroundColor(PANEL), Node { flex_direction: FlexDirection::Column, ..default() }, (), |i| {
                    i.spawn((Text::new(""), text(15.0, GREEN), StationInfoText));
                });
                // who runs it: its faction's logo, name, line, and where
                // the player stands with it
                crate::scroll::scroll_box(row, Node { width: Val::Px(300.0), flex_shrink: 0.0, padding: UiRect::all(Val::Px(12.0)), ..default() }, BackgroundColor(PANEL), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), ..default() }, (), |o| {
                        o.spawn(heading("OWNER"));
                        o.spawn(Node { column_gap: Val::Px(10.0), align_items: AlignItems::Center, ..default() }).with_children(|h| {
                            h.spawn((
                                ImageNode::default(),
                                Node { width: Val::Px(crate::factions::LOGO as f32), height: Val::Px(crate::factions::LOGO as f32), flex_shrink: 0.0, ..default() },
                                OwnerLogo,
                            ));
                            h.spawn((Text::new(""), text(15.0, GREEN), OwnerName));
                        });
                        o.spawn((Text::new(""), text(13.0, DIM), OwnerAbout));
                        o.spawn((Text::new(""), text(14.0, GREEN), OwnerStanding));
                });
            });
            p.spawn(panel(Node {
                flex_grow: 1.0,
                flex_basis: Val::Px(0.0),
                min_height: Val::Px(0.0),
                padding: UiRect::all(Val::Px(12.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(3.0),
                ..default()
            }))
            .with_children(|d| {
                d.spawn(heading("DOCKED SHIPS"));
                d.spawn(Node { column_gap: Val::Px(8.0), flex_shrink: 0.0, ..default() }).with_children(|h| {
                    for (w, s) in DOCKED_COLUMNS {
                        h.spawn(cell(w, s, 13.0, DIM));
                    }
                });
                crate::scroll::scroll_box(d, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), ..default() }, DockedList, |_| {});
            });
        });
}

const DOCKED_COLUMNS: [(f32, &str); 5] = [(190.0, "ship"), (190.0, "class"), (60.0, "port"), (300.0, "doing"), (0.0, "bound for")];

fn market_page(pages: &mut ChildSpawnerCommands) {
    pages
        .spawn((panel(Node { display: Display::None, flex_grow: 1.0, min_height: Val::Px(0.0), flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), padding: UiRect::all(Val::Px(16.0)), ..default() }), Page(Tab::Market)))
        .with_children(|p| {
            p.spawn(Node { column_gap: Val::Px(8.0), flex_shrink: 0.0, ..default() }).with_children(|h| {
                for (w, s) in MARKET_COLUMNS {
                    h.spawn(cell(w, s, 13.0, DIM));
                }
            });
            crate::scroll::scroll_box(p, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), ..default() }, (), |p| {
            for g in 0..market::GOODS.len() {
                p.spawn(Node { column_gap: Val::Px(8.0), align_items: AlignItems::Center, ..default() })
                    // (the pointer over it: what the good is, where it runs)
                    .observe(move |_: On<bevy::picking::events::PointerOver>, mut about: Query<&mut Text, With<MarketAbout>>| {
                        for mut t in about.iter_mut() {
                            t.0 = format!("{}: {}", market::GOODS[g], market::ABOUT[g]);
                        }
                    })
                    .with_children(|row| {
                    for (c, (w, _)) in MARKET_COLUMNS.iter().enumerate() {
                        row.spawn((cell(*w, "", 15.0, GREEN), MarketCell(g, c)));
                    }
                    button(row, "Buy", Gate::MarketBuy(g)).observe(move |ev: On<PointerClick>, keys: Res<ButtonInput<KeyCode>>, mut t: Trade| {
                        if left(&ev) {
                            t.buy(g, if shift(&keys) { 10 } else { 1 });
                        }
                    });
                    // as much as there is, as the hold takes, as the
                    // credits run to
                    button(row, "Buy all", Gate::MarketBuy(g)).observe(move |ev: On<PointerClick>, mut t: Trade| {
                        if left(&ev) {
                            t.buy(g, u32::MAX);
                        }
                    });
                    button(row, "Sell", Gate::MarketSell(g)).observe(move |ev: On<PointerClick>, keys: Res<ButtonInput<KeyCode>>, mut t: Trade| {
                        if left(&ev) {
                            t.sell(g, if shift(&keys) { 10 } else { 1 });
                        }
                    });
                    button(row, "Sell all", Gate::MarketSell(g)).observe(move |ev: On<PointerClick>, mut t: Trade| {
                        if left(&ev) {
                            t.sell(g, u32::MAX);
                        }
                    });
                });
            }
            });
            // the good under the pointer, and the tank filled straight from
            // the station's fuel
            p.spawn((Text::new("(point at a good for what it is, and where it runs)"), text(13.0, GREEN), Node { flex_shrink: 0.0, ..default() }, MarketAbout));
            p.spawn(Node { flex_shrink: 0.0, ..default() }).with_children(|r| {
                button(r, "", (DynLabel::Refuel, Gate::Refuel)).observe(|ev: On<PointerClick>, mut t: Trade| {
                    if left(&ev) {
                        t.refuel();
                    }
                });
            });
            p.spawn((Text::new("shift-click: 10 t at a time.  Refuel tank fills the tank from the station's fuel; fuel bought (Buy) goes into the hold, to pump into the tank on the ship screen (I).  Stations sell what their economy makes cheaply, and pay well for what it needs."), text(13.0, DIM)));
        });
}

const MARKET_COLUMNS: [(f32, &str); 6] = [(130.0, "good"), (80.0, "buy, cr/t"), (80.0, "sell, cr/t"), (90.0, "station, t"), (100.0, "in hold, t"), (130.0, "paid, cr/t")];

const SHIP_COLUMNS: [(f32, &str); 9] = [
    (90.0, "ship"),
    (160.0, "type"),
    (60.0, "hold, t"),
    (45.0, "slots"),
    (55.0, "fuel, t"),
    (60.0, "mass, t"),
    (95.0, "accel. empty"),
    (85.0, "accel. full"),
    (80.0, "price, cr"),
];

fn shipyard_page(pages: &mut ChildSpawnerCommands, image: Handle<Image>, module_image: Handle<Image>) {
    pages
        .spawn((Node { display: Display::None, flex_grow: 1.0, min_height: Val::Px(0.0), flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), ..default() }, Page(Tab::Shipyard)))
        .with_children(|p| {
            p.spawn(Node { column_gap: Val::Px(6.0), ..default() }).with_children(|t| {
                for (yard, label) in [(Yard::Ships, "Ships"), (Yard::Upgrades, "Upgrades")] {
                    button(t, label, YardButton(yard)).observe(move |ev: On<PointerClick>, mut screen: ResMut<StationScreen>| {
                        if left(&ev) {
                            screen.yard = yard;
                        }
                    });
                }
                // the hull mended here too
                button(t, "", (DynLabel::Repair, Gate::Repair)).observe(|ev: On<PointerClick>, mut ship: ResMut<Ship>, mut msg: ResMut<Message>| {
                    if left(&ev) && ship.docked {
                        repair(&mut ship, &mut msg);
                    }
                });
            });
            // ships: the list, and the one picked in 3D
            p.spawn((Node { column_gap: Val::Px(14.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), ..default() }, YardPage(Yard::Ships))).with_children(|row| {
                row.spawn(panel(Node { padding: UiRect::all(Val::Px(10.0)), flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), min_height: Val::Px(0.0), ..default() }))
                    .with_children(|list| {
                        list.spawn(Node { column_gap: Val::Px(8.0), padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)), flex_shrink: 0.0, ..default() }).with_children(|h| {
                            for (w, s) in SHIP_COLUMNS {
                                h.spawn(cell(w, s, 13.0, DIM));
                            }
                        });
                        crate::scroll::scroll_box(list, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), ..default() }, (), |list| {
                        for (k, c) in CLASSES.iter().enumerate() {
                            let p0 = c.perf(0);
                            let p1 = c.perf(c.capacity);
                            let cols = [
                                c.name.to_string(),
                                c.kind.to_string(),
                                c.capacity.to_string(),
                                c.external_slots().to_string(),
                                format!("{:.0}", c.fuel_cap),
                                format!("{:.0}", c.dry_t),
                                format!("{:.1} g", p0.main / 9.81),
                                format!("{:.1} g", p1.main / 9.81),
                                c.price().to_string(),
                            ];
                            list.spawn((
                                Node { column_gap: Val::Px(8.0), padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)), ..default() },
                                BackgroundColor(Color::NONE),
                                ShipRow(k),
                            ))
                            .with_children(|r| {
                                for ((w, _), s) in SHIP_COLUMNS.iter().zip(cols) {
                                    r.spawn(cell(*w, &s, 14.0, GREEN));
                                }
                            })
                            .observe(move |ev: On<PointerClick>, mut screen: ResMut<StationScreen>| {
                                if left(&ev) {
                                    screen.pick = k;
                                }
                            });
                        }
                        });
                    });
                // the ship picked: its view, the button, what it is (a
                // box of its own size, scrolling)
                row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), width: Val::Px(SHIP_VIEW.x + 2.0), flex_shrink: 0.0, min_height: Val::Px(0.0), ..default() }).with_children(|side| {
                    spawn_view_node(side, Preview::Ship, image, SHIP_VIEW);
                    side.spawn(panel(Node { padding: UiRect::all(Val::Px(12.0)), flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), ..default() }))
                        .with_children(|i| {
                            i.spawn(Node { flex_shrink: 0.0, ..default() }).with_children(|b| {
                                button(b, "", (DynLabel::Ship, Gate::Ship)).observe(|ev: On<PointerClick>, screen: Res<StationScreen>, mut ship: ResMut<Ship>, mut msg: ResMut<Message>| {
                                    if left(&ev) && ship.docked {
                                        buy_ship(screen.pick, &mut ship, &mut msg);
                                    }
                                });
                            });
                            crate::scroll::scroll_box(i, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, ..default() }, (), |t| {
                                t.spawn((Text::new(""), text(14.0, GREEN), ShipInfoText));
                            });
                        });
                });
            });
            // upgrades: the modules, and the one picked in 3D
            p.spawn((Node { display: Display::None, column_gap: Val::Px(14.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), ..default() }, YardPage(Yard::Upgrades))).with_children(|row| {
                row.spawn(panel(Node { padding: UiRect::all(Val::Px(10.0)), flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), min_height: Val::Px(0.0), ..default() }))
                    .with_children(|list| {
                        list.spawn(Node { column_gap: Val::Px(8.0), padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)), flex_shrink: 0.0, ..default() }).with_children(|h| {
                            for (w, s) in MODULE_COLUMNS {
                                h.spawn(cell(w, s, 13.0, DIM));
                            }
                        });
                        crate::scroll::scroll_box(list, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), ..default() }, (), |list| {
                        // the modules, then the missiles
                        let items = MODULES.iter().map(|m| (m.name, m.price)).chain(crate::weapons::MISSILES.iter().map(|m| (m.name, m.price)));
                        for (k, (name, price)) in items.enumerate() {
                            list.spawn((
                                Node { column_gap: Val::Px(8.0), padding: UiRect::axes(Val::Px(6.0), Val::Px(1.5)), ..default() },
                                BackgroundColor(Color::NONE),
                                ModuleRow(k),
                            ))
                            .with_children(|r| {
                                let name = if k >= MODULES.len() { format!("{name} missile") } else { name.to_string() };
                                // (a faction's own make: in its colour)
                                let colour = MODULES.get(k).and_then(|m| m.faction).map_or(GREEN, |f| {
                                    let c = crate::factions::FACTIONS[f as usize].colour;
                                    Color::srgb(c[0], c[1], c[2])
                                });
                                r.spawn(cell(MODULE_COLUMNS[0].0, &name, 13.0, colour));
                                r.spawn(cell(MODULE_COLUMNS[1].0, &price.to_string(), 13.0, GREEN));
                                r.spawn((cell(MODULE_COLUMNS[2].0, "", 13.0, AMBER), ModuleFitted(k)));
                            })
                            .observe(move |ev: On<PointerClick>, mut screen: ResMut<StationScreen>| {
                                if left(&ev) {
                                    screen.module = k;
                                }
                            });
                        }
                        });
                        list.spawn((
                            Text::new("Engines and thrusters can only be exchanged for\nanother mark. The yard buys modules back for half,\nand they move to any ship you change to."),
                            text(13.0, DIM),
                            Node { margin: UiRect::top(Val::Px(10.0)), ..default() },
                        ));
                    });
                row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), width: Val::Px(MODULE_VIEW.x + 2.0), flex_shrink: 0.0, min_height: Val::Px(0.0), ..default() }).with_children(|side| {
                    spawn_view_node(side, Preview::Module, module_image, MODULE_VIEW);
                    side.spawn(panel(Node { padding: UiRect::all(Val::Px(12.0)), flex_direction: FlexDirection::Column, row_gap: Val::Px(8.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), ..default() }))
                        .with_children(|i| {
                            i.spawn(Node { column_gap: Val::Px(10.0), flex_shrink: 0.0, ..default() }).with_children(|r| {
                                button(r, "", (DynLabel::ModuleBuy, Gate::ModuleBuy)).observe(|ev: On<PointerClick>, screen: Res<StationScreen>, mut ship: ResMut<Ship>, mut msg: ResMut<Message>| {
                                    if left(&ev) && ship.docked {
                                        let ship = &mut *ship;
                                        match MODULES.get(screen.module) {
                                            // the drone and missile bays each take an external slot
                                            // (a new mark of one fitted takes its slot)
                                            Some(m) if m.kind.external() && (m.kind.counted() || !ship.fit.has(m.kind)) && ship.fit.externals() >= CLASSES[ship.class].external_slots() => {
                                                msg.show(format!("No external slot free: the {} has {}.", CLASSES[ship.class].name, CLASSES[ship.class].external_slots()))
                                            }
                                            Some(m) if m.faction.is_some_and(|f| ship.standing[f as usize] < modules::SPECIAL_STANDING) => {
                                                let f = m.faction.unwrap() as usize;
                                                msg.show(format!(
                                                    "{} sell their {} only to pilots they stand well with: {:+.0} needed, yours {:+.0}.",
                                                    crate::factions::FACTIONS[f].name,
                                                    m.name,
                                                    modules::SPECIAL_STANDING,
                                                    ship.standing[f]
                                                ))
                                            }
                                            Some(m) => {
                                                let before = ship.fit.mk(m.kind);
                                                msg.show(modules::buy(&mut ship.fit, &mut ship.credits, m).0);
                                                // (a new mark of one fitted: new, whole)
                                                if !m.kind.counted() && ship.fit.mk(m.kind) != before {
                                                    ship.health.forget(m.kind);
                                                }
                                            }
                                            None => msg.show(crate::weapons::buy_missile(ship, screen.module - MODULES.len())),
                                        }
                                    }
                                });
                                button(r, "", (DynLabel::ModuleSell, Gate::ModuleSell)).observe(|ev: On<PointerClick>, screen: Res<StationScreen>, mut ship: ResMut<Ship>, mut msg: ResMut<Message>| {
                                    if left(&ev) && ship.docked {
                                        let ship = &mut *ship;
                                        match MODULES.get(screen.module) {
                                            // a bay: the last of its mark goes, once empty; the
                                            // bays after it move up, missiles and all
                                            Some(m) if m.kind == modules::Kind::MissileBay && ship.fit.last_marked(m.kind, m.mk).is_some() => {
                                                let i = ship.fit.last_marked(m.kind, m.mk).unwrap();
                                                if ship.bays[i].iter().any(|t| t.is_some()) {
                                                    msg.show(format!("Empty bay {} first: sell its missiles.", i + 1));
                                                } else {
                                                    msg.show(modules::sell(&mut ship.fit, &mut ship.credits, m));
                                                    ship.bays.copy_within(i + 1.., i);
                                                    ship.bays[crate::weapons::MAX_BAYS - 1] = [None; crate::weapons::SLOTS];
                                                    ship.health.forget(modules::Kind::MissileBay);
                                                }
                                            }
                                            Some(m) => msg.show(modules::sell(&mut ship.fit, &mut ship.credits, m)),
                                            None => msg.show(crate::weapons::sell_missile(ship, screen.module - MODULES.len())),
                                        }
                                    }
                                });
                            });
                            // (under the buttons, so they stay put from one module to the next)
                            crate::scroll::scroll_box(i, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, ..default() }, (), |t| {
                                t.spawn((Text::new(""), text(14.0, GREEN), ModuleInfoText));
                            });
                        });
                });
                // the systems' repairs, in a column of their own
                crate::scroll::scroll_box(row, Node { flex_grow: 1.0, min_width: Val::Px(260.0), padding: UiRect::all(Val::Px(10.0)), ..default() }, BackgroundColor(PANEL), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), ..default() }, (), crate::status::spawn_repairs);
            });
        });
}

const MODULE_COLUMNS: [(f32, &str); 3] = [(220.0, "module"), (90.0, "price, cr"), (50.0, "")];

/// a row of the upgrades list: module
#[derive(Component)]
pub struct ModuleRow(usize);
/// a row's "fitted" mark
#[derive(Component)]
pub struct ModuleFitted(usize);
#[derive(Component)]
pub struct ModuleInfoText;
/// a button whose label follows the ship and the pick
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum DynLabel {
    Ship,
    Repair,
    Refuel,
    ModuleBuy,
    ModuleSell,
}


/// What the market buttons work on.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Trade<'w> {
    ship: ResMut<'w, Ship>,
    stocks: ResMut<'w, Stocks>,
    model: Res<'w, SystemModel>,
    clock: Res<'w, SimClock>,
    msg: ResMut<'w, Message>,
}

/// How much fuel filling the tank here would take: what it lacks, as much
/// as the station has and the credits run to, t; and whether it is full.
fn refuel_amount(ship: &Ship, price: i64, stock: i64) -> (f32, bool) {
    let lack = (ship.fuel_cap() - ship.fuel).max(0.0);
    if lack < 0.05 {
        return (0.0, true);
    }
    let afford = ship.credits.max(0) as f32 / price.max(1) as f32;
    (lack.min(stock.max(0) as f32).min(afford), false)
}

impl Trade<'_> {
    /// Fill the tank from the station's fuel, for what it costs (as much
    /// as there is, as the credits run to).
    fn refuel(&mut self) {
        if !self.ship.docked {
            return;
        }
        let here = self.ship.station;
        let price = market::station_prices(self.model.station_info(here))[market::FUEL];
        let usual = market::usual_stock_at(&self.model, here);
        let key = market::stock_key(self.model.index, self.model.station_no(here));
        let stock = self.stocks.get(key, usual, self.clock.t)[market::FUEL];
        let (t, full) = refuel_amount(&self.ship, price, stock);
        if full {
            self.msg.show("The tank is full.");
            return;
        }
        if t <= 0.0 {
            self.msg.show(if stock <= 0 { "No fuel here." } else { "Not enough credits." });
            return;
        }
        let cost = (t as f64 * price as f64).ceil() as i64;
        self.ship.credits -= cost;
        self.ship.fuel = (self.ship.fuel + t).min(self.ship.fuel_cap());
        let mut delta = [0; market::N_GOODS];
        delta[market::FUEL] = -(t.ceil() as i64);
        self.stocks.change(key, usual, self.clock.t, delta);
        self.msg.show(format!("Tank refuelled: {t:.1} t for {cost} cr ({:.1} / {:.0} t).", self.ship.fuel, self.ship.fuel_cap()));
    }

    fn buy(&mut self, g: usize, want: u32) {
        if !self.ship.docked {
            return;
        }
        let here = self.ship.station;
        let st = self.model.station_info(here);
        let price = market::station_prices(st)[g];
        let usual = market::usual_stock_at(&self.model, here);
        let key = market::stock_key(self.model.index, self.model.station_no(here));
        let stock = self.stocks.get(key, usual, self.clock.t)[g].max(0) as u32;
        let room = self.ship.capacity() - self.ship.cargo_used();
        let afford = (self.ship.credits.max(0) / price) as u32;
        let n = want.min(stock).min(room).min(afford);
        let good = market::GOODS[g];
        if n == 0 {
            self.msg.show(if stock == 0 {
                format!("{} has no {good} left.", st.name)
            } else if room == 0 {
                "Cargo hold full.".to_string()
            } else {
                "Not enough credits.".to_string()
            });
            return;
        }
        self.ship.bought(g, n, price * n as i64);
        self.ship.credits -= price * n as i64;
        let mut delta = [0; market::N_GOODS];
        delta[g] = -(n as i64);
        self.stocks.change(key, usual, self.clock.t, delta);
        self.msg.show(format!("Bought {n} t of {good} for {} cr.", price * n as i64));
    }

    fn sell(&mut self, g: usize, want: u32) {
        if !self.ship.docked {
            return;
        }
        let here = self.ship.station;
        let st = self.model.station_info(here);
        let price = market::sell_price(market::station_prices(st)[g]);
        let n = want.min(self.ship.cargo[g]);
        let good = market::GOODS[g];
        if n == 0 {
            self.msg.show(format!("No {good} to sell."));
            return;
        }
        let cost = self.ship.take_out(g, n);
        self.ship.credits += price * n as i64;
        // (the station's faction the better for it)
        crate::factions::on_sale(&mut self.ship.standing, crate::factions::station_owner(st), price * n as i64);
        let mut delta = [0; market::N_GOODS];
        delta[g] = n as i64;
        let usual = market::usual_stock_at(&self.model, here);
        self.stocks.change(market::stock_key(self.model.index, self.model.station_no(here)), usual, self.clock.t, delta);
        // (what it made, against what it cost: nothing, mined or salvaged)
        let got = price * n as i64;
        let gain = got - cost;
        let how = if cost == 0 {
            "all profit (it cost you nothing)".to_string()
        } else if gain >= 0 {
            format!("you paid {cost}: a profit of {gain} cr")
        } else {
            format!("you paid {cost}: a loss of {} cr", -gain)
        };
        self.msg.show(format!("Sold {n} t of {good} for {got} cr, {how}."));
    }
}

/// what mending the hull costs, cr: by the damage and the hull's size
/// Mend the hull, for its cost.
fn repair(ship: &mut Ship, msg: &mut Message) {
    let cost = repair_cost(ship);
    if cost == 0 {
        msg.show("The hull is sound.");
    } else if ship.credits < cost {
        msg.show(format!("Not enough credits: the repair costs {cost} cr."));
    } else {
        ship.credits -= cost;
        ship.hull = 1.0;
        msg.show(format!("Hull repaired for {cost} cr."));
    }
}

fn repair_cost(ship: &Ship) -> i64 {
    let missing = (1.0 - ship.hull as f64).max(0.0);
    (missing * 100.0 * CLASSES[ship.class].hull_strength() * 0.4).ceil() as i64
}

/// what changing to ship class `class` costs, the present ship going in
/// part exchange (negative: the yard pays)
fn exchange_cost(ship: &Ship, class: usize) -> i64 {
    CLASSES[class].price() - CLASSES[ship.class].trade_in()
}

/// Buy ship class `class`, the present one in part exchange; the cargo
/// moves across.
fn buy_ship(class: usize, ship: &mut Ship, msg: &mut Message) {
    let c = &CLASSES[class];
    let cost = exchange_cost(ship, class);
    if class == ship.class {
        msg.show(format!("You fly a {} already.", c.name));
    } else if ship.cargo_used() > c.capacity {
        msg.show(format!("The {} holds {} t: sell some cargo first ({} t aboard).", c.name, c.capacity, ship.cargo_used()));
    } else if ship.fit.externals() > c.external_slots() {
        msg.show(format!("The {} has {} external slots: your drone and missile bays take {}.", c.name, c.external_slots(), ship.fit.externals()));
    } else if ship.credits < cost {
        msg.show(format!("Not enough credits: the {} costs {cost} cr with your ship in part exchange.", c.name));
    } else {
        ship.credits -= cost;
        ship.class = class;
        // (its tank may be smaller; and its slots fewer)
        ship.fuel = ship.fuel.min(c.fuel_cap);
        ship.fit.compact(c.external_slots());
        // (a new hull: its systems as good as new)
        ship.health = Default::default();
        msg.show(if cost >= 0 {
            format!("Bought a {} for {cost} cr, your old ship in part exchange.", c.name)
        } else {
            format!("Changed to a {}; the yard paid you {} cr.", c.name, -cost)
        });
    }
}

/// O opens and closes the screen while docked; it opens on docking, and
/// closes on undocking or with Esc.
pub fn input(
    keys: Res<ButtonInput<KeyCode>>,
    ship: Res<Ship>,
    mut screen: ResMut<StationScreen>,
    mut msg: ResMut<Message>,
    mut clock: ResMut<SimClock>,
) {
    let was_open = screen.open;
    if ship.docked != screen.was_docked {
        screen.was_docked = ship.docked;
        screen.open = ship.docked;
        if ship.docked {
            screen.ship_open = false;
            screen.tab = Tab::Station;
        }
    }
    if keys.just_pressed(KeyCode::KeyI) {
        screen.ship_open = !screen.ship_open;
        if screen.ship_open {
            screen.open = false;
        }
    }
    if keys.just_pressed(KeyCode::KeyO) {
        if ship.docked {
            screen.open = !screen.open;
            if screen.open {
                screen.ship_open = false;
            }
        } else {
            msg.show("The station screen opens when docked.");
        }
    }
    if keys.just_pressed(KeyCode::Escape) {
        screen.open = false;
        screen.ship_open = false;
    }
    // the screen coming up: time back to x1 (any rate may be picked
    // again on it)
    if screen.open && !was_open {
        clock.wanted = 0;
    }
}

/// Station type by size.
fn station_kind(size: f32) -> &'static str {
    match size {
        s if s < 0.2 => "outpost",
        s if s < 0.45 => "small station",
        s if s < 0.75 => "station",
        _ => "orbital city",
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub struct ScreenUi<'w, 's> {
    root: Single<'w, 's, &'static mut Node, With<ScreenRoot>>,
    hud: Single<'w, 's, &'static mut Visibility, (With<crate::hud::HudRoot>, Without<PreviewModel>)>,
    pages: Query<'w, 's, (&'static Page, &'static mut Node), Without<ScreenRoot>>,
    yard_pages: Query<'w, 's, (&'static YardPage, &'static mut Node), (Without<ScreenRoot>, Without<Page>)>,
    tabs: Query<'w, 's, (&'static TabButton, &'static mut BackgroundColor, &'static mut ButtonColour, &'static mut Node), (Without<YardButton>, Without<ScreenRoot>, Without<Page>, Without<YardPage>)>,
    yard_tabs: Query<'w, 's, (&'static YardButton, &'static mut BackgroundColor, &'static mut ButtonColour, &'static mut Node), (Without<TabButton>, Without<ScreenRoot>, Without<Page>, Without<YardPage>)>,
    rows: Query<'w, 's, (&'static ShipRow, &'static mut BackgroundColor), (Without<TabButton>, Without<YardButton>)>,
    module_rows: Query<'w, 's, (&'static ModuleRow, &'static mut BackgroundColor, &'static mut Node), (Without<TabButton>, Without<YardButton>, Without<ShipRow>, Without<ScreenRoot>, Without<Page>, Without<YardPage>)>,
    texts: Query<
        'w,
        's,
        (
            &'static mut Text,
            Option<&'static TitleText>,
            Option<&'static StatusText>,
            Option<&'static StationInfoText>,
            Option<&'static ShipInfoText>,
            Option<&'static MarketCell>,
            Option<&'static ModuleInfoText>,
            Option<&'static ModuleFitted>,
        ),
        Without<DockedCell>,
    >,
    labels: Query<'w, 's, (&'static Children, &'static DynLabel)>,
    ui_scale: ResMut<'w, UiScale>,
    window: Single<'w, 's, &'static Window, With<PrimaryWindow>>,
}

/// Show the screen as it stands: the page open, its numbers, the docked
/// ships, and the 3D views.
#[allow(clippy::too_many_arguments)]
pub fn update(
    mut commands: Commands,
    mut screen: ResMut<StationScreen>,
    map: Res<crate::map::MapState>,
    model: Res<SystemModel>,
    galaxy: Res<Galaxy>,
    ship: Res<Ship>,
    clock: Res<SimClock>,
    fleet: Res<Fleet>,
    mut stocks: ResMut<Stocks>,
    time: Res<Time>,
    mut ui: ScreenUi,
    docked_list: Single<(Entity, Option<&Children>), With<DockedList>>,
    mut docked_cells: Query<(&DockedCell, &mut Text), (Without<TitleText>, Without<StatusText>, Without<StationInfoText>, Without<ShipInfoText>, Without<MarketCell>)>,
    mut previews: Previews,
) {
    let shown = screen.shown(&map);
    let ship_shown = screen.ship_shown(&map);
    ui.root.display = if shown { Display::Flex } else { Display::None };
    // scale the screens to the window (the HUD and map keep their size)
    let scale = if shown || ship_shown {
        (ui.window.width() / DESIGN_SIZE.x).min(ui.window.height() / DESIGN_SIZE.y).max(0.5)
    } else {
        1.0
    };
    if (ui.ui_scale.0 - scale).abs() > 1e-3 {
        ui.ui_scale.0 = scale;
    }
    if shown || ship_shown {
        **ui.hud = Visibility::Hidden;
    }
    // only the big stations have shipyards; a mining corporation's
    // stations an outfitter (its drones)
    let here = ship.docked.then(|| model.station_info(ship.station));
    let yard = here.is_some_and(|st| st.shipyard || outfitter(st));
    let full_yard = here.is_some_and(|st| st.shipyard);
    if !full_yard && screen.yard == Yard::Ships {
        screen.yard = Yard::Upgrades;
    }
    // (what is on sale here: the module picked one of them)
    let sells = |k: usize| here.is_some_and(|st| on_sale(k, st));
    if yard && !sells(screen.module) {
        if let Some(k) = (0..MODULES.len() + crate::weapons::MISSILES.len()).find(|&k| sells(k)) {
            screen.module = k;
        }
    }
    if !yard && screen.tab == Tab::Shipyard {
        screen.tab = Tab::Station;
    }
    for (b, _, _, mut node) in ui.tabs.iter_mut() {
        let want = if b.0 == Tab::Shipyard && !yard { Display::None } else { Display::Flex };
        if node.display != want {
            node.display = want;
        }
    }
    let own = ship_shown.then(|| OwnShip::of(&ship));
    previews.update(&mut commands, &mut screen, &model, ship.station, shown, own, time.delta_secs());
    if !shown {
        return;
    }
    for (p, mut node) in ui.pages.iter_mut() {
        node.display = if p.0 == screen.tab { Display::Flex } else { Display::None };
    }
    for (p, mut node) in ui.yard_pages.iter_mut() {
        node.display = if p.0 == screen.yard { Display::Flex } else { Display::None };
    }
    for (b, mut bg, mut c, _) in ui.tabs.iter_mut() {
        let want = if b.0 == screen.tab { SELECTED } else { BUTTON };
        if c.0 != want {
            c.0 = want;
            bg.0 = want;
        }
    }
    for (b, mut bg, mut c, mut node) in ui.yard_tabs.iter_mut() {
        let show = if b.0 == Yard::Ships && !full_yard { Display::None } else { Display::Flex };
        if node.display != show {
            node.display = show;
        }
        let want = if b.0 == screen.yard { SELECTED } else { BUTTON };
        if c.0 != want {
            c.0 = want;
            bg.0 = want;
        }
    }
    for (r, mut bg, mut node) in ui.module_rows.iter_mut() {
        let show = if sells(r.0) { Display::Flex } else { Display::None };
        if node.display != show {
            node.display = show;
        }
        bg.0 = if r.0 == screen.module {
            SELECTED
        } else if MODULES.get(r.0).map_or_else(|| crate::weapons::count(&ship, r.0 - MODULES.len()) > 0, |m| ship.fit.fitted(m)) {
            Color::srgba(0.1, 0.18, 0.12, 1.0)
        } else {
            Color::NONE
        };
    }
    for (r, mut bg) in ui.rows.iter_mut() {
        bg.0 = if r.0 == screen.pick {
            SELECTED
        } else if r.0 == ship.class {
            Color::srgba(0.1, 0.18, 0.12, 1.0)
        } else {
            Color::NONE
        };
    }

    let here = ship.station;
    let st = model.station_info(here);
    let sys = &galaxy.systems[model.index];
    let prices = market::station_prices(st);
    let stock = stocks.get(market::stock_key(model.index, model.station_no(here)), market::usual_stock_at(&model, here), clock.t);
    // (the traffic docks at the system's main station)
    let docked: Vec<u32> = if Some(here) == model.hub { fleet.positions().map(|(id, _)| id).filter(|&id| fleet.is_docked(id)).collect() } else { Vec::new() };
    let c = &CLASSES[ship.class];

    let title = format!("{}  -  {} system", st.name, sys.name);
    let status = format!(
        "{} cr    hold {} / {} t    fuel {:.1} / {:.0} t    {}",
        ship.credits,
        ship.cargo_used(),
        ship.capacity(),
        ship.fuel,
        ship.fuel_cap(),
        c.name
    );
    let planet = model.bodies[here].orbit.map_or(0, |o| o.parent);
    let dock = model.dock(here);
    let free = (0..dock.ports.len())
        .filter(|&p| dock.occupied.get(p).is_some_and(|o| o.is_none()) && ship.port != Some(p))
        .count();
    let moons = model.bodies.iter().filter(|b| b.kind == BodyKind::Moon).count();
    let in_reach = galaxy::neighbours(&galaxy.systems, model.index, JUMP_RANGE).len();
    let info = format!(
        "{}\n{}, {} economy\norbiting {} ({}) {} up\n{} people on {}\ndocking ports: {}, {} free\nships docked: {}\n\nSYSTEM {}\n{}\n{} planets, {} moons{}\n{} systems within jump range ({:.0} ly)",
        st.name,
        station_kind(st.size()),
        st.economy.label(),
        model.bodies[planet].name,
        model.bodies[planet].look.map_or("planet", |l| l.label()),
        crate::hud::fmt_dist(st.orbit_radius - model.bodies[planet].radius),
        galaxy::fmt_population(st.population),
        model.bodies[planet].name,
        dock.ports.len(),
        free,
        docked.len() + 1,
        sys.name,
        model.info.star_label(),
        model.info.planets.len(),
        moons,
        if model.info.asteroids.is_empty() { String::new() } else { ", an asteroid belt".to_string() },
        in_reach,
        JUMP_RANGE,
    );
    let pick = &CLASSES[screen.pick];
    let (p0, p1) = (pick.perf(0), pick.perf(pick.capacity));
    let ship_info = format!(
        "{}\ntype: {}\nlength {:.0} m, hold {} t, {:.0} t empty\nengine {:.1} g empty, {:.1} g full\nturns {:.0} deg/s empty, {:.0} deg/s full\nhull strength {:.0}, {} external slot{}\nprice {} cr\nyour {}: {} cr in part exchange",
        pick.name,
        pick.kind,
        pick.length,
        pick.capacity,
        pick.dry_t,
        p0.main / 9.81,
        p1.main / 9.81,
        p0.turn_rate.to_degrees(),
        p1.turn_rate.to_degrees(),
        pick.hull_strength(),
        pick.external_slots(),
        if pick.external_slots() == 1 { "" } else { "s" },
        pick.price(),
        c.name,
        c.trade_in(),
    );
    let buy_label = if screen.pick == ship.class {
        "Your ship".to_string()
    } else {
        let cost = exchange_cost(&ship, screen.pick);
        if cost >= 0 { format!("Buy for {cost} cr") } else { format!("Change, and get {} cr", -cost) }
    };

    // the tank filled from the station's fuel: how much, for how much
    let refuel_label = match refuel_amount(&ship, prices[market::FUEL], stock[market::FUEL]) {
        (_, true) => "Tank full".to_string(),
        (t, false) if t > 0.0 => format!("Refuel tank: {t:.1} t, {} cr", (t as f64 * prices[market::FUEL] as f64).ceil() as i64),
        _ => "Refuel tank".to_string(),
    };
    let repair_label = match repair_cost(&ship) {
        0 => "Hull 100%".to_string(),
        c => format!("Repair hull: {:.0}% now, {c} cr", ship.hull * 100.0),
    };

    // the module picked: what it does, and what it would do for this ship
    let (module_info, module_buy, module_sell) = match MODULES.get(screen.module) {
        Some(m) => module_texts(&ship, m),
        None => {
            let k = screen.module - MODULES.len();
            let ty = &crate::weapons::MISSILES[k];
            (crate::weapons::missile_info(&ship, k), format!("Buy one for {} cr", ty.price), format!("Sell one for {} cr", ty.price / 2))
        }
    };

    for (mut t, title_m, status_m, info_m, ship_m, market_m, module_m, fitted_m) in ui.texts.iter_mut() {
        let s = if module_m.is_some() {
            module_info.clone()
        } else if let Some(f) = fitted_m {
            match MODULES.get(f.0) {
                Some(m) if m.kind.counted() && ship.fit.fitted(m) => format!("x{}", ship.fit.count(m)),
                Some(m) => if ship.fit.fitted(m) { "fitted".to_string() } else { String::new() },
                None => match crate::weapons::count(&ship, f.0 - MODULES.len()) {
                    0 => String::new(),
                    n => format!("x{n}"),
                },
            }
        } else if title_m.is_some() {
            title.clone()
        } else if status_m.is_some() {
            status.clone()
        } else if info_m.is_some() {
            info.clone()
        } else if ship_m.is_some() {
            ship_info.clone()
        } else if let Some(&MarketCell(g, col)) = market_m {
            market_cell(g, col, &prices, &stock, &ship)
        } else {
            continue;
        };
        if t.0 != s {
            t.0 = s;
        }
    }
    let labels: Vec<(Entity, String)> = ui
        .labels
        .iter()
        .filter_map(|(ch, which)| {
            let s = match which {
                DynLabel::Ship => &buy_label,
                DynLabel::Repair => &repair_label,
                DynLabel::Refuel => &refuel_label,
                DynLabel::ModuleBuy => &module_buy,
                DynLabel::ModuleSell => &module_sell,
            };
            ch.first().map(|&e| (e, s.clone()))
        })
        .collect();
    for (e, s) in labels {
        if let Ok((mut t, ..)) = ui.texts.get_mut(e) {
            if t.0 != s {
                t.0 = s;
            }
        }
    }

    // the docked ships, yours first
    let mut rows: Vec<[String; 5]> = vec![[
        "your ship".into(),
        c.name.to_string(),
        ship.port.map_or(String::new(), |p| (p + 1).to_string()),
        "docked".into(),
        ship.jump_dest.map_or(String::new(), |j| galaxy.systems[j].name.clone()),
    ]];
    for id in docked {
        let Some(n) = fleet.npc(id) else { continue };
        let (what, bound) = fleet.activity(id).unwrap_or_default();
        // "docked at port 3, unloading": the port, and what it is doing
        let (port, doing) = match what.strip_prefix("docked at port ").and_then(|r| r.split_once(", ")) {
            Some((p, d)) => (p.to_string(), d.to_string()),
            None => (String::new(), what),
        };
        rows.push([
            n.name.clone(),
            CLASSES[n.class].name.to_string(),
            port,
            doing,
            bound.map_or(String::new(), |b| galaxy.systems[b].name.clone()),
        ]);
    }
    let (list, children) = *docked_list;
    let have = children.map_or(0, |c| c.len());
    if have != rows.len() {
        commands.entity(list).despawn_related::<Children>();
        commands.entity(list).with_children(|l| {
            for (r, row) in rows.iter().enumerate() {
                l.spawn(Node { column_gap: Val::Px(8.0), ..default() }).with_children(|cells| {
                    for (col, (w, _)) in DOCKED_COLUMNS.iter().enumerate() {
                        let colour = if r == 0 { AMBER } else { GREEN };
                        cells.spawn((cell(*w, &row[col], 14.0, colour), DockedCell(r, col)));
                    }
                });
            }
        });
    } else {
        for (dc, mut t) in docked_cells.iter_mut() {
            if let Some(s) = rows.get(dc.0).map(|r| &r[dc.1]) {
                if &t.0 != s {
                    t.0 = s.clone();
                }
            }
        }
    }
}

/// (dev) every station sells everything
pub static DEV_ALL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether this station sells item `k` of the upgrades list (the
/// modules, then the missiles): a shipyard all the standard ones, and its
/// owner's own makes; a mining corporation's outfitter its drones and its
/// own makes.
fn on_sale(k: usize, st: &crate::galaxy::StationInfo) -> bool {
    if DEV_ALL.load(std::sync::atomic::Ordering::Relaxed) {
        return true;
    }
    let owner = crate::factions::station_owner(st);
    match MODULES.get(k) {
        Some(m) => match m.faction {
            Some(f) => owner == Some(f),
            None => st.shipyard || m.kind == modules::Kind::Drone,
        },
        None => st.shipyard,
    }
}

/// a mining corporation's station: it sells drones
fn outfitter(st: &crate::galaxy::StationInfo) -> bool {
    crate::factions::station_owner(st).is_some_and(|f| crate::factions::FACTIONS[f as usize].kind == crate::factions::Kind::Mining)
}

/// a module's figures, for the shipyard: what it reaches, how fast it
/// works, what it hits for
fn module_figures(m: &modules::Module) -> String {
    use modules::Kind;
    match m.kind {
        Kind::Drone => format!("\nreach {}, mines a load in {:.0} s\n", crate::hud::fmt_dist(crate::drone::drone_range(m.mk)), crate::drone::drone_mine_secs(m.mk)),
        Kind::Pds => {
            let g = crate::pds::spec(m.mk);
            format!("\n{:.0} rounds/s, {:.2} warhead points a round, a close round downs a missile {:.0}% of the time\n", g.rate, g.points, crate::pds::kill_chance(g.tracking) * 100.0)
        }
        Kind::MissileBay => format!("\nreleases in {:.2} s, warheads x{:.2}\n", crate::weapons::bay_delay(m.mk), crate::weapons::bay_punch(m.mk)),
        Kind::Railgun => format!("\n{:.0} warhead points a hit, charges in {:.0} s\n", crate::railgun::slug_points(m.mk), crate::railgun::recycle(m.mk)),
        Kind::Engines => format!("\nthrust x{:.2}, fuel x{:.2}\n", modules::engine_k(m.mk), modules::engine_fuel_k(m.mk)),
        Kind::JumpDrive => format!("\njumps up to {:.0} ly, warms up in {} s\n", crate::galaxy::drive_range(m.mk), modules::drive_warmup(m.mk)),
        Kind::Thrusters => {
            let (t, p) = modules::thruster_k(m.mk);
            format!("\nturning x{t:.1}, side push x{p:.1}\n")
        }
        _ => String::new(),
    }
}

/// What the shipyard says of module `m`: what it does (and would do for
/// this ship), and its buy and sell buttons' labels.
fn module_texts(ship: &Ship, m: &modules::Module) -> (String, String, String) {
    let c = &CLASSES[ship.class];
    // (its lines run on, to wrap as the panel is wide)
    let mut module_info = format!("{}\n{}\n", m.name.to_uppercase(), m.about.replace('\n', " "));
    if let Some(f) = m.faction {
        let fac = &crate::factions::FACTIONS[f as usize];
        let s = ship.standing[f as usize];
        module_info += &format!(
            "\n{}'s own make: sold to pilots standing {:+.0} or better with them; yours {:+.0}{}\n",
            fac.name,
            modules::SPECIAL_STANDING,
            s,
            if s >= modules::SPECIAL_STANDING { "" } else { ": NOT ENOUGH" }
        );
    }
    module_info += &module_figures(m);
    if matches!(m.kind, modules::Kind::Engines | modules::Kind::Thrusters) {
        let base = c.perf(ship.cargo_used());
        let mut with = ship.fit;
        with.set(m.kind, m.mk);
        let (now, then) = (ship.fit.apply(base), with.apply(base));
        module_info += &format!(
            "\nyour {} as laden: {:.2} g, turns {:.0} deg/s\nwith this: {:.2} g, turns {:.0} deg/s\n",
            c.name,
            now.main / 9.81,
            now.turn_rate.to_degrees(),
            then.main / 9.81,
            then.turn_rate.to_degrees()
        );
    }
    module_info += &match ship.fit.current(m.kind) {
        Some(cur) if cur.mk == m.mk => "\nFITTED".to_string(),
        Some(cur) => format!("\nfitted now: {} (part exchange {} cr)", cur.name, cur.resale()),
        None => "\nnot fitted".to_string(),
    };
    if m.kind.external() {
        module_info += &format!("\nexternal slots: {} of {} taken", ship.fit.externals(), c.external_slots());
    }
    if m.kind.counted() {
        module_info += &format!("\n{}s fitted: {}", m.kind.label(), ship.fit.mk(m.kind));
    }
    let module_buy = if m.kind.counted() {
        format!("Add one for {} cr", m.price)
    } else if ship.fit.fitted(m) {
        "Fitted".to_string()
    } else {
        let cost = modules::exchange_cost(&ship.fit, m);
        if cost >= 0 { format!("Buy for {cost} cr") } else { format!("Exchange, and get {} cr", -cost) }
    };
    let module_sell = if !ship.fit.fitted(m) {
        "Sell".to_string()
    } else if m.kind.required() {
        "Exchange only".to_string()
    } else if m.kind.counted() {
        format!("Sell one for {} cr", m.resale())
    } else {
        format!("Sell for {} cr", m.resale())
    };

    (module_info, module_buy, module_sell)
}

/// A cell of the market: good `g` (fuel past the goods), column `col`.
fn market_cell(g: usize, col: usize, prices: &[i64; market::N_GOODS], stock: &[i64; market::N_GOODS], ship: &Ship) -> String {
    match col {
        0 => market::GOODS[g].to_string(),
        1 => prices[g].to_string(),
        2 => market::sell_price(prices[g]).to_string(),
        3 => stock[g].to_string(),
        4 => ship.cargo[g].to_string(),
        // what it cost you, a tonne, and what a tonne sold here makes on it
        _ => match ship.paid_per_t(g) {
            None => String::new(),
            Some(p) => {
                let d = market::sell_price(prices[g]) as f64 - p;
                format!("{p:.0} ({}{:.0})", if d >= 0.0 { "+" } else { "-" }, d.abs())
            }
        },
    }
}

/// Your ship as the ship screen shows it.
#[derive(Clone, Copy)]
pub struct OwnShip {
    class: usize,
    /// containers aboard
    shown: usize,
    marks: crate::ship_model::Marks,
    drone: bool,
}

impl OwnShip {
    fn of(ship: &Ship) -> OwnShip {
        OwnShip {
            class: ship.class,
            shown: CLASSES[ship.class].containers_loaded(ship.cargo_used()),
            marks: crate::ship_model::Marks::of_ship(ship),
            drone: false,
        }
    }

    /// what the model was built for, to tell when it must be built again
    fn key(&self) -> usize {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (self.class, self.shown, self.marks, self.drone).hash(&mut h);
        h.finish() as usize
    }
}

/// The 3D views: their cameras, lights and models.
#[derive(bevy::ecs::system::SystemParam)]
pub struct Previews<'w, 's> {
    cameras: Query<'w, 's, (&'static PreviewCamera, &'static mut Camera, &'static mut Transform)>,
    lights: Query<'w, 's, (&'static PreviewLight, &'static mut Transform), Without<PreviewCamera>>,
    models: Query<'w, 's, (Entity, &'static mut PreviewModel, &'static mut Visibility)>,
    views: Query<'w, 's, (&'static ImageNode, &'static ComputedNode), With<Preview>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    images: ResMut<'w, Assets<Image>>,
}

impl Previews<'_, '_> {
    fn update(&mut self, commands: &mut Commands, screen: &mut StationScreen, model: &SystemModel, ship_station: usize, shown: bool, own: Option<OwnShip>, dt: f32) {
        let want_station = shown && screen.tab == Tab::Station;
        let want_ship = shown && screen.tab == Tab::Shipyard && screen.yard == Yard::Ships;
        let want_module = shown && screen.tab == Tab::Shipyard && screen.yard == Yard::Upgrades;
        let wants = |w: Preview| match w {
            Preview::Station => want_station,
            Preview::Ship => want_ship,
            Preview::Module => want_module,
            Preview::Own => own.is_some(),
        };

        // each view renders at its size on screen, in physical pixels, so it
        // stays sharp however big the window is
        for (img, node) in self.views.iter() {
            let px = node.size().round().as_uvec2();
            if px.x == 0 || px.y == 0 {
                continue; // on a page not shown
            }
            if self.images.get(&img.image).is_some_and(|i| i.size() != px) {
                if let Some(mut i) = self.images.get_mut(&img.image) {
                    i.resize(Extent3d { width: px.x, height: px.y, depth_or_array_layers: 1 });
                }
            }
        }

        // (re)build the models for this system's station and the ship
        // picked, while their views are open
        let mut have = (false, false, false, false);
        for (e, mut m, mut vis) in self.models.iter_mut() {
            let wanted = wants(m.which);
            let of = match m.which {
                Preview::Station => model.index * 64 + ship_station,
                Preview::Ship => screen.pick,
                Preview::Module => screen.module,
                Preview::Own => own.map_or(m.of, |o| o.key()),
            };
            if m.of != of {
                commands.entity(e).despawn();
                continue;
            }
            match m.which {
                Preview::Station => have.0 = true,
                Preview::Ship => have.1 = true,
                Preview::Module => have.2 = true,
                Preview::Own => have.3 = true,
            }
            // its parts go on its render layer a frame after it is built:
            // hidden until then, so the main camera never sees it
            *vis = if wanted && !m.fresh { Visibility::Inherited } else { Visibility::Hidden };
            m.fresh = false;
        }
        if want_station && !have.0 {
            let st = model.station_info(ship_station);
            let (root, _, shape) = crate::station::build(commands, st.seed, st.size(), st.shipyard, &mut self.meshes, &mut self.materials, &mut self.images);
            crate::station::decal(commands, root, &shape, crate::factions::station_owner(st), &mut self.meshes, &mut self.materials, &mut self.images);
            commands.entity(root).insert((
                Visibility::Hidden,
                Propagate(RenderLayers::layer(STATION_LAYER)),
                PreviewModel { which: Preview::Station, of: model.index * 64 + ship_station, size: shape.radius, fresh: true },
            ));
        }
        if want_ship && !have.1 {
            let c = &CLASSES[screen.pick];
            let root = commands
                .spawn((
                    Transform::default(),
                    Visibility::Hidden,
                    crate::ship_model::Drives::default(),
                    Propagate(RenderLayers::layer(SHIP_LAYER)),
                    PreviewModel { which: Preview::Ship, of: screen.pick, size: c.length * 0.5, fresh: true },
                ))
                .id();
            // racks full, to show what it carries
            let full = c.containers_loaded(c.capacity);
            crate::ship_model::build_ship(commands, root, &mut self.meshes, &mut self.materials, &mut self.images, screen.pick, full, crate::ship_model::Marks::STANDARD);
        }
        if want_module && !have.2 {
            let root = commands.spawn((Transform::default(), Visibility::Hidden, Propagate(RenderLayers::layer(MODULE_LAYER)))).id();
            let size = crate::module_model::build(commands, root, &mut self.meshes, &mut self.materials, screen.module);
            commands.entity(root).insert(PreviewModel { which: Preview::Module, of: screen.module, size, fresh: true });
        }

        if let Some(o) = own.filter(|_| !have.3) {
            let root = commands
                .spawn((
                    Transform::default(),
                    Visibility::Hidden,
                    crate::ship_model::Drives::default(),
                    Propagate(RenderLayers::layer(OWN_LAYER)),
                    PreviewModel { which: Preview::Own, of: o.key(), size: CLASSES[o.class].length * 0.5, fresh: true },
                ))
                .id();
            crate::ship_model::build_ship(commands, root, &mut self.meshes, &mut self.materials, &mut self.images, o.class, o.shown, o.marks);
            for (slot, item) in o.marks.slots.0.iter().enumerate() {
                let Some((modules::Kind::Drone, mk)) = *item else { continue };
                let (at, r) = crate::drone::mount(o.class, slot);
                let bay = commands.spawn((Transform::from_translation(at).with_rotation(r), Visibility::Inherited)).id();
                commands.entity(root).add_child(bay);
                crate::drone::build_pod(commands, bay, &mut self.meshes, &mut self.materials, crate::drone::PodUse::Still, mk.clamp(1, 5));
            }
        }

        let mut sizes = (300.0, 30.0, 2.0, 30.0);
        for (_, m, _) in self.models.iter() {
            match m.which {
                Preview::Station => sizes.0 = m.size,
                Preview::Ship => sizes.1 = m.size,
                Preview::Module => sizes.2 = m.size,
                Preview::Own => sizes.3 = m.size,
            }
        }
        for (pc, mut cam, mut tr) in self.cameras.iter_mut() {
            let active = wants(pc.0);
            let size = match pc.0 {
                Preview::Station => sizes.0,
                Preview::Ship => sizes.1,
                Preview::Module => sizes.2,
                Preview::Own => sizes.3,
            };
            cam.is_active = active;
            if !active {
                continue;
            }
            let o = screen.orbit_mut(pc.0);
            // left alone, it turns slowly by itself
            o.idle += dt;
            if o.idle > IDLE_SECS {
                o.yaw += 0.15 * dt;
            }
            let rot = Quat::from_euler(EulerRot::YXZ, o.yaw, -o.pitch, 0.0);
            // the station's bounding radius takes in its long, thin truss: frame
            // it a little closer than that
            let fill = match pc.0 {
                Preview::Station => 0.75,
                Preview::Ship => 0.9,
                Preview::Own => 1.15,
                // sized by eye, a margin round them
                Preview::Module => 1.3,
            };
            let dist = size / (VIEW_FOV * 0.5).tan() * fill * o.zoom;
            *tr = Transform::from_translation(rot * Vec3::Z * dist).looking_at(Vec3::ZERO, Vec3::Y);
            let cam_rot = tr.rotation;
            for (pl, mut lt) in self.lights.iter_mut() {
                if pl.0 == pc.0 {
                    // the lights stay where they are relative to the camera
                    *lt = Transform::default().looking_to(cam_rot * -pl.1, Vec3::Y);
                }
            }
        }
    }
}
