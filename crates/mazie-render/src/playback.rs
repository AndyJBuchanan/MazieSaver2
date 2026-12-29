//! One maze's round: build, pause, clear, solve, trace, hold, with the camera
//! moving in before the solve and back out after it if it follows. It keeps the cell data up to date for
//! the renderer. No GPU calls.

use crate::camera::{TILT, TURN, Track, between, whole_solid};
use crate::pace::Timetable;
use crate::recipe::{
    Dimension, Recipe, Solve, View, build_seconds, route_seconds, solve_seconds, trace_seconds,
};
use crate::view::Camera;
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
/// The camera's move in to the entrance, after a moment on the whole maze.
const APPROACH_SECONDS: f64 = 3.0;
const STILL_SECONDS: f64 = 1.0;
/// Its move back out.
const RETURN_SECONDS: f64 = 3.0;
/// How long the answer stays up, after an animated solve and when only shown.
const HOLD_SECONDS: f64 = 2.0;
const SHOWN_SECONDS: f64 = 4.0;
/// How many cells of track each way the 3D view looks over to choose its turn.
/// A search keeps doubling back, so it looks much further.
const ROUTE_TURN_WINDOW: f64 = 16.0;
const SEARCH_TURN_WINDOW: f64 = 40.0;
/// The turn is also averaged over this long each way, so that it swings no
/// faster than the full turn either way in this time, however fast the head.
const TURN_SECONDS: f64 = 3.0;
const TURN_SAMPLES: usize = 48;

/// The parts of a round, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Phase {
    Start,
    Build,
    Pause,
    Clear,
    Approach,
    Solve,
    Return,
    Trace,
    Hold,
}

