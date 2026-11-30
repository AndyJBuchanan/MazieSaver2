//! Maze generation and solving. No OS or graphics code.
//!
//! The generator is a port of the Swift MazieSaver (with the hang fix): short
//! random links form many small trees, which are then joined by a search from
//! the entrance that keeps extending from the furthest points.

mod rng;
pub use rng::Rng;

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

pub struct Maze {
    pub width: usize,
    pub height: usize,
    /// One byte per cell, row by row from the top: which sides are open.
    pub cells: Vec<u8>,
    pub entrance: usize,
    pub exit: usize,
}

/// What a solver did, in order. Renderers and cameras replay these.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Event {
    /// The solver moved into this cell.
    Visit(u32),
    /// Dead end: the solver is backing out of this cell.
    Abandon(u32),
    /// This cell is on the route from entrance to exit.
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
        let width = width.max(5);
        let height = height.max(5);
        assert!(width.saturating_mul(height) < u32::MAX as usize, "maze too large");
        let mut rng = Rng::new(seed);
        let mut maze = Maze { width, height, cells: vec![0; width * height], entrance: 0, exit: 0 };

        // Three quarters of the still isolated cells link to a random neighbour.
        for cell in 0..maze.cells.len() {
            if maze.cells[cell] != 0 || rng.unit() > 0.75 {
                continue;
            }
            while maze.connect(cell, DIRS[rng.below(4)]).is_none() {}
        }

        // Openings on two opposite edges.
        if rng.unit() < 0.5 {
            maze.entrance = rng.below(width);
            maze.exit = (height - 1) * width + rng.below(width);
            maze.cells[maze.entrance] |= TOP;
            maze.cells[maze.exit] |= BOTTOM;
        } else {
            maze.entrance = rng.below(height) * width;
            maze.exit = rng.below(height) * width + width - 1;
            maze.cells[maze.entrance] |= LEFT;
            maze.cells[maze.exit] |= RIGHT;
        }

        Joiner::new(&mut maze).run(&mut rng);
        maze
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
        events.extend(route.iter().map(|&c| Event::Path(c as u32)));
        events
    }
}

enum Entry {
    /// A cell we may want to grow a new link from.
    Grow { cell: usize, score: u32 },
    /// Placed under the exit; reaching it ends the main growth phase.
    Stop,
}

/// Joins the small trees into one, tracking each cell's distance from the entrance.
struct Joiner<'a> {
    maze: &'a mut Maze,
    /// Distance from the entrance plus one; 0 means not reached yet.
    scores: Vec<u32>,
    frontier: std::collections::VecDeque<Entry>,
    /// Explicit stack, so that huge mazes cannot overflow the call stack.
    pending: Vec<(usize, u32)>,
}

impl<'a> Joiner<'a> {
    fn new(maze: &'a mut Maze) -> Self {
        let scores = vec![0; maze.cells.len()];
        Joiner { maze, scores, frontier: Default::default(), pending: Vec::new() }
    }

    fn has_unreached_neighbour(&self, cell: usize) -> bool {
        DIRS.iter().filter_map(|&d| self.maze.neighbour(cell, d)).any(|n| self.scores[n] == 0)
    }

    /// Score everything newly reachable from `start`, depth first.
    fn explore(&mut self, start: usize, score: u32) {
        self.pending.push((start, score));
        while let Some((cell, score)) = self.pending.pop() {
            if self.scores[cell] != 0 {
                continue;
            }
            self.scores[cell] = score;

            if cell == self.maze.exit {
                self.frontier.push_front(Entry::Grow { cell, score });
                self.frontier.push_front(Entry::Stop);
            }

            let furthest = match self.frontier.back() {
                Some(Entry::Grow { score, .. }) => *score,
                Some(Entry::Stop) => u32::MAX,
                None => 0,
            };
            if score > furthest && self.has_unreached_neighbour(cell) {
                self.frontier.push_back(Entry::Grow { cell, score });
            }

            // Reversed, so that they come off the stack left, right, top, bottom.
            for &dir in DIRS.iter().rev() {
                if self.maze.cells[cell] & dir != 0 {
                    if let Some(n) = self.maze.neighbour(cell, dir) {
                        if self.scores[n] == 0 {
                            self.pending.push((n, score + 1));
                        }
                    }
                }
            }
        }
    }

    /// Pick a direction towards an unreached neighbour. Deliberately biased,
    /// as in the original; the bias is part of the maze's texture.
    fn pick_unreached(&self, cell: usize, rng: &mut Rng) -> Option<u8> {
        let order = if rng.unit() > 0.31 {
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
            .find(|&d| self.maze.neighbour(cell, d).is_some_and(|n| self.scores[n] == 0))
    }

    fn run(&mut self, rng: &mut Rng) {
        self.explore(self.maze.entrance, 1);

        while let Some(Entry::Grow { cell, score }) = self.frontier.pop_back() {
            if let Some(dir) = self.pick_unreached(cell, rng) {
                self.maze.connect(cell, dir);
                self.scores[cell] = 0;
                self.explore(cell, score);
            }
        }
        self.join_stragglers(rng);
    }

    /// The frontier only tracks the furthest cells, so join whatever is left.
    fn join_stragglers(&mut self, rng: &mut Rng) {
        let mut joined = true;
        while joined {
            joined = false;
            for cell in 0..self.scores.len() {
                if self.scores[cell] != 0 {
                    continue;
                }
                let mut dirs = DIRS;
                for i in (1..4).rev() {
                    dirs.swap(i, rng.below(i + 1));
                }
                let reached = dirs.into_iter().find_map(|d| {
                    let n = self.maze.neighbour(cell, d)?;
                    (self.scores[n] != 0).then(|| (d, self.scores[n]))
                });
                if let Some((dir, score)) = reached {
                    self.maze.connect(cell, dir);
                    self.explore(cell, score + 1);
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
    fn same_seed_same_maze() {
        assert_eq!(Maze::generate(64, 48, 3).cells, Maze::generate(64, 48, 3).cells);
        assert_ne!(Maze::generate(64, 48, 3).cells, Maze::generate(64, 48, 4).cells);
    }

    #[test]
    fn solution_runs_from_entrance_to_exit_through_open_walls() {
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
            assert_eq!(path.first(), Some(&m.entrance));
            assert_eq!(path.last(), Some(&m.exit));
            assert!(path.windows(2).all(|w| m.open_neighbours(w[0]).any(|n| n == w[1])));
        }
    }
}
