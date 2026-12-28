//! Shapes made of triangles: the hedges' body, and the plants set about it.
//! Lengths are in cells; x east, y south, z up.

use mazie_core::{BOTTOM, LEFT, Maze, RIGHT, Rng, TOP};

pub type V3 = [f32; 3];

pub fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn mul(a: V3, k: f32) -> V3 { a.map(|v| v * k) }
pub fn dot(a: V3, b: V3) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn unit(a: V3) -> V3 { mul(a, 1.0 / dot(a, a).sqrt().max(1e-9)) }
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

// ---- Noise ----

fn hash(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77) ^ (z as u32).wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.0
}

/// Smooth noise from 0 to 1.
pub fn noise(p: V3) -> f32 {
    let i = p.map(|v| v.floor());
    let f: V3 = std::array::from_fn(|k| p[k] - i[k]);
    let u = f.map(|v| v * v * (3.0 - 2.0 * v));
    let [x, y, z] = i.map(|v| v as i32);
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let row = |dy, dz| mix(hash(x, y + dy, z + dz), hash(x + 1, y + dy, z + dz), u[0]);
    mix(mix(row(0, 0), row(1, 0), u[1]), mix(row(0, 1), row(1, 1), u[1]), u[2])
}

// ---- Hedge body ----

/// Half a hedge's thickness and its height, before leaves are added.
const HALF: f32 = 0.135;
const TALL: f32 = 0.90;
const ROUND: f32 = 0.03;

pub struct Hedges<'a> {
    maze: &'a Maze,
}

/// How bare a patch of hedge is: mostly 0, up to 1.
pub fn bare(p: V3) -> f32 {
    ((noise([p[0] * 1.9 + 31.0, p[1] * 1.9, p[2] * 2.4]) - 0.70) / 0.14).clamp(0.0, 1.0)
}

