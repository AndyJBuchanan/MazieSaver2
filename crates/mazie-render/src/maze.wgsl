// One full-screen triangle. Each pixel looks up its cell in a texture, so draw
// cost depends on the screen size, not on the size of the maze.
//
// Kept apart so that later views and 3D can reuse them:
//   camera  - screen pixel to a point in the maze
//   shapes  - point in a cell and its open sides to a distance (no colour)
//   shading - distance and solver state to a colour

struct View {
    origin: vec2<f32>,      // screen position of the maze's top left, in pixels
    cell_px: f32,           // pixels per cell; need not be a whole number
    inset: f32,             // half a wall's thickness, in cells (walls, lines)
    style: vec4<f32>,       // x: tile type, y: the head's solver state,
                            // z: side the head makes for (0 none)
    head: vec4<f32>,        // cell x, cell y, side entered (0 none), progress
    wall: vec4<f32>,
    floor_colour: vec4<f32>,
    visited: vec4<f32>,
    dead: vec4<f32>,
    path: vec4<f32>,
    idle: vec4<f32>,        // unvisited pipes and neon lines
    near: vec4<f32>,        // build colour at the entrance
    far: vec4<f32>,         // and at the cell farthest from it
    lens: vec4<f32>,        // 3D: screen width and height, focal length in
                            // pixels, wall height in cells
    eye: vec4<f32>,         // 3D: point looked at in cells, sine and cosine of
                            // the tilt
    turn: vec4<f32>,        // 3D: sine and cosine of the turn
}

@group(0) @binding(0) var<uniform> view: View;
// Bits 0-3: open left, right, top, bottom. Bits 4-5: solver state.
// Bit 6: reached by the build. The second channel is then its distance shade.
@group(0) @binding(1) var cells: texture_2d<u32>;

const LEFT: u32 = 1u;
const RIGHT: u32 = 2u;
const TOP: u32 = 4u;
const BOTTOM: u32 = 8u;

const STATE: u32 = 48u;
const REACHED: u32 = 64u;
const MARKS: u32 = STATE | REACHED;

const WALLS: u32 = 0u;
const LINES: u32 = 1u;
const PIPES: u32 = 2u;
const NEON: u32 = 3u;
const CAVES: u32 = 4u;

// Pipe proportions from the web version, which drew on a 640 unit tile, but with
// bigger collars so that they still show on small cells.
const PIPE: f32 = 0.28125;          // half width of a pipe
const COLLAR: f32 = 0.39;           // half width of a collar
const COLLAR_DEPTH: f32 = 0.125;    // depth of the half collar at each opening
const END_DEPTH: f32 = 0.1406;      // depth of a dead end's collar
const CAVE: f32 = 0.36;             // half width of a cave passage

