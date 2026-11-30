//! The generator one change at a time, for animating. It shares most of its
//! decisions with `Maze::generate_with` and ends with the same maze; use that
//! instead when the generation will not be shown.

use crate::{DIRS, Entry, Joiner, Layout, Maze, Rng};

/// One change made while building.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Build {
    /// The wall on this side of the cell opened, joining it to its neighbour.
    Link { cell: u32, dir: u8 },
    /// Growth from the entrance got to this cell, this many steps along.
    Reach { cell: u32, distance: u32 },
}

enum Phase {
    /// Random short links, from this cell on.
    Sweep(usize),
    Grow,
    /// Joining cells that growth missed; `joined` if this pass found any.
    Stragglers { cell: usize, joined: bool },
    Done,
}

impl Joiner {
    /// One turn of `explore`'s loop: score a cell and queue its unreached
    /// neighbours. False if it had a score already. Kept apart from `explore`,
    /// which is faster with its own loop; the tests hold the two together.
    #[inline]
    fn visit(&mut self, maze: &Maze, cell: usize, score: u32) -> bool {
        if self.scores[cell] != 0 {
            return false;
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
        true
    }
}

/// Builds a maze as it is iterated. The grid starts closed apart from the
/// entrance and exit.
pub struct Builder {
    maze: Maze,
    joiner: Joiner,
    rng: Rng,
    /// The generator's state once the openings have been picked.
    after_openings: Rng,
    /// The openings' sides at the entrance and the exit.
    openings: (u8, u8),
    phase: Phase,
    /// A cell about to be scored again, which is not a new reach.
    revisit: Option<usize>,
}

impl Builder {
    pub fn new(width: usize, height: usize, seed: u64, layout: Layout) -> Builder {
        let mut maze = Maze::closed(width, height);
        let rng = Rng::new(seed);

        // The openings are picked after the sweep, but are wanted from the
        // start: run the sweep once on a spare grid to find them.
        let mut ahead = rng.clone();
        let mut spare = Maze::closed(width, height);
        for cell in 0..spare.sweep_length(layout) {
            spare.sweep(cell, 0, &mut ahead);
        }
        spare.cells.fill(0);
        spare.open_ends(&mut ahead);
        (maze.entrance, maze.exit) = (spare.entrance, spare.exit);
        let openings = (spare.cells[spare.entrance], spare.cells[spare.exit]);
        maze.cells[maze.entrance] = openings.0;
        maze.cells[maze.exit] = openings.1;

        let joiner = Joiner::new(&maze, layout);
        Builder {
            maze,
            joiner,
            rng,
            after_openings: ahead,
            openings,
            phase: Phase::Sweep(0),
            revisit: None,
        }
    }

    /// The grid as built so far.
    pub fn maze(&self) -> &Maze {
        &self.maze
    }

    /// Memory held, in bytes. The stacks never shrink, so after the last step
    /// this is the peak.
    pub fn working_bytes(&self) -> usize {
        self.maze.cells.capacity()
            + self.joiner.scores.capacity() * size_of::<u32>()
            + self.joiner.frontier.capacity() * size_of::<Entry>()
            + self.joiner.pending.capacity() * size_of::<(usize, u32)>()
    }

    fn link(cell: usize, dir: u8) -> Option<Build> {
        Some(Build::Link { cell: cell as u32, dir })
    }
}

impl Iterator for Builder {
    type Item = Build;

