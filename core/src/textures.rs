//! Textures generated in code: planet surfaces and the starfield.
//! Both are equirectangular (longitude across, latitude down), for UV spheres.

use crate::galaxy::Look;
use crate::rng::{Rng, hash2};
use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// planet texture size (equirectangular, 2:1)
#[cfg(test)]
const PLANET_W: u32 = 2048;
#[cfg(test)]
const PLANET_H: u32 = 1024;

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

fn srgb_to_linear(c: u8) -> f32 {
    let c = c as f32 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn linear_to_srgb(c: f32) -> u8 {
    let c = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// An image with a full mipmap chain (2x2 averages, in linear light), and
/// trilinear, anisotropic filtering that wraps around in longitude: without
/// mipmaps a detailed texture shimmers when seen small or edge on.
pub fn image_with_mips(w: u32, h: u32, rgba: Vec<u8>) -> Image {
    let lut: Vec<f32> = (0..=255u8).map(srgb_to_linear).collect();
    let mut data = rgba.clone();
    let mut level = rgba;
    let (mut lw, mut lh) = (w, h);
    let mut levels = 1;
    while lw > 1 || lh > 1 {
        let (nw, nh) = ((lw / 2).max(1), (lh / 2).max(1));
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let mut sum = 0.0;
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let sx = (x * 2 + dx).min(lw - 1);
                        let sy = (y * 2 + dy).min(lh - 1);
                        let v = level[((sy * lw + sx) * 4 + c) as usize];
                        sum += if c == 3 { v as f32 / 255.0 } else { lut[v as usize] };
                    }
                    let avg = sum * 0.25;
                    next[((y * nw + x) * 4 + c) as usize] =
                        if c == 3 { (avg * 255.0 + 0.5) as u8 } else { linear_to_srgb(avg) };
                }
            }
        }
        data.extend_from_slice(&next);
        level = next;
        lw = nw;
        lh = nh;
        levels += 1;
    }
    let mut img = image(w, h, vec![0; (w * h * 4) as usize]);
    img.data = Some(data);
    img.texture_descriptor.mip_level_count = levels;
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..Default::default()
    });
    img
}

/// Solar cells for station arrays: a tile of 4 x 4 dark blue cells with
/// thin bright gaps, repeating both ways.
pub fn solar_cells() -> Image {
    const N: u32 = 64;
    let mut px = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let (cx, cy) = (x % 16, y % 16);
            let gap = cx == 0 || cy == 0;
            let h = (hash2((x / 16) as u64, (y / 16) as u64) % 1000) as f32 / 1000.0;
            let shade = 1.0 - 0.25 * ((cx + cy) as f32 / 30.0) + 0.1 * h;
            let c = if gap {
                [120, 112, 92]
            } else {
                [(14.0 * shade) as u8, (22.0 * shade) as u8, (60.0 * shade) as u8]
            };
            let i = ((y * N + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    let mut img = image_with_mips(N, N, px);
    if let ImageSampler::Descriptor(d) = &mut img.sampler {
        d.address_mode_v = ImageAddressMode::Repeat;
    }
    img
}

/// Corrugated container sides: grey ribs (tinted by the material's
/// colour), a darker frame round the edge and a little grime.
pub fn container_ribs() -> Image {
    const N: u32 = 64;
    let mut px = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let rib = 0.82 + 0.18 * ((x as f32 / N as f32) * 12.0 * std::f32::consts::TAU).sin().abs();
            let edge = x < 3 || y < 3 || x >= N - 3 || y >= N - 3;
            let grime = 0.92 + 0.08 * (hash2(x as u64 / 4, y as u64 / 4) % 100) as f32 / 100.0;
            let v = if edge { 0.55 } else { rib * grime };
            let c = (v * 235.0) as u8;
            let i = ((y * N + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[c, c, c, 255]);
        }
    }
    image_with_mips(N, N, px)
}

/// Battle damage on a hull, to lay over it (512 px, its own alpha), of
/// three kinds: a scorch (soot blown out from a blast, black at its heart,
/// brown and fading at its edge, a faint heat tint), scratches (gouges
/// with bright bare metal in them, dark at their edges), and a breach
/// (a torn hole, black inside, its plating peeled back in bright jagged
/// petals, soot all round). `seed` makes each its own.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Wound {
    Scorch,
    Scratches,
    Breach,
}

