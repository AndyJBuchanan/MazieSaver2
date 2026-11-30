//! One maze's round: build, pause, clear, solve, trace, hold. It keeps the cell
//! data up to date for the renderer. No GPU calls.

use crate::recipe::{Recipe, build_seconds, solve_seconds, trace_seconds};
use mazie_core::{BOTTOM, Build, Builder, Event, LEFT, Maze, RIGHT, TOP};

/// Bits 4 and 5 of a cell: visited, abandoned or on the route.
const STATE: u8 = 0x30;
/// Bit 6: growth has got to this cell. Bits 0 to 3 are its open sides.
const REACHED: u8 = 0x40;

/// The closed grid, before building.
const START_SECONDS: f64 = 1.5;
/// The built maze, before clearing.
const PAUSE_SECONDS: f64 = 1.5;
const CLEAR_SECONDS: f64 = 1.5;
/// How long the answer stays up, after an animated solve and when only shown.
const HOLD_SECONDS: f64 = 4.0;
const SHOWN_SECONDS: f64 = 8.0;

/// The parts of a round, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    Start,
    Build,
    Pause,
    Clear,
    Solve,
    Trace,
    Hold,
}

impl Phase {
    pub const ALL: [Phase; 7] = [
        Phase::Start,
        Phase::Build,
        Phase::Pause,
        Phase::Clear,
        Phase::Solve,
        Phase::Trace,
        Phase::Hold,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Phase::Start => "start",
            Phase::Build => "build",
            Phase::Pause => "pause",
            Phase::Clear => "clear",
            Phase::Solve => "solve",
            Phase::Trace => "trace",
            Phase::Hold => "hold",
        }
    }
}

/// What the renderer draws: two bytes per cell, and the solver's head.
pub(crate) struct Cells {
    pub width: usize,
    pub height: usize,
    /// Open sides and marks, then the distance shade given by the build.
    pub texels: Vec<[u8; 2]>,
    /// Cell x, cell y, side entered (0 for none), progress.
    pub head: [f32; 4],
    /// Rows changed since the last upload.
    dirty: Option<(usize, usize)>,
    /// The distance that gets the far build colour.
    farthest: u32,
}

impl Cells {
    fn new(maze: &Maze) -> Cells {
        let (width, height) = (maze.width, maze.height);
        let texels = maze.cells.iter().map(|&c| [c, 0]).collect();
        Cells { width, height, texels, head: [0.0; 4], dirty: Some((0, height - 1)), farthest: 1 }
    }

    pub fn take_dirty(&mut self) -> Option<(usize, usize)> {
        self.dirty.take()
    }

    fn change(&mut self, cell: usize, clear: u8, set: u8) {
        self.texels[cell][0] = (self.texels[cell][0] & !clear) | set;
        let row = cell / self.width;
        self.dirty = Some(match self.dirty {
            Some((lo, hi)) => (lo.min(row), hi.max(row)),
            None => (row, row),
        });
    }

    fn build(&mut self, step: Build) {
        match step {
            Build::Link { cell, dir } => {
                let cell = cell as usize;
                let (other, back) = match dir {
                    LEFT => (cell - 1, RIGHT),
                    RIGHT => (cell + 1, LEFT),
                    TOP => (cell - self.width, BOTTOM),
                    _ => (cell + self.width, TOP),
                };
                self.change(cell, 0, dir);
                self.change(other, 0, back);
            }
            Build::Reach { cell, distance } => {
                let shade = (distance as u64 * 255 / self.farthest as u64).min(255);
                self.texels[cell as usize][1] = shade as u8;
                self.change(cell as usize, 0, REACHED);
            }
        }
    }

    /// Take the build's marks off these rows.
    fn clear_rows(&mut self, rows: std::ops::Range<usize>) {
        for cell in rows.start * self.width..rows.end * self.width {
            self.texels[cell][1] = 0;
            self.change(cell, REACHED, 0);
        }
    }

    fn solve(&mut self, event: Event) {
        let (cell, state) = match event {
            Event::Visit(c) => (c, 1u8),
            Event::Abandon(c) => (c, 2),
            Event::Path(c) => (c, 3),
        };
        self.change(cell as usize, STATE, state << 4);
    }

    /// The cell the solver is part way into, and how far (0 to 1).
    fn set_head(&mut self, head: Option<(usize, f32)>) {
        self.head = [0.0; 4];
        let Some((cell, progress)) = head else { return };
        let (x, y) = (cell % self.width, cell / self.width);
        // Entered from the open side already reached; the entrance, from outside.
        let sides = [
            (LEFT, (x > 0).then(|| cell - 1)),
            (RIGHT, (x + 1 < self.width).then(|| cell + 1)),
            (TOP, (y > 0).then(|| cell - self.width)),
            (BOTTOM, (y + 1 < self.height).then(|| cell + self.width)),
        ];
        let open = |bit: u8| self.texels[cell][0] & bit != 0;
        let from = sides
            .iter()
            .position(|&(bit, n)| open(bit) && n.is_some_and(|n| self.texels[n][0] & STATE != 0))
            .or_else(|| sides.iter().position(|&(bit, n)| open(bit) && n.is_none()));
        if let Some(side) = from {
            self.head = [x as f32, y as f32, side as f32 + 1.0, progress];
        }
    }
}

