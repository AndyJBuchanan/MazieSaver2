#!/bin/sh
# Packages the app's timing mode to run on other Macs: build/MazieTimings.zip.
# It holds Apple silicon and, if Rust has the target, Intel code:
#   rustup target add x86_64-apple-darwin
# Signed as build.sh signs; not notarised.
set -eu
cd "$(dirname "$0")/../.."
PATH="$HOME/.cargo/bin:$PATH"
VERSION=$(scripts/version.sh)
MAZIE_BUILD=$(scripts/version.sh build)
export MAZIE_BUILD

APP=build/MazieTimings.app
rm -rf "$APP" build/MazieTimings.zip
mkdir -p "$APP/Contents/MacOS"

binaries=
for target in aarch64-apple-darwin x86_64-apple-darwin; do
    if rustup target list --installed | grep -qx "$target"; then
        cargo build --release -p mazie-app --target "$target"
        binaries="$binaries target/$target/release/mazie-app"
    else
        echo "warning: no $target target, so that kind of Mac is left out"
    fi
done
# shellcheck disable=SC2086
lipo -create $binaries -output "$APP/Contents/MacOS/MazieTimings"

cat > "$APP/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleExecutable</key>
	<string>MazieTimings</string>
	<key>CFBundleIdentifier</key>
	<string>uk.co.globbits.MazieTimings</string>
	<key>CFBundleName</key>
	<string>MazieTimings</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>0.0.0</string>
	<key>CFBundleVersion</key>
	<string>1</string>
	<key>NSHighResolutionCapable</key>
	<true/>
</dict>
</plist>
EOF

/usr/libexec/PlistBuddy -c "Set CFBundleShortVersionString $VERSION" \
    -c "Set CFBundleVersion $MAZIE_BUILD" "$APP/Contents/Info.plist"

if [ -f hosts/macos/signing.local.env ]; then
    . hosts/macos/signing.local.env
fi
if [ -n "${CODESIGN_IDENTITY:-}" ]; then
    codesign --force --options runtime --timestamp --sign "$CODESIGN_IDENTITY" "$APP"
else
    codesign --force --sign - "$APP"
fi
codesign --verify --strict "$APP"
ditto -c -k --keepParent "$APP" build/MazieTimings.zip
echo "built build/MazieTimings.zip for: $(lipo -archs "$APP/Contents/MacOS/MazieTimings")"
