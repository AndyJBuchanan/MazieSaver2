//! Whether this machine is too slow to draw a moving 3D view at full size, and what
//! to do about it. Plain arithmetic on the time between frames.

/// Left out at the start of each stretch of movement, which may begin with a
/// pause while things are made ready.
const SETTLE_SECONDS: f64 = 1.0;
/// Frames are averaged over this long.
const OVER_SECONDS: f64 = 2.0;
/// Slow is under this many frames a second: a little below 30, so that a screen
/// held at 30 does not count.
const SLOWEST: f64 = 28.0;
/// The size then drawn at, as a share of the width and height.
pub(crate) const SLOW_SCALE: f32 = 0.5;

/// Once found slow, it stays so: going back and forth would show.
#[derive(Default)]
pub(crate) struct Pace {
    settled: f64,
    time: f64,
    frames: u32,
    pub slow: bool,
}

impl Pace {
    /// Take in a frame `seconds` after the last, with the view moving or not.
    pub fn frame(&mut self, seconds: f64, moving: bool) {
        if !moving {
            (self.settled, self.time, self.frames) = (0.0, 0.0, 0);
            return;
        }
        if self.settled < SETTLE_SECONDS {
            self.settled += seconds;
            return;
        }
        self.time += seconds;
        self.frames += 1;
        if self.time >= OVER_SECONDS {
            self.slow |= (self.frames as f64) < SLOWEST * self.time;
            (self.time, self.frames) = (0.0, 0);
        }
    }

    /// The share of the screen to draw at.
    pub fn scale(&self, moving: bool) -> f32 {
        if self.slow && moving { SLOW_SCALE } else { 1.0 }
    }
}

/// Hedges are also slow under this rate if the frames come unevenly, as they do
/// when some miss their turn on the screen.
const UNEVEN: f64 = 50.0;
/// Uneven is more than this share of gaps between frames this far from the usual.
const UNEVEN_SHARE: f64 = 0.1;
const UNEVEN_BY: f64 = 0.25;
/// Held to a steady rate, a new picture is due after this long. The screen's own
/// rate then makes it 30 a second, or as near as it can.
const STEADY_SECONDS: f64 = 0.029;
/// Hedges are given up if even that many a second cannot be kept.
const STEADY_SLOWEST: f64 = 24.0;

/// What is done to keep hedges moving smoothly, each step on top of the last.
/// None of them changes how many leaves there are, which would show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Step {
    #[default]
    Full,
    ThreeQuarters,
    Half,
    /// Half size, and a new picture only 30 times a second.
    Steady,
    /// The same to the end of the round, and then no more hedges.
    GiveUp,
}

/// Goes down the steps while the hedges do not keep up, and never back.
#[derive(Default)]
pub(crate) struct HedgePace {
    pub step: Step,
    settled: f64,
    /// Seconds between the pictures drawn lately.
    gaps: Vec<f64>,
    /// Since the last new picture.
    since: f64,
    due: bool,
}

impl HedgePace {
    /// Take in a frame `seconds` after the last. True if hedges are now given up.
    pub fn frame(&mut self, seconds: f64) -> bool {
        self.since += seconds;
        self.due = self.step < Step::Steady || self.since >= STEADY_SECONDS;
        if !self.due {
            return false;
        }
        let gap = std::mem::take(&mut self.since);
        if self.settled < SETTLE_SECONDS {
            self.settled += gap;
            return false;
        }
        self.gaps.push(gap);
        if self.gaps.iter().sum::<f64>() < OVER_SECONDS {
            return false;
        }
        let struggling = self.struggling();
        self.gaps.clear();
        if struggling {
            self.settled = 0.0;
            self.step = match self.step {
                Step::Full => Step::ThreeQuarters,
                Step::ThreeQuarters => Step::Half,
                Step::Half => Step::Steady,
                Step::Steady | Step::GiveUp => {
                    let news = self.step != Step::GiveUp;
                    self.step = Step::GiveUp;
                    return news;
                }
            };
        }
        false
    }

    fn struggling(&mut self) -> bool {
        let count = self.gaps.len() as f64;
        let rate = count / self.gaps.iter().sum::<f64>();
        if self.step >= Step::Steady {
            return rate < STEADY_SLOWEST;
        }
        self.gaps.sort_by(f64::total_cmp);
        let usual = self.gaps[self.gaps.len() / 2];
        let odd = self.gaps.iter().filter(|g| (*g - usual).abs() > UNEVEN_BY * usual).count() as f64;
        rate < SLOWEST || (rate < UNEVEN && odd > UNEVEN_SHARE * count)
    }

    /// A new round begins, perhaps with a pause.
    pub fn restart(&mut self) {
        (self.settled, self.since) = (0.0, 0.0);
        self.gaps.clear();
    }

    /// The share of the screen's width and height to draw at.
    pub fn scale(&self) -> f32 {
        match self.step {
            Step::Full => 1.0,
            Step::ThreeQuarters => 0.75,
            _ => 0.5,
        }
    }

