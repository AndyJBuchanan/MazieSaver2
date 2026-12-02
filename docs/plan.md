# Plan

Agreed direction as of 30 November 2026. Rounds 1 and 2 are built, installed
and confirmed running as a screensaver.

**The aim: a screensaver with lots of variety.** A sequencer picks a new
combination for every maze.

## What the sequencer chooses

| Choice | Options | Arrives |
|---|---|---|
| Cell size | Random, 3 to 14 points; pipes 12 to 28; middle sizes favoured | Round 1 |
| Colours | 11 hand-picked palettes, all shown before any repeats; sometimes one generated | Round 1 |
| Tile type | A walls, B thin lines, C gradient pipes, D neon, E rounded caves | Round 1 |
| Solve | Every step 60%, route only 25%, shown already solved 15% | Round 1; route only in round 3 |
| Generation | Animated, or instant; even odds | Round 2 |
| View | Whole maze 7 times in 8, zoomed and following 1 in 8 | Round 3 |
| Layout | Current, or as the web version; even odds | Round 2 |
| Dimension | Pipes 3D, the rest 2D | Round 4 |

Later candidates: circuit board, beads and raised block tiles; surface textures,
for larger cells and 3D; dead-end filling and other solvers; other cell shapes.

Each maze gets a **recipe**: one seeded record of all the choices, so any round
can be replayed. The sequencer is plain code with no graphics or OS calls. It:

- only makes combinations that work (each tile type has a smallest cell size;
  the zoomed view takes smaller mazes);
- weights the choices, and avoids repeating the last one;
- can have any choice forced from the app's command line, for testing.

## Rules for renderers, from round 1

The zoomed view is planned to be the main 3D view, so:

1. **The camera is an input**: centre in cells (fractional) and cell size in
   pixels (fractional). The whole-maze view is one setting of it. Snapping to
   whole pixels happens only there.
2. **Edges are smoothed from the pixel footprint**, so nothing shimmers while
   scrolling or zooming.
3. **A tile type is a shape function**: given a point in a cell, the cell's open
   sides and its state, it returns the distance to the shape's edge. 2D shades
   that distance. 3D can raise it into walls or tubes. Shape, colouring and
   camera stay separate.
4. **Detail depends on cell size on screen**, never on maze size.
5. **The solver's head can be part way into a cell** (cell, side entered, side
   it makes for, progress), so that movement is smooth when zoomed in.
6. Draw cost stays tied to screen pixels, not maze size.
7. Surface textures come later, so a shape function should also be able to give
   coordinates on its surface (along and across a pipe, up a wall).

## Animated generation (round 2)

The Unity demo (`../MazieSaver/Ref/MazeDemo`) did this:

1. Show a grid of closed cells, with the two openings, for 3 s.
2. Sweep row by row, linking most cells to a random neighbour.
3. Grow from the entrance, joining the small trees. Reached cells are shaded by
   distance from the entrance.
4. Hold, then sweep the shading away.
5. Solve, marking the current route, abandoned cells and the answer. The answer
   is traced back from the exit more slowly, "for dramatic effect".

To bring it back, in 2D first and 3D later:

- A stepped copy of the generator (`Builder` in `mazie-core`) hands out one
  change at a time: **link** two cells, **reach** a cell at a distance. Nothing
  is stored. Instant generation is separate, for mazes not shown being built.
- Playback runs the phases in order: build, clear, solve, trace, hold. Any
  animated phase can be skipped.
- Each cell also holds a distance shade. It could allow "colour by distance" as
  a look.

## Web maze layout

In the mix since round 2: no random pre-linking, and directions shuffled evenly.
It was tested first; see the results below.

## Round 2: effect of round 1, and order

Reviewed 30 November 2026, from the code; nothing measured yet.

Round 1 helps: each recipe choice has its own random stream, so new choices keep
seeds replayable; two state bits per cell are spare; shapes are apart from
colouring.

To deal with:

- **Closed cells.** The tile types assume every cell is connected. Before
  linking, walls and lines would show a grid of boxes, caves solid rock, and
  pipes and neon nothing.
- Distance shading has to work in all five tile types.
- Palettes have no colour for building, and pipes and neon need it to read on
  black.
- Playback handles only the solve; it needs build, clear, solve, trace and hold.
- Building needs its own timing, or small mazes (pipes) will rush.
- Linking changes a cell's open sides during playback, and distance needs the
  second texture.
- The web layout has no linking sweep, so its build animation would be growth
  only.

Order:

1. Test the web layout for speed and looks. **Done**: passed, and both layouts look good.
2. Step through generation in the core, with tests that it ends with the same
   maze as instant generation. **Done**; see below.
3. Playback phases and the build choice. **Done**; see below.
4. Closed cells and distance shading, tile type by tile type. **Done**; see
   below.
5. Add the web layout to the mix. **Done**, ahead of steps 2 to 4.

Decided:

- Revisit the colour sets first, since building adds a colour to each. At the
  same time, use every palette before repeating one. **Done**; each now has build
  colours too (step 4).
- Pipes and neon start black, so the network grows out of nothing.
- Building takes 4 to 20 seconds, by size.

## Web layout: test results (30 November 2026)

Both layouts are now in the mix, picked per maze; `--layout` forces one. Apple M5, release build, averages of 5 seeds (`--bench`).

| Maze | Generate ms (current / web) | Route, share of cells | Solve steps |
|---|---|---|---|
| 216x140 | 1.7 / 2.3 | 17% / 17% | 43,000 / 40,000 |
| 504x327 | 9 / 12 | 20% / 13% | 203,000 / 235,000 |
| 1000x1000 | 51 / 73 | 15% / 11% | 1.0M / 1.7M |
| 2000x2000 | 223 / 284 | 17% / 10% | 4.7M / 5.6M |
| 3840x2160 | 434 / 577 | 11% / 9% | 7.8M / 11.2M |

