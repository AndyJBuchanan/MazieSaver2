//! A whole round: overhead, down to the entrance, the search at eye level,
//! backing out of short wrong turns and lifting over the hedges from a long one,
//! and up again at the end. No graphics calls.

use super::{Pose, walk::Walk};
use crate::Phase;
use mazie_core::{Grown, Rng};
use std::sync::Arc;

const SPEED: f64 = 1.6;
/// The fastest turn, in degrees a second.
const TURN: f64 = 64.0;
const HOLD: f64 = 2.5;
const SWOOP: f64 = 6.5;
const RISE: f64 = 6.5;
const LAST: f64 = 6.0;
/// Fading in from black at the start, and out at the end.
const FADE: f64 = 1.0;
const FRAME: f64 = 1.0 / 120.0;
/// Backed out of when no further than this, in cells.
const SHORT: f64 = 4.6;
/// Starts the new way this far before it parts from the old.
const BEFORE: f64 = 0.35;

enum Part {
    /// Standing still overhead.
    Still,
    /// Down from overhead, or up to it.
    Drop { low: Pose, up: bool },
    /// Which walk, and how far along it at each `FRAME`.
    Walk { walk: Arc<Walk>, along: Vec<f64> },
    /// Backwards along a walk, turning besides by `turn` to face the new way.
    Back { walk: Arc<Walk>, a: f64, b: f64, turn: f64 },
    Lift { a: Pose, b: Pose },
}

pub struct Tour {
    /// Each with its start and length in seconds.
    parts: Vec<(f64, f64, Part)>,
    /// Cells across and down.
    maze: [f64; 2],
    /// Petals: place, when laid, when gone.
    pub trail: Vec<([f64; 2], f64, f64)>,
    /// Cells walked back over, for each way of going back.
    backs: Vec<f64>,
    lifts: Vec<f64>,
    /// In seconds.
    longest_back: f64,
    /// Bends in all that is walked, and quick left-right-lefts among them.
    bends: usize,
    wiggles: usize,
    walked: f64,
    /// Cells on the answer, and bends in it.
    answer: (usize, usize),
}

/// Starts and stops without a jerk.
fn ease(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (6.0 * t - 15.0) + 10.0)
}

fn nearest_turn(a: f64, b: f64) -> f64 {
    a + (b - a + 180.0).rem_euclid(360.0) - 180.0
}

/// The whole maze from above, whatever the screen's shape (its width over its
/// height). Its long side runs up a tall screen.
fn overhead([w, h]: [f64; 2], shape: f64) -> Pose {
    let turned = shape < 1.0;
    let (across, down) = if turned { (h, w) } else { (w, h) };
    // Far enough off for both sides, with some lawn round them.
    let high = 16.5 / 9.0 * down.max(across / shape);
    // Stands a little back from the middle, as it does not look straight down.
    let back = 0.1 * high / 16.5;
    // Turned this way, the light comes from the top left.
    let (x, y, heading) = if turned { (w / 2.0 + back, h / 2.0, -90.0) } else { (w / 2.0, h / 2.0 + back, 0.0) };
    [x, y, high, heading, -88.0, 40.0]
}

