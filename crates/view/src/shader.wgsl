// One light from a window, the sky, and every LED that is lit.

struct Globals {
    view: mat4x4<f32>,
    light: mat4x4<f32>,
    eye: vec4<f32>,
    // The desk, and what is behind it.
    desk: vec4<f32>,
    back: vec4<f32>,
    // Where the sun is, and how strong; then the sky from above and below.
    sun: vec4<f32>,
    above: vec4<f32>,
    below: vec4<f32>,
    // Right and up of the picture, for halos.
    right: vec4<f32>,
    up: vec4<f32>,
    // x: how many lamps are in use; y: 1 when what is not in focus fades;
    // z: from which thing on there is an edge around each, or 0 for none;
    // w: 1 when the breadboard is alone, with the board on it.
    count: vec4<f32>,
    // xyz: middle; w: reach.
    lamp_at: array<vec4<f32>, 64>,
    // rgb: light now; a: how lit, from 0 to 1.
    lamp_light: array<vec4<f32>, 64>,
    // How far down each button is, four to a vector.
    pressed: array<vec4<f32>, 16>,
    // What turns around the vertical: xyz where, w how far, in radians.
    spins: array<vec4<f32>, 32>,
    // 1 for each thing in focus and -1 for each that is not drawn, four to a
    // vector.
    focus: array<vec4<f32>, 64>,
    // What too much current did to each thing, four to a vector: up to 1 for
    // how charred it is, below 0 for how much it glows, 2 when it is marked.
    harm: array<vec4<f32>, 64>,
    // The dots of each display that are dark, a bit each, row after row: ten
    // vectors a display.
    screens: array<vec4<u32>, 40>,
    // 1 for each display with the light behind it on.
    screen_lit: vec4<f32>,
    // The dots of each display that shines by itself, a bit for each that is
    // lit, row after row: 64 vectors a display.
    panels: array<vec4<u32>, 128>,
    // How bright each of them shines, from 0 to 1.
    panel_level: vec4<f32>,
    // Of each display in colours: its dots across and down, and its light.
    pictures: array<vec4<f32>, 4>,
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var decals: texture_2d<f32>;
@group(1) @binding(1) var smooth_sampler: sampler;
@group(1) @binding(2) var shadows: texture_depth_2d;
@group(1) @binding(3) var shadow_sampler: sampler_comparison;
// What is printed on parts of libraries that are not ours.
@group(1) @binding(4) var sheets: texture_2d_array<f32>;
// What each display in colours shows, from the top left of its layer.
@group(1) @binding(5) var pictures: texture_2d_array<f32>;

struct Vertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) extra: vec3<f32>,
    @location(5) item: f32,
}

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) uv: vec2<f32>,
    @location(4) @interpolate(flat) extra: vec3<f32>,
    @location(5) @interpolate(flat) item: f32,
}

fn spun(at: vec3<f32>, angle: f32) -> vec3<f32> {
    let c = cos(angle);
    let s = sin(angle);
    return vec3(at.x * c + at.z * s, at.y, at.z * c - at.x * s);
}

fn placed(v: Vertex) -> vec3<f32> {
    let item = u32(v.item);
    if item < 256u && g.focus[item / 4u][item % 4u] < -0.5 {
        // All in one point: no triangle is left.
        return vec3(0.0, -900.0, 0.0);
    }
    var at = v.position;
    if v.extra.z >= 99.5 {
        let spin = g.spins[u32(v.extra.z - 99.5)];
        at = spin.xyz + spun(at - spin.xyz, spin.w);
        // What turns may be pressed too: by which button, from 1, in 128ths.
        let held = u32(round(fract(v.extra.z) * 128.0));
        if held > 0u {
            at.y -= g.pressed[(held - 1u) / 4u][(held - 1u) % 4u];
        }
        return at;
    }
    if v.extra.z >= 0.0 {
        let n = u32(v.extra.z);
        at.y -= g.pressed[n / 4u][n % 4u];
    }
    return at;
}

@vertex
fn vs_main(v: Vertex) -> Varying {
    var out: Varying;
    out.world = placed(v);
    out.clip = g.view * vec4(out.world, 1.0);
    out.normal = v.normal;
    if v.extra.z >= 99.5 {
        out.normal = spun(v.normal, g.spins[u32(v.extra.z - 99.5)].w);
    }
    out.color = v.color;
    out.uv = v.uv;
    out.extra = v.extra;
    out.item = v.item;
    return out;
}

