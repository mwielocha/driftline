//! Textures generated in code: planet surfaces and the starfield.
//! Both are equirectangular (longitude across, latitude down), for UV spheres.

use crate::galaxy::PlanetKind;
use crate::rng::{Rng, hash2};
use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

fn image(w: u32, h: u32, rgba: Vec<u8>) -> Image {
    Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// smooth 3D value noise in [0, 1)
fn noise3(seed: u64, x: f64, y: f64, z: f64) -> f64 {
    let (xi, yi, zi) = (x.floor(), y.floor(), z.floor());
    let (xf, yf, zf) = (x - xi, y - yi, z - zi);
    let s = |t: f64| t * t * (3.0 - 2.0 * t);
    let (u, v, w) = (s(xf), s(yf), s(zf));
    let h = |i: f64, j: f64, k: f64| {
        let a = hash2(seed, (i as i64 as u64).wrapping_mul(73_856_093));
        let b = hash2(a, (j as i64 as u64).wrapping_mul(19_349_663));
        let c = hash2(b, (k as i64 as u64).wrapping_mul(83_492_791));
        (c >> 11) as f64 / (1u64 << 53) as f64
    };
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let x00 = lerp(h(xi, yi, zi), h(xi + 1.0, yi, zi), u);
    let x10 = lerp(h(xi, yi + 1.0, zi), h(xi + 1.0, yi + 1.0, zi), u);
    let x01 = lerp(h(xi, yi, zi + 1.0), h(xi + 1.0, yi, zi + 1.0), u);
    let x11 = lerp(h(xi, yi + 1.0, zi + 1.0), h(xi + 1.0, yi + 1.0, zi + 1.0), u);
    lerp(lerp(x00, x10, v), lerp(x01, x11, v), w)
}

fn fbm(seed: u64, x: f64, y: f64, z: f64, octaves: u32) -> f64 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..octaves {
        sum += amp * noise3(seed.wrapping_add(o as u64), x * freq, y * freq, z * freq);
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A planet's surface. Sampled on the sphere, so there is no seam.
pub fn planet(kind: PlanetKind, seed: u64) -> Image {
    let (w, h) = (512u32, 256u32);
    let mut rng = Rng::new(seed);
    let tint = [rng.range(-0.08, 0.08), rng.range(-0.08, 0.08), rng.range(-0.08, 0.08)];
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let lat = std::f64::consts::PI * (0.5 - (y as f64 + 0.5) / h as f64);
        for x in 0..w {
            let lon = std::f64::consts::TAU * (x as f64 + 0.5) / w as f64;
            let (sx, sy, sz) = (lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin());
            let n = fbm(seed, sx * 3.0 + 10.0, sy * 3.0 + 10.0, sz * 3.0 + 10.0, 6);
            let c = match kind {
                PlanetKind::Ocean => {
                    let land = smoothstep(0.5, 0.53, n);
                    let sea = mix([0.03, 0.12, 0.35], [0.05, 0.25, 0.5], n * 1.5);
                    let ground = mix([0.18, 0.35, 0.12], [0.45, 0.4, 0.25], (n - 0.5) * 4.0);
                    let c = mix(sea, ground, land);
                    // ice caps
                    mix(c, [0.92, 0.95, 1.0], smoothstep(0.78, 0.84, sy.abs() + n * 0.15))
                }
                PlanetKind::Rocky => {
                    let base = mix([0.35, 0.28, 0.22], [0.62, 0.55, 0.45], n * 1.6 - 0.3);
                    let craters = fbm(seed ^ 0xC4, sx * 9.0, sy * 9.0, sz * 9.0, 3);
                    mix(base, [0.25, 0.22, 0.2], smoothstep(0.6, 0.7, craters) * 0.6)
                }
                PlanetKind::Ice => {
                    mix([0.62, 0.72, 0.82], [0.95, 0.97, 1.0], n * 1.8 - 0.4)
                }
                PlanetKind::Gas => {
                    // bands along latitude, disturbed by noise
                    let band = (sy * 9.0 + n * 3.0).sin() * 0.5 + 0.5;
                    let a = [0.75, 0.6, 0.42];
                    let b = [0.92, 0.85, 0.7];
                    mix(mix(a, b, band), [0.55, 0.35, 0.25], smoothstep(0.62, 0.7, n) * 0.5)
                }
            };
            for k in 0..3 {
                px.push(((c[k] + tint[k]).clamp(0.0, 1.0) * 255.0) as u8);
            }
            px.push(255);
        }
    }
    image(w, h, px)
}

/// The sky: scattered stars and a faint band of the galaxy.
pub fn starfield(seed: u64) -> Image {
    let (w, h) = (4096u32, 2048u32);
    let mut px = vec![0u8; (w * h * 4) as usize];
    for i in (3..px.len()).step_by(4) {
        px[i] = 255;
    }
    // faint galactic band (tilted)
    for y in 0..h {
        let lat = std::f64::consts::PI * (0.5 - (y as f64 + 0.5) / h as f64);
        for x in 0..w {
            let lon = std::f64::consts::TAU * (x as f64 + 0.5) / w as f64;
            let (sx, sy, sz) = (lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin());
            let tilt = sy * 0.9 + sx * 0.44;
            let n = fbm(seed, sx * 4.0, sy * 4.0, sz * 4.0, 4);
            let v = (-(tilt * tilt) / 0.02).exp() * (0.4 + n) * 14.0;
            let i = ((y * w + x) * 4) as usize;
            px[i] = v.min(255.0) as u8;
            px[i + 1] = (v * 0.95).min(255.0) as u8;
            px[i + 2] = (v * 1.1).min(255.0) as u8;
        }
    }
    let mut rng = Rng::new(seed);
    for _ in 0..9000 {
        // uniform on the sphere
        let z = rng.range(-1.0, 1.0);
        let lon = rng.range(0.0, std::f64::consts::TAU);
        let lat = z.asin();
        let x = ((lon / std::f64::consts::TAU) * w as f64) as u32 % w;
        let y = (((0.5 - lat / std::f64::consts::PI) * h as f64) as u32).min(h - 1);
        let b = rng.f64().powf(3.0) * 230.0 + 25.0;
        let tint = rng.f64();
        let c = [
            b * (0.85 + 0.15 * tint),
            b * 0.9,
            b * (1.0 - 0.15 * tint),
        ];
        let i = ((y * w + x) * 4) as usize;
        for k in 0..3 {
            px[i + k] = px[i + k].max(c[k].min(255.0) as u8);
        }
    }
    image(w, h, px)
}
