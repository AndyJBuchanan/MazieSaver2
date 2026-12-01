
// ---- 3D ----
//
// Walls stand on everything outside the passages of the flat shapes. Each pixel
// casts a ray down through the layer between the wall tops and the floor,
// stepping cell by cell. For walls and lines the passages are rectangles, so
// where the ray meets a wall is calculated exactly. Cave passages are rounded,
// so there the ray steps along by the shape's distance.
//
// Pipes are instead round tubes lying on black, found by stepping along the ray
// by the distance to the nearest one. Neon is found the same way: thin tubes
// held above the ground, with their glow painted on it beneath them.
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
// A ray still going after this many steps in a cell is skimming a cave wall or
// a pipe, and counts as meeting it.
const CAVE_STEPS: i32 = 48;
const TUBE_STEPS: i32 = 48;
// The height of a pipe's centre line: as high as a collar is wide, for collars
// to rest on the ground.
const AXIS: f32 = COLLAR;
// A collar's end face is this much darker, to read as a cap.
const CAP_FACE: f32 = 0.72;
// The height of a neon tube's centre line, and its half width, as the flat one's
// bright core, but kept within the room left for it above that height.
const NEON_AXIS: f32 = 0.35;
const NEON_RADIUS: f32 = 0.07;
const NEON_ROOM: f32 = 0.1;
// Toward the light on pipes: south west and above.
const TUBE_LIGHT: vec3<f32> = vec3<f32>(-0.32, 0.55, 0.77);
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

// ---- Pipes ----

// The distance, seen from above, from `q` to the centre line of a cell's pipes.
// As in the flat shape, a bend is a quarter circle about a point towards its
// inner corner, and otherwise the lines meet in the middle.
fn pipe_line(q: vec2<f32>, open: u32) -> f32 {
    let horizontal = open & (LEFT | RIGHT);
    let vertical = open & (TOP | BOTTOM);
    if (countOneBits(horizontal) == 1u && countOneBits(vertical) == 1u) {
        let way = vec2<f32>(select(1.0, -1.0, horizontal == LEFT), select(1.0, -1.0, vertical == TOP));
        let t = q * way;    // now positive towards both open sides
        if (t.x <= PIPE && t.y <= PIPE) {
            return abs(length(t - vec2<f32>(PIPE)) - PIPE);
        }
        return min(
            length(vec2<f32>(max(PIPE - t.x, 0.0), t.y)),
            length(vec2<f32>(t.x, max(PIPE - t.y, 0.0))),
        );
    }
    let line = centre_lines(q, open);
    return min(line.x, line.y);
}

// At a dead end, how far `q` is from the middle of the cell towards the open
// side.
fn dead_end_along(q: vec2<f32>, open: u32) -> f32 {
    switch open {
        case RIGHT: { return q.x; }
        case TOP: { return -q.y; }
        case BOTTOM: { return q.y; }
        default: { return -q.x; }
    }
}

// The distance to the pipes of a cell. They run on past its edges, so that
// there is no seam between neighbours.
fn pipe_distance(q: vec2<f32>, z: f32, open: u32) -> f32 {
    let from_axis = length(vec2<f32>(pipe_line(q, open), z - AXIS));
    let tube = from_axis - PIPE;
    if (countOneBits(open) != 1u) {
        return tube;
    }
    // A dead end stops in the middle of its cell, in a collar like the flat
    // one: wider than the pipe, flat faced, and lying just beyond the middle.
    let along = dead_end_along(q, open);
    let off = abs(select(q.x, q.y, open <= RIGHT));
    let round = length(vec2<f32>(off, z - AXIS)) - COLLAR;
    let ends = max(-END_DEPTH - along, along);
    let collar = length(max(vec2<f32>(round, ends), vec2<f32>(0.0))) + min(max(round, ends), 0.0);
    return min(max(tube, -along), collar);
}

