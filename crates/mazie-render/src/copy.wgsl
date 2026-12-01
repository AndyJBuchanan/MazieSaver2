// Put a kept picture on the screen, enlarging it if it is smaller. At the same
// size every pixel is copied exactly.

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var smooth_sampler: sampler;

struct Corner {
    @builtin(position) position: vec4<f32>,
    @location(0) at: vec2<f32>,
}

@vertex
fn vs_copy(@builtin(vertex_index) i: u32) -> Corner {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return Corner(vec4<f32>(p * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0), p);
}

@fragment
fn fs_copy(corner: Corner) -> @location(0) vec4<f32> {
    return textureSampleLevel(picture, smooth_sampler, corner.at, 0.0);
}