impl Part {
    fn pose(&self, t: f64, length: f64, high: &Pose) -> Pose {
        let mix = |a: f64, b: f64, k: f64| a + (b - a) * k;
        match self {
            Part::Still => *high,
            Part::Drop { low, up } => {
                let t = if *up { 1.0 - (t / length).powf(0.75) } else { t / length };
                // Over the opening first, then down to it.
                // Going up, back over the hedges as soon as it is clear of them.
                let (over, down) = (if *up { ease(t / 0.86) } else { ease(t * 1.25) }, ease(t));
                let mut p: Pose = std::array::from_fn(|k| mix(high[k], low[k], down));
                for k in 0..2 {
                    p[k] = mix(high[k], low[k], over);
                }
                p[2] = (high[2].ln() + (low[2].ln() - high[2].ln()) * down).exp();
                p[3] = mix(high[3], nearest_turn(high[3], low[3]), down);
                // Looks up from the ground late, so the maze stays in view.
                p[4] = mix(high[4], low[4], down.powf(if *up { 5.0 } else { 1.4 }));
                p
            }
            Part::Walk { walk, along } => {
                let i = ((t / FRAME) as usize).min(along.len() - 1);
                let j = (i + 1).min(along.len() - 1);
                walk.camera(mix(along[i], along[j], (t / FRAME).fract()))
            }
            Part::Back { walk, a, b, turn } => {
                let t = ease(t / length);
                let mut p = walk.camera(mix(*a, *b, t));
                p[3] += turn * t;
                p
            }
            Part::Lift { a, b } => {
                let t = t / length;
                let far = (a[0] - b[0]).hypot(a[1] - b[1]);
                let high = ease(t / 0.36).min(ease((1.0 - t) / 0.36));
                let across = ease((t - 0.17) / 0.66);
                [
                    mix(a[0], b[0], across),
                    mix(a[1], b[1], across),
                    mix(a[2], 2.6 + 0.16 * far, high),
                    mix(a[3], nearest_turn(a[3], b[3]), ease(t)),
                    mix(a[4], -56.0, high),
                    mix(a[5], 58.0, high),
                ]
            }
        }
    }
}

