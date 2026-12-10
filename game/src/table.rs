//! Lists in columns, sorted by any column: a click on a column's title
//! sorts by it (a second click turns the order round), its title lit and
//! a triangle by it pointing the way it runs. Every list starts sorted by
//! its first column, A to Z (or smallest first).

use bevy::prelude::*;
use std::cmp::Ordering;
use std::collections::HashMap;

use crate::hud_window::GREEN;
use crate::station_ui::DIM;

/// the lists sorted
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Table {
    Market,
    Ships,
    /// the shipyard's item lists: Systems, Weapons & modules, Ordnance
    Items(u8),
    Docked,
}

/// Each list's sort: by which column, and whether turned round (largest,
/// or Z, first).
#[derive(Resource, Default)]
pub struct Sorts(HashMap<Table, (usize, bool)>);

impl Sorts {
    pub fn get(&self, t: Table) -> (usize, bool) {
        self.0.get(&t).copied().unwrap_or((0, false))
    }

    /// a click on column `c`'s title: sorted by it, or turned round if it
    /// was already
    pub fn click(&mut self, t: Table, c: usize) {
        let (col, desc) = self.get(t);
        self.0.insert(t, if col == c { (c, !desc) } else { (c, false) });
    }
}

/// what a row is sorted by, in a column: a number, or words
#[derive(Clone, Debug)]
pub enum Key {
    N(f64),
    T(String),
}

impl Key {
    pub fn text(s: &str) -> Key {
        Key::T(s.to_lowercase())
    }

    /// a number if the words start with one ("12", "3.5 g"), else the
    /// words
    pub fn parse(s: &str) -> Key {
        let lead: String = s.trim().chars().take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
        match lead.parse::<f64>() {
            Ok(n) => Key::N(n),
            Err(_) => Key::text(s),
        }
    }
}

/// (numbers before words; the empty last, either way round)
fn compare(a: &Key, b: &Key) -> Ordering {
    match (a, b) {
        (Key::N(x), Key::N(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (Key::N(_), Key::T(_)) => Ordering::Less,
        (Key::T(_), Key::N(_)) => Ordering::Greater,
        (Key::T(x), Key::T(y)) => x.cmp(y),
    }
}

fn empty(k: &Key) -> bool {
    matches!(k, Key::T(s) if s.is_empty())
}

/// `items` in the order of `sort`, by `key(item, column)` (ties kept in
/// the order given; the empty at the end whichever way it runs)
pub fn sorted<T: Copy>(items: impl IntoIterator<Item = T>, sort: (usize, bool), key: impl Fn(T, usize) -> Key) -> Vec<T> {
    let (col, desc) = sort;
    let mut v: Vec<(T, Key)> = items.into_iter().map(|t| (t, key(t, col))).collect();
    v.sort_by(|a, b| match (empty(&a.1), empty(&b.1)) {
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ => {
            let o = compare(&a.1, &b.1);
            if desc { o.reverse() } else { o }
        }
    });
    v.into_iter().map(|x| x.0).collect()
}

/// a column's title, to click
#[derive(Component)]
pub struct SortHead;
#[derive(Component)]
pub struct SortTitle(pub Table, pub usize);
#[derive(Component)]
pub struct SortArrow(pub Table, pub usize);

/// the triangle by the title sorted by
pub const ARROW: Handle<Image> = bevy::asset::uuid_handle!("3c1d6a52-8f4e-4b7a-9a61-2d0f5e7b9c13");

pub fn setup(mut images: ResMut<Assets<Image>>) {
    let _ = images.insert(ARROW.id(), crate::textures::triangle());
}

/// A list's row of column titles (`(width, title)`, 0 wide: as wide as
/// the title), each with a title clickable to sort by.
pub fn header(h: &mut ChildSpawnerCommands, table: Table, cols: &[(f32, &str)]) {
    for (c, &(w, s)) in cols.iter().enumerate() {
        let width = if w > 0.0 { Val::Px(w) } else { Val::Auto };
        if s.is_empty() {
            h.spawn((Node { width, flex_shrink: 0.0, ..default() }, Pickable::IGNORE));
            continue;
        }
        h.spawn((Node { width, flex_shrink: 0.0, column_gap: Val::Px(4.0), align_items: AlignItems::Center, ..default() }, SortHead))
            .with_children(|x| {
                x.spawn((Text::new(s), TextFont::from_font_size(13.0), TextColor(DIM), TextLayout::no_wrap(), Node { flex_shrink: 0.0, ..default() }, Pickable::IGNORE, SortTitle(table, c)));
                x.spawn((ImageNode { image: ARROW, color: GREEN, ..default() }, Node { width: Val::Px(8.0), height: Val::Px(8.0), flex_shrink: 0.0, display: Display::None, ..default() }, UiTransform::default(), Pickable::IGNORE, SortArrow(table, c)));
            })
            .observe(move |ev: On<bevy::picking::events::PointerClick>, mut sorts: ResMut<Sorts>| {
                if crate::station_ui::left(&ev) {
                    sorts.click(table, c);
                }
            });
    }
}

/// The titles: the one sorted by lit, its triangle up (A to Z, smallest
/// first) or down.
pub fn heads(sorts: Res<Sorts>, mut titles: Query<(&SortTitle, &mut TextColor)>, mut arrows: Query<(&SortArrow, &mut Node, &mut UiTransform)>, added: Query<(), Added<SortHead>>) {
    if !sorts.is_changed() && added.is_empty() {
        return;
    }
    for (t, mut colour) in titles.iter_mut() {
        let c = if sorts.get(t.0).0 == t.1 { GREEN } else { DIM };
        if colour.0 != c {
            colour.0 = c;
        }
    }
    for (a, mut node, mut tr) in arrows.iter_mut() {
        let (col, desc) = sorts.get(a.0);
        node.display = if col == a.1 { Display::Flex } else { Display::None };
        *tr = UiTransform::from_rotation(Rot2::radians(if desc { std::f32::consts::PI } else { 0.0 }));
    }
}

/// Put a list's rows (the children of `parent`) in the order `want`, if
/// they aren't already.
pub fn arrange(commands: &mut Commands, parent: Entity, have: &Children, want: &[Entity]) {
    if have.len() == want.len() && have.iter().zip(want).all(|(a, b)| a == *b) {
        return;
    }
    commands.entity(parent).replace_children(want);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_by_column_either_way_empty_last() {
        let rows = [("b", "10"), ("a", ""), ("c", "2")];
        let key = |r: (&str, &str), c: usize| if c == 0 { Key::text(r.0) } else { Key::parse(r.1) };
        assert_eq!(sorted(rows, (0, false), key).iter().map(|r| r.0).collect::<String>(), "abc");
        assert_eq!(sorted(rows, (0, true), key).iter().map(|r| r.0).collect::<String>(), "cba");
        assert_eq!(sorted(rows, (1, false), key).iter().map(|r| r.0).collect::<String>(), "cba");
        assert_eq!(sorted(rows, (1, true), key).iter().map(|r| r.0).collect::<String>(), "bca");
        let mut s = Sorts::default();
        assert_eq!(s.get(Table::Market), (0, false));
        s.click(Table::Market, 0);
        assert_eq!(s.get(Table::Market), (0, true));
        s.click(Table::Market, 2);
        assert_eq!(s.get(Table::Market), (2, false));
    }
}
