// A planet's atmosphere, drawn on a shell a little bigger than the planet
// and added to what is behind it. For each pixel the view ray is traced
// past the planet: where it misses, the glow grows the lower it skims
// through the air (brightest just above the limb, nothing at the shell's
// edge); where it meets the planet, a thin haze thickens towards the edge
// of the disc. Lit by the star: bright on the day side, a sunset tint at
// the terminator, nothing on the night side.

import bevy_pbr::render::forward_io::VertexOutput;

struct Atmosphere {
    // the planet's centre (render space), w: its radius, m
    centre: vec4<f32>,
    // the star's position (render space), w: the shell's radius, m
    star: vec4<f32>,
    // the air's colour, w: how bright
    colour: vec4<f32>,
    // the camera's position (render space)
    camera: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> atmo: Atmosphere;

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let ro = atmo.camera.xyz;
    let c = atmo.centre.xyz;
    let r = atmo.centre.w;
    let shell = atmo.star.w;
    let oc = c - ro;
    let dist = length(oc);
    // outside the shell its near side is drawn, inside its far side: each
    // ray once
    if (dist > shell) != is_front {
        discard;
    }
    let rd = normalize(in.world_position.xyz - ro);
    let tca = dot(oc, rd);
    // how close the ray comes to the centre (ahead of the camera)
    let closest = select(dist, length(oc - rd * tca), tca > 0.0);
    let to_star = normalize(atmo.star.xyz - c);

    var glow = 0.0;
    var light = 0.0;
    if closest > r || tca < 0.0 {
        let h = clamp((closest - r) / (shell - r), 0.0, 1.0);
        glow = exp(-h * 4.0) * (1.0 - h);
        let p = select(ro, ro + rd * tca, tca > 0.0) - c;
        light = dot(normalize(p), to_star);
    } else {
        let thc = sqrt(max(r * r - closest * closest, 0.0));
        let n = normalize(ro + rd * (tca - thc) - c);
        let mu = max(dot(n, -rd), 0.0);
        glow = 0.22 * pow(1.0 - mu, 3.0) + 0.012;
        light = dot(n, to_star);
    }
    let day = smoothstep(-0.3, 0.15, light);
    // the light reddens only where it grazes in round the terminator
    let sunset = smoothstep(-0.3, -0.1, light) * (1.0 - smoothstep(-0.05, 0.12, light));
    let colour = mix(atmo.colour.rgb, vec3(1.0, 0.45, 0.15), sunset * 0.7);
    return vec4(colour * glow * day * atmo.colour.w, 0.0);
}