impl<'a> Hedges<'a> {
    pub fn new(maze: &'a Maze) -> Self { Hedges { maze } }

    /// The distance to the clipped shape.
    pub fn clipped(&self, p: V3) -> f32 {
        let c = [(p[0].floor() as i32).clamp(0, self.maze.width as i32 - 1), (p[1].floor() as i32).clamp(0, self.maze.height as i32 - 1)];
        let open = self.maze.cells[c[1] as usize * self.maze.width + c[0] as usize];
        let q = [p[0] - c[0] as f32 - 0.5, p[1] - c[1] as f32 - 0.5];
        let h = HALF - ROUND;
        let along = 0.5 + h;
        let block = |x: f32, y: f32, bx: f32, by: f32| {
            let (ex, ey) = (x.abs() - bx, y.abs() - by);
            ex.max(0.0).hypot(ey.max(0.0)) + ex.max(ey).min(0.0)
        };
        let side = |v: f32| if v >= 0.0 { 0.5 } else { -0.5 };
        let mut d = block(q[0] - side(q[0]), q[1] - side(q[1]), h, h);
        if open & LEFT == 0 { d = d.min(block(q[0] + 0.5, q[1], h, along)); }
        if open & RIGHT == 0 { d = d.min(block(q[0] - 0.5, q[1], h, along)); }
        if open & TOP == 0 { d = d.min(block(q[0], q[1] + 0.5, along, h)); }
        if open & BOTTOM == 0 { d = d.min(block(q[0], q[1] - 0.5, along, h)); }
        // Not quite level along the top.
        let tall = TALL + 0.06 * (noise([p[0] * 0.9, p[1] * 0.9, 3.0]) - 0.5) + 0.03 * (noise([p[0] * 2.7, p[1] * 2.7, 9.0]) - 0.5);
        let above = p[2] - (tall - ROUND);
        d.max(0.0).hypot(above.max(0.0)) + d.max(above).min(0.0) - ROUND
    }

    /// The same, grown out in some places and thin in others.
    fn grown(&self, p: V3) -> f32 {
        let d = self.clipped(p);
        if d.abs() > 0.2 {
            return d;
        }
        let swell = 0.045 * (noise(mul(p, 2.3)) - 0.5) + 0.035 * (noise(add(mul(p, 6.1), [5.0, 1.0, 7.0])) - 0.5);
        d - swell + 0.03 * bare(p)
    }

    /// How open a point is to the sky, facing `n`.
    pub fn openness(&self, p: V3, n: V3) -> f32 {
        let (mut shut, mut weight) = (0.0, 1.0);
        for i in 1..=4 {
            let far = 0.08 * i as f32;
            shut += (far - self.clipped(add(p, mul(n, far))).clamp(0.0, far)) * weight;
            weight *= 0.7;
        }
        (1.0 - 2.1 * shut).clamp(0.0, 1.0)
    }
}

/// Position, facing, openness, bareness.
pub type BodyVertex = [f32; 8];

pub struct Body {
    pub vertices: Vec<BodyVertex>,
    pub indices: Vec<u32>,
}

/// Wrap a surface of small squares round the hedges.
pub fn body(hedges: &Hedges) -> Body {
    const R: f32 = 0.05;
    let origin = [-0.4, -0.4, -0.075];
    let n = [((hedges.maze.width as f32 + 0.8) / R) as usize, ((hedges.maze.height as f32 + 0.8) / R) as usize, 25];
    let at = |i: usize, j: usize, k: usize| (k * n[1] + j) * n[0] + i;
    let place = |i: usize, j: usize, k: usize| add(origin, [i as f32 * R, j as f32 * R, k as f32 * R]);
    let mut field = vec![0f32; n[0] * n[1] * n[2]];
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                field[at(i, j, k)] = hedges.grown(place(i, j, k));
            }
        }
    }
    let mut number = vec![u32::MAX; field.len()];
    let mut vertices = Vec::new();
    for k in 0..n[2] - 1 {
        for j in 0..n[1] - 1 {
            for i in 0..n[0] - 1 {
                let corner = |c: usize| (i + (c & 1), j + (c >> 1 & 1), k + (c >> 2));
                let value = |c: usize| { let (x, y, z) = corner(c); field[at(x, y, z)] };
                let (mut sum, mut count) = ([0.0; 3], 0.0);
                for a in 0..8usize {
                    for bit in [1usize, 2, 4] {
                        let b = a | bit;
                        let (va, vb) = (value(a), value(b));
                        if b != a && (va < 0.0) != (vb < 0.0) {
                            let t = va / (va - vb);
                            let [(ax, ay, az), (bx, by, bz)] = [corner(a), corner(b)];
                            let (pa, pb) = (place(ax, ay, az), place(bx, by, bz));
                            sum = add(sum, add(pa, mul(add(pb, mul(pa, -1.0)), t)));
                            count += 1.0;
                        }
                    }
                }
                if count > 0.0 {
                    let p = mul(sum, 1.0 / count);
                    let e = 0.03;
                    let g = |v: V3| hedges.grown(add(p, v)) - hedges.grown(add(p, mul(v, -1.0)));
                    let normal = unit([g([e, 0.0, 0.0]), g([0.0, e, 0.0]), g([0.0, 0.0, e])]);
                    number[at(i, j, k)] = vertices.len() as u32;
                    vertices.push([p[0], p[1], p[2], normal[0], normal[1], normal[2], hedges.openness(p, normal), bare(p)]);
                }
            }
        }
    }
    let mut indices = Vec::new();
    for k in 1..n[2] - 1 {
        for j in 1..n[1] - 1 {
            for i in 1..n[0] - 1 {
                let here = field[at(i, j, k)] < 0.0;
                let mut square = |other: usize, around: [usize; 4]| {
                    if here != (field[other] < 0.0) {
                        let [a, b, c, d] = around.map(|v| number[v]);
                        indices.extend([a, b, c, a, c, d]);
                    }
                };
                square(at(i + 1, j, k), [at(i, j - 1, k - 1), at(i, j, k - 1), at(i, j, k), at(i, j - 1, k)]);
                square(at(i, j + 1, k), [at(i - 1, j, k - 1), at(i, j, k - 1), at(i, j, k), at(i - 1, j, k)]);
                square(at(i, j, k + 1), [at(i - 1, j - 1, k), at(i, j - 1, k), at(i, j, k), at(i - 1, j, k)]);
            }
        }
    }
    Body { vertices, indices }
}

// ---- Plants ----

/// What a surface is made of; the shader colours each its own way.
#[derive(Clone, Copy)]
pub enum Stuff { Leaf = 0, Stem = 1, Rose = 2, Daisy = 3, Eye = 4, Grass = 5, Dead = 6 }