- Perfect on 20,000 small mazes and one of 2000x1000 (`cargo test`).
- The suspected slow case does not happen: the final pass is left almost nothing
  in either layout (0.001% of cells at most). Without pre-linking the growth is
  an ordinary depth-first generator.
- Web is about a quarter to two fifths slower to generate. That is a few
  milliseconds at the sizes the screensaver uses, off the render thread.
- Dead ends: 10.0% of cells, against 14.3%.
- The route is not longer, as first expected; on larger mazes it is a smaller
  share of the cells. Larger mazes take more solve steps, so where the animation
  is capped at 90 seconds the solver moves faster.
- Five seeds is few for route length and solve steps, which vary a lot by maze.

## Stepped generation: as built (30 November 2026)

`Builder` shares the sweep, openings, direction picking and straggler rules with
`Maze::generate_with`, but scores cells one at a time with its own copy of that
loop. Tests compare the two on 10,000 small mazes and one of 600x400, in both
layouts, and check that every cell is reached once, at its true distance, after
the wall to it has opened.

Apple M5, release build, `--bench`:

| Maze | Stepped, ms for the whole build | Peak memory | Steps |
|---|---|---|---|
| 504x327 | 9 to 10 | 1.9 MB | 330,000 |
| 1000x1000 | 56 to 59 | up to 13 MB | 2.0M |
| 3840x2160 | 417 to 427 | 75 MB | 16.6M |

- Sharing the pieces left instant generation 5 to 7% slower at 3840x2160 (about
  20 ms), and about level at smaller sizes, as best of ten runs against the
  version before.
- Making a `Builder` runs the sweep once ahead, to know the openings from the
  start. Playback (step 3) should allow for that on the render thread.

## Playback phases: as built (30 November 2026)

| Phase | Length | Left out when |
|---|---|---|
| Start: closed grid and openings | 1.5 s | built instantly |
| Build | 4 to 20 s, at 4000 cells a second | built instantly |
| Pause | 1.5 s | built instantly |
| Clear: marks swept away row by row | 1.5 s | built instantly |
| Solve | 6 to 90 s | solve only shown |
| Trace: answer drawn back from the exit | 3 to 10 s, at 500 cells a second | solve only shown |
| Hold | 2 s, or 4 s if only shown (first 4 s and 8 s: too long) | never |

- `playback.rs` in `mazie-render` runs the phases and keeps the cell data; it has
  no GPU calls and is tested on its own.
- The `Builder` is made on the background thread with the finished maze and its
  solution, so its look-ahead sweep does not pause drawing. A built maze is
  generated twice for this. The first maze at startup is made directly.
- Bit 6 of a cell marks it as reached.
- `solve_depth_first` now lists the route from the exit back.

## Distance shading: as built (30 November 2026)

- Closed cells needed nothing more: they look right as a grid, solid rock or
  black.
- Reached cells run from the palette's near build colour at the entrance to its
  far colour at the farthest cell (`Maze::farthest`, worked out on the
  background thread). Tests check every shade against walls, floor, unvisited
  tubes and black, including 5000 generated sets.
- In the lines type, the walls of reached cells take the floor's colour: thin
  lines in the wall colour got lost.
- Each cell is now two bytes in one texture (open sides and marks, then shade),
  in place of the second texture first planned.
- Not done: "colour by distance" as a look for solved mazes.

## Zoomed and scrolling view (round 3)

- For smaller mazes. The solver moves at a watchable speed and the camera follows
  it smoothly, showing only part of the maze.
- Two ways of following; the sequencer picks the solve, and the maze size suits
  it:
  - **every step**, wrong turns included, speeding up and pulling back during
    long backtracks (in smaller mazes);
  - **the final route only**.
- Pull back to show the whole maze at the end.
- The route-only solve is also used in the whole view.

Order, with a watch after each:

1. Route-only solve in both views, and the camera following it. **Done**; see
   below, watched and accepted for now.
2. A head that turns corners. **Done**; see below, watched and accepted.
3. Following every step, speeding up and pulling back in long backtracks.
   **Done**; see below.
4. Add the followed view to the mix. **Done**; see below.

### Step 1: as built (30 November 2026)

- Route only: a head runs from entrance to exit in the answer colour, with no
  trace afterwards. In the whole view, 200 cells a second, 6 to 45 s.
- Followed mazes are about 80 x 50 cells, with 24 cells visible along the longer
  side of the screen. The head runs at 8 cells a second; a run is limited to 6 to
  120 s, so long routes go faster.
- Extra phases: approach (1 s still, then 2 s zooming in on the entrance) and
  return (3 s zooming back out).
- `camera.rs` has no graphics calls. It aims at the route averaged 6 cells each
  way from the head, which rounds off turns without lag, and eases to a stop at
  the maze's edges.
- `--view follow` forced it, always with the route-only solve at this stage.

### Step 2: as built (30 November 2026)

- In a bend the head's front pivots about the inside corner, from the edge
  entered to the edge left by. It covers the whole cell, side arms included.
  Straight on, and into a dead end, it wipes straight across as before.
- Route only turns towards the next route cell, or the opening at the exit.
  Every step turns towards the next cell visited, if the next event is a visit.
- In walls, lines and caves the head now fills the passage up to the cell it is
  making for.
- The camera is unchanged.
- Tests do not load the shader, so a mistake in it only shows on drawing
  (`--shot`, `--bench` or the window).

### Step 3, part 1: as built (30 November 2026)

Following every step at an even pace. Watched and accepted.

- `--view follow --solve every` selects it. The maze is about 40 x 25, half the
  size each way of a route-only one, because searching takes far longer.
- 10 steps a second, entering a cell or backing out of one being a step each. A
  solve takes 6 to 150 s, so long searches go faster.