impl Phase {
    pub const ALL: [Phase; 9] = [
        Phase::Start,
        Phase::Build,
        Phase::Pause,
        Phase::Clear,
        Phase::Approach,
        Phase::Solve,
        Phase::Return,
        Phase::Trace,
        Phase::Hold,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Phase::Start => "start",
            Phase::Build => "build",
            Phase::Pause => "pause",
            Phase::Clear => "clear",
            Phase::Approach => "approach",
            Phase::Solve => "solve",
            Phase::Trace => "trace",
            Phase::Return => "return",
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
    /// The side the head is making for, numbered as the side entered (0 for
    /// none: a dead end).
    pub head_exit: u8,
    /// The solver state the head fills its cell with.
    pub head_state: u8,
    /// Rows changed since the last upload.
    dirty: Option<(usize, usize)>,
    /// The distance that gets the far build colour.
    farthest: u32,
}

impl Cells {
    fn new(maze: &Maze) -> Cells {
        let (width, height) = (maze.width, maze.height);
        let texels = maze.cells.iter().map(|&c| [c, 0]).collect();
        Cells {
            width,
            height,
            texels,
            head: [0.0; 4],
            head_exit: 0,
            head_state: 1,
            dirty: Some((0, height - 1)),
            farthest: 1,
        }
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

    /// The cells to the left, right, top and bottom, with those sides' bits.
    fn sides(&self, cell: usize) -> [(u8, Option<usize>); 4] {
        let (x, y) = (cell % self.width, cell / self.width);
        [
            (LEFT, (x > 0).then(|| cell - 1)),
            (RIGHT, (x + 1 < self.width).then(|| cell + 1)),
            (TOP, (y > 0).then(|| cell - self.width)),
            (BOTTOM, (y + 1 < self.height).then(|| cell + self.width)),
        ]
    }

    /// Sides are counted from 0 here, in the order of `sides`.
    fn put_head(&mut self, cell: usize, progress: f32, entry: usize, exit: Option<usize>) {
        let (x, y) = (cell % self.width, cell / self.width);
        self.head = [x as f32, y as f32, entry as f32 + 1.0, progress];
        self.head_exit = exit.map_or(0, |side| side as u8 + 1);
    }

    fn no_head(&mut self) {
        self.head = [0.0; 4];
        self.head_exit = 0;
    }

    /// The cell the solver is part way into, how far (0 to 1), and the cell it
    /// goes to next. With no next cell it makes for an opening, if there is one.
    fn set_head(&mut self, head: Option<(usize, f32, Option<usize>)>) {
        self.no_head();
        let Some((cell, progress, next)) = head else { return };
        // Entered from the open side already reached; the entrance, from outside.
        let sides = self.sides(cell);
        let open = |bit: u8| self.texels[cell][0] & bit != 0;
        let from = sides
            .iter()
            .position(|&(bit, n)| open(bit) && n.is_some_and(|n| self.texels[n][0] & STATE != 0))
            .or_else(|| sides.iter().position(|&(bit, n)| open(bit) && n.is_none()));
        let Some(from) = from else { return };
        let to = match next {
            Some(next) => sides.iter().position(|&(_, n)| n == Some(next)),
            None => (0..4).find(|&s| s != from && open(sides[s].0) && sides[s].1.is_none()),
        };
        self.put_head(cell, progress, from, to);
    }

    /// The head backing out of `cell`, towards the one neighbour still on the
    /// search's path. It comes from the `child` just abandoned, or at a dead end
    /// from the far side.
    fn set_retreating_head(&mut self, cell: usize, progress: f32, child: Option<usize>) {
        self.no_head();
        let sides = self.sides(cell);
        let parent = sides.iter().position(|&(bit, n)| {
            self.texels[cell][0] & bit != 0 && n.is_some_and(|n| self.texels[n][0] & STATE == 0x10)
        });
        // The entrance has none, but is only abandoned if there is no way through.
        let Some(parent) = parent else { return };
        let from = child.and_then(|child| sides.iter().position(|&(_, n)| n == Some(child)));
        // Sides come in opposite pairs.
        self.put_head(cell, progress, from.unwrap_or(parent ^ 1), Some(parent));
    }
}

pub(crate) struct Playback {
    pub recipe: Recipe,
    pub cells: Cells,
    events: Vec<Event>,
    /// Where the route starts in `events`. It runs from the exit back.
    route: usize,
    /// What the camera follows, if it does.
    track: Option<Track>,
    /// The pace of a followed search; other solves run evenly.
    timetable: Option<Timetable>,
    /// Times the usual speed with the whole maze in view, and in the solve.
    speed: f64,
    solve_speed: f64,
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
        let first = if builder.is_some() { Phase::Start } else { Phase::Approach };
        let track = (recipe.view == View::Follow).then(|| {
            let centre = |&e: &Event| {
                let (Event::Path(c) | Event::Visit(c) | Event::Abandon(c)) = e;
                let c = c as usize;
                [(c % maze.width) as f64 + 0.5, (c / maze.width) as f64 + 0.5]
            };
            // The head's way: every step of the search, or the route from the
            // entrance.
            Track::new(match recipe.solve {
                Solve::Every => events[..route].iter().map(centre).collect(),
                _ => events[route..].iter().rev().map(centre).collect(),
            })
        });
        let followed = recipe.view == View::Follow;
        let speed = recipe.pace.whole();
        let solve_speed = if followed { recipe.pace.followed() } else { speed };
        let timetable = (followed && recipe.solve == Solve::Every)
            .then(|| Timetable::new(&events[..route], solve_speed));
        let mut playback = Playback {
            recipe,
            cells,
            events,
            route,
            track,
            timetable,
            speed,
            solve_speed,
            builder,
            phase: first,
            time: 0.0,
            done: 0,
        };
        // Hurried if it would last too long.
        if let Some(longest) = playback.recipe.pace.longest {
            let (fixed, rest) = playback.seconds();
            let hurry = (rest / (longest - fixed)).max(1.0);
            if hurry > 1.0 {
                playback.speed *= hurry;
                playback.solve_speed *= hurry;
                if playback.timetable.is_some() {
                    playback.timetable =
                        Some(Timetable::new(&playback.events[..route], playback.solve_speed));
                }
            }
        }
        playback.enter(first);
        playback
    }

