//! The hedge maze: a small garden maze walked through at eye level, made of
//! triangles, unlike the other styles.

mod garden;
mod leaves;
mod plants;
mod tour;
mod walk;

pub(crate) use garden::{Garden, Stock};

use crate::{Phase, Recipe};
use mazie_core::{Grown, Maze, Rng};
use tour::Tour;

const WIDTH: usize = 14;
const HEIGHT: usize = 9;
/// How often a way runs on where it could bend.
const STRAIGHT: f32 = 0.6;

/// A camera: x, y and height in cells, the heading in degrees clockwise from
/// north, degrees up from level, and the field of view in degrees.
pub(crate) type Pose = [f64; 6];

/// A maze that makes a good round, which about 1 in 8 do, lasting up to `longest`
/// seconds. They last from 54 to over 80, and 3 in 10 of them up to 60.
fn good_maze(seed: u64, longest: Option<f64>) -> (Maze, Tour) {
    // All from one stream: rounds have seeds next to each other, so trying the
    // next seed would show the same maze again.
    let mut rng = Rng::new(seed);
    loop {
        let grown = Grown::new(WIDTH, HEIGHT, STRAIGHT, &mut rng);
        let tour = Tour::new(&grown);
        if tour.fault().is_none() && longest.is_none_or(|l| tour.seconds() <= l) {
            return (grown.maze, tour);
        }
    }
}

/// One hedge maze and how far through its round it is.
pub(crate) struct Walkabout {
    pub recipe: Recipe,
    tour: Tour,
    /// Seconds into the round, at the usual speed.
    time: f64,
    /// Times the usual speed.
    speed: f64,
    /// What the garden is made from, until it is.
    stock: Option<Stock>,
}

impl Walkabout {
    /// Takes a good part of a second.
    pub fn new(recipe: Recipe) -> Walkabout {
        let speed = recipe.pace.hedges();
        // Slower than usual, it may be hurried up to the usual speed to fit.
        let longest = recipe.pace.longest;
        let (maze, tour) = good_maze(recipe.seed, longest.map(|l| l * speed.max(1.0)));
        let speed = longest.map_or(speed, |l| speed.max(tour.seconds() / l));
        let stock = Stock::new(&maze, &tour.trail, recipe.seed);
        Walkabout { recipe, tour, time: 0.0, speed, stock: Some(stock) }
    }

    pub fn size(&self) -> (usize, usize) {
        (WIDTH, HEIGHT)
    }

    pub fn phase(&self) -> Phase {
        self.tour.phase(self.time)
    }

    /// Move on by `seconds`. True once the round is over; the screen is then
    /// dark.
    pub fn advance(&mut self, seconds: f64) -> bool {
        self.time = (self.time + seconds * self.speed).min(self.tour.seconds());
        self.time >= self.tour.seconds()
    }

    /// Jump forward, as `Playback::skip_to`.
    pub fn skip_to(&mut self, phase: Phase, fraction: f64) {
        self.time = self.time.max(self.tour.time_in(phase, fraction));
    }

    /// For a picture of this size.
    pub fn camera(&self, size: (u32, u32)) -> Pose {
        self.tour.camera(self.time, size.0 as f64 / size.1 as f64)
    }

    /// How bright the picture is, from 0 to 1.
    pub fn light(&self) -> f64 {
        self.tour.light(self.time)
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn take_stock(&mut self) -> Option<Stock> {
        self.stock.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Choices, Screen, Settings, Style};

    #[test]
    fn rounds_fit_the_longest_asked_for_without_hurrying() {
        let screen = Screen { width: 2940, height: 1912, scale: 2.0 };
        for (seed, speed) in [(1, -4), (2, 0), (3, 4), (4, 0)] {
            let settings = Settings { speed, longest: 1, ..Settings::DEFAULT };
            let choices = Choices { style: Some(Style::Hedge), settings, ..Default::default() };
            let walk = Walkabout::new(Recipe::pick(seed, screen, choices, None));
            let seconds = walk.tour.seconds() / walk.speed;
            assert!(seconds <= 60.001, "{seconds} at speed {speed}");
            assert!(walk.speed <= 1.2, "{} at speed {speed}", walk.speed);
        }
    }
}