- Backing out, the head sweeps the abandoned colour towards the cell it came
  from, turning corners. At a dead end it starts from the far side.
- The camera follows every step, averaged as for the route.
- Order of phases: solve, return to the whole maze, trace the answer, hold.
- Returning to a junction to take another branch, the head goes from one branch
  to the next without a step in the junction cell.

### Step 3, part 2: as built (30 November 2026)

Faster long backtracks and the pull-back. Watched and accepted. The timetable of
a followed search is in `pace.rs`, worked out before it is shown.

- A run back of more than 8 steps speeds up, reaching 4 times at 32. It gains
  and loses speed over 6 steps at each end of the run, so the forward search is
  never rushed.
- On a run of more than 12 steps the view starts to pull back, going the full
  1.5 times at 24. It starts about 2 s ahead of the run, and runs close together
  share one pull-back.
- Measured on 1000 mazes of 40 x 25: a search takes 92 s typically and 139 s or
  more 1 time in 10; 21 reached the 150 s limit. Typically 2 pull-backs, 1 in 10
  has 5 or more.

### Step 4: as built (30 November 2026)

- 1 maze in 8 is followed, half every step and half route only, never two in a
  row. The overall share of each solve is unchanged, and a shown answer is never
  followed.
- A followed round is long: route only 130 s median, every step about 105 s,
  against 26 s for a whole-maze round (1000 mazes at 2940x1912; the every-step
  figure is estimated from the search times). So following takes roughly a third
  of the screen time.
- The size no longer picks the way of following, as first planned: the solve is
  picked first and the size follows.
- Not picked at random on screens under 1000 pixels on the longer side (the
  System Settings preview), or when `--cell` is given.
- `--view follow` alone picks every step or route, half each.
- Existing seeds keep their style, colours, solve, build and layout, though some
  are now followed, with a different maze size.

## 3D (round 4)

Zoomed and following is the main view. Walls or tubes come from the same shape
functions. A whole-maze 3D view and generation in 3D follow.

Agreed 1 December 2026:

- **Drawing:** ray marching in the fragment shader, stepping cell by cell and
  testing the shape functions raised into 3D. Same cell texture and state
  colouring as 2D; cost follows screen pixels; no meshes. Triangle meshes are the
  fallback if it is too slow or looks rough.
- **Camera:** tilted, north always up, on the same smoothed track as 2D. A chase
  camera that turns with the route could be a later variant.
- **Look:** raised walls and coloured floors, as the Unity demo, in the current
  palettes.

Order, with a watch after each:

1. Walls only, as a trial: fixed tilt, following the route, asked for with
   `--dimension 3d` and never picked at random. Benchmark and pictures, plus a
   test that loads the shaders. Go on only if speed and looks pass.
2. Camera and light: overhead on the whole maze, tilting as it zooms in and back
   out; one light and soft shading where walls meet the floor; every-step
   following.
3. Caves and lines, then pipes and neon as round tubes.
4. Add to the mix. Decide then how often to follow (1 in 8 now, perhaps 1 in 5)
   and what share of followed mazes are 3D.

No Pi work; the sequencer can leave 3D out there if it is too heavy.

### Step 1: as built (1 December 2026)

Watched; its faults were dealt with in step 1b.

- `solid.wgsl` is joined to `maze.wgsl` as one module, so it uses the same
  `square_shape`, floor colouring and head. The 2D pictures are unchanged (15
  compared with the version before).
- Fixed camera: 40 degrees from straight down, 40 degree field of view, walls
  half a cell high. It leans on the whole maze too, where the near side runs off
  the screen. Past the maze's edge is black.
- Light is only by which way a face looks: no shadows or shading at the foot of
  walls yet.
- Four rays a pixel smooth the edges.
- `--dimension 3d` means walls, followed, route unless `--solve every` is given.
- Apple M5, followed route at 3840x2160, best of five: 12.6 ms a frame, against
  about 1.0 ms flat. With one ray a pixel it was 3.7 ms (jagged edges). A full
  screen window at 2940x1846 held 60 frames a second.
- Possible saving, not tried: four rays only for pixels on an edge.
- A test in `view.rs` now checks the shaders and the size of the uniforms.

### Step 1b: after watching step 1 (1 December 2026)

Seen: walls too low yet hiding a lot; lean perhaps too much; outer walls half as
thick as inner ones; the odd missed pixel in corners; no shimmer; black past the
edge fine. A full screen window held 60 frames a second over a maze and a half.

Agreed:

- 3D walls 0.2 to 0.3 of a cell thick (was 0.3 to 0.6), twice as high as thick.
- Lean less: pick from pictures at 20, 25 and 30 degrees.
- Full thickness outer walls (3D only; the flat view is left alone).
- Find and fix the corner pixels.
- Step 2 gains a gentle turn of the camera towards the way of travel, at most 20
  degrees, smoothed over many cells. It uncovers little floor; it is for depth.

Built:

- Proportions as above. The lean is 25 degrees, picked from the pictures.
- Square walls are no longer found by stepping along the ray: their passages are
  rectangles, so the meeting point is calculated. Over 12 pictures at 2940x1912,
  pixels unlike a finely stepped reference went from 4229 to none.
- Followed route at 3840x2160, best of five: 11.0 ms a frame (was 12.6).
- Caves and tubes (step 3) will still need stepping, so check them for the same
  missed pixels.

### Step 2: as built (1 December 2026)

Watched and accepted (a route run, steady at 60 frames a second).

- The whole maze is seen straight overhead, with a cell of room for the outer
  walls. The lean (25 degrees) and the turn come in with the zoom and go out
  with the return.
- The turn is towards the eastward part of the way travelled, up to 20 degrees,
  looking 16 cells of track each way (40 in a search) and averaged over 3 s each
  way. Measured on 8 mazes each: route up to 19 degrees, 8 on average, at most
  10 degrees a second; search up to 17, 6 on average, 8 a second.