    /// Start a phase, or the next one this round has.
    fn enter(&mut self, phase: Phase) {
        let phase = match phase {
            Phase::Approach if self.track.is_none() => Phase::Solve,
            Phase::Return if self.track.is_none() => Phase::Trace,
            other => other,
        };
        let phase = match phase {
            Phase::Trace if self.recipe.solve != Solve::Every => Phase::Hold,
            // A solve that is only shown appears all at once.
            Phase::Solve if self.recipe.solve == Solve::Shown => {
                for &event in &self.events {
                    self.cells.solve(event);
                }
                Phase::Hold
            }
            other => other,
        };
        (self.phase, self.time, self.done) = (phase, 0.0, 0);
    }

    /// Cells on the route.
    fn route_cells(&self) -> usize {
        self.events.len() - self.route
    }

    /// How long the round lasts in all: the parts that always take as long, and those
    /// that go by the speed.
    fn seconds(&self) -> (f64, f64) {
        let (mut fixed, mut rest) = (0.0, 0.0);
        for phase in Phase::ALL {
            let here = match phase {
                Phase::Start | Phase::Build | Phase::Pause | Phase::Clear => self.builder.is_some(),
                Phase::Approach | Phase::Return => self.track.is_some(),
                Phase::Solve => self.recipe.solve != Solve::Shown,
                Phase::Trace => self.recipe.solve == Solve::Every,
                Phase::Hold => true,
            };
            let goes_by_speed = matches!(phase, Phase::Build | Phase::Solve | Phase::Trace);
            if here {
                *(if goes_by_speed { &mut rest } else { &mut fixed }) += self.length_of(phase);
            }
        }
        (fixed, rest)
    }

    /// How long the current phase lasts.
    fn length(&self) -> f64 {
        self.length_of(self.phase)
    }

