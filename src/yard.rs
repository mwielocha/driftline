//! The shipyard's tabs after its ships:
//!
//! - **Systems**: the modules inside (engines, thrusters, the targeting
//!   computer, the autopilot, the jump drive): a list, the one picked in
//!   3D, and its details.
//! - **Weapons & modules**: what sits in the external slots, slot by slot.
//!   The ship in 3D with its slots marked (a click picks one; the slot
//!   picked has a yellow square round it), the slots listed beside it,
//!   what is for sale under it, and the item picked in 3D: fitting or
//!   removing works on the slot picked only.
//! - **Ordnance**: the missile racks, rack by rack, as the slots are: one
//!   picked, missiles bought into it one by one, or the rack filled with
//!   the type picked.

use crate::modules::{self, Kind, MODULES, Module};
use crate::player::{Message, Ship};
use crate::ships::CLASSES;
use crate::station_ui::{AMBER, DIM, GREEN, Gate, DynLabel, PANEL, Preview, PreviewCamera, SELECTED, StationScreen, VIEW_FOV, Yard, YardPage, button_sized, cell, left, panel, text};
use crate::weapons::{MAX_BAYS, MISSILES, SLOTS as TUBES};
use bevy::input::mouse::MouseScrollUnit;
use bevy::picking::Pickable;
use bevy::picking::events::{PointerClick, PointerDrag, PointerScroll};
use bevy::prelude::*;

/// the 3D views' sizes on these tabs, px
const OWN_VIEW: Vec2 = Vec2::new(440.0, 290.0);
const ITEM_VIEW: Vec2 = Vec2::new(420.0, 220.0);
const SYSTEM_VIEW: Vec2 = Vec2::new(480.0, 300.0);
/// the yellow of the slot picked
pub(crate) const PICKED: Color = Color::srgb(1.0, 0.85, 0.2);

/// a line of text on these tabs, and what it shows
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum YardText {
    /// the details panel: the name, what it is, its figures (names and
    /// values, side by side), what is fitted
    Title(Yard),
    About(Yard),
    Keys(Yard),
    Vals(Yard),
    Status(Yard),
    /// a slot's line, a rack's line, a turret's
    Slot(usize),
    Rack(usize),
    Turret(usize),
    /// an item's note in a list ("fitted", "x2")
    Note(Yard, usize),
    /// the racks' list's word when there are none
    NoRacks,
}

/// a row to pick: an item of a tab's list, a slot, a rack
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum YardRow {
    Item(Yard, usize),
    Slot(usize),
    Rack(usize),
    Turret(usize),
}

/// a slot's marker over the ship's view (on the Weapons & modules tab,
/// or the Ordnance tab: its racks')
#[derive(Component, Clone, Copy)]
pub struct SlotMarker(Yard, usize);

/// the ship's view on a tab, its markers over it
#[derive(Component)]
pub struct ShipView;

/// what the yard says of the item picked
struct Details {
    title: String,
    colour: Color,
    about: String,
    rows: Vec<(String, String)>,
    status: String,
    /// (the status a warning: red)
    warn: bool,
}

/// a slot's place on the hull, in words
pub fn slot_name(slot: usize) -> String {
    let names = if (slot / 3) % 2 == 0 { ["starboard", "port", "keel"] } else { ["starboard, high", "port, high", "dorsal"] };
    format!("{}, row {}", names[slot % 3], slot / 3 + 1)
}

/// what sits in a slot, in words
pub(crate) fn item_name(it: Option<(Kind, u8)>) -> String {
    match it {
        None => "empty".into(),
        Some((k, mk)) => modules::module(k, mk).map_or_else(|| format!("{} Mk{mk}", k.label()), |m| m.name.to_string()),
    }
}

/// the item's colour: a faction's make in its colour
fn item_colour(m: &Module) -> Color {
    m.faction.map_or(GREEN, |f| {
        let c = crate::factions::FACTIONS[f as usize].colour;
        Color::srgb(c[0], c[1], c[2])
    })
}

fn cr(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    format!("{}{out} cr", if n < 0 { "-" } else { "" })
}

/// the modules of the Systems tab (inside the ship), by index in MODULES
pub fn is_system(k: usize) -> bool {
    MODULES.get(k).is_some_and(|m| !m.kind.external())
}

/// the modules of the Weapons & modules tab (in the external slots)
pub fn is_external(k: usize) -> bool {
    MODULES.get(k).is_some_and(|m| m.kind.external())
}

// ---------------------------------------------------------------- logic

/// What fitting `m` in slot `slot` costs (its price, less what the yard
/// gives for what is there), or why it can't be.
pub fn fit_cost(ship: &Ship, slot: usize, m: &Module) -> Result<i64, String> {
    let c = &CLASSES[ship.class];
    if slot >= c.external_slots() {
        return Err(format!("The {} has {} external slots.", c.name, c.external_slots()));
    }
    if let Some(f) = m.faction.filter(|&f| ship.standing[f as usize] < modules::SPECIAL_STANDING) {
        let fac = &crate::factions::FACTIONS[f as usize];
        return Err(format!("{} sell their {} only to pilots they stand well with: {:+.0} needed, yours {:+.0}.", fac.name, m.name, modules::SPECIAL_STANDING, ship.standing[f as usize]));
    }
    let now = ship.fit.slots().0[slot];
    if now == Some((m.kind, m.mk)) {
        return Err(format!("{} sits in slot {} already.", m.name, slot + 1));
    }
    rack_empty(ship, slot)?;
    let back = now.and_then(|(k, mk)| modules::module(k, mk)).map_or(0, |o| o.resale());
    let cost = m.price - back;
    if ship.credits < cost {
        return Err(format!("Not enough credits: {} costs {}.", m.name, cr(cost)));
    }
    Ok(cost)
}

/// a rack in slot `slot` must be empty to come off
fn rack_empty(ship: &Ship, slot: usize) -> Result<(), String> {
    if let (Some((Kind::MissileBay, _)), Some(b)) = (ship.fit.slots().0[slot], ship.fit.slots().index(slot)) {
        if ship.bays[b].iter().any(|t| t.is_some()) {
            return Err(format!("The rack in slot {} still holds missiles: sell them first (Ordnance).", slot + 1));
        }
    }
    Ok(())
}

/// What the yard gives for what sits in slot `slot`, or why it can't
/// come off.
pub fn clear_refund(ship: &Ship, slot: usize) -> Result<i64, String> {
    let Some((k, mk)) = ship.fit.slots().0.get(slot).copied().flatten() else {
        return Err(format!("Slot {} is empty.", slot + 1));
    };
    rack_empty(ship, slot)?;
    Ok(modules::module(k, mk).map_or(0, |m| m.resale()))
}