- Floor and wall feet darken where they meet; faces are lit by which way they
  look. No cast shadows.
- `--dimension 3d` now picks every step or route, half each.
- Followed route at 3840x2160, best of five: 9.4 ms a frame. A full screen
  window held 60 frames a second after its first second, which was sometimes
  slow (17 to 20 frames); cause not looked into.
- The turned view shows more black near the maze's edges.

### Step 3a: lines and caves, as built (1 December 2026)

Watched and accepted; caves liked very much.

- Lines: walls 0.1 of a cell thick and 0.35 high, found exactly as walls are.
- Caves: rock outside `cave_shape`, flat topped, as high as walls would be. The
  ray steps by the shape's distance. Over 12 pictures at 2940x1912, 161 pixels
  were unlike a brute force version; the ones looked at were a face seen almost
  edge on, drawn a fraction of a pixel wider. No holes seen.
- Followed route at 3840x2160, best of five: walls 11.3 ms a frame, lines 12.5,
  caves 12.8. The same build gave 9.4 for walls earlier the same day, so compare
  only runs made together: alternating six runs each, walls are about 0.9 ms (7%)
  slower than after step 2, probably from the added branches. Separate shaders
  per style might win it back; not tried.
- Full screen windows of lines and caves held 60 frames a second after the first.
- Pipes and neon are still refused in 3D (step 3b).

### Step 3b: pipes and neon (agreed 1 December 2026)

1. First, a separate shader for each type from the same source, so that none
   pays for the others' code. Judge by alternating benchmark runs; drop it if
   walls do not get back the 7% lost in step 3a.
2. Pipes: round tubes lying on black, solver colours along them. Plain tubes
   first, then collars as raised rings.
3. Neon: thin raised tubes, the glow painted on the ground beneath.

If tubes cannot hold 60 frames a second, bring the options before cutting
quality; four rays only on edge pixels is the first to try.

Checking for missed pixels, as done for walls and caves: take `--shot` pictures
at 2940x1912 (seeds 12, 5, 7, 21; `--at` 0.02, 0.5, 0.98), then again with the
shader changed to step very finely and meet only inside solid. Count pixels more
than 40 levels from the reference and more than 24 outside the range of its 3x3
neighbourhood.

### Step 3b, part 1: a pipeline per style, as built (1 December 2026)

- The tile type is a shader constant (`override STYLE` in `solid.wgsl`), set
  when a 3D pipeline is made, in place of separate shader sources. Each is made
  when its style is first shown. The flat shader is unchanged.
- Followed route at 3840x2160, 24 alternating rounds, against the same round
  before the change: walls 6% faster, lines 7%, caves 5%. Median walls 11.1 ms
  (was 12.4). Deleting the cave code by hand also gave 6% for walls, and the
  step 2 build 7%, so the loss from step 3a is all but won back.
- Making a 3D pipeline takes 110 to 200 ms the first time, and under 1 ms once
  Metal has it cached. A first showing at a change of maze may pause that long.
  Starting up no longer makes the 3D one unless the first maze needs it.
- 56 pictures (3D walls, lines and caves, and all five 2D styles) are the same
  as before.

### Step 3b, part 2: plain pipes, as built (1 December 2026)

Watched and accepted; looks good. No collars yet: they may really be needed on
the pipe ends. Dips to 55 to 59 frames a second were seen in two spells of a
two-minute window run; cause not looked into.

- Tubes of the flat pipes' radius, with centre lines on the flat shape's curve,
  on black. The centre line is as high as a collar is wide (0.39), so that
  collars can rest on the ground. Dead ends are cut flat. No outer rim.
- The ray steps by the exact distance to the tubes of the cell it is over. Light
  is by which way the surface faces, with a soft highlight; no shadows.
- Over 12 pictures at 2940x1912, 75 pixels were unlike a finely stepped
  reference. The worst place looked at was a cut end seen almost edge on, drawn
  a fraction of a pixel wider. No holes seen.
- Followed route at 3840x2160, median of 8 alternating runs: 29.9 ms a frame,
  against 12.0 for walls. With one ray a pixel it was about 7.5 ms.
- Full screen at 2940x1846, 13 seconds of one maze: mostly 60 frames a second,
  twice 58, and 52 to 57 in the first three. Little room is left for collars.
- Walls, lines and caves are no slower, and the 56 pictures are unchanged.

### Step 3b, part 3: collars on dead ends, as built (1 December 2026)

Watched in a window; see the feedback below.

- Each dead end stops in a collar of the flat one's width and depth, its end
  face darker. No joint collars (never asked for), so the entrance and exit
  openings are plain.
- Followed route at 3840x2160, 12 alternating rounds: pipes 32.0 ms a frame
  close up and 33.2 on the whole maze, against 26.5 and 27.1 without collars
  (20 to 22% slower). Why so much is not known. Working out the dead end's
  direction once a cell made it worse, and was dropped.
- Over 12 pictures at 2940x1912, 362 pixels were unlike a finely stepped
  reference (75 without collars). The worst place looked at is a collar's inner
  face seen almost edge on, a line drawn a little heavier. No holes seen.
- Window at 2940x1846, watched later. A 39x24 maze (every step) was mostly 60
  frames a second, with about 8 s at 56 to 58. A 79x49 one (route, seed
  1796094719813715001) was at 47 to 55 for most of about 24 s, early in the
  round, then 60. Which stage that is has not been checked.

### Feedback on 3D pipes (1 December 2026)

- No missed pixels noticed in practice.
- 3D pipes are far better than 2D ones. Wanted: never pick 2D pipes on a system
  that can handle 3D pipes. See below for what has since been decided.

