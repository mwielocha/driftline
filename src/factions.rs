//! The factions that run the galaxy: six corporations, two each mining,
//! trading and policing it, and a pirate syndicate preying on them all.
//! Every station and every ship of the traffic belongs to one, or to none
//! (unaffiliated); each has a logo. The player stands with each from
//! -100 (hated) to 100 (trusted): selling at a faction's station raises
//! it, destroying one of its ships drops it hard; a faction that
//! dislikes you is quick to attack, and its stations shut their ports to
//! you. The Factions screen (U) lists them, with the player's standing.

use bevy::prelude::*;

/// what a faction does
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Mining,
    Trading,
    Police,
    Pirate,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Mining => "mining",
            Kind::Trading => "trading",
            Kind::Police => "policing",
            Kind::Pirate => "piracy",
        }
    }
}

pub struct Faction {
    pub name: &'static str,
    /// a short tag, for the Target window
    pub tag: &'static str,
    pub kind: Kind,
    pub colour: [f32; 3],
    pub about: &'static str,
    /// where the player stands with it at the start of a run
    pub start: f32,
}

pub const N_FACTIONS: usize = 7;
pub const PIRATES: u8 = 6;

pub const FACTIONS: [Faction; N_FACTIONS] = [
    Faction {
        name: "Deepcore Extraction",
        tag: "DCX",
        kind: Kind::Mining,
        colour: [1.0, 0.55, 0.15],
        about: "The biggest of the asteroid miners: rigs and ore haulers in every belt worth working, and a grudge against anyone who poaches its rocks.",
        start: 0.0,
    },
    Faction {
        name: "Halvorsen Minerals",
        tag: "HMC",
        kind: Kind::Mining,
        colour: [0.95, 0.85, 0.3],
        about: "An old family firm of ice and metal miners, small stations on far moons, slow to trust and slow to forget.",
        start: 0.0,
    },
    Faction {
        name: "Meridian Trade Combine",
        tag: "MTC",
        kind: Kind::Trading,
        colour: [0.35, 0.6, 1.0],
        about: "The great merchant house: it owns most of the orbital cities and the freighters between them, and likes a trader who keeps its markets moving.",
        start: 10.0,
    },
    Faction {
        name: "Lantern Freight Lines",
        tag: "LFL",
        kind: Kind::Trading,
        colour: [0.3, 0.9, 0.85],
        about: "Haulers of everything to everywhere, fast couriers and long-haul barges; its captains talk to each other.",
        start: 0.0,
    },
    Faction {
        name: "Aegis Security Directorate",
        tag: "ASD",
        kind: Kind::Police,
        colour: [0.85, 0.88, 0.95],
        about: "The corporations' police: patrols that keep the lanes open and the pirates down, and take a dim view of anyone who shoots first.",
        start: 10.0,
    },
    Faction {
        name: "Vanguard Compact",
        tag: "VGC",
        kind: Kind::Police,
        colour: [0.9, 0.2, 0.2],
        about: "A navy for hire, guarding the systems that pay it; hard men in heavy ships, quicker on the trigger than Aegis.",
        start: 0.0,
    },
    Faction {
        name: "Black Comet Syndicate",
        tag: "BCS",
        kind: Kind::Pirate,
        colour: [0.7, 0.3, 0.95],
        about: "Pirates: raiders who take what they want from freighters and miners alike, and see a lone ship as cargo with a crew.",
        start: -60.0,
    },
];

/// A faction's name, or "unaffiliated".
pub fn name(f: Option<u8>) -> &'static str {
    f.map_or("unaffiliated", |f| FACTIONS[f as usize].name)
}