/// How finely a shape is made, by how far off it is seen.
#[derive(Clone, Copy, PartialEq)]
pub enum Level { Near, Far, Tiny }

/// Position, facing, then: along, across, how exposed, and stuff plus a tint;
/// then where it lies, and how it faces, on the simpler shape used further off.
pub type PlantVertex = [f32; 16];

#[derive(Default)]
pub struct Shape {
    pub vertices: Vec<PlantVertex>,
    pub indices: Vec<u32>,
}

impl Shape {
    fn point(&mut self, p: V3, n: V3, t: f32, v: f32, lit: f32, stuff: Stuff, tint: f32) -> u32 {
        self.vertices.push([p[0], p[1], p[2], n[0], n[1], n[2], t, v, lit, stuff as u32 as f32 + tint.clamp(0.0, 0.98), p[0], p[1], p[2], n[0], n[1], n[2]]);
        self.vertices.len() as u32 - 1
    }

    /// A leaf from `base` along `way`, its upper face towards `up`.
    #[allow(clippy::too_many_arguments)]
    fn leaf(&mut self, base: V3, way: V3, up: V3, long: f32, wide: f32, curl: f32, lit: f32, stuff: Stuff, tint: f32, level: Level) {
        let way = unit(way);
        let side = unit(cross(way, up));
        let up = unit(cross(side, way));
        let rows: &[(f32, f32)] = if level == Level::Near { &[(0.0, 0.0), (0.22, 0.82), (0.5, 1.0), (0.78, 0.62), (1.0, 0.0)] } else { &[(0.0, 0.0), (0.45, 1.0), (1.0, 0.0)] };
        let spot = |t: f32, w: f32, v: f32| {
            let middle = add(add(base, mul(way, t * long)), mul(up, -curl * long * t * t));
            let half = w * wide * 0.5;
            let p = add(add(middle, mul(side, v * half)), mul(up, v.abs() * half * 0.4));
            (p, unit(add(unit(add(up, mul(way, 2.0 * curl * t))), mul(side, -v * 0.4))))
        };
        if level == Level::Tiny {
            // The same outline without the fold.
            let [a, b, c, d] = [(0.0, 0.0, 0.0), (0.45, 1.0, -1.0), (0.45, 1.0, 1.0), (1.0, 0.0, 0.0)].map(|(t, w, v)| {
                let (p, n) = spot(t, w, v);
                self.point(p, n, t, v * 0.6, lit, stuff, tint)
            });
            self.indices.extend([a, b, c, b, d, c]);
            return;
        }
        // The simple leaf has one row across, here; between, it is flat.
        const ROW: f32 = 0.45;
        let simple = |t: f32, v: f32| {
            let (a, b, k) = if t <= ROW { (spot(0.0, 0.0, v), spot(ROW, 1.0, v), t / ROW) } else { (spot(ROW, 1.0, v), spot(1.0, 0.0, v), (t - ROW) / (1.0 - ROW)) };
            let mix = |a: V3, b: V3| add(mul(a, 1.0 - k), mul(b, k));
            (mix(a.0, b.0), unit(mix(a.1, b.1)))
        };
        let mut last: Option<[u32; 3]> = None;
        for &(t, w) in rows {
            let row = [-1.0f32, 0.0, 1.0].map(|v| {
                let (p, n) = spot(t, w, v);
                let i = self.point(p, n, t, v, lit, stuff, tint);
                let (p, n) = simple(t, v);
                self.vertices[i as usize][10..].copy_from_slice(&[p[0], p[1], p[2], n[0], n[1], n[2]]);
                i
            });
            if let Some(b) = last {
                self.indices.extend([b[0], b[1], row[1], b[0], row[1], row[0], b[1], b[2], row[2], b[1], row[2], row[1]]);
            }
            last = Some(row);
        }
    }

