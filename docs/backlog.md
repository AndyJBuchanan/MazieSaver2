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

- [ ] Notarise and staple the downloadable build.
- [ ] Universal binary (Apple silicon and Intel), if Intel Macs matter.
- [ ] Settings panel.
