//! A picture of the maze kept from frame to frame, for drawing smaller than the
//! screen and, while the 3D view is still, redrawing only what has changed.
//!
//! Tubes lie within their own cells and a pixel only tries those its ray passes
//! over, so a cell which changes can only change the pixels which look at its
//! box. Those patches are found here.

/// Patches are made of squares this many pixels wide.
const TILE: u32 = 8;
/// Pixels round a cell's box which its tubes may still reach: a ray counts as
/// meeting a tube when it passes within a quarter of a pixel.
const MARGIN: f32 = 2.0;
/// Beyond this share of the screen, redrawing everything is as quick.
const MOST: f32 = 0.6;

/// A rectangle of pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Patch {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// The 3D view from straight overhead.
#[derive(Clone, Copy)]
pub(crate) struct Overhead {
    pub screen: (u32, u32),
    /// The point looked at, in cells.
    pub centre: [f32; 2],
    /// In pixels.
    pub focal: f32,
    /// Pixels per cell on the ground.
    pub cell_px: f32,
    /// Height of what stands on the ground, in cells.
    pub height: f32,
}

impl Overhead {
    /// The left, top, right and bottom of the pixels which can look at any part
    /// of a cell's box.
    fn bounds(&self, x: usize, y: usize) -> [f32; 4] {
        // As `look` in the shader: the eye is this high.
        let back = self.focal / self.cell_px;
        let middle = [self.screen.0 as f32 * 0.5, self.screen.1 as f32 * 0.5];
        let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for z in [0.0, self.height] {
            let scale = self.focal / (back - z);
            for (corner_x, corner_y) in [(x, y), (x + 1, y + 1)] {
                let px = middle[0] + scale * (corner_x as f32 - self.centre[0]);
                let py = middle[1] + scale * (corner_y as f32 - self.centre[1]);
                bounds = [bounds[0].min(px), bounds[1].min(py), bounds[2].max(px), bounds[3].max(py)];
            }
        }
        bounds
    }

    /// The patches to redraw for these cells, each `grow` pixels more than
    /// needed on every side. None if it would be as well to redraw everything.
    pub fn patches(&self, cells: &[(usize, usize)], grow: f32) -> Option<Vec<Patch>> {
        let across = self.screen.0.div_ceil(TILE) as usize;
        let down = self.screen.1.div_ceil(TILE) as usize;
        let mut marked = vec![false; across * down];
        let mut count = 0;
        let reach = MARGIN + grow;
        for &(x, y) in cells {
            let [left, top, right, bottom] = self.bounds(x, y);
            let first = |v: f32| ((v - reach).max(0.0) as u32 / TILE) as usize;
            let past = |v: f32, size: u32| ((v + reach).ceil().clamp(0.0, size as f32) as u32).div_ceil(TILE) as usize;
            for row in first(top)..past(bottom, self.screen.1) {
                for column in first(left)..past(right, self.screen.0) {
                    let tile = &mut marked[row * across + column];
                    count += !*tile as usize;
                    *tile = true;
                }
            }
        }
        if count as f32 > MOST * marked.len() as f32 {
            return None;
        }
        // Each run of marked squares along a row makes one patch.
        let mut patches = Vec::new();
        for (row, tiles) in marked.chunks(across).enumerate() {
            let mut column = 0;
            while column < across {
                if !tiles[column] {
                    column += 1;
                    continue;
                }
                let start = column;
                while column < across && tiles[column] {
                    column += 1;
                }
                let (x, y) = (start as u32 * TILE, row as u32 * TILE);
                patches.push(Patch {
                    x,
                    y,
                    width: (column as u32 * TILE).min(self.screen.0) - x,
                    height: (y + TILE).min(self.screen.1) - y,
                });
            }
        }
        Some(patches)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: Overhead = Overhead { screen: (800, 600), centre: [10.0, 7.5], focal: 824.0, cell_px: 40.0, height: 0.78 };

    fn covers(patches: &[Patch], x: f32, y: f32) -> bool {
        patches.iter().any(|p| {
            x >= p.x as f32 && x < (p.x + p.width) as f32 && y >= p.y as f32 && y < (p.y + p.height) as f32
        })
    }

    #[test]
    fn a_patch_covers_the_cells_box_from_floor_to_top() {
        // The cell right of and below the middle: its floor is 40 pixels square
        // from there, and its top is seen a little further out.
        let patches = VIEW.patches(&[(10, 8)], 0.0).unwrap();
        assert!(covers(&patches, 400.5, 320.5));
        assert!(covers(&patches, 439.5, 359.5));
        let top = 824.0 / (824.0 / 40.0 - 0.78);
        assert!(covers(&patches, 400.0 + top - 0.5, 300.0 + 1.5 * top - 0.5));
        // Not the other side of the screen.
        assert!(!covers(&patches, 100.0, 100.0));
        let area: u32 = patches.iter().map(|p| p.width * p.height).sum();
        assert!(area < 80 * 80, "{area}");
    }

    #[test]
    fn patches_stay_on_screen_and_give_way_to_a_full_redraw() {
        // A cell off the screen's edge needs nothing.
        assert_eq!(VIEW.patches(&[(60, 60)], 1.0).unwrap(), []);
        for p in VIEW.patches(&[(0, 0), (19, 14)], 1.0).unwrap() {
            assert!(p.x + p.width <= 800 && p.y + p.height <= 600, "{p:?}");
        }
        let all: Vec<(usize, usize)> = (0..20).flat_map(|x| (0..15).map(move |y| (x, y))).collect();
        assert_eq!(VIEW.patches(&all, 0.0), None);
    }
}