pub fn wound(kind: Wound, seed: u64) -> Image {
    const N: usize = 512;
    let mut px = vec![0u8; N * N * 4];
    let mut rng = Rng::new(seed ^ 0xDA3A_6E);
    // gouges for the scratches: (start, direction, length, width)
    let gouges: Vec<(f32, f32, f32, f32, f32, f32)> = (0..rng.int(5, 9))
        .map(|_| {
            let a = rng.range(0.0, std::f64::consts::TAU) as f32;
            (rng.range(-0.6, 0.6) as f32, rng.range(-0.6, 0.6) as f32, a.cos(), a.sin(), rng.range(0.3, 0.9) as f32, rng.range(0.006, 0.02) as f32)
        })
        .collect();
    // the breach: off the middle a little, squashed, turned
    let off = (rng.range(-0.08, 0.08) as f32, rng.range(-0.08, 0.08) as f32);
    let turn = rng.range(0.0, std::f64::consts::TAU) as f32;
    let spin = (turn.cos(), turn.sin());
    let squash = rng.range(1.0, 1.7) as f32;
    for y in 0..N {
        for x in 0..N {
            let (u, v) = ((x as f32 + 0.5) / N as f32 * 2.0 - 1.0, (y as f32 + 0.5) / N as f32 * 2.0 - 1.0);
            let r = (u * u + v * v).sqrt();
            let n = fbm(seed, u as f64 * 3.0, v as f64 * 3.0, 0.5, 5) as f32;
            let fine = fbm(seed ^ 0x77, u as f64 * 14.0, v as f64 * 14.0, 1.5, 3) as f32;
            // (colour, linear, and how opaque)
            let (c, alpha): ([f32; 3], f32) = match kind {
                Wound::Scorch => {
                    let edge = 0.7 + 0.25 * n;
                    let k = (1.0 - (r / edge)).clamp(0.0, 1.0);
                    let soot = k.powf(0.45);
                    let heat = (1.0 - ((r / edge) - 0.45).abs() * 4.0).clamp(0.0, 1.0) * 0.25;
                    let c = [0.02 + 0.05 * (1.0 - soot) + 0.03 * heat, 0.015 + 0.03 * (1.0 - soot) + 0.01 * heat, 0.01 + 0.02 * (1.0 - soot) + 0.05 * heat];
                    (c, (soot * 1.15 * (0.8 + 0.2 * fine)).clamp(0.0, 0.97))
                }
                Wound::Scratches => {
                    let mut best = 0.0f32;
                    let mut edge = 0.0f32;
                    for &(sx, sy, dx, dy, len, w) in &gouges {
                        let (px_, py) = (u - sx, v - sy);
                        let along = px_ * dx + py * dy;
                        if along < 0.0 || along > len {
                            continue;
                        }
                        let across = (px_ * -dy + py * dx).abs();
                        // (narrowing to its ends, a little ragged)
                        let ww = w * (1.0 - (along / len - 0.5).abs() * 1.6).max(0.15) * (1.0 + 0.5 * fine);
                        if across < ww {
                            best = best.max(1.0 - across / ww);
                        } else if across < ww * 2.2 {
                            edge = edge.max(1.0 - (across - ww) / (ww * 1.2));
                        }
                    }
                    if best > 0.0 {
                        let b = 0.55 + 0.35 * best;
                        ([b, b, b * 1.02], 0.95)
                    } else {
                        ([0.03, 0.03, 0.03], edge * 0.7)
                    }
                }
                Wound::Breach => {
                    // a small hole, torn ragged: squashed and turned its
                    // own way, its edge pushed in and out by noise round
                    // it (sampled on a circle, so it closes up seamlessly),
                    // jagged shards of bent metal standing out from it at
                    // odd places, soot blown out round it all
                    let (bu, bv) = (u - off.0, v - off.1);
                    let (bu, bv) = (bu * spin.0 - bv * spin.1, bu * spin.1 + bv * spin.0);
                    let (bu, bv) = (bu, bv * squash);
                    let r = (bu * bu + bv * bv).sqrt();
                    let a = bv.atan2(bu);
                    let ring = |f: f64, k: u64| fbm(seed ^ k, a.cos() as f64 * f + 7.0, a.sin() as f64 * f + 3.0, 0.5, 4) as f32;
                    let hole = 0.1 + 0.11 * (ring(1.3, 0x40) - 0.3).max(0.0) + 0.03 * ring(5.0, 0x41);
                    // (shards: the high spots of a sharper noise round it)
                    let shard = ((ring(3.2, 0x42) - 0.42) * 3.5).clamp(0.0, 1.0).powf(1.5);
                    let lip = hole + 0.03 + 0.2 * shard + 0.03 * fine;
                    if r < hole {
                        ([0.004, 0.004, 0.005], 1.0)
                    } else if r < lip {
                        // (bent metal: bright where it catches the light,
                        // streaked outward, scorched at its tip)
                        let t = (r - hole) / (lip - hole);
                        let streak = 0.5 + 0.5 * (a * 23.0 + fine * 6.0).sin();
                        let b = (0.22 + 0.5 * (1.0 - t) * streak) * (1.0 - 0.5 * t);
                        ([b, b * 0.97, b * 0.94], 1.0)
                    } else {
                        let edge = lip + 0.12 + 0.25 * n;
                        let k = (1.0 - (r - lip) / (edge - lip)).clamp(0.0, 1.0);
                        ([0.02, 0.016, 0.012], (k.powf(0.9) * (0.75 + 0.25 * fine)).clamp(0.0, 0.92))
                    }
                }
            };
            let i = (y * N + x) * 4;
            // (clear at its very edge: turned on the hull, what lies past
            // the picture takes its edge's pixels)
            let alpha = if x < 2 || y < 2 || x >= N - 2 || y >= N - 2 { 0.0 } else { alpha };
            px[i..i + 4].copy_from_slice(&[linear_to_srgb(c[0]), linear_to_srgb(c[1]), linear_to_srgb(c[2]), (alpha.clamp(0.0, 1.0) * 255.0) as u8]);
        }
    }
    let mut img = image_with_mips(N as u32, N as u32, px);
    if let ImageSampler::Descriptor(d) = &mut img.sampler {
        d.address_mode_u = ImageAddressMode::ClampToEdge;
    }
    img
}