// The way a tube faces at a point: the way its distance grows.
fn tube_normal(q: vec2<f32>, z: f32, open: u32) -> vec3<f32> {
    // Four samples at the corners of a tetrahedron.
    let k = vec2<f32>(1.0, -1.0);
    let e = 0.002;
    return normalize(
        k.xyy * tube_distance(q + k.xy * e, z + k.y * e, open)
            + k.yyx * tube_distance(q + k.yy * e, z + k.x * e, open)
            + k.yxy * tube_distance(q + k.yx * e, z + k.y * e, open)
            + k.xxx * tube_distance(q + k.xx * e, z + k.x * e, open),
    );
}

// The colour of a pipe at a point on it, seen along `dir`.
fn pipe_colour(p: vec3<f32>, c: vec2<i32>, dir: vec3<f32>) -> vec3<f32> {
    let texel = textureLoad(cells, c, 0);
    let value = texel.r;
    let f = clamp(p.xy - vec2<f32>(c), vec2<f32>(0.0), vec2<f32>(1.0));
    let reached = (value & REACHED) != 0u;
    let plain = unvisited_colour(reached, f32(texel.g) / 255.0, view.idle.rgb);
    let base = state_colour(state_at(c, f, value), plain);
    let q = p.xy - vec2<f32>(c) - 0.5;
    let n = tube_normal(q, p.z, value & 15u);
    var lit = 0.22 + 0.78 * max(dot(n, TUBE_LIGHT), 0.0);
    if (countOneBits(value & 15u) == 1u && dead_end_along(q, value & 15u) < 0.002 - END_DEPTH) {
        lit *= CAP_FACE;
    }
    // A soft highlight, to show that it is round.
    let shine = pow(max(dot(n, normalize(TUBE_LIGHT - dir)), 0.0), 24.0);
    return base * lit + vec3<f32>(0.22 * shine);
}

// ---- Neon ----

// At least a pixel and a half across, so that far tubes do not break up.
fn neon_radius() -> f32 {
    return min(max(NEON_RADIUS, 0.75 / view.cell_px), NEON_ROOM);
}

// The distance to the neon tubes of a cell. Their ends and corners are round.
fn neon_distance(q: vec2<f32>, z: f32, open: u32) -> f32 {
    return length(vec2<f32>(neon_shape(q, open).d, z - NEON_AXIS)) - neon_radius();
}

// Tubes light themselves: no light falls on them, and they are brightest where
// they face the eye.
fn neon_colour(p: vec3<f32>, c: vec2<i32>, dir: vec3<f32>) -> vec3<f32> {
    let texel = textureLoad(cells, c, 0);
    let value = texel.r;
    let f = clamp(p.xy - vec2<f32>(c), vec2<f32>(0.0), vec2<f32>(1.0));
    let state = state_at(c, f, value);
    let lit = neon_lit(state, (value & REACHED) != 0u, f32(texel.g) / 255.0);
    let facing = max(dot(tube_normal(p.xy - vec2<f32>(c) - 0.5, p.z, value & 15u), -dir), 0.0);
    return mix(lit, neon_hot(lit, state), facing * facing);
}

// The glow on the ground at `p`, under the tubes of its cell.
fn neon_ground(p: vec2<f32>) -> vec3<f32> {
    let c = vec2<i32>(floor(p));
    if (!inside(c)) {
        return vec3<f32>(0.0);
    }
    let texel = textureLoad(cells, c, 0);
    let value = texel.r;
    let f = p - vec2<f32>(c);
    let lit = neon_lit(state_at(c, f, value), (value & REACHED) != 0u, f32(texel.g) / 255.0);
    return lit * neon_glow(neon_shape(f - 0.5, value & 15u).across);
}

// ---- Tubes ----

fn tube_distance(q: vec2<f32>, z: f32, open: u32) -> f32 {
    if (STYLE == NEON) {
        return neon_distance(q, z, open);
    }
    return pipe_distance(q, z, open);
}

// ---- Skipping empty space ----

