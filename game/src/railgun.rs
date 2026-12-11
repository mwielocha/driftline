//! The railgun: a module in an external slot, a cannon on a pedestal on
//! top of the capsule driving a slug forward at 8 km/s, straight where
//! the nose points. It
//! hits hard (95, 115 and 135 warhead points by mark; Vanguard's Lance
//! 190), but its capacitors take a while to charge again: 24 s for a Mk1,
//! 15 s for a Mk2, 9 s for a Mk3, 12 s for the Lance.
//!
//! Switched on (the Weapon control window), a crosshair shows in the
//! middle of the view, red while the gun charges and green when it is
//! ready; Space (or the Fire button) fires the next one round. The shot: a gun's blast at the
//! muzzle (a flash, a tongue of flame, jets out of the muzzle brake, a
//! puff of gas), the ship kicked back a little, and the slug flying out,
//! a white-hot round with an orange tracer behind it; a hit flashes.

use crate::player::{Message, SimClock, Ship};
use crate::rng::Rng;
use crate::ships::{CLASSES, Design};
use crate::weapons::{Fx, Missiles, Side};
use crate::world::SystemModel;
use bevy::math::DVec3;
use bevy::prelude::*;

/// seconds to charge again, by mark
pub fn recycle(mk: u8) -> f64 {
    match mk {
        2 => 15.0,
        3 => 9.0,
        4 => 12.0,
        _ => 24.0,
    }
}
/// the slug's speed off the rails, m/s, and how long it flies, s
pub const SLUG_SPEED: f64 = 8_000.0;
const SLUG_SECS: f64 = 8.0;
/// what a hit does, warhead points, by model (4: Vanguard's Lance)
pub fn slug_points(mk: u8) -> f64 {
    match mk {
        2 => 115.0,
        3 => 135.0,
        4 => 190.0,
        _ => 95.0,
    }
}
/// a slug within this of a missile brings it down, m
const MISSILE_R: f64 = 3.0;
/// the kick back to the ship, m/s
const RECOIL: f64 = 0.4;
/// how long a slug's glowing round is, and its tracer tail at most, m
const CORE_LEN: f32 = 6.0;
const TAIL_LEN: f32 = 140.0;

/// A slug in flight.
struct Slug {
    pos: DVec3,
    vel: DVec3,
    until: f64,
    id: u64,
    /// when it was fired, game time
    t0: f64,
    /// fired this frame: where it is is where it starts
    fresh: bool,
    /// what it does to what it hits, warhead points
    points: f64,
    /// who fired it: the player's hit the traffic and its missiles, a
    /// warship's the player
    owner: Side,
}

/// the most railguns a ship carries (one an external slot)
pub const GUNS: usize = crate::modules::SLOTS;

#[derive(Resource)]
pub struct Rail {
    /// each railgun (by its place among them, front first) switched on:
    /// the crosshair shows, Space fires those charged
    pub on: [bool; GUNS],
    /// the nose on the lead (a slug fired now would hit the target):
    /// targeting assistance's (`lead`)
    pub aligned: bool,
    /// the shot at the target (`lead`): how far it is, m, the slug's time
    /// to it, s, how far the nose is off the lead, degrees, and whether it
    /// is on it; None without one in reach
    pub aim: Option<(f64, f64, f64, bool)>,
    /// each charged, 0..1
    pub charge: [f64; GUNS],
    /// the gun Space fires next (round they go, one a shot), and Fire
    /// clicked
    pub next: usize,
    pub fire_request: bool,
    slugs: Vec<Slug>,
    next_slug: u64,
    flown_to: f64,
    system: usize,
    rng: Rng,
}

impl Default for Rail {
    fn default() -> Self {
        Rail { on: [false; GUNS], aligned: false, aim: None, charge: [1.0; GUNS], next: 0, fire_request: false, slugs: Vec::new(), next_slug: 0, flown_to: 0.0, system: usize::MAX, rng: Rng::new(0x5A11_6A11) }
    }
}

impl Rail {
    /// any of the first `n` guns on
    pub fn any_on(&self, n: usize) -> bool {
        self.on[..n.min(GUNS)].iter().any(|&b| b)
    }

    /// the readiest of the first `n` guns that are on: its charge (0 with
    /// none on)
    pub fn best(&self, n: usize) -> f64 {
        (0..n.min(GUNS)).filter(|&i| self.on[i]).map(|i| self.charge[i]).fold(0.0, f64::max)
    }


    /// slugs in the player's fight: its own, or within `range` of `at`
    pub fn near(&self, at: DVec3, range: f64) -> bool {
        self.slugs.iter().any(|s| s.owner == Side::Player || (s.pos - at).length() < range)
    }
}

/// A flash or a ring of light at the railgun's muzzle, held there (as the
/// ship moves and turns) while it swells and fades: `ahead` m in front
/// of the muzzle.
#[derive(Component)]
pub struct MuzzleFx {
    t0: f32,
    secs: f32,
    size: f32,
    colour: [f32; 3],
    /// which way it is thrown, in the gun's frame (-Z: out of the
    /// muzzle), how far along that it sits, and how drawn out it is
    along: Vec3,
    ahead: f32,
    stretch: f32,
    material: Handle<StandardMaterial>,
    /// the gun's place among the railguns
    gun: usize,
}

/// A slug's look: its glowing round (`tail` false) or its tracer tail
/// streaming behind it.
#[derive(Component)]
pub struct SlugFx {
    id: u64,
    tail: bool,
}

/// The railgun's crosshair, and its line under it.
#[derive(Component)]
pub struct RailCross;
#[derive(Component)]
pub struct RailCrossText;
/// a tick on the crosshair's ring
#[derive(Component)]
pub struct RailTick;
/// The Weapon control window's railgun line: its row, its words, its
/// on / off button.
#[derive(Component)]
pub struct RailRow;
#[derive(Component)]
pub struct RailText;
/// The railgun's picture in the Weapon control window, its charge
/// filling behind it like a loading bar.
#[derive(Component)]
pub struct RailPicture(usize);
#[derive(Component)]
pub struct RailFill(usize);
#[derive(Component)]
pub struct RailImage(usize);

/// Railguns fired this frame, whose barrels kick back: the ship (None:
/// the player's) and which of its guns.
#[derive(Resource, Default)]
pub struct Kicks(pub Vec<(Option<u32>, usize)>);

/// how long the barrel takes to slam back, and to run out again, s
const KICK_BACK: f32 = 0.05;
const RUN_OUT: f32 = 1.1;

