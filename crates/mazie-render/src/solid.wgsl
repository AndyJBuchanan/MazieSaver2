
// ---- 3D ----
//
// Walls stand on everything outside the passages of the flat shapes. Each pixel
// casts a ray down through the layer between the wall tops and the floor,
// stepping cell by cell. For walls and lines the passages are rectangles, so
// where the ray meets a wall is calculated exactly. Cave passages are rounded,
// so there the ray steps along by the shape's distance.
//
// x and y are the maze's own, in cells; z is up. A rim outside the maze makes
// the outer walls as thick as the inner ones: cells just outside take their
// neighbour's shape, which is wall except where it opens.

// The tile type, fixed when a pipeline is made: each type has its own, so that
// none pays for the others' code.
override STYLE: u32 = 0u;

// Toward the light, from the south west: south faces are seen most.
const LIGHT: vec2<f32> = vec2<f32>(-0.5, 0.866);
const MAX_CELLS: i32 = 8;
// A ray still going after this many steps in a cell is skimming a cave wall,
// and counts as meeting it.
const CAVE_STEPS: i32 = 48;
// The floor, and the foot of a wall, darken by up to this near where they meet,
// over this far: in cells on the floor, as a share of the height up a wall.
const SHADE: f32 = 0.4;
const FLOOR_SHADE_REACH: f32 = 0.18;
const WALL_SHADE_REACH: f32 = 0.7;

// The cell of the maze nearest to `c`.
fn nearest(c: vec2<i32>) -> vec2<i32> {
    return clamp(c, vec2<i32>(0), vec2<i32>(textureDimensions(cells)) - 1);
}

// How far a ray, inside a cell's passages at `reach`, stays inside them, and
// which way the face where it leaves them looks.
struct Run {
    reach: f32,
    normal: vec2<f32>,
}

// Carry `run` on through one rectangle, if the ray is in it there.
fn through(run: Run, origin: vec2<f32>, way: vec2<f32>, lo: vec2<f32>, hi: vec2<f32>) -> Run {
    let a = (lo - origin) / way;
    let b = (hi - origin) / way;
    let first = min(a, b);
    let last = max(a, b);
    let into = max(first.x, first.y);
    let out = min(last.x, last.y);
    if (into > run.reach + 1e-4 || out <= run.reach) {
        return run;
    }
    var normal = vec2<f32>(0.0, -sign(way.y));
    if (last.x < last.y) {
        normal = vec2<f32>(-sign(way.x), 0.0);
    }
    return Run(out, normal);
}

// Through the rectangles of `square_shape` for the cell at `c`: a centre square
// and an arm to each open side. `normal` is for a ray stopped where it starts.
fn along_passages(c: vec2<i32>, open: u32, origin: vec2<f32>, way: vec2<f32>, start: f32, normal: vec2<f32>) -> Run {
    let h = 0.5 - view.inset;
    let m = vec2<f32>(c) + 0.5;
    var run = Run(start, normal);
    // A ray goes through at most three of them in turn.
    for (var i = 0; i < 3; i++) {
        run = through(run, origin, way, m - h, m + h);
        if ((open & LEFT) != 0u) { run = through(run, origin, way, m + vec2<f32>(-1.0, -h), m + vec2<f32>(0.0, h)); }
        if ((open & RIGHT) != 0u) { run = through(run, origin, way, m + vec2<f32>(0.0, -h), m + vec2<f32>(1.0, h)); }
        if ((open & TOP) != 0u) { run = through(run, origin, way, m + vec2<f32>(-h, -1.0), m + vec2<f32>(h, 0.0)); }
        if ((open & BOTTOM) != 0u) { run = through(run, origin, way, m + vec2<f32>(-h, 0.0), m + vec2<f32>(h, 1.0)); }
    }
    return run;
}