/// A docking port's hatch, seen face on, the disc filling the square:
/// round its edge a dark red-brown band and a light rim; inside that a
/// band of red and white stripes slanting across it, broken on the right
/// by plain grey panels with latches on them, small latches and labels
/// round it; a dark groove; and the centre plate, light, a ring scored in
/// it and a small chequered mark under the middle. A little grime.
pub fn hatch() -> Image {
    const N: u32 = 512;
    let mut px = vec![0u8; (N * N * 4) as usize];
    let lin = |c: [f32; 3]| [linear_to_srgb(c[0]), linear_to_srgb(c[1]), linear_to_srgb(c[2])];
    let (red, white, grey, rim, band, dark, plate) = ([0.42f32, 0.035, 0.025], [0.72, 0.72, 0.7], [0.55, 0.56, 0.57], [0.62, 0.62, 0.6], [0.12, 0.035, 0.025], [0.05, 0.05, 0.055], [0.66, 0.66, 0.64]);
    for y in 0..N {
        for x in 0..N {
            let (u, v) = ((x as f32 + 0.5) / N as f32 * 2.0 - 1.0, (y as f32 + 0.5) / N as f32 * 2.0 - 1.0);
            let r = (u * u + v * v).sqrt();
            let a = v.atan2(u);
            let mut c = if r > 1.0 {
                continue;
            } else if r > 0.92 {
                band
            } else if r > 0.88 {
                rim
            } else if r > 0.86 {
                dark
            } else if r > 0.47 {
                // (panels on the right instead of stripes, with their seams)
                if a.abs() < 0.75 {
                    let seam = (a * 3.0).fract().abs() < 0.04 || (r - 0.66).abs() < 0.006;
                    if seam { dark } else { grey }
                } else {
                    let s = ((u + v) * 4.2).rem_euclid(1.0);
                    if s < 0.5 { red } else { white }
                }
            } else if r > 0.44 {
                dark
            } else {
                let ring = (r - 0.32).abs() < 0.006 || (r - 0.12).abs() < 0.004;
                if ring { dark } else { plate }
            };
            // latches round the band, small dark blocks; a chequered mark
            for k in 0..10 {
                let la = k as f32 / 10.0 * std::f32::consts::TAU + 0.3;
                let (lx, ly) = (la.cos() * 0.82, la.sin() * 0.82);
                if (u - lx).abs() < 0.03 && (v - ly).abs() < 0.03 {
                    c = dark;
                }
            }
            if (u - 0.0).abs() < 0.045 && (v - 0.24).abs() < 0.045 {
                let chk = (((u + 0.045) / 0.03) as i32 + ((v - 0.195) / 0.03) as i32) % 2 == 0;
                c = if chk { dark } else { white };
            }
            let grime = 0.9 + 0.1 * (hash2(x as u64 / 3, y as u64 / 3) % 100) as f32 / 100.0;
            let c = lin([c[0] * grime, c[1] * grime, c[2] * grime]);
            let i = ((y * N + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    image_with_mips(N, N, px)
}

/// Hull plating: light panels with darker seams in a staggered pattern,
/// rivet lines and a little wear, to be tinted by the paint colour. One
/// tile is 4 x 4 m (see the hull UVs).
pub fn hull_plates() -> Image {
    const N: u32 = 256;
    let mut px = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            // panels 64 px (1 m) tall, 128 px wide, every other row shifted
            let row = y / 64;
            let xs = (x + if row % 2 == 1 { 64 } else { 0 }) % N;
            let seam = y % 64 < 2 || xs % 128 < 2;
            let rivet = (y % 64 == 5 || y % 64 == 58) && xs % 8 == 4;
            let panel = hash2((xs / 128) as u64 + 17, row as u64) % 100;
            let wear = (hash2(x as u64 / 3, y as u64 / 3) % 100) as f32 / 100.0;
            let mut v = 0.86 + 0.08 * panel as f32 / 100.0 - 0.05 * wear;
            if seam {
                v = 0.45;
            } else if rivet {
                v -= 0.18;
            }
            let c = linear_to_srgb(v * v);
            let i = ((y * N + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[c, c, c, 255]);
        }
    }
    let mut img = image_with_mips(N, N, px);
    if let ImageSampler::Descriptor(d) = &mut img.sampler {
        d.address_mode_v = ImageAddressMode::Repeat;
    }
    img
}

/// A shipping container's side: trapezoidal corrugations across it (u
/// runs along the container), darker strips top and bottom where the rails
/// are, a little grime, and an identification plate near one end.
pub fn container_side() -> Image {
    const W: u32 = 512;
    const H: u32 = 128;
    let mut px = vec![0u8; (W * H * 4) as usize];
    for y in 0..H {
        for x in 0..W {
            // 36 ribs along the length
            let p = (x as f32 * 36.0 / W as f32).fract();
            let rib = match p {
                p if p < 0.36 => 0.97,
                p if p < 0.46 => 0.72,
                p if p < 0.82 => 0.86,
                _ => 0.66,
            };
            let edge = y < 6 || y >= H - 6;
            let grime = 0.94 + 0.06 * (hash2(x as u64 / 5, y as u64 / 7) % 100) as f32 / 100.0;
            let plate = (x as f32 / W as f32 - 0.08).abs() < 0.025 && (y as f32 / H as f32 - 0.5).abs() < 0.1;
            let v = if edge { 0.55 } else if plate { 0.45 } else { rib * grime };
            let c = linear_to_srgb(v * v * 0.9);
            let i = ((y * W + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[c, c, c, 255]);
        }
    }
    image_with_mips(W, H, px)
}

/// A container's doors: two leaves with narrow vertical corrugations, the
/// seam between them, hinges on the outer edges and a frame round them.
pub fn container_doors() -> Image {
    const N: u32 = 128;
    let mut px = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let frame = x < 4 || y < 4 || x >= N - 4 || y >= N - 4;
            let seam = (x as i32 - N as i32 / 2).abs() < 2;
            let hinge = (x < 9 || x >= N - 9) && [20u32, 50, 78, 106].iter().any(|h| y.abs_diff(*h) < 4);
            let p = (x as f32 / 8.0).fract();
            let rib = if p < 0.5 { 0.92 } else { 0.78 };
            let v = if frame { 0.5 } else if seam { 0.35 } else if hinge { 0.45 } else { rib };
            let c = linear_to_srgb(v * v * 0.9);
            let i = ((y * N + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[c, c, c, 255]);
        }
    }
    image_with_mips(N, N, px)
}

/// A soft round glow: bright in the middle, falling smoothly to nothing
/// at the edge, for additive sprites.
pub fn glow() -> Image {
    const N: u32 = 128;
    let mut px = vec![0u8; (N * N * 4) as usize];
    for y in 0..N {
        for x in 0..N {
            let dx = (x as f32 + 0.5) / N as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / N as f32 * 2.0 - 1.0;
            let r = (dx * dx + dy * dy).sqrt().min(1.0);
            let v = (-(r / 0.38).powi(2)).exp() * 0.85 + (1.0 - r).powi(3) * 0.15;
            let c = linear_to_srgb(v);
            let i = ((y * N + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[c, c, c, 255]);
        }
    }
    image_with_mips(N, N, px)
}

/// Fill a w x h RGBA image row by row, the rows spread over all cores.
fn par_rows(w: u32, h: u32, row: impl Fn(u32, &mut [u8]) + Sync) -> Vec<u8> {
    let mut px = vec![0u8; (w * h * 4) as usize];
    // all but two cores: textures made in the background leave the game
    // room to run
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(2).max(1);
    let rows_per = (h as usize).div_ceil(threads);
    std::thread::scope(|s| {
        for (i, chunk) in px.chunks_mut(rows_per * w as usize * 4).enumerate() {
            let row = &row;
            s.spawn(move || {
                for (j, line) in chunk.chunks_mut(w as usize * 4).enumerate() {
                    row((i * rows_per + j) as u32, line);
                }
            });
        }
    });
    px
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

/// fractal noise, about 0..1, for shapes elsewhere
pub fn fractal(seed: u64, x: f64, y: f64, z: f64, octaves: u32) -> f64 {
    fbm(seed, x, y, z, octaves)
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
/// How finely a surface is computed: noise octaves for a texture `w`
/// texels round, and for the finest texture it will get, `full`. The
/// octaves a coarse texture leaves out count at their average, so a quick
/// low-resolution texture has the same coastlines and craters as the
/// detailed one that replaces it.
#[derive(Clone, Copy)]
struct Lod {
    extra: i32,
    full: i32,
}

impl Lod {
    fn new(w: u32, full_w: u32) -> Self {
        let l = |w: u32| (w as f64 / 2048.0).log2().round() as i32;
        Lod { extra: l(w), full: l(full_w).max(l(w)) }
    }

    /// fractal noise with `base` octaves at 2048 texels round
    fn fbm(self, seed: u64, x: f64, y: f64, z: f64, base: i32) -> f64 {
        let oct = (base + self.extra).max(1) as u32;
        let full = (base + self.full).max(oct as i32) as u32;
        fbm_lod(seed, x, y, z, oct, full)
    }
}

fn fbm_lod(seed: u64, x: f64, y: f64, z: f64, octaves: u32, full: u32) -> f64 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..full {
        sum += if o < octaves { amp * noise3(seed.wrapping_add(o as u64), x * freq, y * freq, z * freq) } else { amp * 0.5 };
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

/// The colour and the height (for relief; 0 to about 1) of a world's
/// surface at the point (sx, sy, sz) on the unit sphere.
fn shade(look: Look, seed: u64, hue: f64, sx: f64, sy: f64, sz: f64, lod: Lod) -> ([f64; 3], f64) {
    let n = lod.fbm(seed, sx * 3.0 + 10.0, sy * 3.0 + 10.0, sz * 3.0 + 10.0, 9);
    // fine grain on top of everything: rock, dunes, ripples
    let grain = lod.fbm(seed ^ 0x6A1, sx * 60.0, sy * 60.0, sz * 60.0, 3) - 0.5;
    // crater floors: sharp-edged for the colour, and a gentler bowl for
    // the height (a cliff in the height map turns into a light-catching
    // blotch)
    let craters = || {
        let big = lod.fbm(seed ^ 0xC4, sx * 9.0, sy * 9.0, sz * 9.0, 5);
        let small = lod.fbm(seed ^ 0xC5, sx * 40.0, sy * 40.0, sz * 40.0, 3);
        (
            smoothstep(0.6, 0.7, big),
            smoothstep(0.64, 0.7, small),
            smoothstep(0.52, 0.78, big) + smoothstep(0.58, 0.76, small) * 0.4,
        )
    };
    match look {
        Look::Terran => {
            let land = smoothstep(0.5, 0.515, n);
            let sea = mix([0.03, 0.12, 0.35], [0.05, 0.25, 0.5], n * 1.5);
            let height = (n - 0.5) * 4.0;
            let ground = mix([0.18, 0.35, 0.12], [0.45, 0.4, 0.25], height + grain * 0.6);
            // mountains: lighter rock, snow on the highest
            let ground = mix(ground, [0.55, 0.5, 0.45], smoothstep(0.66, 0.74, n));
            let ground = mix(ground, [0.95, 0.96, 0.98], smoothstep(0.76, 0.8, n));
            // shallow water near the coast
            let sea = mix(sea, [0.1, 0.4, 0.55], smoothstep(0.46, 0.5, n) * 0.6);
            let c = mix(sea, ground, land);
            // ice caps
            let c = mix(c, [0.92, 0.95, 1.0], smoothstep(0.78, 0.84, sy.abs() + n * 0.15));
            (c, ((n - 0.5).max(0.0) * 3.0 + grain * 0.15) * land)
        }
        Look::Barren | Look::Rock => {
            let (lo, hi) = if hue < 0.5 { ([0.35, 0.28, 0.22], [0.62, 0.55, 0.45]) } else { ([0.3, 0.3, 0.3], [0.58, 0.57, 0.55]) };
            let base = mix(lo, hi, n * 1.6 - 0.3 + grain);
            let (big, small, bowls) = craters();
            let c = mix(base, [0.25, 0.22, 0.2], big * 0.6);
            let c = mix(c, [0.28, 0.24, 0.21], small * 0.4);
            (c, n * 1.2 + grain * 0.2 - bowls * 0.4)
        }
        Look::Desert => {
            // dunes in long waves, dry seabeds darker, salt pans
            let wave = (sx * 80.0 + sz * 30.0 + n * 25.0).sin() * 0.5 + 0.5;
            let (lo, hi) = if hue < 0.5 { ([0.62, 0.42, 0.24], [0.86, 0.68, 0.45]) } else { ([0.55, 0.3, 0.2], [0.8, 0.52, 0.34]) };
            let c = mix(lo, hi, n * 1.5 - 0.25 + wave * 0.12 + grain * 0.5);
            let basin = smoothstep(0.38, 0.32, n);
            let c = mix(c, [0.4, 0.28, 0.2], basin * 0.6);
            let c = mix(c, [0.9, 0.88, 0.82], smoothstep(0.7, 0.75, n) * 0.5);
            (c, n * 1.2 + wave * 0.08 + grain * 0.3 - basin * 0.2)
        }
        Look::Lava => {
            // black crust, the cracks glowing (the glow texture lights them)
            let cracks = (lod.fbm(seed ^ 0x1A7A, sx * 8.0, sy * 8.0, sz * 8.0, 6) - 0.5).abs();
            let crust = mix([0.06, 0.05, 0.05], [0.22, 0.18, 0.16], n * 1.4 - 0.2 + grain);
            let hot = 1.0 - smoothstep(0.0, 0.03, cracks);
            (mix(crust, [0.9, 0.35, 0.05], hot), n * 0.8 + grain * 0.5 - hot * 0.4)
        }
        Look::Toxic => {
            // thick cloud in soft bands, swirled
            let swirl = lod.fbm(seed ^ 0x70C, sx * 6.0, sy * 14.0, sz * 6.0, 5) - 0.5;
            let band = (sy * 6.0 + n * 2.5 + swirl * 1.5).sin() * 0.5 + 0.5;
            let (a, b) = if hue < 0.5 { ([0.78, 0.66, 0.38], [0.92, 0.86, 0.6]) } else { ([0.7, 0.55, 0.35], [0.88, 0.76, 0.52]) };
            (mix(a, b, band * 0.8 + grain * 0.2), 0.0)
        }
        Look::Carbonaceous => {
            // near black (it reflects some five per cent of the light),
            // a faint brown, with paler streaks of clay
            let base = mix([0.07, 0.065, 0.06], [0.16, 0.14, 0.12], n * 1.6 - 0.3 + grain);
            let streak = smoothstep(0.62, 0.7, lod.fbm(seed ^ 0xC1A7, sx * 9.0, sy * 9.0, sz * 9.0, 4));
            let (big, small, bowls) = craters();
            let c = mix(base, [0.22, 0.19, 0.16], streak * 0.5);
            let c = mix(c, [0.04, 0.04, 0.04], big * 0.5 + small * 0.3);
            (c, n * 1.2 + grain * 0.2 - bowls * 0.4)
        }
        Look::Metallic => {
            // grey metal, bright where fresh, pitted and scarred
            let base = mix([0.42, 0.43, 0.46], [0.78, 0.79, 0.82], n * 1.6 - 0.3 + grain * 0.6);
            let (big, small, bowls) = craters();
            let c = mix(base, [0.3, 0.3, 0.32], big * 0.5);
            let c = mix(c, [0.55, 0.5, 0.42], small * 0.25);
            (c, n * 1.0 + grain * 0.15 - bowls * 0.35)
        }
        Look::Ice => {
            let c = mix([0.62, 0.72, 0.82], [0.95, 0.97, 1.0], n * 1.8 - 0.4 + grain * 0.5);
            // cracks
            let cracks = (lod.fbm(seed ^ 0x1CE, sx * 14.0, sy * 14.0, sz * 14.0, 4) - 0.5).abs();
            let groove = 1.0 - smoothstep(0.0, 0.015, cracks);
            (mix(c, [0.45, 0.55, 0.68], groove * 0.7), n * 0.6 + grain * 0.2 - groove * 0.3)
        }
        Look::Jovian | Look::Saturnian | Look::IceGiant => {
            // bands along latitude, disturbed by noise, with swirls at the
            // band edges
            let swirl = lod.fbm(seed ^ 0x5A, sx * 12.0, sy * 30.0, sz * 12.0, 4) - 0.5;
            let (freq, wobble) = match look {
                Look::Jovian => (9.0, 0.8),
                Look::Saturnian => (14.0, 0.4),
                _ => (5.0, 0.3),
            };
            let band = (sy * freq + n * 3.0 + swirl * wobble).sin() * 0.5 + 0.5;
            let (a, b, storm) = match look {
                Look::Jovian => ([0.75, 0.6, 0.42], [0.92, 0.85, 0.7], [0.62, 0.3, 0.2]),
                Look::Saturnian => ([0.82, 0.72, 0.52], [0.93, 0.88, 0.72], [0.8, 0.7, 0.5]),
                _ if hue < 0.5 => ([0.35, 0.6, 0.78], [0.55, 0.78, 0.9], [0.2, 0.35, 0.7]),
                _ => ([0.45, 0.72, 0.75], [0.62, 0.86, 0.85], [0.3, 0.55, 0.65]),
            };
            let k = if look == Look::IceGiant { 0.5 } else { 1.0 };
            let c = mix(a, b, 0.5 + (band - 0.5) * k);
            // a big storm or two
            let spot = lod.fbm(seed ^ 0x57, sx * 2.0, sy * 5.0, sz * 2.0, 3);
            (mix(c, storm, smoothstep(0.68, 0.74, spot) * 0.7 + smoothstep(0.62, 0.7, n) * 0.3 * k), 0.0)
        }
    }
}

/// does this look have relief worth a normal map?
fn has_relief(look: Look) -> bool {
    !matches!(look, Look::Toxic | Look::Jovian | Look::Saturnian | Look::IceGiant)
}

/// A world's textures: its colours, its relief as a normal map (half the
/// size; none for cloud tops), and a lava world's glow.
pub struct Surface {
    pub albedo: Image,
    pub normal: Option<Image>,
    pub glow: Option<Image>,
}

/// A world's surface for its look, `w` texels round the equator, matching
/// the finer one of `full_w` texels it will be replaced with.
pub fn surface(look: Look, seed: u64, w: u32, full_w: u32) -> Surface {
    let lod = Lod::new(w, full_w);
    let h = w / 2;
    let mut rng = Rng::new(seed);
    let tint = [rng.range(-0.08, 0.08), rng.range(-0.08, 0.08), rng.range(-0.08, 0.08)];
    // each world's own colours, within its look
    let hue = rng.f64();
    let dir = |x: u32, y: u32, w: u32, h: u32| {
        let lat = std::f64::consts::PI * (0.5 - (y as f64 + 0.5) / h as f64);
        let lon = std::f64::consts::TAU * (x as f64 + 0.5) / w as f64;
        (lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin())
    };
    // asteroids are dark rock, barely tinted
    let (dark, tint_k) = match look {
        Look::Rock => (0.55, 0.25),
        Look::Carbonaceous | Look::Metallic => (1.0, 0.15),
        _ => (1.0, 1.0),
    };
    let px = par_rows(w, h, |y, line| {
        for x in 0..w {
            let (sx, sy, sz) = dir(x, y, w, h);
            let (c, _) = shade(look, seed, hue, sx, sy, sz, lod);
            for k in 0..3 {
                line[(x * 4) as usize + k] = ((c[k] * dark + tint[k] * tint_k).clamp(0.0, 1.0) * 255.0) as u8;
            }
            line[(x * 4 + 3) as usize] = 255;
        }
    });
    let albedo = image_with_mips(w, h, px);

    let normal = has_relief(look).then(|| {
        // heights at half the size, then their slopes
        let (nw, nh) = ((w / 2).max(64), (h / 2).max(32));
        let hl = Lod::new(nw, full_w / 2);
        let heights: Vec<f64> = {
            let rows = par_rows(nw, nh, |y, line| {
                for x in 0..nw {
                    let (sx, sy, sz) = dir(x, y, nw, nh);
                    let (_, hgt) = shade(look, seed, hue, sx, sy, sz, hl);
                    line[(x * 4) as usize..(x * 4 + 4) as usize].copy_from_slice(&(hgt as f32).to_le_bytes());
                }
            });
            rows.chunks(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64).collect()
        };
        // how tall the relief is, as a share of the radius for a height
        // change of 1, and from it the slope a height step across one
        // texel makes (a texel is 2 pi / nw radii wide at the equator)
        let relief = match look {
            Look::Rock | Look::Carbonaceous | Look::Metallic => 0.05,
            Look::Barren => 0.012,
            Look::Lava => 0.008,
            _ => 0.005,
        };
        let strength = relief * nw as f64 / std::f64::consts::TAU;
        let at = |x: i64, y: i64| {
            let x = x.rem_euclid(nw as i64) as u32;
            let y = y.clamp(0, nh as i64 - 1) as u32;
            heights[(y * nw + x) as usize]
        };
        let px = par_rows(nw, nh, |y, line| {
            let yi = y as i64;
            // texels shrink towards the poles in longitude
            let lat = std::f64::consts::PI * (0.5 - (y as f64 + 0.5) / nh as f64);
            let squeeze = lat.cos().max(0.05);
            for x in 0..nw {
                let xi = x as i64;
                let dx = (at(xi + 1, yi) - at(xi - 1, yi)) * 0.5 / squeeze;
                // image rows run down; the normal map's y runs up
                let dy = (at(xi, yi - 1) - at(xi, yi + 1)) * 0.5;
                let n = bevy::math::DVec3::new(-dx * strength, -dy * strength, 1.0).normalize();
                let enc = |v: f64| ((v * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                line[(x * 4) as usize] = enc(n.x);
                line[(x * 4 + 1) as usize] = enc(n.y);
                line[(x * 4 + 2) as usize] = enc(n.z);
                line[(x * 4 + 3) as usize] = 255;
            }
        });
        linear_with_mips(nw, nh, px)
    });

    let glow = (look == Look::Lava).then(|| {
        let px = par_rows(w, h, |y, line| {
            for x in 0..w {
                let (sx, sy, sz) = dir(x, y, w, h);
                let cracks = (lod.fbm(seed ^ 0x1A7A, sx * 8.0, sy * 8.0, sz * 8.0, 6) - 0.5).abs();
                let hot = 1.0 - smoothstep(0.0, 0.03, cracks);
                let c = [hot, 0.35 * hot * hot, 0.05 * hot * hot];
                for k in 0..3 {
                    line[(x * 4) as usize + k] = (c[k].clamp(0.0, 1.0) * 255.0) as u8;
                }
                line[(x * 4 + 3) as usize] = 255;
            }
        });
        image_with_mips(w, h, px)
    });
    Surface { albedo, normal, glow }
}

/// A linear (not sRGB) image with mipmaps, for normal maps: the mips
/// average the vectors and make them unit length again.
fn linear_with_mips(w: u32, h: u32, rgba: Vec<u8>) -> Image {
    let mut img = image_with_mips(w, h, rgba.clone());
    // redo the chain without the sRGB curve
    let mut data = rgba.clone();
    let mut level = rgba;
    let (mut lw, mut lh) = (w, h);
    while lw > 1 || lh > 1 {
        let (nw, nh) = ((lw / 2).max(1), (lh / 2).max(1));
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let mut v = [0.0f64; 3];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let sx = (x * 2 + dx).min(lw - 1);
                    let sy = (y * 2 + dy).min(lh - 1);
                    for (c, vc) in v.iter_mut().enumerate() {
                        *vc += level[((sy * lw + sx) * 4) as usize + c] as f64 / 255.0 * 2.0 - 1.0;
                    }
                }
                let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
                let i = ((y * nw + x) * 4) as usize;
                for c in 0..3 {
                    next[i + c] = ((v[c] / len * 0.5 + 0.5) * 255.0 + 0.5) as u8;
                }
                next[i + 3] = 255;
            }
        }
        data.extend_from_slice(&next);
        level = next;
        lw = nw;
        lh = nh;
    }
    img.data = Some(data);
    img.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    img
}

/// A planet's rings, across them (u: inner edge to outer), with gaps and
/// ringlets; alpha is how dense they are.
pub fn rings(seed: u64, tint: [f32; 3]) -> Image {
    let (w, h) = (1024u32, 4u32);
    let mut rng = Rng::new(seed);
    // a few gaps of their own width
    let gaps: Vec<(f64, f64)> = (0..rng.int(1, 3)).map(|_| (rng.range(0.25, 0.85), rng.range(0.008, 0.04))).collect();
    let mut px = vec![0u8; (w * h * 4) as usize];
    for x in 0..w {
        let u = (x as f64 + 0.5) / w as f64;
        let fine = fbm(seed, u * 60.0, 0.5, 0.5, 4);
        let broad = fbm(seed ^ 0xB0, u * 8.0, 0.5, 0.5, 3);
        let mut a = (0.25 + broad * 0.9) * (0.6 + fine * 0.8);
        // soft edges
        a *= smoothstep(0.0, 0.05, u) * smoothstep(1.0, 0.93, u);
        for &(g, gw) in &gaps {
            a *= smoothstep(0.0, 1.0, ((u - g).abs() / gw).min(1.0));
        }
        let shade = 0.75 + fine * 0.4;
        let c = [tint[0] as f64 * shade, tint[1] as f64 * shade, tint[2] as f64 * shade];
        for y in 0..h {
            let i = ((y * w + x) * 4) as usize;
            for k in 0..3 {
                px[i + k] = (c[k].clamp(0.0, 1.0) * 255.0) as u8;
            }
            px[i + 3] = (a.clamp(0.0, 0.95) * 255.0) as u8;
        }
    }
    let mut img = image(w, h, px);
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::Repeat,
        ..Default::default()
    });
    img
}

/// A white triangle pointing up, anti-aliased, for UI arrows (tinted).
pub fn triangle() -> Image {
    let n = 64u32;
    let mut px = vec![0u8; (n * n * 4) as usize];
    // apex at the top centre, base along the bottom
    let (ax, ay) = (n as f32 * 0.5, 4.0);
    let (bx, by) = (4.0, n as f32 - 6.0);
    let (cx, cy) = (n as f32 - 4.0, n as f32 - 6.0);
    // signed distance to an edge, positive inside
    let edge = |x0: f32, y0: f32, x1: f32, y1: f32, x: f32, y: f32| {
        let (dx, dy) = (x1 - x0, y1 - y0);
        ((x - x0) * dy - (y - y0) * dx) / (dx * dx + dy * dy).sqrt()
    };
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // corners in this order, the inside is on the positive side
            let d = edge(ax, ay, bx, by, fx, fy)
                .min(edge(bx, by, cx, cy, fx, fy))
                .min(edge(cx, cy, ax, ay, fx, fy));
            let a = (d + 0.5).clamp(0.0, 1.0);
            let i = ((y * n + x) * 4) as usize;
            px[i] = 255;
            px[i + 1] = 255;
            px[i + 2] = 255;
            px[i + 3] = (a * 255.0) as u8;
        }
    }
    let mut img = image(n, n, px);
    // UI images are laid out from the main world copy, so keep it
    img.asset_usage = RenderAssetUsages::default();
    img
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes one texture of each planet kind to target/planet_*.ppm, to
    /// look at: `cargo test planet_textures -- --ignored`
    #[test]
    #[ignore]
    fn planet_textures() {
        for (look, name) in [
            (Look::Terran, "terran"),
            (Look::Barren, "barren"),
            (Look::Desert, "desert"),
            (Look::Lava, "lava"),
            (Look::Toxic, "toxic"),
            (Look::Ice, "ice"),
            (Look::Jovian, "jovian"),
            (Look::Saturnian, "saturnian"),
            (Look::IceGiant, "icegiant"),
        ] {
            let img = surface(look, 7, PLANET_W, PLANET_W).albedo;
            let data = img.data.as_ref().unwrap();
            let mut out = format!("P6 {PLANET_W} {PLANET_H} 255\n").into_bytes();
            for p in data[..(PLANET_W * PLANET_H * 4) as usize].chunks(4) {
                out.extend_from_slice(&p[..3]);
            }
            std::fs::write(format!("target/planet_{name}.ppm"), out).unwrap();
        }
    }
}
