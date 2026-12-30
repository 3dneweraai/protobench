
// What takes too much, over all that is solid: smoke, the glow of a pin, and
// the mark that stands for both. This goes after shader.wgsl.

struct Puff {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
    // x: which shape; y: how much of it; z: its seed.
    @location(1) @interpolate(flat) what: vec3<f32>,
}

@vertex
fn vs_puff(
    @builtin(vertex_index) index: u32,
    @location(0) middle: vec4<f32>,
    @location(1) what: vec3<f32>,
) -> Puff {
    var out: Puff;
    out.at = vec2(f32(index & 1u), f32(index >> 1u)) * 2.0 - 1.0;
    out.what = what;
    // A little toward the eye, so what it is over does not cut it.
    let toward = normalize(g.eye.xyz - middle.xyz) * min(middle.w, 3.0);
    let across = g.right.xyz * out.at.x + g.up.xyz * out.at.y;
    out.clip = g.view * vec4(middle.xyz + toward + across * middle.w, 1.0);
    return out;
}

fn scattered(at: vec2<f32>) -> f32 {
    return fract(sin(dot(at, vec2(127.1, 311.7))) * 43758.547);
}

/// Smooth, with no pattern an eye would find.
fn cloudy(at: vec2<f32>) -> f32 {
    let cell = floor(at);
    let within = at - cell;
    let ease = within * within * (3.0 - 2.0 * within);
    let low = mix(scattered(cell), scattered(cell + vec2(1.0, 0.0)), ease.x);
    let high = mix(scattered(cell + vec2(0.0, 1.0)), scattered(cell + vec2(1.0, 1.0)), ease.x);
    return mix(low, high, ease.y);
}

/// How far a point is from a triangle that points up, less than 0 inside.
fn triangle(at: vec2<f32>) -> f32 {
    let side = abs(at.x) * 0.866 + at.y * 0.5 - 0.40;
    return max(side, -at.y - 0.62);
}

@fragment
fn fs_puff(in: Puff) -> @location(0) vec4<f32> {
    let soft = fwidth(in.at.y) * 0.8 + 0.001;
    if in.what.x > 1.5 {
        // A sign: amber, with a dark edge to stand out on anything.
        let far = triangle(in.at);
        let whole = 1.0 - smoothstep(-soft, soft, far - 0.13);
        let inner = 1.0 - smoothstep(-soft, soft, far);
        let bar = max(abs(in.at.x) - 0.085, abs(in.at.y - 0.06) - 0.27);
        let point = length(in.at - vec2(0.0, -0.41)) - 0.10;
        let ink = 1.0 - smoothstep(-soft, soft, min(bar, point));
        let dark = vec3(0.13, 0.09, 0.03);
        let color = mix(dark, mix(vec3(1.0, 0.70, 0.12), dark, ink), inner);
        return vec4(color * whole, whole);
    }
    let r = length(in.at);
    if in.what.x > 0.5 {
        // Hot metal: white at its heart, and it hides what is behind it a
        // little, to be seen by day.
        let near = pow(max(1.0 - r, 0.0), 2.0) * in.what.y;
        let color = mix(vec3(1.0, 0.26, 0.05), vec3(1.0, 0.86, 0.55), smoothstep(0.35, 0.9, near));
        return vec4(color * near, near * 0.75);
    }
    let turned = in.at * 1.7 + vec2(in.what.z * 5.3, in.what.z * 2.9);
    let curls = cloudy(turned) * 0.65 + cloudy(turned * 2.3 + 7.0) * 0.35;
    let body = smoothstep(1.0, 0.15, r + (curls - 0.5) * 0.75);
    let alpha = body * in.what.y * 0.62;
    // Gray, and by day darker than the breadboard it goes over, which is white.
    let lit = 0.10 + dot(g.above.rgb, vec3(0.333)) * 0.05;
    let color = film(vec3(lit) * mix(0.55, 1.05, curls));
    return vec4(color * alpha, alpha);
}