    /// Whether every frame has a new picture.
    pub fn every(&self) -> bool {
        self.step < Step::Steady
    }

    /// Whether this frame has one.
    pub fn due(&self) -> bool {
        self.due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Play this long at this many frames a second.
    fn play(pace: &mut Pace, seconds: f64, rate: f64, moving: bool) {
        for _ in 0..(seconds * rate) as u32 {
            pace.frame(1.0 / rate, moving);
        }
    }

    #[test]
    fn only_a_slow_moving_view_is_drawn_small() {
        let mut pace = Pace::default();
        play(&mut pace, 60.0, 60.0, true);
        play(&mut pace, 60.0, 30.0, true);
        // Slow while still does not count.
        play(&mut pace, 60.0, 11.0, false);
        assert!(!pace.slow);
        play(&mut pace, 4.0, 11.0, true);
        assert!(pace.slow);
        assert_eq!((pace.scale(true), pace.scale(false)), (0.5, 1.0));
        // And stays so, though now quick enough.
        play(&mut pace, 60.0, 39.0, true);
        assert!(pace.slow);
    }

    /// Give a pace these gaps, over and over, for this long.
    fn repeat(pace: &mut HedgePace, seconds: f64, gaps: &[f64]) -> bool {
        let (mut time, mut news) = (0.0, false);
        for gap in gaps.iter().cycle() {
            if time >= seconds { break; }
            news |= pace.frame(*gap);
            time += gap;
        }
        news
    }

    #[test]
    fn hedges_that_keep_up_are_left_alone() {
        // Screens of several rates, one held at 30, and one that is even at 40.
        for rate in [30.0, 40.0, 50.0, 60.0, 75.0, 120.0, 144.0] {
            let mut pace = HedgePace::default();
            repeat(&mut pace, 60.0, &[1.0 / rate]);
            assert_eq!(pace.step, Step::Full, "{rate}");
        }
        // A pause now and again.
        let mut pace = HedgePace::default();
        for _ in 0..10 {
            pace.frame(0.1);
            repeat(&mut pace, 3.0, &[1.0 / 60.0]);
        }
        assert_eq!(pace.step, Step::Full);
    }

    #[test]
    fn hedges_go_down_a_step_at_a_time() {
        let mut pace = HedgePace::default();
        // Every other frame misses its turn: 40 a second, unevenly.
        let uneven = [1.0 / 60.0, 1.0 / 30.0];
        repeat(&mut pace, 3.5, &uneven);
        assert_eq!((pace.step, pace.scale(), pace.every()), (Step::ThreeQuarters, 0.75, true));
        // Now quick enough, and stays there.
        repeat(&mut pace, 60.0, &[1.0 / 60.0]);
        assert_eq!(pace.step, Step::ThreeQuarters);
        repeat(&mut pace, 3.5, &uneven);
        assert_eq!((pace.step, pace.scale()), (Step::Half, 0.5));
        repeat(&mut pace, 3.5, &uneven);
        assert_eq!((pace.step, pace.scale(), pace.every()), (Step::Steady, 0.5, false));
        // Able to keep to that.
        assert!(!repeat(&mut pace, 30.0, &[1.0 / 60.0]));
        assert!(!repeat(&mut pace, 30.0, &[1.0 / 30.0]));
        assert_eq!(pace.step, Step::Steady);
        // Not even that, and says so once.
        assert!(repeat(&mut pace, 4.0, &[0.06]));
        assert!(!repeat(&mut pace, 20.0, &[0.06]));
        assert_eq!((pace.step, pace.scale(), pace.every()), (Step::GiveUp, 0.5, false));
    }

    #[test]
    fn a_steady_rate_is_near_30_on_any_screen() {
        for rate in [50.0, 60.0, 75.0, 90.0, 120.0, 144.0] {
            let mut pace = HedgePace { step: Step::Steady, ..Default::default() };
            let mut drawn = Vec::new();
            for frame in 0..(rate * 20.0) as usize {
                pace.frame(1.0 / rate);
                if pace.due() { drawn.push(frame); }
            }
            let gaps: Vec<usize> = drawn.windows(2).map(|d| d[1] - d[0]).collect();
            assert!(gaps.iter().all(|g| *g == gaps[0]), "uneven at {rate}");
            assert!((24.9..34.0).contains(&(rate / gaps[0] as f64)), "{rate}");
            assert_eq!(pace.step, Step::Steady);
        }
    }

    #[test]
    fn a_pause_or_two_does_not_count() {
        let mut pace = Pace::default();
        for _ in 0..10 {
            // A long wait as the movement starts, then now and again.
            pace.frame(0.1, true);
            play(&mut pace, 3.0, 40.0, true);
            pace.frame(0.1, true);
            play(&mut pace, 1.0, 40.0, true);
            pace.frame(0.0, false);
        }
        assert!(!pace.slow);
    }
}