/// The recoil: a railgun's barrel, fired, slams back along its cradle
/// and runs out again, slowing as it comes home.
pub fn recoil(
    time: Res<Time>,
    mut kicks: ResMut<Kicks>,
    own: Query<Entity, With<crate::ship_model::ShipModel>>,
    npcs: Query<(Entity, &crate::npc::NpcModel)>,
    mut barrels: Query<(&mut crate::ship_model::RailBarrel, &mut Transform)>,
) {
    let now = time.elapsed_secs();
    for (who, gun) in kicks.0.drain(..) {
        let model = match who {
            None => own.iter().next(),
            Some(id) => npcs.iter().find(|(_, n)| n.0 == id).map(|(e, _)| e),
        };
        let Some(model) = model else { continue };
        for (mut b, _) in barrels.iter_mut() {
            if b.owner == model && b.gun == gun {
                b.fired = now;
            }
        }
    }
    for (b, mut tr) in barrels.iter_mut() {
        let u = now - b.fired;
        let back = if u < KICK_BACK {
            u / KICK_BACK
        } else if u < KICK_BACK + RUN_OUT {
            let v = (u - KICK_BACK) / RUN_OUT;
            // (eased: quick at first, settling home)
            1.0 - v * v * (3.0 - 2.0 * v)
        } else {
            0.0
        };
        let z = back * crate::ship_model::RAIL_RECOIL;
        if (tr.translation.z - z).abs() > 1e-4 {
            tr.translation.z = z;
        }
    }
}

/// where the ship's railgun `i`'s muzzle is, in its own frame
fn muzzle(ship: &Ship, i: usize) -> Vec3 {
    let Design::Modular(f) = &CLASSES[ship.class].design;
    let mk = ship.fit.marks(crate::modules::Kind::Railgun).get(i).copied().unwrap_or(1);
    let (at, _) = crate::ship_model::railgun_mount(f, ship.fit.slot_of(crate::modules::Kind::Railgun, i), mk);
    at + Vec3::NEG_Z * crate::ship_model::rail_muzzle(mk)
}

/// The crosshair in the middle of the view: a ring, red to green as the
/// gun charges, and what it is doing under it.
pub fn spawn_crosshair(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Percent(50.0),
                width: Val::Px(64.0),
                height: Val::Px(64.0),
                margin: UiRect { left: Val::Px(-32.0), top: Val::Px(-32.0), ..default() },
                border: UiRect::all(Val::Px(2.0)),
                border_radius: BorderRadius::MAX,
                display: Display::None,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BorderColor::all(Color::srgb(1.0, 0.2, 0.15)),
            bevy::picking::Pickable::IGNORE,
            RailCross,
        ))
        .with_children(|c| {
            // the ticks at the ring's four points
            for (l, t, w, h) in [(29.0, -8.0, 2.0, 10.0), (29.0, 58.0, 2.0, 10.0), (-8.0, 29.0, 10.0, 2.0), (58.0, 29.0, 10.0, 2.0)] {
                c.spawn((
                    Node { position_type: PositionType::Absolute, left: Val::Px(l), top: Val::Px(t), width: Val::Px(w), height: Val::Px(h), ..default() },
                    BackgroundColor(Color::srgb(1.0, 0.2, 0.15)),
                    bevy::picking::Pickable::IGNORE,
                    RailTick,
                ));
            }
            c.spawn((
                Text::new(""),
                TextFont::from_font_size(12.0),
                TextColor(Color::srgb(1.0, 0.2, 0.15)),
                Node { position_type: PositionType::Absolute, top: Val::Px(70.0), ..default() },
                bevy::picking::Pickable::IGNORE,
                RailCrossText,
            ));
        });
}

/// a railgun's picture in the Weapon control window, px on screen
pub const ICON: (f32, f32) = (30.0, 92.0);

/// The Weapon control window's railguns: a card, its name, a button
/// switching them all on or off, and each gun's picture left to right
/// (front first), its charge rising behind it like a loading bar (a
/// click switches it on or off), its mark and charge under it.
pub fn window_row(b: &mut ChildSpawnerCommands, icons: &crate::weapons::MissileIcons) {
    let text = |size: f32, c: Color| (TextFont::from_font_size(size), TextColor(c));
    b.spawn((
        Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), padding: UiRect::all(Val::Px(6.0)), border: UiRect::all(Val::Px(1.0)), margin: UiRect::top(Val::Px(5.0)), ..default() },
        BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.3)),
        BackgroundColor(Color::srgba(0.0, 0.05, 0.03, 0.92)),
        RailRow,
    ))
    .with_children(|card| {
        card.spawn(Node { justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center, height: Val::Px(20.0), ..default() }).with_children(|t| {
            t.spawn((Text::new(""), text(13.0, Color::srgb(0.55, 0.85, 1.0)), RailText));
            t.spawn((
                Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
                BorderColor::all(Color::srgba(1.0, 0.45, 0.35, 0.8)),
                BackgroundColor(Color::srgba(0.2, 0.05, 0.04, 1.0)),
            ))
            .with_children(|b| {
                b.spawn((Text::new("Fire"), text(12.0, Color::srgb(1.0, 0.6, 0.5)), bevy::picking::Pickable::IGNORE));
            })
            .observe(|ev: On<bevy::picking::events::PointerClick>, mut rail: ResMut<Rail>| {
                if ev.button == bevy::picking::pointer::PointerButton::Primary {
                    rail.fire_request = true;
                }
            });
        });
        // the shot at the target: range, the slug's time, the nose off the
        // lead
        card.spawn((Text::new(""), text(12.0, Color::srgb(0.5, 0.65, 0.58)), RailAimText));
        // the guns: a tile each, sharing the row (a few: wide, with their
        // figures and a charge bar beside the picture; many: compact, the
        // picture over its mark and charge); a click switches it on or off
        card.spawn(Node { column_gap: Val::Px(6.0), ..default() }).with_children(|row| {
            for i in 0..GUNS {
                row.spawn((
                    Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), align_items: AlignItems::Center, column_gap: Val::Px(8.0), row_gap: Val::Px(2.0), padding: UiRect::all(Val::Px(3.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
                    BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.2)),
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.15)),
                    RailGun(i),
                ))
                .with_children(|g| {
                    g.spawn((
                        Node { width: Val::Px(ICON.0 + 6.0), height: Val::Px(ICON.1 + 4.0), flex_shrink: 0.0, border: UiRect::all(Val::Px(2.0)), ..default() },
                        BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.5)),
                        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.25)),
                        bevy::picking::Pickable::IGNORE,
                        RailPicture(i),
                    ))
                    .with_children(|p| {
                        p.spawn((
                            Node { position_type: PositionType::Absolute, left: Val::Px(0.0), right: Val::Px(0.0), bottom: Val::Px(0.0), height: Val::Percent(0.0), ..default() },
                            BackgroundColor(Color::srgba(1.0, 0.2, 0.15, 0.35)),
                            bevy::picking::Pickable::IGNORE,
                            RailFill(i),
                        ));
                        p.spawn((
                            ImageNode::new(icons.rails[0].clone()),
                            Node { position_type: PositionType::Absolute, left: Val::Px(1.0), top: Val::Px(0.0), width: Val::Px(ICON.0), height: Val::Px(ICON.1), ..default() },
                            bevy::picking::Pickable::IGNORE,
                            RailImage(i),
                        ));
                    });
                    // its figures, and (wide) a charge bar under them
                    g.spawn((Node { flex_direction: FlexDirection::Column, flex_grow: 1.0, row_gap: Val::Px(4.0), ..default() }, bevy::picking::Pickable::IGNORE, RailDetail)).with_children(|d| {
                        d.spawn((Text::new(""), text(11.0, Color::srgb(0.5, 0.65, 0.58)), bevy::picking::Pickable::IGNORE, RailPct(i)));
                        d.spawn((
                            Node { height: Val::Px(6.0), width: Val::Percent(100.0), border: UiRect::all(Val::Px(1.0)), ..default() },
                            BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.4)),
                            bevy::picking::Pickable::IGNORE,
                            RailBarBox,
                        ))
                        .with_children(|b| {
                            b.spawn((Node { height: Val::Percent(100.0), width: Val::Percent(0.0), ..default() }, BackgroundColor(Color::srgb(0.3, 1.0, 0.4)), bevy::picking::Pickable::IGNORE, RailBar(i)));
                        });
                    });
                })
                .observe(move |ev: On<bevy::picking::events::PointerClick>, mut rail: ResMut<Rail>, mut msg: ResMut<Message>| {
                    if ev.button == bevy::picking::pointer::PointerButton::Primary {
                        rail.on[i] = !rail.on[i];
                        msg.show(if rail.on[i] { format!("Railgun {} on: Space fires it.", i + 1) } else { format!("Railgun {} off.", i + 1) });
                    }
                });
            }
        });
    });
}