/// Put `new` in slot `slot` (or empty it): the racks' missiles stay with
/// their racks, whatever moves; the kinds changed are new, whole.
fn refit(ship: &mut Ship, slot: usize, new: Option<(Kind, u8)>) {
    let old = ship.fit.slots().0[slot];
    let n = ship.fit.mk(Kind::MissileBay) as usize;
    let racks: Vec<(usize, [Option<u8>; TUBES])> = (0..n.min(MAX_BAYS)).map(|b| (ship.fit.slot_of(Kind::MissileBay, b), ship.bays[b])).collect();
    let mags: Vec<(usize, u32)> = (0..(ship.fit.mk(Kind::Pds) as usize).min(6)).map(|p| (ship.fit.slot_of(Kind::Pds, p), ship.pds_ammo[p])).collect();
    match new {
        Some((k, mk)) => {
            ship.fit.put(slot, k, mk);
        }
        None => {
            ship.fit.take(slot);
        }
    }
    let mut bays = [[None; TUBES]; MAX_BAYS];
    for (b, rack) in bays.iter_mut().enumerate().take((ship.fit.mk(Kind::MissileBay) as usize).min(MAX_BAYS)) {
        let s = ship.fit.slot_of(Kind::MissileBay, b);
        if s != slot {
            if let Some(r) = racks.iter().find(|r| r.0 == s) {
                *rack = r.1;
            }
        }
    }
    ship.bays = bays;
    // (a tank taken off: the fuel it held, past what the rest hold, gone)
    ship.fuel = ship.fuel.min(ship.fuel_cap());
    // (a turret new to its slot comes with its magazine full)
    let mut ammo = [crate::pds::MAGAZINE; 6];
    for (p, a) in ammo.iter_mut().enumerate().take((ship.fit.mk(Kind::Pds) as usize).min(6)) {
        let s = ship.fit.slot_of(Kind::Pds, p);
        if s != slot {
            if let Some(m) = mags.iter().find(|m| m.0 == s) {
                *a = m.1;
            }
        }
    }
    ship.pds_ammo = ammo;
    for k in [old.map(|o| o.0), new.map(|o| o.0)].into_iter().flatten() {
        ship.health.forget(k);
    }
}

/// Fit `m` in slot `slot`, what is there going in part exchange.
pub fn fit_slot(ship: &mut Ship, slot: usize, m: &Module, msg: &mut Message) {
    match fit_cost(ship, slot, m) {
        Err(e) => msg.show(e),
        Ok(cost) => {
            let old = ship.fit.slots().0[slot];
            ship.credits -= cost;
            refit(ship, slot, Some((m.kind, m.mk)));
            msg.show(match old {
                None => format!("{} fitted in slot {} ({}) for {}.", m.name, slot + 1, slot_name(slot), cr(cost)),
                Some(_) if cost >= 0 => format!("{} fitted in slot {} for {}, the {} in part exchange.", m.name, slot + 1, cr(cost), item_name(old)),
                Some(_) => format!("{} fitted in slot {} in place of the {}; the yard paid you {}.", m.name, slot + 1, item_name(old), cr(-cost)),
            });
        }
    }
}

/// Take what sits in slot `slot` off, and sell it back.
pub fn clear_slot(ship: &mut Ship, slot: usize, msg: &mut Message) {
    match clear_refund(ship, slot) {
        Err(e) => msg.show(e),
        Ok(back) => {
            let old = ship.fit.slots().0[slot];
            ship.credits += back;
            refit(ship, slot, None);
            msg.show(format!("The {} in slot {} sold back for {}.", item_name(old), slot + 1, cr(back)));
        }
    }
}

/// the racks fitted
fn racks(ship: &Ship) -> usize {
    crate::weapons::bays(ship)
}

/// Why missile type `k` can't go in rack `b` now, if it can't: how many
/// it would take, and what they cost.
pub fn rack_room(ship: &Ship, b: usize, k: usize) -> Result<(usize, i64), String> {
    if b >= racks(ship) {
        return Err("No missile rack fitted: fit a missile bay first (Weapons & modules).".into());
    }
    let free = ship.bays[b].iter().take(crate::weapons::tubes_of(ship, b)).filter(|t| t.is_none()).count();
    if free == 0 {
        return Err(format!("Rack {} is full.", b + 1));
    }
    let ty = &MISSILES[k];
    if ship.credits < ty.price {
        return Err(format!("Not enough credits: a {} costs {}.", ty.name, cr(ty.price)));
    }
    let afford = (ship.credits / ty.price) as usize;
    let n = free.min(afford);
    Ok((n, n as i64 * ty.price))
}

/// Load `want` missiles of type `k` into rack `b` (its empty tubes, as
/// many as the credits run to).
pub fn rack_load(ship: &mut Ship, b: usize, k: usize, want: usize, msg: &mut Message) {
    match rack_room(ship, b, k) {
        Err(e) => msg.show(e),
        Ok((n, _)) => {
            let ty = &MISSILES[k];
            let n = n.min(want);
            let mut put = 0;
            let size = crate::weapons::tubes_of(ship, b);
            for t in ship.bays[b].iter_mut().take(size) {
                if put == n {
                    break;
                }
                if t.is_none() {
                    *t = Some(k as u8);
                    put += 1;
                }
            }
            ship.credits -= put as i64 * ty.price;
            let full = ship.bays[b].iter().filter(|t| t.is_some()).count();
            msg.show(format!("{put} {} loaded in rack {} for {} ({full} / {size} loaded).", ty.name, b + 1, cr(put as i64 * ty.price)));
        }
    }
}

/// Sell one missile of type `k` back out of rack `b` (the last loaded),
/// for half.
pub fn rack_sell(ship: &mut Ship, b: usize, k: usize, msg: &mut Message) {
    let ty = &MISSILES[k];
    match (0..TUBES).rev().find(|&t| b < MAX_BAYS && ship.bays[b][t] == Some(k as u8)) {
        None => msg.show(format!("No {} in rack {}.", ty.name, b + 1)),
        Some(t) => {
            ship.bays[b][t] = None;
            ship.credits += ty.price / 2;
            msg.show(format!("{} sold back out of rack {} for {}.", ty.name, b + 1, cr(ty.price / 2)));
        }
    }
}

/// the turrets fitted
fn turrets(ship: &Ship) -> usize {
    (ship.fit.mk(Kind::Pds) as usize).min(6)
}

/// What filling turret `p`'s magazine takes: rounds (as many as the
/// credits run to), and what they cost; or why it can't.
pub fn ammo_room(ship: &Ship, p: usize) -> Result<(u32, i64), String> {
    if p >= turrets(ship) {
        return Err("No point defence turret fitted.".into());
    }
    let lack = crate::pds::MAGAZINE - ship.pds_ammo[p].min(crate::pds::MAGAZINE);
    if lack == 0 {
        return Err(format!("Turret {}'s magazine is full.", p + 1));
    }
    let afford = (ship.credits.max(0) as f64 / crate::pds::ROUND_CR) as u32;
    let n = lack.min(afford);
    if n == 0 {
        return Err("Not enough credits.".into());
    }
    Ok((n, (n as f64 * crate::pds::ROUND_CR).ceil() as i64))
}

/// Fill turret `p`'s magazine (or, `p` None, every turret's), as far as
/// the credits run to.
pub fn refill(ship: &mut Ship, p: Option<usize>, msg: &mut Message) {
    let which: Vec<usize> = p.map_or_else(|| (0..turrets(ship)).collect(), |p| vec![p]);
    let (mut rounds, mut cost) = (0u32, 0i64);
    let mut why = None;
    for p in which {
        match ammo_room(ship, p) {
            Ok((n, c)) => {
                ship.pds_ammo[p] += n;
                ship.credits -= c;
                rounds += n;
                cost += c;
            }
            Err(e) => why = Some(e),
        }
    }
    if rounds == 0 {
        msg.show(why.unwrap_or_else(|| "Nothing to refill.".into()));
    } else {
        msg.show(format!("{rounds} rounds loaded for {}.", cr(cost)));
    }
}