    fn length_of(&self, phase: Phase) -> f64 {
        match phase {
            Phase::Start => START_SECONDS,
            Phase::Build => build_seconds(self.cells.texels.len()) / self.speed,
            Phase::Pause => PAUSE_SECONDS,
            Phase::Clear => CLEAR_SECONDS,
            Phase::Approach => APPROACH_SECONDS,
            Phase::Solve if self.recipe.solve == Solve::Route => {
                route_seconds(self.route_cells(), self.recipe.view) / self.solve_speed
            }
            Phase::Solve => match &self.timetable {
                Some(timetable) => timetable.seconds(),
                None => solve_seconds(self.route) / self.solve_speed,
            },
            Phase::Trace => trace_seconds(self.route_cells()) / self.speed,
            Phase::Return => RETURN_SECONDS,
            Phase::Hold if self.recipe.solve == Solve::Shown => SHOWN_SECONDS,
            Phase::Hold => HOLD_SECONDS,
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Whether the camera is on its way in, following, or on its way out.
    pub fn moving(&self) -> bool {
        self.track.is_some() && matches!(self.phase, Phase::Approach | Phase::Solve | Phase::Return)
    }

    /// Where the camera is now.
    pub fn camera(&self, screen: (u32, u32)) -> Camera {
        let maze = (self.cells.width, self.cells.height);
        let solid = self.recipe.dimension == Dimension::Solid;
        // In 3D the whole maze is seen from straight overhead; the view leans
        // and turns only as it closes in.
        let whole = if solid { whole_solid(maze, screen) } else { Camera::whole(maze, screen) };
        let Some(track) = &self.track else { return whole };
        // The view this far through the solve. The head's tip is half a cell
        // behind its cell's place on the track.
        let seconds = match &self.timetable {
            Some(timetable) => timetable.seconds(),
            None => route_seconds(self.route_cells(), self.recipe.view) / self.solve_speed,
        };
        // How far along the track the head is, this long into the solve.
        let position_at = |time: f64| match &self.timetable {
            Some(timetable) => timetable.position(time.clamp(0.0, seconds)),
            None => (time / seconds).clamp(0.0, 1.0) * track.len() as f64,
        };
        let at = |progress: f64| {
            let time = progress * seconds;
            let position = position_at(time);
            let pull = self.timetable.as_ref().map_or(1.0, |timetable| timetable.pull(time));
            let camera = track.follow(position - 0.5, pull, maze, screen);
            if !solid {
                return camera;
            }
            let window = match self.recipe.solve {
                Solve::Every => SEARCH_TURN_WINDOW,
                _ => ROUTE_TURN_WINDOW,
            };
            let turns = (0..TURN_SAMPLES).map(|k| {
                let ahead = ((k as f64 + 0.5) / TURN_SAMPLES as f64 * 2.0 - 1.0) * TURN_SECONDS;
                track.turn(position_at(time + ahead) - 0.5, window)
            });
            let yaw = turns.sum::<f32>() / TURN_SAMPLES as f32;
            Camera { tilt: TILT, yaw: yaw.clamp(-TURN, TURN), ..camera }
        };
        let progress = (self.time / self.length()).min(1.0);
        match self.phase {
            Phase::Approach => {
                let moving = (self.time - STILL_SECONDS) / (APPROACH_SECONDS - STILL_SECONDS);
                between(whole, at(0.0), moving)
            }
            Phase::Solve => at(progress),
            Phase::Return => between(whole, at(1.0), 1.0 - progress),
            _ => whole,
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
            Phase::Solve if self.recipe.solve == Solve::Route => self.run_route(progress),
            Phase::Solve => {
                let position = match &self.timetable {
                    Some(t) if progress < 1.0 => t.position(self.time),
                    _ => progress * self.route as f64,
                };
                self.play_events(0, self.route, position);
            }
            Phase::Trace => {
                let cells = self.route_cells() as f64;
                self.play_events(self.route, self.events.len(), progress * cells);
            }
            Phase::Start | Phase::Pause | Phase::Approach | Phase::Return | Phase::Hold => {}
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
            Phase::Clear => Phase::Approach,
            Phase::Approach => Phase::Solve,
            Phase::Solve => Phase::Return,
            Phase::Return => Phase::Trace,
            Phase::Trace => Phase::Hold,
            Phase::Hold => return true,
        };
        self.enter(next);
        false
    }

    /// Apply the events from `start` to `end`, as far as `position` of them.
    fn play_events(&mut self, start: usize, end: usize, position: f64) {
        let position = position.min((end - start) as f64);
        let target = position as usize;
        for &event in &self.events[start + self.done..start + target] {
            self.cells.solve(event);
        }
        self.done = target;
        self.cells.head_state = 1;
        let head = match self.events.get(start + target) {
            // Backing out is only shown when following.
            Some(&Event::Abandon(c)) if self.track.is_some() => {
                // The event before is the child's, unless this is a dead end.
                let child = match target.checked_sub(1).map(|k| self.events[start + k]) {
                    Some(Event::Abandon(child)) => Some(child as usize),
                    _ => None,
                };
                self.cells.head_state = 2;
                self.cells.set_retreating_head(c as usize, position.fract() as f32, child);
                return;
            }
            Some(&Event::Visit(c)) => {
                // Turn towards where the search goes from here, unless it backs
                // straight out.
                let next = match self.events.get(start + target + 1) {
                    Some(&Event::Visit(n)) => Some(n as usize),
                    _ => None,
                };
                Some((c as usize, position.fract() as f32, next))
            }
            _ => None,
        };
        self.cells.set_head(head);
    }

    /// Run the head along the route from the entrance, as far as `progress`.
    fn run_route(&mut self, progress: f64) {
        let position = progress * self.route_cells() as f64;
        let target = position as usize;
        let last = self.events.len() - 1;
        for k in self.done..target {
            self.cells.solve(self.events[last - k]);
        }
        self.done = target;
        let cell = |k: usize| {
            let (Event::Path(c) | Event::Visit(c) | Event::Abandon(c)) = self.events[last - k];
            c as usize
        };
        let head = (target < self.route_cells()).then(|| {
            let next = (target + 1 < self.route_cells()).then(|| cell(target + 1));
            (cell(target), position.fract() as f32, next)
        });
        self.cells.head_state = 3;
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

    const SCREEN: (u32, u32) = (900, 600);

    fn round(build: bool, solve: Solve, layout: Layout, seed: u64) -> (Maze, Playback) {
        viewed(build, solve, View::Whole, layout, seed)
    }

    fn viewed(build: bool, solve: Solve, view: View, layout: Layout, seed: u64) -> (Maze, Playback) {
        sized((WIDTH, HEIGHT), build, solve, view, layout, seed)
    }

    fn sized(
        (width, height): (usize, usize),
        build: bool,
        solve: Solve,
        view: View,
        layout: Layout,
        seed: u64,
    ) -> (Maze, Playback) {
        let choices = Choices {
            animate_build: Some(build),
            solve: Some(solve),
            view: Some(view),
            layout: Some(layout),
            // Flat, whatever the seed would pick; a test asking for solid says so.
            dimension: Some(Dimension::Flat),
            ..Default::default()
        };
        let screen = Screen { width: 900, height: 600, scale: 1.0 };
        let recipe = Recipe::pick(seed, screen, choices, None);
        let maze = Maze::generate_with(width, height, seed, layout);
        let builder = build.then(|| Builder::new(width, height, seed, layout));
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
            let (maze, mut playback) = round(true, Solve::Every, layout, 5);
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
            use Phase as P;
            assert_eq!(phases, [P::Start, P::Build, P::Pause, P::Clear, P::Solve, P::Trace, P::Hold]);
            assert_eq!(playback.cells.texels, solved(&maze));
            assert_eq!(playback.cells.head, [0.0; 4]);
        }
    }

    #[test]
    fn instant_build_starts_at_the_solve() {
        let (maze, mut playback) = round(false, Solve::Every, Layout::Current, 5);
        assert_eq!(playback.cells.texels, Cells::new(&maze).texels);
        let mut phases = Vec::new();
        play(&mut playback, |p| phases.push(p.phase));
        assert_eq!(phases, [Phase::Solve, Phase::Trace, Phase::Hold]);
        assert_eq!(playback.cells.texels, solved(&maze));
    }

    #[test]
    fn shown_solve_appears_at_once() {
        let (maze, mut playback) = round(false, Solve::Shown, Layout::Current, 5);
        assert_eq!(playback.cells.texels, solved(&maze));
        assert!((play(&mut playback, |_| {}) - SHOWN_SECONDS).abs() < 0.05);

        let (maze, mut playback) = round(true, Solve::Shown, Layout::Current, 5);
        let mut phases = Vec::new();
        play(&mut playback, |p| phases.push(p.phase));
        assert_eq!(phases, [Phase::Start, Phase::Build, Phase::Pause, Phase::Clear, Phase::Hold]);
        assert_eq!(playback.cells.texels, solved(&maze));
    }

    #[test]
    fn skipping_matches_playing() {
        for phase in [Phase::Build, Phase::Clear, Phase::Solve, Phase::Trace] {
            let (_, mut skipped) = round(true, Solve::Every, Layout::Current, 8);
            skipped.skip_to(phase, 0.5);
            assert_eq!(skipped.phase, phase);

            let (_, mut played) = round(true, Solve::Every, Layout::Current, 8);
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

    #[test]
    fn route_only_runs_from_entrance_to_exit() {
        let (maze, mut playback) = round(false, Solve::Route, Layout::Web, 5);
        let path = |p: &Playback| {
            p.cells.texels.iter().filter(|t| (t[0] & STATE) >> 4 == 3).count()
        };
        playback.skip_to(Phase::Solve, 0.5);
        // The marked cells join up from the entrance, and nothing else is marked.
        let marked = |c: usize| playback.cells.texels[c][0] & STATE != 0;
        let mut seen = vec![false; maze.cells.len()];
        let mut todo = vec![maze.entrance];
        let mut joined = 0;
        while let Some(c) = todo.pop() {
            if marked(c) && !seen[c] {
                seen[c] = true;
                joined += 1;
                todo.extend(maze.open_neighbours(c));
            }
        }
        assert_eq!(joined, path(&playback));
        assert!(joined > 0 && joined < playback.route_cells());
        assert_eq!(playback.cells.head_state, 3);
        assert_ne!(playback.cells.head, [0.0; 4]);

        let (_, mut playback) = round(false, Solve::Route, Layout::Web, 5);
        let mut phases = Vec::new();
        play(&mut playback, |p| phases.push(p.phase));
        assert_eq!(phases, [Phase::Solve, Phase::Hold]);
        assert_eq!(path(&playback), playback.route_cells());
        let visited = playback.cells.texels.iter().filter(|t| t[0] & STATE != 0).count();
        assert_eq!(visited, playback.route_cells());
    }

    /// The side of `cell` that faces `other`, or its opening if `other` is None.
    fn side(maze: &Maze, cell: usize, other: Option<usize>) -> u8 {
        let (x, y) = (cell % maze.width, cell / maze.width);
        let bit = match other {
            Some(o) if o + 1 == cell => LEFT,
            Some(o) if o == cell + 1 => RIGHT,
            Some(o) if o + maze.width == cell => TOP,
            Some(o) => {
                assert_eq!(o, cell + maze.width);
                BOTTOM
            }
            None if x == 0 && maze.cells[cell] & LEFT != 0 => LEFT,
            None if x + 1 == maze.width && maze.cells[cell] & RIGHT != 0 => RIGHT,
            None if y == 0 && maze.cells[cell] & TOP != 0 => TOP,
            None => BOTTOM,
        };
        bit.trailing_zeros() as u8 + 1
    }

    #[test]
    fn head_enters_and_leaves_by_the_route() {
        for solve in [Solve::Route, Solve::Every] {
            for seed in 1..=8 {
                let (maze, mut playback) = round(false, solve, Layout::Web, seed);
                let events = maze.solve_depth_first();
                // The cells the head goes through, in order, and where each was
                // entered from and is left to.
                let search = &events[..playback.route];
                let steps: Vec<usize> = match solve {
                    Solve::Route => events[playback.route..]
                        .iter()
                        .rev()
                        .map(|e| match e {
                            Event::Path(c) => *c as usize,
                            _ => unreachable!(),
                        })
                        .collect(),
                    _ => (0..search.len()).collect(),
                };
                let mut stack: Vec<usize> = Vec::new();
                for (k, &step) in steps.iter().enumerate() {
                    let (cell, previous, next) = match solve {
                        Solve::Route => {
                            (step, k.checked_sub(1).map(|j| steps[j]), steps.get(k + 1).copied())
                        }
                        _ => match search[step] {
                            Event::Visit(c) => {
                                let previous = stack.last().copied();
                                stack.push(c as usize);
                                let next = match search.get(step + 1) {
                                    Some(&Event::Visit(n)) => Some(n as usize),
                                    _ => None,
                                };
                                (c as usize, previous, next)
                            }
                            _ => {
                                stack.pop();
                                continue;
                            }
                        },
                    };
                    // Half way through this step.
                    let progress = (k as f64 + 0.5) / steps.len() as f64;
                    let more = progress * playback.length() - playback.time;
                    assert!(playback.timetable.is_none());
                    playback.advance(more);

                    let [x, y, from, _] = playback.cells.head;
                    assert_eq!(y as usize * WIDTH + x as usize, cell);
                    assert_eq!(from as u8, side(&maze, cell, previous));
                    let dead_end = next.is_none() && cell != maze.exit;
                    let to = if dead_end { 0 } else { side(&maze, cell, next) };
                    assert_eq!(playback.cells.head_exit, to, "{solve:?} cell {cell}");
                }
            }
        }
    }

    #[test]
    fn followed_search_walks_cell_by_cell() {
        for seed in 1..=8 {
            let (maze, mut playback) = viewed(false, Solve::Every, View::Follow, Layout::Web, seed);
            let search = maze.solve_depth_first()[..playback.route].to_vec();
            playback.skip_to(Phase::Solve, 0.0);
            let cell = |e: Event| {
                let (Event::Path(c) | Event::Visit(c) | Event::Abandon(c)) = e;
                c as usize
            };
            // The cells on the path from the entrance.
            let mut stack: Vec<usize> = Vec::new();
            for (k, &event) in search.iter().enumerate() {
                let timetable = playback.timetable.as_ref().expect("a followed search");
                let more = timetable.time_of(k as f64 + 0.5) - playback.time;
                playback.advance(more);
                let [x, y, from, _] = playback.cells.head;
                let here = cell(event);
                assert_eq!(y as usize * WIDTH + x as usize, here);
                let before = k.checked_sub(1).map(|j| search[j]);
                match event {
                    Event::Visit(_) => {
                        assert_eq!(playback.cells.head_state, 1);
                        assert_eq!(from as u8, side(&maze, here, stack.last().copied()));
                        stack.push(here);
                    }
                    _ => {
                        stack.pop();
                        let parent = side(&maze, here, stack.last().copied());
                        assert_eq!(playback.cells.head_state, 2);
                        assert_eq!(playback.cells.head_exit, parent);
                        match before {
                            Some(Event::Abandon(c)) => {
                                assert_eq!(from as u8, side(&maze, here, Some(c as usize)));
                            }
                            // A dead end: straight back from the far side.
                            _ => assert_eq!(from as u8 - 1, (parent - 1) ^ 1),
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn solid_view_leans_and_turns_only_while_close() {
        for solve in [Solve::Route, Solve::Every] {
            let size = if solve == Solve::Every { (40, 25) } else { (WIDTH, HEIGHT) };
            let (mut turned, mut fastest) = (0.0f32, 0.0f32);
            let (mut total, mut frames) = (0.0f32, 0);
            for seed in 1..=8 {
                let (_, mut playback) = sized(size, false, solve, View::Follow, Layout::Web, seed);
                playback.recipe.dimension = Dimension::Solid;
                let mut last = playback.camera(SCREEN);
                assert_eq!((last.tilt, last.yaw), (0.0, 0.0));
                while !playback.advance(FRAME) {
                    let camera = playback.camera(SCREEN);
                    match playback.phase {
                        Phase::Solve => assert_eq!(camera.tilt, TILT),
                        Phase::Trace | Phase::Hold => {
                            assert_eq!((camera.tilt, camera.yaw), (0.0, 0.0));
                        }
                        _ => assert!((0.0..=TILT).contains(&camera.tilt)),
                    }
                    assert!(camera.yaw.abs() <= TURN);
                    turned = turned.max(camera.yaw.abs());
                    if playback.phase == Phase::Solve {
                        (total, frames) = (total + camera.yaw.abs(), frames + 1);
                    }
                    fastest = fastest.max((camera.yaw - last.yaw).abs() / FRAME as f32);
                    last = camera;
                }
            }
            let (turned, fastest) = (turned.to_degrees(), fastest.to_degrees());
            let typical = (total / frames as f32).to_degrees();
            println!(
                "{}: turns up to {turned:.0} degrees ({typical:.0} on average), {fastest:.1} a second",
                solve.name()
            );
            assert!(turned > 5.0 && fastest < 17.0, "{turned} {fastest}");
        }
    }

    #[test]
    fn followed_round_keeps_the_head_in_view_without_jumps() {
        let rounds = [(true, 1), (false, 2), (false, 3), (false, 4), (false, 5)];
        let solves = [Solve::Route, Solve::Every];
        for (solve, (build, seed)) in solves.into_iter().flat_map(|s| rounds.map(|r| (s, r))) {
            // A followed search is only ever of a small maze.
            let size = if solve == Solve::Every { (40, 25) } else { (WIDTH, HEIGHT) };
            let (maze, mut playback) = sized(size, build, solve, View::Follow, Layout::Web, seed);
            let mut phases = Vec::new();
            let whole = playback.camera(SCREEN);
            let mut last = whole;
            loop {
                if phases.last() != Some(&playback.phase) {
                    phases.push(playback.phase);
                }
                if playback.advance(FRAME) {
                    break;
                }
                let camera = playback.camera(SCREEN);
                // The middle moves little on screen, and the zoom changes
                // little, from one frame to the next.
                let moved = (0..2)
                    .map(|k| (camera.centre[k] - last.centre[k]).abs() * camera.cell_px)
                    .fold(0.0, f32::max);
                assert!(moved < 30.0, "moved {moved} in {:?}", playback.phase);
                assert!((camera.cell_px / last.cell_px).ln().abs() < 0.03, "{:?}", playback.phase);
                last = camera;

                let [x, y, side, _] = playback.cells.head;
                if playback.phase == Phase::Solve && side > 0.0 {
                    for (k, cell) in [x, y].into_iter().enumerate() {
                        let from_middle = (cell + 0.5 - camera.centre[k]) * camera.cell_px;
                        let half = [SCREEN.0, SCREEN.1][k] as f32 / 2.0;
                        assert!(from_middle.abs() < half - camera.cell_px, "head off screen");
                    }
                }
            }
            use Phase as P;
            let mut expected = vec![];
            if build {
                expected.extend([P::Start, P::Build, P::Pause, P::Clear]);
            }
            expected.extend([P::Approach, P::Solve, P::Return]);
            if solve == Solve::Every {
                expected.push(P::Trace);
            }
            expected.push(P::Hold);
            assert_eq!(phases, expected);
            if solve == Solve::Every {
                assert_eq!(playback.cells.texels, solved(&maze));
            }
            assert_eq!((last.centre, last.cell_px, last.snap), (whole.centre, whole.cell_px, true));
        }
    }

    /// Play a round to its end in seconds.
    fn played(solve: Solve, view: View, settings: crate::Settings, seed: u64) -> f64 {
        let choices = Choices {
            animate_build: Some(true),
            solve: Some(solve),
            view: Some(view),
            settings,
            ..Default::default()
        };
        let screen = Screen { width: 2940, height: 1912, scale: 2.0 };
        let recipe = Recipe::pick(seed, screen, choices, None);
        let (width, height) = recipe.maze_size(screen);
        let maze = Maze::generate_with(width, height, seed, recipe.layout);
        let builder = Builder::new(width, height, seed, recipe.layout);
        let mut playback = Playback::new(recipe, &maze, maze.solve_depth_first(), Some(builder));
        let mut time = FRAME;
        while !playback.advance(FRAME) {
            time += FRAME;
        }
        time
    }

    #[test]
    fn rounds_keep_to_the_speed_and_the_longest_time() {
        use crate::Settings;
        for (solve, view) in [
            (Solve::Every, View::Whole),
            (Solve::Route, View::Whole),
            (Solve::Every, View::Follow),
            (Solve::Route, View::Follow),
        ] {
            for seed in 1..4 {
                let at = |speed, longest| played(solve, view, Settings { speed, longest, ..Settings::DEFAULT }, seed);
                let usual = at(0, 0);
                assert!(at(4, 0) < usual && usual < at(-4, 0), "{solve:?} {view:?}");
                // Each phase may run on to the end of its last frame.
                let limited = at(-4, 1);
                assert!((59.0..60.2).contains(&limited), "{solve:?} {view:?} {limited}");
                if usual < 60.0 {
                    assert_eq!(at(0, 1), usual);
                }
            }
        }
    }
}