/// A hash of `seed`, 0..1.
fn hash(seed: u64, salt: u64) -> f64 {
    ((seed ^ salt).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as f64 / (1u64 << 24) as f64
}

/// Who owns a station (from its seed, and what it is): a mining station a
/// mining corporation's (or nobody's); a world's station mostly a
/// trading house's, sometimes a navy's, now and then nobody's.
pub fn station_owner(st: &crate::galaxy::StationInfo) -> Option<u8> {
    let u = hash(st.seed, 0xFAC7_10);
    if st.produce.is_some() {
        if u < 0.45 {
            Some(0)
        } else if u < 0.85 {
            Some(1)
        } else {
            None
        }
    } else if u < 0.35 {
        Some(2)
    } else if u < 0.6 {
        Some(3)
    } else if u < 0.75 {
        Some(4)
    } else if u < 0.88 {
        Some(5)
    } else {
        None
    }
}

/// Who a ship of the traffic flies for, from a roll 0..1: a warship a
/// navy's, or the pirates', or its own; a freighter a trading house's
/// mostly; a miner a mining corporation's.
pub fn ship_owner(warship: bool, miner: bool, u: f64) -> Option<u8> {
    if miner {
        if u < 0.5 {
            Some(0)
        } else if u < 0.9 {
            Some(1)
        } else {
            None
        }
    } else if warship {
        if u < 0.38 {
            Some(4)
        } else if u < 0.66 {
            Some(5)
        } else if u < 0.92 {
            Some(PIRATES)
        } else {
            None
        }
    } else if u < 0.38 {
        Some(2)
    } else if u < 0.72 {
        Some(3)
    } else {
        None
    }
}

/// at or below this standing a faction's stations turn you away
pub const REFUSE: f32 = -40.0;

/// Does station `st` refuse the player docking: what it says if so.
pub fn refuses(ship: &crate::player::Ship, model: &crate::world::SystemModel, st: usize) -> Option<String> {
    let f = station_owner(model.station_info(st))?;
    let s = ship.standing[f as usize];
    (s <= REFUSE).then(|| format!("{} ({}) refuses you docking: your standing with it is {s:+.0}.", model.bodies[st].name, FACTIONS[f as usize].name))
}

/// Selling `value` cr of goods at a station of faction `f`: in its favour
/// a little (a point for every 2,000 cr).
pub fn on_sale(standing: &mut [f32; N_FACTIONS], f: Option<u8>, value: i64) {
    if let Some(f) = f {
        let s = &mut standing[f as usize];
        *s = (*s + value as f32 / 2000.0).min(100.0);
    }
}

/// The player has fired on a ship of faction `f` (it fights back now).
pub fn on_attack(standing: &mut [f32; N_FACTIONS], f: Option<u8>) {
    if let Some(f) = f {
        bump(standing, f, -5.0);
    }
}

/// The player has destroyed a ship of faction `f`: its own hate it for
/// it, and the police frown on it (but thank you for a pirate).
pub fn on_kill(standing: &mut [f32; N_FACTIONS], f: Option<u8>) {
    match f {
        Some(PIRATES) => {
            bump(standing, PIRATES, -15.0);
            bump(standing, 4, 6.0);
            bump(standing, 5, 6.0);
        }
        Some(f) => {
            bump(standing, f, -25.0);
            for p in [4u8, 5] {
                if p != f {
                    bump(standing, p, -10.0);
                }
            }
        }
        None => {
            bump(standing, 4, -5.0);
            bump(standing, 5, -5.0);
        }
    }
}

fn bump(standing: &mut [f32; N_FACTIONS], f: u8, by: f32) {
    let s = &mut standing[f as usize];
    *s = (*s + by).clamp(-100.0, 100.0);
}

/// how near an armed ship must be to take against the player, m, and how
/// often each one may (game s)
const GRUDGE_RANGE: f64 = 40_000.0;
const GRUDGE_EVERY: f64 = 30.0;

/// The traffic's armed ships near the player take against it now and
/// then, the likelier the lower its standing with their faction: a
/// warship below -20 (more and more so down to -100), a freighter only
/// when hated (below -60). One that does comes for the player as if
/// fired on.
pub fn grudges(clock: Res<crate::player::SimClock>, ship: Res<crate::player::Ship>, mut fleet: ResMut<crate::npc::Fleet>, mut msg: ResMut<crate::player::Message>, mut next: Local<f64>) {
    let t = clock.t;
    if t < *next || ship.docked || ship.wrecked.is_some() {
        return;
    }
    *next = t + GRUDGE_EVERY;
    let near: Vec<u32> = fleet.live_states().filter(|(_, p, _, _, docked)| !docked && (*p - ship.pos).length() < GRUDGE_RANGE).map(|s| s.0).collect();
    for id in near {
        let Some(n) = fleet.npc(id) else { continue };
        let Some(f) = n.faction else { continue };
        if n.alert_until > t || !(n.arms.railgun > 0 || !n.arms.missiles.is_empty() || !n.arms.turrets.is_empty()) {
            continue;
        }
        let s = ship.standing[f as usize];
        let p = if n.is_warship() { ((-s - 20.0) / 80.0).clamp(0.0, 1.0) } else { ((-s - 60.0) / 40.0).clamp(0.0, 1.0) * 0.5 };
        if p <= 0.0 || crate::systems::roll() >= p as f64 {
            continue;
        }
        let name = n.name.clone();
        crate::weapons::alert(&mut fleet, id, t);
        msg.show(format!("{name} ({}) is coming for you!", FACTIONS[f as usize].name));
    }
}

/// The player's standing with each faction, -100 to 100.
pub fn start_standing() -> [f32; N_FACTIONS] {
    std::array::from_fn(|k| FACTIONS[k].start)
}

/// A word for a standing.
pub fn word(s: f32) -> &'static str {
    match s {
        s if s <= -60.0 => "hated",
        s if s <= -25.0 => "hostile",
        s if s < 10.0 => "neutral",
        s if s < 50.0 => "friendly",
        _ => "trusted",
    }
}