pub(crate) struct Playback {
    pub recipe: Recipe,
    pub cells: Cells,
    events: Vec<Event>,
    /// Where the route starts in `events`.
    route: usize,
    /// Present until the build has been shown.
    builder: Option<Builder>,
    phase: Phase,
    /// Seconds into the phase.
    time: f64,
    /// Build steps, rows or events done in this phase.
    done: usize,
}

impl Playback {
    /// Give a `builder`, for the same maze, to show it being built.
    pub fn new(recipe: Recipe, maze: &Maze, events: Vec<Event>, builder: Option<Builder>) -> Playback {
        let route = events.partition_point(|e| !matches!(e, Event::Path(_)));
        let mut cells = Cells::new(builder.as_ref().map_or(maze, Builder::maze));
        if builder.is_some() {
            cells.farthest = maze.farthest().max(1);
        }
        let first = if builder.is_some() { Phase::Start } else { Phase::Solve };
        let mut playback =
            Playback { recipe, cells, events, route, builder, phase: first, time: 0.0, done: 0 };
        playback.enter(first);
        playback
    }

    fn enter(&mut self, phase: Phase) {
        (self.phase, self.time, self.done) = (phase, 0.0, 0);
        // A solve that is only shown appears all at once.
        if phase == Phase::Solve && !self.recipe.animate_solve {
            for &event in &self.events {
                self.cells.solve(event);
            }
            self.phase = Phase::Hold;
        }
    }

    /// How long the current phase lasts.
    fn length(&self) -> f64 {
        match self.phase {
            Phase::Start => START_SECONDS,
            Phase::Build => build_seconds(self.cells.texels.len()),
            Phase::Pause => PAUSE_SECONDS,
            Phase::Clear => CLEAR_SECONDS,
            Phase::Solve => solve_seconds(self.route),
            Phase::Trace => trace_seconds(self.events.len() - self.route),
            Phase::Hold if self.recipe.animate_solve => HOLD_SECONDS,
            Phase::Hold => SHOWN_SECONDS,
        }
    }

    /// Move on by `seconds`, at most to the start of the next phase. True once
    /// the round is over.
    pub fn advance(&mut self, seconds: f64) -> bool {
        self.time += seconds;
        let progress = (self.time / self.length()).min(1.0);
        match self.phase {
            Phase::Build => {
                // A link for each wall of the spanning tree and a reach for
                // each cell.
                let steps = 2 * self.cells.texels.len() - 1;
                let target = (progress * steps as f64) as usize;
                if let Some(builder) = &mut self.builder {
                    for step in builder.take(target - self.done) {
                        self.cells.build(step);
                    }
                }
                self.done = target;
            }
            Phase::Clear => {
                let target = (progress * self.cells.height as f64) as usize;
                self.cells.clear_rows(self.done..target);
                self.done = target;
            }
            Phase::Solve => self.play_events(0, self.route, progress),
            Phase::Trace => self.play_events(self.route, self.events.len(), progress),
            Phase::Start | Phase::Pause | Phase::Hold => {}
        }
        if progress < 1.0 {
            return false;
        }
        let next = match self.phase {
            Phase::Start => Phase::Build,
            Phase::Build => {
                self.builder = None;
                Phase::Pause
            }
            Phase::Pause => Phase::Clear,
            Phase::Clear => Phase::Solve,
            Phase::Solve => Phase::Trace,
            Phase::Trace => Phase::Hold,
            Phase::Hold => return true,
        };
        self.enter(next);
        false
    }

    /// Apply this stretch of the events as far as `progress` through it.
    fn play_events(&mut self, start: usize, end: usize, progress: f64) {
        let position = progress * (end - start) as f64;
        let target = position as usize;
        for &event in &self.events[start + self.done..start + target] {
            self.cells.solve(event);
        }
        self.done = target;
        let head = match self.events.get(start + target) {
            Some(&Event::Visit(c)) => Some((c as usize, position.fract() as f32)),
            _ => None,
        };
        self.cells.set_head(head);
    }

