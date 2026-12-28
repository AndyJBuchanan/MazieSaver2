//! Mazes made for walking in: first a gentle way through, then the wrong turns
//! the walker will take, and then the rest filled in around them.

use crate::{BOTTOM, LEFT, Maze, RIGHT, Rng, TOP, opposite};

/// Cells between bends, at the least, counting the second bend.
const APART: usize = 2;

/// A maze and the walk its maker had in mind.
pub struct Grown {
    pub maze: Maze,
    /// Every way tried, in order, from the entrance to where it is given up; the
    /// last reaches the exit.
    pub tries: Vec<Vec<usize>>,
}

struct Ground {
    maze: Maze,
    used: Vec<bool>,
}

fn sides(way: u8) -> [u8; 2] {
    if way == TOP || way == BOTTOM { [LEFT, RIGHT] } else { [TOP, BOTTOM] }
}

impl Ground {
    fn free(&self, cell: usize, way: u8) -> Option<usize> {
        self.maze.neighbour(cell, way).filter(|&n| !self.used[n])
    }

    fn join(&mut self, cell: usize, way: u8) -> usize {
        let next = self.maze.neighbour(cell, way).expect("looked before");
        self.maze.cells[cell] |= way;
        self.maze.cells[next] |= opposite(way);
        self.used[next] = true;
        next
    }

    /// A way of this many cells on from `cell`, bending now and then and never in a
    /// hurry. `since` is how long ago it last bent.
    fn wander(&mut self, mut cell: usize, mut way: u8, mut since: usize, cells: usize, straight: f32, rng: &mut Rng) -> Option<Vec<(usize, u8)>> {
        let mut out = Vec::new();
        for _ in 0..cells {
            let mut ways = Vec::new();
            if self.free(cell, way).is_some() { ways.push(way); }
            if since >= APART && (ways.is_empty() || rng.unit() > straight) {
                let bends: Vec<u8> = sides(way).into_iter().filter(|&w| self.free(cell, w).is_some()).collect();
                if !bends.is_empty() { ways = bends; }
            }
            let &next = ways.get(rng.below(ways.len().max(1)))?;
            since = if next == way { since + 1 } else { 1 };
            way = next;
            cell = self.join(cell, way);
            out.push((cell, way));
        }
        Some(out)
    }
}

/// One go at it. Mostly fails, and quickly.
fn attempt(width: usize, height: usize, straight: f32, rng: &mut Rng) -> Option<Grown> {
    let entrance = (height - 1) * width + 1 + rng.below(width - 2);
    let maze = Maze { width, height, cells: vec![0; width * height], entrance, exit: 0, stragglers: 0 };
    let mut ground = Ground { maze, used: vec![false; width * height] };
    ground.used[entrance] = true;

    let long = 23 + rng.below(10);
    let mut route = vec![(entrance, TOP)];
    route.extend(ground.wander(entrance, TOP, APART, long - 1, straight, rng)?);
    let (exit, last) = route[route.len() - 1];
    if exit >= width || last != TOP { return None; }
    ground.maze.exit = exit;
    if route.windows(2).filter(|p| p[0].1 != p[1].1).count() < 6 { return None; }

    // Wrong turns, no two from close by. The long one, if any, goes in first, as
    // it is the hardest to fit.
    let mut wrong: Vec<(usize, Vec<usize>)> = Vec::new();
    let shorts = 2 + rng.below(2);
    let longs = usize::from(rng.unit() < 0.65);
    for k in 0..shorts + longs {
        let mut placed = false;
        for _ in 0..30 {
            let i = 2 + rng.below(route.len() - 5);
            if wrong.iter().any(|(j, _)| j.abs_diff(i) < 4) { continue; }
            // Off to a side, or straight on where the route bends.
            let (cell, came) = route[i];
            let on = route[i + 1].1;
            let ways: Vec<u8> = [came, sides(came)[0], sides(came)[1]].into_iter().filter(|&w| w != on).collect();
            let way = ways[rng.below(ways.len())];
            let bent = (1..=i).rev().take_while(|&j| route[j].1 == route[j - 1].1).count() + 1;
            if way != came && bent < APART || ground.free(cell, way).is_none() { continue; }
            let before = (ground.maze.cells.clone(), ground.used.clone());
            let since = if way == came { bent + 1 } else { 1 };
            let first = ground.join(cell, way);
            let mut path: Vec<usize> = route[..=i].iter().map(|r| r.0).collect();
            path.push(first);
            let grown = if k < longs {
                let cells = 7 + rng.below(5);
                ground.wander(first, way, since, cells, straight, rng)
            } else {
                // Round a corner, and there is the end.
                ground.free(first, way).map(|_| {
                    let second = ground.join(first, way);
                    vec![(second, way)]
                }).and_then(|mut steps| {
                    let bend = sides(way)[rng.below(2)];
                    let mut at = steps[0].0;
                    ground.free(at, bend)?;
                    for _ in 0..1 + rng.below(3) {
                        if ground.free(at, bend).is_none() { break; }
                        at = ground.join(at, bend);
                        steps.push((at, bend));
                    }
                    Some(steps)
                })
            };
            let Some(steps) = grown else {
                (ground.maze.cells, ground.used) = before;
                continue;
            };
            // Given up one cell into the last straight, once it is seen to be blocked.
            let mut keep = steps.len();
            while keep > 2 && steps[keep - 1].1 == steps[keep - 2].1 && steps[keep - 2].1 == steps[keep - 3].1 { keep -= 1; }
            if keep > 1 && steps[keep - 1].1 == steps[keep - 2].1 { keep -= 1; }
            path.extend(steps[..keep].iter().map(|s| s.0));
            wrong.push((i, path));
            placed = true;
            break;
        }
        if !placed { return None; }
    }
    wrong.sort_by_key(|w| w.0);

    // The rest grows from the route and from itself, not from the wrong turns taken.
    let mut from: Vec<(usize, u8)> = route.clone();
    while !from.is_empty() {
        let pick = rng.below(from.len());
        let (mut cell, mut way) = from[pick];
        let free: Vec<u8> = [LEFT, RIGHT, TOP, BOTTOM].into_iter().filter(|&w| ground.free(cell, w).is_some()).collect();
        if free.is_empty() {
            from.swap_remove(pick);
            continue;
        }
        way = if free.contains(&way) { way } else { free[rng.below(free.len())] };
        loop {
            cell = ground.join(cell, way);
            from.push((cell, way));
            let free: Vec<u8> = [LEFT, RIGHT, TOP, BOTTOM].into_iter().filter(|&w| ground.free(cell, w).is_some()).collect();
            if free.is_empty() { break; }
            if !free.contains(&way) || rng.unit() > straight { way = free[rng.below(free.len())]; }
        }
    }
    if ground.used.iter().any(|u| !u) { return None; }
    ground.maze.cells[entrance] |= BOTTOM;
    ground.maze.cells[exit] |= TOP;
    let mut tries: Vec<Vec<usize>> = wrong.into_iter().map(|w| w.1).collect();
    tries.push(route.into_iter().map(|r| r.0).collect());
    Some(Grown { maze: ground.maze, tries })
}

