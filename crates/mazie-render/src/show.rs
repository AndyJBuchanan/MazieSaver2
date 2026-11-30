//! The slideshow: animate a solve, hold the result, move on to a new maze.

use crate::MazeView;
use mazie_core::{Event, Maze};
use std::sync::mpsc;

/// Roughly how long a solve takes on screen, and how long the answer stays up.
const SOLVE_SECONDS: f64 = 20.0;
const HOLD_SECONDS: f64 = 4.0;

struct Round {
    maze: Maze,
    events: Vec<Event>,
    seed: u64,
}

fn make_round(width: usize, height: usize, seed: u64) -> Round {
    let maze = Maze::generate(width, height, seed);
    let events = maze.solve_depth_first();
    Round { maze, events, seed }
}

/// Generate away from the render thread.
fn prepare(width: usize, height: usize, seed: u64) -> mpsc::Receiver<Round> {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(make_round(width, height, seed));
    });
    receive
}

pub struct Show {
    pub view: MazeView,
    current: Round,
    next: mpsc::Receiver<Round>,
    played: f64,
    held: f64,
}

impl Show {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        width: usize,
        height: usize,
        seed: u64,
    ) -> Self {
        // The maze must fit in one texture.
        let limit = device.limits().max_texture_dimension_2d as usize;
        let (width, height) = (width.clamp(5, limit), height.clamp(5, limit));
        let current = make_round(width, height, seed);
        let view = MazeView::new(device, format, &current.maze, seed);
        let next = prepare(width, height, seed.wrapping_add(1));
        Show { view, current, next, played: 0.0, held: 0.0 }
    }

    pub fn size(&self) -> (usize, usize) {
        (self.current.maze.width, self.current.maze.height)
    }

    /// Move the animation on by `seconds`.
    pub fn advance(&mut self, device: &wgpu::Device, seconds: f64) {
        let total = self.current.events.len();
        let before = self.played as usize;
        if before < total {
            self.played = (self.played + seconds * total as f64 / SOLVE_SECONDS).min(total as f64);
            for &e in &self.current.events[before..self.played as usize] {
                self.view.apply(e);
            }
            return;
        }
        self.held += seconds;
        if self.held < HOLD_SECONDS {
            return;
        }
        // If the next maze is not ready, keep showing this one.
        if let Ok(round) = self.next.try_recv() {
            let (w, h) = (round.maze.width, round.maze.height);
            self.next = prepare(w, h, round.seed.wrapping_add(1));
            self.view.set_maze(device, &round.maze, round.seed);
            self.current = round;
            (self.played, self.held) = (0.0, 0.0);
        }
    }
}