    fn next(&mut self) -> Option<Build> {
        loop {
            // Finish scoring what the last link made reachable.
            if let Some((cell, score)) = self.joiner.pending.pop() {
                if self.joiner.visit(&self.maze, cell, score) && self.revisit.take() != Some(cell) {
                    return Some(Build::Reach { cell: cell as u32, distance: score - 1 });
                }
                continue;
            }
            match self.phase {
                Phase::Sweep(cell) if cell < self.maze.sweep_length(self.joiner.layout) => {
                    self.phase = Phase::Sweep(cell + 1);
                    let mut openings = 0;
                    if cell == self.maze.entrance {
                        openings |= self.openings.0;
                    }
                    if cell == self.maze.exit {
                        openings |= self.openings.1;
                    }
                    if let Some(dir) = self.maze.sweep(cell, openings, &mut self.rng) {
                        return Self::link(cell, dir);
                    }
                }
                Phase::Sweep(_) => {
                    self.rng = self.after_openings.clone();
                    self.joiner.pending.push((self.maze.entrance, 1));
                    self.phase = Phase::Grow;
                }
                Phase::Grow => match self.joiner.frontier.pop_back() {
                    Some(Entry::Grow { cell, score }) => {
                        if let Some(dir) = self.joiner.pick_unreached(&self.maze, cell, &mut self.rng) {
                            self.maze.connect(cell, dir);
                            self.joiner.scores[cell] = 0;
                            self.joiner.pending.push((cell, score));
                            self.revisit = Some(cell);
                            return Self::link(cell, dir);
                        }
                    }
                    Some(Entry::Stop) | None => {
                        self.maze.stragglers = self.joiner.unreached();
                        self.phase = if self.maze.stragglers > 0 {
                            Phase::Stragglers { cell: 0, joined: false }
                        } else {
                            Phase::Done
                        };
                    }
                },
                Phase::Stragglers { cell, joined } if cell < self.maze.cells.len() => {
                    // Growth is over, so nothing reads the frontier again.
                    self.joiner.frontier.clear();
                    let link = self.joiner.straggler_link(&self.maze, cell, &mut self.rng);
                    self.phase =
                        Phase::Stragglers { cell: cell + 1, joined: joined || link.is_some() };
                    if let Some((dir, score)) = link {
                        self.maze.connect(cell, dir);
                        self.joiner.pending.push((cell, score + 1));
                        return Self::link(cell, dir);
                    }
                }
                Phase::Stragglers { joined: true, .. } => {
                    self.phase = Phase::Stragglers { cell: 0, joined: false };
                }
                Phase::Stragglers { .. } => self.phase = Phase::Done,
                Phase::Done => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BOTTOM, LEFT, RIGHT, TOP};

    /// Distance of every cell from the entrance in a finished maze.
    fn distances(m: &Maze) -> Vec<u32> {
        let mut far = vec![u32::MAX; m.cells.len()];
        let mut todo = std::collections::VecDeque::from([m.entrance]);
        far[m.entrance] = 0;
        while let Some(c) = todo.pop_front() {
            for n in m.open_neighbours(c) {
                if far[n] == u32::MAX {
                    far[n] = far[c] + 1;
                    todo.push_back(n);
                }
            }
        }
        far
    }

    /// Step through a build, replaying it on a grid of its own, and check it
    /// against the instant generator.
    fn check(width: usize, height: usize, seed: u64, layout: Layout) {
        let made = Maze::generate_with(width, height, seed, layout);
        let truth = distances(&made);
        let mut builder = Builder::new(width, height, seed, layout);
        let start = builder.maze();
        assert_eq!((start.entrance, start.exit), (made.entrance, made.exit));
        assert_eq!(start.cells.iter().filter(|&&c| c != 0).count(), 2);

        let mut replay = Maze::closed(width, height);
        replay.cells.copy_from_slice(&start.cells);
        let mut reached = vec![false; made.cells.len()];
        let mut count = 0;
        for step in &mut builder {
            match step {
                Build::Link { cell, dir } => {
                    assert!([LEFT, RIGHT, TOP, BOTTOM].contains(&dir));
                    assert_eq!(replay.cells[cell as usize] & dir, 0, "linked twice");
                    assert!(replay.connect(cell as usize, dir).is_some());
                }
                Build::Reach { cell, distance } => {
                    let cell = cell as usize;
                    assert!(!reached[cell], "reached twice");
                    assert_eq!(distance, truth[cell], "wrong distance");
                    if count == 0 {
                        assert_eq!((cell, distance), (made.entrance, 0));
                    } else {
                        // Joined already to a reached cell one step nearer.
                        assert!(
                            replay.open_neighbours(cell).any(|n| reached[n] && truth[n] + 1 == distance),
                            "growth jumped a wall"
                        );
                    }
                    reached[cell] = true;
                    count += 1;
                }
            }
        }
        assert_eq!(count, made.cells.len(), "not every cell reached");
        assert_eq!(made.farthest(), *truth.iter().max().unwrap());
        assert_eq!(builder.maze().cells, made.cells, "{width}x{height} seed {seed}");
        assert_eq!(replay.cells, made.cells, "links do not rebuild the maze");
        assert_eq!(builder.maze().stragglers, made.stragglers);
        assert_eq!(builder.next(), None);
    }

    #[test]
    fn stepped_matches_instant() {
        for layout in Layout::ALL {
            for seed in 0..10_000 {
                check(5 + seed as usize % 40, 5 + seed as usize % 29, seed, layout);
            }
            check(600, 400, 7, layout);
        }
    }

    /// The straggler pass is rare, so make sure the tests above reach it.
    #[test]
    fn straggler_pass_is_exercised() {
        let found = (0..10_000u64).find(|&seed| {
            let (w, h) = (5 + seed as usize % 40, 5 + seed as usize % 29);
            Maze::generate(w, h, seed).stragglers > 0
        });
        assert!(found.is_some());
    }
}