### 3D in the screensaver: tested (1 December 2026)

A temporary build forced 3D pipes on the slow maze (seed 1796094719813715001)
in Apple's host, Apple M5, 2940x1912. Passed; the normal build is installed
again.

- Mostly 44 to 59 frames a second over about 10 minutes, lowest about 38 for
  some 20 s. Much like the window, so window tests can stand as the baseline.
- Startup 302 ms the first time, then 11 to 13 ms.
- Gaps between frames up to 35 ms, except one of 1 s near the end of the first
  run; cause unknown.
- Each run was a new process, and none was left running afterwards.
- The System Settings preview works (Andy; the test runs did not open it).
- Not tested: other 3D styles.

Agreed order from here: neon in 3D, then speed again (30 frames a second is
acceptable; many machines are much slower than this one), and for pipes in
whole-maze rounds, 3D seen straight overhead. Only pipes are to lose their 2D
version. How to tell whether a machine can manage is deferred.

### Step 3b, part 4: neon, as built (1 December 2026)

Chosen by watching four versions in a window.

- Thin tubes with the flat core's half width (0.07 of a cell, at least 0.75 of a
  pixel), square corners and round ends, on black. They light themselves, and
  are brightest where they face the eye.
- Their glow, as the flat one, is painted on the ground of their own cell.
- Centre line 0.35 of a cell high, picked over 0.15, 0.25, and 0.25 with a halo
  round the tube. The halo is not in the code: a rough version took 25.7 ms a
  frame against 13.1 without.
- Pipes and neon share the cell by cell tracing. Pictures of 2D and of the other
  3D styles are unchanged (36 compared).
- Followed route at 3840x2160, 5 alternating rounds: 13.9 to 15.7 ms a frame,
  about 7% more than at height 0.25.
- Over 12 pictures at 2940x1912, 56 pixels were unlike a finely stepped
  reference. The place looked at is a tube's edge drawn a fraction of a pixel
  wider.
- Window at 2940x1846, route: all four versions held 60 frames a second. The
  chosen one then did so over three mazes and part of a fourth, with builds and
  both ways of solving.

### Speed, part 1: four rays on edges only (1 December 2026)

Pipes only. Watched and accepted: any jagged edges or shimmer are not
perceptible.

- Window at 2940x1846, slow maze: dips to 51 to 59 frames a second in the first
  ten seconds or so, as before, then 60 almost throughout the following (the old
  build dipped to 55 to 59 repeatedly). Seen in two runs of the new build.

- Baseline, slow maze (seed 1796094719813715001), window at 2940x1846: mostly
  53 to 60 frames a second with vsync. Off screen the whole-maze stages are the
  slowest (23 to 28 ms a frame), following 17 to 23 ms. The window runs a
  quarter to a third faster than off screen; cause unknown.
- A first pass casts one ray a pixel into a picture of its own. A second keeps
  each pixel like its neighbours (within 16 levels), and casts four rays for the
  rest. Following, about 6% of pixels are on an edge; whole maze, about 24%.
- Followed route at 3840x2160, 4 alternating rounds: 32.6 to 36.1 ms a frame
  before, 20.1 to 21.1 after.
- Slow maze at 2940x1846, 5 rounds: following about a third faster, the whole
  maze only about 8%.
- Less than the two thirds hoped for. The two passes with no edges at all take
  under a third of the old time, so the edge pixels are dear. Probably the GPU
  works on pixels in groups, and a group waits for its edge pixels: at 6% of
  pixels, 18% of 8x4 blocks hold one.
- Against the old pictures (9 at 2940x1846), 166 to 1343 pixels differ by more
  than 8 levels, and at most 165 by more than 40.
- The other styles' pictures are unchanged (18 compared).
- Pipes now need two pipelines, so the first showing may pause twice as long.

### Speed, part 2: skipping empty space (1 December 2026)

Pipes only. Watched and accepted: no difference in looks can be seen.

- Window at 2940x1846, slow maze, one run each over a whole round: B showed 60
  frames a second every second after the first. The old build showed 59 and 58
  early on, then 60. The aim is met for this maze on this Mac.
- The old build had dipped to 51 to 59 in earlier runs. Background processes (a
  busy `smbd`, screensaver hosts) may be why; not tested.

- Before stepping through a cell, the ray is tried against boxes round the pipes:
  one along each way the centre lines run, and one round a dead end's collar,
  each grown by the distance that counts as a hit.
- Two versions were built. A only skips cells whose boxes the ray misses. B also
  starts and stops stepping at the boxes, and is the one in the code.
- Slow maze at 2940x1846, off screen, two sets of 8 alternating rounds, median of
  the ratios within a round: B takes 13 to 17% off the whole maze (about 24.8 to
  21.0 ms) and 11 to 17% off following (about 16.9 to 14.7 ms). A gained
  nothing, though a count of distance tries had suggested 30 to 40% fewer. So
  tries by rays that miss are not what sets the time; why is not known.
- A differs from before only where a ray ran out of steps beside a pipe without
  meeting it, which was drawn as pipe (232 pixels of one picture). With that
  rule taken out of both, the pictures are the same.
- Against a finely stepped reference, over 12 pictures at 2940x1912, missed
  pixels were 547 before, 463 for A and 473 for B.
- The other 3D styles and the flat views are unchanged (36 pictures compared).
- Boxes 16 times wider than needed changed no pixel, so their size is not tight.

- Timed again later with the Mac quiet (no busy `smbd` or screensaver hosts),
  8 alternating rounds: B takes 18% off the whole maze (17.5 to 14.3 ms) and 15%
  off following (12.3 to 10.4 ms). These replace the times above, which were
  about 40% high for both builds.

### Overhead 3D pipes for whole-maze rounds (proposed 1 December 2026)

Steps 1 to 3 agreed 1 December 2026; step 4 is the outline.

