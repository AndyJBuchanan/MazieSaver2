// The hedge maze, as triangles. x east, y south, z up, in cells.

struct View {
    eye: vec4<f32>,      // w: pixels per unit at distance 1
    right: vec4<f32>,    // w: screen width
    up: vec4<f32>,       // w: screen height
    ahead: vec4<f32>,    // w: brightness, 0 to 1, for fading
    sun: vec4<f32>,
    light_right: vec4<f32>, // w: half the width the shadows cover
    light_up: vec4<f32>,    // w: seconds into the round
    middle: vec4<f32>,
    maze: vec4<f32>,     // cells across and down
}

@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var tiles: texture_2d_array<f32>;
@group(0) @binding(2) var smooth_tiles: sampler;
@group(0) @binding(3) var shade: texture_depth_2d;
@group(0) @binding(4) var shade_test: sampler_comparison;
@group(0) @binding(5) var floor_map: texture_2d<f32>;   // gap to the hedge, openness

const NEAR: f32 = 0.03;
const FAR: f32 = 90.0;

fn seen(p: vec3<f32>) -> vec4<f32> {
    let q = p - view.eye.xyz;
    let depth = dot(q, view.ahead.xyz);
    return vec4<f32>(
        dot(q, view.right.xyz) * view.eye.w * 2.0 / view.right.w,
        dot(q, view.up.xyz) * view.eye.w * 2.0 / view.up.w,
        (depth - NEAR) * FAR / (FAR - NEAR),
        depth,
    );
}

fn from_sun(p: vec3<f32>) -> vec3<f32> {
    let q = (p - view.middle.xyz) / view.light_right.w;
    return vec3<f32>(dot(q, view.light_right.xyz), dot(q, view.light_up.xyz), 0.5 - 0.5 * dot(q, view.sun.xyz));
}

