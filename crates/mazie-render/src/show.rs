//! The slideshow: play a maze to its recipe, then move on.

use crate::hedge::{Garden, Walkabout};
use crate::playback::{Phase, Playback};
use crate::slow::{HedgePace, Pace, SLOW_SCALE, Step};
use crate::{Choices, Dimension, MazeView, Recipe, Screen, Style};
use mazie_core::{Builder, Maze};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak, mpsc};

/// Hedges need far more memory than the rest, and a host may run several shows at
/// once: one a screen, and macOS sometimes two for one screen. So only one show at a
/// time has hedges. A round holds this from when it is picked until it is over.
type Turn = Arc<()>;

/// The turn now held, if any, by a show in this process.
static TURN: Mutex<Weak<()>> = Mutex::new(Weak::new());

/// Take the turn, or share it if this show has it already. None if another has.
fn take_turn(turn: &Mutex<Weak<()>>, held: Option<&Turn>) -> Option<Turn> {
    if let Some(held) = held {
        return Some(held.clone());
    }
    let mut turn = turn.lock().unwrap_or_else(|e| e.into_inner());
    if turn.strong_count() > 0 {
        return None;
    }
    let new = Turn::new(());
    *turn = Arc::downgrade(&new);
    Some(new)
}

/// Pick a round, with the turn if it is a hedge one. Another style takes the place of
/// hedges if a different show has the turn.
fn pick(
    turn: &Mutex<Weak<()>>,
    seed: u64,
    screen: Screen,
    choices: Choices,
    previous: Option<(&Recipe, Option<&Turn>)>,
) -> (Recipe, Option<Turn>) {
    let before = previous.map(|p| p.0);
    let recipe = Recipe::pick(seed, screen, choices, before);
    if recipe.style != Style::Hedge {
        return (recipe, None);
    }
    match take_turn(turn, previous.and_then(|p| p.1)) {
        Some(turn) => (recipe, Some(turn)),
        None => (Recipe::pick(seed, screen, no_hedges(choices), before), None),
    }
}

/// The same choices, but with any other style in place of hedges.
fn no_hedges(choices: Choices) -> Choices {
    Choices { style: choices.style.filter(|s| *s != Style::Hedge), no_hedges: true, ..choices }
}

/// A maze and how far through it we are.
enum Round {
    Maze(Box<Playback>),
    Hedge(Box<Walkabout>, Turn),
}

impl Round {
    fn recipe(&self) -> &Recipe {
        match self {
            Round::Maze(playback) => &playback.recipe,
            Round::Hedge(walk, _) => &walk.recipe,
        }
    }

    fn turn(&self) -> Option<&Turn> {
        match self {
            Round::Maze(_) => None,
            Round::Hedge(_, turn) => Some(turn),
        }
    }

    /// True once the round is over.
    fn advance(&mut self, seconds: f64) -> bool {
        match self {
            Round::Maze(playback) => playback.advance(seconds),
            Round::Hedge(walk, _) => walk.advance(seconds),
        }
    }
}

/// `turn` is given for a hedge round, and only then.
fn make_round((recipe, turn): (Recipe, Option<Turn>), screen: Screen, limit: usize) -> Round {
    if let Some(turn) = turn {
        return Round::Hedge(Box::new(Walkabout::new(recipe)), turn);
    }
    let (width, height) = recipe.maze_size(screen);
    // The maze must fit in one texture.
    let (width, height) = (width.clamp(5, limit), height.clamp(5, limit));
    let maze = Maze::generate_with(width, height, recipe.seed, recipe.layout);
    let events = maze.solve_depth_first();
    // Made here too, off the render thread: it runs part of the generator ahead.
    let builder = recipe
        .animate_build
        .then(|| Builder::new(width, height, recipe.seed, recipe.layout));
    Round::Maze(Box::new(Playback::new(recipe, &maze, events, builder)))
}

/// Generate away from the render thread.
fn prepare(picked: (Recipe, Option<Turn>), screen: Screen, limit: usize) -> mpsc::Receiver<Round> {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(make_round(picked, screen, limit));
    });
    receive
}