impl Grown {
    /// At least 8 cells each way. `straight` is how often, from 0 to 1, a way runs
    /// on where it could bend.
    pub fn new(width: usize, height: usize, straight: f32, rng: &mut Rng) -> Grown {
        assert!(width >= 8 && height >= 8, "no room for the walk");
        loop {
            if let Some(grown) = attempt(width, height, straight, rng) {
                return grown;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn each(mut check: impl FnMut(Grown)) {
        for seed in 0..200 {
            check(Grown::new(14, 9, 0.6, &mut Rng::new(seed)));
        }
    }

    #[test]
    fn every_cell_is_reached_in_exactly_one_way() {
        each(|Grown { maze, .. }| {
            let mut seen = vec![false; maze.cells.len()];
            let (mut stack, mut links) = (vec![maze.entrance], 0);
            seen[maze.entrance] = true;
            while let Some(cell) = stack.pop() {
                for way in [LEFT, RIGHT, TOP, BOTTOM] {
                    let Some(next) = maze.neighbour(cell, way).filter(|_| maze.cells[cell] & way != 0) else { continue };
                    assert!(maze.cells[next] & opposite(way) != 0);
                    links += 1;
                    if !std::mem::replace(&mut seen[next], true) { stack.push(next); }
                }
            }
            assert!(seen.iter().all(|s| *s));
            // Each counted from both ends.
            assert_eq!(links, 2 * (maze.cells.len() - 1));
        });
    }

    #[test]
    fn the_ways_tried_follow_the_maze_and_the_last_gets_out() {
        each(|Grown { maze, tries }| {
            assert!((3..=5).contains(&tries.len()));
            for (i, way) in tries.iter().enumerate() {
                assert_eq!(way[0], maze.entrance);
                assert_eq!(way.last() == Some(&maze.exit), i == tries.len() - 1);
                for pair in way.windows(2) {
                    let joined = [LEFT, RIGHT, TOP, BOTTOM]
                        .into_iter()
                        .any(|w| maze.cells[pair[0]] & w != 0 && maze.neighbour(pair[0], w) == Some(pair[1]));
                    assert!(joined);
                }
            }
            assert!(maze.entrance >= 14 * 8 && maze.cells[maze.entrance] & BOTTOM != 0);
            assert!(maze.exit < 14 && maze.cells[maze.exit] & TOP != 0);
        });
    }

    #[test]
    fn the_way_through_never_bends_twice_in_a_hurry() {
        each(|Grown { tries, .. }| {
            let route = &tries[tries.len() - 1];
            // Coming in through the opening is a step up too.
            let mut steps = vec![-14];
            steps.extend(route.windows(2).map(|p| p[1] as isize - p[0] as isize));
            let bends: Vec<usize> = (1..steps.len()).filter(|&i| steps[i] != steps[i - 1]).collect();
            assert!(bends.len() >= 6);
            assert!(bends.windows(2).all(|b| b[1] - b[0] >= APART), "{bends:?}");
        });
    }
}
