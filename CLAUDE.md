# Working on MazieSaver2

Read `docs/development.md` (status, layout, commands) and `docs/macos-packaging.md`
(screensaver notes), then `docs/backlog.md`. `README.md` is for users.
`docs/plan.md` has the order of work and the rules for renderers;
`docs/new-version-options.md` the design shape.

- Priorities: macOS first, Windows second. Pi is a distant third: do not rule it
  out, and ask before spending time on it.
- Keep `mazie-core` free of OS and graphics code.
- Keep wgpu limits modest (`request_device` in `mazie-render`) for the Pi's sake.
- The old Swift version is in `../MazieSaver`; its `Ref/` folder holds a Unity 3D
  experiment. The original web version is at mazie.globbits.co.uk.
- Versions, branches and releases: `docs/releasing.md`.
- Commit or push only when asked.