struct Shape {
    d: f32,         // signed distance to the edge in cells, negative inside
    across: f32,    // 0 on the centre line, 1 at the edge
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

// How much of this pixel is inside an edge at distance d.
fn cover(d: f32) -> f32 {
    return clamp(0.5 - d * view.cell_px, 0.0, 1.0);
}

fn box_distance(p: vec2<f32>, half_size: vec2<f32>) -> f32 {
    let q = abs(p) - half_size;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
}

// ---- Shapes. q is measured from the middle of the cell, -0.5 to 0.5. ----

// Square passages: a centre square and an arm to each open side. Arms run past
// the cell edge so that there is no seam between neighbours.
fn square_shape(q: vec2<f32>, open: u32, half_width: f32) -> Shape {
    let h = vec2<f32>(half_width);
    var d = box_distance(q, h);
    let along_x = vec2<f32>(0.5, half_width);
    let along_y = vec2<f32>(half_width, 0.5);
    if ((open & LEFT) != 0u) { d = min(d, box_distance(q + vec2<f32>(0.5, 0.0), along_x)); }
    if ((open & RIGHT) != 0u) { d = min(d, box_distance(q - vec2<f32>(0.5, 0.0), along_x)); }
    if ((open & TOP) != 0u) { d = min(d, box_distance(q + vec2<f32>(0.0, 0.5), along_y)); }
    if ((open & BOTTOM) != 0u) { d = min(d, box_distance(q - vec2<f32>(0.0, 0.5), along_y)); }
    return Shape(d, 0.0);
}

// Distances to the centre lines: x for the horizontal one, y for the vertical.
// A large number where there is no such line.
fn centre_lines(q: vec2<f32>, open: u32) -> vec2<f32> {
    var out = vec2<f32>(10.0);
    if ((open & (LEFT | RIGHT)) != 0u) {
        let lo = select(0.0, -1.0, (open & LEFT) != 0u);
        let hi = select(0.0, 1.0, (open & RIGHT) != 0u);
        out.x = length(vec2<f32>(q.x - clamp(q.x, lo, hi), q.y));
    }
    if ((open & (TOP | BOTTOM)) != 0u) {
        let lo = select(0.0, -1.0, (open & TOP) != 0u);
        let hi = select(0.0, 1.0, (open & BOTTOM) != 0u);
        out.y = length(vec2<f32>(q.x, q.y - clamp(q.y, lo, hi)));
    }
    return out;
}

// Rounded passages, with the inside of each turn filled in a little.
fn cave_shape(q: vec2<f32>, open: u32) -> Shape {
    let line = centre_lines(q, open);
    let k = 0.1;
    let h = max(k - abs(line.x - line.y), 0.0) / k;
    let d = min(line.x, line.y) - h * h * k * 0.25 - CAVE;
    return Shape(d, clamp(1.0 + d / CAVE, 0.0, 1.0));
}

fn neon_shape(q: vec2<f32>, open: u32) -> Shape {
    let line = centre_lines(q, open);
    let s = min(line.x, line.y);
    return Shape(s, clamp(s / 0.5, 0.0, 1.0));
}

fn add_part(shape: Shape, d: f32, across: f32) -> Shape {
    var out = shape;
    if (d <= 0.0) { out.across = min(out.across, across); }
    out.d = min(out.d, d);
    return out;
}

// A collar across the pipe running towards `side`. `along` increases towards
// that side, `off` is the distance from the pipe's centre line.
fn add_collar(shape: Shape, along: f32, off: f32, lo: f32, hi: f32) -> Shape {
    let ends = max(lo - along, along - hi);
    let amount = cover(ends) * step(off, COLLAR);
    var out = shape;
    out.across = mix(out.across, min(off / COLLAR, 1.0), amount);
    out.d = min(out.d, max(ends, off - COLLAR));
    return out;
}

fn add_collars(shape: Shape, along: f32, off: f32, dead_end: bool) -> Shape {
    // The upper limit is past the cell edge: the neighbour carries it on.
    var out = add_collar(shape, along, off, 0.5 - COLLAR_DEPTH, 1.0);
    if (dead_end) {
        out = add_collar(out, along, off, -END_DEPTH, 0.0);
    }
    return out;
}

// The web version's pipes.
fn pipe_shape(q: vec2<f32>, open: u32) -> Shape {
    var shape = Shape(10.0, 1.0);
    let horizontal = open & (LEFT | RIGHT);
    let vertical = open & (TOP | BOTTOM);
    let a = abs(q);

    if (countOneBits(horizontal) == 1u && countOneBits(vertical) == 1u) {
        // A bend: two short stubs and a quarter disc about the inner corner.
        let way = vec2<f32>(select(1.0, -1.0, horizontal == LEFT), select(1.0, -1.0, vertical == TOP));
        let t = q * way;    // now positive towards both open sides
        if (t.x > PIPE) { shape = add_part(shape, a.y - PIPE, a.y / PIPE); }
        if (t.y > PIPE) { shape = add_part(shape, a.x - PIPE, a.x / PIPE); }
        if (t.x <= PIPE && t.y <= PIPE) {
            let r = length(t - vec2<f32>(PIPE));
            shape = add_part(shape, r - 2.0 * PIPE, min(abs(r - PIPE) / PIPE, 1.0));
        }
    } else {
        if (horizontal != 0u) {
            let lo = select(0.0, -1.0, (open & LEFT) != 0u);
            let hi = select(0.0, 1.0, (open & RIGHT) != 0u);
            let d = max(max(lo - q.x, q.x - hi), a.y - PIPE);
            shape = add_part(shape, d, a.y / PIPE);
        }
        if (vertical != 0u) {
            let lo = select(0.0, -1.0, (open & TOP) != 0u);
            let hi = select(0.0, 1.0, (open & BOTTOM) != 0u);
            let d = max(max(lo - q.y, q.y - hi), a.x - PIPE);
            shape = add_part(shape, d, a.x / PIPE);
        }
    }

    let dead_end = countOneBits(open) == 1u;
    if ((open & LEFT) != 0u) { shape = add_collars(shape, -q.x, a.y, dead_end); }
    if ((open & RIGHT) != 0u) { shape = add_collars(shape, q.x, a.y, dead_end); }
    if ((open & TOP) != 0u) { shape = add_collars(shape, -q.y, a.x, dead_end); }
    if ((open & BOTTOM) != 0u) { shape = add_collars(shape, q.y, a.x, dead_end); }
    return shape;
}

// ---- Solver state ----

fn inside(c: vec2<i32>) -> bool {
    return all(c >= vec2<i32>(0)) && all(c < vec2<i32>(textureDimensions(cells)));
}

fn is_head(c: vec2<i32>) -> bool {
    return view.head.z > 0.0 && all(c == vec2<i32>(view.head.xy));
}

// The solver's head fills its cell from the side it entered. Sides are numbered
// left, right, top, bottom from 1.
fn head_covers(f: vec2<f32>) -> bool {
    let entry = u32(view.head.z);
    let leave = u32(view.style.z);
    // Turning a corner: the front pivots about the inside corner, from the edge
    // entered round to the edge it makes for.
    if (leave != 0u && (entry <= 2u) != (leave <= 2u)) {
        let across = select(leave, entry, entry <= 2u);
        let down = select(entry, leave, entry <= 2u);
        let corner = vec2<f32>(select(0.0, 1.0, across == 2u), select(0.0, 1.0, down == 4u));
        let d = abs(f - corner);
        let turned = select(atan2(d.y, d.x), atan2(d.x, d.y), entry <= 2u);
        return turned / 1.5707963 <= view.head.w;
    }
    var along = f.x;
    switch entry {
        case 2u: { along = 1.0 - f.x; }
        case 3u: { along = f.y; }
        case 4u: { along = 1.0 - f.y; }
        default: {}
    }
    return along <= view.head.w;
}

fn state_colour(state: u32, unvisited: vec3<f32>) -> vec3<f32> {
    switch state {
        case 1u: { return view.visited.rgb; }
        case 2u: { return view.dead.rgb; }
        case 3u: { return view.path.rgb; }
        default: { return unvisited; }
    }
}

// A cell's colour before the solver gets to it: reached cells are shaded by
// their distance from the entrance.
fn unvisited_colour(reached: bool, shade: f32, plain: vec3<f32>) -> vec3<f32> {
    if (reached) { return mix(view.near.rgb, view.far.rgb, shade); }
    return plain;
}

// Passage colour for styles with a floor: an open side takes the cell's colour
// only if the neighbour is marked too, or the head is making for it. A way out
// of the maze has no neighbour and always takes the cell's colour.
fn floor_colour_at(c: vec2<i32>, q: vec2<f32>, open: u32, state: u32, unvisited: vec3<f32>, half_width: f32) -> vec3<f32> {
    let a = abs(q);
    let ground = view.floor_colour.rgb;
    var colour = state_colour(state, unvisited);
    if (max(a.x, a.y) > half_width) {
        var side = vec2<i32>(0, i32(sign(q.y)));
        var bit = select(BOTTOM, TOP, q.y < 0.0);
        if (a.x > a.y) {
            side = vec2<i32>(i32(sign(q.x)), 0);
            bit = select(RIGHT, LEFT, q.x < 0.0);
        }
        let n = c + side;
        let to = u32(view.style.z);
        let ahead = is_head(c) && to != 0u && bit == 1u << (to - 1u);
        if ((open & bit) != 0u && inside(n) && !ahead && (textureLoad(cells, n, 0).r & MARKS) == 0u && !is_head(n)) {
            colour = ground;
        }
    }
    return colour;
}

// The solver state at a point of a cell, the head taken into account.
fn state_at(c: vec2<i32>, f: vec2<f32>, value: u32) -> u32 {
    if (is_head(c) && head_covers(f)) {
        return u32(view.style.y);
    }
    return (value & STATE) >> 4u;
}

// ---- Neon colours ----

// A tube's own colour. Those not yet visited or built are unlit.
fn neon_lit(state: u32, reached: bool, shade: f32) -> vec3<f32> {
    var unlit = view.idle.rgb * 0.45;
    if (reached) { unlit = unvisited_colour(true, shade, view.idle.rgb); }
    return state_colour(state, unlit);
}

// The same where it is brightest: whiter on the solver's current path and answer.
fn neon_hot(lit: vec3<f32>, state: u32) -> vec3<f32> {
    return mix(lit, vec3<f32>(1.0), select(0.15, 0.55, state == 1u || state == 3u));
}

// How strong the glow is, from 0 on the centre line to 1 at its limit.
fn neon_glow(across: f32) -> f32 {
    return pow(1.0 - across, 2.5) * 0.6;
}

// ---- Camera and shading ----

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = (pos.xy - view.origin) / view.cell_px;
    let c = vec2<i32>(floor(p));
    if (!inside(c)) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let texel = textureLoad(cells, c, 0);
    let value = texel.r;
    let open = value & 15u;
    let f = fract(p);
    let q = f - 0.5;
    let state = state_at(c, f, value);
    let reached = (value & REACHED) != 0u;
    let shade = f32(texel.g) / 255.0;
    let floored = unvisited_colour(reached, shade, view.floor_colour.rgb);
    let tube = unvisited_colour(reached, shade, view.idle.rgb);

