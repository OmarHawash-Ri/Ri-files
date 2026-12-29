#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Ri-Files
# Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
# Installs Ri Files for the current user (no root needed) on any Linux distro, and optionally makes it the default file manager.
set -euo pipefail
cd "$(dirname "$0")"
BIN=dist/ri-files
# use the freshly built binary when it is newer than the packaged one
[ -x target/release/ri-files ] && { [ ! -x "$BIN" ] || [ target/release/ri-files -nt "$BIN" ]; } && BIN=target/release/ri-files
# a release tarball ships the binary next to this script
[ -x ./ri-files ] && BIN=./ri-files
[ -x "$BIN" ] || { echo "Building release binary…"; cargo build --release; BIN=target/release/ri-files; }
install -Dm755 "$BIN" "$HOME/.local/bin/ri-files"
XDG_DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
mkdir -p "$XDG_DATA/icons" "$XDG_DATA/applications"
cp -r packaging/icons/hicolor "$XDG_DATA/icons/"
install -Dm644 packaging/ri-files.desktop "$XDG_DATA/applications/ri-files.desktop"
# lets other programs' "Show in folder" start Ri Files when it is not running
mkdir -p "$XDG_DATA/dbus-1/services"
sed "s|@BIN@|$HOME/.local/bin/ri-files|" packaging/org.freedesktop.FileManager1.service > "$XDG_DATA/dbus-1/services/org.freedesktop.FileManager1.service"
update-desktop-database "$XDG_DATA/applications" 2>/dev/null || true
gtk-update-icon-cache -q "$XDG_DATA/icons/hicolor" 2>/dev/null || true
echo "Installed to ~/.local/bin/ri-files (make sure ~/.local/bin is on your PATH)."
if [ "${1:-}" = "--default" ]; then
  if command -v xdg-mime >/dev/null; then xdg-mime default ri-files.desktop inode/directory; else echo "xdg-mime not found (install xdg-utils) - set Ri Files as the folder handler in your desktop settings."; fi
  echo "Ri Files is now the default handler for folders."
else
  echo "Run './install.sh --default' to also make it the default file manager (replaces Dolphin for 'open folder')."
fi
