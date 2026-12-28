# Performance

Reports from other machines are in this folder: the first timing runs at the top,
later runs in `round1`, screensaver logs in `round2`, and logs about a copy left
drawing in `hidden-copy`. The [plan](../plan.md) discusses the results.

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

## Hedge mazes: estimated

Measured only on the M5 (full screen, mains power): a steady 60 frames a second. Off
screen a frame takes 2.2 ms walking, and 5.5 ms (at most 7.9) in the swoop from above,
the slowest part. The rest is scaled from how each machine did with followed 3D pipes,
on its own screen, against the M5. Pipes are drawn in quite another way, so these are
rough.

| Machine | Pipes against M5 | Swoop, full size | Expect |
|---|---|---|---|
| M1 Max, 3456x2168 | 1.7 times as long | 9 to 13 ms | Full size at 60 a second, not always at 120 |
| M2 Max, 5120x2880 | 2.4 | 13 to 19 ms | Perhaps three-quarter size |
| M2 Air, 2940x1846 | 3.8 | 21 to 30 ms | Three-quarter or half size |
| Intel iMac, 5120x2880 | 11.5 | 63 to 91 ms | Half size at 30 a second, or no hedges |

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
