# MazieSaver2

A screensaver for macOS and Windows that draws a maze, solves it in front of
you, and then starts on another. It grew from the original
[web version of Mazie](http://mazie.globbits.co.uk), which you can try in your
browser.

![Three-dimensional pipes, followed close up as the solver runs through them](docs/images/pipes-followed.png)

## Gallery

| | |
|---|---|
| ![Walls, with every step of the search shown](docs/images/walls-search.png)<br>Walls: every step of the search, wrong turns and all | ![Lines on a light background](docs/images/lines-paper.png)<br>Lines, on a light palette |
| ![A neon route on black](docs/images/neon.png)<br>Neon | ![Caves in red and black](docs/images/caves.png)<br>Caves |
| ![Walls in 3D, seen close up](docs/images/walls-3d.png)<br>3D walls, with the view following the solve | ![A maze part way through being generated](docs/images/building.png)<br>A maze being built, shaded by distance |
| ![Neon walls in 3D, with a glowing route](docs/images/neon-3d.png)<br>3D neon | ![Caves in 3D, seen close up](docs/images/caves-3d.png)<br>3D caves |
| ![A finished route across a blue maze](docs/images/finished-route.png)<br>The finished answer, shown at once | ![Pipes on a portrait screen](docs/images/portrait.png)<br>Pipes on a portrait screen |
| ![Walking between tall hedges with roses](docs/images/hedge-walk.png)<br>The hedge maze, walked through at eye level | ![The hedge maze from above, the way through marked with petals](docs/images/hedge-above.png)<br>The hedge maze from above, with the way through in petals |

With more than one monitor, each gets its own maze, independently of the others.

## What you see

Every maze is different, with a random mix of:

- **Style:** walls, lines, neon, caves or pipes. About one round in ten is a
  garden hedge maze instead, which you walk through at eye level.
- **Size:** from large cells to very fine ones, filling the screen.
- **Colour:** hand-picked palettes and generated ones.
- **Building:** the maze is drawn as it is generated, or appears complete.
- **Solving:** every step of the search, only the route being followed, or the
  finished answer.
- **View:** usually the whole maze. Some rounds are close up, with the view
  following the solve. Pipes are always in 3D, and the other styles often are
  when followed.

A solve takes from several seconds to a few minutes, depending on the maze. Any
key or mouse movement ends the screensaver, as usual.

## Settings

On a Mac, choose **Options** beside the saver in System Settings. On Windows, choose
**Settings** in Screen Saver Settings. The defaults give the mix described above.

- **Each style:** 2D, 3D and whether some rounds are followed close up, and how often
  the style appears: Off, Rare, Normal or Often. With 2D and 3D both ticked, only
  followed rounds are ever in 3D; untick 2D and all of them are. Pipes are always 3D.
- **Hedges:** how often only.
- **Solve:** every step of the search, only the route, or only the answer.
- **Build:** shown being built, or complete at once.
- **Speed:** from a quarter to four times the usual. Close-up rounds change less than
  that, and hedge mazes only a little, to stay comfortable to watch.
- **Longest round:** longer rounds are speeded up to fit, and hedge mazes are chosen to.
- **Start seed:** a number plays the same mazes every time, on the same size of screen
  with the same settings. Empty gives different ones each time.

Changes apply the next time the saver starts.

## Download

Get the latest version from the
[releases page](https://github.com/AndyJBuchanan/MazieSaver2/releases/latest).

| System | File | Needs |
|---|---|---|
| macOS | `MazieSaver2-<version>-macOS.pkg` | macOS 13 or later, Apple silicon or Intel |
| Windows | `MazieSaver2-<version>-Windows-x64-Setup.exe` | Windows 10 or later, 64-bit (x64) |

## macOS

### Install

1. Quit System Settings if it is open.
2. Open the `.pkg` and follow the installer. It installs for everyone who uses
   the Mac, so it asks for an administrator password.
3. Open System Settings, find Screen Saver (under Wallpaper on recent versions
   of macOS) and choose **MazieSaver2**.

### Uninstall

In Finder, choose Go, Go to Folder, enter `/Library/Screen Savers`, and move
`MazieSaver2.saver` to the Bin. Or, in Terminal:

```bash
sudo rm -rf "/Library/Screen Savers/MazieSaver2.saver"
```

Then choose another screensaver in System Settings.

## Windows

### Install

1. Close Screen Saver Settings if it is open.
2. Run the setup program. **It is not signed**, so Windows SmartScreen is likely
   to warn you about it. If you decide to run it, choose "More info", then "Run
   anyway". Some PCs, especially work ones, may not allow this.
3. It asks for administrator rights, and installs for everyone who uses the PC.
4. On the last page, leave the box ticked to open Screen Saver Settings with
   **MazieSaver2** selected, and click OK or Apply there.

### Uninstall

Open Settings, Apps, Installed apps, find **MazieSaver2** and choose Uninstall.

## Known limits

- On a Mac, the saver can be slow to appear in System Settings after installing.
  If it is missing, or its preview is black, quit System Settings and open it
  again.
- On some Macs, after System Settings has been used, a second copy of the saver
  can run unseen alongside the visible one, using extra power.
- Frame rates can drop on some machines, particularly with 3D or close-up rounds
  on more than one screen. A slower machine may draw some rounds less sharply. Turning
  off hedges and pipes, and unticking 3D for the rest, leaves only the light ones.
- Hedge mazes need more memory than the rest: about 700 MB on a 2940x1912 screen,
  against under 300 MB. Only one screen shows them at a time. A machine too slow for
  them draws them less sharply, then leaves them out.
- Hedge mazes have only been watched on an Apple M5 Mac and one Windows PC, and ran
  well on both.
- Windows has been tried on only a few PCs. On one of them, a work PC, no
  screensaver of any kind starts by itself, though this one installs and
  previews.
- Raspberry Pi and other Linux systems are not supported.

## Build from source

You need stable [Rust](https://rustup.rs). To run the maze in a window (Esc
quits):

```bash
cargo run --release -p mazie-app
```

See [development](docs/development.md) for the layout and options, and
[macOS packaging](docs/macos-packaging.md) to build the screensaver itself.

## Licence

[MIT](LICENSE).
