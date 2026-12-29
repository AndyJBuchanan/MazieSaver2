# Versions and releases

## Version number

One version, `MAJOR.MINOR.PATCH`, covers every platform. It is set in one place,
`[workspace.package] version` in the root `Cargo.toml`; everything else reads it.
The current version is 0.3.0.

Alongside it goes a **build number**, the number of commits in the history
(`git rev-list --count HEAD`), so that two builds of the same version can be told
apart. Commit before building anything that will be installed.

`scripts/version.sh` prints the version, `scripts/version.sh build` the build
number.

| Where | What shows |
|---|---|
| macOS package | `MazieSaver2-0.3.0-macOS.pkg`; the installer's title |
| macOS `.saver` | Finder's Get Info (version and build); each start-up line in the system log |
| Windows installer | `MazieSaver2-0.3.0-Windows-x64-Setup.exe`; the wizard; Installed apps |
| Windows `.scr` and `mazie-app.exe` | Properties, Details (`0.3.0.<build>`) |
| Windows `.scr` | The title of the settings; `saver.log` |

The screen saver itself is always named `MazieSaver2`, without a version, so that
an upgrade replaces it and it stays selected.

## Branches

| Branch | Use |
|---|---|
| `main` | What has been released. |
| `release/X.Y.Z` | Made from `main` to develop version X.Y.Z. |
| `feature/<name>`, `fix/<name>` | Made from the release branch and merged back into it. |

## Making a release

1. Make `release/X.Y.Z` from `main` and set the version in `Cargo.toml` as its
   first commit.
2. Develop on `feature/` and `fix/` branches off it.
3. When it is ready, build, test and publish **from the release branch**:
   - macOS: `hosts/macos/build.sh`, then `hosts/macos/package.sh`.
   - Windows: `gh workflow run "Windows build" --ref release/X.Y.Z`.
4. Merge the release branch into `main` with a pull request.

On a `release/` branch the builds stop if the branch name and the version differ.

**The first release, 0.1.0, is the exception:** it was developed on `main`. When
it is ready to publish, make `release/0.1.0`, release and publish from there, and
merge it into `main` by pull request.

Releases are published on this repository's GitHub Releases page, tagged
`vX.Y.Z`, with the macOS package and the Windows installer attached.