/// whether a button of these tabs can work now
pub fn gate(ship: &Ship, screen: &StationScreen, g: Gate) -> bool {
    let ext = MODULES.get(screen.ext);
    match g {
        Gate::SlotFit => ext.is_some_and(|m| fit_cost(ship, screen.slot, m).is_ok()),
        Gate::SlotClear => clear_refund(ship, screen.slot).is_ok(),
        Gate::RackBuy | Gate::RackFill => screen.turret.is_none() && rack_room(ship, screen.rack, screen.missile).is_ok(),
        Gate::RackSell => screen.turret.is_none() && screen.rack < MAX_BAYS && ship.bays[screen.rack].contains(&Some(screen.missile as u8)),
        Gate::AmmoFill => screen.turret.is_some_and(|p| ammo_room(ship, p).is_ok()),
        Gate::AmmoAll => (0..turrets(ship)).any(|p| ammo_room(ship, p).is_ok()),
        _ => true,
    }
}

/// a button's label on these tabs
pub fn label(ship: &Ship, screen: &StationScreen, which: DynLabel) -> String {
    let slot = screen.slot;
    match which {
        DynLabel::SlotFit => match MODULES.get(screen.ext).map(|m| (m, fit_cost(ship, slot, m))) {
            Some((_, Ok(c))) if ship.fit.slots().0[slot].is_some() => {
                if c >= 0 { format!("Change slot {}: {}", slot + 1, cr(c)) } else { format!("Change slot {}: get {}", slot + 1, cr(-c)) }
            }
            Some((_, Ok(c))) => format!("Fit in slot {}: {}", slot + 1, cr(c)),
            Some((m, Err(_))) if ship.fit.slots().0[slot] == Some((m.kind, m.mk)) => format!("Fitted in slot {}", slot + 1),
            _ => format!("Fit in slot {}", slot + 1),
        },
        DynLabel::SlotClear => match clear_refund(ship, slot) {
            Ok(b) => format!("Remove: sell for {}", cr(b)),
            Err(_) => "Remove".into(),
        },
        DynLabel::RackBuy => format!("Buy one: {}", cr(MISSILES[screen.missile].price)),
        DynLabel::RackFill => match rack_room(ship, screen.rack, screen.missile) {
            Ok((n, c)) => format!("Fill: {n} for {}", cr(c)),
            Err(_) => format!("Fill rack {}", screen.rack + 1),
        },
        DynLabel::RackSell => format!("Sell one: {}", cr(MISSILES[screen.missile].price / 2)),
        DynLabel::AmmoFill => match screen.turret.map(|p| (p, ammo_room(ship, p))) {
            Some((p, Ok((_, c)))) => format!("Refill turret {}: {}", p + 1, cr(c)),
            Some((p, Err(_))) => format!("Refill turret {}", p + 1),
            None => "Refill turret".into(),
        },
        DynLabel::AmmoAll => {
            let c: i64 = (0..turrets(ship)).filter_map(|p| ammo_room(ship, p).ok()).map(|r| r.1).sum();
            if c > 0 { format!("Refill all turrets: {}", cr(c)) } else { "Refill all turrets".into() }
        }
        _ => String::new(),
    }
}

// --------------------------------------------------------------- details

/// a module's figures, as rows
fn figures(m: &Module) -> Vec<(String, String)> {
    let r = |a: &str, b: String| (a.to_string(), b);
    match m.kind {
        Kind::Engines => vec![r("thrust", format!("x{:.2}", modules::engine_k(m.mk))), r("fuel burn", format!("x{:.2}", modules::engine_fuel_k(m.mk)))],
        Kind::Thrusters => {
            let (t, p) = modules::thruster_k(m.mk);
            vec![r("turning", format!("x{t:.1}")), r("side push", format!("x{p:.1}"))]
        }
        Kind::JumpDrive => vec![r("jump range", format!("{:.0} ly", crate::galaxy::drive_range(m.mk))), r("warm-up", format!("{} s", modules::drive_warmup(m.mk)))],
        Kind::Drone => vec![r("fetches containers within", crate::hud::fmt_dist(crate::drone::drone_range(m.mk))), r("mines a load in", format!("{:.0} s", crate::drone::drone_mine_secs(m.mk)))],
        Kind::Pds => {
            let g = crate::pds::spec(m.mk);
            vec![r("rate of fire", format!("{:.0} rounds/s", g.rate)), r("a round", format!("{:.2} warhead points", g.points)), r("downs a missile", format!("{:.0}% of close rounds", crate::pds::kill_chance(g.tracking) * 100.0))]
        }
        Kind::MissileBay => vec![r("tubes", format!("{}", crate::modules::bay_tubes(m.mk))), r("releases in", format!("{:.2} s", crate::weapons::bay_delay(m.mk))), r("warheads", format!("x{:.2}", crate::weapons::bay_punch(m.mk)))],
        Kind::FuelPump => vec![r("pumps", "fuel from the hold into the tank".into())],
        Kind::Scanner => vec![r("reaches", crate::hud::fmt_dist(modules::scan_range(m.mk))), r("scans a ship in", format!("{:.0} s", modules::scan_secs(m.mk)))],
        Kind::Jammer => vec![r("a scan fails", format!("{:.0}% of the time", modules::jam_chance(m.mk) * 100.0))],
        Kind::FuelTank => vec![r("holds", format!("{:.0} t of fuel", modules::tank_t(m.mk)))],
        Kind::Railgun => vec![r("a hit", format!("{:.0} warhead points", crate::railgun::slug_points(m.mk))), r("charges in", format!("{:.0} s", crate::railgun::recycle(m.mk)))],
        _ => vec![],
    }
}

/// a faction's own make: its line, and whether the standing is short
fn faction_line(ship: &Ship, m: &Module) -> Option<(String, bool)> {
    let f = m.faction?;
    let fac = &crate::factions::FACTIONS[f as usize];
    let s = ship.standing[f as usize];
    Some((format!("{}'s own make: for pilots at {:+.0} or better (yours {:+.0})", fac.name, modules::SPECIAL_STANDING, s), s < modules::SPECIAL_STANDING))
}

fn system_details(ship: &Ship, m: &Module) -> Details {
    let c = &CLASSES[ship.class];
    let mut rows = figures(m);
    if matches!(m.kind, Kind::Engines | Kind::Thrusters) {
        let base = c.perf_at(ship.mass());
        let mut with = ship.fit;
        with.set(m.kind, m.mk);
        let (now, then) = (ship.fit.apply(base), with.apply(base));
        rows.push((format!("your {} now", c.name), format!("{:.2} g, {:.0} deg/s", now.main / 9.81, now.turn_rate.to_degrees())));
        rows.push(("with this".into(), format!("{:.2} g, {:.0} deg/s", then.main / 9.81, then.turn_rate.to_degrees())));
    }
    rows.push(("price".into(), cr(m.price)));
    let cur = ship.fit.current(m.kind);
    if let Some(cur) = cur.filter(|cur| cur.mk != m.mk) {
        rows.push((format!("for your {}", cur.name), cr(cur.resale())));
        rows.push(("you pay".into(), cr(modules::exchange_cost(&ship.fit, m))));
    }
    let (status, warn) = match (faction_line(ship, m), cur) {
        (Some((s, true)), _) => (s, true),
        (_, Some(cur)) if cur.mk == m.mk => ("FITTED".into(), false),
        (_, Some(cur)) => (format!("fitted now: {}", cur.name), false),
        (_, None) => ("not fitted".into(), false),
    };
    Details { title: m.name.to_uppercase(), colour: item_colour(m).mix(&AMBER, if m.faction.is_some() { 0.0 } else { 1.0 }), about: m.about.replace('\n', " "), rows, status, warn }
}

