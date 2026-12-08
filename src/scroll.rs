//! Scrolling boxes for the screens outside the HUD (the station screen,
//! the ship screen, the Factions screen, the menus): a box of a fixed size
//! whose content, when there is more of it than fits, scrolls up and down
//! with the mouse wheel while the pointer is over it, and a thin bar down
//! its right side whose thumb shows how much of it is seen and where (no
//! thumb when it all fits). The box never grows with what is in it.

use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

/// a scrolling box's content: its bar's track and thumb
#[derive(Component)]
pub struct Scroll {
    track: Entity,
    thumb: Entity,
}

#[derive(Component)]
pub struct ScrollThumb;

/// the bar's width, px
const BAR_W: f32 = 5.0;
/// how far a notch of the wheel scrolls, px
const LINE: f32 = 36.0;
const TRACK: Color = Color::srgba(0.55, 1.0, 0.65, 0.08);
const THUMB: Color = Color::srgba(0.55, 1.0, 0.65, 0.55);

/// A scrolling box under `p`: `outer` its frame (its size, padding,
/// border, background: the bundle's Node is laid out as a row, the content
/// and the bar side by side), `content` the content's own layout (a
/// column, say, with its gaps), `extra` the content's components, filled
/// by `fill`. Returns the content's entity (where rows added later go).
///
/// The box takes the size its parent gives it (`flex_grow`, a fixed
/// height), never its content's: give it one.
pub fn scroll_box(p: &mut ChildSpawnerCommands, mut outer: Node, outer_extra: impl Bundle, mut content: Node, extra: impl Bundle, fill: impl FnOnce(&mut ChildSpawnerCommands)) -> Entity {
    // (the bar first, laid out right to left: it at the right edge)
    outer.flex_direction = FlexDirection::RowReverse;
    outer.column_gap = Val::Px(6.0);
    outer.min_height = Val::Px(0.0);
    outer.overflow = Overflow::clip();
    content.overflow = Overflow::scroll_y();
    content.flex_grow = 1.0;
    content.flex_shrink = 1.0;
    content.flex_basis = Val::Px(0.0);
    content.min_width = Val::Px(0.0);
    content.min_height = Val::Px(0.0);
    let mut ids = (Entity::PLACEHOLDER, Entity::PLACEHOLDER, Entity::PLACEHOLDER);
    p.spawn((outer, outer_extra)).with_children(|o| {
        let mut thumb = Entity::PLACEHOLDER;
        let track = o
            .spawn((Node { width: Val::Px(BAR_W), flex_shrink: 0.0, ..default() }, BackgroundColor(TRACK), Visibility::Hidden))
            .with_children(|t| {
                thumb = t
                    .spawn((
                        Node { position_type: PositionType::Absolute, left: Val::Px(0.0), right: Val::Px(0.0), top: Val::Percent(0.0), height: Val::Percent(100.0), ..default() },
                        BackgroundColor(THUMB),
                        ScrollThumb,
                    ))
                    .id();
            })
            .id();
        let c = o.spawn((content, ScrollPosition::default(), Scroll { track, thumb }, extra)).with_children(fill).id();
        ids = (c, track, thumb);
    });
    ids.0
}

/// Scroll the boxes the pointer is over with the wheel, keep each within
/// its content, and set each bar's thumb.
pub fn update(
    wheel: Res<AccumulatedMouseScroll>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut boxes: Query<(&ComputedNode, &UiGlobalTransform, &mut ScrollPosition, &Scroll, &InheritedVisibility)>,
    mut tracks: Query<&mut Visibility, Without<ScrollThumb>>,
    mut thumbs: Query<&mut Node, With<ScrollThumb>>,
) {
    let lines = match wheel.unit {
        MouseScrollUnit::Line => wheel.delta.y,
        MouseScrollUnit::Pixel => wheel.delta.y / LINE,
    };
    let cursor = window.physical_cursor_position();
    for (computed, transform, mut pos, s, seen) in boxes.iter_mut() {
        let k = computed.inverse_scale_factor();
        let (size, content) = (computed.size().y * k, computed.content_size().y * k);
        let max = (content - size).max(0.0);
        if lines != 0.0 && seen.get() && cursor.is_some_and(|c| computed.contains_point(*transform, c)) {
            pos.0.y -= lines * LINE;
        }
        let y = pos.0.y.clamp(0.0, max);
        if pos.0.y != y {
            pos.0.y = y;
        }
        // the bar: shown only when there is more than fits
        let scrolls = max > 1.0 && size > 0.0;
        if let Ok(mut v) = tracks.get_mut(s.track) {
            let want = if scrolls { Visibility::Inherited } else { Visibility::Hidden };
            if *v != want {
                *v = want;
            }
        }
        if let (true, Ok(mut n)) = (scrolls, thumbs.get_mut(s.thumb)) {
            let share = (size / content).clamp(0.05, 1.0);
            let (h, top) = (Val::Percent(share * 100.0), Val::Percent(y / max * (1.0 - share) * 100.0));
            if n.height != h {
                n.height = h;
            }
            if n.top != top {
                n.top = top;
            }
        }
    }
}

/// A row to scroll into view (once): the box it is in scrolls just far
/// enough that all of it shows.
#[derive(Component)]
pub struct ScrollTo;

/// Scroll each `ScrollTo` row's box to show it.
pub fn reveal(
    mut commands: Commands,
    rows: Query<(Entity, &ComputedNode, &UiGlobalTransform), With<ScrollTo>>,
    parents: Query<&ChildOf>,
    mut boxes: Query<(&ComputedNode, &UiGlobalTransform, &mut ScrollPosition), With<Scroll>>,
) {
    for (e, node, tr) in rows.iter() {
        commands.entity(e).remove::<ScrollTo>();
        let Some(b) = parents.iter_ancestors(e).find(|&a| boxes.contains(a)) else { continue };
        let Ok((bn, bt, mut pos)) = boxes.get_mut(b) else { continue };
        let k = bn.inverse_scale_factor();
        let (ry, rh) = (tr.translation.y, node.size().y);
        let (by, bh) = (bt.translation.y, bn.size().y);
        let top = (ry - rh * 0.5) - (by - bh * 0.5);
        let bottom = (ry + rh * 0.5) - (by + bh * 0.5);
        if top < 0.0 {
            pos.0.y += top * k;
        } else if bottom > 0.0 {
            pos.0.y += bottom * k;
        }
    }
}