/// a gun's figures and charge bar (beside its picture, or under it), the
/// bar's box and fill; the aim line
#[derive(Component)]
pub struct RailDetail;
#[derive(Component)]
pub struct RailBarBox;
#[derive(Component)]
pub struct RailBar(usize);
#[derive(Component)]
pub struct RailAimText;

/// this many guns or fewer: wide tiles, their figures beside the picture
const WIDE_GUNS: usize = 2;

/// a railgun in the card (its place among them), and its mark and charge
#[derive(Component)]
pub struct RailGun(usize);
#[derive(Component)]
pub struct RailPct(usize);

/// Charge the railguns, and fire them (Space, or Fire): one gun a shot,
/// round they go: the next one on and charged after the last fired.
#[allow(clippy::too_many_arguments)]
pub fn fire(mut fx: Fx, keys: Res<ButtonInput<KeyCode>>, clock: Res<SimClock>, mut ship: ResMut<Ship>, mut rail: ResMut<Rail>, mut msg: ResMut<Message>, mut last_t: Local<f64>, mut kicks: ResMut<Kicks>) {
    let marks: Vec<u8> = ship.fit.marks(crate::modules::Kind::Railgun).to_vec();
    let n = marks.len().min(GUNS);
    let dt = (clock.t - *last_t).clamp(0.0, 60.0);
    *last_t = clock.t;
    for i in n..GUNS {
        rail.on[i] = false;
    }
    for (i, &mk) in marks.iter().enumerate().take(GUNS) {
        rail.charge[i] = (rail.charge[i] + dt / recycle(mk)).min(1.0);
    }
    let t = clock.t;
    let clicked = std::mem::take(&mut rail.fire_request);
    if n == 0 || !(keys.just_pressed(KeyCode::Space) || clicked) {
        return;
    }
    if !rail.any_on(n) {
        msg.show("The railguns are off (Weapon control window).");
        return;
    }
    if ship.docked {
        msg.show("Not while docked.");
        return;
    }
    // round from the one up next
    let start = rail.next % n;
    let ready: Vec<usize> = (0..n).map(|k| (start + k) % n).filter(|&i| rail.on[i] && rail.charge[i] >= 1.0).collect();
    if ready.is_empty() {
        msg.show(format!("The railguns are charging: {:.0}%.", rail.best(n) * 100.0));
        return;
    }
    let gun = ready[0];
    rail.next = (gun + 1) % n;
    fire_guns(&mut fx, &mut ship, &mut rail, &mut msg, &marks, vec![gun], t, &mut kicks);
}

