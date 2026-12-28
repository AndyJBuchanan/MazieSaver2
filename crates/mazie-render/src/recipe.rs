//! What each maze looks like and how it plays. No graphics or OS calls.

use crate::palette::{self, PALETTES, Palette};
use mazie_core::{Layout, Rng};

/// Every maze has at least this many cells each way, screen permitting.
const MIN_CELLS: f32 = 16.0;

const STEPS_PER_SECOND: f64 = 2000.0;
const SHORTEST_SOLVE: f64 = 6.0;
const LONGEST_SOLVE: f64 = 90.0;

/// A head running only the route, in the whole view.
const ROUTE_CELLS_PER_SECOND: f64 = 200.0;
const LONGEST_ROUTE: f64 = 45.0;
/// The same when the camera follows it.
const FOLLOWED_CELLS_PER_SECOND: f64 = 8.0;
const LONGEST_FOLLOWED: f64 = 120.0;

/// A followed maze has this many cells along the screen's longer side: fewer
/// when searching every step, which takes far longer than running the route.
const FOLLOWED_ACROSS: f32 = 80.0;
const SEARCHED_ACROSS: f32 = 40.0;

/// A followed round lasts about four times as long as a whole one, so followed
/// mazes would take half the time at 1 in 5: half of them searching every step.
/// These are the chances for each solve after a maze which was not followed,
/// there being none straight after one which was. They allow for that, and for
/// how often each solve is picked.
const FOLLOW_EVERY: f32 = 5.0 / 24.0;
const FOLLOW_ROUTE: f32 = 1.0 / 2.0;
/// The share of followed mazes drawn in 3D, in any style but pipes (which are
/// always 3D). Whole mazes are flat in those styles.
const SOLID_SHARE: f32 = 0.6;
/// On screens shorter than this on the longer side, such as a preview, mazes are
/// only followed when asked for.
const FOLLOW_SCREEN: u32 = 1000;

/// The chance of a hedge maze after any other round, there being none straight after
/// one: 1 round in 10. Like followed mazes, not on small screens.
const HEDGE_CHANCE: f32 = 1.0 / 9.0;

const BUILD_CELLS_PER_SECOND: f64 = 4000.0;
const SHORTEST_BUILD: f64 = 4.0;
const LONGEST_BUILD: f64 = 20.0;

/// The answer is traced more slowly than it was found.
const TRACE_CELLS_PER_SECOND: f64 = 500.0;
const SHORTEST_TRACE: f64 = 3.0;
const LONGEST_TRACE: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Walls,
    Lines,
    Pipes,
    Neon,
    Caves,
    /// A garden maze walked through at eye level. It has no other choices, so is
    /// not picked at random if any are given.
    Hedge,
}

impl Style {
    pub const ALL: [Style; 6] =
        [Style::Walls, Style::Lines, Style::Pipes, Style::Neon, Style::Caves, Style::Hedge];
    /// The rest, all drawn by `MazeView` and picked equally often.
    pub const MAZES: [Style; 5] = [Style::Walls, Style::Lines, Style::Pipes, Style::Neon, Style::Caves];

    pub fn name(self) -> &'static str {
        match self {
            Style::Walls => "walls",
            Style::Lines => "lines",
            Style::Pipes => "pipes",
            Style::Neon => "neon",
            Style::Caves => "caves",
            Style::Hedge => "hedge",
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
            Style::Walls | Style::Lines | Style::Hedge => 4.0,
            Style::Neon | Style::Caves => 10.0,
            Style::Pipes => 24.0,
        }
    }
}

/// How the solve is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Solve {
    /// Exploring, wrong turns and all, then tracing the answer.
    Every,
    /// A head running the answer from entrance to exit.
    Route,
    /// The answer appears at once.
    Shown,
}

impl Solve {
    pub const ALL: [Solve; 3] = [Solve::Every, Solve::Route, Solve::Shown];

    pub fn name(self) -> &'static str {
        match self {
            Solve::Every => "every",
            Solve::Route => "route",
            Solve::Shown => "shown",
        }
    }
}

/// What the camera does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// The whole maze throughout.
    Whole,
    /// Close in on the solver and follow it. The solve is never only shown.
    Follow,
}

impl View {
    pub const ALL: [View; 2] = [View::Whole, View::Follow];

