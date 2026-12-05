// The jump drive's view: a gravitational lens at the middle of the screen.
//
// A point mass bends light so that a pixel at angle theta from the lens
// shows what lies at beta = theta - thetaE^2 / theta (thetaE: the Einstein
// radius). Outside the ring the sky is pushed outwards and stretched round
// it; inside, beta turns negative and the sky behind appears mirrored
// across the middle; close in, the event horizon is black, edged by a
// bright photon ring. `zoom` then draws everything in towards the middle,
// and `flash` whites it out at the moment of the jump. `twist` winds the
// view round the middle, more the closer in (like the frame dragging of a
// spinning black hole), so the sky swirls in.

// what Bevy's fullscreen vertex shader hands on
struct FullscreenVertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@group(0) @binding(0) var screen_texture: texture_2d<f32>;
@group(0) @binding(1) var screen_sampler: sampler;

struct JumpLens {
    strength: f32,
    zoom: f32,
    flash: f32,
    aspect: f32,
    // how far space is wound round the middle (frame dragging), rad
    twist: f32,
}
@group(0) @binding(2) var<uniform> lens: JumpLens;

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let uv = in.uv;
    if lens.strength <= 0.0001 && lens.flash <= 0.0001 && lens.zoom <= 1.0001 && abs(lens.twist) <= 0.0001 {
        return textureSample(screen_texture, screen_sampler, uv);
    }
    // from the middle, in units of the screen's height
    let scale = vec2<f32>(lens.aspect, 1.0);
    let d = (uv - vec2<f32>(0.5)) * scale;
    let r = max(length(d), 1e-5);
    let te = 0.3 * lens.strength;
    // where the light came from (negative: the other side of the lens)
    let beta = r - te * te / r;
    let src = d / r * beta * lens.zoom;
    // streaks: average along a spiral in to the middle, longer as space
    // falls in, so the stars smear round and towards the point
    let streak = 0.35 * lens.strength;
    var col = vec3<f32>(0.0);
    var hits = 0.0;
    for (var i = 0; i < 12; i = i + 1) {
        let f = f32(i) / 11.0;
        let k = 1.0 + streak * f;
        // wound round more the closer in; each tap a little further round
        let a = lens.twist * (0.12 / (r + 0.12)) * (1.0 + 0.25 * f);
        let c = cos(a);
        let sn = sin(a);
        let p = src * k;
        let q = vec2<f32>(p.x * c - p.y * sn, p.x * sn + p.y * c);
        // the picture mirrored at its edges, so drawing it in leaves no
        // empty border
        let m = q / scale + vec2<f32>(0.5);
        let suv = vec2<f32>(1.0) - abs(vec2<f32>(1.0) - fract(m * 0.5) * 2.0);
        col = col + textureSample(screen_texture, screen_sampler, suv).rgb;
        hits = hits + 1.0;
    }
    col = col / hits;
    // light bunched up near the ring comes out brighter
    col = col * clamp(1.0 + 0.5 * te * te / (r * r), 1.0, 3.0);
    // the event horizon, and a thin photon ring round it
    let horizon = te * 0.62;
    col = col * smoothstep(horizon * 0.95, horizon * 1.03, r);
    let width = 0.002 + 0.004 * lens.strength;
    let ring = exp(-pow((r - horizon * 1.05) / width, 2.0)) * lens.strength;
    col = col + vec3<f32>(0.75, 0.85, 1.0) * ring * 0.8;
    // the jump itself: a white-out
    col = mix(col, vec3<f32>(40.0, 42.0, 45.0), clamp(lens.flash, 0.0, 1.0));
    return vec4<f32>(col, 1.0);
}