// Longer than any ray stays over a cell, for the ways a box has no end: there
// only the cell's edges stop a ray.
const OPEN_END: f32 = 4.0;

// Widen `found`, the stretch of a ray near pipes, by its stretch inside one
// box, as far as that is `within`. A stretch is empty when it ends before it
// starts. `start` and `per` are the ray's start and one over its direction.
fn with_box(found: vec2<f32>, start: vec3<f32>, per: vec3<f32>, within: vec2<f32>, lo: vec3<f32>, hi: vec3<f32>) -> vec2<f32> {
    let a = (lo - start) * per;
    let b = (hi - start) * per;
    let first = min(a, b);
    let last = max(a, b);
    let into = max(within.x, max(first.x, max(first.y, first.z)));
    let out = min(within.y, min(last.x, min(last.y, last.z)));
    if (into > out) {
        return found;
    }
    return vec2<f32>(min(found.x, into), max(found.y, out));
}

// The stretch of a ray, over a cell, that comes within `margin` of boxes round
// its pipes: one along each way its centre lines run, which covers bends too,
// and one round a dead end's collar. Nothing of the pipes is outside them.
fn near_pipes(start: vec3<f32>, per: vec3<f32>, open: u32, within: vec2<f32>, margin: f32) -> vec2<f32> {
    let w = PIPE + margin;
    let dead_end = countOneBits(open) == 1u;
    // How far a line reaches towards a closed side: round past the middle,
    // but cut flat there at a dead end.
    var stop = w;
    if (dead_end) {
        stop = margin;
    }
    var left = select(stop, OPEN_END, (open & LEFT) != 0u);
    var right = select(stop, OPEN_END, (open & RIGHT) != 0u);
    var top = select(stop, OPEN_END, (open & TOP) != 0u);
    var bottom = select(stop, OPEN_END, (open & BOTTOM) != 0u);
    var found = vec2<f32>(within.y + 1.0, within.x - 1.0);
    if ((open & (LEFT | RIGHT)) != 0u) {
        found = with_box(found, start, per, within, vec3<f32>(-left, -w, AXIS - w), vec3<f32>(right, w, AXIS + w));
    }
    if ((open & (TOP | BOTTOM)) != 0u) {
        found = with_box(found, start, per, within, vec3<f32>(-w, -top, AXIS - w), vec3<f32>(w, bottom, AXIS + w));
    }
    if (dead_end) {
        // From the middle, END_DEPTH back from the open side.
        let r = COLLAR + margin;
        left = select(margin, END_DEPTH + margin, open == RIGHT);
        right = select(margin, END_DEPTH + margin, open == LEFT);
        top = select(margin, END_DEPTH + margin, open == BOTTOM);
        bottom = select(margin, END_DEPTH + margin, open == TOP);
        var lo = vec3<f32>(-left, -r, AXIS - r);
        var hi = vec3<f32>(right, r, AXIS + r);
        if (open == TOP || open == BOTTOM) {
            lo = vec3<f32>(-r, -top, AXIS - r);
            hi = vec3<f32>(r, bottom, AXIS + r);
        }
        found = with_box(found, start, per, within, lo, hi);
    }
    return found;
}

