#!/bin/sh
# Builds build/MazieSaver2.saver (this Mac's architecture only). Needs Rust and
# the Xcode Command Line Tools.
#
# Set CODESIGN_IDENTITY (or put it in hosts/macos/signing.local.env, which Git
# ignores) to sign with a Developer ID. Without it the build is ad-hoc signed.
set -eu
cd "$(dirname "$0")/../.."
cargo build --release -p mazie-saver

OUT=build/MazieSaver2.saver
rm -rf "$OUT"
mkdir -p "$OUT/Contents/MacOS"
cp hosts/macos/Info.plist "$OUT/Contents/"
swiftc -O -emit-library -Xlinker -bundle -module-name MazieSaver2 \
    -import-objc-header hosts/macos/mazie.h \
    hosts/macos/MazieSaver2View.swift target/release/libmazie_saver.a \
    -framework ScreenSaver -framework AppKit -framework Metal -framework QuartzCore \
    -framework CoreGraphics -framework Foundation -liconv \
    -o "$OUT/Contents/MacOS/MazieSaver2"
if [ -f hosts/macos/signing.local.env ]; then
    . hosts/macos/signing.local.env
fi
if [ -n "${CODESIGN_IDENTITY:-}" ]; then
    codesign --force --options runtime --timestamp --sign "$CODESIGN_IDENTITY" "$OUT"
else
    codesign --force --sign - "$OUT"
fi
codesign --verify --strict "$OUT"
echo "built $OUT"