@vertex
fn vs_shadow(v: Vertex) -> @builtin(position) vec4<f32> {
    return g.light * vec4(placed(v), 1.0);
}

fn sunlit(world: vec3<f32>, normal: vec3<f32>) -> f32 {
    let clip = g.light * vec4(world + normal * 0.25, 1.0);
    let at = vec2(clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5);
    let step = 1.0 / f32(textureDimensions(shadows).x);
    var sum = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let offset = vec2(f32(x), f32(y)) * step * 1.3;
            sum += textureSampleCompareLevel(shadows, shadow_sampler, at + offset, clip.z - 0.0008);
        }
    }
    let inside = all(at > vec2(0.0)) && all(at < vec2(1.0));
    return select(1.0, sum / 25.0, inside);
}

const PI = 3.14159265;

/// Light coming off a surface toward the eye, from one direction.
fn reflected(color: vec3<f32>, rough: f32, metal: f32, n: vec3<f32>, v: vec3<f32>, l: vec3<f32>) -> vec3<f32> {
    let nl = max(dot(n, l), 0.0);
    let nv = max(dot(n, v), 0.001);
    let h = normalize(l + v);
    let nh = max(dot(n, h), 0.0);
    let a = rough * rough;
    let d = nh * nh * (a * a - 1.0) + 1.0;
    let spread = a * a / (PI * d * d);
    let k = (rough + 1.0) * (rough + 1.0) / 8.0;
    let hidden = 1.0 / ((nv * (1.0 - k) + k) * (nl * (1.0 - k) + k) * 4.0);
    let base = mix(vec3(0.04), color, metal);
    let edge = base + (1.0 - base) * pow(1.0 - max(dot(h, v), 0.0), 5.0);
    let diffuse = color * (1.0 - metal) / PI;
    return (diffuse + edge * spread * hidden) * nl * PI;
}

fn sky(direction: vec3<f32>) -> vec3<f32> {
    let height = smoothstep(-0.25, 0.7, direction.y);
    // A wide soft window, for metal and glass to show.
    let window = smoothstep(0.80, 0.95, dot(direction, normalize(vec3(-0.45, 0.75, -0.35))));
    return mix(g.below.rgb, g.above.rgb, height) + window * g.above.rgb * 1.6;
}

fn lamps(world: vec3<f32>, color: vec3<f32>, rough: f32, metal: f32, n: vec3<f32>, v: vec3<f32>, own: vec2<i32>) -> vec3<f32> {
    var sum = vec3(0.0);
    for (var i = 0; i < i32(g.count.x); i++) {
        let lit = g.lamp_light[i];
        if (i >= own.x && i <= own.y) || lit.a <= 0.001 {
            continue;
        }
        let to = g.lamp_at[i].xyz - world;
        let far = dot(to, to);
        let reach = g.lamp_at[i].w;
        let fall = reach * reach / (far + 6.0) * exp(-far / (reach * reach * 14.0));
        sum += reflected(color, max(rough, 0.3), metal, n, v, normalize(to)) * lit.rgb * fall * 0.16;
    }
    return sum;
}

/// From light to the values of the picture: bright light rolls off instead of
/// clipping, and the rest is encoded as sRGB.
fn film(x: vec3<f32>) -> vec3<f32> {
    let y = clamp(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14), vec3(0.0), vec3(1.0));
    return select(1.055 * pow(y, vec3(1.0 / 2.4)) - 0.055, y * 12.92, y <= vec3(0.0031308));
}

