// One full-screen triangle. Each pixel looks up its cell in a texture, so draw
// cost depends on the screen size, not on the size of the maze.

struct View {
    origin: vec2<f32>,      // top left of the maze, in pixels
    cell_px: f32,
    wall: f32,              // wall thickness as a fraction of a cell
    wall_colour: vec4<f32>,
    floor_colour: vec4<f32>,
    visited_colour: vec4<f32>,
    dead_colour: vec4<f32>,
    path_colour: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;
// Bits 0-3: open left, right, top, bottom. Bits 4-5: solver state.
@group(0) @binding(1) var cells: texture_2d<u32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn state_colour(state: u32) -> vec4<f32> {
    switch state {
        case 1u: { return view.visited_colour; }
        case 2u: { return view.dead_colour; }
        case 3u: { return view.path_colour; }
        default: { return view.floor_colour; }
    }
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(cells));
    let p = (pos.xy - view.origin) / view.cell_px;
    let c = vec2<i32>(floor(p));
    if (any(c < vec2<i32>(0)) || any(c >= size)) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let value = textureLoad(cells, c, 0).r;
    let f = fract(p);
    let state = value >> 4u;

    // Which third of the cell is this pixel in: -1, 0 or 1 on each axis.
    let side = vec2<i32>(step(vec2<f32>(1.0 - view.wall), f)) - vec2<i32>(step(f, vec2<f32>(view.wall)));

    if (side.x == 0 && side.y == 0) {
        return state_colour(state);
    }
    if (side.x != 0 && side.y != 0) {
        return view.wall_colour;
    }

    var bit = 0u;
    if (side.x < 0) { bit = 1u; } else if (side.x > 0) { bit = 2u; }
    else if (side.y < 0) { bit = 4u; } else { bit = 8u; }
    if ((value & bit) == 0u) {
        return view.wall_colour;
    }

    // An open side takes the solver colour only if the neighbour was reached too.
    let n = c + side;
    if (any(n < vec2<i32>(0)) || any(n >= size) || (textureLoad(cells, n, 0).r >> 4u) == 0u) {
        return view.floor_colour;
    }
    return state_colour(state);
}