pub struct Show {
    device: wgpu::Device,
    format: wgpu::TextureFormat,
    /// Draws every style but hedges; made for the first maze that needs it.
    view: Option<MazeView>,
    /// Draws a hedge round, and is gone when it ends.
    garden: Option<Garden>,
    keep: bool,
    /// A hedge round has ended on this device, and another style has begun.
    spent: bool,
    screen: Screen,
    choices: Choices,
    limit: usize,
    current: Round,
    next: mpsc::Receiver<Round>,
    /// Choices for the next rounds, in place of `choices`, while there are any.
    opening: VecDeque<Choices>,
    /// Watches whether a moving 3D view keeps up.
    pace: Pace,
    /// The same for hedges, which have more steps to take.
    hedge_pace: HedgePace,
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
        let current = make_round(pick(&TURN, seed, screen, first, None), screen, limit);
        let after = opening.pop_front().unwrap_or(choices);
        let next = Self::following(&current, screen, after, limit);
        let mut show = Show {
            device: device.clone(),
            format,
            view: None,
            garden: None,
            keep: true,
            spent: false,
            screen,
            choices,
            limit,
            current,
            next,
            opening,
            pace: Pace::default(),
            hedge_pace: HedgePace::default(),
            scale: None,
        };
        show.make_view();
        show
    }

    /// True once after a hedge round, before anything else is drawn. A graphics chip
    /// may keep hundreds of megabytes it needed for the hedges as long as the device
    /// lasts, so the caller may make a new one, and hand it to `renew`.
    pub fn spent(&mut self) -> bool {
        std::mem::take(&mut self.spent)
    }

    /// Carry on with another device, the old one being about to go.
    pub fn renew(&mut self, device: &wgpu::Device) {
        self.device = device.clone();
        (self.view, self.garden) = (None, None);
    }

    /// Have a view for the maze now on, unless it is a hedge one.
    fn make_view(&mut self) {
        if let (None, Round::Maze(round)) = (&self.view, &self.current) {
            let mut view = MazeView::new(&self.device, self.format, &round.cells, &round.recipe);
            view.keep = self.keep;
            self.view = Some(view);
        }
    }

    /// Show the maze now on in the view, if there is one. Otherwise that is made as it
    /// is first drawn, and so is the garden of a hedge maze.
    fn show_maze(&mut self, device: &wgpu::Device) {
        self.garden = None;
        let Round::Maze(round) = &self.current else { return };
        if let Some(view) = &mut self.view {
            view.set_maze(device, &round.cells, &round.recipe);
        }
    }

    fn following(after: &Round, screen: Screen, choices: Choices, limit: usize) -> mpsc::Receiver<Round> {
        let (recipe, turn) = (after.recipe(), after.turn());
        prepare(pick(&TURN, recipe.seed.wrapping_add(1), screen, choices, Some((recipe, turn))), screen, limit)
    }

    pub fn recipe(&self) -> &Recipe {
        self.current.recipe()
    }

    /// Cells across and down in the maze on screen.
    pub fn size(&self) -> (usize, usize) {
        match &self.current {
            Round::Maze(playback) => (playback.cells.width, playback.cells.height),
            Round::Hedge(walk, _) => walk.size(),
        }
    }

    pub fn phase(&self) -> Phase {
        match &self.current {
            Round::Maze(playback) => playback.phase(),
            Round::Hedge(walk, _) => walk.phase(),
        }
    }

    /// While a 3D pipes view is still, redraw only what changes: on unless
    /// turned off to compare.
    pub fn set_keep(&mut self, keep: bool) {
        self.keep = keep;
        if let Some(view) = &mut self.view {
            view.keep = keep;
        }
    }

    /// Always draw at this share of the screen's width and height (0 to 1),
    /// enlarged to fill it, in place of judging by the pace. For timing.
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = Some(scale.clamp(0.1, 1.0));
    }

    /// Take it that moving 3D views do not keep up. For testing.
    pub fn set_slow(&mut self) {
        self.pace.slow = true;
        self.hedge_pace.step = Step::Half;
    }

    /// Whether moving 3D views have been found too slow to draw at full size.
    pub fn slow(&self) -> bool {
        self.pace.slow
    }

    /// What is being done to keep up, for a report: nothing, or words such as
    /// " at half size".
    pub fn eased(&self) -> &'static str {
        if self.is_hedge() && self.scale.is_none() && !self.hedge_pace.every() {
            return " at half size and 30 frames/s";
        }
        match self.drawing_scale() {
            1.0.. => "",
            SLOW_SCALE => " at half size",
            0.75 => " at three-quarter size",
            _ => " at a smaller size",
        }
    }

    fn is_hedge(&self) -> bool {
        matches!(self.current, Round::Hedge(..))
    }

    /// The share of the screen's width and height to draw at.
    fn drawing_scale(&self) -> f32 {
        self.scale.unwrap_or_else(|| {
            if self.is_hedge() { self.hedge_pace.scale() } else { self.pace.scale(self.moving_pipes()) }
        })
    }

    /// Whether the view is a 3D pipes one on the move.
    fn moving_pipes(&self) -> bool {
        let Round::Maze(playback) = &self.current else { return false };
        let recipe = &playback.recipe;
        recipe.dimension == Dimension::Solid && recipe.style == Style::Pipes && playback.moving()
    }

    /// The screen changed; later mazes are made to fit it.
    pub fn resize(&mut self, width: u32, height: u32) {
        (self.screen.width, self.screen.height) = (width, height);
    }

    /// Jump forward in the current round, to a fraction of the way through a
    /// phase. For pictures and tests.
    pub fn skip_to(&mut self, phase: Phase, fraction: f64) {
        match &mut self.current {
            Round::Maze(playback) => playback.skip_to(phase, fraction),
            Round::Hedge(walk, _) => walk.skip_to(phase, fraction),
        }
    }

    /// Move the animation on by `seconds`.
    pub fn advance(&mut self, device: &wgpu::Device, seconds: f64) {
        self.pace.frame(seconds, self.moving_pipes());
        if self.is_hedge() && self.hedge_pace.frame(seconds) && self.choices.style == Some(Style::Hedge) {
            // The next is a hedge maze too, made ready before this was known.
            self.next = Self::following(&self.current, self.screen, self.without_hedges(self.choices), self.limit);
        }
        if !self.current.advance(seconds) {
            return;
        }
        // If the next maze is not ready, keep showing this one.
        if let Ok(round) = self.next.try_recv() {
            let choices = self.opening.pop_front().unwrap_or(self.choices);
            self.next = Self::following(&round, self.screen, self.without_hedges(choices), self.limit);
            let hedge = self.is_hedge();
            self.current = round;
            self.spent = hedge && !self.is_hedge();
            self.hedge_pace.restart();
            self.show_maze(device);
        }
    }

    /// The same choices, or any other style in place of hedges once those have been
    /// given up.
    fn without_hedges(&self, choices: Choices) -> Choices {
        if self.hedge_pace.step < Step::GiveUp { choices } else { no_hedges(choices) }
    }

    /// Draw the maze into `target`.
    pub fn draw(
        &mut self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        screen: (u32, u32),
    ) {
        self.make_view();
        let scale = self.drawing_scale();
        let shrink = |pixels: u32| ((pixels as f32 * scale).round() as u32).max(1);
        let size = (shrink(screen.0), shrink(screen.1));
        match &mut self.current {
            Round::Maze(playback) => {
                let camera = playback.camera(size);
                let view = self.view.as_mut().expect("just made");
                view.draw(queue, encoder, target, screen, size, camera, &mut playback.cells);
            }
            Round::Hedge(walk, _) => {
                if let Some(stock) = walk.take_stock() {
                    self.garden = Some(Garden::new(&self.device, queue, self.format, stock));
                }
                let garden = self.garden.as_mut().expect("just made, or earlier in the round");
                let (every, due) = (self.hedge_pace.every() || self.scale.is_some(), self.hedge_pace.due());
                garden.draw(queue, encoder, target, screen, size, walk.camera(screen), walk.time(), walk.light(), every, every || due);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Screen = Screen { width: 2940, height: 1912, scale: 2.0 };
    const HEDGE: Choices = Choices {
        style: Some(Style::Hedge),
        cell: None,
        palette: None,
        animate_build: None,
        solve: None,
        view: None,
        layout: None,
        dimension: None,
        no_hedges: false,
    };

    #[test]
    fn only_one_show_has_hedges_until_it_is_done_with_them() {
        let turn = Mutex::new(Weak::new());
        let (first, held) = pick(&turn, 1, SCREEN, HEDGE, None);
        assert_eq!(first.style, Style::Hedge);
        let (second, none) = pick(&turn, 2, SCREEN, HEDGE, None);
        assert!(second.style != Style::Hedge && none.is_none());
        // The show with the turn may go on to another hedge round.
        let (again, still) = pick(&turn, 3, SCREEN, HEDGE, Some((&first, held.as_ref())));
        assert_eq!(again.style, Style::Hedge);
        drop(held);
        assert_ne!(pick(&turn, 4, SCREEN, HEDGE, None).0.style, Style::Hedge);
        drop(still);
        assert_eq!(pick(&turn, 5, SCREEN, HEDGE, None).0.style, Style::Hedge);
    }

    #[test]
    fn two_shows_side_by_side_never_both_have_hedges() {
        let turn = Mutex::new(Weak::new());
        let start = |seed| pick(&turn, seed, SCREEN, Choices::default(), None);
        let mut shows = [start(1), start(900_000)];
        let mut hedges = [0; 2];
        for round in 0..20_000 {
            let show = round % 2;
            let (recipe, held) = &shows[show];
            let next = pick(&turn, recipe.seed + 1, SCREEN, Choices::default(), Some((recipe, held.as_ref())));
            assert_eq!(next.0.style == Style::Hedge, next.1.is_some());
            shows[show] = next;
            assert!(shows.iter().any(|s| s.0.style != Style::Hedge), "both at round {round}");
            hedges[show] += usize::from(shows[show].1.is_some());
        }
        // Each still has nearly 1 in 10 of its 10,000.
        assert!(hedges.iter().all(|h| (800..1000).contains(h)), "{hedges:?}");
    }

    #[test]
    fn a_round_never_shown_gives_the_turn_back() {
        let turn = Mutex::new(Weak::new());
        let ready = prepare(pick(&turn, 1, SCREEN, HEDGE, None), SCREEN, 8192);
        assert!(take_turn(&turn, None).is_none());
        let round = ready.recv().unwrap();
        assert!(take_turn(&turn, None).is_none());
        drop(round);
        assert!(take_turn(&turn, None).is_some());
    }
}
