//! What the user has set: which kinds of round come up, how often, and how fast.
//! Unlike `Choices`, which fixes things, these are what may be picked from. Kept as
//! a line of text, which is all the hosts store. No graphics or OS calls.
//!
//! The text has parts such as `walls=2d+3d+follow+normal`, with spaces between. A
//! part that is missing or not understood means the default, so text from another
//! version will do.

use crate::recipe::{Solve, Style};

/// How often a style comes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Often {
    Off,
    Rare,
    Normal,
    Often,
}

impl Often {
    pub const ALL: [Often; 4] = [Often::Off, Often::Rare, Often::Normal, Often::Often];

    pub fn name(self) -> &'static str {
        match self {
            Often::Off => "off",
            Often::Rare => "rare",
            Often::Normal => "normal",
            Often::Often => "often",
        }
    }

    /// Its share against the other styles'.
    pub(crate) fn weight(self) -> usize {
        match self {
            Often::Off => 0,
            Often::Rare => 1,
            Often::Normal => 4,
            Often::Often => 12,
        }
    }

    /// The chance of a hedge maze after any other round: 1 round in 30, 10 or 4.
    pub(crate) fn hedge_chance(self) -> f32 {
        match self {
            Often::Off => 0.0,
            Often::Rare => 1.0 / 29.0,
            Often::Normal => 1.0 / 9.0,
            Often::Often => 1.0 / 3.0,
        }
    }
}

/// What one style may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// Pipes are never flat, whatever this says.
    pub flat: bool,
    /// With `flat` too, only some of the followed mazes are 3D. Without it, all are,
    /// whole ones as well.
    pub solid: bool,
    pub follow: bool,
    pub often: Often,
}

/// Slowest and fastest; 0 is the usual speed, and 2 steps double it.
pub const SPEEDS: std::ops::RangeInclusive<i32> = -4..=4;
/// Longest rounds to choose from, in minutes; 0 is no limit.
pub const LONGEST: [u32; 4] = [0, 1, 2, 5];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// In the order of `Style::MAZES`.
    pub looks: [Look; 5],
    pub hedges: Often,
    /// In the order of `Solve::ALL`.
    pub solves: [bool; 3],
    pub animated: bool,
    pub instant: bool,
    pub speed: i32,
    /// In minutes; 0 is no limit.
    pub longest: u32,
    /// The first maze, or None for a different one each time.
    pub seed: Option<u64>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings::DEFAULT
    }
}

impl Settings {
    pub const DEFAULT: Settings = {
        let look = Look { flat: true, solid: true, follow: true, often: Often::Normal };
        let pipes = Look { flat: false, ..look };
        Settings {
            looks: [look, look, pipes, look, look],
            hedges: Often::Normal,
            solves: [true; 3],
            animated: true,
            instant: true,
            speed: 0,
            longest: 0,
            seed: None,
        }
    };

    pub fn parse(text: &str) -> Settings {
        let mut settings = Settings::DEFAULT;
        for part in text.split_whitespace() {
            let Some((name, value)) = part.split_once('=') else { continue };
            let has = |word: &str| value.split('+').any(|w| w == word);
            let often = |usual| Often::ALL.into_iter().find(|o| has(o.name())).unwrap_or(usual);
            if let Some(i) = Style::MAZES.iter().position(|s| s.name() == name) {
                settings.looks[i] = Look {
                    flat: has("2d") && Style::MAZES[i] != Style::Pipes,
                    solid: has("3d"),
                    follow: has("follow"),
                    often: often(Often::Normal),
                };
                continue;
            }
            match name {
                "hedges" => settings.hedges = often(Often::Normal),
                "solve" => settings.solves = Solve::ALL.map(|s| has(s.name())),
                "build" => (settings.animated, settings.instant) = (has("animated"), has("instant")),
                "speed" => {
                    let speed = value.parse().unwrap_or(0);
                    settings.speed = speed.clamp(*SPEEDS.start(), *SPEEDS.end());
                }
                "longest" => {
                    settings.longest = value.parse().ok().filter(|m| LONGEST.contains(m)).unwrap_or(0);
                }
                "seed" => settings.seed = value.parse().ok(),
                _ => {}
            }
        }
        settings
    }