/// red (hated) through grey to green (trusted)
pub fn colour(s: f32) -> Color {
    let k = (s / 100.0).clamp(-1.0, 1.0);
    if k < 0.0 {
        Color::srgb(0.6 - 0.4 * k, 0.6 + 0.3 * k, 0.6 + 0.35 * k)
    } else {
        Color::srgb(0.6 - 0.05 * k, 0.6 + 0.4 * k, 0.6 + 0.05 * k)
    }
}

/// A faction's logo, white on clear (tinted with its colour where it is
/// shown), `LOGO` px square.
pub const LOGO: u32 = 48;

pub fn logo(f: usize) -> Image {
    let mut c = crate::wire::Canvas::new(LOGO, LOGO);
    let w = c.w as f32;
    let m = w * 0.5;
    let white = [255, 255, 255, 255];
    let soft = [255, 255, 255, 150];
    let r = w * 0.42;
    // (a ring round each, but the pirates')
    if f != PIRATES as usize {
        c.arc((m, m), r, 0.0, std::f32::consts::TAU, white);
        c.arc((m, m), r - 2.0, 0.0, std::f32::consts::TAU, soft);
    }
    let pt = |a: f32, rr: f32| (m + rr * a.cos(), m + rr * a.sin());
    match f {
        // Deepcore: a pick over a cut gem
        0 => {
            for (a, b) in [((0.3, 0.45), (0.5, 0.25)), ((0.5, 0.25), (0.7, 0.45)), ((0.3, 0.45), (0.5, 0.75)), ((0.7, 0.45), (0.5, 0.75)), ((0.3, 0.45), (0.7, 0.45))] {
                c.line((w * a.0, w * a.1), (w * b.0, w * b.1), white);
            }
            c.line((w * 0.25, w * 0.75), (w * 0.62, w * 0.38), white);
            c.arc((w * 0.62, w * 0.38), w * 0.12, -2.3, 0.6, white);
        }
        // Halvorsen: twin peaks with a snow line
        1 => {
            for (a, b) in [((0.2, 0.72), (0.42, 0.3)), ((0.42, 0.3), (0.56, 0.55)), ((0.48, 0.42), (0.62, 0.38)), ((0.62, 0.38), (0.8, 0.72)), ((0.2, 0.72), (0.8, 0.72))] {
                c.line((w * a.0, w * a.1), (w * b.0, w * b.1), white);
            }
            c.line((w * 0.34, w * 0.45), (w * 0.5, w * 0.45), soft);
        }
        // Meridian: a globe, its meridian and equator, an orbit
        2 => {
            c.arc((m, m), w * 0.24, 0.0, std::f32::consts::TAU, white);
            c.line((m, m - w * 0.24), (m, m + w * 0.24), white);
            c.line((m - w * 0.24, m), (m + w * 0.24, m), white);
            for k in 0..24 {
                let a0 = k as f32 / 24.0 * std::f32::consts::TAU;
                let a1 = (k + 1) as f32 / 24.0 * std::f32::consts::TAU;
                let p = |a: f32| (m + w * 0.34 * a.cos(), m + w * 0.12 * a.sin() - w * 0.02);
                c.line(p(a0), p(a1), soft);
            }
        }
        // Lantern: three chevrons, onward
        3 => {
            for k in 0..3 {
                let x = w * (0.3 + 0.15 * k as f32);
                c.line((x, w * 0.3), (x + w * 0.14, m), white);
                c.line((x + w * 0.14, m), (x, w * 0.7), white);
            }
        }
        // Aegis: a shield with a bar
        4 => {
            let s = [(0.3, 0.28), (0.7, 0.28), (0.7, 0.5), (0.5, 0.76), (0.3, 0.5), (0.3, 0.28)];
            for k in 0..s.len() - 1 {
                c.line((w * s[k].0, w * s[k].1), (w * s[k + 1].0, w * s[k + 1].1), white);
            }
            c.line((m, w * 0.32), (m, w * 0.68), white);
            c.line((w * 0.36, w * 0.45), (w * 0.64, w * 0.45), white);
        }
        // Vanguard: a five-pointed star
        5 => {
            let pts: Vec<(f32, f32)> = (0..5).map(|k| pt(-std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::TAU / 5.0, r * 0.72)).collect();
            for k in 0..5 {
                c.line(pts[k], pts[(k + 2) % 5], white);
            }
        }
        // the Black Comet: a comet, its head and tails, slashed across
        _ => {
            c.arc((w * 0.66, w * 0.34), w * 0.11, 0.0, std::f32::consts::TAU, white);
            for (d, col) in [(0.0f32, white), (0.08, soft), (-0.08, soft)] {
                c.line((w * 0.58, w * 0.42 + w * d * 0.5), (w * 0.18, w * 0.82 + w * d), col);
            }
            c.line((w * 0.2, w * 0.2), (w * 0.8, w * 0.8), white);
        }
    }
    c.image()
}