fn external_details(ship: &Ship, m: &Module, slot: usize) -> Details {
    let mut rows = figures(m);
    rows.push(("mass".into(), format!("{:.1} t", modules::item_mass(m.kind, m.mk))));
    rows.push(("price".into(), cr(m.price)));
    let now = ship.fit.slots().0[slot];
    rows.push((format!("slot {} now", slot + 1), item_name(now)));
    if let Some(o) = now.and_then(|(k, mk)| modules::module(k, mk)) {
        rows.push(("trade-in".into(), cr(o.resale())));
    }
    if let Ok(c) = fit_cost(ship, slot, m) {
        rows.push(("you pay".into(), cr(c)));
    }
    let fitted = ship.fit.count(m);
    let (status, warn) = match (faction_line(ship, m), fit_cost(ship, slot, m)) {
        (Some((s, true)), _) => (s, true),
        (_, Err(e)) if now != Some((m.kind, m.mk)) => (e, true),
        _ if now == Some((m.kind, m.mk)) => (format!("IN SLOT {}", slot + 1), false),
        _ if fitted > 0 => (format!("{fitted} fitted, in other slots"), false),
        _ => ("not fitted".into(), false),
    };
    Details { title: m.name.to_uppercase(), colour: if m.faction.is_some() { item_colour(m) } else { AMBER }, about: m.about.replace('\n', " "), rows, status, warn }
}

fn ammo_details(ship: &Ship, p: usize) -> Details {
    let mk = ship.fit.turrets().get(p).copied().unwrap_or(1);
    let g = crate::pds::spec(mk);
    let left = ship.pds_ammo[p];
    let k = left as f64 / crate::pds::MAGAZINE as f64;
    let rows = vec![
        ("turret".to_string(), format!("{}, slot {}", modules::module(Kind::Pds, mk).map_or("point defence", |m| m.name), ship.fit.slot_of(Kind::Pds, p) + 1)),
        ("magazine".into(), format!("{} rounds", crate::pds::MAGAZINE)),
        ("left".into(), format!("{left} rounds, {:.0}%", k * 100.0)),
        ("firing flat out".into(), format!("{:.0} s of fire left", left as f64 / g.rate)),
        ("a round".into(), format!("{} cr", crate::pds::ROUND_CR)),
        ("a full magazine".into(), cr((crate::pds::MAGAZINE as f64 * crate::pds::ROUND_CR) as i64)),
    ];
    let (status, warn) = match ammo_room(ship, p) {
        Ok((n, c)) => (format!("{n} rounds to fill it: {}", cr(c)), k < 0.2),
        Err(e) => (e, false),
    };
    Details { title: format!("TURRET {} ROUNDS", p + 1), colour: AMBER, about: "Rounds for the point defence turret's gatling, belted in its magazine. A turret firing flat out goes through its rate of fire a second; with its magazine empty it falls silent.".into(), rows, status, warn }
}

fn missile_details(ship: &Ship, k: usize, rack: usize) -> Details {
    let ty = &MISSILES[k];
    let c = &CLASSES[ship.class];
    let mut rows = vec![
        ("engine".to_string(), format!("{:.0} g for {:.0} s", ty.accel / 9.81, ty.burn)),
        ("speed it gives".into(), format!("{:.1} km/s", ty.delta_v() / 1000.0)),
        ("accuracy".into(), format!("{:.0}%: hits a steady ship {:.0}%", ty.accuracy * 100.0, ty.hit_chance() * 100.0)),
        ("warhead".into(), format!("{:.0}: {:.0}% of your {}'s hull", ty.warhead, (ty.warhead / c.hull_strength() * 100.0).min(100.0), c.name)),
        ("price".into(), format!("{}, back {}", cr(ty.price), cr(ty.price / 2))),
        ("aboard".into(), format!("{} in all", crate::weapons::count(ship, k))),
    ];
    let n = racks(ship);
    let status = if n == 0 {
        rows.push(("racks".into(), "none".into()));
        ("No missile bay fitted: fit one in Weapons & modules.".to_string(), true)
    } else {
        let here = ship.bays[rack].iter().filter(|t| **t == Some(k as u8)).count();
        let full = ship.bays[rack].iter().filter(|t| t.is_some()).count();
        let size = crate::weapons::tubes_of(ship, rack);
        rows.push((format!("rack {}", rack + 1), format!("{full} / {size} loaded, {here} of these")));
        (if full >= size { format!("RACK {} FULL", rack + 1) } else { format!("rack {}: {} tubes empty", rack + 1, size - full) }, false)
    };
    Details { title: format!("{} MISSILE", ty.name.to_uppercase()), colour: AMBER, about: ty.about.replace('\n', " "), rows, status: status.0, warn: status.1 }
}

// ----------------------------------------------------------------- pages

/// the details panel: name, what it is, a rule, its figures (names and
/// values side by side), what is fitted; scrolling
fn details_panel(p: &mut ChildSpawnerCommands, yard: Yard) {
    crate::scroll::scroll_box(
        p,
        Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), padding: UiRect::all(Val::Px(12.0)), ..default() },
        BackgroundColor(PANEL),
        Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), ..default() },
        (),
        |d| {
            d.spawn((Text::new(""), text(18.0, AMBER), YardText::Title(yard)));
            d.spawn((Text::new(""), text(13.0, DIM), YardText::About(yard)));
            d.spawn((Node { height: Val::Px(1.0), margin: UiRect::vertical(Val::Px(4.0)), ..default() }, BackgroundColor(DIM.with_alpha(0.4))));
            d.spawn(Node { column_gap: Val::Px(12.0), ..default() }).with_children(|r| {
                r.spawn((Text::new(""), text(14.0, DIM), TextLayout::justify(Justify::Right), Node { width: Val::Px(170.0), flex_shrink: 0.0, ..default() }, YardText::Keys(yard)));
                r.spawn((Text::new(""), text(14.0, GREEN), Node { flex_grow: 1.0, ..default() }, YardText::Vals(yard)));
            });
            d.spawn((Node { height: Val::Px(1.0), margin: UiRect::vertical(Val::Px(4.0)), ..default() }, BackgroundColor(DIM.with_alpha(0.4))));
            d.spawn((Text::new(""), text(14.0, AMBER), YardText::Status(yard)));
        },
    );
}

/// a list of items to pick: its rows (index, name, price, colour)
fn item_list(p: &mut ChildSpawnerCommands, yard: Yard, items: Vec<(usize, String, i64, Color)>, footer: &str, node: Node) {
    const COLS: [(f32, &str); 3] = [(220.0, "item"), (90.0, "price, cr"), (60.0, "")];
    p.spawn(panel(Node { padding: UiRect::all(Val::Px(10.0)), flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), min_height: Val::Px(0.0), ..node })).with_children(|list| {
        list.spawn(Node { column_gap: Val::Px(8.0), padding: UiRect::axes(Val::Px(6.0), Val::Px(3.0)), flex_shrink: 0.0, ..default() }).with_children(|h| {
            for (w, s) in COLS {
                h.spawn(cell(w, s, 13.0, DIM));
            }
        });
        crate::scroll::scroll_box(list, Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() }, (), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(2.0), ..default() }, (), |list| {
            for (k, name, price, colour) in items {
                list.spawn((Node { column_gap: Val::Px(8.0), padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)), ..default() }, BackgroundColor(Color::NONE), YardRow::Item(yard, k)))
                    .with_children(|r| {
                        r.spawn(cell(COLS[0].0, &name, 13.0, colour));
                        r.spawn(cell(COLS[1].0, &price.to_string(), 13.0, GREEN));
                        r.spawn((cell(COLS[2].0, "", 13.0, AMBER), YardText::Note(yard, k)));
                    })
                    .observe(move |ev: On<PointerClick>, mut screen: ResMut<StationScreen>| {
                        if left(&ev) {
                            screen.pick_item(yard, k);
                        }
                    });
            }
        });
        if !footer.is_empty() {
            list.spawn((Text::new(footer), text(12.0, DIM), Node { margin: UiRect::top(Val::Px(8.0)), flex_shrink: 0.0, ..default() }));
        }
    });
}

