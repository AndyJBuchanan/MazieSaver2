//! The slideshow: play a maze to its recipe, then move on.

use crate::playback::{Phase, Playback};
use crate::slow::Pace;
use crate::{Choices, Dimension, MazeView, Recipe, Screen, Style};
use mazie_core::{Builder, Maze};
use std::collections::VecDeque;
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
    /// Choices for the next rounds, in place of `choices`, while there are any.
    opening: VecDeque<Choices>,
    /// Watches whether a moving 3D view keeps up.
    pace: Pace,
    /// The share of the screen's width and height to draw at, if fixed by the
    /// caller.
    scale: Option<f32>,
}

impl Show {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        screen: Screen,
        choices: Choices,
        seed: u64,
    ) -> Self {
        Self::with_opening(device, format, screen, &[], choices, seed)
    }

    /// The same, but with the first rounds' choices given in turn.
    pub fn with_opening(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        screen: Screen,
        opening: &[Choices],
        choices: Choices,
        seed: u64,
    ) -> Self {
        let limit = device.limits().max_texture_dimension_2d as usize;
        let mut opening: VecDeque<Choices> = opening.iter().copied().collect();
        let first = opening.pop_front().unwrap_or(choices);
        let current = make_round(Recipe::pick(seed, screen, first, None), screen, limit);
        let view = MazeView::new(device, format, &current.cells, &current.recipe);
        let after = opening.pop_front().unwrap_or(choices);
        let next = Self::following(&current.recipe, screen, after, limit);
        Show { view, screen, choices, limit, current, next, opening, pace: Pace::default(), scale: None }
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

    pub fn phase(&self) -> Phase {
        self.current.phase()
    }

    /// While a 3D pipes view is still, redraw only what changes: on unless
    /// turned off to compare.
    pub fn set_keep(&mut self, keep: bool) {
        self.view.keep = keep;
    }

    /// Always draw at this share of the screen's width and height (0 to 1),
    /// enlarged to fill it, in place of judging by the pace. For timing.
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = Some(scale.clamp(0.1, 1.0));
    }

    /// Take it that moving 3D views do not keep up. For testing.
    pub fn set_slow(&mut self) {
        self.pace.slow = true;
    }

    /// Whether moving 3D views have been found too slow to draw at full size.
    pub fn slow(&self) -> bool {
        self.pace.slow
    }

    /// Whether the picture is now being drawn smaller than the screen.
    pub fn small(&self) -> bool {
        self.drawing_scale() < 1.0
    }

    /// The share of the screen's width and height to draw at.
    fn drawing_scale(&self) -> f32 {
        self.scale.unwrap_or_else(|| self.pace.scale(self.moving_pipes()))
    }

    /// Whether the view is a 3D pipes one on the move.
    fn moving_pipes(&self) -> bool {
        let recipe = &self.current.recipe;
        recipe.dimension == Dimension::Solid && recipe.style == Style::Pipes && self.current.moving()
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
        self.pace.frame(seconds, self.moving_pipes());
        if !self.current.advance(seconds) {
            return;
        }
        // If the next maze is not ready, keep showing this one.
        if let Ok(round) = self.next.try_recv() {
            let choices = self.opening.pop_front().unwrap_or(self.choices);
            self.next = Self::following(&round.recipe, self.screen, choices, self.limit);
            self.view.set_maze(device, &round.cells, &round.recipe);
            self.current = round;
        }
    }

    /// Draw the maze into `target`.
    pub fn draw(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        screen: (u32, u32),
    ) {
        let scale = self.drawing_scale();
        let shrink = |pixels: u32| ((pixels as f32 * scale).round() as u32).max(1);
        let size = (shrink(screen.0), shrink(screen.1));
        let camera = self.current.camera(size);
        self.view.draw(queue, encoder, target, screen, size, camera, &mut self.current.cells);
    }
}