    var colour: vec3<f32>;
    switch u32(view.style.x) {
        case PIPES: {
            let shape = pipe_shape(q, open);
            colour = state_colour(state, tube) * (1.0 - shape.across) * cover(shape.d);
        }
        case NEON: {
            let shape = neon_shape(q, open);
            let lit = neon_lit(state, reached, shade);
            let core = cover(shape.d - max(0.07, 0.75 / view.cell_px));
            colour = mix(lit * neon_glow(shape.across), neon_hot(lit, state), core);
        }
        case CAVES: {
            let shape = cave_shape(q, open);
            let ground = floor_colour_at(c, q, open, state, floored, CAVE);
            // Darker towards the rock, to give the floor some depth.
            let shaded = ground * (1.0 - 0.3 * smoothstep(0.65, 1.0, shape.across));
            colour = mix(view.wall.rgb, shaded, cover(shape.d));
        }
        default: {
            let half_width = 0.5 - view.inset;
            let shape = square_shape(q, open, half_width);
            let ground = floor_colour_at(c, q, open, state, floored, half_width);
            var wall = view.wall.rgb;
            // Thin lines get lost on the bright build colours, so there they
            // take the floor's colour.
            if (u32(view.style.x) == LINES && reached) { wall = view.floor_colour.rgb; }
            colour = mix(wall, ground, cover(shape.d));
        }
    }
    return vec4<f32>(colour, 1.0);
}