/// Fire railguns `guns` now: their slugs away, their blasts, the kick.
fn fire_guns(fx: &mut Fx, ship: &mut Ship, rail: &mut Rail, msg: &mut Message, marks: &[u8], guns: Vec<usize>, t: f64, kicks: &mut Kicks) {
    let fwd = ship.rot * DVec3::NEG_Z;
    let mut fired = 0;
    let mut said = None;
    for i in guns {
        if rail.charge[i] < 1.0 || !rail.on[i] {
            continue;
        }
        rail.charge[i] = 0.0;
        // damaged, it may misfire (the charge spent all the same)
        let h = ship.health.of(crate::modules::Kind::Railgun, i);
        if crate::systems::fails(h, crate::systems::roll()) {
            said = Some(if h <= 0.0 { format!("Railgun {} is wrecked: it won't fire.", i + 1) } else { format!("Railgun {} misfires ({:.0}%).", i + 1, h * 100.0) });
            continue;
        }
        let at = ship.pos + ship.rot * muzzle(ship, i).as_dvec3();
        // the slug
        rail.next_slug += 1;
        let id = rail.next_slug;
        rail.slugs.push(Slug { pos: at, vel: ship.vel + fwd * SLUG_SPEED, until: t + SLUG_SECS, id, t0: t, fresh: true, owner: Side::Player, points: slug_points(marks[i]) });
        let now = fx.time.elapsed_secs();
        let Fx { commands, meshes, materials, .. } = fx;
        spawn_slug_fx(commands, meshes, materials, id);
        // (all held on the muzzle as the ship moves and turns: `show`)
        // a gun's blast: a white-hot flash, a tongue of flame out ahead,
        // jets out of the muzzle brake's sides, and a puff of hot gas
        // swelling and fading
        for (size, secs, colour, along, ahead, stretch) in [
            (0.45f32, 0.1f32, [16.0f32, 13.0, 9.0], Vec3::NEG_Z, 0.1f32, 1.0f32),
            (0.35, 0.16, [9.0, 5.0, 1.6], Vec3::NEG_Z, 1.0, 3.0),
            (0.22, 0.14, [8.0, 4.5, 1.4], Vec3::X, 0.35, 2.4),
            (0.22, 0.14, [8.0, 4.5, 1.4], Vec3::NEG_X, 0.35, 2.4),
            (1.1, 0.45, [0.3, 0.26, 0.22], Vec3::NEG_Z, 0.8, 1.3),
        ] {
            let material = materials.add(StandardMaterial {
                base_color: Color::linear_rgb(colour[0], colour[1], colour[2]),
                unlit: true,
                alpha_mode: AlphaMode::Add,
                cull_mode: None,
                ..default()
            });
            let mesh = meshes.add(Sphere::new(1.0).mesh().uv(24, 12));
            commands.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(material.clone()),
                Transform::from_scale(Vec3::ZERO),
                bevy::light::NotShadowCaster,
                MuzzleFx { t0: now, secs, size, colour, along, ahead, stretch, material, gun: i },
                crate::world::SystemEntity,
            ));
        }
        // the kick, and the barrel slamming back
        ship.vel -= fwd * RECOIL;
        kicks.0.push((None, i));
        fired += 1;
    }
    msg.show(match (fired, said) {
        (0, Some(s)) => s,
        (0, None) => return,
        (1, _) => format!("Railgun {} fired.", rail.next.checked_sub(1).unwrap_or(marks.len().saturating_sub(1)) + 1),
        (k, _) => format!("{k} railguns fired."),
    });
}

/// A slug's look: a white-hot round, and a tracer tail of glowing plasma
/// streaming behind it, narrowing away (placed by `show`).
fn spawn_slug_fx(commands: &mut Commands, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>, id: u64) {
    for (tail, colour) in [(false, [16.0f32, 13.0, 9.0]), (true, [4.0, 1.9, 0.6])] {
        let material = materials.add(StandardMaterial {
            base_color: Color::linear_rgb(colour[0], colour[1], colour[2]),
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            ..default()
        });
        let mesh = if tail { meshes.add(Cone::new(1.0, 1.0).mesh().resolution(12)) } else { meshes.add(Capsule3d::new(1.0, 2.0).mesh().latitudes(6).longitudes(10)) };
        commands.spawn((Mesh3d(mesh), MeshMaterial3d(material), Transform::from_scale(Vec3::ZERO), bevy::light::NotShadowCaster, SlugFx { id, tail }, crate::world::SystemEntity));
    }
}

/// a warship fires its railgun at the player within this range, m, and
/// with its nose (led) this near on the player, rad
pub const NPC_RAIL_RANGE: f64 = 30_000.0;
const NPC_RAIL_AIM: f64 = 0.012;