/// The ship's view on a tab, its slots' markers over it (a click on one
/// picks it).
fn ship_view(p: &mut ChildSpawnerCommands, yard: Yard, image: Handle<Image>) {
    p.spawn((
        ImageNode::new(image),
        Node { width: Val::Px(OWN_VIEW.x), height: Val::Px(OWN_VIEW.y), flex_shrink: 0.0, border: UiRect::all(Val::Px(1.0)), ..default() },
        BorderColor::all(Color::srgba(0.55, 1.0, 0.65, 0.4)),
        Preview::Own,
        ShipView,
    ))
    .with_children(|v| {
        for slot in 0..modules::SLOTS {
            v.spawn((
                Node { position_type: PositionType::Absolute, width: Val::Px(18.0), height: Val::Px(18.0), border: UiRect::all(Val::Px(1.0)), display: Display::None, ..default() },
                BorderColor::all(GREEN.with_alpha(0.6)),
                BackgroundColor(Color::NONE),
                SlotMarker(yard, slot),
            ))
            .with_children(|m| {
                m.spawn((Text::new(format!("{}", slot + 1)), text(10.0, GREEN), Node { position_type: PositionType::Absolute, left: Val::Px(2.0), top: Val::Px(-14.0), ..default() }, Pickable::IGNORE));
            })
            .observe(move |mut ev: On<PointerClick>, mut screen: ResMut<StationScreen>, ship: Res<Ship>, time: Res<Time<Real>>| {
                // (not on to the view under it: a click there lets go of
                // an item centred on)
                ev.propagate(false);
                if left(&ev) {
                    if double(&mut screen, time.elapsed_secs_f64(), slot) {
                        focus_on(&mut screen, &ship, slot);
                    }
                    match yard {
                        Yard::Ordnance => match (ship.fit.slots().0[slot], ship.fit.slots().index(slot)) {
                            (Some((Kind::MissileBay, _)), Some(b)) => {
                                screen.rack = b;
                                screen.turret = None;
                            }
                            (Some((Kind::Pds, _)), Some(p)) => screen.turret = Some(p),
                            _ => {}
                        },
                        _ => screen.slot = slot,
                    }
                }
            });
        }
    })
    .observe(|ev: On<PointerClick>, mut screen: ResMut<StationScreen>| {
        // a click on the view (not a drag): back to the whole ship
        if left(&ev) && ev.duration.as_secs_f32() < 0.3 {
            let o = screen.orbit_mut(Preview::Own);
            if o.focus != Vec3::ZERO {
                o.focus = Vec3::ZERO;
                o.zoom = 1.0;
            }
        }
    })
    .observe(|ev: On<PointerDrag>, mut screen: ResMut<StationScreen>| {
        let o = screen.orbit_mut(Preview::Own);
        o.yaw -= ev.delta.x * crate::station_ui::DRAG_TURN;
        o.pitch = (o.pitch + ev.delta.y * crate::station_ui::DRAG_TURN).clamp(-1.45, 1.45);
        o.idle = 0.0;
    })
    .observe(|ev: On<PointerScroll>, mut screen: ResMut<StationScreen>| {
        let lines = match ev.unit {
            MouseScrollUnit::Line => ev.y,
            MouseScrollUnit::Pixel => ev.y / 24.0,
        };
        let o = screen.orbit_mut(Preview::Own);
        o.zoom = (o.zoom * (-lines * 0.1).exp()).clamp(0.05, 2.5);
    });
}

/// A row of buttons, labelled as `DynLabel`s, gated as `Gate`s, each
/// `width` px wide (they stay put as their labels change).
fn buttons(p: &mut ChildSpawnerCommands, list: &[(DynLabel, Gate)], width: f32) {
    p.spawn(Node { column_gap: Val::Px(8.0), flex_wrap: FlexWrap::Wrap, row_gap: Val::Px(6.0), flex_shrink: 0.0, ..default() }).with_children(|r| {
        for &(label, gate) in list {
            button_sized(r, "", Some(width), (label, gate)).observe(move |ev: On<PointerClick>, screen: Res<StationScreen>, mut ship: ResMut<Ship>, mut msg: ResMut<Message>| {
                if !left(&ev) || !ship.docked {
                    return;
                }
                let ship = &mut *ship;
                match gate {
                    Gate::SlotFit => {
                        if let Some(m) = MODULES.get(screen.ext) {
                            fit_slot(ship, screen.slot, m, &mut msg);
                        }
                    }
                    Gate::SlotClear => clear_slot(ship, screen.slot, &mut msg),
                    Gate::RackBuy => rack_load(ship, screen.rack, screen.missile, 1, &mut msg),
                    Gate::RackFill => rack_load(ship, screen.rack, screen.missile, TUBES, &mut msg),
                    Gate::RackSell => rack_sell(ship, screen.rack, screen.missile, &mut msg),
                    Gate::AmmoFill => refill(ship, screen.turret, &mut msg),
                    Gate::AmmoAll => refill(ship, None, &mut msg),
                    _ => {}
                }
            });
        }
    });
}

