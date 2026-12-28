//! Maze generation and solving. No OS or graphics code.
//!
//! The generator is a port of the Swift MazieSaver (with the hang fix): short
//! random links form many small trees, which are then joined by a search from
//! the entrance that keeps extending from the furthest points.
//!
//! The web version's layout leaves out the short links, so the whole maze grows
//! from the entrance.

mod grown;
mod rng;
mod stepped;
pub use grown::Grown;
pub use rng::Rng;
pub use stepped::{Build, Builder};

pub const LEFT: u8 = 1;
pub const RIGHT: u8 = 2;
pub const TOP: u8 = 4;
pub const BOTTOM: u8 = 8;

const DIRS: [u8; 4] = [LEFT, RIGHT, TOP, BOTTOM];

fn opposite(dir: u8) -> u8 {
    match dir {
        LEFT => RIGHT,
        RIGHT => LEFT,
        TOP => BOTTOM,
        _ => TOP,
    }
}

/// How the generator shapes a maze.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Layout {
    /// Short random links, then joined; directions deliberately biased.
    #[default]
    Current,
    /// As the web version: no random links, directions shuffled evenly.
    Web,
}

impl Layout {
    pub const ALL: [Layout; 2] = [Layout::Current, Layout::Web];

    pub fn name(self) -> &'static str {
        match self {
            Layout::Current => "current",
            Layout::Web => "web",
        }
    }
}

pub struct Maze {
    pub width: usize,
    pub height: usize,
    /// One byte per cell, row by row from the top: which sides are open.
    pub cells: Vec<u8>,
    pub entrance: usize,
    pub exit: usize,
    /// Cells the main growth missed, left to the final rescanning pass.
    pub stragglers: usize,
}

/// What a solver did, in order. Renderers and cameras replay these.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    /// The solver moved into this cell.
    Visit(u32),
    /// Dead end: the solver is backing out of this cell.
    Abandon(u32),
    /// This cell is on the route; these come last, from the exit back.
    Path(u32),
}

impl Maze {
    pub fn neighbour(&self, cell: usize, dir: u8) -> Option<usize> {
        let (x, y) = (cell % self.width, cell / self.width);
        match dir {
            LEFT => (x > 0).then(|| cell - 1),
            RIGHT => (x + 1 < self.width).then(|| cell + 1),
            TOP => (y > 0).then(|| cell - self.width),
            _ => (y + 1 < self.height).then(|| cell + self.width),
        }
    }