/// The glass of a display at a point of it. A display is told from print by
/// where it is in the decals: from 2 on across, two for each display. x: how
/// dark, for a dot that is on or the shadow of one that is off; y: whether the
/// light behind it is on. `wide` is how much of the glass a pixel takes.
fn glass(uv: vec2<f32>, wide: vec2<f32>) -> vec2<f32> {
    let screen = u32((uv.x - 2.0) / 2.0);
    // In dots: what is written is 95 by 17, in the middle of 107 by 25.
    let size = vec2(107.0, 25.0);
    let at = vec2(uv.x - 2.0 - f32(screen) * 2.0, uv.y) * size - vec2(6.0, 4.0);
    // A character takes 5 by 8, with one more between it and the next.
    let place = floor(at / vec2(6.0, 9.0));
    let within = at - place * vec2(6.0, 9.0);
    let is_dot = all(at >= vec2(0.0)) && all(at < vec2(95.0, 17.0)) && within.x < 5.0 && within.y < 8.0;
    // A display that is being carried has its light on and nothing on it.
    if screen >= 4u {
        return vec2(0.0, 1.0);
    }
    let lit = g.screen_lit[screen];
    if !is_dot {
        return vec2(0.0, lit);
    }
    let dot = vec2<u32>(place * vec2(5.0, 8.0) + floor(within));
    let bit = dot.x + dot.y * 80u;
    let word = g.screens[screen * 10u + bit / 128u][(bit / 32u) % 4u];
    let on = f32((word >> (bit % 32u)) & 1u);
    // Each is a square with a little room around it.
    let soft = wide * size;
    let edge = abs(fract(within) - 0.5);
    let inside = smoothstep(vec2(0.46) + soft, vec2(0.46) - soft, edge);
    return vec2(inside.x * inside.y * mix(0.05, 0.94, on), lit);
}

/// Whether one dot of a display that shines by itself is lit.
fn shines(panel: u32, dot: vec2<i32>) -> f32 {
    if any(dot < vec2(0)) || any(dot >= vec2(128, 64)) {
        return 0.0;
    }
    let bit = u32(dot.x) + u32(dot.y) * 128u;
    let word = g.panels[panel * 64u + bit / 128u][(bit / 32u) % 4u];
    return f32((word >> (bit % 32u)) & 1u);
}

/// How much a point of such a display shines. It is told from the others by
/// where it is in the decals: from 20 on across, two for each, with its dots
/// in the middle one. Looked at in nine places, for dots smaller than a pixel
/// not to flicker.
fn glow(uv: vec2<f32>, wide: vec2<f32>) -> f32 {
    let panel = u32((uv.x - 20.0) / 2.0);
    // One that is being carried shows nothing.
    if panel >= 2u {
        return 0.0;
    }
    let size = vec2(128.0, 64.0);
    let at = vec2(uv.x - 20.5 - f32(panel) * 2.0, uv.y) * size;
    let soft = wide * size;
    // From far no dot is told from the next: they fill most of the glass.
    let far = clamp(max(soft.x, soft.y) * 1.2 - 0.2, 0.0, 1.0);
    var sum = 0.0;
    for (var n = 0; n < 9; n++) {
        let aside = vec2(f32(n % 3) - 1.0, f32(n / 3) - 1.0) / 3.0;
        let here = at + aside * soft;
        let edge = abs(fract(here) - 0.5);
        let inside = smoothstep(vec2(0.47) + soft * 0.5, vec2(0.47) - soft * 0.5, edge);
        sum += shines(panel, vec2<i32>(floor(here))) * mix(inside.x * inside.y, 0.86, far);
    }
    return sum / 9.0 * (0.4 + 0.6 * g.panel_level[panel]);
}

/// What is printed at a point of something. Well below 0 across, it is on a
/// sheet of its own: the first from -2 to -1, the next from -3 to -2. At the
/// edge of a thing a point may be a little outside of it, and so a little below
/// 0. The glass of a display has no print.
fn printed(uv: vec2<f32>) -> vec4<f32> {
    let is_other = uv.x < -0.5;
    let is_ours = !is_other && uv.x < 2.0;
    let ours = textureSample(decals, smooth_sampler, select(vec2(0.999), uv, is_ours));
    let sheet = floor(uv.x);
    let at = vec2(uv.x - sheet, uv.y);
    // Read as ours is: told how far it is between two points, some drivers blur
    // what they would not by themselves. A label is never on two sheets.
    let other = textureSample(sheets, smooth_sampler, at, i32(max(-2.0 - sheet, 0.0)));
    return select(ours, other, is_other);
}

