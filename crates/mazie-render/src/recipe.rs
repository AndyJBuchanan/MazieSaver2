//! What each maze looks like and how it plays. No graphics or OS calls.

use crate::palette::{self, PALETTES, Palette};
use mazie_core::{Layout, Rng};

/// Every maze has at least this many cells each way, screen permitting.
const MIN_CELLS: f32 = 16.0;

const STEPS_PER_SECOND: f64 = 2000.0;
const SHORTEST_SOLVE: f64 = 6.0;
const LONGEST_SOLVE: f64 = 90.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Walls,
    Lines,
    Pipes,
    Neon,
    Caves,
}

impl Style {
    pub const ALL: [Style; 5] = [Style::Walls, Style::Lines, Style::Pipes, Style::Neon, Style::Caves];

    pub fn name(self) -> &'static str {
        match self {
            Style::Walls => "walls",
            Style::Lines => "lines",
            Style::Pipes => "pipes",
            Style::Neon => "neon",
            Style::Caves => "caves",
        }
    }

    /// Cell size range, in points.
    fn points(self) -> (f32, f32) {
        match self {
            // Pipes need room for their collars and shading.
            Style::Pipes => (12.0, 28.0),
            _ => (3.0, 14.0),
        }
    }

    /// Smallest cell, in screen pixels, at which the detail still shows.
    fn min_pixels(self) -> f32 {
        match self {
            Style::Walls | Style::Lines => 4.0,
            Style::Neon | Style::Caves => 10.0,
            Style::Pipes => 24.0,
        }
    }
}

/// The screen being drawn on.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    /// Pixels per point.
    pub scale: f32,
}

/// Choices fixed by the caller; the rest are picked at random.
#[derive(Clone, Copy, Debug, Default)]
pub struct Choices {
    pub style: Option<Style>,
    /// Cell size in pixels.
    pub cell: Option<u32>,
    /// Index into `PALETTES`; past the end means generated.
    pub palette: Option<usize>,
    pub animate_solve: Option<bool>,
    pub layout: Option<Layout>,
}

/// Everything about one maze. The seed also gives the maze itself.
#[derive(Clone, Copy, Debug)]
pub struct Recipe {
    pub seed: u64,
    pub style: Style,
    /// Cell size in pixels.
    pub cell: u32,
    pub palette: Palette,
    /// Wall thickness as a fraction of a cell (walls style).
    pub wall: f32,
    pub animate_solve: bool,
    pub layout: Layout,
    /// One bit per hand-picked palette shown since the last full round.
    used_palettes: u32,
}

impl Recipe {
    /// Pick at random. Where free to, the style differs from the previous one,
    /// and every hand-picked palette is shown before any comes round again.
    ///
    /// Each choice draws from its own stream, so a recipe can be replayed from
    /// its seed with the choices forced.
    pub fn pick(seed: u64, screen: Screen, choices: Choices, previous: Option<&Recipe>) -> Recipe {
        let stream = |key: u64| Rng::new(seed ^ (key << 32));

        let mut rng = stream(1);
        let style = choices.style.unwrap_or_else(|| loop {
            let style = Style::ALL[rng.below(Style::ALL.len())];
            if previous.is_none_or(|p| p.style != style) {
                break style;
            }
        });

        // One time in five, a generated set.
        let mut rng = stream(2);
        let generate = rng.unit() < 0.2;
        let mut generator = stream(3);
        let palette = match choices.palette {
            Some(i) if i < PALETTES.len() => PALETTES[i],
            Some(_) => palette::generated(&mut generator),
            None if generate => palette::generated(&mut generator),
            None => {
                let used = previous.map_or(0, |p| p.used_palettes);
                let last = previous.map(|p| p.palette.name);
                let mut fresh: Vec<&Palette> = PALETTES
                    .iter()
                    .enumerate()
                    .filter(|(i, p)| used & (1 << i) == 0 && Some(p.name) != last)
                    .map(|(_, p)| p)
                    .collect();
                // All shown: start again.
                if fresh.is_empty() {
                    fresh = PALETTES.iter().filter(|p| Some(p.name) != last).collect();
                }
                *fresh[rng.below(fresh.len())]
            }
        };

        let mut used_palettes = previous.map_or(0, |p| p.used_palettes);
        if let Some(i) = PALETTES.iter().position(|p| p.name == palette.name) {
            if used_palettes.count_ones() as usize == PALETTES.len() {
                used_palettes = 0;
            }
            used_palettes |= 1 << i;
        }

        let cell = choices.cell.unwrap_or_else(|| {
            let fits = screen.width.min(screen.height) as f32 / MIN_CELLS;
            let (smallest, largest) = style.points();
            let high = (largest * screen.scale).min(fits).max(1.0);
            let low = (smallest * screen.scale).max(style.min_pixels()).min(high);
            // Even odds per doubling, so small and large turn up alike.
            (low * (high / low).powf(stream(4).unit())).round() as u32
        });

        Recipe {
            seed,
            style,
            cell: cell.max(1),
            palette,
            wall: 0.15 + 0.15 * stream(5).unit(),
            animate_solve: choices.animate_solve.unwrap_or_else(|| stream(6).unit() < 0.85),
            layout: choices
                .layout
                .unwrap_or_else(|| Layout::ALL[stream(7).below(Layout::ALL.len())]),
            used_palettes,
        }
    }

