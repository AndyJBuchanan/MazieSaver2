//! The slideshow: play a maze to its recipe, then move on.

use crate::playback::{Phase, Playback};
use crate::{Camera, Choices, MazeView, Recipe, Screen};
use mazie_core::{Builder, Maze};
use std::sync::mpsc;

fn make_round(recipe: Recipe, screen: Screen, limit: usize) -> Playback {
    let (width, height) = recipe.maze_size(screen);
    // The maze must fit in one texture.
    let (width, height) = (width.clamp(5, limit), height.clamp(5, limit));
    let maze = Maze::generate_with(width, height, recipe.seed, recipe.layout);
    let events = maze.solve_depth_first();
    // Made here too, off the render thread: it runs part of the generator ahead.
    let builder = recipe
        .animate_build
        .then(|| Builder::new(width, height, recipe.seed, recipe.layout));
    Playback::new(recipe, &maze, events, builder)
}

/// Generate away from the render thread.
fn prepare(recipe: Recipe, screen: Screen, limit: usize) -> mpsc::Receiver<Playback> {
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
    current: Playback,
    next: mpsc::Receiver<Playback>,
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
        let view = MazeView::new(device, format, &current.cells, &current.recipe);
        let next = Self::following(&current.recipe, screen, choices, limit);
        Show { view, screen, choices, limit, current, next }
    }

    fn following(after: &Recipe, screen: Screen, choices: Choices, limit: usize) -> mpsc::Receiver<Playback> {
        let recipe = Recipe::pick(after.seed.wrapping_add(1), screen, choices, Some(after));
        prepare(recipe, screen, limit)
    }

    pub fn recipe(&self) -> &Recipe {
        &self.current.recipe
    }

    /// Cells across and down in the maze on screen.
    pub fn size(&self) -> (usize, usize) {
        (self.current.cells.width, self.current.cells.height)
    }

    /// The screen changed; later mazes are made to fit it.
    pub fn resize(&mut self, width: u32, height: u32) {
        (self.screen.width, self.screen.height) = (width, height);
    }

    /// Jump forward in the current round, to a fraction of the way through a
    /// phase. For pictures and tests.
    pub fn skip_to(&mut self, phase: Phase, fraction: f64) {
        self.current.skip_to(phase, fraction);
    }

    /// Move the animation on by `seconds`.
    pub fn advance(&mut self, device: &wgpu::Device, seconds: f64) {
        if !self.current.advance(seconds) {
            return;
        }
        // If the next maze is not ready, keep showing this one.
        if let Ok(round) = self.next.try_recv() {
            self.next = Self::following(&round.recipe, self.screen, self.choices, self.limit);
            self.view.set_maze(device, &round.cells, &round.recipe);
            self.current = round;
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
        self.view.draw(queue, encoder, target, screen, camera, &mut self.current.cells);
    }
}