Agreed for step 3: pipes are 3D on every Mac, without waiting for a way to tell
what a machine can manage. When there is one, a machine that is to have no 3D
gets no pipes at all, rather than flat ones.

Aim: whole-maze pipe rounds drawn in 3D, seen straight overhead, so that 3D
pipes can replace 2D ones.

Found beforehand, with no code changed (a followed round already starts and ends
on this view, so `--cell N --phase hold` shows it):

- It draws correctly at 24 and 40 pixel cells. Away from the middle the
  perspective shows the sides of pipes and the end faces of collars.
- Off screen at 2940x1846, built maze, 3 rounds: 24 pixel cells 16.5 to 18.3 ms
  a frame, 32 pixels 13.8 to 15.4, 40 pixels 12.0 to 13.1, 56 pixels 9.1 to 9.8.
  Whole-maze pipe cells run from 24 to 56 pixels on this screen. Windows have run
  faster than off screen, so 60 frames a second looks likely; not watched.
- 3D has no joint collars, which flat pipes have. They were never asked for.

Steps:

1. **Allow it when asked for.** `--dimension 3d --view whole`, with any solve,
   including the answer only shown (which then means the whole view). Changes:
   the refusal in `mazie-app/src/main.rs`, the 3D defaults in `Recipe::pick`, a
   test. 3D with no view given stays followed. No shader or camera change is
   expected. Other styles would be allowed too, but only pipes judged.
2. **Watch** full screen: building, each way of solving, and the smallest and
   largest cells. Judge the look (perspective at the edges, small cells) and the
   frame rate. Also take stills at 12 pixel cells, about what the small preview
   would use. A change of lens would also alter the start and end of followed
   rounds, so only if the watch calls for it.
3. **Make random pipes 3D**, whole and followed, with `--dimension 2d` still
   giving flat ones. Needs the decision below. The flat pipe code stays.
4. **Try the screensaver:** whole-maze rounds, the small preview, and the pause
   when 3D pipes are first shown.

Checks: 2D and followed 3D pictures unchanged; missed pixels at 24 pixel cells.

To decide before step 3: there is still no way to tell whether a machine can
manage 3D. Either make pipes 3D on every Mac now (only an M5 has been tried; the
build is Apple silicon only), or keep step 3 until that is settled. Suggested:
decide after the step 2 watch.

### Overhead 3D pipes, step 1: as built (1 December 2026)

Watched and accepted: 3D pipes look great and flat ones pretty bad. Andy wants
no more 2D pipes.

- Window at 2940x1846, seeds 12 and 13: 3D held 60 frames a second at 24 pixel
  cells with all three ways of solving, and at 56 searching every step, with a
  rare 59. Flat also held 60.
- As planned: no shader or camera change.
- 33 pictures (all five styles flat and followed 3D, and the end of a followed
  round against the same maze asked for whole) are unchanged.
- Against a finely stepped reference, over 12 pictures at 2940x1912 of the whole
  maze, missed pixels were 1175 at 24 pixel cells, 857 at 56 and 1406 at 12. The
  worst places looked at (24 and 12) are collar edges seen almost edge on, drawn
  a little heavier. No holes seen. Counted with `build/tools/missed-whole.sh`.
- Off screen at 2940x1846, Mac quiet, 3 rounds, mid solve: 3D 18 ms a frame at
  24 pixel cells, 14.5 at 32, 12.3 at 40 and 9.3 at 56; flat 0.7.
- A still at preview size (300x190, 12 pixel cells) reads well, more clearly
  than flat.

### Overhead 3D pipes, step 3: as built (1 December 2026)

- Pipes are 3D unless `--dimension 2d` is given, whole and followed, in the app
  and the screensaver. How often anything is picked is unchanged.
- 45 pictures match the step 1 build: other styles flat, forced flat pipes,
  forced 3D in each style, and pipes with no dimension given against the same
  asked for in 3D.
- The benchmark's first table stays flat, with a new line for 3D pipes over the
  whole maze at 24 pixel cells: 25.8 ms a frame at 3840x2160, one run. So a
  screen of that size may not hold 60 frames a second on this Mac; not watched.

### Overhead 3D pipes, step 4: screensaver (1 December 2026)

The small preview is not yet looked at. A temporary build showed one flat walls
maze, then only whole-maze pipes with 24 pixel cells.

- Apple's host, M5, 2940x1912, one run of 128 s of pipes: median 52 frames a
  second; 58 to 60 in 14 s, 50 to 57 in 92 s, 45 to 49 in 10 s, 41 to 44 in
  12 s. Lower than the window's steady 60; why is not known. Log reads made
  during the run may have cost some of it. No stutter seen.
- First showing of 3D pipes: one pause of 348 ms. A later run had no pause of
  100 ms or more.

### Timings from other Macs (agreed 1 December 2026)

Every figure so far is from one M5, and pipes are now 3D everywhere. A packaged
timing mode (see [performance](perf/README.md)) is to be run on Andy's other machines: M2 Mac
Studio, M1 Max MacBook Pro, M2 MacBook Air and a 2019 or 2020 Intel iMac. A Dell
XPS (Windows, never yet built) may follow. It times a window, not the
screensaver, which has run slower than the window here.

Results (1 December 2026, reports in `docs/perf`), frames a second in a window:

| Machine, screen | Flat walls | Pipes whole, small | Pipes whole, large | Pipes followed |
|---|---|---|---|---|
| M5, 2940x1846 | 60 | 60 | 60 | 60 |
| M1 Max, 3456x2168, 120 Hz | 120 | 24 | 56 | 76 |
| M2 Max, 5120x2880 | 60 | 12 | 31 | 54 |
| M2 (Air), 2940x1846 | 60 | 11 | 29 | 33 |
| iMac19,1, Radeon Pro 580X, 5120x2880 | 60 | 12 | 13 | 10 |