    /// Cells reachable in one step. Entrance and exit openings lead nowhere.
    pub fn open_neighbours(&self, cell: usize) -> impl Iterator<Item = usize> + '_ {
        DIRS.into_iter()
            .filter(move |d| self.cells[cell] & d != 0)
            .filter_map(move |d| self.neighbour(cell, d))
    }

    fn connect(&mut self, cell: usize, dir: u8) -> Option<usize> {
        let other = self.neighbour(cell, dir)?;
        self.cells[cell] |= dir;
        self.cells[other] |= opposite(dir);
        Some(other)
    }

    pub fn generate(width: usize, height: usize, seed: u64) -> Maze {
        Maze::generate_with(width, height, seed, Layout::Current)
    }

    pub fn generate_with(width: usize, height: usize, seed: u64, layout: Layout) -> Maze {
        let mut rng = Rng::new(seed);
        let mut maze = Maze::closed(width, height);
        for cell in 0..maze.sweep_length(layout) {
            maze.sweep(cell, 0, &mut rng);
        }
        maze.open_ends(&mut rng);

        let mut joiner = Joiner::new(&maze, layout);
        joiner.run(&mut maze, &mut rng);
        maze
    }

    /// A grid with every wall closed.
    fn closed(width: usize, height: usize) -> Maze {
        let width = width.max(5);
        let height = height.max(5);
        assert!(width.saturating_mul(height) < u32::MAX as usize, "maze too large");
        Maze { width, height, cells: vec![0; width * height], entrance: 0, exit: 0, stragglers: 0 }
    }

    /// How many cells the first sweep visits.
    fn sweep_length(&self, layout: Layout) -> usize {
        if layout == Layout::Current { self.cells.len() } else { 0 }
    }

    /// Three quarters of the still isolated cells link to a random neighbour.
    /// `openings` are sides to ignore when judging whether a cell is isolated.
    /// Returns the side opened, if any.
    #[inline]
    fn sweep(&mut self, cell: usize, openings: u8, rng: &mut Rng) -> Option<u8> {
        if self.cells[cell] & !openings != 0 || rng.unit() > 0.75 {
            return None;
        }
        loop {
            let dir = DIRS[rng.below(4)];
            if self.connect(cell, dir).is_some() {
                return Some(dir);
            }
        }
    }

    /// Openings on two opposite edges.
    fn open_ends(&mut self, rng: &mut Rng) {
        let (width, height) = (self.width, self.height);
        if rng.unit() < 0.5 {
            self.entrance = rng.below(width);
            self.exit = (height - 1) * width + rng.below(width);
            self.cells[self.entrance] |= TOP;
            self.cells[self.exit] |= BOTTOM;
        } else {
            self.entrance = rng.below(height) * width;
            self.exit = rng.below(height) * width + width - 1;
            self.cells[self.entrance] |= LEFT;
            self.cells[self.exit] |= RIGHT;
        }
    }

    /// Steps from the entrance to the cell farthest from it.
    pub fn farthest(&self) -> u32 {
        // A ring of cells at each distance. With no loops, not going back is
        // enough to see each cell once.
        let mut ring = vec![(self.entrance, self.entrance)];
        let mut next = Vec::new();
        let mut distance = 0;
        loop {
            for &(cell, from) in &ring {
                next.extend(self.open_neighbours(cell).filter(|&n| n != from).map(|n| (n, cell)));
            }
            if next.is_empty() {
                return distance;
            }
            distance += 1;
            std::mem::swap(&mut ring, &mut next);
            next.clear();
        }
    }

    /// Depth-first search from entrance to exit, recorded step by step.
    pub fn solve_depth_first(&self) -> Vec<Event> {
        let mut events = Vec::new();
        let mut seen = vec![false; self.cells.len()];
        let mut route = vec![self.entrance];
        seen[self.entrance] = true;
        events.push(Event::Visit(self.entrance as u32));

        while let Some(&cell) = route.last() {
            if cell == self.exit {
                break;
            }
            match self.open_neighbours(cell).find(|&n| !seen[n]) {
                Some(next) => {
                    seen[next] = true;
                    route.push(next);
                    events.push(Event::Visit(next as u32));
                }
                None => {
                    route.pop();
                    events.push(Event::Abandon(cell as u32));
                }
            }
        }
        events.extend(route.iter().rev().map(|&c| Event::Path(c as u32)));
        events
    }
}

/// The four directions in random order.
fn shuffled(rng: &mut Rng) -> [u8; 4] {
    let mut dirs = DIRS;
    for i in (1..4).rev() {
        dirs.swap(i, rng.below(i + 1));
    }
    dirs
}

enum Entry {
    /// A cell we may want to grow a new link from.
    Grow { cell: usize, score: u32 },
    /// Placed under the exit; reaching it ends the main growth phase.
    Stop,
}

/// Joins the small trees into one, tracking each cell's distance from the entrance.
struct Joiner {
    layout: Layout,
    /// Distance from the entrance plus one; 0 means not reached yet.
    scores: Vec<u32>,
    frontier: std::collections::VecDeque<Entry>,
    /// Explicit stack, so that huge mazes cannot overflow the call stack.
    pending: Vec<(usize, u32)>,
}

impl Joiner {
    fn new(maze: &Maze, layout: Layout) -> Self {
        let scores = vec![0; maze.cells.len()];
        Joiner { layout, scores, frontier: Default::default(), pending: Vec::new() }
    }

