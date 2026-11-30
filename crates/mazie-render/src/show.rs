//! The slideshow: play a maze to its recipe, hold the result, move on.

use crate::{Camera, Choices, MazeView, Recipe, Screen, recipe::solve_seconds};
use mazie_core::{Event, Maze};
use std::sync::mpsc;

/// How long the answer stays up, after an animated solve and when only shown.
const HOLD_SECONDS: f64 = 4.0;
const SHOWN_SECONDS: f64 = 8.0;

struct Round {
    recipe: Recipe,
    maze: Maze,
    events: Vec<Event>,
}

fn make_round(recipe: Recipe, screen: Screen, limit: usize) -> Round {
    let (width, height) = recipe.maze_size(screen);
    // The maze must fit in one texture.
    let (width, height) = (width.clamp(5, limit), height.clamp(5, limit));
    let maze = Maze::generate_with(width, height, recipe.seed, recipe.layout);
    let events = maze.solve_depth_first();
    Round { recipe, maze, events }
}

/// Generate away from the render thread.
fn prepare(recipe: Recipe, screen: Screen, limit: usize) -> mpsc::Receiver<Round> {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(make_round(recipe, screen, limit));
    });
    receive
}

pub struct Show {
    view: MazeView,
    screen: Screen,
    choices: Choices,
    limit: usize,
    current: Round,
    next: mpsc::Receiver<Round>,
    /// Solve steps shown so far, with the fraction of the next.
    played: f64,
    held: f64,
}

impl Show {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        screen: Screen,
        choices: Choices,
        seed: u64,
    ) -> Self {
        let limit = device.limits().max_texture_dimension_2d as usize;
        let current = make_round(Recipe::pick(seed, screen, choices, None), screen, limit);
        let view = MazeView::new(device, format, &current.maze, &current.recipe);
        let next = Self::following(&current.recipe, screen, choices, limit);
        let mut show = Show { view, screen, choices, limit, current, next, played: 0.0, held: 0.0 };
        show.begin();
        show
    }

    fn following(after: &Recipe, screen: Screen, choices: Choices, limit: usize) -> mpsc::Receiver<Round> {
        let recipe = Recipe::pick(after.seed.wrapping_add(1), screen, choices, Some(after));
        prepare(recipe, screen, limit)
    }

    pub fn recipe(&self) -> &Recipe {
        &self.current.recipe
    }

    /// Cells across and down in the maze on screen.
    pub fn size(&self) -> (usize, usize) {
        (self.current.maze.width, self.current.maze.height)
    }

    /// The screen changed; later mazes are made to fit it.
    pub fn resize(&mut self, width: u32, height: u32) {
        (self.screen.width, self.screen.height) = (width, height);
    }

    fn begin(&mut self) {
        (self.played, self.held) = (0.0, 0.0);
        if !self.current.recipe.animate_solve {
            self.play_to(self.current.events.len() as f64);
        }
    }

    fn play_to(&mut self, position: f64) {
        let events = &self.current.events;
        let position = position.min(events.len() as f64);
        for &e in &events[self.played as usize..position as usize] {
            self.view.apply(e);
        }
        self.played = position;
        let head = match events.get(position as usize) {
            Some(&Event::Visit(c)) => Some((c as usize, position.fract() as f32)),
            _ => None,
        };
        self.view.set_head(head);
    }

    /// Jump to a point in the solve, from 0 to 1. For pictures and tests.
    pub fn skip_to(&mut self, fraction: f64) {
        let position = fraction.clamp(0.0, 1.0) * self.current.events.len() as f64;
        self.play_to(position.max(self.played));
    }

    /// Move the animation on by `seconds`.
    pub fn advance(&mut self, device: &wgpu::Device, seconds: f64) {
        let total = self.current.events.len();
        if self.played < total as f64 {
            let rate = total as f64 / solve_seconds(total);
            self.play_to(self.played + seconds * rate);
            return;
        }
        self.held += seconds;
        let hold = if self.current.recipe.animate_solve { HOLD_SECONDS } else { SHOWN_SECONDS };
        if self.held < hold {
            return;
        }
        // If the next maze is not ready, keep showing this one.
        if let Ok(round) = self.next.try_recv() {
            self.next = Self::following(&round.recipe, self.screen, self.choices, self.limit);
            self.view.set_maze(device, &round.maze, &round.recipe);
            self.current = round;
            self.begin();
        }
    }

    /// Draw the whole maze into `target`.
    pub fn draw(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        screen: (u32, u32),
    ) {
        let camera = Camera::whole(self.size(), screen);
        self.view.draw(queue, encoder, target, screen, camera);
    }
}