The iMac was overheating with its fan on full, and has long been a problem
machine: a hot, throttled worst case. A cold run is to come.

So of these only the M5 keeps small-cell whole-maze 3D pipes above 30.

### Redrawing only what changes: trial (1 December 2026)

Agreed: at most two rounds of testing on the other machines. Round 1 is a timing
app comparing the following; round 2 is the finished screensaver.

- While a 3D pipes view is still, the picture is kept and only the patches which
  look at changed cells are redrawn (`picture.rs`). A cell's tubes stay inside
  it and a pixel only tries the cells its ray passes over, so this is exact.
- Also drawing smaller than the screen and enlarging: at the panel's own size
  (macOS often draws larger and shrinks) and at half.
- Both are off unless asked for (`Show::set_keep`, `set_scale`): the app's
  normal drawing and the screensaver are unchanged (30 pictures compared).
- No pixel differed from a full redraw in five rounds, compared every 20 frames,
  one of them followed and one at 2940x1846.
- M5, short windowed trial, off screen: whole maze at 24 pixel cells fell from
  11.6 to 1.7 ms a frame, building and clearing held 60 in a window.

Round 1 results (reports in `docs/perf/round1`), frames a second in a window.
No wrong pictures were seen.

| Machine | Whole small, full redraw | Only changes | Whole large, full | Only changes | Followed | Followed, half size |
|---|---|---|---|---|---|---|
| M5 | 60 | 60 | 60 | 60 | 60 | 60 |
| M1 Max (120 Hz) | 24 | 120 | 56 | 120 | 77 | 120 |
| M2 Max | 12 | 60 | 31 | 60 | 54 | 60 |
| M2 | 11 | 60 | 29 | 60 | 34 | 60 |
| iMac19,1 | 12 | 60 | 14 | 60 | 11 | 39 |

- With only changes redrawn, building and clearing held 60 or better on all
  five. Each new maze still costs one full draw: gaps of up to about 0.1 s.
- Panel size: followed went from 54 to 60 on the M2 Max and 34 to 39 on the M2.
  The panel's size was not found on the Intel iMac.
- The iMac, started "cold" at 69 degrees, gave nearly the same times as when
  hot, and did not slow during the run. So heat does not explain it.

### After round 1: as built (1 December 2026)

Agreed: redraw only what changes always; half size for followed pipes on slow
machines; no drawing at panel size.

- A moving 3D pipes view under 28 frames a second over 2 s (after its first
  second) is drawn at half size from then on (`slow.rs`). Each screen judges for
  itself, afresh each time the screensaver starts. `--assume-slow` forces it.
- The screensaver is universal (macOS 13 or later) and logs its frame rates.
- The timing app no longer has the panel size cases.
- 36 pictures match the step 3 build; redrawing only changes matched full
  redraws in three more rounds. The Intel half loaded
  and drew under Rosetta; not yet on an Intel Mac. Not run: the automatic switch to half size on a slow machine (tested as arithmetic).

Round 2: the `tour` build (`build/MazieRound2.zip`) on each machine. M5, Apple's
host, 2940x1912, about 6 minutes: 60 frames a second in every phase, 2 minutes of
followed pipes included. Longest gap 93 ms in the first second, then 19 ms. The
other machines' results are below.

### Round 2: results from the other machines (1 December 2026)

Logs are in `docs/perf/round2`. Every run was started with the Preview button in
System Settings. The M5's own log shows 60 throughout. The Studio and M1 Max each
drive a second screen too.

Several instances write to one log without saying which. Each was replayed from
its first seed and every line matched to one, so the figures are per instance
(`build/tools/unthread`, which is not in Git: a copy of `beb8314` with a replay
hook).

| Machine | macOS | Full-screen instances | Flat | 3D still | Followed, all at once | Followed, fewer at once |
|---|---|---|---|---|---|---|
| M2 Studio | 26.7.3 | 3: 5120x2880 twice, 2560x1600 | 60 | 60 | 38–43 | 50–60 |
| M1 Max | 26.7.3 | 3: 3456x2234 twice, 1920x1080 | 59–60 | 58–59 | 33–44 | 47–56 |
| M2 Air | 26.7.1 | 2: 2940x1912 (1 in a short later run) | 59 | 59 | 31–38 | 59 |
| iMac19,1 | 15.8.3 | 1 | 31 | 55 | 21–27 | only one |

- Flat mazes and still 3D pipes held 58 to 60 on every Apple silicon machine.
  The iMac managed 31 for flat mazes and 55 for still 3D pipes.
- Followed pipes fell to 31 to 44 when all instances followed at once, and held
  47 to 60 with fewer at once. `tour` made every instance follow at once, which
  is worse than normal use (about 1 maze in 8).
- The Studio and M1 Max went to half size under the shared load, and stay so for
  the rest of the run.
- M1 Max: full and half size both ran about 42 at the same moments, so something
  else limited it. Not known what.
- iMac: flat mazes ran 22 to 40 after its followed round. Heat is suspected, not
  shown (an earlier cold start gave the same times as a hot one).
- No flat round was drawn at half size (that round was interleaved lines).
- The extra instances are explained below. Not explained: the Studio's second
  screen logs 2560x1600, though Andy calls it 1080p. Not known: whether the M2 Air
  had a second screen.

### The hidden copy (1 December 2026)

Round 2 showed more full-screen instances than screens on the Studio, M1 Max and
M2 Air (all Tahoe, started from Preview), and a copy of the saver left drawing,
unseen, after the screensaver stopped. The M5 (Tahoe) and the iMac (Sequoia) showed
no extra instance in their round 2 runs, though the M5 later reproduced the cause
below.

**Cause, found on the M5.** The saver now numbers each instance in the system log
(`#N pid P`) with its start, stop and window state (logs in
`docs/perf/hidden-copy`).