    /// The text for `parse`.
    pub fn text(&self) -> String {
        let words = |list: &[(bool, &'static str)]| {
            list.iter().filter(|w| w.0).map(|w| w.1).collect::<Vec<_>>().join("+")
        };
        let mut parts: Vec<String> = Style::MAZES
            .iter()
            .zip(&self.looks)
            .map(|(style, look)| {
                let list =
                    [(look.flat, "2d"), (look.solid, "3d"), (look.follow, "follow"), (true, look.often.name())];
                format!("{}={}", style.name(), words(&list))
            })
            .collect();
        parts.push(format!("hedges={}", self.hedges.name()));
        parts.push(format!("solve={}", words(&std::array::from_fn::<_, 3, _>(|i| (self.solves[i], Solve::ALL[i].name())))));
        parts.push(format!("build={}", words(&[(self.animated, "animated"), (self.instant, "instant")])));
        parts.push(format!("speed={}", self.speed));
        parts.push(format!("longest={}", self.longest));
        parts.push(format!("seed={}", self.seed.map_or(String::new(), |s| s.to_string())));
        parts.join(" ")
    }

    /// What is wrong with what the user has set, in words for them, if anything.
    /// `parse` lets it pass, and the picking then takes nothing ticked as all.
    pub fn fault(&self) -> Option<String> {
        if self.hedges == Often::Off && self.looks.iter().all(|l| l.often == Often::Off) {
            return Some("Every maze is off. Turn at least one on.".into());
        }
        for (style, look) in Style::MAZES.iter().zip(&self.looks) {
            if look.often != Often::Off && !look.flat && !look.solid {
                let name = style.name();
                let name = name[..1].to_uppercase() + &name[1..];
                return Some(format!("{name} needs 2D or 3D ticked, or set it to Off."));
            }
        }
        if self.solves == [false; 3] {
            return Some("Tick at least one kind of solve.".into());
        }
        if !self.animated && !self.instant {
            return Some("Tick at least one kind of build.".into());
        }
        None
    }

    fn shown(look: &Look) -> bool {
        look.often != Often::Off && (look.flat || look.solid)
    }

    /// Whether hedge mazes are the only ones on.
    pub(crate) fn only_hedges(&self) -> bool {
        self.hedges != Often::Off && !self.looks.iter().any(Self::shown)
    }

    /// The looks to pick from. If no style is on, all are: hedges cannot always be
    /// shown, and something must be.
    pub(crate) fn looks(&self) -> [Look; 5] {
        if self.looks.iter().any(Self::shown) {
            self.looks.map(|l| if Self::shown(&l) { l } else { Look { often: Often::Off, ..l } })
        } else {
            Settings::DEFAULT.looks
        }
    }

    pub(crate) fn pace(&self) -> Pace {
        Pace { steps: self.speed, longest: (self.longest > 0).then_some(self.longest as f64 * 60.0) }
    }
}

/// How fast a round plays.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pace {
    steps: i32,
    /// Seconds a round may last.
    pub longest: Option<f64>,
}

impl Pace {
    fn times(self, steps_to_double: f64) -> f64 {
        2f64.powf(self.steps as f64 / steps_to_double)
    }

    /// How many times faster than usual, with the whole maze in view: ¼ to 4.
    pub fn whole(self) -> f64 {
        self.times(2.0)
    }

    /// The same when followed, where too fast is uncomfortable to watch: ½ to 2.
    pub fn followed(self) -> f64 {
        self.times(4.0)
    }

    /// The same for hedges, which turn about as fast as is comfortable already:
    /// about 0.84 to 1.19.
    pub fn hedges(self) -> f64 {
        self.times(16.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_goes_there_and_back() {
        let mut settings = Settings::DEFAULT;
        assert_eq!(Settings::parse(""), settings);
        assert_eq!(
            settings.text(),
            "walls=2d+3d+follow+normal lines=2d+3d+follow+normal pipes=3d+follow+normal \
             neon=2d+3d+follow+normal caves=2d+3d+follow+normal hedges=normal \
             solve=every+route+shown build=animated+instant speed=0 longest=0 seed="
        );
        assert_eq!(Settings::parse(&settings.text()), settings);
        settings.looks[1] = Look { flat: false, solid: true, follow: false, often: Often::Rare };
        settings.looks[4].often = Often::Off;
        settings.hedges = Often::Often;
        settings.solves = [false, true, false];
        settings.animated = false;
        (settings.speed, settings.longest, settings.seed) = (-3, 5, Some(u64::MAX));
        assert_eq!(Settings::parse(&settings.text()), settings);
        settings.solves = [false; 3];
        assert_eq!(Settings::parse(&settings.text()), settings);
    }

    #[test]
    fn text_from_elsewhere_does_no_harm() {
        let odd = "walls=2d+4d+always hedges= speed=99 longest=7 seed=-1 colour=red what";
        let settings = Settings::parse(odd);
        assert_eq!(settings.looks[0], Look { flat: true, solid: false, follow: false, often: Often::Normal });
        assert_eq!((settings.hedges, settings.speed), (Often::Normal, 4));
        assert_eq!((settings.longest, settings.seed), (0, None));
        assert!(!Settings::parse("pipes=2d+3d+normal").looks[2].flat);
    }

    #[test]
    fn faults_are_found() {
        let fault = |text: &str| Settings::parse(text).fault();
        assert_eq!(fault(""), None);
        let off = "walls=off lines=off pipes=off neon=off caves=off";
        assert_eq!(fault(off), None);
        assert!(Settings::parse(off).only_hedges());
        assert!(fault(&format!("{off} hedges=off")).unwrap().contains("Every maze is off"));
        assert!(fault("neon=follow+rare").unwrap().starts_with("Neon needs"));
        assert!(fault("solve=").unwrap().contains("solve"));
        assert!(fault("build=").unwrap().contains("build"));
    }
}