/// The light that comes through a display in colours at a point of it. From
/// close each dot is a square; from far what a pixel takes of them is one
/// color.
fn colored(uv: vec2<f32>, wide: vec2<f32>) -> vec3<f32> {
    // Rounded down by itself: some drivers pick the layer of a texture before
    // the rest of an integer is cut, and half the glass would be of the next.
    let picture = i32(floor((uv.x - 30.0) / 2.0));
    if picture >= 4 {
        return vec3(0.0);
    }
    let size = g.pictures[picture].xy;
    let level = g.pictures[picture].z;
    if level <= 0.0 || size.x < 1.0 {
        return vec3(0.0);
    }
    let at = vec2(uv.x - 30.5 - f32(picture) * 2.0, uv.y) * size;
    let span = wide * size;
    let blend = clamp(span, vec2(0.001), vec2(1.0));
    let whole = vec2<f32>(textureDimensions(pictures));
    var sum = vec3(0.0);
    for (var n = 0; n < 9; n++) {
        let here = at + vec2(f32(n % 3) - 1.0, f32(n / 3) - 1.0) / 3.0 * span;
        // Between the middles of two dots, and sharp at the edge of them.
        let first = floor(here - 0.5);
        let part = clamp((here - 0.5 - first - 0.5) / blend + 0.5, vec2(0.0), vec2(1.0));
        let middle = clamp(first + 0.5 + part, vec2(0.5), size - 0.5);
        sum += textureSampleLevel(pictures, smooth_sampler, middle / whole, picture, 0.0).rgb;
    }
    return sum / 9.0 * level * 1.5;
}

@fragment
fn fs_main(in: Varying) -> @location(0) vec4<f32> {
    let is_picture = in.uv.x >= 30.0;
    let is_panel = in.uv.x >= 20.0;
    let is_glass = in.uv.x >= 2.0;
    let wide = fwidth(in.uv);
    let print = printed(in.uv);
    if print.a < 0.5 {
        // A hole through the board.
        discard;
    }
    let item = u32(in.item);
    var harm = 0.0;
    if item < 256u {
        harm = g.harm[item / 4u][item % 4u];
    }
    // Soot, less of it on metal.
    let soot = select(0.0, harm, harm > 0.0 && harm <= 1.0) * (1.0 - in.extra.x * 0.7);
    let color = mix(in.color.rgb * print.rgb, vec3(0.012, 0.010, 0.009), soot * 0.98);
    let rough = mix(in.color.a, 0.92, soot);
    let metal = in.extra.x * (1.0 - soot);
    // Its own lamps, from the first to the last: none when the first is -1.
    let first = i32(floor(in.extra.y));
    let own = vec2(first, select(-2, first + i32(round(fract(in.extra.y) * 16.0)), first >= 0));
    let n = normalize(in.normal);
    let v = normalize(g.eye.xyz - in.world);

    // Less sky reaches down between things.
    let open = mix(0.55, 1.0, smoothstep(0.0, 12.0, in.world.y));
    let up = n.y * 0.5 + 0.5;
    var light = color * (1.0 - metal) * mix(g.below.rgb, g.above.rgb, up) * open;
    let base = mix(vec3(0.04), color, metal);
    let edge = base + (max(vec3(1.0 - rough), base) - base) * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    light += edge * mix(sky(reflect(-v, n)), g.above.rgb * 0.6, rough) * open;
    light += reflected(color, rough, metal, n, v, g.sun.xyz) * g.sun.w * sunlit(in.world, n);
    light += lamps(in.world, color, rough, metal, n, v, own);
    if own.x >= 0 {
        var lit = vec4(0.0);
        for (var i = own.x; i <= own.y; i++) {
            let one = g.lamp_light[i];
            lit = vec4(lit.rgb + one.rgb, max(lit.a, one.a));
        }
        // Brightest at its heart, and never flat.
        let heart = 0.55 + 0.75 * pow(max(dot(n, v), 0.0), 1.5);
        light += (lit.rgb * 1.15 + vec3(0.03) * lit.a) * heart * lit.a;
        // Colored plastic lets some light through even when it is off.
        light += color * g.above.rgb * 0.35 * (1.0 - lit.a);
    }
    if is_picture {
        light += colored(in.uv, wide);
    } else if is_panel {
        // Each dot is a light of its own, a little blue.
        light += vec3(0.78, 0.92, 1.0) * 2.4 * glow(in.uv, wide);
    } else if is_glass {
        let dots = glass(in.uv, wide);
        // The light behind it comes through, and a dot lets little through.
        light = mix(light, light * 0.35 + vec3(0.36, 0.56, 0.03), dots.y);
        light = mix(light, light * vec3(0.03, 0.04, 0.07), dots.x);
    }
    // Hot enough to give light of its own, more of it where it faces the eye.
    light += vec3(2.6, 0.42, 0.05) * max(-harm, 0.0) * (0.35 + 0.65 * max(dot(n, v), 0.0));
    var shown = film(light);
    if g.count.z > 0.0 && in.item >= g.count.z && in.item < 999.0 {
        // The sides of a wire fall away from the eye: a dark line along it.
        shown *= mix(0.32, 1.0, smoothstep(0.42, 0.68, n.y));
    }
    if harm > 1.5 {
        shown = mix(shown, vec3(1.0, 0.62, 0.08) * (0.45 + 0.55 * dot(shown, vec3(0.3, 0.59, 0.11))), 0.72);
    }
    if g.count.y > 0.0 && item < 256u && g.focus[item / 4u][item % 4u] < 0.5 {
        // Still there, only far from what matters now.
        let gray = vec3(dot(shown, vec3(0.3, 0.59, 0.11)));
        shown = mix(mix(shown, gray, 0.75), g.back.rgb, 0.66);
    }
    return vec4(shown, 1.0);
}