// The way a cave wall faces at `q` from the middle of its cell: down the slope
// of the distance, out of the rock.
fn cave_normal(q: vec2<f32>, open: u32, otherwise: vec2<f32>) -> vec2<f32> {
    let e = vec2<f32>(0.002, 0.0);
    let slope = vec2<f32>(
        cave_shape(q + e.xy, open).d - cave_shape(q - e.xy, open).d,
        cave_shape(q + e.yx, open).d - cave_shape(q - e.yx, open).d,
    );
    if (length(slope) < 1e-5) {
        return otherwise;
    }
    return -normalize(slope);
}

// The same for the cave passages of the cell at `c`, as far as `end`. The
// distance to the rock is never overstated, so a step of that length cannot
// pass through it. `outer` is for a ray starting at the outer face.
fn along_cave(c: vec2<i32>, open: u32, origin: vec2<f32>, way: vec2<f32>, start: f32, end: f32, outer: bool, normal: vec2<f32>) -> Run {
    let across = max(length(way), 1e-3);
    let middle = vec2<f32>(c) + 0.5;
    var t = start;
    for (var i = 0; i < CAVE_STEPS; i++) {
        let q = origin + way * t - middle;
        let d = cave_shape(q, open).d;
        // Within a quarter of a pixel of the rock is on it.
        if (d > -0.25 * t / view.lens.z) {
            if (outer && i == 0) {
                return Run(t, normal);
            }
            return Run(t, cave_normal(q, open, normal));
        }
        if (t >= end) {
            return Run(end, normal);
        }
        t = min(t - d / across, end);
    }
    return Run(t, cave_normal(origin + way * t - middle, open, normal));
}

// The distance from a point in a cell's passages to the nearest wall: a closed
// side, or the pillar left at a corner. `q` is from the middle of the cell.
fn wall_distance(q: vec2<f32>, open: u32) -> f32 {
    let h = 0.5 - view.inset;
    var d = length(max(vec2<f32>(h) - abs(q), vec2<f32>(0.0)));
    if ((open & LEFT) == 0u) { d = min(d, h + q.x); }
    if ((open & RIGHT) == 0u) { d = min(d, h - q.x); }
    if ((open & TOP) == 0u) { d = min(d, h + q.y); }
    if ((open & BOTTOM) == 0u) { d = min(d, h - q.y); }
    return max(d, 0.0);
}

// How light a surface is this far from where wall meets floor.
fn open_to_light(distance: f32, reach: f32) -> f32 {
    let t = 1.0 - clamp(distance / reach, 0.0, 1.0);
    return 1.0 - SHADE * t * t;
}

fn solid_floor(p: vec2<f32>) -> vec3<f32> {
    let c = nearest(vec2<i32>(floor(p)));
    let texel = textureLoad(cells, c, 0);
    let value = texel.r;
    let f = clamp(p - vec2<f32>(c), vec2<f32>(0.0), vec2<f32>(1.0));
    let reached = (value & REACHED) != 0u;
    let plain = unvisited_colour(reached, f32(texel.g) / 255.0, view.floor_colour.rgb);
    let caves = STYLE == CAVES;
    let half_width = select(0.5 - view.inset, CAVE, caves);
    let colour = floor_colour_at(c, f - 0.5, value & 15u, state_at(c, f, value), plain, half_width);
    let q = p - vec2<f32>(c) - 0.5;
    var distance = wall_distance(q, value & 15u);
    if (caves) {
        distance = -cave_shape(q, value & 15u).d;
    }
    return colour * open_to_light(distance, FLOOR_SHADE_REACH);
}

fn side_colour(normal: vec2<f32>) -> vec3<f32> {
    return view.wall.rgb * (0.42 + 0.35 * max(dot(normal, LIGHT), 0.0));
}

