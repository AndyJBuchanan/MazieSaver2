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

## Platforms

- [ ] Windows screensaver (`.scr`). Second priority.
- [ ] Raspberry Pi 4 and 5. Distant third; ask before spending time on it.

## Release (macOS)

- [x] Notarise and staple the downloadable build: a signed `.pkg`
      (`hosts/macos/package.sh`). Built and accepted by Apple.
- [ ] The `.pkg` has been installed on four Apple silicon Macs and works, but the
      saver was slow to become available in System Settings (not yet understood).
      Not tried on an Intel Mac: the only one is out of action.
- [ ] First release: where to publish it (the repository is private).
- [x] Universal binary (Apple silicon and Intel). The Intel half is only
      load-tested under Rosetta.

## 0.2.0

- [ ] Settings, on macOS and Windows (left out of 0.1.0: Andy, 2 December 2026).
      Ideas, not agreed: which styles appear, how often 3D and followed rounds
      (or off, for slower machines), solve display, pace, same or different
      maze on each screen. A shared settings model, a Swift sheet on macOS and a
      dialog on Windows.

## Release readiness (README and docs)

The README is a developer's working notes, so nobody reading it would download a
release, let alone build from source. Rewrite it for users; it gates going public.

- [ ] README for users, top to bottom:
  - what Mazie is in two or three sentences, with a link to the original web version;
  - screenshots showing the variety: styles (walls, lines, caves, pipes, neon), 3D and
    followed rounds, palettes, portrait and multi-monitor; maybe a short GIF or clip of
    a build and solve (Andy's call);
  - download links per platform, and a short install and uninstall for macOS and Windows;
  - what it does, and that any key or mouse movement ends it;
  - honest limits (unsigned Windows build and SmartScreen warnings, and so on);
  - build from source: short, at the bottom, linking to `docs/`.
- [ ] Move the technical material out of the README into `docs/`: timings and trial
      results to `docs/perf/`; signing, notarising and "things learnt the hard way" to
      `docs/macos-packaging.md`; layout and status to `docs/development.md`. "Not yet
      verified" stays here in the backlog.
- [ ] Screenshots: capture a varied set of about 8 to 10 with the app's `--shot` mode on
      the Mac, as small PNGs in `docs/images/`.
- Order: the README needs real download links, so after the Windows installer and before
  the first release. The screenshots and the docs split do not depend on the installer
  and could go first.

