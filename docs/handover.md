# Handover, 1 December 2026

Context, not a go-ahead: plan with Andy first, and commit or push only when
asked. Read `CLAUDE.md`, `README.md`, `docs/plan.md` ("3D (round 4)" onwards)
and `docs/backlog.md`. Delete or replace this file once it is out of date.

## State

- No remote. We commit straight to `main`. Collars on 3D dead ends are
  committed.
- 3D walls, lines, caves and pipes work with `--dimension 3d`; none is picked at
  random. Neon is not built in 3D.
- 3D pipes passed a test in Apple's screensaver host. The installed screensaver
  is a normal build of the working tree. The one it replaced during the test is
  in `build/installed-backup`.

## Agreed order

1. Neon in 3D (not yet planned).
2. Speed again, 30 frames a second being acceptable.
3. Overhead 3D pipes for whole-maze rounds.
4. The rest of step 4: how often to follow, and what share are 3D.

Deferred: how to tell whether a machine can manage 3D, and settings. Until
then, do not drop 2D pipes by default (suggested, not discussed further).

## Not verified

- The 1 s gap seen once in the screensaver test.
- 3D build animation and pull-back in long backtracks.
- Slow first second of a window.
- Why collars cost 20%.
- Windows and Pi: not built or run.

## Practical

- Use `~/.cargo/bin/cargo`. `cargo test` does not rebuild the app: run
  `cargo build --release` before `--shot` or `--bench`.
- Benchmark timings drift a lot. Compare only alternating runs, many rounds,
  by the ratio within each round. A temporary copy with the other benchmarks cut
  out makes this much quicker.
- Missed pixels: `build/tools/missed.sh app reference outdir` (build
  `missed.swift` there first, with `swiftc -O`). The reference is a copy with
  `TUBE_STEPS` 4000, `MAX_CELLS` 32, steps clamped to 0.0005 to 0.003 and a hit
  only when the distance is below zero. `build/` is ignored by Git.
- To check 2D is unchanged, build an earlier commit from `git archive` and `cmp`
  `--shot` pictures.
- Window frame rates can't be measured while the screen is locked.