// Tubes lie within their own cells, so the ray is followed cell by cell and
// only the tubes of the cell it is over are tried.
fn trace_tubes(origin: vec3<f32>, dir: vec3<f32>) -> vec3<f32> {
    let black = vec3<f32>(0.0);
    let top = (origin.z - view.lens.w) / -dir.z;
    let ground = origin.z / -dir.z;
    let size = vec2<f32>(textureDimensions(cells));
    let way = select(dir.xy, vec2<f32>(1e-6), abs(dir.xy) < vec2<f32>(1e-6));
    let a = -origin.xy / way;
    let b = (size - origin.xy) / way;
    var t = max(top, max(min(a.x, b.x), min(a.y, b.y)));
    let end = min(ground, min(max(a.x, b.x), max(a.y, b.y)));
    if (t >= end) {
        return black;
    }

    var c = nearest(vec2<i32>(floor(origin.xy + way * (t + 1e-4))));
    let step_to = vec2<i32>(sign(way));
    var next = (vec2<f32>(c + max(step_to, vec2<i32>(0))) - origin.xy) / way;
    let spacing = abs(1.0 / way);

    for (var i = 0; i < MAX_CELLS; i++) {
        let exit = min(min(next.x, next.y), end);
        let open = textureLoad(cells, c, 0).r & 15u;
        // A cell with no way open yet has no tube.
        if (open != 0u) {
            let middle = vec2<f32>(c) + 0.5;
            // Only the stretch of the ray near a pipe is stepped along. Near
            // is as near as counts as meeting it, where that is farthest.
            var stop = exit;
            var tries = TUBE_STEPS;
            if (STYLE == PIPES) {
                let start = origin - vec3<f32>(middle, 0.0);
                let per = 1.0 / vec3<f32>(way, dir.z);
                let stretch = near_pipes(start, per, open, vec2<f32>(t, exit), 0.25 * exit / view.lens.z);
                if (stretch.x > stretch.y) {
                    tries = 0;
                } else {
                    t = stretch.x;
                    stop = stretch.y;
                }
            }
            for (var j = 0; j < tries; j++) {
                let p = origin + dir * t;
                let d = tube_distance(p.xy - middle, p.z, open);
                // Within a quarter of a pixel of a tube is on it.
                if (d < 0.25 * t / view.lens.z || (j == TUBE_STEPS - 1 && t < stop)) {
                    if (STYLE == NEON) {
                        return neon_colour(p, c, dir);
                    }
                    return pipe_colour(p, c, dir);
                }
                if (t >= stop) {
                    break;
                }
                t = min(t + d, stop);
            }
        }
        t = exit;
        if (exit >= end) {
            break;
        }
        if (next.x < next.y) {
            c.x += step_to.x;
            next.x += spacing.x;
        } else {
            c.y += step_to.y;
            next.y += spacing.y;
        }
        if (!inside(c)) {
            break;
        }
    }
    if (STYLE == NEON) {
        return neon_ground((origin + dir * ground).xy);
    }
    return black;
}

// ---- Walls and caves ----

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
    if (STYLE == PIPES || STYLE == NEON) {
        return trace_tubes(origin, dir);
    }
    return trace(origin, dir);
}

// Four rays a pixel, set at a slant, to smooth the edges.
fn four_rays(pixel: vec2<f32>) -> vec3<f32> {
    var sum = look(pixel + vec2<f32>(-0.125, -0.375));
    sum += look(pixel + vec2<f32>(0.375, -0.125));
    sum += look(pixel + vec2<f32>(0.125, 0.375));
    sum += look(pixel + vec2<f32>(-0.375, 0.125));
    return sum * 0.25;
}

@fragment
fn fs_solid(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(four_rays(pos.xy), 1.0);
}

// Some types are instead drawn in two passes, to cast four rays only where they
// show: first one ray a pixel into a picture of its own, then that picture,
// with four rays for the pixels on an edge.

@fragment
fn fs_one(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(look(pos.xy), 1.0);
}

@group(1) @binding(0) var first: texture_2d<f32>;

// A pixel is on an edge if one next to it differs by more than this in red,
// green or blue.
const EDGE: f32 = 16.0 / 255.0;

@fragment
fn fs_edges(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(pos.xy);
    let last = vec2<i32>(textureDimensions(first)) - 1;
    let middle = textureLoad(first, at, 0).rgb;
    var most = vec3<f32>(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let near = textureLoad(first, clamp(at + vec2<i32>(x, y), vec2<i32>(0), last), 0).rgb;
            most = max(most, abs(near - middle));
        }
    }
    if (max(most.x, max(most.y, most.z)) > EDGE) {
        return vec4<f32>(four_rays(pos.xy), 1.0);
    }
    return vec4<f32>(middle, 1.0);
}