fn hash2(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash2(i), hash2(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash2(i + vec2<f32>(0.0, 1.0)), hash2(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

fn fbm(p: vec2<f32>) -> f32 {
    return noise(p) * 0.5 + noise(p * 2.03 + 7.1) * 0.25 + noise(p * 4.1 + 3.7) * 0.125 + noise(p * 8.3 + 1.9) * 0.0625;
}


fn sky(dir: vec3<f32>) -> vec3<f32> {
    let up = max(dir.z, 0.0);
    var c = mix(vec3<f32>(0.62, 0.76, 0.90), vec3<f32>(0.16, 0.36, 0.72), pow(up, 0.55));
    let toward = max(dot(dir, view.sun.xyz), 0.0);
    c += vec3<f32>(1.0, 0.8, 0.5) * (0.18 * pow(toward, 8.0) + 0.5 * pow(toward, 200.0));
    if (dir.z > 0.01) {
        let q = dir.xy / (dir.z + 0.12);
        let cloud = smoothstep(0.46, 0.75, fbm(q * 1.3 + 4.0));
        c = mix(c, vec3<f32>(0.95, 0.95, 0.96) * (1.0 - 0.18 * fbm(q * 3.0)), cloud * smoothstep(0.02, 0.25, dir.z) * 0.85);
    }
    // Trees round the garden: two rows of round crowns, the far one paler.
    let round = atan2(dir.y, dir.x);
    for (var row = 0; row < 2; row++) {
        let k = select(23.0, 15.0, row == 1);
        var line = 0.0;
        for (var j = 0; j < 3; j++) {
            let x = round * k * (1.0 + 0.37 * f32(j)) + f32(row) * 5.3 + f32(j) * 2.7;
            let i = floor(x);
            let f = (x - i - 0.5) * 2.0;
            let tall = 0.6 + 0.4 * hash2(vec2<f32>(i, f32(j + row * 7)));
            line = max(line, tall * sqrt(max(1.0 - f * f * 0.85, 0.0)));
        }
        line = select(0.075, 0.040, row == 1) + 0.026 * line + 0.022 * noise(vec2<f32>(round * 6.0, f32(row))) + 0.005 * noise(vec2<f32>(round * 160.0, 5.0)) + 0.003 * noise(vec2<f32>(round * 420.0, 9.0));
        if (dir.z < line) {
            let mottle = fbm(vec2<f32>(round * 70.0, dir.z * 70.0));
            let shape = smoothstep(0.0, 1.0, dir.z / line);
            let tree = mix(vec3<f32>(0.010, 0.024, 0.010), vec3<f32>(0.060, 0.095, 0.028), clamp(mottle * 0.9 + 0.35 * shape - 0.2, 0.0, 1.0));
            c = mix(tree * 1.6, vec3<f32>(0.55, 0.68, 0.78), select(0.34, 0.14, row == 1));
        }
    }
    return c;
}

// The light of the sky on a surface facing `n`, with some thrown up from below.
fn ambient(n: vec3<f32>) -> vec3<f32> {
    return mix(vec3<f32>(0.10, 0.11, 0.07), vec3<f32>(0.40, 0.46, 0.54), 0.5 + 0.5 * n.z);
}


const SUN: vec3<f32> = vec3<f32>(3.1, 2.65, 1.95);

fn sunlight(p: vec3<f32>, n: vec3<f32>) -> f32 {
    let s = from_sun(p + n * 0.007);
    let uv = vec2<f32>(0.5 + 0.5 * s.x, 0.5 - 0.5 * s.y);
    let texel = 1.0 / vec2<f32>(textureDimensions(shade));
    var lit = 0.0;
    // Eight taps in a slanted ring, each itself smoothed.
    var offsets = array<vec2<f32>, 8>(
        vec2<f32>(0.4, 1.3), vec2<f32>(-1.3, 0.5), vec2<f32>(-0.5, -1.4), vec2<f32>(1.4, -0.4),
        vec2<f32>(2.1, 1.9), vec2<f32>(-2.0, 2.2), vec2<f32>(-2.2, -1.9), vec2<f32>(1.9, -2.2),
    );
    for (var i = 0; i < 8; i++) {
        lit += textureSampleCompareLevel(shade, shade_test, uv + offsets[i] * texel, s.z - 0.0006);
    }
    if (any(abs(s.xy) > vec2<f32>(0.99))) { return 1.0; }
    return lit / 8.0;
}

fn finish(c: vec3<f32>, p: vec3<f32>) -> vec4<f32> {
    let way = p - view.eye.xyz;
    let far = length(way);
    let haze = (1.0 - exp(-far * 0.006)) * smoothstep(-0.55, -0.05, way.z / far);
    let x = mix(c, vec3<f32>(0.55, 0.68, 0.78), haze) * 1.05;
    let y = clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(pow(y, vec3<f32>(1.0 / 2.2)) * view.ahead.w, 1.0);
}

// ---- Sky ----

struct SkyOut {
    @builtin(position) at: vec4<f32>,
    @location(0) spot: vec2<f32>,
}

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> SkyOut {
    let p = vec2<f32>(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0);
    return SkyOut(vec4<f32>(p, 1.0, 1.0), p);
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let dir = normalize(view.ahead.xyz * view.eye.w + view.right.xyz * in.spot.x * view.right.w * 0.5 + view.up.xyz * in.spot.y * view.up.w * 0.5);
    return vec4<f32>(finish(sky(dir), view.eye.xyz + dir * 0.001).rgb, 1.0);
}

// ---- Hedge body ----

struct BodyOut {
    @builtin(position) at: vec4<f32>,
    @location(0) p: vec3<f32>,
    @location(1) n: vec3<f32>,
    @location(2) info: vec2<f32>,
}

@vertex
fn vs_body(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) info: vec2<f32>) -> BodyOut {
    return BodyOut(seen(p), p, n, info);
}

@vertex
fn vs_body_shade(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) info: vec2<f32>) -> @builtin(position) vec4<f32> {
    return vec4<f32>(from_sun(p - n * 0.01), 1.0);
}

fn tile(uv: vec2<f32>, layer: i32) -> vec4<f32> {
    let s = textureSample(tiles, smooth_tiles, uv, layer);
    return vec4<f32>(s.xy * 2.0 - 1.0, s.zw);
}

@fragment
fn fs_body(in: BodyOut) -> @location(0) vec4<f32> {
    let base = normalize(in.n);
    var w = pow(abs(base), vec3<f32>(5.0));
    w /= w.x + w.y + w.z;
    let q = in.p * 2.2;
    let a = tile(vec2<f32>(q.y + 0.37, -q.z), 0);
    let b = tile(vec2<f32>(q.x, -q.z), 0);
    let c = tile(q.xy, 0);
    let lean = w.x * vec3<f32>(0.0, a.x, -a.y) + w.y * vec3<f32>(b.x, 0.0, -b.y) + w.z * vec3<f32>(c.x, c.y, 0.0);
    let height = w.x * a.z + w.y * b.z + w.z * c.z;
    let tint = w.x * a.w + w.y * b.w + w.z * c.w;
    let n = normalize(base + lean * 0.5);
    // The leaves inside are older, darker, and brown where it is thin.
    var leaf = mix(vec3<f32>(0.007, 0.021, 0.008), vec3<f32>(0.022, 0.048, 0.014), tint);
    leaf = mix(leaf, vec3<f32>(0.040, 0.028, 0.014), 0.65 * in.info.y * (1.0 - height) + 0.5 * smoothstep(0.14, 0.0, in.p.z));
    let deep = smoothstep(0.1, 0.85, height);
    let sun = sunlight(in.p, base) * mix(0.1, 1.0, deep) * max(dot(n, view.sun.xyz), 0.0);
    return finish(leaf * (SUN * sun + ambient(n) * in.info.x * mix(0.15, 1.1, deep)), in.p);
}

// ---- Plants ----

struct PlantOut {
    @builtin(position) at: vec4<f32>,
    // Kept small: the graphics chip stores this for every corner in view.
    @location(0) n: vec3<f32>,
    @location(1) info: vec4<f32>,                  // along, across, exposed, tint
    @location(2) @interpolate(flat) own: u32,      // tint, openness, spare and stuff
}

fn packed(plant: vec4<f32>, stuff: f32) -> u32 {
    return pack4x8unorm(vec4<f32>(plant.x, plant.y, plant.w, floor(stuff) / 255.0));
}

struct Placed {
    p: vec3<f32>,
    n: vec3<f32>,
}

fn placed(p: vec3<f32>, n: vec3<f32>, spot: vec4<f32>, way: vec4<f32>, size: f32) -> Placed {
    let z = way.xyz;
    let helper = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), abs(z.x) > 0.7);
    let x0 = normalize(cross(helper, z));
    let y0 = cross(z, x0);
    let x = x0 * cos(way.w) + y0 * sin(way.w);
    let y = cross(z, x);
    let k = spot.w * size;
    return Placed(spot.xyz + (x * p.x + y * p.y + z * p.z) * k, x * n.x + y * n.y + z * n.z);
}

