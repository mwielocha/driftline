//! The mouse pointer, in the UI's style: an arrow, its body the panels'
//! dark green, a bright green outline; and kept showing whenever the
//! mouse isn't steering the ship (right button held), whatever happened
//! while it was (the ship lost, a screen changed).

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use bevy::window::{CursorGrabMode, CursorIcon, CursorOptions, CustomCursor, CustomCursorImage, PrimaryWindow};

/// the picture's size, px
const SIZE: u32 = 32;

/// the arrow's outline, px (its tip, the hotspot, at the top left)
const ARROW: [(f32, f32); 7] = [(1.0, 1.0), (1.0, 20.0), (5.6, 15.6), (8.8, 23.0), (11.8, 21.8), (8.6, 14.6), (15.0, 14.6)];

/// whether `p` is inside the polygon `poly`
fn inside(poly: &[(f32, f32)], p: (f32, f32)) -> bool {
    let mut c = false;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            c = !c;
        }
    }
    c
}

/// how far `p` is from the polygon's edge, px
fn edge(poly: &[(f32, f32)], p: (f32, f32)) -> f32 {
    let mut d = f32::MAX;
    for i in 0..poly.len() {
        let (a, b) = (Vec2::from(poly[i]), Vec2::from(poly[(i + 1) % poly.len()]));
        let q = Vec2::from(p);
        let ab = b - a;
        let t = ((q - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
        d = d.min((a + ab * t - q).length());
    }
    d
}

/// The arrow: sampled four times a pixel, its edge smooth.
fn arrow() -> Image {
    let mut px = vec![0u8; (SIZE * SIZE * 4) as usize];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (mut fill, mut line) = (0.0f32, 0.0f32);
            for (sx, sy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let p = (x as f32 + sx, y as f32 + sy);
                let e = edge(&ARROW, p);
                if e < 0.9 {
                    line += 0.25;
                } else if inside(&ARROW, p) {
                    fill += 0.25;
                }
            }
            // a faint dark halo, so it reads over a bright world
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let halo = if fill + line == 0.0 && edge(&ARROW, p) < 2.0 { 0.35 } else { 0.0 };
            let (g, f, h) = ([140.0, 255.0, 166.0], [3.0, 22.0, 12.0], [0.0, 0.0, 0.0]);
            let a = line + fill * 0.9 + halo;
            if a <= 0.0 {
                continue;
            }
            let i = ((y * SIZE + x) * 4) as usize;
            for k in 0..3 {
                px[i + k] = ((g[k] * line + f[k] * fill * 0.9 + h[k] * halo) / a) as u8;
            }
            px[i + 3] = (a.min(1.0) * 255.0) as u8;
        }
    }
    Image::new(Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 }, TextureDimension::D2, px, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default())
}

/// Set the pointer.
pub fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>, window: Single<Entity, With<PrimaryWindow>>) {
    let handle = images.add(arrow());
    commands.entity(*window).insert(CursorIcon::Custom(CustomCursor::Image(CustomCursorImage { handle, hotspot: (1, 1), ..default() })));
}

/// The pointer shows (and is free) whenever the right button isn't held to
/// steer, nor the Thrusters window's stick: on every screen, after
/// anything.
pub fn keep_visible(mouse: Res<ButtonInput<MouseButton>>, stick: Res<crate::hud::Stick>, mut cursor: Single<&mut CursorOptions>) {
    if !mouse.pressed(MouseButton::Right) && !(stick.busy() && mouse.pressed(MouseButton::Left)) && (!cursor.visible || cursor.grab_mode != CursorGrabMode::None) {
        cursor.visible = true;
        cursor.grab_mode = CursorGrabMode::None;
    }
}

#[cfg(test)]
mod tests {
    /// (writes the pointer out, to look at)
    #[test]
    #[ignore]
    fn dump_arrow() {
        let img = super::arrow();
        std::fs::write(format!("{}/arrow.rgba", std::env::var("OUT").unwrap()), img.data.unwrap()).unwrap();
    }
}