struct Desk {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
}

@vertex
fn vs_desk(@builtin(vertex_index) index: u32) -> Desk {
    let corner = vec2(f32(index & 1u), f32(index >> 1u)) * 2.0 - 1.0;
    var out: Desk;
    out.world = vec3(84.0 + corner.x * 1500.0, 0.0, 28.0 + corner.y * 1500.0);
    out.clip = g.view * vec4(out.world, 1.0);
    return out;
}

@fragment
fn fs_desk(in: Desk) -> @location(0) vec4<f32> {
    let n = vec3(0.0, 1.0, 0.0);
    let v = normalize(g.eye.xyz - in.world);
    let away = in.world.xz - vec2(84.0, 28.0);

    // A cutting mat: a line every centimeter, a stronger one every five.
    let wide = fwidth(in.world.xz);
    let small = abs(fract(in.world.xz / 10.0 + 0.5) - 0.5) * 10.0;
    let large = abs(fract(in.world.xz / 50.0 + 0.5) - 0.5) * 50.0;
    let thin = max(1.0 - small.x / (wide.x * 1.1 + 0.05), 1.0 - small.y / (wide.y * 1.1 + 0.05));
    let strong = max(1.0 - large.x / (wide.x * 1.3 + 0.08), 1.0 - large.y / (wide.y * 1.3 + 0.08));
    let lines = clamp(max(thin * 0.5, strong), 0.0, 1.0) * g.desk.a;
    let color = mix(g.desk.rgb, g.above.rgb, lines);

    // Darker where things stand close to it.
    let near_board = max(max(g.count.w - in.world.x, in.world.x - 68.6), abs(in.world.z - 26.6) - 26.6);
    // Only a thing drawn by itself has no desk, and this does not run for it.
    let near_bread = max(abs(in.world.x - 125.75) - 41.75, abs(in.world.z - 26.65) - 27.25);
    let contact = min(smoothstep(-3.0, 9.0, near_board) * 0.35 + 0.65, smoothstep(-1.0, 8.0, near_bread) * 0.5 + 0.5);

    var light = color * mix(g.below.rgb, g.above.rgb, 0.95) * contact;
    light += color * g.sun.w * g.sun.y * sunlit(in.world, n);
    light += lamps(in.world, color, 0.75, 0.0, n, v, vec2(-1, -2));
    let fade = smoothstep(90.0, 420.0, length(away * vec2(0.8, 1.0)));
    return vec4(mix(film(light), g.back.rgb, fade), 1.0);
}

struct Halo {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) light: vec4<f32>,
}

@vertex
fn vs_halo(@builtin(vertex_index) index: u32, @builtin(instance_index) lamp: u32) -> Halo {
    var out: Halo;
    out.at = vec2(f32(index & 1u), f32(index >> 1u)) * 2.0 - 1.0;
    out.light = g.lamp_light[lamp];
    let size = g.lamp_at[lamp].w * 1.5;
    // A little toward the eye, so the lamp does not cut its own halo.
    let middle = g.lamp_at[lamp].xyz;
    let toward = normalize(g.eye.xyz - middle) * g.lamp_at[lamp].w * 0.3;
    let world = middle + toward + (g.right.xyz * out.at.x + g.up.xyz * out.at.y) * size;
    out.clip = g.view * vec4(world, 1.0);
    return out;
}

@fragment
fn fs_halo(in: Halo) -> @location(0) vec4<f32> {
    let r = length(in.at);
    let soft = pow(max(1.0 - r, 0.0), 2.6);
    return vec4(in.light.rgb * in.light.a * soft * 0.38, 0.0);
}
