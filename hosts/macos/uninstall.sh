#!/bin/sh
# Removes MazieSaver2 (installed by the .pkg, or by hand for the current user).
# Asks for an administrator password for the system-wide copy.
rm -rf "$HOME/Library/Screen Savers/MazieSaver2.saver"
sudo rm -rf "/Library/Screen Savers/MazieSaver2.saver"
sudo pkgutil --forget uk.co.globbits.MazieSaver2.pkg >/dev/null 2>&1
pkill -x legacyScreenSaver 2>/dev/null

if [ -e "$HOME/Library/Screen Savers/MazieSaver2.saver" ] || [ -e "/Library/Screen Savers/MazieSaver2.saver" ]; then
    echo "MazieSaver2 was NOT fully removed (an administrator password is needed)." >&2
    exit 1
fi
echo "MazieSaver2 removed. If it was your chosen saver, pick another in System Settings."