    fn has_unreached_neighbour(&self, maze: &Maze, cell: usize) -> bool {
        DIRS.iter().filter_map(|&d| maze.neighbour(cell, d)).any(|n| self.scores[n] == 0)
    }

    /// Score everything newly reachable from `start`, depth first.
    fn explore(&mut self, maze: &Maze, start: usize, score: u32) {
        self.pending.push((start, score));
        while let Some((cell, score)) = self.pending.pop() {
            if self.scores[cell] != 0 {
                continue;
            }
            self.scores[cell] = score;

            if cell == maze.exit {
                self.frontier.push_front(Entry::Grow { cell, score });
                self.frontier.push_front(Entry::Stop);
            }

            let furthest = match self.frontier.back() {
                Some(Entry::Grow { score, .. }) => *score,
                Some(Entry::Stop) => u32::MAX,
                None => 0,
            };
            if score > furthest && self.has_unreached_neighbour(maze, cell) {
                self.frontier.push_back(Entry::Grow { cell, score });
            }

            // Reversed, so that they come off the stack left, right, top, bottom.
            for &dir in DIRS.iter().rev() {
                if maze.cells[cell] & dir != 0 {
                    if let Some(n) = maze.neighbour(cell, dir) {
                        if self.scores[n] == 0 {
                            self.pending.push((n, score + 1));
                        }
                    }
                }
            }
        }
    }

    /// Pick a direction towards an unreached neighbour. The current layout is
    /// deliberately biased, as in the Swift version; the bias is part of its
    /// texture. The web layout shuffles evenly.
    fn pick_unreached(&self, maze: &Maze, cell: usize, rng: &mut Rng) -> Option<u8> {
        let order = if self.layout == Layout::Web {
            shuffled(rng)
        } else if rng.unit() > 0.31 {
            match rng.below(4) {
                0 => [LEFT, RIGHT, TOP, BOTTOM],
                1 => [BOTTOM, LEFT, RIGHT, TOP],
                2 => [TOP, BOTTOM, LEFT, RIGHT],
                _ => [RIGHT, TOP, BOTTOM, LEFT],
            }
        } else {
            DIRS
        };
        order
            .into_iter()
            .find(|&d| maze.neighbour(cell, d).is_some_and(|n| self.scores[n] == 0))
    }

    fn run(&mut self, maze: &mut Maze, rng: &mut Rng) {
        self.explore(maze, maze.entrance, 1);

        while let Some(Entry::Grow { cell, score }) = self.frontier.pop_back() {
            if let Some(dir) = self.pick_unreached(maze, cell, rng) {
                maze.connect(cell, dir);
                self.scores[cell] = 0;
                self.explore(maze, cell, score);
            }
        }
        self.join_stragglers(maze, rng);
    }

    fn unreached(&self) -> usize {
        self.scores.iter().filter(|&&s| s == 0).count()
    }

    /// If `cell` is unreached but beside a reached one, the side to open and
    /// that neighbour's score.
    fn straggler_link(&self, maze: &Maze, cell: usize, rng: &mut Rng) -> Option<(u8, u32)> {
        if self.scores[cell] != 0 {
            return None;
        }
        shuffled(rng).into_iter().find_map(|d| {
            let n = maze.neighbour(cell, d)?;
            (self.scores[n] != 0).then(|| (d, self.scores[n]))
        })
    }

