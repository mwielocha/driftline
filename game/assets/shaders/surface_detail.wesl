// Fine surface detail for planets, moons and asteroids, finer than their
// textures can hold: octaves of 3D noise on the unit sphere (found from the
// equirectangular uv), each fading out once it is smaller than a few
// pixels, so detail keeps appearing however close the camera comes. They
// shade the colour a little and bump the lighting normal, with heights in
// proportion to their size (screen-space derivatives give the slope).

import bevy_pbr::render::{
    pbr_functions::alpha_discard,
    pbr_fragment::pbr_input_from_standard_material,
};

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct SurfaceDetail {
    // x: the first octave's frequency, cycles per radius (where the texture
    // stops); y: how much it shades the colour; z: how tall the bumps are
    // (a share of each octave's wavelength); w: how much features stretch
    // along the latitude (cloud bands)
    params: vec4<f32>,
    // x: the radius, m; y: a seed
    extra: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> detail: SurfaceDetail;

fn hash3(c: vec3<i32>, seed: u32) -> f32 {
    var h = (bitcast<u32>(c.x) * 73856093u) ^ (bitcast<u32>(c.y) * 19349663u) ^ (bitcast<u32>(c.z) * 83492791u) ^ (seed * 2654435761u);
    h = (h ^ (h >> 16u)) * 0x7feb352du;
    h = (h ^ (h >> 15u)) * 0x846ca68bu;
    h = h ^ (h >> 16u);
    return f32(h) * (1.0 / 4294967295.0);
}

// smooth value noise, 0..1
fn vnoise(p: vec3<f32>, seed: u32) -> f32 {
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = mix(hash3(i, seed), hash3(i + vec3(1, 0, 0), seed), u.x);
    let b = mix(hash3(i + vec3(0, 1, 0), seed), hash3(i + vec3(1, 1, 0), seed), u.x);
    let c = mix(hash3(i + vec3(0, 0, 1), seed), hash3(i + vec3(1, 0, 1), seed), u.x);
    let d = mix(hash3(i + vec3(0, 1, 1), seed), hash3(i + vec3(1, 1, 1), seed), u.x);
    return mix(mix(a, b, u.y), mix(c, d, u.y), u.z);
}

// the finest footprint the detail is drawn for, in radii (see `foot`)
const MIN_FOOT: f32 = 2.0e-6;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    // the point on the unit sphere, as the texture maps it
    let lon = in.uv.x * 6.28318530718;
    let lat = 3.14159265359 * (0.5 - in.uv.y);
    let dir = vec3(cos(lat) * cos(lon), sin(lat), cos(lat) * sin(lon));
    let q = vec3(dir.x / detail.params.w, dir.y, dir.z / detail.params.w);
    // how much of the sphere one pixel covers, in radii. Close up (a drone
    // on an asteroid, metres off) a pixel is a few millimetres, finer
    // than 32-bit positions there can tell apart: below some 20 steps of
    // their rounding the footprint is mostly that rounding, changing from
    // frame to frame, so it is held at that, and no finer detail is drawn
    // (it would shimmer)
    let raw_foot = length(fwidth(dir));
    let foot = max(raw_foot, MIN_FOOT);

    var f = detail.params.x;
    var amp = 1.0;
    var shade = 0.0;
    var height = 0.0;
    let seed = u32(detail.extra.y);
    for (var k = 0u; k < 12u; k++) {
        let wavelength = 1.0 / f;
        // fade in over 3 to 6 pixels a cycle; none smaller
        let fade = clamp((wavelength / foot - 3.0) / 3.0, 0.0, 1.0);
        if fade <= 0.0 || f > 2.0e5 {
            break;
        }
        let n = vnoise(q * f, seed + k) - 0.5;
        shade += n * amp * fade;
        height += n * fade * wavelength;
        f *= 2.03;
        amp *= 0.72;
    }
    let base = pbr_input.material.base_color;
    pbr_input.material.base_color = vec4(base.rgb * max(1.0 + detail.params.y * shade, 0.0), base.a);

    // bump the normal: the height in metres, its slope across the screen
    let hm = height * detail.extra.x * detail.params.z;
    let p = in.world_position.xyz;
    let dpx = dpdx(p);
    let dpy = dpdy(p);
    let dhx = dpdx(hm);
    let dhy = dpdy(hm);
    let n = pbr_input.N;
    let r1 = cross(dpy, n);
    let r2 = cross(n, dpx);
    let det = dot(dpx, r1);
    // (the slopes come from the world position's change across a pixel,
    // as noisy as the footprint close up: there the bumps fade out)
    let steady = clamp((raw_foot - MIN_FOOT) / MIN_FOOT, 0.0, 1.0);
    if abs(det) > 1e-12 && steady > 0.0 {
        let grad = sign(det) * (dhx * r1 + dhy * r2);
        pbr_input.N = normalize(abs(det) * n - grad * steady);
    }

@if(PREPASS_PIPELINE) {
    let out = deferred_output(in, pbr_input);
    return out;
}
@if(!PREPASS_PIPELINE) {
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
}