    /// Cells across and down.
    pub fn maze_size(&self, screen: Screen) -> (usize, usize) {
        ((screen.width / self.cell) as usize, (screen.height / self.cell) as usize)
    }

    pub fn describe(&self) -> String {
        format!(
            "seed {} style {} cell {} palette {} solve {} layout {}",
            self.seed,
            self.style.name(),
            self.cell,
            self.palette.name,
            if self.animate_solve { "animated" } else { "shown" },
            self.layout.name()
        )
    }
}

/// How long to spend animating a solve of this many steps.
pub fn solve_seconds(steps: usize) -> f64 {
    (steps as f64 / STEPS_PER_SECOND).clamp(SHORTEST_SOLVE, LONGEST_SOLVE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Screen = Screen { width: 2940, height: 1912, scale: 2.0 };

    #[test]
    fn picks_stay_in_range_and_do_not_repeat() {
        let mut previous: Option<Recipe> = None;
        let mut seen = [false; 5];
        let mut shown = 0;
        let mut web = 0;
        for seed in 0..5000 {
            let r = Recipe::pick(seed, SCREEN, Choices::default(), previous.as_ref());
            let range = if r.style == Style::Pipes { 24..=56 } else { 6..=28 };
            assert!(range.contains(&r.cell), "{r:?}");
            assert!(r.cell as f32 >= r.style.min_pixels(), "{r:?}");
            let (w, h) = r.maze_size(SCREEN);
            assert!(w >= 16 && h >= 16);
            if let Some(p) = previous {
                assert_ne!(p.style, r.style);
                assert!(r.palette.name == "generated" || p.palette.name != r.palette.name);
            }
            seen[r.style as usize] = true;
            shown += !r.animate_solve as u32;
            web += (r.layout == Layout::Web) as u32;
            previous = Some(r);
        }
        assert_eq!(seen, [true; 5]);
        assert!((500..1000).contains(&shown), "{shown}");
        assert!((2200..2800).contains(&web), "{web}");
    }

    #[test]
    fn every_palette_is_shown_before_any_repeats() {
        let mut previous: Option<Recipe> = None;
        let mut shown = Vec::new();
        for seed in 0..2000 {
            let r = Recipe::pick(seed, SCREEN, Choices::default(), previous.as_ref());
            if r.palette.name != "generated" {
                shown.push(r.palette.name);
            }
            previous = Some(r);
        }
        for round in shown.chunks_exact(PALETTES.len()) {
            let mut names = round.to_vec();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), PALETTES.len(), "{round:?}");
        }
    }

    #[test]
    fn small_previews_still_get_enough_cells() {
        let screen = Screen { width: 300, height: 190, scale: 4.0 / 3.0 };
        for seed in 0..500 {
            let r = Recipe::pick(seed, screen, Choices::default(), None);
            let (w, h) = r.maze_size(screen);
            assert!(w >= 16 && h >= 15, "{r:?}");
        }
    }

    #[test]
    fn choices_are_honoured_and_picks_repeat_by_seed() {
        let choices = Choices {
            style: Some(Style::Pipes),
            cell: Some(40),
            palette: Some(2),
            animate_solve: Some(false),
            layout: Some(Layout::Web),
        };
        let r = Recipe::pick(1, SCREEN, choices, None);
        assert_eq!((r.style, r.cell, r.palette, r.animate_solve), (Style::Pipes, 40, PALETTES[2], false));
        assert_eq!(r.layout, Layout::Web);
        let free = Choices::default();
        assert_eq!(
            Recipe::pick(9, SCREEN, free, None).describe(),
            Recipe::pick(9, SCREEN, free, None).describe()
        );
    }

    #[test]
    fn any_pick_can_be_replayed_by_forcing_its_choices() {
        let mut previous = None;
        for seed in 0..500 {
            let r = Recipe::pick(seed, SCREEN, Choices::default(), previous.as_ref());
            let palette = PALETTES.iter().position(|p| p.name == r.palette.name);
            let choices = Choices {
                style: Some(r.style),
                cell: Some(r.cell),
                palette: Some(palette.unwrap_or(PALETTES.len())),
                animate_solve: Some(r.animate_solve),
                layout: Some(r.layout),
            };
            let again = Recipe::pick(seed, SCREEN, choices, None);
            assert_eq!((again.palette, again.wall, again.layout), (r.palette, r.wall, r.layout));
            previous = Some(r);
        }
    }

    #[test]
    fn pace_follows_size_within_limits() {
        assert_eq!(solve_seconds(100), 6.0);
        assert_eq!(solve_seconds(40_000), 20.0);
        assert_eq!(solve_seconds(10_000_000), 90.0);
    }
}