fn trace(origin: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let black = vec3<f32>(0.0);
    // The ray always runs downwards.
    let top = (origin.z - view.lens.w) / -dir.z;
    let ground = origin.z / -dir.z;

    // Nothing stands outside the rim.
    let size = vec2<f32>(textureDimensions(cells));
    let way = select(dir.xy, vec2<f32>(1e-6), abs(dir.xy) < vec2<f32>(1e-6));
    let a = (-view.inset - origin.xy) / way;
    let b = (size + view.inset - origin.xy) / way;
    let enter = max(min(a.x, b.x), min(a.y, b.y));
    let leave = min(max(a.x, b.x), max(a.y, b.y));
    let start = max(top, enter);
    let end = min(ground, leave);
    if (start >= end) {
        return black;
    }

    let first = floor(origin.xy + way * (start + 1e-4));
    var c = vec2<i32>(clamp(first, vec2<f32>(-1.0), size));
    let step_to = vec2<i32>(sign(way));
    // How far along the ray each next cell edge is, and the spacing after that.
    var next = (vec2<f32>(c + max(step_to, vec2<i32>(0))) - origin.xy) / way;
    let spacing = abs(1.0 / way);
    var t = start;
    // The face a ray would be stopped by where it starts: the outer one.
    var facing = vec2<f32>(0.0, -sign(way.y));
    if (min(a.x, b.x) > min(a.y, b.y)) {
        facing = vec2<f32>(-sign(way.x), 0.0);
    }

    for (var i = 0; i < MAX_CELLS; i++) {
        let exit = min(min(next.x, next.y), end);
        let near = nearest(c);
        let open = textureLoad(cells, near, 0).r & 15u;
        var run: Run;
        if (STYLE == CAVES) {
            run = along_cave(near, open, origin.xy, way, t, exit, t == enter, facing);
        } else {
            run = along_passages(near, open, origin.xy, way, t, facing);
        }
        if (run.reach < exit - 1e-4) {
            if (run.reach <= top) {
                return view.wall.rgb;
            }
            let up = origin.z + dir.z * run.reach;
            return side_colour(run.normal) * open_to_light(up, WALL_SHADE_REACH * view.lens.w);
        }
        t = exit;
        if (exit >= end) {
            break;
        }
        if (next.x < next.y) {
            c.x += step_to.x;
            next.x += spacing.x;
            facing = vec2<f32>(-sign(way.x), 0.0);
        } else {
            c.y += step_to.y;
            next.y += spacing.y;
            facing = vec2<f32>(0.0, -sign(way.y));
        }
        if (any(c < vec2<i32>(-1)) || any(c > vec2<i32>(size))) {
            return black;
        }
    }
    // Out through the side of the maze, or down to the floor.
    if (leave < ground) {
        return black;
    }
    return solid_floor(origin.xy + dir.xy * ground);
}

// The colour seen through a point of the screen.
fn look(pixel: vec2<f32>) -> vec3<f32> {
    let sine = view.eye.z;
    let cosine = view.eye.w;
    let focal = view.lens.z;
    // Far enough back that a cell at the point looked at is `cell_px` pixels.
    let back = focal / view.cell_px;
    // The way the view faces along the floor: north when not turned.
    let ahead = vec2<f32>(view.turn.x, -view.turn.y);
    let forward = vec3<f32>(ahead * sine, -cosine);
    let right = vec3<f32>(view.turn.y, view.turn.x, 0.0);
    let down = vec3<f32>(-ahead * cosine, -sine);
    let origin = vec3<f32>(view.eye.xy, 0.0) - forward * back;
    let from_middle = pixel - view.lens.xy * 0.5;
    let dir = normalize(forward * focal + right * from_middle.x + down * from_middle.y);
    return trace(origin, dir);
}

// Four rays a pixel, set at a slant, to smooth the edges.
@fragment
fn fs_solid(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    var sum = look(pos.xy + vec2<f32>(-0.125, -0.375));
    sum += look(pos.xy + vec2<f32>(0.375, -0.125));
    sum += look(pos.xy + vec2<f32>(0.125, 0.375));
    sum += look(pos.xy + vec2<f32>(-0.375, 0.125));
    return vec4<f32>(sum * 0.25, 1.0);
}