@vertex
fn vs_plant(
    @location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) info: vec4<f32>,
    @location(3) spot: vec4<f32>, @location(4) way: vec4<f32>, @location(5) plant: vec4<f32>, @location(6) near: f32,
    @location(7) far_p: vec3<f32>, @location(8) far_n: vec3<f32>,
) -> PlantOut {
    // Further off there are fewer, each larger; one goes by shrinking away.
    let when = view.light_up.w;
    if (near < 0.0) {
        // A petal of the trail, between its times; larger from high up.
        let there = smoothstep(-near, -near + 0.5, when) * (1.0 - smoothstep(plant.z, plant.z + 0.6, when));
        let at = placed(p, n, spot, way, there * mix(1.0, 1.9, smoothstep(1.5, 12.0, view.eye.z)));
        return PlantOut(seen(at.p), at.n, vec4<f32>(info.xyz, fract(info.w)), packed(plant, info.w));
    }
    let far = max(distance(spot.xyz, view.eye.xyz), 0.01);
    let share = min(near / far, 1.0);
    let size = smoothstep(0.0, 0.12, share * 1.12 - plant.z) * pow(share, -0.4);
    // Becomes the simple shape before that takes its place.
    let plain = smoothstep(0.7, 1.3, distance(spot.xyz, view.eye.xyz));
    let at = placed(mix(p, far_p, plain), mix(n, far_n, plain), spot, way, size);
    return PlantOut(seen(at.p), at.n, vec4<f32>(info.xyz, fract(info.w)), packed(plant, info.w));
}