/// Bends, each with how many cells after the one before and which way it goes.
fn bends(path: &[[f64; 2]]) -> Vec<(usize, f64)> {
    let mut last = 0;
    let mut out = Vec::new();
    for (i, p) in path.windows(3).enumerate() {
        let cross = (p[1][0] - p[0][0]) * (p[2][1] - p[1][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[1][0]);
        if cross.abs() > 0.1 {
            out.push((i - last, cross.signum()));
            last = i;
        }
    }
    out
}

impl Tour {
    pub fn new(grown: &Grown) -> Tour {
        let (maze, tries) = (&grown.maze, &grown.tries);
        let middle = |c: usize| [(c % maze.width) as f64 + 0.5, (c / maze.width) as f64 + 0.5];
        let mut tour = Tour { parts: Vec::new(), maze: [maze.width as f64, maze.height as f64], trail: Vec::new(), backs: Vec::new(), lifts: Vec::new(), longest_back: 0.0, bends: 0, wiggles: 0, walked: 0.0, answer: (0, 0) };
        let mut now = 0.0;
        let mut add = |parts: &mut Vec<_>, length: f64, part: Part| {
            parts.push((now, length, part));
            now += length;
            now
        };
        let route = &tries[tries.len() - 1];
        tour.answer = (route.len(), route.windows(3).filter(|r| r[0] as isize - r[1] as isize != r[1] as isize - r[2] as isize).count());
        let paths: Vec<Vec<[f64; 2]>> = tries.iter().enumerate().map(|(i, cells)| {
            let mut path: Vec<[f64; 2]> = cells.iter().map(|&c| middle(c)).collect();
            let [x, y] = path[0];
            path.splice(0..0, [[x, y + 2.0], [x, y + 1.0]]);
            let n = path.len();
            if i == tries.len() - 1 {
                let [x, y] = path[n - 1];
                path.push([x, y - 1.0]);
                path.push([x, y - 1.6]);
            } else {
                // Stops short of the hedge that blocks the way.
                path[n - 1] = std::array::from_fn(|k| path[n - 2][k] + 0.75 * (path[n - 1][k] - path[n - 2][k]));
            }
            path
        }).collect();
        for (i, path) in paths.iter().enumerate() {
            // Only what is new in this try, and the bend into it.
            let same = if i == 0 { 0 } else { path.iter().zip(&paths[i - 1]).take_while(|(a, b)| a == b).count().saturating_sub(2) };
            let bends = bends(&path[same..]);
            tour.bends += bends.len();
            tour.wiggles += bends.windows(3).filter(|b| b[1].0 == 1 && b[2].0 == 1 && b[0].1 != b[1].1 && b[1].1 != b[2].1).count();
        }
        let walks: Vec<Arc<Walk>> = paths.into_iter().map(|p| Arc::new(Walk::along(p))).collect();
        let mut rng = Rng::new(9);
        // Petals still lying on the way being tried, and how far along each is.
        let mut lying: Vec<(usize, f64)> = Vec::new();
        let (mut start, mut parted) = (0.0, 0.0);
        let low = walks[0].camera(0.0);
        add(&mut tour.parts, HOLD, Part::Still);
        add(&mut tour.parts, SWOOP, Part::Drop { low, up: false });
        for (i, walk) in walks.iter().enumerate() {
            let end = walk.length();
            let mut along = vec![start];
            let mut s: f64 = start;
            while s < end - 0.004 {
                s = (s + walk.speed(s, start, end, SPEED) * FRAME).min(end);
                along.push(s);
            }
            tour.walked += end - start;
            let length = (along.len() - 1) as f64 * FRAME;
            let began = add(&mut tour.parts, length, Part::Walk { walk: walk.clone(), along: along.clone() }) - length;
            // Petals fall just behind the walker.
            for step in (parted * 110.0) as usize..(end * 110.0) as usize {
                let s = step as f64 / 110.0;
                let at = walk.point(s);
                let time = began + along.partition_point(|&a| a < s) as f64 * FRAME + 0.5;
                let mut spread = || (rng.unit() + rng.unit() - 1.0) as f64 * 0.24;
                let place = [at[0] + spread(), at[1] + spread()];
                lying.push((tour.trail.len(), s));
                tour.trail.push((place, time, 1e6));
            }
            let last = walk.camera(end);
            let Some(next) = walks.get(i + 1) else {
                add(&mut tour.parts, RISE, Part::Drop { low: last, up: true });
                add(&mut tour.parts, LAST, Part::Still);
                break;
            };
            // Both ways are the same as far as here.
            parted = walk.together(next);
            start = (parted - BEFORE).max(0.0);
            let back = end - start;
            let pose = next.camera(start);
            let (length, part) = if back <= SHORT {
                tour.backs.push(back);
                let facing = walk.camera(start)[3];
                let part = Part::Back { walk: walk.clone(), a: end, b: start, turn: nearest_turn(facing, pose[3]) - facing };
                // As long as the turning needs.
                let headings: Vec<f64> = (0..=40).map(|i| part.pose(i as f64 / 40.0, 1.0, &pose)[3]).collect();
                let most = headings.windows(2).map(|h| (h[1] - h[0]).abs() * 40.0).fold(0.0, f64::max);
                let length = (1.2 + 0.7 * back).max(1.03 * most / TURN);
                tour.longest_back = tour.longest_back.max(length);
                (length, part)
            } else {
                tour.lifts.push(back);
                (4.6 + 0.3 * (last[0] - pose[0]).hypot(last[1] - pose[1]), Part::Lift { a: last, b: pose })
            };
            let backing = back <= SHORT;
            let began = add(&mut tour.parts, length, part) - length;
            // The petals of the way gone wrong blow away meanwhile, the last first.
            while let Some(&(petal, s)) = lying.last() {
                if s <= parted { break; }
                lying.pop();
                let share = if backing { 0.15 + 0.6 * (end - s) / (end - parted) } else { 0.45 + 0.3 * rng.unit() as f64 };
                tour.trail[petal].2 = tour.trail[petal].1.max(began) + length * share;
            }
        }
        tour
    }

    pub fn seconds(&self) -> f64 {
        self.parts.last().map_or(0.0, |p| p.0 + p.1)
    }

    /// How bright the picture is, from 0 to 1. Dark as the round begins and ends.
    pub fn light(&self, time: f64) -> f64 {
        ease(time.min(self.seconds() - time) / FADE)
    }

    /// The camera for a screen of this shape, its width over its height.
    pub fn camera(&self, time: f64, shape: f64) -> Pose {
        let i = self.parts.partition_point(|p| p.0 <= time).max(1) - 1;
        let (start, length, part) = &self.parts[i];
        part.pose((time - start).clamp(0.0, *length), *length, &overhead(self.maze, shape))
    }

    /// The phase of the round at a time.
    pub fn phase(&self, time: f64) -> Phase {
        let i = self.parts.partition_point(|p| p.0 <= time).max(1) - 1;
        self.phase_of(i)
    }

    fn phase_of(&self, i: usize) -> Phase {
        match self.parts[i].2 {
            Part::Still if i == 0 => Phase::Start,
            Part::Still => Phase::Hold,
            Part::Drop { up: false, .. } => Phase::Approach,
            Part::Drop { .. } => Phase::Return,
            _ => Phase::Solve,
        }
    }

    /// The time a fraction of the way through a phase, or at the start of the next
    /// if there is none of that name.
    pub fn time_in(&self, phase: Phase, fraction: f64) -> f64 {
        let spans = || self.parts.iter().enumerate().map(|(i, p)| (self.phase_of(i), p.0, p.0 + p.1));
        let found = spans().map(|s| s.0).find(|&p| p >= phase).unwrap_or(Phase::Hold);
        let start = spans().find(|s| s.0 == found).map_or(0.0, |s| s.1);
        let end = spans().filter(|s| s.0 == found).last().map_or(0.0, |s| s.2);
        if found == phase { start + (end - start) * fraction.clamp(0.0, 1.0) } else { start }
    }

    /// Why this maze will not do, if it will not.
    pub fn fault(&self) -> Option<&'static str> {
        let wrong = self.backs.len() + self.lifts.len();
        if !(2..=4).contains(&wrong) { return Some("number of wrong turns"); }
        if self.lifts.len() > 1 { return Some("more than one long way back"); }
        if self.lifts.iter().any(|&l| l < 7.0) { return Some("a middling way back"); }
        if self.answer.0 < 20 || self.answer.1 < 6 { return Some("answer too plain"); }
        if !(30.0..=62.0).contains(&self.walked) { return Some("walk too short or long"); }
        if self.wiggles > 0 { return Some("left-right-left"); }
        if self.bends as f64 > 0.36 * self.walked { return Some("too many bends"); }
        if self.longest_back > 5.0 { return Some("slow to back out"); }
        if self.fastest_turn() > 1.05 * TURN { return Some("turning too fast"); }
        None
    }

    /// The fastest turn at eye level, in degrees a second.
    fn fastest_turn(&self) -> f64 {
        let walks = self.parts.iter().filter(|p| matches!(p.2, Part::Back { .. } | Part::Walk { .. }));
        walks
            .flat_map(|(start, length, _)| (0..(length * 10.0) as usize).map(move |i| start + i as f64 * 0.1))
            .map(|t| (nearest_turn(self.camera(t, 1.6)[3], self.camera(t + 0.05, 1.6)[3]) - self.camera(t, 1.6)[3]).abs() * 20.0)
            .fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{good_maze, plants::Hedges};
    use super::*;

    const STEP: f64 = 1.0 / 60.0;

    #[test]
    fn a_round_goes_through_its_phases_in_order() {
        let (_, tour) = good_maze(1, None);
        let mut phases = Vec::new();
        for i in 0..(tour.seconds() / STEP) as usize {
            let phase = tour.phase(i as f64 * STEP);
            if phases.last() != Some(&phase) { phases.push(phase); }
        }
        assert_eq!(phases, [Phase::Start, Phase::Approach, Phase::Solve, Phase::Return, Phase::Hold]);
        assert!((50.0..130.0).contains(&tour.seconds()), "{}", tour.seconds());
        for phase in phases {
            assert_eq!(tour.phase(tour.time_in(phase, 0.5)), phase);
        }
        // Left out here, so the start of the next.
        assert_eq!(tour.time_in(Phase::Build, 0.5), tour.time_in(Phase::Approach, 0.0));
        assert_eq!(tour.time_in(Phase::Trace, 0.9), tour.time_in(Phase::Hold, 0.0));
    }

    #[test]
    fn the_view_never_jumps_nor_goes_through_a_hedge() {
        for (seed, shape) in (0..12).zip([1.6, 0.56, 1.0, 0.3, 3.6, 0.99].into_iter().cycle()) {
            let (maze, tour) = good_maze(seed, None);
            let hedges = Hedges::new(&maze);
            let mut last = tour.camera(0.0, shape);
            for i in 1..(tour.seconds() / STEP) as usize {
                let time = i as f64 * STEP;
                let pose = tour.camera(time, shape);
                let moved = (0..3).map(|k| (pose[k] - last[k]).powi(2)).sum::<f64>().sqrt();
                let turned = (nearest_turn(last[3], pose[3]) - last[3]).abs().max((pose[4] - last[4]).abs());
                // Quicker the higher it is.
                assert!(moved < 0.05 * (1.0 + pose[2]), "seed {seed}: moved {moved} at {time}");
                assert!(turned < 1.6, "seed {seed}: turned {turned} at {time}");
                let gap = hedges.clipped([pose[0] as f32, pose[1] as f32, pose[2] as f32]);
                assert!(gap > 0.12, "seed {seed}: {gap} from a hedge at {time}");
                last = pose;
            }
        }
    }

    #[test]
    fn the_whole_maze_is_in_view_overhead_on_any_screen() {
        let (_, tour) = good_maze(1, None);
        let [w, h] = tour.maze;
        for i in 0..=400 {
            let shape = 0.25 * 16f64.powf(i as f64 / 400.0);
            for time in [0.0, HOLD, tour.seconds() - LAST, tour.seconds()] {
                let [x, y, z, heading, pitch, view] = tour.camera(time, shape);
                let ((hs, hc), (ps, pc)) = (heading.to_radians().sin_cos(), pitch.to_radians().sin_cos());
                let tan = (view / 2.0).to_radians().tan();
                let mut most = 0.0f64;
                // To the outside of the hedges, and their shoots.
                for (cx, cy) in [(-0.3, -0.3), (w + 0.3, -0.3), (-0.3, h + 0.3), (w + 0.3, h + 0.3)] {
                    for cz in [0.0, 1.1] {
                        let q = [cx - x, cy - y, cz - z];
                        let ahead = q[0] * hs * pc - q[1] * hc * pc + q[2] * ps;
                        let right = q[0] * hc + q[1] * hs;
                        let up = -q[0] * hs * ps + q[1] * hc * ps + q[2] * pc;
                        assert!(ahead > 0.0);
                        most = most.max((right / ahead / tan / shape).abs()).max((up / ahead / tan).abs());
                    }
                }
                assert!((0.75..1.0).contains(&most), "shape {shape}: reaches {most} of the way out");
            }
        }
        // As it was agreed on the Mac's own screen.
        assert_eq!(tour.camera(0.0, 2940.0 / 1846.0), [7.0, 4.6, 16.5, 0.0, -88.0, 40.0]);
    }

    #[test]
    fn rounds_fade_in_and_out() {
        let (_, tour) = good_maze(1, None);
        let end = tour.seconds();
        assert_eq!([0.0, end].map(|t| tour.light(t)), [0.0, 0.0]);
        // Fully lit for all of the movement, and most of the time overhead.
        assert!((0..=1000).all(|i| tour.light(FADE + (end - 2.0 * FADE) * i as f64 / 1000.0) > 0.9999));
        assert!((1..=60).all(|i| (tour.light(i as f64 / 60.0) - tour.light((i - 1) as f64 / 60.0)).abs() < 0.04));
    }

    #[test]
    fn wrong_turns_are_few_and_mostly_backed_out_of() {
        for seed in 0..40 {
            let (_, tour) = good_maze(seed, None);
            assert_eq!(tour.fault(), None);
            assert!(tour.lifts.len() <= 1 && !tour.backs.is_empty(), "seed {seed}");
        }
    }

    /// The app numbers its rounds one after another.
    #[test]
    fn seeds_next_to_each_other_give_different_mazes() {
        let mazes: Vec<Vec<u8>> = (0..20).map(|seed| good_maze(seed, None).0.cells).collect();
        assert!(mazes.windows(2).all(|m| m[0] != m[1]));
    }

    #[test]
    fn petals_fall_on_the_answer_and_stay() {
        let (maze, tour) = good_maze(3, None);
        let end = tour.seconds();
        let stay = tour.trail.iter().filter(|p| p.2 > end).count();
        assert!(stay > 1000 && stay < tour.trail.len());
        assert!(tour.trail.iter().all(|(_, laid, gone)| *laid > 0.0 && gone >= laid));
        assert!(maze.cells.len() == 126);
    }
}