    /// A thin stem, seen from every side as two crossed strips.
    fn stem(&mut self, a: V3, b: V3, wide: f32, lit: (f32, f32), stuff: Stuff) {
        let way = unit(add(b, mul(a, -1.0)));
        let one = unit(cross(way, if way[0].abs() < 0.8 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
        for side in [one, cross(way, one)] {
            let n = cross(way, side);
            let c = [(a, -1.0, lit.0), (a, 1.0, lit.0), (b, 0.6, lit.1), (b, -0.6, lit.1)]
                .map(|(p, s, l)| {
                    let i = self.point(add(p, mul(side, s * wide * 0.5)), n, 0.0, s, l, stuff, 0.5);
                    // Twigs narrow to nothing; the simple shoot has none.
                    if matches!(stuff, Stuff::Stem) {
                        self.vertices[i as usize][10..13].copy_from_slice(&p);
                    }
                    i
                });
            self.indices.extend([c[0], c[1], c[2], c[0], c[2], c[3]]);
        }
    }
}

fn turned(angle: f32, out: f32, rise: f32) -> V3 { [angle.cos() * out, angle.sin() * out, rise] }

/// A shoot growing up z from the origin, about a tenth of a cell long.
pub fn sprig(seed: u64, level: Level, leaves: usize) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let tall = 0.062 + 0.006 * leaves as f32 / 2.0;
    let lean = turned(rng.unit() * 6.28, 0.25, 1.0);
    let along = |t: f32| [lean[0] * tall * t * t, lean[1] * tall * t * t, tall * t];
    if level == Level::Near {
        s.stem([0.0; 3], along(0.5), 0.0045, (0.2, 0.6), Stuff::Stem);
        s.stem(along(0.5), along(0.96), 0.003, (0.6, 0.9), Stuff::Stem);
    }
    for i in 0..leaves {
        let t = 0.12 + 0.88 * i as f32 / (leaves - 1) as f32;
        let end = i == leaves - 1;
        let angle = i as f32 * 2.4 + rng.unit() * 0.7;
        let way = if end { turned(angle, 0.25, 1.0) } else { turned(angle, 1.0, 0.35 + 0.75 * t + 0.4 * rng.unit()) };
        let long = (0.047 - 0.017 * t) * (0.8 + 0.4 * rng.unit());
        let up = if end { turned(angle, -1.0, 0.2) } else { turned(angle, -0.6, 1.0) };
        s.leaf(along(t), way, up, long, long * (0.46 + 0.1 * rng.unit()), 0.12 + 0.3 * rng.unit(), 0.3 + 0.7 * t, Stuff::Leaf, 0.25 * rng.unit() + 0.6 * t, level);
    }
    s
}

/// A rose facing z, about 1 across when full; `open` of 1 is full, less is
/// narrower and taller.
pub fn rose(seed: u64, open: f32, level: Level) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    // Nested cups, the inner ones upright: petals, radius and height at the rim,
    // how far the rim rolls out.
    if open < 0.8 {
        for i in 0..5 {
            let angle = i as f32 / 5.0 * 6.283;
            s.leaf([0.0; 3], turned(angle, 0.75 * open + 0.1, 0.8), turned(angle, -1.0, 0.5), 0.42, 0.13, -0.1, 0.8, Stuff::Grass, 0.3, if level == Level::Tiny { level } else { Level::Far });
        }
    }
    for (ring, (count, wide, tall, roll)) in
        [(5, 0.44, 0.13, 0.10), (5, 0.38, 0.22, 0.07), (5, 0.30, 0.29, 0.045), (4, 0.22, 0.33, 0.03), (3, 0.145, 0.35, 0.015), (3, 0.075, 0.36, 0.0)]
            .into_iter()
            .enumerate()
    {
        for i in 0..count {
            let middle = (i as f32 + 0.5 * ring as f32) / count as f32 * 6.283 + 0.3 * rng.unit();
            let span = 6.283 / count as f32 * 0.72;
            let wide = wide * open * (0.94 + 0.14 * rng.unit());
            let tall = tall * (1.7 - 0.7 * open) * (0.9 + 0.2 * rng.unit());
            let (tint, lit) = (rng.unit(), 1.0);
            let spot = |u: f32, v: f32| -> V3 {
                // One edge lies outside the next petal, the other inside.
                let out = wide * v.max(0.0).powf(0.65) * (1.0 + 0.13 * u) + roll * open * v.powi(5);
                let trim = 1.0 - 0.22 * u * u;
                let up = tall * v * v * trim - 0.5 * roll * v.powi(6);
                turned(middle + u * span * (0.4 + 0.6 * (v * 1.6).min(1.0)), out, up)
            };
            // Squares along and across each petal.
            let (down, over) = if level == Level::Tiny { (2, 2) } else { (3, 4) };
            let mut grid = [[0u32; 5]; 4];
            for (r, row) in grid.iter_mut().enumerate().take(down + 1) {
                for (c, slot) in row.iter_mut().enumerate().take(over + 1) {
                    let (u, v) = (2.0 * c as f32 / over as f32 - 1.0, 0.1 + 0.9 * r as f32 / down as f32);
                    let e = 0.05;
                    let du = add(spot(u + e, v), mul(spot(u - e, v), -1.0));
                    let dv = add(spot(u, v + e), mul(spot(u, v - e), -1.0));
                    let mut n = unit(cross(du, dv));
                    if n[2] < 0.0 { n = mul(n, -1.0); }
                    *slot = s.point(spot(u, v), n, v, u, lit * (0.12 + 0.88 * v * v), Stuff::Rose, tint);
                }
            }
            for r in 0..down {
                for c in 0..over {
                    let [a, b, d, e] = [grid[r][c], grid[r][c + 1], grid[r + 1][c + 1], grid[r + 1][c]];
                    s.indices.extend([a, b, d, a, d, e]);
                }
            }
        }
    }
    s
}