/// Fly the slugs, and see what they hit (the player's: ships of the
/// traffic, missiles; a warship's: the player). Warships hunting the
/// player fire their railguns at it, their noses on it.
#[allow(clippy::too_many_arguments)]
pub fn fly(mut fx: Fx, clock: Res<SimClock>, mut rail: ResMut<Rail>, mut missiles: ResMut<Missiles>, mut fleet: ResMut<crate::npc::Fleet>, mut model: ResMut<SystemModel>, mut ship: ResMut<Ship>, mut msg: ResMut<Message>, mut kicks: ResMut<Kicks>) {
    if rail.system != model.index {
        rail.system = model.index;
        rail.slugs.clear();
        rail.flown_to = clock.t;
    }
    let (t0, t1) = (rail.flown_to, clock.t);
    rail.flown_to = t1;
    if t1 <= t0 {
        return;
    }
    let dt = t1 - t0;
    let now = fx.time.elapsed_secs();
    // warships fighting the player: a railgun charged, the nose (led for
    // the slug's flight) on the player, in range
    if !ship.docked {
        let shooters: Vec<(u32, DVec3, DVec3, bevy::math::DQuat)> = fleet.live_states().filter(|s| !s.4).map(|s| (s.0, s.1, s.2, s.3)).collect();
        for (id, p, v, q) in shooters {
            let Some(n) = fleet.npc(id) else { continue };
            let mk = n.arms.railgun;
            if mk == 0 || n.alert_until <= t1 || t1 < n.next_rail {
                continue;
            }
            let Design::Modular(f) = &CLASSES[n.class].design;
            let (mount, _) = crate::ship_model::railgun_mount(f, n.arms.slots().of(crate::modules::Kind::Railgun, 0), mk);
            let at = p + q * (mount + Vec3::NEG_Z * crate::ship_model::rail_muzzle(mk)).as_dvec3();
            let r = ship.pos - at;
            let d = r.length();
            let lead = (r + (ship.vel - v) * (d / SLUG_SPEED)).normalize_or(DVec3::NEG_Z);
            let fwd = q * DVec3::NEG_Z;
            if d > NPC_RAIL_RANGE || fwd.angle_between(lead) > NPC_RAIL_AIM {
                continue;
            }
            let name = n.name.clone();
            let h = n.health.of(crate::modules::Kind::Railgun, 0);
            if let Some(n) = fleet.npc_mut(id) {
                n.next_rail = t1 + recycle(mk) * 1.4;
            }
            // damaged, it may misfire
            if crate::systems::fails(h, crate::systems::roll()) {
                continue;
            }
            rail.next_slug += 1;
            let sid = rail.next_slug;
            rail.slugs.push(Slug { pos: at, vel: v + fwd * SLUG_SPEED, until: t1 + SLUG_SECS, id: sid, t0: t1, fresh: true, owner: Side::Npc(id), points: slug_points(mk) });
            let Fx { commands, meshes, materials, .. } = &mut fx;
            spawn_slug_fx(commands, meshes, materials, sid);
            crate::weapons::blast_coloured(commands, meshes, materials, now, at, v, t1, 1.2, 0.25, [16.0, 13.0, 9.0], None);
            kicks.0.push((Some(id), 0));
            msg.show(format!("RAILGUN: {name} fires at you!"));
            ship.fired_on(t1, format!("{name}'s railgun"));
        }
    }
    let me = CLASSES[ship.class].length as f64 * 0.35;
    let (my0, my1) = (ship.pos - ship.vel * dt, ship.pos);
    let ships: Vec<(u32, DVec3, DVec3, f64)> = fleet
        .live_states()
        .map(|(id, p, v, ..)| (id, p - v * dt, p, fleet.npc(id).map_or(15.0, |n| CLASSES[n.class].length as f64 * 0.35)))
        // (and the objects in space)
        .chain(ship.objects.iter().map(|o| (o.id, o.pos - o.vel * dt, o.pos, o.kind.size() as f64 * 0.35)))
        .collect();
    let in_flight: Vec<(u32, DVec3, DVec3, Side)> = missiles.states().map(|m| (m.0, m.1, m.2, m.4)).collect();
    let mut hits: Vec<(Option<u32>, Option<u32>, DVec3, DVec3, f64)> = Vec::new();
    let mut k = 0;
    while k < rail.slugs.len() {
        let s = &mut rail.slugs[k];
        // (one fired this frame is where it is at its end already)
        let h = if s.fresh { 0.0 } else { dt };
        s.fresh = false;
        let p0 = s.pos;
        s.pos += s.vel * h;
        let p1 = s.pos;
        let near = |q0: DVec3, q1: DVec3| {
            let (a, b) = (p0 - q0, p1 - q1);
            let d = b - a;
            let u = if d.length_squared() > 0.0 { (-a.dot(d) / d.length_squared()).clamp(0.0, 1.0) } else { 1.0 };
            ((a + d * u).length(), q0.lerp(q1, u) + a + d * u)
        };
        let mut hit = None;
        if let Side::Npc(by) = s.owner {
            // a warship's slug: at the player
            let (d, at) = near(my0, my1);
            if d < me {
                hits.push((None, None, at, ship.vel, 0.0));
                let name = fleet.npc(by).map_or("a warship".to_string(), |n| n.name.clone());
                crate::weapons::hit_player(&mut fx, &mut ship, &model, &mut msg, s.points, at, t1, &format!("a railgun slug from {name}"), false);
                rail.slugs.remove(k);
                continue;
            }
            if t1 >= s.until {
                rail.slugs.remove(k);
            } else {
                k += 1;
            }
            continue;
        }
        for m in &in_flight {
            if m.3 == Side::Player {
                continue;
            }
            let (d, at) = near(m.1 - m.2 * h, m.1);
            if d < MISSILE_R {
                hit = Some((None, Some(m.0), at, m.2, s.points));
                break;
            }
        }
        if hit.is_none() {
            for (id, q0, q1, r) in &ships {
                let (d, at) = near(*q0, *q1);
                if d < *r {
                    hit = Some((Some(*id), None, at, (*q1 - *q0) / dt.max(1e-6), s.points));
                    break;
                }
            }
        }
        let until = s.until;
        let _ = p1;
        if let Some(h) = hit {
            hits.push(h);
        }
        if hit.is_some() || t1 >= until {
            rail.slugs.remove(k);
        } else {
            k += 1;
        }
    }
    for (npc, missile, at, vel, points) in hits {
        let Fx { commands, meshes, materials, .. } = &mut fx;
        crate::weapons::blast_coloured(commands, meshes, materials, now, at, vel, t1, 7.0, 0.45, [14.0, 10.0, 6.0], None);
        if let Some(id) = missile {
            missiles.shoot_down(&mut fx, id, t1);
            msg.show("Railgun: a torpedo shot down.");
        }
        if let Some(id) = npc {
            let mut rng = Rng::new(rail.rng.next_u64());
            crate::weapons::hit_npc(&mut fx, &mut fleet, &mut model, &mut ship, &mut msg, &mut rng, id, points, at, t1, Side::Player, false);
        }
    }
    // tracks that have faded go

}

