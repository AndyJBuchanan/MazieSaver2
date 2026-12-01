//! How well the screensaver keeps up, as lines for the system log: one for each
//! maze, and one for each stretch of a phase of its round.

use std::collections::VecDeque;

/// A long phase is reported in stretches no longer than this.
const LONGEST_SECONDS: f64 = 30.0;
/// Shorter stretches say too little.
const SHORTEST_SECONDS: f64 = 1.0;

/// What a frame belongs to.
#[derive(Clone, PartialEq)]
pub struct At {
    pub seed: u64,
    pub phase: &'static str,
    /// Drawn smaller, the machine being slow.
    pub small: bool,
}

#[derive(Default)]
pub struct Report {
    at: Option<At>,
    time: f64,
    frames: u32,
    missed: u32,
    longest: f64,
    /// Time and frames towards the current whole second, and the fewest frames a
    /// second in any.
    second: (f64, u32),
    slowest: Option<f64>,
    lines: VecDeque<String>,
}

impl Report {
    /// Take in a frame `seconds` after the last; `shown` if it reached the
    /// screen. `maze` describes a maze not seen before.
    pub fn frame(&mut self, at: At, seconds: f64, shown: bool, maze: impl FnOnce() -> String) {
        let new_maze = self.at.as_ref().is_none_or(|last| last.seed != at.seed);
        if self.at.as_ref() != Some(&at) || self.time >= LONGEST_SECONDS {
            self.close();
            if new_maze {
                self.lines.push_back(maze());
            }
            self.at = Some(at);
        }
        self.time += seconds;
        self.longest = self.longest.max(seconds);
        if shown {
            self.frames += 1;
        } else {
            self.missed += 1;
        }
        self.second = (self.second.0 + seconds, self.second.1 + shown as u32);
        if self.second.0 >= 1.0 {
            let rate = self.second.1 as f64 / self.second.0;
            self.slowest = Some(self.slowest.map_or(rate, |slowest| slowest.min(rate)));
            self.second = (0.0, 0);
        }
    }

    /// End the stretch being counted.
    fn close(&mut self) {
        if let Some(at) = &self.at {
            if self.time >= SHORTEST_SECONDS {
                let average = self.frames as f64 / self.time;
                self.lines.push_back(format!(
                    "{}{}: {:.0} s, {average:.1} frames/s, slowest second {:.1}, longest gap {:.0} ms, {} not shown",
                    at.phase,
                    if at.small { " at half size" } else { "" },
                    self.time,
                    self.slowest.unwrap_or(average),
                    self.longest * 1000.0,
                    self.missed,
                ));
            }
        }
        (self.time, self.frames, self.missed, self.longest) = (0.0, 0, 0, 0.0);
        (self.second, self.slowest) = ((0.0, 0), None);
    }

    /// The next line not yet taken.
    pub fn take(&mut self) -> Option<String> {
        self.lines.pop_front()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_each_maze_and_phase() {
        let mut report = Report::default();
        let at = |seed, phase| At { seed, phase, small: false };
        for _ in 0..120 {
            report.frame(at(1, "solve"), 1.0 / 60.0, true, || "maze one".into());
        }
        assert_eq!(report.take().as_deref(), Some("maze one"));
        assert_eq!(report.take(), None);
        for _ in 0..40 {
            report.frame(at(1, "hold"), 0.05, true, || unreachable!());
        }
        let line = report.take().unwrap();
        assert!(line.starts_with("solve: 2 s, 60.0 frames/s"), "{line}");
        report.frame(at(2, "build"), 0.05, false, || "maze two".into());
        let line = report.take().unwrap();
        assert!(line.starts_with("hold: 2 s, 20.0 frames/s, slowest second 20.0, longest gap 50 ms, 0 not"), "{line}");
        assert_eq!(report.take().as_deref(), Some("maze two"));
    }
}
