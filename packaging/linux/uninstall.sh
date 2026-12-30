#!/bin/sh
# Removes what install.sh installed. Your messages and settings stay.
set -eu

bin="$HOME/.local/bin"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/256x256/apps"

if [ "$(id -u)" = 0 ]; then
    echo "Run this without sudo, as the user who installed Blurb." >&2
    exit 1
fi

found=
# The app used to be called vrcosc, and installs from then keep that file name.
for name in blurb vrcosc; do
    if [ -e "$bin/$name" ] || [ -e "$apps/$name.desktop" ]; then
        found=1
    fi
    # The .new files are only there if an install or update was cut off.
    rm -f "$bin/$name" "$bin/$name.new" "$bin/.$name.new" "$apps/$name.desktop" "$apps/$name.desktop.new" "$icons/$name.png"
done
if [ -z "$found" ]; then
    echo "Blurb isn't installed for this user."
    exit 0
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$apps" >/dev/null 2>&1 || true
fi

echo "Uninstalled."
for name in blurb vrcosc; do
    config="${XDG_CONFIG_HOME:-$HOME/.config}/$name"
    if [ -d "$config" ]; then
        echo "Your messages and settings are still in $config. Delete that folder if you don't need them."
    fi
done
