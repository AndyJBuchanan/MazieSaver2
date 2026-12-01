//! Whether this machine is too slow to draw a moving 3D view at full size. Plain
//! arithmetic on the time between frames.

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
