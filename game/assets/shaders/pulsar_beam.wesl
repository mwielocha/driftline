// A pulsar's beam: a narrow cone of light from the star, drawn on the
// cone's shell and added to what is behind it. Seen across it, it glows:
// a hot white-blue core where the line of sight crosses the axis, a
// fainter sheath round it, soft edges (nothing where the shell is seen
// edge-on); it fades out with its length (u: 0 at the star, 1 at the
// end), and pulses of light run out along it, as the beam streams off
// the star.

import bevy_pbr::render::forward_io::VertexOutput;

struct Beam {
    // its colour, w: how bright
    colour: vec4<f32>,
    // the camera's position (render space), w: time, s
    camera: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> beam: Beam;

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let v = normalize(beam.camera.xyz - in.world_position.xyz);
    let n = normalize(in.world_normal);
    // seen across the shell (the middle of the beam): 1; edge-on: 0
    let f = abs(dot(n, v));
    let core = pow(f, 8.0);
    let sheath = pow(f, 2.0) * 0.35;
    let u = in.uv.x;
    // blazing at the star, falling off fast, then a long fade out
    let fade = pow(1.0 - u, 2.0) * (0.35 + 0.65 * exp(-u * 12.0) + 4.0 * exp(-u * 400.0) + 2.0 * exp(-u * 60.0));
    // pulses running outward, and a slow shimmer
    let t = beam.camera.w;
    let pulse = 0.7 + 0.3 * sin(u * 140.0 - t * 9.0) * sin(u * 37.0 - t * 2.3);
    let hot = vec3(0.85, 0.92, 1.0);
    let colour = mix(beam.colour.rgb, hot, core * 0.7) * (core * 1.6 + sheath) * fade * pulse * beam.colour.w;
    return vec4(colour, 1.0);
}
