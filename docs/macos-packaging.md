# macOS packaging

Building, installing, signing and notarising the macOS screensaver.

## Build and test

    hosts/macos/build.sh                      # makes build/MazieSaver2.saver
    swiftc -O hosts/macos/loadtest.swift -o build/loadtest
    build/loadtest build/MazieSaver2.saver            # visible window
    build/loadtest build/MazieSaver2.saver --hidden   # window never shown

    swiftc hosts/macos/settingstest.swift -o build/settingstest
    build/settingstest build/MazieSaver2.saver        # uses the settings sheet

    swiftc hosts/macos/restarttest.swift -o build/legacyScreenSaver-restarttest
    build/legacyScreenSaver-restarttest build/MazieSaver2.saver   # started again at once

It holds Apple silicon and Intel code (macOS 13 or later), the latter needing
`rustup target add x86_64-apple-darwin`.

How well it keeps up goes to the system log (see below), a line for each maze and
phase. `MAZIE_FEATURES=tour hosts/macos/build.sh` makes a test build whose first
rounds on a full screen are pipes: whole, followed, then whole again;
`MAZIE_FEATURES=hedge` makes one whose first round is a hedge maze.

A hedge round needs far more memory than the rest, most of it the graphics chip's
store of triangles, which it keeps for as long as the device lasts. So the saver makes
a new device when a hedge round ends. To measure this, show the window: a hidden one
is not held to the screen's rate and uses much more. macOS may run two copies in one
process for a single screen, so only one copy at a time has hedges.

Before replacing a saver by hand, look in both `~/Library/Screen Savers` and
`/Library/Screen Savers` (where the installer puts it): with one in each, macOS has
been seen to run the second. Removing the chosen one resets the choice to Apple's.

A copy of the `.saver` copied to another Mac, not installed from the package, is
checked by Gatekeeper at first: remove the download mark with
`xattr -dr com.apple.quarantine MazieSaver2.saver`.

Install or update for the current user:

    rm -rf ~/Library/"Screen Savers"/MazieSaver2.saver
    ditto build/MazieSaver2.saver ~/Library/"Screen Savers"/MazieSaver2.saver
    pkill -x legacyScreenSaver     # otherwise the old build stays loaded

Then reopen System Settings, Wallpaper, Screen Saver. The little preview uses
cells two thirds the size.

Messages from the saver:

    /usr/bin/log show --last 5m --predicate 'subsystem == "uk.co.globbits.MazieSaver2"'

## Signing and notarising

`build.sh` signs with a Developer ID (hardened runtime, timestamp) if
`CODESIGN_IDENTITY` is set, or is given in `hosts/macos/signing.local.env`
(ignored by Git). Otherwise it signs ad hoc.

Anything others download is a notarised installer package:

    hosts/macos/build.sh                      # signed .saver (needs a Developer ID Application identity)
    hosts/macos/package.sh                    # makes build/MazieSaver2-<version>-macOS.pkg

`package.sh` wraps the saver in a package that installs it to `/Library/Screen
Savers`, signs it, submits it to Apple with `notarytool`, waits, staples the
ticket, and checks it with `pkgutil`, `stapler validate` and `spctl`. It also
removes an older copy that the logged-in user installed by hand, and stops
Apple's screensaver host so an upgrade is not left running the old build. System
Settings only looks for savers when it starts, so a saver installed while it is
open does not appear until it is quit and reopened; the installer's first screen
asks people to quit it, and its last says what to do if they did not. The
version comes from `Cargo.toml` ([versions and releases](releasing.md)). `SKIP_NOTARIZE=1` signs without
submitting. The installer needs macOS 13 or later.

It reads three settings from the environment or `hosts/macos/signing.local.env`
(ignored by Git; nothing secret is in the repository):

| Setting | What it is |
|---|---|
| `CODESIGN_IDENTITY` | Developer ID Application certificate, from `security find-identity -v -p codesigning` |
| `INSTALLER_IDENTITY` | Developer ID Installer certificate, from `security find-identity -v \| grep Installer` |
| `NOTARY_KEYCHAIN_PROFILE` | A `notarytool` profile, made once with `xcrun notarytool store-credentials` (it holds the Apple ID and app-specific password in the keychain). |

To remove the saver: `hosts/macos/uninstall.sh`, or delete
`/Library/Screen Savers/MazieSaver2.saver`.

## Things learnt the hard way

- Apple's host appears to report the saver's window as hidden, and wgpu then
  skips every frame (black screen). The Metal layer's delegate in
  `MazieSaver2View.swift` reports no window, which avoids the check. The cost:
  wgpu no longer protects against stalls when the window really is hidden.
- Choosing the saver again, or closing and reopening the Screen Saver window, makes
  macOS swap in a preview that is not on screen, until System Settings is quit (seen on
  macOS 26.7.1; other savers report it). It asks that one for its sheet, which is not on
  screen either. So the settings then get a window of their own, and macOS an empty
  sheet, which must be ended or Options does nothing the next time.
- Each OK in the sheet makes macOS start one more full-size copy, unseen. They stop when
  System Settings quits. Nothing says which copy is seen, so none is stopped sooner.
  But older copies for a screen leave the hedge mazes to the newest (`Copy` in
  `show.rs`): only one may have them at a time, and hidden copies were taking them all.
- The saver's picture in System Settings is `Contents/Resources/thumbnail.png` and
  `thumbnail@2x.png`, made by `hosts/macos/thumbnail.swift`. macOS 26 stores a copy
  for each user and does not refresh it, so the package's `postinstall` removes ours.
- `NSLog` text is hidden as `<private>` in that host; use `Logger` with public
  values.
- The saver exits the host process 2 s after `com.apple.screensaver.willstop`, a
  workaround for hosts left running on recent macOS. Its effect is unverified. The
  exit is called off if the saver is started again first: macOS reuses the process,
  and up to 0.2.0 a second start within the 2 s left the screen black.