@vertex
fn vs_plant_shade(
    @location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) info: vec4<f32>,
    @location(3) spot: vec4<f32>, @location(4) way: vec4<f32>, @location(5) plant: vec4<f32>, @location(6) near: f32,
    @location(7) far_p: vec3<f32>, @location(8) far_n: vec3<f32>,
) -> @builtin(position) vec4<f32> {
    return vec4<f32>(from_sun(placed(p, n, spot, way, 1.0).p), 1.0);
}

@fragment
fn fs_plant(in: PlantOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    // Where this is, back from its place on the screen and its distance.
    let off = (in.at.xy - 0.5 * vec2<f32>(view.right.w, view.up.w)) / view.eye.w;
    let ray = view.ahead.xyz + off.x * view.right.xyz - off.y * view.up.xyz;
    let p = view.eye.xyz + ray / in.at.w;
    let dir = normalize(ray);
    let kept = unpack4x8unorm(in.own);
    let plant = vec3<f32>(kept.xyz);
    let stuff = u32(kept.w * 255.0 + 0.5);
    var n = normalize(in.n);
    // Both faces are seen; light the one towards the eye.
    if (dot(n, dir) > 0.0) { n = -n; }
    let t = in.info.x;
    let tint = in.info.w;
    let own = plant.x;
    var c = vec3<f32>(0.0);
    var through = 0.45;
    var gloss = 0.05;
    switch stuff {
        case 0u: {
            let k = clamp(0.80 * own + 0.45 * tint - 0.10, 0.0, 1.0);
            c = mix(vec3<f32>(0.013, 0.040, 0.012), vec3<f32>(0.078, 0.135, 0.024), k);
            // Some shoots run yellow, some blue, and a few new tips are bronze.
            c *= mix(vec3<f32>(0.82, 0.98, 1.25), vec3<f32>(1.20, 1.02, 0.75), plant.z);
            c = mix(c, vec3<f32>(0.15, 0.065, 0.025), smoothstep(0.90, 1.0, plant.z) * smoothstep(0.55, 0.85, tint) * 0.6);
            c *= 1.0 + 0.55 * smoothstep(0.16, 0.0, abs(in.info.y)) * (1.0 - t);
        }
        case 1u: { c = vec3<f32>(0.060, 0.050, 0.022); through = 0.0; }
        case 2u: {
            // Pink, deeper at the heart, paling with age.
            var heart = vec3<f32>(0.42, 0.030, 0.085);
            var rim = vec3<f32>(0.72, 0.27, 0.34);
            if (plant.z > 0.67) {
                heart = vec3<f32>(0.60, 0.27, 0.015);
                rim = vec3<f32>(0.78, 0.60, 0.13);
            } else if (plant.z > 0.33) {
                heart = vec3<f32>(0.52, 0.47, 0.27);
                rim = vec3<f32>(0.76, 0.74, 0.67);
            }
            c = mix(heart, rim, clamp(0.40 * own + 0.25 * tint + 0.55 * t * t - 0.15, 0.0, 1.0));
            c = mix(c, vec3<f32>(0.80, 0.55, 0.32), smoothstep(0.3, 0.0, t) * 0.2);
            through = 0.35;
            gloss = 0.01;
        }
        case 3u: { c = mix(vec3<f32>(0.72, 0.72, 0.68), vec3<f32>(0.75, 0.52, 0.58), smoothstep(0.75, 1.0, t) * own * 0.5); through = 0.3; gloss = 0.0; }
        case 4u: { c = vec3<f32>(0.70, 0.40, 0.025); through = 0.0; gloss = 0.0; }
        case 5u: { c = mix(vec3<f32>(0.028, 0.065, 0.012), vec3<f32>(0.115, 0.175, 0.038), clamp(0.6 * t + 0.4 * tint * own, 0.0, 1.0)); }
        default: { c = mix(vec3<f32>(0.12, 0.060, 0.022), vec3<f32>(0.19, 0.15, 0.045), own); through = 0.1; gloss = 0.0; }
    }
    let bright = in.info.z;
    let facing = dot(n, view.sun.xyz);
    // Less light finds its way in low down, which also sets the hedges apart.
    var low = 1.0;
    if (stuff <= 1u) { 
        // Only seen from above: between the hedges it would be gloomy.
        let above = smoothstep(0.9, 2.2, view.eye.z);
        low = mix(1.12, mix(0.42, 1.0, smoothstep(0.35, 0.97, p.z)), above);
    }
    let sun = sunlight(p, vec3<f32>(0.0)) * low;
    let sky_light = plant.y * mix(0.2, 1.0, bright) * 1.35 * low;
    var out = c * (SUN * sun * (max(facing, 0.0) + max(-facing, 0.0) * through * select(vec3<f32>(1.25, 1.15, 0.6), vec3<f32>(1.0), stuff == 2u || stuff == 3u)) + ambient(n) * sky_light);
    let half_way = normalize(view.sun.xyz - dir);
    out += SUN * sun * gloss * pow(max(dot(n, half_way), 0.0), 24.0);
    out += ambient(vec3<f32>(0.0, 0.0, 1.0)) * sky_light * gloss * 0.8 * pow(1.0 - max(dot(n, -dir), 0.0), 3.0);
    return finish(out, p);
}

