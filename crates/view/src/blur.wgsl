// Frosted glass: the picture, made small and soft.

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var smooth_sampler: sampler;

struct Full {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_full(@builtin(vertex_index) index: u32) -> Full {
    // One triangle that covers everything.
    let at = vec2(f32((index << 1u) & 2u), f32(index & 2u));
    var out: Full;
    out.uv = at;
    out.clip = vec4(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
    return out;
}

fn at(uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(source, smooth_sampler, uv, 0.0).rgb;
}

@fragment
fn fs_down(in: Full) -> @location(0) vec4<f32> {
    let half = 0.5 / vec2<f32>(textureDimensions(source));
    var sum = at(in.uv) * 4.0;
    sum += at(in.uv - half * 2.0) + at(in.uv + half * 2.0);
    sum += at(in.uv + vec2(half.x, -half.y) * 2.0) + at(in.uv - vec2(half.x, -half.y) * 2.0);
    return vec4(sum / 8.0, 1.0);
}

@fragment
fn fs_up(in: Full) -> @location(0) vec4<f32> {
    let half = 0.5 / vec2<f32>(textureDimensions(source));
    var sum = at(in.uv + vec2(-half.x * 2.0, 0.0)) + at(in.uv + vec2(half.x * 2.0, 0.0));
    sum += at(in.uv + vec2(0.0, -half.y * 2.0)) + at(in.uv + vec2(0.0, half.y * 2.0));
    sum += (at(in.uv + half) + at(in.uv - half)) * 2.0;
    sum += (at(in.uv + vec2(half.x, -half.y)) + at(in.uv - vec2(half.x, -half.y))) * 2.0;
    return vec4(sum / 12.0, 1.0);
}
