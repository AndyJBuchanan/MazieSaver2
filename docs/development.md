# Development

Developer notes. The [README](../README.md) is for people using the screensaver.

## How it is built

MazieSaver2 is written in Rust and draws with wgpu, so the same code serves each
platform. Maze generation and solving are in a core crate with no OS or graphics
code. A renderer crate turns each maze into a picture, and a small host for each
platform handles the screensaver's start, stop and drawing signals. The renderer
redraws only what changes, and a slow machine gets a reduced-size view where it
needs one. The details are in the [plan](plan.md).

It is the successor to
[MazieSaver](https://github.com/AndyJBuchanan/MazieSaver), which was based on the
[web version](http://mazie.globbits.co.uk).

Priorities: **macOS first, Windows second**, Raspberry Pi (4 and 5) a distant
third. Skip Pi work for now, but do not make choices that rule it out; ask if
unsure.

## Status (29 December 2026)

Version 0.3.1 gives the macOS saver a picture in System Settings and lets the Windows
installer replace a running saver. Version 0.3.0 added settings, and 0.2.0 the hedge
maze, to 0.1.0, the first release. The macOS screensaver and installer package, and
the Windows screensaver and installer, work. Raspberry Pi has not been built.
Known problems and unverified points are in the [backlog](backlog.md), measurements in [perf](perf/README.md).

## Layout

| Path | What it holds |
|---|---|
| `crates/mazie-core` | Maze generation and solving. No OS or graphics code. |
| `crates/mazie-render` | Recipes, palettes, shader renderer (one texel per cell) and playback. `src/hedge` is the hedge maze, drawn with triangles instead. |
| `crates/mazie-app` | Development window, benchmark, picture export. |
| `crates/mazie-saver` | C interface used by the macOS screensaver. |
| `hosts/macos` | Swift shell, build script and load test for the `.saver`. |
| `hosts/windows` | Installer for the `.scr` (built by the "Windows build" workflow). |
| `crates/mazie-scr` | The Windows screensaver. |
| `scripts` | Version and build number. |
| `docs` | These notes, the [backlog](backlog.md), the [plan](plan.md) and [releasing](releasing.md). |

## Build and run

Needs stable Rust (installed with rustup; 1.100.1 used) and, for the
screensaver, the Xcode Command Line Tools. Full Xcode is not needed.

    cargo test --release
    cargo run --release -p mazie-app                          # window, Esc quits
    cargo run --release -p mazie-app -- --fullscreen --style pipes
    cargo run --release -p mazie-app -- --bench
    cargo run --release -p mazie-app -- --shot build/shot.png

Anything not chosen is random:

| Option | Values |
|---|---|
| `--style` | `walls`, `lines`, `pipes`, `neon`, `caves`, `hedge` (takes only `--seed`) |
| `--palette` | A name from `palette.rs`, or `generated` |
| `--cell` | Cell size in screen pixels |
| `--build` | `animated`, `instant` |
| `--solve` | `every`, `route`, `shown` |
| `--view` | `whole`, `follow` (not with `--solve shown`). Whole if only `--cell` is given |
| `--layout` | `current`, `web` |
| `--dimension` | `2d`, `3d`. Unless given, `3d` for pipes and `2d` for the rest. Giving `3d` means walls unless `--style` gives another, and followed unless `--view whole` or `--solve shown` |
| `--seed` | Number of the first maze |

The window prints each maze's recipe; give the same values to see it again.
Other options: `--novsync`, `--seconds N`, and for `--shot`: `--size WxH`,
`--scale S` (pixels per point), `--phase NAME` (`start`, `build`, `pause`,
`clear`, `approach`, `solve`, `return`, `trace` or `hold`; `solve` unless given) and `--at F` (how far
through that phase, 0 to 1). `--assume-slow` draws what a slow machine would
(half size, for hedges and 3D mazes, though pipes only while moving). `--settings TEXT`
picks as the saver would with those settings (below).

### Settings

`settings.rs` in `mazie-render` has what the user may set, the defaults, what counts as
a mistake, and a text form such as `walls=3d+follow+often speed=2`. Parts left out mean
the default. The hosts only show the settings and store the text: `SettingsSheet.swift`
in `ScreenSaverDefaults`, and `dialog.rs` in `%LOCALAPPDATA%\MazieSaver2\settings.txt`.
They are read as the saver starts.

`Choices` fixes things, and `Choices::settings` says what the rest are picked from. The
defaults must give exactly the rounds of 0.2.0, which a test checks. Weights only stay
in step with that if Normal is the same for every style.

### The hedge maze

Picked at random 1 round in 10, if nothing else is chosen. They need much memory, so
only one show in a process has them at a time (`Turn` in `show.rs`).

`Grown` in `mazie-core` makes a maze to suit a walk: the answer first, then the
wrong turns to be taken, then the rest. `tour.rs` turns that into a round (overhead,
swoop, walk, back out or lift over the hedges, rise) and refuses mazes that are too
twisty; about 1 in 8 pass. The overhead view fits any shape of screen, turned a
quarter on a tall one, and each round fades in from black and out again. `plants.rs`
sets out the hedges and flowers, away from the render thread, and `garden.rs` draws
them.

A machine that cannot keep up goes down these steps, one at a time and never back
(`HedgePace` in `slow.rs`): three-quarter size, half size, a steady 30 pictures a
second, and then no more hedges. The number of leaves is never cut, as it shows.

If `cargo` is not found, use `~/.cargo/bin/cargo`.

## Windows

The Windows screensaver is `crates/mazie-scr`; its code is `cfg(windows)`. From
another system, check it with

    cargo check --target x86_64-pc-windows-msvc --workspace --tests

The "Windows build" GitHub workflow builds the `.scr` and the installer:

    gh workflow run "Windows build" --ref <branch>

## More

- [macOS packaging](macos-packaging.md): building, installing, signing and
  notarising the saver.
- [Versions and releases](releasing.md).