// ---- Ground ----

struct GroundOut {
    @builtin(position) at: vec4<f32>,
    @location(0) p: vec3<f32>,
}

@vertex
fn vs_ground(@builtin(vertex_index) i: u32) -> GroundOut {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    let p = vec3<f32>(view.middle.xy + corner * 80.0, 0.0);
    return GroundOut(seen(p), p);
}

@fragment
fn fs_ground(in: GroundOut) -> @location(0) vec4<f32> {
    let p = in.p.xy;
    let up = vec3<f32>(0.0, 0.0, 1.0);
    let out = max(max(-p.x, p.x - view.maze.x), max(-p.y, p.y - view.maze.y));
    let map = textureSampleLevel(floor_map, smooth_tiles, (p + 1.0) / (view.maze.xy + 2.0), 0.0).rg;
    let inside = out < 0.95;
    let gap = select(0.5, map.r * 0.5, inside);
    let open = select(1.0, map.g, inside);
    let lawn = tile(p * 1.6, 2);
    let grit = tile(p * 2.1, 1);
    let broad = fbm(p * 1.7);
    let fine = noise(p * 19.0);
    // Stripes fade out before they are too fine to draw.
    let stripe = smoothstep(-0.15, 0.15, sin((p.x + p.y) * 3.1)) * smoothstep(40.0, 15.0, distance(in.p, view.eye.xyz));
    let grass = mix(vec3<f32>(0.020, 0.052, 0.010), vec3<f32>(0.070, 0.110, 0.026), clamp(lawn.w * 0.7 + broad * 0.35 + 0.18 * stripe, 0.0, 1.0));
    var gravel = mix(vec3<f32>(0.15, 0.115, 0.078), vec3<f32>(0.42, 0.35, 0.26), grit.w) * (0.72 + 0.5 * broad);
    // Trodden smooth and pale along the middle.
    gravel *= 0.82 + 0.3 * smoothstep(0.08, 0.3, gap);
    let soil = smoothstep(0.09, 0.0, gap + 0.07 * (fine - 0.5));
    gravel = mix(gravel, vec3<f32>(0.045, 0.034, 0.018), soil * 0.9);
    // Grass creeps in from the edges, in patches.
    let patchy = noise(p * 2.1 + 17.0);
    let creep = smoothstep(0.02, -0.02, gap - (0.02 + 0.13 * patchy) + 0.05 * (fine - 0.5));
    let is_lawn = max(smoothstep(0.42, 0.46, out + 0.06 * (noise(p * 11.0) - 0.5)), creep * 0.8 * smoothstep(0.35, 0.5, patchy));
    let c = mix(gravel, grass, is_lawn);
    let s = mix(grit, lawn, is_lawn);
    let n = normalize(up + vec3<f32>(s.xy, 0.0) * 0.6);
    let deep = mix(0.45, 1.0, smoothstep(0.0, 0.6, s.z));
    let sun = sunlight(in.p, up) * max(dot(n, view.sun.xyz), 0.0);
    return finish(c * deep * (SUN * sun + ambient(n) * open * 1.15), in.p);
}
