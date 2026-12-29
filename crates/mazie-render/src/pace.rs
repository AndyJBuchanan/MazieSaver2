//! The timetable of a followed search: how long each step takes, and how far the
//! view pulls back. The search is known in advance, so the view can start to
//! pull back before a long run back begins. Plain arithmetic.

use mazie_core::Event;

/// Steps a second, entering a cell or backing out of one being a step each.
const STEPS_PER_SECOND: f64 = 10.0;
const SHORTEST: f64 = 6.0;
/// Longer searches go faster throughout.
const LONGEST: f64 = 150.0;

/// A run back of more than this many steps speeds up...
const FAST_AFTER: f64 = 8.0;
/// ...reaching full speed at this many.
const FASTEST_AT: f64 = 32.0;
const FASTEST: f64 = 4.0;
/// Steps taken to speed up at the start of a run, and to slow down at its end.
const RAMP: f64 = 6.0;

/// A run back of more than this many steps pulls the view back...
const PULL_AFTER: f64 = 12.0;
/// ...as far as it goes at this many.
const FURTHEST_AT: f64 = 24.0;
/// How many times more is seen across the screen then.
const FURTHEST: f64 = 1.5;
/// The view starts out this long before a run, and stays this long after it.
const LEAD_SECONDS: f64 = 1.0;
const TAIL_SECONDS: f64 = 0.5;
/// The pull-back is kept at this spacing, and smoothed twice over this many
/// samples each way.
const SAMPLE_SECONDS: f64 = 0.1;
const SMOOTHING: usize = 5;

pub(crate) struct Timetable {
    /// When each step ends, in seconds.
    ends: Vec<f64>,
    /// How far back the view is (0 to 1), every `SAMPLE_SECONDS`.
    pulls: Vec<f64>,
}

/// How far `x` is from `lo` (0) to `hi` (1).
fn part(x: f64, lo: f64, hi: f64) -> f64 {
    ((x - lo) / (hi - lo)).clamp(0.0, 1.0)
}

impl Timetable {
    /// `search` is the visits and abandons, and must not be empty. `speed` is how many
    /// times faster than usual.
    pub fn new(search: &[Event], speed: f64) -> Timetable {
        let back = |e: &Event| matches!(e, Event::Abandon(_));
        let mut ends = Vec::with_capacity(search.len());
        // Unbroken runs back: first step and number of steps.
        let mut runs = Vec::new();
        let mut time = 0.0;
        for run in search.chunk_by(|a, b| back(a) == back(b)) {
            let length = run.len() as f64;
            let backing = back(&run[0]);
            if backing {
                runs.push((ends.len(), run.len()));
            }
            let extra =
                if backing { (FASTEST - 1.0) * part(length, FAST_AFTER, FASTEST_AT) } else { 0.0 };
            for i in 0..run.len() {
                let nearer_end = (i + 1).min(run.len() - i) as f64;
                time += 1.0 / (STEPS_PER_SECOND * (1.0 + extra * part(nearer_end, 0.0, RAMP)));
                ends.push(time);
            }
        }
        let scale = time.clamp(SHORTEST, LONGEST) / time / speed;
        for end in &mut ends {
            *end *= scale;
        }

        let mut pulls = vec![0.0f64; (time * scale / SAMPLE_SECONDS) as usize + 2];
        let last = pulls.len() - 1;
        for (first, length) in runs {
            let far = part(length as f64, PULL_AFTER, FURTHEST_AT);
            if far == 0.0 {
                continue;
            }
            let start = first.checked_sub(1).map_or(0.0, |k| ends[k]);
            let from = ((start - LEAD_SECONDS).max(0.0) / SAMPLE_SECONDS) as usize;
            let to = ((ends[first + length - 1] + TAIL_SECONDS) / SAMPLE_SECONDS) as usize;
            for pull in &mut pulls[from.min(last)..=to.min(last)] {
                *pull = pull.max(far);
            }
        }
        for _ in 0..2 {
            let raw = pulls.clone();
            for (i, pull) in pulls.iter_mut().enumerate() {
                let around = i as isize - SMOOTHING as isize..=(i + SMOOTHING) as isize;
                let sum: f64 = around.map(|j| raw[j.clamp(0, last as isize) as usize]).sum();
                *pull = sum / (2 * SMOOTHING + 1) as f64;
            }
        }
        Timetable { ends, pulls }
    }

