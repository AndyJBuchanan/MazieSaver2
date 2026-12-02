//! When a mouse has moved enough to end the screen saver. Windows can report a
//! move that is not the user's (the window appearing under the cursor, a tiny
//! jolt), so the first position is only noted, and small drifts are ignored.

/// Pixels the mouse must travel from where it was first seen.
const DISTANCE: f64 = 10.0;

#[derive(Default)]
pub struct Dismiss {
    origin: Option<(f64, f64)>,
}

impl Dismiss {
    /// A move to `(x, y)`; true if it is far enough to end the saver.
    pub fn moved(&mut self, x: f64, y: f64) -> bool {
        let (ox, oy) = *self.origin.get_or_insert((x, y));
        (x - ox).hypot(y - oy) > DISTANCE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_position_and_jitter_are_ignored() {
        let mut d = Dismiss::default();
        assert!(!d.moved(500.0, 400.0));
        assert!(!d.moved(503.0, 402.0));
        assert!(!d.moved(500.0, 400.0));
        assert!(d.moved(520.0, 400.0));
    }
}