/// A daisy on its stem, up z.
pub fn daisy(seed: u64, level: Level) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    let tall = 0.055 + 0.03 * rng.unit();
    s.stem([0.0; 3], [0.0, 0.0, tall], 0.004, (0.3, 0.9), Stuff::Grass);
    for i in 0..12 {
        let angle = i as f32 / 12.0 * 6.283 + 0.12 * rng.unit();
        s.leaf(add([0.0, 0.0, tall], turned(angle, 0.004, 0.0)), turned(angle, 1.0, 0.18), [0.0, 0.0, 1.0], 0.021, 0.0085, 0.15, 1.0, Stuff::Daisy, rng.unit(), if level == Level::Tiny { level } else { Level::Far });
    }
    let top = s.point([0.0, 0.0, tall + 0.006], [0.0, 0.0, 1.0], 1.0, 0.0, 1.0, Stuff::Eye, 0.8);
    let rim: Vec<u32> = (0..8)
        .map(|i| { let w = turned(i as f32 / 8.0 * 6.283, 1.0, 0.6); s.point([w[0] * 0.0075, w[1] * 0.0075, tall + 0.002], unit(w), 0.0, 0.0, 0.8, Stuff::Eye, 0.3) })
        .collect();
    for i in 0..8 { s.indices.extend([top, rim[i], rim[(i + 1) % 8]]); }
    s
}

/// A tuft of grass, up z.
pub fn tuft(seed: u64, level: Level) -> Shape {
    let mut rng = Rng::new(seed);
    let mut s = Shape::default();
    for _ in 0..11 {
        let angle = rng.unit() * 6.283;
        let tall = 0.045 + 0.05 * rng.unit();
        let (foot, lean) = (turned(rng.unit() * 6.283, 0.018 * rng.unit(), 0.0), 0.15 + 0.45 * rng.unit());
        s.leaf(foot, turned(angle, lean, 1.0), turned(angle, -1.0, lean), tall, 0.0065, 0.35, 0.8, Stuff::Grass, rng.unit(), level);
    }
    s
}

/// One leaf or petal lying flat.
pub fn fallen(stuff: Stuff, level: Level) -> Shape {
    let mut s = Shape::default();
    let wide = if matches!(stuff, Stuff::Rose) { 0.026 } else { 0.015 };
    s.leaf([-0.015, 0.0, 0.004], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.03, wide, 0.1, 0.95, stuff, 0.5, level);
    s
}

/// Place, size; way up, turn about it; tint, openness, order, spare.
pub type Plant = [f32; 12];

pub struct Bed {
    /// Shape numbers, close to, far off, and simplest.
    pub shapes: [usize; 3],
    pub plants: Vec<Plant>,
    /// Seen at full number this near; thinned beyond, each a little larger.
    pub near: f32,
}

pub struct Planting {
    pub shapes: Vec<Shape>,
    pub beds: Vec<Bed>,
}

