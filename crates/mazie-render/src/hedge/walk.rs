//! A walk along one way through the maze, at eye level. No graphics calls.

use super::Pose;

/// Points this far apart along the path, in cells.
const STEP: f64 = 0.02;
/// The height of the eyes in cells, and in degrees how far up from level they look
/// and how much they take in.
const EYE: f64 = 0.68;
const PITCH: f64 = -3.0;
const VIEW: f64 = 64.0;
/// The walker looks towards the path from here to there ahead.
const LOOK: (f64, f64) = (0.35, 1.25);
/// The heading is averaged over this many cells each way, twice, so that a turn
/// starts well before its bend and ends well after, and close bends run together.
const EASE: f64 = 1.15;
/// Only a little slower through bends, coming on over several cells.
const SLOWER: f64 = 0.25;

pub struct Walk {
    points: Vec<[f64; 2]>,
    /// Radians clockwise from north, never jumping round.
    headings: Vec<f64>,
    /// The share of the usual speed to go at.
    pace: Vec<f64>,
}

fn blur(values: &[f64], cells: f64) -> Vec<f64> {
    let reach = (cells / STEP) as isize;
    let last = values.len() as isize - 1;
    let mut values = values.to_vec();
    for _ in 0..2 {
        let mut sums = vec![0.0; values.len() + 1];
        for (i, v) in values.iter().enumerate() {
            sums[i + 1] = sums[i] + v;
        }
        values = (0..=last)
            .map(|i| {
                let (a, b) = (i - reach, i + reach);
                // The ends stand still beyond.
                let before = (-a).max(0) as f64 * values[0];
                let after = (b - last).max(0) as f64 * values[last as usize];
                let inside = sums[(b.min(last) + 1) as usize] - sums[a.max(0) as usize];
                (before + inside + after) / (2 * reach + 1) as f64
            })
            .collect();
    }
    values
}

fn blur_points(points: &[[f64; 2]], cells: f64) -> Vec<[f64; 2]> {
    let [x, y] = [0, 1].map(|k| blur(&points.iter().map(|p| p[k]).collect::<Vec<_>>(), cells));
    x.into_iter().zip(y).map(|(x, y)| [x, y]).collect()
}

/// Which way to face at each point to look a little ahead.
fn headings(points: &[[f64; 2]]) -> Vec<f64> {
    let last = points.len() - 1;
    let (near, far) = ((LOOK.0 / STEP) as usize, (LOOK.1 / STEP) as usize);
    let end = {
        let (a, b) = (points[last - near], points[last]);
        [(b[0] - a[0]) / near as f64, (b[1] - a[1]) / near as f64]
    };
    // The path runs straight on past its end.
    let point = |i: usize| -> [f64; 2] {
        let over = i.saturating_sub(last) as f64;
        std::array::from_fn(|k| points[i.min(last)][k] + end[k] * over)
    };
    let mut out: Vec<f64> = Vec::with_capacity(points.len());
    for i in 0..=last {
        let (mut x, mut y) = (0.0, 0.0);
        for j in i + near..=i + far {
            let p = point(j);
            x += p[0] - points[i][0];
            y += p[1] - points[i][1];
        }
        let mut heading = x.atan2(-y);
        if let Some(&before) = out.last() {
            let turn = std::f64::consts::TAU;
            heading += ((before - heading) / turn).round() * turn;
        }
        out.push(heading);
    }
    blur(&out, EASE)
}

impl Walk {
    /// Through these places, a cell apart.
    pub fn along(middles: Vec<[f64; 2]>) -> Walk {
        // Straight across a cell, or a quarter circle about its inner corner.
        let half = |a: [f64; 2], b: [f64; 2]| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let mut rough = vec![middles[0]];
        for three in middles.windows(3) {
            let (a, b) = (half(three[0], three[1]), half(three[1], three[2]));
            let straight = (three[0][0] - three[2][0]).abs() < 0.1 || (three[0][1] - three[2][1]).abs() < 0.1;
            for i in 0..=100 {
                let t = i as f64 / 100.0;
                rough.push(if straight {
                    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
                } else {
                    let corner: [f64; 2] = std::array::from_fn(|k| a[k] + b[k] - three[1][k]);
                    let (sin, cos) = (t * std::f64::consts::FRAC_PI_2).sin_cos();
                    std::array::from_fn(|k| corner[k] + (a[k] - corner[k]) * cos + (b[k] - corner[k]) * sin)
                });
            }
        }
        rough.push(middles[middles.len() - 1]);

        // Points evenly spaced along that.
        let mut points = vec![rough[0]];
        let mut over = 0.0;
        for pair in rough.windows(2) {
            let (dx, dy) = (pair[1][0] - pair[0][0], pair[1][1] - pair[0][1]);
            let long = dx.hypot(dy);
            let mut at = STEP - over;
            while at <= long {
                points.push([pair[0][0] + dx * at / long, pair[0][1] + dy * at / long]);
                at += STEP;
            }
            over = long - (at - STEP);
        }
        // Eases into bends rather than starting them at once.
        let points = blur_points(&points, 0.12);
        let turned = headings(&points);
        let steep: Vec<f64> = (0..turned.len())
            .map(|i| (turned[(i + 1).min(turned.len() - 1)] - turned[i]).abs().to_degrees() / STEP)
            .collect();
        let pace = blur(&steep, 1.2).into_iter().map(|t| 1.0 - SLOWER * (t / 70.0).min(1.0)).collect();
        Walk { pace, headings: turned, points }
    }

    /// In cells.
    pub fn length(&self) -> f64 {
        (self.points.len() - 1) as f64 * STEP
    }

    /// How far along this and `other` keep together.
    pub fn together(&self, other: &Walk) -> f64 {
        let near = |(a, b): &(&[f64; 2], &[f64; 2])| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.004;
        self.points.iter().zip(&other.points).take_while(near).count() as f64 * STEP
    }

    pub fn point(&self, s: f64) -> [f64; 2] {
        self.points[((s / STEP) as usize).min(self.points.len() - 1)]
    }

    /// Cells a second at `s` along, starting from `a` and stopping at `b`, where
    /// `usual` is the speed on the straight.
    pub fn speed(&self, s: f64, a: f64, b: f64, usual: f64) -> f64 {
        let i = ((s / STEP) as usize).min(self.pace.len() - 1);
        let ease = ((s - a).min(b - s) / 1.5).clamp(0.02, 1.0).sqrt();
        usual * self.pace[i] * ease
    }

    /// The camera at `s` along.
    pub fn camera(&self, s: f64) -> Pose {
        let at = (s / STEP).clamp(0.0, (self.points.len() - 1) as f64);
        let i = (at as usize).min(self.points.len() - 2);
        let mix = |a: f64, b: f64| a + (b - a) * (at - i as f64);
        let [x, y] = [0, 1].map(|k| mix(self.points[i][k], self.points[i + 1][k]));
        [x, y, EYE, mix(self.headings[i], self.headings[i + 1]).to_degrees(), PITCH, VIEW]
    }
}
