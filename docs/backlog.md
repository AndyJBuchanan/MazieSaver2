# Backlog

Wishes from Andy, not yet built. [The plan](plan.md) gives their order.

## Variety (the full version picks these at random per maze)

- [x] Scale (cell size). 3 pixels is probably too fine as a fixed size.
- [x] Colours.
- [ ] Rendering scheme: 2D or 3D, animated or static solve, and so on.
- [x] Pace in proportion to maze size, instead of a fixed 20 seconds per solve.

## Colour

- [x] A way to pick "nice" colour sets, replacing fully random colours.
- [x] Revisit the colour sets. No orange, beige or dirty yellow for the solver;
      generated sets use pink only now and then.

## Views and rendering

- [ ] Surface textures, especially for larger cells and 3D.
- [ ] Zoomed, scrolling view for smaller mazes that follows the solve in real
      time. Probably the main 3D view. Route-only following can be tried.
- [ ] Fancy 3D versions.
- [ ] More 2D styles, including the web version's gradient pipes
      ([how they were drawn](web-version.md)).
- [ ] Animated generation, 2D and 3D, as the Unity demo had. 2D is in, with
      distance shading; 3D is to come.
- [ ] More solvers (dead-end filling, flood fill, wall follower, A*).
- [x] Hedge maze walked through at eye level, 1 round in 10.

## Platforms

- [x] Windows screensaver (`.scr`) and installer. Second priority.
- [ ] Raspberry Pi 4 and 5. Distant third; ask before spending time on it.

## Release (macOS)

- [x] Notarise and staple the downloadable build: a signed `.pkg`
      (`hosts/macos/package.sh`). Built and accepted by Apple.
- [ ] The `.pkg` has been installed on four Apple silicon Macs and works, but the
      saver was slow to become available in System Settings (not yet understood).
      Also tested on an Intel Mac.
- [x] First release, 0.1.0, published on GitHub Releases.
- [x] Universal binary (Apple silicon and Intel).

## After 0.2.0

- [x] Settings, on macOS and Windows: styles, 2D, 3D and followed for each, how often,
      solve, build, speed, longest round, start seed.
- [x] See the Windows settings dialog on Windows before release. The "Windows build"
      workflow opens it, tests it and keeps a picture.
- [x] A picture in System Settings, and a Windows installer that can replace a saver
      that is running.
- [ ] Settings left out so far: colours, maze size, a different maze on each screen when
      there is a start seed.

## Release readiness (README and docs)

- [x] README for users, with screenshots in `docs/images/`. No clip for now.
- [x] Technical material moved to [development](development.md),
      [macOS packaging](macos-packaging.md) and [performance](perf/README.md).
- [x] Repository tidied and made public.
- [x] Build paths (which hold the builder's account name) kept out of the macOS saver.

## Not yet verified or handled

- Hedge mazes: watched only on an Apple M5, on mains power, and on one Windows PC, where
  they ran well (not measured). Speed elsewhere is
  [estimated](perf/README.md#hedge-mazes-estimated). On Windows it is not known whether
  the graphics memory is given back after a round, as the macOS saver sees to.
- Windows: 0.3.0 works on one PC, but how it plays with each setting has not been watched.
- The saver's picture in System Settings: seen only on macOS 26.7.1.
- Raspberry Pi: not built or run.
- Memory and process behaviour over long runs.
- macOS before 26 loading the saver from `/Library/Screen Savers`, and the
  installer's notarisation ticket checked offline.
- Resizing the app window scales the maze rather than making a new one.

