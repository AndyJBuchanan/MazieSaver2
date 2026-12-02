# MazieSaver2: design options and order of work

Written 30 November 2026, before the project existed. The stack is chosen and the
Mac part of the first step is done; [development](development.md) has current
status and the [backlog](backlog.md) the wish list.

## Goals

- Draw and solve very big mazes, as fast as possible.
- macOS and Windows; Linux, including Raspberry Pi, if practical.
- Animated generation and solving, several 2D styles, fancy 3D.
- A "tracking" view that shows part of the maze and follows the solve.
- A new project is fine.

## Shape (the same whichever language we pick)

```
core      maze generation and solvers; no OS or graphics code
            |  emits events: cell joined, visited, abandoned, on path
timeline  plays events at a chosen speed
            |
renderer  2D styles, 3D styles          camera  whole maze, follow, fly
            |
hosts     macOS .saver | Windows .scr | Linux full-screen app | plain window for development
```

The event stream is the key idea. Animation, tracking cameras and new solvers all
plug into it without knowing about each other.

Core rules: flat arrays, no recursion, seeded random numbers (any maze can be
replayed), generation off the render thread.

## Language and renderer

| | A. Rust + wgpu | B. C++ + SDL3 GPU | C. C++ or Rust + hand-written backends |
|---|---|---|---|
| Graphics APIs | Metal, D3D12, Vulkan, OpenGL fallback | Metal, D3D12, Vulkan | Whatever we write |
| Shaders | Write once (WGSL) | Need translating per backend | Written per backend |
| Pi | Vulkan or GL; known rough edges | Vulkan only | Full control |
| Speed | Very good | Very good | Best possible, if we put the work in |
| Effort | Lowest | Low to medium | High: roughly three renderers |
| Mac screensaver host | Small Swift shim calling a Rust library | Small Objective-C++ shim | Same as A or B |

**Decided: A, Rust + wgpu.** Our 2D load is light for any modern GPU: keep the maze in a
texture, draw it with one full-screen shader, and update only the cells that
change. A thin abstraction should cost little there. 3D is where a difference
could show, and we can measure it. If one platform falls short, the core and
timeline stay and only that renderer is replaced.

Not recommended: Unity as the shipping engine. It stays useful for trying out 3D looks.

## Views and styles

**2D, whole maze**
- Classic tiles, and the web version's gradient pipes.
- Glow or neon trails; colour by distance from the entrance.

**2D, tracking**
- Camera follows the solver head, zooms out when it backtracks a long way, and
  pulls back to reveal the whole maze at the end.
- Optional minimap.

**3D**
- Tilted or orbiting extruded walls (closest to the Unity demo).
- Follow-camera just above the walls.
- First-person walk.
- For very big mazes, trace rays through the grid in the shader, or draw only
  the walls near the camera. Never one object per cell.

**Solvers to animate**
- Depth-first and wall follower: one moving head, good for tracking.
- Dead-end filling and flood fill: spread everywhere, good for whole-maze view.
- A*: sits between the two.

## Design problem to solve early: pacing

One 504x327 test maze had a 37,500-cell solution. At 10 cells a second that is
over an hour, before counting wrong turns. We need adjustable speed, speed-up
through dull stretches, or smaller mazes in the close-up views.

## Platform risks

- **macOS (was the highest risk; the trial saver now runs).** Third-party savers run in Apple's legacy host.
  Developers reported leaked processes, high CPU and multi-monitor faults on
  Tahoe, mostly in 2025. I have not confirmed what is fixed now.
  <https://developer.apple.com/forums/thread/787444>
  <https://github.com/JohnCoates/Aerial/issues/1396>
- **Windows (low).** A `.scr` is a normal program taking `/s`, `/p`, `/c`.
  <https://support.microsoft.com/kb/182383>
- **Raspberry Pi.** The current desktop (labwc, Wayland) has no classic
  screensaver support; community projects start a full-screen program with
  `swayidle`. <https://github.com/piyh/toastsaver>
- **wgpu on Pi 5.** There are reports of adapter and rendering problems.
  <https://github.com/gfx-rs/wgpu/issues/8740>
  <https://github.com/warpdotdev/warp/issues/10619>
- **SDL3 GPU** has no OpenGL backend. <https://wiki.libsdl.org/SDL3/FAQDevelopment>

## Order of work

Superseded by [the plan](plan.md); kept for the record.

1. **Risk spike.** A big maze drawn by shader, plus a bare `.saver`.
   *Done on the Mac. Windows not yet tried; Pi deferred.*
2. **Core.** Port the generator and solvers, with tests.
   *Generator and depth-first solver done; other solvers to do.*
3. **Animated 2D**, whole-maze view. *Basic version done.*
4. **Tracking camera.**
5. **3D styles.**
6. **Settings, installers, polish.**

## Answered

- Stack: Rust + wgpu. Project: `~/Code/MazieSaver2`.
- Test machines: this Mac, a Windows PC (second priority), Pi 4 and Pi 5 (later).

## Still open

- Should the first release be a screensaver, a desktop app, or both?