/// The shipyard's Systems, Weapons & modules and Ordnance pages.
pub fn pages(p: &mut ChildSpawnerCommands, module_image: Handle<Image>, own_image: Handle<Image>) {
    let page = |yard: Yard| (Node { display: Display::None, column_gap: Val::Px(14.0), flex_grow: 1.0, flex_basis: Val::Px(0.0), min_height: Val::Px(0.0), ..default() }, YardPage(yard));
    let modules_of = |pick: fn(usize) -> bool| -> Vec<(usize, String, i64, Color)> { (0..MODULES.len()).filter(|&k| pick(k)).map(|k| (k, MODULES[k].name.to_string(), MODULES[k].price, item_colour(&MODULES[k]))).collect() };

    // ---- systems: the list, the one picked in 3D and its details
    p.spawn(page(Yard::Systems)).with_children(|row| {
        item_list(row, Yard::Systems, modules_of(is_system), "Engines and thrusters can only be exchanged for\nanother mark. The yard buys modules back for half,\nand they move to any ship you change to.", Node::default());
        row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), width: Val::Px(SYSTEM_VIEW.x + 2.0), flex_shrink: 0.0, min_height: Val::Px(0.0), ..default() }).with_children(|side| {
            crate::station_ui::spawn_view_node(side, Preview::Module, module_image.clone(), SYSTEM_VIEW);
            side.spawn(Node { column_gap: Val::Px(10.0), flex_shrink: 0.0, ..default() }).with_children(|r| {
                crate::station_ui::module_buttons(r);
            });
            details_panel(side, Yard::Systems);
        });
    });

    // ---- repairs: the ship's profile, its systems marked by how whole
    // they are, and what needs mending, each with its price
    p.spawn(page(Yard::Repair)).with_children(|row| {
        row.spawn(panel(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), padding: UiRect::all(Val::Px(14.0)), flex_shrink: 0.0, ..default() })).with_children(|l| {
            l.spawn((Text::new("YOUR SHIP"), text(13.0, DIM)));
            crate::status::spawn_profile(l, 2.0);
            l.spawn((Text::new("Each system out on the hull is marked, green (whole) through amber to red (wrecked); the profile is tinted by the hull's state."), text(12.0, DIM), Node { max_width: Val::Px(700.0), ..default() }));
        });
        crate::scroll::scroll_box(row, Node { flex_grow: 1.0, min_width: Val::Px(300.0), padding: UiRect::all(Val::Px(12.0)), ..default() }, BackgroundColor(PANEL), Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(6.0), ..default() }, (), crate::status::spawn_repairs);
    });

    // ---- weapons & modules: the slots, the ship (its slots marked) over
    // what is for sale, the item picked and its details
    p.spawn(page(Yard::Weapons)).with_children(|row| {
        row.spawn(panel(Node { width: Val::Px(250.0), flex_shrink: 0.0, flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), padding: UiRect::all(Val::Px(10.0)), ..default() })).with_children(|l| {
            l.spawn((Text::new("EXTERNAL SLOTS"), text(13.0, DIM)));
            for slot in 0..modules::SLOTS {
                l.spawn((Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)), border: UiRect::all(Val::Px(1.0)), ..default() }, BackgroundColor(Color::NONE), BorderColor::all(Color::NONE), YardRow::Slot(slot)))
                    .with_children(|r| {
                        r.spawn((Text::new(""), text(13.0, GREEN), Pickable::IGNORE, YardText::Slot(slot)));
                    })
                    .observe(move |ev: On<PointerClick>, mut screen: ResMut<StationScreen>, ship: Res<Ship>, time: Res<Time<Real>>| {
                        if left(&ev) {
                            screen.slot = slot;
                            if double(&mut screen, time.elapsed_secs_f64(), slot) {
                                focus_on(&mut screen, &ship, slot);
                            }
                        }
                    });
            }
            l.spawn((Text::new("Pick a slot here or on the ship, then what goes in it: fitting and removing work on that slot only."), text(12.0, DIM), Node { margin: UiRect::top(Val::Px(8.0)), ..default() }));
        });
        row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), width: Val::Px(OWN_VIEW.x + 2.0), flex_shrink: 0.0, min_height: Val::Px(0.0), ..default() }).with_children(|mid| {
            ship_view(mid, Yard::Weapons, own_image.clone());
            item_list(mid, Yard::Weapons, modules_of(is_external), "", Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() });
        });
        row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), flex_grow: 1.0, min_width: Val::Px(0.0), min_height: Val::Px(0.0), ..default() }).with_children(|side| {
            crate::station_ui::spawn_view_node(side, Preview::Module, module_image.clone(), ITEM_VIEW);
            buttons(side, &[(DynLabel::SlotFit, Gate::SlotFit), (DynLabel::SlotClear, Gate::SlotClear)], 255.0);
            details_panel(side, Yard::Weapons);
        });
    });

    // ---- ordnance: the racks, the ship (its racks marked) over the
    // missiles, the missile picked and its details
    p.spawn(page(Yard::Ordnance)).with_children(|row| {
        row.spawn(panel(Node { width: Val::Px(250.0), flex_shrink: 0.0, flex_direction: FlexDirection::Column, row_gap: Val::Px(4.0), padding: UiRect::all(Val::Px(10.0)), ..default() })).with_children(|l| {
            l.spawn((Text::new("MISSILE RACKS"), text(13.0, DIM)));
            for b in 0..MAX_BAYS {
                l.spawn((Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)), border: UiRect::all(Val::Px(1.0)), ..default() }, BackgroundColor(Color::NONE), BorderColor::all(Color::NONE), YardRow::Rack(b)))
                    .with_children(|r| {
                        r.spawn((Text::new(""), text(13.0, GREEN), Pickable::IGNORE, YardText::Rack(b)));
                    })
                    .observe(move |ev: On<PointerClick>, mut screen: ResMut<StationScreen>, ship: Res<Ship>, time: Res<Time<Real>>| {
                        if left(&ev) {
                            screen.rack = b;
                            screen.turret = None;
                            let slot = ship.fit.slot_of(Kind::MissileBay, b);
                            if double(&mut screen, time.elapsed_secs_f64(), slot) {
                                focus_on(&mut screen, &ship, slot);
                            }
                        }
                    });
            }
            l.spawn((Text::new(""), text(13.0, AMBER), YardText::NoRacks));
            l.spawn((Text::new("POINT DEFENCE"), text(13.0, DIM), Node { margin: UiRect::top(Val::Px(8.0)), ..default() }));
            for p in 0..6 {
                l.spawn((Node { padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)), border: UiRect::all(Val::Px(1.0)), ..default() }, BackgroundColor(Color::NONE), BorderColor::all(Color::NONE), YardRow::Turret(p)))
                    .with_children(|r| {
                        r.spawn((Text::new(""), text(13.0, GREEN), Pickable::IGNORE, YardText::Turret(p)));
                    })
                    .observe(move |ev: On<PointerClick>, mut screen: ResMut<StationScreen>, ship: Res<Ship>, time: Res<Time<Real>>| {
                        if left(&ev) {
                            screen.turret = Some(p);
                            let slot = ship.fit.slot_of(Kind::Pds, p);
                            if double(&mut screen, time.elapsed_secs_f64(), slot) {
                                focus_on(&mut screen, &ship, slot);
                            }
                        }
                    });
            }
            l.spawn((Text::new("Pick a rack here or on the ship, and a missile: buy them into that rack one by one, or fill its empty tubes. Pick a turret to refill its magazine."), text(12.0, DIM), Node { margin: UiRect::top(Val::Px(8.0)), ..default() }));
        });
        row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), width: Val::Px(OWN_VIEW.x + 2.0), flex_shrink: 0.0, min_height: Val::Px(0.0), ..default() }).with_children(|mid| {
            ship_view(mid, Yard::Ordnance, own_image.clone());
            let missiles = MISSILES.iter().enumerate().map(|(k, m)| (k, format!("{} missile", m.name), m.price, GREEN)).collect();
            item_list(mid, Yard::Ordnance, missiles, "", Node { flex_grow: 1.0, flex_basis: Val::Px(0.0), ..default() });
        });
        row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: Val::Px(10.0), flex_grow: 1.0, min_width: Val::Px(0.0), min_height: Val::Px(0.0), ..default() }).with_children(|side| {
            crate::station_ui::spawn_view_node(side, Preview::Module, module_image.clone(), ITEM_VIEW);
            buttons(side, &[(DynLabel::RackBuy, Gate::RackBuy), (DynLabel::RackFill, Gate::RackFill), (DynLabel::RackSell, Gate::RackSell)], 166.0);
            buttons(side, &[(DynLabel::AmmoFill, Gate::AmmoFill), (DynLabel::AmmoAll, Gate::AmmoAll)], 255.0);
            details_panel(side, Yard::Ordnance);
        });
    });
}

