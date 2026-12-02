# MazieSaver2

A screensaver that generates a maze, solves it on screen, and repeats with a new
maze. It is written in Rust and draws with wgpu, so the same code can serve each
platform. The macOS screensaver works; there is also a window version for
development. Successor to
[MazieSaver](https://github.com/AndyJBuchanan/MazieSaver), which was based on the
[web version](https://mazie.globbits.co.uk).

**What it does.** Each maze fills the screen and is generated with a random
recipe: cell size, tile style, colours and layout. The styles are flat (walls,
lines, neon, caves) or 3D (pipes). The maze is either shown being generated or
appears complete. It is then solved by depth-first search, drawn in one of three
ways: every step of the search, only the route being followed, or the finished
answer. Most mazes are shown whole. Some are smaller and shown close up, with the
view following the solve. The pace scales with the size of the maze, so a solve
takes from several seconds to a few minutes.

**How it is built.** Maze generation and solving are in a core crate with no
OS or graphics code. A renderer crate turns each maze into a picture, and a
small host for each platform handles the screensaver's start, stop and drawing
signals. The renderer redraws only what changes, and a slow machine gets a
reduced-size view where it needs one. The details are in the
[plan](docs/plan.md).

Priorities: **macOS first, Windows second**, Raspberry Pi (4 and 5) a distant
third. Skip Pi work for now, but do not make choices that rule it out; ask if
unsure.

## Status (1 December 2026)

Works on macOS, as a window and as a screensaver. Not yet done:

- A copy of the saver can keep drawing, unseen, after the screensaver stops
  (seen on some Macs). Being investigated.
- Frame rates drop on some Macs when several screens show a followed solve at
  once.
- A settings panel, Windows and Raspberry Pi.
- The notarised installer package builds, but has not yet been installed on a
  clean download.

Timings from several Macs are in `docs/perf`. See [the plan](docs/plan.md) and
[the backlog](docs/backlog.md).

## Layout

| Path | What it holds |
|---|---|
| `crates/mazie-core` | Maze generation and solving. No OS or graphics code. |
| `crates/mazie-render` | Recipes, palettes, shader renderer (one texel per cell) and playback. |
| `crates/mazie-app` | Development window, benchmark, picture export. |
| `crates/mazie-saver` | C interface used by the macOS screensaver. |
| `hosts/macos` | Swift shell, build script and load test for the `.saver`. |
| `hosts/windows` | Installer for the `.scr` (built by the "Windows build" workflow). |
| `crates/mazie-scr` | The Windows screensaver. |
| `docs` | Backlog, and the design options with the order of work. |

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
| `--style` | `walls`, `lines`, `pipes`, `neon`, `caves` |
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
through that phase, 0 to 1).

If `cargo` is not found, use `~/.cargo/bin/cargo`.

## Timings from other Macs

    hosts/macos/timings.sh                    # makes build/MazieTimings.zip

Copy the zip over, unzip and open MazieTimings. It runs fixed rounds full
screen, about 5 minutes, then shows a text report on the desktop. Plug laptops
in, close other programs and leave it alone; it keeps the display awake, and Esc
stops it. Short pauses between rounds are the off-screen timing. It is not notarised, so a copy that
arrived by AirDrop or download is blocked at first: allow it in System Settings,
Privacy & Security, Open Anyway (older macOS: right-click, Open).

Intel Macs need `rustup target add x86_64-apple-darwin` before building. The
same rounds run from source with `mazie-app --timings`.
`mazie-app --check-keep` compares redrawing only what changes with redrawing
everything.

## macOS screensaver

    hosts/macos/build.sh                      # makes build/MazieSaver2.saver
    swiftc -O hosts/macos/loadtest.swift -o build/loadtest
    build/loadtest build/MazieSaver2.saver            # visible window
    build/loadtest build/MazieSaver2.saver --hidden   # window never shown

It holds Apple silicon and Intel code (macOS 13 or later), the latter needing
`rustup target add x86_64-apple-darwin`.

How well it keeps up goes to the system log (see below), a line for each maze and
phase. `MAZIE_FEATURES=tour hosts/macos/build.sh` makes a test build whose first
rounds on a full screen are pipes: whole, followed, then whole again.

A copy of the `.saver` copied to another Mac, not installed from the package, is
checked by Gatekeeper at first: remove the download mark with
`xattr -dr com.apple.quarantine MazieSaver2.saver`.

Install or update for the current user:

    rm -rf ~/Library/"Screen Savers"/MazieSaver2.saver
    ditto build/MazieSaver2.saver ~/Library/"Screen Savers"/MazieSaver2.saver
    pkill -x legacyScreenSaver     # otherwise the old build stays loaded

Then reopen System Settings, Wallpaper, Screen Saver. The little preview uses
cells two thirds the size.

Messages from the saver:

    /usr/bin/log show --last 5m --predicate 'subsystem == "uk.co.globbits.MazieSaver2"'

### Signing and notarising

`build.sh` signs with a Developer ID (hardened runtime, timestamp) if
`CODESIGN_IDENTITY` is set, or is given in `hosts/macos/signing.local.env`
(ignored by Git). Otherwise it signs ad hoc.

Anything others download is a notarised installer package:

    hosts/macos/build.sh                      # signed .saver (needs a Developer ID Application identity)
    hosts/macos/package.sh                    # makes build/MazieSaver2-<version>-macOS.pkg

`package.sh` wraps the saver in a package that installs it to `/Library/Screen
Savers`, signs it, submits it to Apple with `notarytool`, waits, staples the
ticket, and checks it with `pkgutil`, `stapler validate` and `spctl`. It also
removes an older copy that the logged-in user installed by hand, and stops
Apple's screensaver host so an upgrade is not left running the old build. System
Settings only looks for savers when it starts, so a saver installed while it is
open does not appear until it is quit and reopened; the installer's first screen
asks people to quit it, and its last says what to do if they did not. The
version comes from `Cargo.toml` ([versions and releases](docs/releasing.md)). `SKIP_NOTARIZE=1` signs without
submitting. The installer needs macOS 13 or later.

It reads three settings from the environment or `hosts/macos/signing.local.env`
(ignored by Git; nothing secret is in the repository):

| Setting | What it is |
|---|---|
| `CODESIGN_IDENTITY` | Developer ID Application certificate, from `security find-identity -v -p codesigning` |
| `INSTALLER_IDENTITY` | Developer ID Installer certificate, from `security find-identity -v \| grep Installer` |
| `NOTARY_KEYCHAIN_PROFILE` | A `notarytool` profile, made once with `xcrun notarytool store-credentials` (it holds the Apple ID and app-specific password in the keychain). The one from MID-Xfr-App is reused |

To remove the saver: `hosts/macos/uninstall.sh`, or delete
`/Library/Screen Savers/MazieSaver2.saver`.

### Things learnt the hard way

- Apple's host appears to report the saver's window as hidden, and wgpu then
  skips every frame (black screen). The Metal layer's delegate in
  `MazieSaver2View.swift` reports no window, which avoids the check. The cost:
  wgpu no longer protects against stalls when the window really is hidden.
- `NSLog` text is hidden as `<private>` in that host; use `Logger` with public
  values.
- The saver exits the host process after `com.apple.screensaver.willstop`, a
  workaround for hosts left running on recent macOS. Its effect is unverified.

## Trial results (Apple M5, Metal)

- Round 1, off-screen at 3840x2160, all five tile types and mazes up to 3840x2160 cells:
  1.2 to 1.9 ms per frame. The first version, walls only without smoothing, took
  0.7 to 0.8 ms.
- Full screen 2940x1846 with a 980x615 maze: a steady 60 frames a second
  (first version; not remeasured).
- With playback phases, off-screen at 3840x2160: 0.7 to 2.2 ms per frame while
  solving or building, best and worst of three runs.
- Distance shading doubled the bytes per cell and added about 0.1 ms or less a
  frame in most cases (best of five runs each, before and after).
- Following a route: 0.7 to 1.0 ms per frame off-screen at 3840x2160, and a
  steady 60 frames a second in a window.
- Full screen 2560x1600, pipes, 53x33 cells: a steady 60 frames a second through
  a built round and on to the next.
- 1000x1000 maze: generated in 47 ms, solved in 8 ms.
- `.saver` confirmed working in Apple's screensaver host, including the version
  with random recipes and, after round 2, shaded builds.

## Not yet verified or handled

- Windows and Raspberry Pi: not built or run.
- Memory and process behaviour over long runs; more than one display.
- The Intel half of the screensaver has only been load-tested under Rosetta.
- Resizing the app window scales the maze rather than making a new one.