/// The factions' logos, made once.
#[derive(Resource)]
pub struct Logos(pub Vec<Handle<Image>>);

pub fn make_logos(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(Logos((0..N_FACTIONS).map(|f| images.add(logo(f))).collect()));
}

/// The Factions screen (U): open or not.
#[derive(Resource, Default)]
pub struct FactionScreen {
    pub open: bool,
}

#[derive(Component)]
pub struct FactionRoot;
/// a faction's standing on the screen: its bar, its figure
#[derive(Component)]
pub struct StandingFill(usize);
#[derive(Component)]
pub struct StandingText(usize);

const GREEN: Color = Color::srgb(0.55, 1.0, 0.65);
const DIM: Color = Color::srgb(0.5, 0.65, 0.58);

/// The screen (hidden): a card for each faction, its logo, name, what it
/// does, a line about it, and where the player stands with it.
pub fn spawn_screen(mut commands: Commands, logos: Res<Logos>) {
    commands.insert_resource(FactionScreen::default());
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(18.0)),
                row_gap: Val::Px(8.0),
                display: Display::None,
                ..default()
            },
            BackgroundColor(Color::srgb(0.0, 0.02, 0.03)),
            GlobalZIndex(30),
            FactionRoot,
        ))
        .with_children(|r| {
            r.spawn(Node { justify_content: JustifyContent::SpaceBetween, ..default() }).with_children(|h| {
                h.spawn((Text::new("FACTIONS"), TextFont::from_font_size(22.0), TextColor(Color::srgb(1.0, 0.8, 0.4))));
                h.spawn((Text::new("U or Esc: close"), TextFont::from_font_size(13.0), TextColor(DIM)));
            });
            r.spawn((Text::new("Six corporations run the galaxy, two each mining, trading and policing it; the pirates prey on them all. Selling at a faction's station raises your standing with it; destroying its ships drops it hard. Those who dislike you are quick to attack, and their stations turn you away."), TextFont::from_font_size(13.0), TextColor(DIM)));
            for (k, f) in FACTIONS.iter().enumerate() {
                let col = Color::srgb(f.colour[0], f.colour[1], f.colour[2]);
                r.spawn((
                    Node { column_gap: Val::Px(14.0), align_items: AlignItems::Center, padding: UiRect::all(Val::Px(8.0)), border: UiRect::all(Val::Px(1.0)), ..default() },
                    BorderColor::all(col.with_alpha(0.5)),
                    BackgroundColor(Color::srgba(0.0, 0.05, 0.03, 0.92)),
                ))
                .with_children(|c| {
                    c.spawn((ImageNode { image: logos.0[k].clone(), color: col, ..default() }, Node { width: Val::Px(LOGO as f32), height: Val::Px(LOGO as f32), flex_shrink: 0.0, ..default() }));
                    c.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }).with_children(|t| {
                        t.spawn(Node { column_gap: Val::Px(10.0), ..default() }).with_children(|n| {
                            n.spawn((Text::new(f.name), TextFont::from_font_size(16.0), TextColor(col)));
                            n.spawn((Text::new(format!("{} - {}", f.tag, f.kind.label())), TextFont::from_font_size(13.0), TextColor(DIM)));
                        });
                        t.spawn((Text::new(f.about), TextFont::from_font_size(12.0), TextColor(Color::srgb(0.6, 0.75, 0.66))));
                    });
                    // the standing: a bar from -100 to 100, a mark at 0
                    c.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(3.0), width: Val::Px(230.0), flex_shrink: 0.0, ..default() }).with_children(|s| {
                        s.spawn((Text::new(""), TextFont::from_font_size(13.0), TextColor(GREEN), StandingText(k)));
                        s.spawn((Node { height: Val::Px(8.0), border: UiRect::all(Val::Px(1.0)), ..default() }, BorderColor::all(GREEN.with_alpha(0.35)), BackgroundColor(GREEN.with_alpha(0.08)))).with_children(|b| {
                            b.spawn((Node { position_type: PositionType::Absolute, left: Val::Percent(50.0), top: Val::Px(0.0), height: Val::Percent(100.0), width: Val::Percent(0.0), ..default() }, BackgroundColor(GREEN), StandingFill(k)));
                            b.spawn((Node { position_type: PositionType::Absolute, left: Val::Percent(50.0), top: Val::Px(-2.0), width: Val::Px(1.0), height: Val::Px(10.0), ..default() }, BackgroundColor(DIM)));
                        });
                    });
                });
            }
        });
}

