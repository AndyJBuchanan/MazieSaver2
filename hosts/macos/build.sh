#!/bin/sh
# Builds build/MazieSaver2.saver. Needs Rust and the Xcode Command Line Tools.
# It holds Apple silicon and, if Rust has the target, Intel code:
#   rustup target add x86_64-apple-darwin
# For macOS 13 or later: older Intel support is missing from the current tools.
# MAZIE_FEATURES=tour makes the test build which opens with chosen pipe rounds, and
# MAZIE_FEATURES=hedge one which opens with a hedge maze.
#
# Set CODESIGN_IDENTITY (or put it in hosts/macos/signing.local.env, which Git
# ignores) to sign with a Developer ID. Without it the build is ad-hoc signed.
set -eu
cd "$(dirname "$0")/../.."
PATH="$HOME/.cargo/bin:$PATH"
VERSION=$(scripts/version.sh)
MAZIE_BUILD=$(scripts/version.sh build)
export MAZIE_BUILD
# Panic messages hold source paths: leave out whose computer it was. The -oso_prefix
# below does the same for the linker's notes.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=~"

OUT=build/MazieSaver2.saver
rm -rf "$OUT"
mkdir -p "$OUT/Contents/MacOS" "$OUT/Contents/Resources" build/slices
cp hosts/macos/Info.plist "$OUT/Contents/"
cp hosts/macos/resources/thumbnail.png hosts/macos/resources/thumbnail@2x.png "$OUT/Contents/Resources/"
/usr/libexec/PlistBuddy -c "Set CFBundleShortVersionString $VERSION" \
    -c "Set CFBundleVersion $MAZIE_BUILD" "$OUT/Contents/Info.plist"

slices=
for arch in arm64:aarch64 x86_64:x86_64; do
    target=${arch#*:}-apple-darwin
    arch=${arch%:*}
    if ! rustup target list --installed | grep -qx "$target"; then
        echo "warning: no $target target, so that kind of Mac is left out"
        continue
    fi
    cargo build --release -p mazie-saver --target "$target" --features "${MAZIE_FEATURES:-}"
    swiftc -O -target "$arch-apple-macos13.0" -emit-library -Xlinker -bundle -Xlinker -oso_prefix -Xlinker "$PWD/" -module-name MazieSaver2 \
        -import-objc-header hosts/macos/mazie.h \
        hosts/macos/MazieSaver2View.swift hosts/macos/SettingsSheet.swift "target/$target/release/libmazie_saver.a" \
        -framework ScreenSaver -framework AppKit -framework Metal -framework QuartzCore \
        -framework CoreGraphics -framework Foundation -liconv \
        -o "build/slices/MazieSaver2-$arch"
    slices="$slices build/slices/MazieSaver2-$arch"
done
# shellcheck disable=SC2086
lipo -create $slices -output "$OUT/Contents/MacOS/MazieSaver2"
if [ -f hosts/macos/signing.local.env ]; then
    . hosts/macos/signing.local.env
fi
if [ -n "${CODESIGN_IDENTITY:-}" ]; then
    codesign --force --options runtime --timestamp --sign "$CODESIGN_IDENTITY" "$OUT"
else
    codesign --force --sign - "$OUT"
fi
codesign --verify --strict "$OUT"
echo "built $OUT $VERSION (build $MAZIE_BUILD) for: $(lipo -archs "$OUT/Contents/MacOS/MazieSaver2")"