- When System Settings shows the Screen Saver page it makes saver instances for
  its own previews. A preview instance is stopped when Settings quits. The other
  full-screen one is not: it carries on drawing at 60 frames a second (about 13%
  CPU) with Settings gone, until the screensaver is next run and stopped. Nothing
  tells it to stop: `stopAnimation` is never called, its window still exists, and
  every saver window reports "not visible" (`occlusionState`), as does the
  window server (the window is a remote view, never listed). The screensaver exits
  its process on `com.apple.screensaver.willstop`, which Settings never sends.
- On Tahoe the screensaver proper is hosted by `WallpaperAgent`, not by
  `ScreenSaverEngine`. Starting it by hot corner alone (no Settings) makes one
  instance, which ends cleanly at `willstop`.
- A hot corner start after Settings has been used reuses the same process, so
  the leftover and the new instance draw together.
- A hot corner start locks the screen straight away, whether or not Settings was
  used. The saver gets `willstop` only once the lock screen is passed, not when the
  mouse moves: it keeps drawing behind the lock screen for about 2 s.

**Fix (commit `54f35cf`, `MazieSaver2View.swift`).** An instance made while System
Settings was running is orphaned when Settings quits (the `NSWorkspace`
termination notification, backed up by a poll every second): it stops animating
and frees its engine. A later `startAnimation` from the host resumes it. An
instance that had a window and loses it frees its engine and skips drawing.
Preview instances are left to the host, and the process is not quit.

Tested on the M5 (macOS 26.7.x, one screen), started from the Screen Saver page:

- **A, Settings quit, then wait:** the instance was orphaned within a millisecond
  of Settings terminating. Nothing more was drawn; 0.0% CPU 3 minutes later.
  Before the fix it was still drawing at 12.8% after 3 minutes.
- **B, Settings quit, then hot corner:** the saver showed and kept animating
  (Andy watched; no doubling seen). Not fixed: the host resumed the orphan and made
  a new instance, so two copies drew during that run. Which one was on screen is
  not known.
- **C, hot corner alone:** one instance, as before the fix.

**Not known or not done.**

- The doubling in B (above). It needs System Settings to have been used first.
  Keeping orphans stopped would test whether the resumed copy is hidden, but a
  wrong guess would blank the screen, so it was not tried.
- Whether the same holds on the Studio, M1 Max and M2 Air. No more testing there
  was agreed; only the M5 reproduced the cause when tested with logging.
- Other ways to leave a copy drawing: System Settings crashing, or the pane being
  opened from another app. Not tried.
- Who is watching is still not known to the saver in general. The fix is aimed at
  System Settings only.
- The earlier workaround, quitting the process on `willstop`, is kept. Its effect
  on other hosts is not shown.

## Round 1, as built

Done: first commit, recipes and sequencer, renderer rework, random cell size,
pace by size, palettes plus generated ones, tile types A to E, and solves
animated or already shown.

- Smallest cells in pixels: walls and lines 4, neon and caves 10, pipes 24. The
  point ranges still apply, so on a Retina screen walls start at 6 and pipes run
  from 24 to 56.
- Pipe collars are bigger than the web version's (0.78 of a cell wide and 0.125
  deep each side, against 0.69 and 0.095), after seeing them too faint.
- Pipes differ from the web in two ways: tees and crosses meet in straight mitres
  instead of Bézier fillets, and a dead end also has a collar at its opening.
- A forced choice is never altered to fit, so `--cell 4 --style pipes` is
  allowed.
- Rules 1 to 6 for renderers are in place. The camera is an input but only the
  whole-maze view uses it, so fractional scrolling is untried. Surface
  coordinates (rule 7) are limited to the distance across a shape.

## For later consideration: cheaper drawing (may not be needed)

The sequencer can pick the renderer as well as the look. Nothing here is needed
on the Mac now (1.2 to 1.9 ms of a 16 ms frame at 4K); it may matter on the Pi,
or for power use over long runs.

1. **Measure first:** the first version's shader against the current one, same
   conditions. That smoothing causes the slowdown is only a guess.
2. **Plain renderer** for walls and lines at small cell sizes in the still,
   whole-maze view. Walls sit on whole pixels there, so hard edges should look
   the same.
3. **Redraw only changed cells** into a kept picture, for any tile type, when
   nothing scrolls. No help to the zoomed or 3D views.

## Open questions

- Zoomed view speeds, and whether followed rounds are too long for a
  screensaver. Settle by watching.

### Mix change: any style in 3D, followed 1 in 5 (2 December 2026)

Andy: the build was boring, and the only 3D he had seen was pipes. Cause: the
random pick made only pipes 3D (the other 3D styles were reachable only with
`--dimension 3d`), and step 4 of the 3D plan ("decide how often to follow and what
share are 3D") had been left open. Changed in `recipe.rs`:

- Followed 1 maze in 5 (was 1 in 8): `FOLLOW_EVERY` 5/24, `FOLLOW_ROUTE` 1/2, still
  half each way, never two in a row, never with the answer only shown. Followed rounds
  last about four times as long, so they should now fill about half the screen time
  (was a third). Not measured.
- Pipes always 3D, as before. Walls, lines, neon and caves are 3D in 60% of their
  followed rounds (`SOLID_SHARE`, its own random stream, so old seeds keep their
  other choices); whole-maze rounds in those styles stay flat.
- The cost was NOT looked at: the half-size fallback was not checked for the other
  3D styles, and no 3D rounds are in `--timings`. Andy chose a performance pass
  later. Both numbers are single constants, to adjust by eye.
- Tests: pipes always solid, others only when followed, about 60% of those, every
  style solid sometimes, followed share 1 in 5. The playback tests now force flat
  mazes so they do not depend on the mix.
