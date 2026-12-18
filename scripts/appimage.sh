#!/usr/bin/env bash
# Builds the Linux AppImage from release binaries (cargo-packager's AppImage step fails with
# current appimagetool, so this does it directly). Libraries come from the system, as with the .deb.
#   scripts/appimage.sh <dir with bpmn-craft-desktop and bpmn-craft> <version> <out dir>
# The keyboard libraries are loaded at run time and missing on minimal systems, so they ride
# inside (libxkbcommon: MIT; libxcb-xkb: X11/MIT); everything else comes from the system.
set -euo pipefail
bin=$1 version=$2 out=$3
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
app=$work/bpmn-craft.AppDir
mkdir -p "$app/usr/bin" "$app/usr/share/applications" "$app/usr/share/icons/hicolor/512x512/apps" "$out"
cp "$bin/bpmn-craft-desktop" "$bin/bpmn-craft" "$app/usr/bin/"
cp "$root/apps/desktop/assets/icon.png" "$app/usr/share/icons/hicolor/512x512/apps/bpmn-craft.png"
cp "$root/apps/desktop/assets/icon.png" "$app/bpmn-craft.png"
mkdir -p "$app/usr/lib"
for lib in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
  cp -L "$(ldconfig -p | awk -v l="$lib" '$1 == l && /x86-64/ {print $NF; exit}')" "$app/usr/lib/"
done
ln -s bpmn-craft.png "$app/.DirIcon"
cat > "$app/usr/share/applications/bpmn-craft.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=bpmn-craft
Comment=BPMN diagrams for people and agents
Exec=bpmn-craft-desktop %f
Icon=bpmn-craft
Categories=Development;Graphics;
Terminal=false
DESKTOP
cp "$app/usr/share/applications/bpmn-craft.desktop" "$app/"
# `./bpmn-craft.AppImage file.bpmn` opens the editor; `./bpmn-craft.AppImage cli <args>` runs the CLI / MCP server.
cat > "$app/AppRun" <<'APPRUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
export LD_LIBRARY_PATH="$HERE/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
if [ "${1:-}" = "cli" ]; then shift; exec "$HERE/usr/bin/bpmn-craft" "$@"; fi
exec "$HERE/usr/bin/bpmn-craft-desktop" "$@"
APPRUN
chmod +x "$app/AppRun" "$app/usr/bin/"*
tool=$work/appimagetool
curl -fsSL -o "$tool" https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x "$tool"
ARCH=x86_64 "$tool" --appimage-extract-and-run --no-appstream "$app" "$out/bpmn-craft_${version}_x86_64.AppImage"
rm -rf "$work"