    /// Jump forward to a fraction of the way through a phase. A phase this round
    /// leaves out lands at the start of the next one it has. For pictures and
    /// tests.
    pub fn skip_to(&mut self, phase: Phase, fraction: f64) {
        while self.phase < phase {
            self.advance(f64::INFINITY);
        }
        if self.phase == phase {
            self.advance(fraction.clamp(0.0, 1.0) * self.length());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::{Choices, Screen};
    use mazie_core::Layout;

    const WIDTH: usize = 90;
    const HEIGHT: usize = 60;
    const FRAME: f64 = 1.0 / 60.0;

    fn round(build: bool, solve: bool, layout: Layout, seed: u64) -> (Maze, Playback) {
        let choices = Choices {
            animate_build: Some(build),
            animate_solve: Some(solve),
            layout: Some(layout),
            ..Default::default()
        };
        let screen = Screen { width: 900, height: 600, scale: 1.0 };
        let recipe = Recipe::pick(seed, screen, choices, None);
        let maze = Maze::generate_with(WIDTH, HEIGHT, seed, layout);
        let builder = build.then(|| Builder::new(WIDTH, HEIGHT, seed, layout));
        let playback = Playback::new(recipe, &maze, maze.solve_depth_first(), builder);
        (maze, playback)
    }

    /// Play to the end a frame at a time, noting each phase as it starts.
    /// Returns the seconds taken.
    fn play(playback: &mut Playback, mut entered: impl FnMut(&Playback)) -> f64 {
        let mut seconds = 0.0;
        let mut last = None;
        loop {
            if last != Some(playback.phase) {
                last = Some(playback.phase);
                entered(playback);
            }
            seconds += FRAME;
            if playback.advance(FRAME) {
                return seconds;
            }
            assert!(seconds < 200.0, "stuck in {:?}", playback.phase);
        }
    }

    /// The finished maze with the answer marked, however it was shown.
    fn solved(maze: &Maze) -> Vec<[u8; 2]> {
        let mut cells = Cells::new(maze);
        for event in maze.solve_depth_first() {
            cells.solve(event);
        }
        cells.texels
    }

    #[test]
    fn built_round_plays_every_phase() {
        for layout in Layout::ALL {
            let (maze, mut playback) = round(true, true, layout, 5);
            let open = playback.cells.texels.iter().filter(|&&c| c != [0, 0]).count();
            assert_eq!(open, 2, "only the openings to start with");
            let mut phases = Vec::new();
            play(&mut playback, |p| {
                phases.push(p.phase);
                let texels = &p.cells.texels;
                match p.phase {
                    // Built: the finished maze, every cell reached.
                    Phase::Pause => {
                        assert!(texels.iter().zip(&maze.cells).all(|(&t, &m)| t[0] == m | REACHED));
                        // Shaded from the entrance to the farthest cell.
                        assert_eq!(texels[maze.entrance][1], 0);
                        assert_eq!(texels.iter().map(|t| t[1]).max(), Some(255));
                        for (cell, t) in texels.iter().enumerate() {
                            let near = maze.open_neighbours(cell).any(|n| texels[n][1] <= t[1]);
                            assert!(near || cell == maze.entrance, "shade jumps at {cell}");
                        }
                    }
                    // Cleared: no marks left.
                    Phase::Solve => assert_eq!(texels, &Cells::new(&maze).texels),
                    // Solved, but the route not yet traced.
                    Phase::Trace => assert!(texels.iter().all(|t| (t[0] & STATE) >> 4 != 3)),
                    _ => {}
                }
            });
            assert_eq!(phases, Phase::ALL);
            assert_eq!(playback.cells.texels, solved(&maze));
            assert_eq!(playback.cells.head, [0.0; 4]);
        }
    }

    #[test]
    fn instant_build_starts_at_the_solve() {
        let (maze, mut playback) = round(false, true, Layout::Current, 5);
        assert_eq!(playback.cells.texels, Cells::new(&maze).texels);
        let mut phases = Vec::new();
        play(&mut playback, |p| phases.push(p.phase));
        assert_eq!(phases, [Phase::Solve, Phase::Trace, Phase::Hold]);
        assert_eq!(playback.cells.texels, solved(&maze));
    }

    #[test]
    fn shown_solve_appears_at_once() {
        let (maze, mut playback) = round(false, false, Layout::Current, 5);
        assert_eq!(playback.cells.texels, solved(&maze));
        assert!((play(&mut playback, |_| {}) - SHOWN_SECONDS).abs() < 0.05);

        let (maze, mut playback) = round(true, false, Layout::Current, 5);
        let mut phases = Vec::new();
        play(&mut playback, |p| phases.push(p.phase));
        assert_eq!(phases, [Phase::Start, Phase::Build, Phase::Pause, Phase::Clear, Phase::Hold]);
        assert_eq!(playback.cells.texels, solved(&maze));
    }

    #[test]
    fn skipping_matches_playing() {
        for phase in [Phase::Build, Phase::Clear, Phase::Solve, Phase::Trace] {
            let (_, mut skipped) = round(true, true, Layout::Current, 8);
            skipped.skip_to(phase, 0.5);
            assert_eq!(skipped.phase, phase);

            let (_, mut played) = round(true, true, Layout::Current, 8);
            while played.phase < phase {
                played.advance(FRAME);
            }
            let half = played.length() * 0.5;
            while half - played.time > 1e-9 {
                played.advance((half - played.time).min(FRAME));
            }
            let pairs = skipped.cells.texels.iter().zip(&played.cells.texels);
            // Rounding may leave the two a step apart.
            assert!(pairs.filter(|(a, b)| a != b).count() <= 2, "{phase:?}");
        }
    }
}