/// U opens and closes the screen (Esc closes it); fill in the standings.
#[allow(clippy::type_complexity)]
pub fn update(
    keys: Res<ButtonInput<KeyCode>>,
    ship: Res<crate::player::Ship>,
    mut screen: ResMut<FactionScreen>,
    mut root: Single<&mut Node, (With<FactionRoot>, Without<StandingFill>)>,
    mut fills: Query<(&StandingFill, &mut Node, &mut BackgroundColor), Without<FactionRoot>>,
    mut texts: Query<(&StandingText, &mut Text, &mut TextColor)>,
) {
    if keys.just_pressed(KeyCode::KeyU) {
        screen.open = !screen.open;
    }
    if keys.just_pressed(KeyCode::Escape) {
        screen.open = false;
    }
    let want = if screen.open { Display::Flex } else { Display::None };
    if root.display != want {
        root.display = want;
    }
    if !screen.open {
        return;
    }
    for (f, mut node, mut bg) in fills.iter_mut() {
        let s = ship.standing[f.0];
        let k = (s / 100.0).clamp(-1.0, 1.0);
        // (from the middle out: right for good, left for bad)
        let (left, width) = if k >= 0.0 { (50.0, k * 50.0) } else { (50.0 + k * 50.0, -k * 50.0) };
        node.left = Val::Percent(left);
        node.width = Val::Percent(width);
        bg.0 = colour(s);
    }
    for (f, mut t, mut c) in texts.iter_mut() {
        let s = ship.standing[f.0];
        let line = format!("{:+.0}  {}", s, word(s));
        if t.0 != line {
            t.0 = line;
        }
        c.0 = colour(s);
    }
}