/// Draw the slugs, their glowing tracks and the arcs on the rails; and
/// the crosshair.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn show(
    time: Res<Time>,
    ship: Res<Ship>,
    rail: Res<Rail>,
    map: Res<crate::map::MapState>,
    mut gizmos: Gizmos,
    mut cross: Single<(&mut Node, &mut BorderColor), With<RailCross>>,
    mut ticks: Query<&mut BackgroundColor, With<RailTick>>,
    mut cross_text: Single<(&mut Text, &mut TextColor), With<RailCrossText>>,
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut fxs: Query<(Entity, &MuzzleFx, &mut Transform), Without<SlugFx>>,
    mut slugs_fx: Query<(Entity, &SlugFx, &mut Transform), Without<MuzzleFx>>,
    clock: Res<SimClock>,
    view: Res<crate::camera::View>,
) {
    // (from the cockpit the muzzle is a few metres off: its flash and
    // rings smaller, so as not to fill the view)
    let near = if view.external { 1.0 } else { 0.3 };
    let now = time.elapsed_secs();
    let rel = |p: DVec3| (p - ship.pos).as_vec3();
    // the slugs: a white-hot round with a tracer tail behind it (no
    // longer than it has flown from the muzzle), and, so that one shows
    // far off too, a fine streak of light along it
    for (e, f, mut tr) in slugs_fx.iter_mut() {
        let Some(s) = rail.slugs.iter().find(|s| s.id == f.id) else {
            commands.entity(e).despawn();
            continue;
        };
        let dir = (s.vel - ship.vel).normalize_or(DVec3::NEG_Z).as_vec3();
        let flown = ((clock.t - s.t0) * SLUG_SPEED) as f32;
        let at = rel(s.pos);
        if f.tail {
            let len = flown.min(TAIL_LEN);
            if len < 0.5 {
                tr.scale = Vec3::ZERO;
                continue;
            }
            // (the cone's point, at its +Y, trails back)
            tr.translation = at - dir * (len * 0.5);
            tr.rotation = Quat::from_rotation_arc(Vec3::Y, -dir);
            tr.scale = Vec3::new(0.35, len, 0.35);
        } else {
            let len = flown.clamp(0.4, CORE_LEN);
            tr.translation = at - dir * (len * 0.5);
            tr.rotation = Quat::from_rotation_arc(Vec3::Y, dir);
            // (the capsule is 4 long, 2 across)
            tr.scale = Vec3::new(0.09, len / 4.0, 0.09);
        }
    }
    for s in &rail.slugs {
        let dir = (s.vel - ship.vel).normalize_or(DVec3::NEG_Z);
        let flown = (clock.t - s.t0) * SLUG_SPEED;
        let back = flown.min(TAIL_LEN as f64 * 0.5);
        gizmos.line(rel(s.pos - dir * back), rel(s.pos), Color::linear_rgb(5.0, 2.4, 0.7));
        gizmos.line(rel(s.pos - dir * back.min(CORE_LEN as f64)), rel(s.pos), Color::linear_rgb(16.0, 13.0, 9.0));
    }
    let guns = ship.fit.mk(crate::modules::Kind::Railgun) as usize;
    let tips: Vec<Vec3> = (0..guns).map(|i| ship.rot.as_quat() * muzzle(&ship, i)).collect();
    // the blast, on the muzzle
    let q = ship.rot.as_quat();
    for (e, f, mut tr) in fxs.iter_mut() {
        let u = (now - f.t0) / f.secs;
        if u >= 1.0 {
            commands.entity(e).despawn();
            continue;
        }
        let dir = q * f.along;
        let grow = 0.4 + 0.6 * u.powf(0.4);
        let tip = tips.get(f.gun).copied().unwrap_or(Vec3::ZERO);
        tr.translation = tip + dir * f.ahead * near * (0.6 + 0.4 * grow);
        tr.rotation = Quat::from_rotation_arc(Vec3::Y, dir);
        let w = near * f.size * grow;
        tr.scale = Vec3::new(w, w * f.stretch, w);
        if let Some(mut m) = materials.get_mut(&f.material) {
            let k = (1.0 - u).powi(2);
            m.base_color = Color::linear_rgb(f.colour[0] * k, f.colour[1] * k, f.colour[2] * k);
        }
    }
    // the crosshair: shown with the gun on, red while it charges, green
    // when it is ready; bright cyan with the nose on the lead (a slug
    // would hit)
    let shown = rail.any_on(guns) && !ship.docked && !map.open;
    let c = rail.best(guns) as f32;
    let colour = if rail.aligned {
        ON_TARGET
    } else if c >= 1.0 {
        Color::srgb(0.3, 1.0, 0.4)
    } else {
        Color::srgb(1.0 - 0.5 * c, 0.15 + 0.5 * c, 0.12)
    };
    let (ref mut node, ref mut border) = *cross;
    let want = if shown { Display::Flex } else { Display::None };
    if node.display != want {
        node.display = want;
    }
    **border = BorderColor::all(colour);
    for mut bg in ticks.iter_mut() {
        bg.0 = colour;
    }
    let (ref mut text, ref mut tc) = *cross_text;
    let s = match (rail.aligned, c >= 1.0) {
        (true, true) => "ON TARGET: FIRE".to_string(),
        (true, false) => format!("ON TARGET {:.0}%", c * 100.0),
        (false, true) => "RAIL READY".to_string(),
        (false, false) => format!("RAIL {:.0}%", c * 100.0),
    };
    if text.0 != s {
        text.0 = s;
    }
    tc.0 = colour;
}