/// Where slot `slot`'s marker goes on a view of the ship (design `f`)
/// `size` across, from camera `cam`: none if it is behind the camera or
/// round the far side of the hull.
pub(crate) fn slot_on_view(cam: &Transform, size: Vec2, f: &crate::ships::ShipSpec, slot: usize) -> Option<Vec2> {
    let (at, out) = crate::ship_model::hardpoint(f, slot);
    let p = cam.rotation.inverse() * (at + out * 0.4 - cam.translation);
    let facing = out.dot((cam.translation - at).normalize_or_zero()) > -0.15;
    if p.z >= -0.1 || !facing {
        return None;
    }
    let tan = (VIEW_FOV * 0.5).tan();
    let aspect = size.x / size.y.max(1.0);
    let x = (p.x / -p.z) / (tan * aspect);
    let y = (p.y / -p.z) / tan;
    Some(Vec2::new((x + 1.0) * 0.5 * size.x, (1.0 - y) * 0.5 * size.y))
}

/// a click on slot `slot` (its line, its marker, its rack's or turret's
/// line): whether it is the second of a double click
pub(crate) fn double(screen: &mut StationScreen, now: f64, slot: usize) -> bool {
    let (t, s) = screen.last_click;
    let d = s == slot && now - t < 0.4;
    screen.last_click = if d { (0.0, usize::MAX) } else { (now, slot) };
    d
}

/// Centre the ship's view on what sits in slot `slot`, facing it (from
/// out over it, a little ahead), close.
pub(crate) fn focus_on(screen: &mut StationScreen, ship: &Ship, slot: usize) {
    let c = &CLASSES[ship.class];
    let (at, out) = crate::ship_model::hardpoint(c.spec(), slot);
    let d = (out - Vec3::Z * 0.35).normalize();
    let o = screen.orbit_mut(Preview::Own);
    o.focus = at + out * 0.5;
    o.pitch = d.y.asin();
    o.yaw = d.x.atan2(d.z);
    o.zoom = (2.6 / (c.length * 0.5)).clamp(0.05, 1.0);
    o.idle = 0.0;
}

