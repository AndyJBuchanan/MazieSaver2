#!/bin/sh
# Wraps build/MazieSaver2.saver in a signed, notarised, stapled build/MazieSaver2-<version>-macOS.pkg.
# Run hosts/macos/build.sh first, with a Developer ID Application identity.
#
# Needs, from the environment or hosts/macos/signing.local.env (ignored by Git):
#   CODESIGN_IDENTITY        Developer ID Application (the build already used it)
#   INSTALLER_IDENTITY       Developer ID Installer, signs the .pkg
#   NOTARY_KEYCHAIN_PROFILE  notarytool profile made by `xcrun notarytool store-credentials`
# SKIP_NOTARIZE=1 signs the package but does not submit it (quick local check only).
set -eu
cd "$(dirname "$0")/../.."

if [ -f hosts/macos/signing.local.env ]; then
    . hosts/macos/signing.local.env
fi
SAVER=build/MazieSaver2.saver
[ -d "$SAVER" ] || { echo "no $SAVER: run hosts/macos/build.sh first" >&2; exit 1; }
[ -n "${INSTALLER_IDENTITY:-}" ] || { echo "INSTALLER_IDENTITY is not set" >&2; exit 1; }

# The saver must already be signed for release; an ad-hoc build would be rejected.
info=$(codesign -dvv "$SAVER" 2>&1)
for want in "Authority=Developer ID Application" "flags=0x10000(runtime)" "Timestamp="; do
    printf '%s' "$info" | grep -qF "$want" || { echo "saver signature is missing: $want" >&2; exit 1; }
done
archs=$(lipo -archs "$SAVER/Contents/MacOS/MazieSaver2")
case "$archs" in
    *arm64*x86_64*|*x86_64*arm64*) ;;
    *) echo "warning: saver holds only: $archs" >&2 ;;
esac

VERSION=$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' "$SAVER/Contents/Info.plist")
[ "$VERSION" = "$(scripts/version.sh)" ] || { echo "$SAVER is $VERSION, not the current version: run build.sh" >&2; exit 1; }
PKG="build/MazieSaver2-$VERSION-macOS.pkg"
STAGE=build/pkg
rm -rf "$STAGE" "$PKG"
mkdir -p "$STAGE/root"
ditto --norsrc --noextattr "$SAVER" "$STAGE/root/MazieSaver2.saver"
chmod +x hosts/macos/pkg/scripts/postinstall

pkgbuild --root "$STAGE/root" \
    --component-plist hosts/macos/pkg/component.plist \
    --identifier uk.co.globbits.MazieSaver2.pkg --version "$VERSION" \
    --install-location "/Library/Screen Savers" \
    --scripts hosts/macos/pkg/scripts \
    "$STAGE/MazieSaver2-component.pkg"
sed "s|<title>MazieSaver2</title>|<title>MazieSaver2 $VERSION</title>|" \
    hosts/macos/pkg/distribution.xml > "$STAGE/distribution.xml"
productbuild --distribution "$STAGE/distribution.xml" \
    --resources hosts/macos/pkg/resources --package-path "$STAGE" \
    --version "$VERSION" --sign "$INSTALLER_IDENTITY" --timestamp "$PKG"
pkgutil --check-signature "$PKG"

if [ "${SKIP_NOTARIZE:-0}" = 1 ]; then
    echo "SKIP_NOTARIZE=1: $PKG is signed but NOT notarised." >&2
else
    [ -n "${NOTARY_KEYCHAIN_PROFILE:-}" ] || { echo "NOTARY_KEYCHAIN_PROFILE is not set" >&2; exit 1; }
    echo "Submitting to Apple's notary service (profile: $NOTARY_KEYCHAIN_PROFILE)..."
    out=$(xcrun notarytool submit "$PKG" --keychain-profile "$NOTARY_KEYCHAIN_PROFILE" \
        --wait --output-format json) || true
    echo "$out"
    status=$(printf '%s' "$out" | /usr/bin/python3 -I -c 'import json,sys; print(json.load(sys.stdin).get("status",""))' 2>/dev/null || true)
    sub=$(printf '%s' "$out" | /usr/bin/python3 -I -c 'import json,sys; print(json.load(sys.stdin).get("id",""))' 2>/dev/null || true)
    if [ "$status" != "Accepted" ]; then
        echo "Notarisation failed (status: ${status:-unknown})." >&2
        [ -n "$sub" ] && xcrun notarytool log "$sub" --keychain-profile "$NOTARY_KEYCHAIN_PROFILE" >&2 || true
        exit 1
    fi
    xcrun stapler staple "$PKG"
    xcrun stapler validate "$PKG"
    spctl --assess --type install --verbose=2 "$PKG"
fi

echo "Payload:"
pkgutil --payload-files "$PKG" | head -5
shasum -a 256 "$PKG"
echo "built $PKG"
