//! How the followed view moves. Plain arithmetic, no graphics calls.
//!
//! The route is known in advance, so the camera aims at the average of the
//! route a few cells behind and ahead of the head. That rounds off the turns
//! without lagging, and depends only on how far along the head is.

use crate::view::Camera;

/// Cells visible along the screen's longer side.
const CELLS_ACROSS: f64 = 24.0;
/// The aim is averaged over this many cells each way.
const WINDOW: f64 = 6.0;
/// How far the 3D view leans from straight down, in radians (25 degrees).
pub(crate) const TILT: f32 = 0.436;
/// The most the 3D view turns either way from north up (20 degrees).
pub(crate) const TURN: f32 = 0.349;
/// Eastward cells per cell travelled which give about three quarters of the
/// full turn.
const TURN_LEAN: f64 = 0.25;
/// Cells of wall and perspective to leave round the whole maze in 3D.
const ROOM: f32 = 1.0;
/// How far past the maze's edge the view may show, in cells.
const MARGIN: f64 = 1.0;
/// The camera starts slowing this many cells before it stops at an edge.
const EASE: f64 = 3.0;

/// The line the camera follows: a point for each cell the head goes through.
pub(crate) struct Track {
    points: Vec<[f64; 2]>,
    /// The integral of the line from its start to each point.
    sums: Vec<[f64; 2]>,
}

impl Track {
    /// `points` must not be empty.
    pub fn new(points: Vec<[f64; 2]>) -> Track {
        let mut sum = [0.0; 2];
        let mut sums = Vec::with_capacity(points.len());
        sums.push(sum);
        for pair in points.windows(2) {
            sum = std::array::from_fn(|k| sum[k] + (pair[0][k] + pair[1][k]) / 2.0);
            sums.push(sum);
        }
        Track { points, sums }
    }

    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// The integral from 0 to `s` cells along, the ends standing still beyond.
    fn integral(&self, s: f64) -> [f64; 2] {
        let last = self.points.len() - 1;
        let first = self.points[0];
        if s <= 0.0 {
            return std::array::from_fn(|k| first[k] * s);
        }
        if s >= last as f64 {
            let (end, sum) = (self.points[last], self.sums[last]);
            return std::array::from_fn(|k| sum[k] + end[k] * (s - last as f64));
        }
        let (i, f) = (s as usize, s.fract());
        let (a, b, sum) = (self.points[i], self.points[i + 1], self.sums[i]);
        std::array::from_fn(|k| sum[k] + a[k] * f + (b[k] - a[k]) * f * f / 2.0)
    }

    fn smoothed(&self, s: f64) -> [f64; 2] {
        let (a, b) = (self.integral(s - WINDOW), self.integral(s + WINDOW));
        std::array::from_fn(|k| (b[k] - a[k]) / (2.0 * WINDOW))
    }

    /// How far to turn towards the way of travel at `s`: positive to the east.
    /// Only east and west count, there being no turning right round to go
    /// south. `window` is how many cells each way to look back and ahead.
    pub fn turn(&self, s: f64, window: f64) -> f32 {
        // Two averages rather than two points, so that it starts and stops
        // turning gently.
        let mean = |from: f64| (self.integral(from + window)[0] - self.integral(from)[0]) / window;
        let east = (mean(s) - mean(s - window)) / window;
        TURN * (east / TURN_LEAN).tanh() as f32
    }

    /// Close in on the head, `s` cells along the track. `pull` (1 or more) is
    /// how many times more than usual to see across the screen.
    pub fn follow(&self, s: f64, pull: f64, maze: (usize, usize), screen: (u32, u32)) -> Camera {
        let whole = Camera::whole(maze, screen);
        let across = CELLS_ACROSS * pull;
        let cell_px = (screen.0.max(screen.1) as f64 / across).max(whole.cell_px as f64);
        let aim = self.smoothed(s);
        let centre = [(aim[0], maze.0, screen.0), (aim[1], maze.1, screen.1)].map(|(x, size, px)| {
            let half = px as f64 / cell_px / 2.0;
            limit(x, half - MARGIN, size as f64 - half + MARGIN, size as f64 / 2.0) as f32
        });
        Camera { centre, cell_px: cell_px as f32, snap: false, tilt: 0.0, yaw: 0.0 }
    }
}

/// Keep `x` between `lo` and `hi`, easing into each; `middle` if there is no
/// room between them.
fn limit(x: f64, lo: f64, hi: f64, middle: f64) -> f64 {
    if hi <= lo {
        return middle;
    }
    let ease = EASE.min((hi - lo) / 2.0);
    if x < lo + ease {
        lo + ease * ((x - lo - ease) / ease).exp()
    } else if x > hi - ease {
        hi - ease * ((hi - ease - x) / ease).exp()
    } else {
        x
    }
}

