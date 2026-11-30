# What the web version does

Notes on the original web Mazie ("v1.3", 2013), read on 30 November 2026 from
`../MazieSaver/Ref/Mazie`. Paths below are relative to that folder. Nothing was
run; this is from reading the source.

## Where things are

| Path | What it holds |
|---|---|
| `MazieShared/canvas.js` | The whole program: tiles, pipes, generator, solvers, renderers. |
| `MazieShared/jsinit.js` | Procoding loader. Sizes the canvas in device pixels. |
| `Mazie/canvas2.js`, `Mazie/index.html` | A variant with page controls: size, "loopiness", wall width, show solution. Only partly read. |
| `Mazie/todo list` | Wishes for controls and generation. |

The Mercurial history of `Mazie` also mentions `pipegraphics.js`, which is not on
disk. `hg` is not installed here, so it was not read.

## Behaviour

- A new maze every 2 seconds, drawn already solved. No animation.
- Walls or pipes, chosen at random (half each).
- Colours: three fully random colours on black.
- Wall thickness (walls style): 0.15 to 0.40 of a cell.
- At least 17 cells each way.
- Cells are square, a whole number of device pixels, and the maze is centred.

### Cell size is much narrower than intended

The code asks for 6 to 32 pixels (walls) and 8 to 32 (pipes):

    dimCell = Math.floor( dimCellMin + Math.pow( Math.random() * (dimCellMax-dimCellMin), dimCellBias ) );

The power is applied to the whole range, not to the random number, so walls only
ever get **6 to 8** pixels and pipes **8 to 12**.

## Gradient pipes (`drawPipePiece`)

Sixteen tiles, one for each combination of open sides, using the same bits as
`mazie-core` (left 1, right 2, top 4, bottom 8). Each state (unvisited, visited,
solved) has its own set. Tiles are drawn at 256 pixels and scaled down to the
cell, which smooths the edges.

Coordinates below are on the code's 640-unit tile, centre 321.

| Part | Shape | Shading |
|---|---|---|
| Straight pipe | 141 to 501 across (56% of the cell) | Black at both edges, rising linearly to the state colour on the centre line |
| Collar | 101 to 541 across (69%), 61 units deep at each open side | Same across-pipe shading |
| Bend | Straight stubs to 141, then a quarter disc of radius 360 centred on the inner corner | Radial: black, colour, black. The inside of the bend is a sharp point |
| Tee and cross | Straight pipes plus curved (Bézier) fillets into each branch | Diagonal gradients |
| Dead end | Pipe stops at the centre with a collar 90 units deep | Same across-pipe shading |

- Neighbouring half collars meet to make one band across the join. This is the
  most recognisable part of the look.
- The background is black. Unvisited pipes are as bright as the others: only the
  colour differs.
- A dead-end tile draws no collar half at its open side, so the join there shows
  only the neighbour's half. Probably unintended.

### For our shader

Every part depends only on the position within the cell, the four open bits and
the state, so it fits the one-texel-per-cell shader with no tile images. Edges
need smoothing in the shader. The collars are under one pixel deep below about
11 pixels per cell, so the style needs a minimum cell size.

## Solid walls (`drawBasicPiece`)

Much like our current style. Wall colour is black; unvisited, visited and solved
cells are random colours.

## Generator

Mostly the same as ours, with two differences that change the look:

- **No random pre-linking.** The step that links most cells to a neighbour first
  (three quarters in `mazie-core`) is commented out, so the whole maze grows from
  the entrance, always extending the furthest cell.
- Directions are shuffled evenly. Ours are deliberately biased, as in Swift.

Either could be a per-maze variation. It also falls back to joining from the exit
if the first pass fails to reach it, and retries if the call stack overflows.

## Solvers

One of two, at random:

- **Depth-first**, recursive. Shows visited cells and the route.
- **"Cellular automata"**: dead-end filling. Repeatedly removes every cell with
  exactly one connection, then runs a depth-first pass over what is left. The
  entrance and exit survive because their outside openings count as connections.

Dead-end filling is already on our backlog. Animated, it shrinks from all the
dead ends at once, which would look quite unlike depth-first.

## Ideas noted by Andy at the time

From the comments and `todo list`, those still relevant:

- Isometric view, 3D geometry from the maze, circular mazes.
- Follow-the-path playback; animated generation, flood fill and dead-end filling.
- Join single openings to the neighbouring visited or solved cell, "will look
  nicer". Our shader already takes care of this for walls.
- Loops in mazes ("loopiness", and a pass to remove them).
- Set and save seeds; export an image or SVG; a button to re-roll colours.
