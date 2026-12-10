//! Parts that objects in space and ships share.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

// ---------------------------------------------------------------- models

/// A dish: a shallow paraboloid of radius `r` and depth `depth`, opening
/// up +Y, its rim at y = depth.
pub fn dish(r: f32, depth: f32) -> Mesh {
    let (rings, segs) = (8u32, 32u32);
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut nrm: Vec<[f32; 3]> = Vec::new();
    let mut uv: Vec<[f32; 2]> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    let k = depth / (r * r);
    for i in 0..=rings {
        let rr = r * i as f32 / rings as f32;
        for j in 0..=segs {
            let a = j as f32 / segs as f32 * std::f32::consts::TAU;
            let (s, c) = a.sin_cos();
            pos.push([rr * c, k * rr * rr, rr * s]);
            // the slope: d(y)/d(r) = 2 k r
            let n = Vec3::new(-2.0 * k * rr * c, 1.0, -2.0 * k * rr * s).normalize();
            nrm.push(n.into());
            uv.push([j as f32 / segs as f32, i as f32 / rings as f32]);
        }
    }
    let w = segs + 1;
    for i in 0..rings {
        for j in 0..segs {
            let a = i * w + j;
            idx.extend([a, a + w, a + 1, a + 1, a + w, a + w + 1]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nrm)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_indices(Indices::U32(idx))
}