/// The whole maze in 3D, from straight overhead, with room for the outer walls.
pub(crate) fn whole_solid(maze: (usize, usize), screen: (u32, u32)) -> Camera {
    let fit = (screen.0 as f32 / (maze.0 as f32 + ROOM)).min(screen.1 as f32 / (maze.1 as f32 + ROOM));
    Camera { cell_px: fit, snap: false, ..Camera::whole(maze, screen) }
}

/// Zoom from the whole view `a` (t of 0) to the close view `b` (t of 1), easing
/// at both ends.
pub(crate) fn between(a: Camera, b: Camera, t: f64) -> Camera {
    let t = t.clamp(0.0, 1.0);
    if t == 0.0 {
        return a;
    }
    let t = (t * t * (3.0 - 2.0 * t)) as f32;
    // Even steps of magnification.
    let cell_px = a.cell_px * (b.cell_px / a.cell_px).powf(t);
    // Moving the centre in step with the zoom keeps the target on a straight
    // line across the screen.
    let span = 1.0 / a.cell_px - 1.0 / b.cell_px;
    let k = if span.abs() < 1e-6 { t } else { (1.0 / a.cell_px - 1.0 / cell_px) / span };
    let centre = std::array::from_fn(|i| a.centre[i] + (b.centre[i] - a.centre[i]) * k);
    // The lean and turn come in with the zoom.
    let blend = |from: f32, to: f32| from + (to - from) * t;
    Camera { centre, cell_px, snap: false, tilt: blend(a.tilt, b.tilt), yaw: blend(a.yaw, b.yaw) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aim_is_smooth_and_stays_by_the_head() {
        // A staircase: right, down, right, down.
        let points: Vec<[f64; 2]> =
            (0..40).map(|i| [((i + 1) / 2) as f64, (i / 2) as f64]).collect();
        let track = Track::new(points.clone());
        let mut last = track.smoothed(0.0);
        for step in 0..=3900 {
            let s = step as f64 / 100.0;
            let aim = track.smoothed(s);
            let i = (s as usize).min(38);
            let head: [f64; 2] = std::array::from_fn(|k| {
                points[i][k] + (points[i + 1][k] - points[i][k]) * (s - i as f64)
            });
            for k in 0..2 {
                assert!((aim[k] - head[k]).abs() <= WINDOW / 2.0, "strayed at {s}");
                assert!((aim[k] - last[k]).abs() <= 0.0101, "jumped at {s}");
            }
            last = aim;
        }
        // A single point stays put.
        assert_eq!(Track::new(vec![[2.0, 3.0]]).smoothed(0.5), [2.0, 3.0]);
    }

    #[test]
    fn turns_towards_the_way_of_travel() {
        let line = |dx: f64, dy: f64| {
            Track::new((0..100).map(|i| [i as f64 * dx, i as f64 * dy]).collect())
        };
        assert!(line(1.0, 0.0).turn(50.0, 16.0) > 0.99 * TURN);
        assert!(line(-1.0, 0.0).turn(50.0, 16.0) < -0.99 * TURN);
        assert_eq!(line(0.0, 1.0).turn(50.0, 16.0), 0.0);
        // Nothing to turn to long before the start.
        assert_eq!(line(1.0, 0.0).turn(-50.0, 16.0), 0.0);
    }

    #[test]
    fn limit_eases_without_crossing() {
        let mut last = limit(-20.0, 5.0, 45.0, 25.0);
        for step in -2000..7000 {
            let x = limit(step as f64 / 100.0, 5.0, 45.0, 25.0);
            assert!((5.0..=45.0).contains(&x));
            assert!(x >= last && x - last <= 0.0101);
            last = x;
        }
        assert_eq!(limit(3.0, 8.0, 2.0, 5.0), 5.0);
    }

    #[test]
    fn zoom_starts_whole_and_ends_close() {
        let a = Camera::whole((80, 50), (2940, 1846));
        let b = Camera { centre: [10.0, 12.0], cell_px: 122.5, snap: false, tilt: TILT, yaw: TURN };
        let start = between(a, b, 0.0);
        assert_eq!((start.centre, start.cell_px, start.snap), (a.centre, a.cell_px, true));
        let end = between(a, b, 1.0);
        assert!((end.cell_px - b.cell_px).abs() < 0.01);
        assert!((0..2).all(|k| (end.centre[k] - b.centre[k]).abs() < 0.01));
        assert!((end.tilt - TILT).abs() < 1e-6 && (end.yaw - TURN).abs() < 1e-6);
        let half = between(a, b, 0.5);
        assert!((half.tilt - TILT / 2.0).abs() < 1e-6 && (half.yaw - TURN / 2.0).abs() < 1e-6);
    }
}