    /// The frontier only tracks the furthest cells, so join whatever is left.
    fn join_stragglers(&mut self, maze: &mut Maze, rng: &mut Rng) {
        maze.stragglers = self.unreached();
        let mut joined = maze.stragglers > 0;
        while joined {
            joined = false;
            for cell in 0..self.scores.len() {
                if let Some((dir, score)) = self.straggler_link(maze, cell, rng) {
                    maze.connect(cell, dir);
                    self.explore(maze, cell, score + 1);
                    self.frontier.clear();
                    joined = true;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A "perfect" maze: every cell reachable, exactly one route between any two.
    fn assert_perfect(m: &Maze) {
        let mut seen = vec![false; m.cells.len()];
        let mut todo = vec![m.entrance];
        seen[m.entrance] = true;
        let (mut reached, mut half_edges) = (1usize, 0usize);
        while let Some(c) = todo.pop() {
            for n in m.open_neighbours(c) {
                half_edges += 1;
                if !seen[n] {
                    seen[n] = true;
                    reached += 1;
                    todo.push(n);
                }
            }
        }
        assert_eq!(reached, m.cells.len(), "unreachable cells");
        assert_eq!(half_edges / 2, m.cells.len() - 1, "loops");
    }

    fn fingerprint(m: &Maze) -> u64 {
        m.cells.iter().fold(0xcbf2_9ce4_8422_2325, |a, &c| (a ^ c as u64).wrapping_mul(0x100_0000_01b3))
    }

    #[test]
    fn many_mazes_are_perfect() {
        for seed in 0..20_000 {
            assert_perfect(&Maze::generate(5 + seed as usize % 40, 5 + seed as usize % 29, seed));
        }
    }

    #[test]
    fn big_maze_is_perfect_without_deep_recursion() {
        assert_perfect(&Maze::generate(2000, 1000, 7));
    }

    #[test]
    fn web_mazes_are_perfect() {
        for seed in 0..20_000 {
            let (w, h) = (5 + seed as usize % 40, 5 + seed as usize % 29);
            assert_perfect(&Maze::generate_with(w, h, seed, Layout::Web));
        }
        assert_perfect(&Maze::generate_with(2000, 1000, 7, Layout::Web));
    }

    /// Fingerprints taken before layouts were added: replays must not change.
    #[test]
    fn current_layout_is_unchanged() {
        for (w, h, seed, hash, entrance, exit) in [
            (5, 5, 0, 0xe04e_c6c9_8313_3995_u64, 5, 4),
            (64, 48, 3, 0xb801_6c03_76bd_3bbe, 50, 3022),
            (321, 200, 99, 0x6f0c_6807_e53f_adf5, 209, 64183),
        ] {
            let m = Maze::generate(w, h, seed);
            assert_eq!((fingerprint(&m), m.entrance, m.exit), (hash, entrance, exit), "{w}x{h} seed {seed}");
        }
    }

    #[test]
    fn web_layout_is_unchanged() {
        for (w, h, seed, hash, entrance, exit) in [
            (5, 5, 0, 0x6b6d_fdfe_7668_6560_u64, 10, 4),
            (64, 48, 3, 0xa276_f01d_361e_bc08, 44, 3047),
            (321, 200, 99, 0xd554_92e4_3726_c758, 10, 64146),
        ] {
            let m = Maze::generate_with(w, h, seed, Layout::Web);
            assert_eq!((fingerprint(&m), m.entrance, m.exit), (hash, entrance, exit), "{w}x{h} seed {seed}");
        }
    }

    #[test]
    fn same_seed_same_maze() {
        assert_eq!(Maze::generate(64, 48, 3).cells, Maze::generate(64, 48, 3).cells);
        assert_ne!(Maze::generate(64, 48, 3).cells, Maze::generate(64, 48, 4).cells);
    }

    #[test]
    fn solution_runs_from_exit_back_to_entrance_through_open_walls() {
        for seed in 0..200 {
            let m = Maze::generate(60, 40, seed);
            let path: Vec<usize> = m
                .solve_depth_first()
                .iter()
                .filter_map(|e| match e {
                    Event::Path(c) => Some(*c as usize),
                    _ => None,
                })
                .collect();
            assert_eq!(path.first(), Some(&m.exit));
            assert_eq!(path.last(), Some(&m.entrance));
            assert!(path.windows(2).all(|w| m.open_neighbours(w[0]).any(|n| n == w[1])));
        }
    }
}