    pub fn seconds(&self) -> f64 {
        self.ends[self.ends.len() - 1]
    }

    /// Steps done by `time`, with the part done of the one in hand.
    pub fn position(&self, time: f64) -> f64 {
        let step = self.ends.partition_point(|&end| end <= time);
        if step == self.ends.len() {
            return step as f64;
        }
        let start = step.checked_sub(1).map_or(0.0, |k| self.ends[k]);
        step as f64 + (time - start).max(0.0) / (self.ends[step] - start)
    }

    /// When `position` is reached.
    #[cfg(test)]
    pub fn time_of(&self, position: f64) -> f64 {
        let step = (position as usize).min(self.ends.len() - 1);
        let start = step.checked_sub(1).map_or(0.0, |k| self.ends[k]);
        start + (position - step as f64) * (self.ends[step] - start)
    }

    /// How many times more to see across the screen at `time`: 1 or more.
    pub fn pull(&self, time: f64) -> f64 {
        let at = (time / SAMPLE_SECONDS).clamp(0.0, (self.pulls.len() - 1) as f64);
        let i = (at as usize).min(self.pulls.len() - 2);
        let far = self.pulls[i] + (self.pulls[i + 1] - self.pulls[i]) * (at - i as f64);
        FURTHEST.powf(far)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs of visits and abandons, by turns.
    fn search(runs: &[usize]) -> Vec<Event> {
        runs.iter()
            .enumerate()
            .flat_map(|(i, &n)| {
                let event = if i % 2 == 0 { Event::Visit(0) } else { Event::Abandon(0) };
                std::iter::repeat_n(event, n)
            })
            .collect()
    }

    #[test]
    fn long_runs_back_go_faster() {
        let table = Timetable::new(&search(&[100, 4, 100, 40, 100]), 1.0);
        let step = |k: usize| table.time_of(k as f64 + 1.0) - table.time_of(k as f64);
        // Forwards and short runs keep the usual pace.
        for k in [0, 99, 100, 103, 104, 203, 244, 343] {
            assert!((step(k) - 0.1).abs() < 1e-9, "step {k}");
        }
        // The long run speeds up, runs at full speed and slows down.
        assert!(step(204) < 0.1 && step(205) < step(204));
        assert!((step(224) - 0.025).abs() < 1e-9);
        assert!((step(243) - step(204)).abs() < 1e-9);
        for position in [0.0, 12.5, 223.25, 343.75] {
            assert!((table.position(table.time_of(position)) - position).abs() < 1e-9);
        }
        assert_eq!(table.position(table.seconds()), 344.0);
    }

    #[test]
    fn the_view_pulls_back_ahead_of_a_long_run() {
        let table = Timetable::new(&search(&[100, 4, 100, 40, 100]), 1.0);
        let (start, end) = (table.time_of(204.0), table.time_of(244.0));
        assert_eq!(table.pull(0.0), 1.0);
        assert_eq!(table.pull(table.time_of(100.0)), 1.0);
        assert!(table.pull(start) > 1.2, "{}", table.pull(start));
        assert!((table.pull((start + end) / 2.0) - FURTHEST).abs() < 1e-9);
        assert_eq!(table.pull(table.seconds()), 1.0);
        // Never a lurch.
        let mut last = 1.0;
        for frame in 0..(table.seconds() * 60.0) as usize {
            let pull = table.pull(frame as f64 / 60.0);
            assert!((pull / last).ln().abs() < 0.01);
            last = pull;
        }
    }

    #[test]
    fn length_stays_within_limits() {
        assert_eq!(Timetable::new(&search(&[10]), 1.0).seconds(), SHORTEST);
        assert!((Timetable::new(&search(&[900]), 1.0).seconds() - 90.0).abs() < 1e-6);
        assert!((Timetable::new(&search(&[5000]), 1.0).seconds() - LONGEST).abs() < 1e-6);
    }
}