/// The arrow keys on the shipyard's lists: up and down the list of what
/// is for sale (or of the ships); left and right through the slots (on
/// Weapons & modules), or the racks and then the turrets (on Ordnance).
/// The row picked scrolls into view.
#[allow(clippy::too_many_arguments)]
pub fn keys(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    mut screen: ResMut<StationScreen>,
    map: Res<crate::map::MapState>,
    ship: Res<Ship>,
    model: Res<crate::world::SystemModel>,
    rows: Query<(Entity, &YardRow)>,
    ship_rows: Query<(Entity, &crate::station_ui::ShipRow)>,
) {
    if !screen.shown(&map) || !ship.docked || !screen.on_shipyard() {
        return;
    }
    let up = keys.just_pressed(KeyCode::ArrowUp);
    let down = keys.just_pressed(KeyCode::ArrowDown);
    let lr = keys.just_pressed(KeyCode::ArrowRight) as i32 - keys.just_pressed(KeyCode::ArrowLeft) as i32;
    if !up && !down && lr == 0 {
        return;
    }
    let st = model.station_info(ship.station);
    let yard = screen.yard;
    // the list's items, in order, and the one picked
    let step = |list: &[usize], at: usize, by: i32| -> usize {
        match list.iter().position(|&k| k == at) {
            Some(i) => list[(i as i32 + by).clamp(0, list.len() as i32 - 1) as usize],
            None => list.first().copied().unwrap_or(at),
        }
    };
    let by = down as i32 - up as i32;
    if yard == Yard::Repair {
        return;
    }
    if by != 0 {
        let list: Vec<usize> = match yard {
            Yard::Repair => Vec::new(),
            Yard::Ships => (0..CLASSES.len()).collect(),
            Yard::Systems => (0..MODULES.len()).filter(|&k| is_system(k) && crate::station_ui::on_sale(k, st)).collect(),
            Yard::Weapons => (0..MODULES.len()).filter(|&k| is_external(k) && crate::station_ui::on_sale(k, st)).collect(),
            Yard::Ordnance => (0..MISSILES.len()).filter(|&k| crate::station_ui::on_sale(MODULES.len() + k, st)).collect(),
        };
        let at = match yard {
            Yard::Ships | Yard::Repair => screen.pick,
            Yard::Systems => screen.module,
            Yard::Weapons => screen.ext,
            Yard::Ordnance => screen.missile,
        };
        let k = step(&list, at, by);
        screen.pick_item(yard, k);
        if yard == Yard::Ships {
            if let Some((e, _)) = ship_rows.iter().find(|(_, r)| r.0 == k) {
                commands.entity(e).insert(crate::scroll::ScrollTo);
            }
        } else if let Some((e, _)) = rows.iter().find(|(_, r)| **r == YardRow::Item(yard, k)) {
            commands.entity(e).insert(crate::scroll::ScrollTo);
        }
    }
    if lr != 0 {
        match yard {
            Yard::Weapons => {
                let n = CLASSES[ship.class].external_slots() as i32;
                screen.slot = (screen.slot as i32 + lr).clamp(0, n - 1) as usize;
            }
            Yard::Ordnance => {
                // the racks, then the turrets, as one list
                let (nr, nt) = (racks(&ship), turrets(&ship));
                let at = screen.turret.map_or(screen.rack, |p| nr + p) as i32;
                let i = (at + lr).clamp(0, (nr + nt) as i32 - 1).max(0) as usize;
                if i < nr {
                    screen.rack = i;
                    screen.turret = None;
                } else if i - nr < nt {
                    screen.turret = Some(i - nr);
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- update

/// The tabs as they stand: the details of what is picked, the slots' and
/// racks' lines, the rows lit, the markers over the ship.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update(
    mut screen: ResMut<StationScreen>,
    map: Res<crate::map::MapState>,
    ship: Res<Ship>,
    model: Res<crate::world::SystemModel>,
    mut texts: Query<(&YardText, &mut Text, &mut TextColor)>,
    mut rows: Query<(&YardRow, &mut BackgroundColor, &mut BorderColor, &mut Node), Without<SlotMarker>>,
    mut markers: Query<(&SlotMarker, &mut Node, &mut BorderColor), Without<YardRow>>,
    cameras: Query<(&PreviewCamera, &Transform)>,
    views: Query<&ComputedNode, With<ShipView>>,
) {
    // (centred on an item only on the tabs that pick them, or the ship
    // screen's slots)
    let picking = (screen.shown(&map) && screen.on_yard_tabs() && matches!(screen.yard, Yard::Weapons | Yard::Ordnance)) || screen.ship_shown(&map);
    if !picking && screen.orbit_mut(Preview::Own).focus != Vec3::ZERO {
        let o = screen.orbit_mut(Preview::Own);
        o.focus = Vec3::ZERO;
        o.zoom = 1.0;
    }
    if !screen.shown(&map) || !screen.on_yard_tabs() || !ship.docked {
        return;
    }
    let c = &CLASSES[ship.class];
    let n_slots = c.external_slots();
    let n_racks = racks(&ship);
    screen.slot = screen.slot.min(n_slots.saturating_sub(1));
    screen.rack = screen.rack.min(n_racks.saturating_sub(1));
    if screen.turret.is_some_and(|p| p >= turrets(&ship)) {
        screen.turret = None;
    }
    if let Some(p) = screen.turret {
        let mk = ship.fit.turrets()[p];
        screen.turret_module = MODULES.iter().position(|m| m.kind == Kind::Pds && m.mk == mk).unwrap_or(0);
    }
    let yard = screen.yard;
    let details = match yard {
        Yard::Systems => MODULES.get(screen.module).map(|m| system_details(&ship, m)),
        Yard::Weapons => MODULES.get(screen.ext).map(|m| external_details(&ship, m, screen.slot)),
        Yard::Ordnance => Some(match screen.turret {
            Some(p) => ammo_details(&ship, p),
            None => missile_details(&ship, screen.missile, screen.rack),
        }),
        Yard::Ships | Yard::Repair => None,
    };
    for (which, mut t, mut colour) in texts.iter_mut() {
        let (s, col) = match *which {
            YardText::Title(y) if y == yard => match &details {
                Some(d) => (d.title.clone(), d.colour),
                None => continue,
            },
            YardText::About(y) if y == yard => (details.as_ref().map_or(String::new(), |d| d.about.clone()), DIM),
            YardText::Keys(y) if y == yard => (details.as_ref().map_or(String::new(), |d| d.rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>().join("\n")), DIM),
            YardText::Vals(y) if y == yard => (details.as_ref().map_or(String::new(), |d| d.rows.iter().map(|r| r.1.as_str()).collect::<Vec<_>>().join("\n")), GREEN),
            YardText::Status(y) if y == yard => match &details {
                Some(d) => (d.status.clone(), if d.warn { Color::srgb(1.0, 0.4, 0.3) } else { AMBER }),
                None => continue,
            },
            YardText::Slot(slot) => {
                let it = ship.fit.slots().0[slot];
                (format!("SLOT {}  {}\n  {}", slot + 1, slot_name(slot), item_name(it)), if it.is_some() { GREEN } else { DIM })
            }
            YardText::Rack(b) if b < n_racks => {
                let slot = ship.fit.slot_of(Kind::MissileBay, b);
                let mk = ship.fit.marks(Kind::MissileBay)[b];
                let full = ship.bays[b].iter().filter(|t| t.is_some()).count();
                (format!("RACK {}  in slot {}\n  {} bay: {full} / {} loaded", b + 1, slot + 1, modules::mark_label(Kind::MissileBay, mk), modules::bay_tubes(mk)), GREEN)
            }
            YardText::Turret(p) if p < turrets(&ship) => {
                let mk = ship.fit.turrets()[p];
                let k = ship.pds_ammo[p] as f32 / crate::pds::MAGAZINE as f32;
                (format!("TURRET {}  in slot {}\n  {}: {:.0}% of its rounds", p + 1, ship.fit.slot_of(Kind::Pds, p) + 1, modules::mark_label(Kind::Pds, mk), k * 100.0), crate::weapons::ammo_colour(k))
            }
            YardText::NoRacks => (if n_racks == 0 { "No missile bay fitted: fit one in Weapons & modules.".into() } else { String::new() }, AMBER),
            YardText::Note(y, k) if y == yard => {
                let s = match y {
                    Yard::Ordnance => match crate::weapons::count(&ship, k) {
                        0 => String::new(),
                        n => format!("x{n}"),
                    },
                    _ => match &MODULES[k] {
                        m if m.kind.external() && ship.fit.count(m) > 0 => format!("x{}", ship.fit.count(m)),
                        m if ship.fit.fitted(m) => "fitted".into(),
                        _ => String::new(),
                    },
                };
                (s, AMBER)
            }
            _ => continue,
        };
        if t.0 != s {
            t.0 = s;
        }
        if colour.0 != col {
            colour.0 = col;
        }
    }
    let st = model.station_info(ship.station);
    for (r, mut bg, mut border, mut node) in rows.iter_mut() {
        let (picked, show, lit) = match *r {
            YardRow::Item(y, k) => (
                y == yard
                    && match y {
                        Yard::Systems => k == screen.module,
                        Yard::Weapons => k == screen.ext,
                        _ => k == screen.missile,
                    },
                crate::station_ui::on_sale(if y == Yard::Ordnance { MODULES.len() + k } else { k }, st),
                match y {
                    Yard::Ordnance => crate::weapons::count(&ship, k) > 0,
                    _ => ship.fit.fitted(&MODULES[k]),
                },
            ),
            YardRow::Slot(s) => (s == screen.slot, s < n_slots, false),
            YardRow::Rack(b) => (b == screen.rack && screen.turret.is_none(), b < n_racks, false),
            YardRow::Turret(p) => (screen.turret == Some(p), p < turrets(&ship), false),
        };
        let want = if show { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
        let c = if picked {
            SELECTED
        } else if lit {
            Color::srgba(0.1, 0.18, 0.12, 1.0)
        } else {
            Color::NONE
        };
        if bg.0 != c {
            bg.0 = c;
        }
        // (a slot or rack picked: framed in the markers' yellow)
        let b = if picked && !matches!(r, YardRow::Item(..)) { PICKED } else { Color::NONE };
        if *border != BorderColor::all(b) {
            *border = BorderColor::all(b);
        }
    }

    // the markers over the ship's view: where each slot is, as the camera
    // sees it
    let Some(cam) = cameras.iter().find(|(p, _)| p.0 == Preview::Own).map(|(_, t)| *t) else { return };
    let Some(size) = views.iter().map(|n| n.size()).find(|s| s.x > 0.0) else { return };
    let aspect = size.x / size.y.max(1.0);
    let f = c.spec();
    let tan = (VIEW_FOV * 0.5).tan();
    for (m, mut node, mut border) in markers.iter_mut() {
        let slot = m.1;
        let item = ship.fit.slots().0.get(slot).copied().flatten();
        let shown_here = slot < n_slots && m.0 == yard && (yard == Yard::Weapons || matches!(item, Some((Kind::MissileBay | Kind::Pds, _))));
        let picked = match (yard, item) {
            (Yard::Ordnance, Some((Kind::MissileBay, _))) => screen.turret.is_none() && ship.fit.slots().index(slot) == Some(screen.rack),
            (Yard::Ordnance, Some((Kind::Pds, _))) => screen.turret.is_some() && ship.fit.slots().index(slot) == screen.turret,
            (Yard::Ordnance, _) => false,
            _ => slot == screen.slot,
        };
        let (at, out) = crate::ship_model::hardpoint(f, slot);
        let p = cam.rotation.inverse() * (at + out * 0.4 - cam.translation);
        // (and on the side of the hull the camera sees)
        let facing = out.dot((cam.translation - at).normalize_or_zero()) > -0.15;
        let on_screen = p.z < -0.1 && facing;
        let want = if shown_here && on_screen { Display::Flex } else { Display::None };
        if node.display != want {
            node.display = want;
        }
        if !on_screen {
            continue;
        }
        let x = (p.x / -p.z) / (tan * aspect);
        let y = (p.y / -p.z) / tan;
        let px = (x + 1.0) * 0.5 * size.x;
        let py = (1.0 - y) * 0.5 * size.y;
        // (the view's size in physical px: the node's in logical)
        let scale = size.x / OWN_VIEW.x;
        let w = if picked { 30.0 } else { 18.0 };
        let (l, t) = (Val::Px(px / scale - w * 0.5), Val::Px(py / scale - w * 0.5));
        if node.left != l || node.top != t || node.width != Val::Px(w) {
            node.left = l;
            node.top = t;
            node.width = Val::Px(w);
            node.height = Val::Px(w);
            node.border = UiRect::all(Val::Px(if picked { 3.0 } else { 1.0 }));
        }
        let col = if picked { PICKED } else if item.is_some() { GREEN.with_alpha(0.7) } else { DIM.with_alpha(0.6) };
        if *border != BorderColor::all(col) {
            *border = BorderColor::all(col);
        }
    }
}
