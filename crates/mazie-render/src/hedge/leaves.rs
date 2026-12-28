//! Tiling pictures of leaves, gravel and grass, drawn at start-up. Each texel
//! holds which way the surface leans (x, y), its height, and a tint.

use mazie_core::Rng;

pub const SIZE: usize = 1024;
pub const LAYERS: u32 = 3;

type Texel = [f32; 4];

struct Blade {
    x: f32,
    y: f32,
    angle: f32,
    /// Half length and half width, in texels.
    long: f32,
    wide: f32,
    height: f32,
    lean: [f32; 2],
    tint: f32,
}

/// Lay the shapes from the lowest to the highest, wrapping at the edges.
fn lay(mut shapes: Vec<Blade>, dome: bool, floor: Texel) -> Vec<Texel> {
    shapes.sort_by(|a, b| a.height.total_cmp(&b.height));
    let mut out = vec![floor; SIZE * SIZE];
    for b in &shapes {
        let (sin, cos) = b.angle.sin_cos();
        let reach = b.long.max(b.wide).ceil() as i32;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (fx, fy) = (dx as f32, dy as f32);
                let s = (fx * cos + fy * sin) / b.long;
                let t = (-fx * sin + fy * cos) / b.wide;
                // Leaves come to a point, pebbles are round.
                let edge = if dome { (1.0 - s * s).max(0.0).sqrt() } else { (1.0 - s * s).max(0.0) * (1.0 - 0.25 * s) };
                if s.abs() >= 1.0 || t.abs() >= edge {
                    continue;
                }
                let (along, across, rise, rib) = if dome {
                    (s * 0.8, t * 0.8, 0.35 * (1.0 - s * s - t * t).max(0.0).sqrt(), 0.0)
                } else {
                    // Folded along the middle, curling down to the tip.
                    let fold = 0.45 * t.signum() * (t.abs() * 8.0).min(1.0);
                    let rib = if t.abs() < 0.12 { 0.12 } else { 0.0 };
                    (s * 0.35, fold, 0.12 * (1.0 - s * s) - 0.05 * t.abs(), rib)
                };
                let nx = along * cos - across * sin + b.lean[0];
                let ny = along * sin + across * cos + b.lean[1];
                let x = (b.x as i32 + dx).rem_euclid(SIZE as i32) as usize;
                let y = (b.y as i32 + dy).rem_euclid(SIZE as i32) as usize;
                out[y * SIZE + x] =
                    [nx.clamp(-1.0, 1.0), ny.clamp(-1.0, 1.0), (b.height * 0.8 + rise).clamp(0.0, 1.0), (b.tint + rib).clamp(0.0, 1.0)];
            }
        }
    }
    out
}

fn scatter(rng: &mut Rng, count: usize, mut shape: impl FnMut(&mut Rng) -> Blade) -> Vec<Blade> {
    (0..count).map(|_| shape(rng)).collect()
}

fn layers(mut each: impl FnMut(Vec<Texel>)) {
    let mut rng = Rng::new(77);
    let size = SIZE as f32;
    let spread = |r: &mut Rng, by: f32| (r.unit() - 0.5) * 2.0 * by;
    let leaves = scatter(&mut rng, 9000, |r| {
        let long = 15.0 + 9.0 * r.unit();
        Blade {
            x: r.unit() * size,
            y: r.unit() * size,
            angle: r.unit() * std::f32::consts::TAU,
            long,
            wide: long * (0.42 + 0.14 * r.unit()),
            height: r.unit(),
            lean: [spread(r, 0.55), spread(r, 0.55)],
            tint: 0.15 + 0.6 * r.unit(),
        }
    });
    let gravel = scatter(&mut rng, 16000, |r| {
        let long = 5.0 + 9.0 * r.unit() * r.unit();
        Blade {
            x: r.unit() * size,
            y: r.unit() * size,
            angle: r.unit() * std::f32::consts::TAU,
            long,
            wide: long * (0.65 + 0.35 * r.unit()),
            height: r.unit(),
            lean: [spread(r, 0.15), spread(r, 0.15)],
            tint: r.unit(),
        }
    });
    let grass = scatter(&mut rng, 26000, |r| Blade {
        x: r.unit() * size,
        y: r.unit() * size,
        angle: r.unit() * std::f32::consts::TAU,
        long: 14.0 + 16.0 * r.unit(),
        wide: 1.8 + 1.2 * r.unit(),
        height: r.unit(),
        lean: [spread(r, 0.5), spread(r, 0.5)],
        tint: r.unit() * 0.8,
    });
    // One at a time, as each is large.
    each(lay(leaves, false, [0.0, 0.0, 0.0, 0.2]));
    each(lay(gravel, true, [0.0, 0.0, 0.0, 0.3]));
    each(lay(grass, false, [0.0, 0.0, 0.0, 0.2]));
}

/// Every layer with its smaller copies, as bytes: `[layer][level]`.
pub fn pictures() -> Vec<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    layers(|mut picture| {
        let mut size = SIZE;
        let mut levels = Vec::new();
        loop {
            levels.push(
                picture
                    .iter()
                    .flat_map(|t| [t[0] * 0.5 + 0.5, t[1] * 0.5 + 0.5, t[2], t[3]].map(|v| (v * 255.0 + 0.5) as u8))
                    .collect(),
            );
            if size == 1 { break; }
            let half = size / 2;
            // Each reads only from where it stands or beyond, so this can be in place.
            for i in 0..half * half {
                let (x, y) = (i % half * 2, i / half * 2);
                picture[i] = std::array::from_fn(|k| {
                    (picture[y * size + x][k]
                        + picture[y * size + x + 1][k]
                        + picture[(y + 1) * size + x][k]
                        + picture[(y + 1) * size + x + 1][k])
                        / 4.0
                });
            }
            picture.truncate(half * half);
            size = half;
        }
        out.push(levels);
    });
    out
}