/// The Weapon control window's railguns: shown with one; each gun's
/// picture by its mark, its charge rising behind it (red to green), dim
/// while off.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn status(
    ship: Res<Ship>,
    rail: Res<Rail>,
    time: Res<Time>,
    mut card: Single<(&mut Node, &mut BorderColor), (With<RailRow>, Without<RailPicture>, Without<RailGun>, Without<RailFill>)>,
    mut title: Single<&mut Text, (With<RailText>, Without<RailPct>)>,
    mut guns: Query<(&RailGun, &mut Node), (Without<RailRow>, Without<RailFill>)>,
    mut fills: Query<(&RailFill, &mut Node, &mut BackgroundColor), (Without<RailRow>, Without<RailGun>)>,
    mut pictures: Query<(&RailPicture, &mut BorderColor), Without<RailRow>>,
    mut images: Query<(&RailImage, &mut ImageNode)>,
    mut pcts: Query<(&RailPct, &mut Text, &mut TextColor), (Without<RailText>, Without<RailAimText>)>,
    icons: Res<crate::weapons::MissileIcons>,
    mut parts: Query<(&mut Node, Option<&RailDetail>, Option<&RailBarBox>, Option<&RailBar>), (Without<RailRow>, Without<RailGun>, Without<RailFill>, Or<(With<RailDetail>, With<RailBarBox>, With<RailBar>)>)>,
    mut bars: Query<(&RailBar, &mut BackgroundColor), Without<RailFill>>,
    mut aim: Single<(&mut Text, &mut TextColor), (With<RailAimText>, Without<RailText>, Without<RailPct>)>,
    mut tiles: Query<(&RailGun, &mut BorderColor), (Without<RailRow>, Without<RailPicture>)>,
) {
    let marks = ship.fit.marks(crate::modules::Kind::Railgun);
    let n = marks.len().min(GUNS);
    let (ref mut cnode, ref mut cborder) = *card;
    let want = if n > 0 { Display::Flex } else { Display::None };
    if cnode.display != want {
        cnode.display = want;
    }
    if n == 0 {
        return;
    }
    let on = rail.any_on(n);
    let s = format!("RAILGUNS x{n}   {}", if !on { "OFF" } else if rail.best(n) >= 1.0 { "READY" } else { "CHARGING" });
    if title.0 != s {
        title.0 = s;
    }
    **cborder = BorderColor::all(if on { Color::srgba(0.3, 1.0, 0.4, 0.6) } else { Color::srgba(0.55, 1.0, 0.65, 0.3) });
    // a few guns: wide tiles, the figures beside the picture; many:
    // compact, the picture over them
    let wide = n <= WIDE_GUNS;
    for (g, mut node) in guns.iter_mut() {
        let want = if g.0 < n { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
        let dir = if wide { FlexDirection::Row } else { FlexDirection::Column };
        if node.flex_direction != dir {
            node.flex_direction = dir;
        }
        // (wide: the figures and the bar down at the picture's foot)
        let align = if wide { AlignItems::FlexEnd } else { AlignItems::Center };
        if node.align_items != align {
            node.align_items = align;
        }
    }
    for (mut node, detail, bar_box, bar) in parts.iter_mut() {
        if detail.is_some() {
            let a = if wide { AlignItems::Stretch } else { AlignItems::Center };
            if node.align_items != a {
                node.align_items = a;
            }
        } else if bar_box.is_some() {
            let want = if wide { Display::Flex } else { Display::None };
            if node.display != want {
                node.display = want;
            }
        } else if let Some(b) = bar {
            let w = Val::Percent(rail.charge[b.0.min(GUNS - 1)] as f32 * 100.0);
            if node.width != w {
                node.width = w;
            }
        }
    }
    for (b, mut bg) in bars.iter_mut() {
        let c = rail.charge[b.0.min(GUNS - 1)] as f32;
        let a = if rail.on[b.0.min(GUNS - 1)] { 1.0 } else { 0.4 };
        bg.0 = if c >= 1.0 { Color::srgba(0.3, 1.0, 0.4, a) } else { Color::srgba(1.0, 0.8, 0.3, a) };
    }
    for (g, mut b) in tiles.iter_mut() {
        let c = if g.0 < n && rail.on[g.0] { Color::srgba(0.55, 1.0, 0.65, 0.45) } else { Color::srgba(0.55, 1.0, 0.65, 0.15) };
        if b.top != c {
            *b = BorderColor::all(c);
        }
    }
    // the shot at the target
    let (ref mut at, ref mut ac) = *aim;
    let (s, c) = match rail.aim {
        Some((d, tof, _, true)) => (format!("ON THE LEAD   target {}, slug {tof:.1} s", crate::hud::fmt_dist(d)), Color::srgb(0.35, 0.95, 1.0)),
        Some((d, tof, off, false)) => (format!("target {}, slug {tof:.1} s, {off:.1}\u{b0} off the lead", crate::hud::fmt_dist(d)), Color::srgb(1.0, 0.8, 0.3)),
        None if !on => ("guns off: click one, or All on".to_string(), Color::srgb(0.5, 0.65, 0.58)),
        None => ("no target in the slugs' reach".to_string(), Color::srgb(0.5, 0.65, 0.58)),
    };
    if at.0 != s {
        at.0 = s;
    }
    ac.0 = c;
    // each one's colour: off dim; charging amber; ready green, the one up
    // next pulsing
    let up_next = (0..n).map(|k| (rail.next % n + k) % n).find(|&i| rail.on[i] && rail.charge[i] >= 1.0);
    let colour = |i: usize| {
        let c = rail.charge[i] as f32;
        if !rail.on[i] {
            Color::srgba(0.55, 1.0, 0.65, 0.3)
        } else if c >= 1.0 && up_next == Some(i) {
            Color::srgb(0.3, 1.0, 0.4).with_alpha(0.75 + 0.25 * (time.elapsed_secs() * 4.0).sin())
        } else if c >= 1.0 {
            Color::srgba(0.3, 1.0, 0.4, 0.55)
        } else {
            Color::srgb(1.0, 0.8, 0.3)
        }
    };
    for (p, mut b) in pictures.iter_mut() {
        if p.0 < n {
            *b = BorderColor::all(colour(p.0));
        }
    }
    for (f, mut node, mut bg) in fills.iter_mut() {
        if f.0 >= n {
            continue;
        }
        let c = rail.charge[f.0] as f32;
        let h = Val::Percent(c * 100.0);
        if node.height != h {
            node.height = h;
        }
        let a = if rail.on[f.0] { 1.0 } else { 0.4 };
        bg.0 = if c >= 1.0 { Color::srgba(0.3, 1.0, 0.4, 0.3 * a) } else { Color::srgba(1.0 - 0.5 * c, 0.15 + 0.5 * c, 0.12, 0.4 * a) };
    }
    for (im, mut img) in images.iter_mut() {
        let Some(&mk) = marks.get(im.0) else { continue };
        let pic = &icons.rails[(mk.clamp(1, 4) - 1) as usize];
        if img.image != *pic {
            img.image = pic.clone();
        }
        let tint = if rail.on[im.0] { Color::WHITE } else { Color::srgba(1.0, 1.0, 1.0, 0.45) };
        if img.color != tint {
            img.color = tint;
        }
    }
    for (p, mut t, mut tc) in pcts.iter_mut() {
        let Some(&mk) = marks.get(p.0) else { continue };
        let c = rail.charge[p.0];
        let label = crate::modules::mark_label(crate::modules::Kind::Railgun, mk);
        let s = if wide {
            // its model and punch, its state, its health
            let state = if !rail.on[p.0] {
                "off".to_string()
            } else if c >= 1.0 {
                "READY".to_string()
            } else {
                format!("ready in {:.1} s", (1.0 - c) * recycle(mk))
            };
            let health = ship.health.of(crate::modules::Kind::Railgun, p.0);
            format!("{label}, {:.0} pts\n{state}\nhealth {:.0}%", slug_points(mk), health * 100.0)
        } else {
            format!("{label}\n{:>3.0}%", c * 100.0)
        };
        if t.0 != s {
            t.0 = s;
        }
        tc.0 = if !rail.on[p.0] { Color::srgb(0.5, 0.65, 0.58) } else if c >= 1.0 { Color::srgb(0.3, 1.0, 0.4) } else { Color::srgb(1.0, 0.8, 0.3) };
    }
}

/// The railgun's lead marker: where to point the nose for a slug fired
/// now to meet the target (a diamond), and its words under it.
#[derive(Component)]
pub struct RailLead;
#[derive(Component)]
pub struct RailLeadText;

/// the lead marker's size, px
const LEAD_PX: f32 = 20.0;
/// the crosshair's and the lead's colour with the nose on the lead
const ON_TARGET: Color = Color::srgb(0.35, 0.95, 1.0);

pub fn spawn_lead(commands: &mut Commands) {
    commands
        .spawn((
            Node { position_type: PositionType::Absolute, width: Val::Px(LEAD_PX), height: Val::Px(LEAD_PX), border: UiRect::all(Val::Px(2.0)), display: Display::None, ..default() },
            UiTransform::from_rotation(Rot2::degrees(45.0)),
            BorderColor::all(Color::srgb(1.0, 0.8, 0.3)),
            bevy::picking::Pickable::IGNORE,
            RailLead,
        ))
        .with_children(|d| {
            // a dot in its middle
            d.spawn((
                Node { position_type: PositionType::Absolute, left: Val::Px(LEAD_PX * 0.5 - 3.0), top: Val::Px(LEAD_PX * 0.5 - 3.0), width: Val::Px(2.0), height: Val::Px(2.0), ..default() },
                BackgroundColor(Color::srgb(1.0, 0.8, 0.3)),
                bevy::picking::Pickable::IGNORE,
            ));
        });
    commands.spawn((
        Text::new(""),
        TextFont::from_font_size(11.0),
        TextColor(Color::srgb(1.0, 0.8, 0.3)),
        Node { position_type: PositionType::Absolute, display: Display::None, ..default() },
        bevy::picking::Pickable::IGNORE,
        RailLeadText,
    ));
}

/// When a slug fired now from `muzzle` (relative to the target `r`, the
/// target moving at `v` against the ship) at `speed` meets it: the
/// first time, s, if it can.
pub fn intercept(r: DVec3, v: DVec3, speed: f64) -> Option<f64> {
    // |r + v t| = speed t
    let a = v.length_squared() - speed * speed;
    let b = 2.0 * r.dot(v);
    let c = r.length_squared();
    if a.abs() < 1e-9 {
        let t = -c / b;
        return (t > 0.0).then_some(t);
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let s = disc.sqrt();
    let (t1, t2) = ((-b - s) / (2.0 * a), (-b + s) / (2.0 * a));
    [t1.min(t2), t1.max(t2)].into_iter().find(|t| *t > 0.0)
}

/// Targeting assistance: with the railgun on and a working targeting
/// computer, a ship targeted, a diamond where to point the nose so a slug
/// fired now meets it (the slug's speed, and how the target moves against
/// the ship, allowed for), with the slug's flight time; green when the
/// nose is on it (a slug would hit), amber otherwise.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn lead(
    model: Res<SystemModel>,
    clock: Res<SimClock>,
    ship: Res<Ship>,
    mut rail: ResMut<Rail>,
    fleet: Res<crate::npc::Fleet>,
    map: Res<crate::map::MapState>,
    camera: Single<(&Camera, &GlobalTransform), With<crate::player::ShipCamera>>,
    mut marker: Single<(&mut Node, &mut BorderColor, &Children), (With<RailLead>, Without<RailLeadText>)>,
    mut dots: Query<&mut BackgroundColor>,
    mut label: Single<(&mut Node, &mut Text, &mut TextColor), (With<RailLeadText>, Without<RailLead>)>,
) {
    let (ref mut node, ref mut border, kids) = *marker;
    let (ref mut lnode, ref mut ltext, ref mut lcolour) = *label;
    rail.aligned = false;
    rail.aim = None;
    let hide = |node: &mut Node, lnode: &mut Node| {
        if node.display != Display::None {
            node.display = Display::None;
        }
        if lnode.display != Display::None {
            lnode.display = Display::None;
        }
    };
    use crate::modules::Kind;
    let working = ship.fit.has(Kind::Targeting) && ship.health.of(Kind::Targeting, 0) > 0.0;
    let id = ship.target_ship.filter(|&id| fleet.npc(id).is_some());
    let guns = ship.fit.mk(Kind::Railgun) as usize;
    let (Some(id), true, true, false, false) = (id, rail.any_on(guns), working, ship.docked, map.open) else {
        hide(node, lnode);
        return;
    };
    let Some((tp, tv)) = crate::player::target_state(&model, &fleet, &ship, clock.t) else {
        hide(node, lnode);
        return;
    };
    let (cam, cam_gt) = *camera;
    // (from the first gun on)
    let first = (0..guns).find(|&i| rail.on[i]).unwrap_or(0);
    let muzzle = ship.rot * muzzle(&ship, first).as_dvec3();
    let r = tp - (ship.pos + muzzle);
    let v = tv - ship.vel;
    let Some(t) = intercept(r, v, SLUG_SPEED).filter(|t| *t <= SLUG_SECS) else {
        // out of the slug's reach, or running from it faster
        hide(node, lnode);
        return;
    };
    // the way to point: to where the target will be, from the muzzle
    let aim = r + v * t;
    let at = muzzle + aim;
    // (for the Weapon control window, on screen or not)
    {
        let fwd = ship.rot * DVec3::NEG_Z;
        let radius = fleet.npc(id).map_or(15.0, |n| CLASSES[n.class].length as f64 * 0.35);
        let miss = (aim - fwd * aim.dot(fwd)).length();
        let on = aim.dot(fwd) > 0.0 && miss < radius;
        rail.aligned = on;
        rail.aim = Some((r.length(), t, fwd.angle_between(aim).to_degrees(), on));
    }
    let local = cam_gt.rotation().inverse() * (at.as_vec3() - cam_gt.translation());
    let Some(p) = (local.z < 0.0).then(|| crate::camera::to_viewport(cam, cam_gt, at.as_vec3()).ok()).flatten() else {
        hide(node, lnode);
        return;
    };
    // on it: the nose within the target's size of the lead
    let fwd = ship.rot * DVec3::NEG_Z;
    let radius = fleet.npc(id).map_or(15.0, |n| CLASSES[n.class].length as f64 * 0.35);
    let miss = (aim - fwd * aim.dot(fwd)).length();
    let on = aim.dot(fwd) > 0.0 && miss < radius;
    rail.aligned = on;
    let colour = if on { ON_TARGET } else { Color::srgb(1.0, 0.8, 0.3) };
    node.display = Display::Flex;
    node.left = Val::Px(p.x - LEAD_PX * 0.5);
    node.top = Val::Px(p.y - LEAD_PX * 0.5);
    **border = BorderColor::all(colour);
    for &k in kids {
        if let Ok(mut bg) = dots.get_mut(k) {
            bg.0 = colour;
        }
    }
    lnode.display = Display::Flex;
    lnode.left = Val::Px(p.x + LEAD_PX * 0.5 + 4.0);
    lnode.top = Val::Px(p.y - 7.0);
    let s = format!("{}{:.1} s", if on { "ON  " } else { "" }, t);
    if ltext.0 != s {
        ltext.0 = s;
    }
    lcolour.0 = colour;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leads_a_crossing_target() {
        // 8 km ahead, crossing at 400 m/s: the slug meets it a little
        // over a second later, aimed ahead of it
        let r = DVec3::new(0.0, 0.0, -8_000.0);
        let v = DVec3::new(400.0, 0.0, 0.0);
        let t = intercept(r, v, SLUG_SPEED).unwrap();
        assert!((t - 1.0).abs() < 0.01, "{t}");
        let aim = r + v * t;
        assert!((aim.length() - SLUG_SPEED * t).abs() < 1.0);
        // running away faster than a slug: no shot
        assert!(intercept(r, DVec3::new(0.0, 0.0, -9_000.0), SLUG_SPEED).is_none());
    }
}
