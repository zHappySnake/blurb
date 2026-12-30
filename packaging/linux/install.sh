#!/bin/sh
# Installs Blurb for the current user, no root needed. Run it again to update.
set -eu

here=$(cd -- "$(dirname -- "$0")" && pwd)
bin="$HOME/.local/bin"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
# An install from when the app was called vrcosc keeps its file names, so pins and scripts still work.
icons="${XDG_DATA_HOME:-$HOME/.local/share}/icons/hicolor/256x256/apps"
name=blurb
if [ -e "$apps/vrcosc.desktop" ]; then
    name=vrcosc
fi

if [ "$(id -u)" = 0 ]; then
    echo "Run this without sudo: it installs Blurb for your own user." >&2
    exit 1
fi
if [ ! -f "$here/blurb" ]; then
    echo "Can't find the blurb program next to this script. Extract the whole archive first." >&2
    exit 1
fi

mkdir -p "$bin" "$apps" "$icons"
# Renamed into place, so this also works while Blurb is running.
cp "$here/blurb" "$bin/.$name.new"
chmod 755 "$bin/.$name.new"
mv -f "$bin/.$name.new" "$bin/$name"

cp "$here/blurb.png" "$icons/$name.png"
# Desktops with a cache of the icons only look for new ones if this folder is newer than it.
touch "$icons/../.."

cat > "$apps/$name.desktop" <<END
[Desktop Entry]
Type=Application
Name=Blurb
Comment=VRChat chatbox timeline
Exec="$bin/$name"
Icon=$name
Terminal=false
Categories=Utility;
StartupWMClass=$name
END
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$apps" >/dev/null 2>&1 || true
fi

echo "Installed. Open Blurb from your app menu, or run $bin/$name"
case ":$PATH:" in
    *":$bin:"*) ;;
    *) echo "To start it by typing $name, add $bin to your PATH." ;;
esac