/// Set out everything that grows.
pub fn planting(hedges: &Hedges, body: &Body, seed: u64) -> Planting {
    let mut rng = Rng::new(seed ^ 0x6a5d);
    let mut shapes = Vec::new();
    use Level::{Far, Near, Tiny};
    for v in 0..4u64 {
        let leaves = [8, 9, 10, 15][v as usize];
        shapes.extend([Near, Far, Tiny].map(|l| sprig(40 + v, l, leaves)));
    }
    let others = shapes.len();
    for l in [Near, Tiny] {
        shapes.extend([rose(3, 1.0, l), rose(8, 1.0, l), rose(4, 0.68, l), rose(6, 0.40, l), daisy(1, l), daisy(2, l), tuft(1, l), tuft(2, l), fallen(Stuff::Dead, l), fallen(Stuff::Rose, l)]);
    }
    let mut beds: Vec<Bed> = (0..4).map(|v| Bed { shapes: [v * 3, v * 3 + 1, v * 3 + 2], plants: Vec::new(), near: 3.6 }).collect();
    beds.extend((0..10).map(|i| Bed { shapes: [others + i, others + i, others + 10 + i], plants: Vec::new(), near: [9.0, 9.0, 9.0, 9.0, 5.0, 5.0, 4.0, 4.0, 4.0, 5.0][i] }));

    // Where the rose climbs: a few stretches, the rest left bare.
    let spots: Vec<(V3, f32)> = (0..12)
        .map(|_| {
            let v = body.vertices[rng.below(body.vertices.len())];
            ([v[0], v[1], 0.35 + 0.5 * rng.unit()], 0.5 + 0.6 * rng.unit())
        })
        .collect();
    let climbing = |p: V3| {
        // Each stretch is one colour: pink, white or yellow.
        let near = spots.iter().enumerate().map(|(i, (c, r))| {
            let d = add(p, mul(*c, -1.0));
            (1.0 - (dot([d[0], d[1], d[2] * 0.8], [d[0], d[1], d[2] * 0.8])).sqrt() / r, i % 3)
        });
        near.fold((0.0f32, 0), |a, b| if b.0 > a.0 { b } else { a })
    };
    let mut plant_as = |bed: usize, p: V3, way: V3, size: f32, tint: f32, open: f32, spare: f32, rng: &mut Rng| {
        let way = unit(way);
        beds[bed].plants.push([p[0], p[1], p[2], size, way[0], way[1], way[2], rng.unit() * 6.283, tint, open, rng.unit(), spare]);
    };
    let any = |rng: &mut Rng| [rng.unit() - 0.5, rng.unit() - 0.5, rng.unit() - 0.5];
    for square in body.indices.chunks(6) {
        let v = [square[0], square[1], square[2], square[5]].map(|i| body.vertices[i as usize]);
        let p = v.map(|v| [v[0], v[1], v[2]]);
        let area = { let c = cross(add(p[2], mul(p[0], -1.0)), add(p[3], mul(p[1], -1.0))); 0.5 * dot(c, c).sqrt() };
        let several = |per_cell: f32, rng: &mut Rng| {
            let want = per_cell * area;
            want as usize + (rng.unit() < want.fract()) as usize
        };
        let spot = |rng: &mut Rng| {
            let (a, b) = (rng.unit(), rng.unit());
            let mix = |k: usize| (v[0][k] * (1.0 - a) + v[1][k] * a) * (1.0 - b) + (v[3][k] * (1.0 - a) + v[2][k] * a) * b;
            ([mix(0), mix(1), mix(2)], unit([mix(3), mix(4), mix(5)]), mix(6), mix(7))
        };
        if p[0][2] < 0.0 { continue; }
        let (rosy, colour) = climbing(p[0]);
        let foot = (p[0][2] / 0.16).clamp(0.25, 1.0);
        for _ in 0..several((560.0 + 160.0 * v[0][5].max(0.0)) * foot, &mut rng) {
            let (at, n, open, thin) = spot(&mut rng);
            if rng.unit() < thin * 0.35 { continue; }
            // Clumps of fresh growth stand further out.
            let fresh = noise(add(mul(at, 3.4), [0.0, 40.0, 0.0]));
            let wild = rng.unit() < 0.010;
            let way = add(add(n, [0.0, 0.0, 0.35]), mul(any(&mut rng), if wild { 0.7 } else { 0.95 }));
            let size = 0.50 + 0.28 * rng.unit() + 0.35 * (fresh - 0.4).max(0.0) + if wild { 0.35 } else { 0.0 };
            let bed = if wild { 3 } else { rng.below(3) };
            { let spare = rng.unit(); plant_as(bed, add(at, mul(n, -0.022)), way, size, (0.42 * fresh + 0.36 * rng.unit() - 0.20 + 0.50 * n[2].max(0.0) + 0.16 * at[2]).clamp(0.0, 1.0), open, spare, &mut rng); }
        }
        // Shoots the shears missed.
        if p[0][2] > 0.78 {
            for _ in 0..several(1.8, &mut rng) {
                let (at, _, _, _) = spot(&mut rng);
                { let spare = rng.unit(); plant_as(3, at, add([0.0, 0.0, 1.0], mul(any(&mut rng), 0.7)), 0.9 + 0.7 * rng.unit() * rng.unit(), 0.85 + 0.15 * rng.unit(), 1.0, spare, &mut rng); }
            }
        }
        if rosy > 0.0 {
            let clump = ((noise(mul(p[0], 6.0)) - 0.48) * 5.0).clamp(0.0, 1.0);
            for _ in 0..several(190.0 * rosy.sqrt() * clump, &mut rng) {
                let (at, n, open, _) = spot(&mut rng);
                let way = add(add(n, [0.0, 0.0, 0.25]), mul(any(&mut rng), 0.9));
                let kind: usize = [4, 4, 5, 5, 6, 6, 7, 7][rng.below(8)];
                plant_as(kind, add(at, mul(n, 0.040)), way, 0.032 + 0.034 * rng.unit(), rng.unit(), open.max(0.5), (colour as f32 + 0.5) / 3.0, &mut rng);
            }
        }
    }
    // The ground: tufts and daisies along the edges, petals and leaves fallen.
    let (w, h) = (hedges.maze.width as f32, hedges.maze.height as f32);
    let up = [0.0, 0.0, 1.0];
    for _ in 0..(w * h * 900.0) as usize {
        let p = [rng.unit() * (w + 1.6) - 0.8, rng.unit() * (h + 1.6) - 0.8, 0.0];
        let gap = hedges.clipped([p[0], p[1], 0.1]);
        if gap < 0.0 { continue; }
        let patch = noise([p[0] * 2.1, p[1] * 2.1, 60.0]);
        let edge = (1.0 - gap / (0.05 + 0.16 * patch)).max(0.0);
        let open = hedges.openness(p, up);
        let upright = add(up, mul(any(&mut rng), 0.5));
        if rng.unit() < edge * 0.9 * ((patch - 0.25) * 3.0).clamp(0.0, 1.0) {
            { let spare = rng.unit(); plant_as(10 + rng.below(2), p, upright, 0.6 + 0.8 * rng.unit(), rng.unit(), open, spare, &mut rng); }
            if rng.unit() < 0.35 * ((noise([p[0] * 3.3, p[1] * 3.3, 80.0]) - 0.5) * 5.0).clamp(0.0, 1.0) {
                let beside = add(p, [0.03 * (rng.unit() - 0.5), 0.03 * (rng.unit() - 0.5), 0.0]);
                { let spare = rng.unit(); plant_as(8 + rng.below(2), beside, upright, 0.8 + 0.5 * rng.unit(), rng.unit(), open, spare, &mut rng); }
            }
        }
        let (rosy, colour) = climbing([p[0], p[1], 0.35]);
        if rng.unit() < 0.02 + 0.10 * (1.0 - gap / 0.12).max(0.0) {
            { let spare = rng.unit(); plant_as(12, p, add(up, mul(any(&mut rng), 0.3)), 0.7 + 0.6 * rng.unit(), rng.unit(), open, spare, &mut rng); }
        }
        if rng.unit() < rosy * 0.30 {
            plant_as(13, p, add(up, mul(any(&mut rng), 0.4)), 0.7 + 0.6 * rng.unit(), rng.unit(), open, (colour as f32 + 0.5) / 3.0, &mut rng);
        }
    }
    Planting { shapes, beds }
}