    pub fn name(self) -> &'static str {
        match self {
            View::Whole => "whole",
            View::Follow => "follow",
        }
    }
}

/// Flat, or walls standing up from the floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dimension {
    Flat,
    /// Picked at random only for pipes, which are otherwise never flat.
    Solid,
}

impl Dimension {
    pub const ALL: [Dimension; 2] = [Dimension::Flat, Dimension::Solid];

    pub fn name(self) -> &'static str {
        match self {
            Dimension::Flat => "2d",
            Dimension::Solid => "3d",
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
    pub animate_build: Option<bool>,
    pub solve: Option<Solve>,
    /// Picked at random only on a large enough screen, with no cell size given.
    pub view: Option<View>,
    pub layout: Option<Layout>,
    /// Unless given, 3D for pipes and flat for the rest. When 3D is given the
    /// style defaults to walls, and the view to followed, or whole if the answer
    /// is only shown.
    pub dimension: Option<Dimension>,
    /// Leave hedge mazes out of the random mix.
    pub no_hedges: bool,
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
    /// Whether the maze is shown being built.
    pub animate_build: bool,
    pub solve: Solve,
    pub view: View,
    pub layout: Layout,
    pub dimension: Dimension,
    /// One bit per hand-picked palette shown since the last full round.
    used_palettes: u32,
    /// What the next maze should differ from: this one, or for a hedge maze the one
    /// before, so that the rest follow on as if it had not been there.
    after: Option<(Style, View, &'static str)>,
}

impl Recipe {
    /// Pick at random. Where free to, the style differs from the previous one,
    /// and every hand-picked palette is shown before any comes round again.
    ///
    /// Each choice draws from its own stream, so a recipe can be replayed from
    /// its seed with the choices forced.
    pub fn pick(seed: u64, screen: Screen, choices: Choices, previous: Option<&Recipe>) -> Recipe {
        let stream = |key: u64| Rng::new(seed ^ (key << 32));
        // Following has nothing to follow if the answer is only shown.
        let solid_view = if choices.solve == Some(Solve::Shown) { View::Whole } else { View::Follow };
        let choices = match choices.dimension {
            Some(Dimension::Solid) => Choices {
                style: choices.style.or(Some(Style::Walls)),
                view: choices.view.or(Some(solid_view)),
                ..choices
            },
            _ => choices,
        };
        // Given its own chance, apart from the other styles.
        let any = choices.style.is_none()
            && choices.cell.is_none()
            && choices.palette.is_none()
            && choices.animate_build.is_none()
            && choices.solve.is_none()
            && choices.view.is_none()
            && choices.layout.is_none()
            && choices.dimension.is_none();
        let hedge = any
            && !choices.no_hedges
            && screen.width.max(screen.height) >= FOLLOW_SCREEN
            && previous.is_none_or(|p| p.style != Style::Hedge)
            && stream(11).unit() < HEDGE_CHANCE;
        let choices = if hedge { Choices { style: Some(Style::Hedge), ..choices } } else { choices };
        let after = previous.and_then(|p| p.after);
        // The hedge maze looks and plays one way.
        let choices = match choices.style {
            Some(Style::Hedge) => Choices {
                style: choices.style,
                animate_build: Some(false),
                solve: Some(Solve::Every),
                view: Some(View::Follow),
                layout: Some(Layout::Current),
                dimension: Some(Dimension::Solid),
                ..Default::default()
            },
            _ => choices,
        };

        let mut rng = stream(1);
        let style = choices.style.unwrap_or_else(|| loop {
            let style = Style::MAZES[rng.below(Style::MAZES.len())];
            if after.is_none_or(|a| a.0 != style) {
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
                let last = after.map(|a| a.2);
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
        // A hedge maze does not show its palette.
        let shown = PALETTES.iter().position(|p| p.name == palette.name && style != Style::Hedge);
        if let Some(i) = shown {
            if used_palettes.count_ones() as usize == PALETTES.len() {
                used_palettes = 0;
            }
            used_palettes |= 1 << i;
        }

        // The solve is picked first, then whether to follow it. A view asked for
        // leaves the solve to suit it.
        let draw = stream(6).unit();
        let solve = match (choices.view, choices.solve) {
            // Following has nothing to follow if the answer is only shown.
            (Some(View::Follow), Some(Solve::Shown) | None) => {
                if draw < 0.5 { Solve::Every } else { Solve::Route }
            }
            (_, Some(solve)) => solve,
            _ => match draw {
                x if x < 0.6 => Solve::Every,
                x if x < 0.85 => Solve::Route,
                _ => Solve::Shown,
            },
        };
        let view = choices.view.unwrap_or_else(|| {
            let free = choices.cell.is_none()
                && screen.width.max(screen.height) >= FOLLOW_SCREEN
                && after.is_none_or(|a| a.1 != View::Follow);
            let chance = match solve {
                Solve::Every => FOLLOW_EVERY,
                Solve::Route => FOLLOW_ROUTE,
                Solve::Shown => 0.0,
            };
            if free && stream(9).unit() < chance { View::Follow } else { View::Whole }
        });

        // Pipes are always 3D. In the other styles only followed mazes are, and
        // only some of them.
        let dimension = choices.dimension.unwrap_or_else(|| {
            let solid = style == Style::Pipes || (view == View::Follow && stream(10).unit() < SOLID_SHARE);
            if solid { Dimension::Solid } else { Dimension::Flat }
        });

        let cell = choices.cell.unwrap_or_else(|| {
            if view == View::Follow {
                let across = screen.width.max(screen.height) as f32;
                let cells = if solve == Solve::Every { SEARCHED_ACROSS } else { FOLLOWED_ACROSS };
                return (across / cells).max(style.min_pixels()).round() as u32;
            }
            let fits = screen.width.min(screen.height) as f32 / MIN_CELLS;
            let (smallest, largest) = style.points();
            let high = (largest * screen.scale).min(fits).max(1.0);
            let low = (smallest * screen.scale).max(style.min_pixels()).min(high);
            // Place in the range, counted in doublings. The average of two
            // draws favours the middle: very big mazes confuse and very small
            // ones look blocky, so both are kept but rarer.
            let mut rng = stream(4);
            let place = (rng.unit() + rng.unit()) / 2.0;
            (low * (high / low).powf(place)).round() as u32
        });

        Recipe {
            seed,
            style,
            cell: cell.max(1),
            palette,
            wall: 0.15 + 0.15 * stream(5).unit(),
            animate_build: choices.animate_build.unwrap_or_else(|| stream(8).unit() < 0.5),
            solve,
            view,
            layout: choices
                .layout
                .unwrap_or_else(|| Layout::ALL[stream(7).below(Layout::ALL.len())]),
            dimension,
            used_palettes,
            after: if style == Style::Hedge { after } else { Some((style, view, palette.name)) },
        }
    }

    /// Cells across and down.
    pub fn maze_size(&self, screen: Screen) -> (usize, usize) {
        ((screen.width / self.cell) as usize, (screen.height / self.cell) as usize)
    }

    pub fn describe(&self) -> String {
        if self.style == Style::Hedge {
            return format!("seed {} style hedge", self.seed);
        }
        format!(
            "seed {} style {} cell {} palette {} build {} solve {} view {} layout {} dimension {}",
            self.seed,
            self.style.name(),
            self.cell,
            self.palette.name,
            if self.animate_build { "animated" } else { "instant" },
            self.solve.name(),
            self.view.name(),
            self.layout.name(),
            self.dimension.name()
        )
    }
}

/// How long to spend animating a solve of this many steps.
pub fn solve_seconds(steps: usize) -> f64 {
    (steps as f64 / STEPS_PER_SECOND).clamp(SHORTEST_SOLVE, LONGEST_SOLVE)
}

/// How long a head takes to run a route of this many cells.
pub fn route_seconds(cells: usize, view: View) -> f64 {
    let (rate, longest) = match view {
        View::Whole => (ROUTE_CELLS_PER_SECOND, LONGEST_ROUTE),
        View::Follow => (FOLLOWED_CELLS_PER_SECOND, LONGEST_FOLLOWED),
    };
    (cells as f64 / rate).clamp(SHORTEST_SOLVE, longest)
}

/// How long to spend showing a maze of this many cells being built.
pub fn build_seconds(cells: usize) -> f64 {
    (cells as f64 / BUILD_CELLS_PER_SECOND).clamp(SHORTEST_BUILD, LONGEST_BUILD)
}

/// How long to spend tracing an answer this many cells long.
pub fn trace_seconds(cells: usize) -> f64 {
    (cells as f64 / TRACE_CELLS_PER_SECOND).clamp(SHORTEST_TRACE, LONGEST_TRACE)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Screen = Screen { width: 2940, height: 1912, scale: 2.0 };
    const NO_HEDGES: Choices = Choices {
        style: None,
        cell: None,
        palette: None,
        animate_build: None,
        solve: None,
        view: None,
        layout: None,
        dimension: None,
        no_hedges: true,
    };

    #[test]
    fn picks_stay_in_range_and_do_not_repeat() {
        let mut previous: Option<Recipe> = None;
        let mut seen = [false; 5];
        let mut solves = [0; 3];
        let mut web = 0;
        let mut built = 0;
        let mut followed = [0; 3];
        for seed in 0..5000 {
            let r = Recipe::pick(seed, SCREEN, NO_HEDGES, previous.as_ref());
            if r.view == View::Whole {
                let range = if r.style == Style::Pipes { 24..=56 } else { 6..=28 };
                assert!(range.contains(&r.cell), "{r:?}");
            } else {
                followed[r.solve as usize] += 1;
                assert!(previous.is_none_or(|p| p.view == View::Whole), "{r:?}");
            }
            assert!(r.cell as f32 >= r.style.min_pixels(), "{r:?}");
            let (w, h) = r.maze_size(SCREEN);
            assert!(w >= 16 && h >= 16);
            if let Some(p) = previous {
                assert_ne!(p.style, r.style);
                assert!(r.palette.name == "generated" || p.palette.name != r.palette.name);
            }
            seen[r.style as usize] = true;
            solves[r.solve as usize] += 1;
            web += (r.layout == Layout::Web) as u32;
            built += r.animate_build as u32;
            previous = Some(r);
        }
        assert_eq!(seen, [true; 5]);
        // 1 in 5 followed, half each way, none with the answer only shown.
        let [every_followed, route_followed, shown_followed] = followed;
        assert!((430..570).contains(&every_followed), "{every_followed}");
        assert!((430..570).contains(&route_followed), "{route_followed}");
        assert_eq!(shown_followed, 0);
        let [every, route, shown] = solves;
        assert!((2750..3250).contains(&every), "{every}");
        assert!((1000..1500).contains(&route), "{route}");
        assert!((500..1000).contains(&shown), "{shown}");
        assert!((2200..2800).contains(&web), "{web}");
        assert!((2200..2800).contains(&built), "{built}");
    }

    #[test]
    fn every_palette_is_shown_before_any_repeats() {
        let mut previous: Option<Recipe> = None;
        let mut shown = Vec::new();
        for seed in 0..2000 {
            let r = Recipe::pick(seed, SCREEN, NO_HEDGES, previous.as_ref());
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
    fn hedges_are_one_round_in_ten_and_change_nothing_else() {
        let (mut with, mut without): (Option<Recipe>, Option<Recipe>) = (None, None);
        let mut hedges = 0;
        for seed in 0..20_000 {
            let r = Recipe::pick(seed, SCREEN, Choices::default(), with.as_ref());
            if r.style == Style::Hedge {
                hedges += 1;
                assert!(with.is_none_or(|p| p.style != Style::Hedge), "twice running at {seed}");
            } else {
                let plain = Recipe::pick(seed, SCREEN, NO_HEDGES, without.as_ref());
                assert_eq!((r.describe(), r.palette), (plain.describe(), plain.palette));
                without = Some(plain);
            }
            with = Some(r);
        }
        assert!((1850..2150).contains(&hedges), "{hedges}");
    }

    #[test]
    fn hedges_stay_away_when_told_or_when_something_else_is_asked_for() {
        let mut previous = None;
        for seed in 0..3000 {
            let small = Screen { width: 300, height: 190, scale: 2.0 };
            assert_ne!(Recipe::pick(seed, small, Choices::default(), None).style, Style::Hedge);
            let palette = Choices { palette: Some(1), ..Default::default() };
            assert_ne!(Recipe::pick(seed, SCREEN, palette, None).style, Style::Hedge);
            let r = Recipe::pick(seed, SCREEN, NO_HEDGES, previous.as_ref());
            assert_ne!(r.style, Style::Hedge);
            previous = Some(r);
        }
        let hedge = Choices { style: Some(Style::Hedge), ..Default::default() };
        let r = Recipe::pick(7, SCREEN, hedge, previous.as_ref());
        assert_eq!((r.style, r.view, r.dimension), (Style::Hedge, View::Follow, Dimension::Solid));
        assert_eq!(r.used_palettes, previous.unwrap().used_palettes);
        assert_eq!(r.describe(), "seed 7 style hedge");
    }

    #[test]
    fn middle_sizes_are_favoured() {
        let choices = Choices {
            style: Some(Style::Walls),
            view: Some(View::Whole),
            ..Default::default()
        };
        // 6 to 28 pixels on this screen.
        let cells: Vec<u32> =
            (0..10_000).map(|seed| Recipe::pick(seed, SCREEN, choices, None).cell).collect();
        let share = |range: std::ops::RangeInclusive<u32>| {
            cells.iter().filter(|c| range.contains(c)).count() as f32 / cells.len() as f32
        };
        let (big, middle, small) = (share(6..=8), share(10..=18), share(21..=28));
        assert!((0.05..0.13).contains(&big), "{big}");
        assert!((0.57..0.73).contains(&middle), "{middle}");
        assert!((0.05..0.13).contains(&small), "{small}");
        assert!(cells.contains(&6) && cells.contains(&28));
        println!("big {big}, middle {middle}, small {small}");
    }

    #[test]
    fn small_previews_still_get_enough_cells() {
        let screen = Screen { width: 300, height: 190, scale: 4.0 / 3.0 };
        for seed in 0..500 {
            let r = Recipe::pick(seed, screen, NO_HEDGES, None);
            assert_eq!(r.view, View::Whole);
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
            animate_build: Some(true),
            solve: Some(Solve::Shown),
            view: None,
            layout: Some(Layout::Web),
            dimension: None,
            no_hedges: false,
        };
        let r = Recipe::pick(1, SCREEN, choices, None);
        assert_eq!((r.style, r.cell, r.palette, r.solve), (Style::Pipes, 40, PALETTES[2], Solve::Shown));
        assert_eq!((r.layout, r.animate_build), (Layout::Web, true));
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
            let r = Recipe::pick(seed, SCREEN, NO_HEDGES, previous.as_ref());
            let palette = PALETTES.iter().position(|p| p.name == r.palette.name);
            let choices = Choices {
                style: Some(r.style),
                cell: Some(r.cell),
                palette: Some(palette.unwrap_or(PALETTES.len())),
                animate_build: Some(r.animate_build),
                solve: Some(r.solve),
                view: Some(r.view),
                layout: Some(r.layout),
                dimension: Some(r.dimension),
                no_hedges: false,
            };
            let again = Recipe::pick(seed, SCREEN, choices, None);
            assert_eq!(again.describe(), r.describe());
            assert_eq!((again.palette, again.wall), (r.palette, r.wall));
            previous = Some(r);
        }
    }

    #[test]
    fn a_given_cell_size_is_not_followed_unless_asked() {
        let choices = Choices { cell: Some(4), ..Default::default() };
        for seed in 0..500 {
            assert_eq!(Recipe::pick(seed, SCREEN, choices, None).view, View::Whole);
        }
    }

    #[test]
    fn a_followed_view_asked_for_picks_either_solve() {
        let mut every = 0;
        for solve in [None, Some(Solve::Shown)] {
            let choices = Choices { view: Some(View::Follow), solve, ..Default::default() };
            for seed in 0..500 {
                let r = Recipe::pick(seed, SCREEN, choices, None);
                assert_ne!(r.solve, Solve::Shown);
                every += (r.solve == Solve::Every) as u32;
            }
        }
        assert!((430..570).contains(&every), "{every}");
    }

    #[test]
    fn followed_routes_use_small_mazes() {
        let choices = Choices {
            view: Some(View::Follow),
            solve: Some(Solve::Route),
            ..Default::default()
        };
        for seed in 0..200 {
            let r = Recipe::pick(seed, SCREEN, choices, None);
            assert_eq!(r.solve, Solve::Route);
            let (w, h) = r.maze_size(SCREEN);
            assert!((75..=85).contains(&w) && (45..=55).contains(&h), "{w}x{h}");
        }
        assert_eq!([100, 4_000, 100_000].map(|n| route_seconds(n, View::Whole)), [6.0, 20.0, 45.0]);
        assert_eq!([20, 400, 5_000].map(|n| route_seconds(n, View::Follow)), [6.0, 50.0, 120.0]);
    }

    #[test]
    fn followed_searches_use_smaller_mazes() {
        let choices =
            Choices { view: Some(View::Follow), solve: Some(Solve::Every), ..Default::default() };
        for seed in 0..200 {
            let r = Recipe::pick(seed, SCREEN, choices, None);
            assert_eq!(r.solve, Solve::Every);
            let (w, h) = r.maze_size(SCREEN);
            assert!((38..=42).contains(&w) && (23..=27).contains(&h), "{w}x{h}");
        }
    }

    #[test]
    fn pipes_are_always_solid_and_others_only_when_followed() {
        let mut previous = None;
        let mut followed_others = [0; 2];
        for seed in 0..5000 {
            let r = Recipe::pick(seed, SCREEN, NO_HEDGES, previous.as_ref());
            if r.style == Style::Pipes {
                assert_eq!(r.dimension, Dimension::Solid, "{r:?}");
            } else if r.view == View::Whole {
                assert_eq!(r.dimension, Dimension::Flat, "{r:?}");
            } else {
                followed_others[(r.dimension == Dimension::Solid) as usize] += 1;
            }
            previous = Some(r);
        }
        // About 60% of the followed mazes in the other styles are solid.
        let [flat, solid] = followed_others;
        assert!(flat > 0 && (1.2 * flat as f32..2.0 * flat as f32).contains(&(solid as f32)), "{followed_others:?}");
        let flat = Choices {
            style: Some(Style::Pipes),
            dimension: Some(Dimension::Flat),
            ..Default::default()
        };
        assert_eq!(Recipe::pick(1, SCREEN, flat, None).dimension, Dimension::Flat);
    }

    #[test]
    fn every_style_is_sometimes_solid() {
        let mut solid = [false; 5];
        let mut previous = None;
        for seed in 0..5000 {
            let r = Recipe::pick(seed, SCREEN, NO_HEDGES, previous.as_ref());
            solid[r.style as usize] |= r.dimension == Dimension::Solid;
            previous = Some(r);
        }
        assert_eq!(solid, [true; 5]);
    }

    #[test]
    fn solid_asked_for_means_followed_walls() {
        let choices = Choices { dimension: Some(Dimension::Solid), ..Default::default() };
        let mut every = 0;
        for seed in 0..100 {
            let r = Recipe::pick(seed, SCREEN, choices, None);
            assert_eq!((r.dimension, r.style, r.view), (Dimension::Solid, Style::Walls, View::Follow));
            assert_ne!(r.solve, Solve::Shown);
            every += (r.solve == Solve::Every) as u32;
        }
        assert!((30..70).contains(&every), "{every}");
    }

    #[test]
    fn solid_can_show_the_whole_maze() {
        let solid = Choices { dimension: Some(Dimension::Solid), ..Default::default() };
        for solve in Solve::ALL {
            let choices = Choices { view: Some(View::Whole), solve: Some(solve), ..solid };
            let r = Recipe::pick(1, SCREEN, choices, None);
            assert_eq!((r.dimension, r.view, r.solve), (Dimension::Solid, View::Whole, solve));
        }
        // An answer only shown needs no view given.
        let choices = Choices { solve: Some(Solve::Shown), ..solid };
        let r = Recipe::pick(1, SCREEN, choices, None);
        assert_eq!((r.view, r.solve), (View::Whole, Solve::Shown));
    }

    #[test]
    fn pace_follows_size_within_limits() {
        assert_eq!(solve_seconds(100), 6.0);
        assert_eq!(solve_seconds(40_000), 20.0);
        assert_eq!(solve_seconds(10_000_000), 90.0);
        assert_eq!([100, 40_000, 10_000_000].map(build_seconds), [4.0, 10.0, 20.0]);
        assert_eq!([100, 3_000, 1_000_000].map(trace_seconds), [3.0, 6.0, 10.0]);
    }
}
