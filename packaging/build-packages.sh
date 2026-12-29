#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Ri-Files
# Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
# Builds distributable Linux packages from a release binary:  packaging/build-packages.sh [path/to/ri-files]
#   dist/packages/ri-files-<ver>-linux-<arch>.tar.gz   portable (works on any distro new enough for the binary's glibc)
#   dist/packages/ri-files_<ver>_<debarch>.deb          Debian, Ubuntu, Mint, Pop!_OS, …
# The binary only runs on systems with at least the glibc it was linked against: build on an old base (the CI uses Ubuntu 22.04)
# to cover older distros, or run ./install.sh, which builds from source with cargo on any distro.
set -euo pipefail
cd "$(dirname "$0")/.."
BIN="${1:-target/release/ri-files}"
[ -x "$BIN" ] || { echo "no binary at $BIN (run: cargo build --release)"; exit 1; }
VER=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
ARCH=$(uname -m)
case "$ARCH" in x86_64) DEBARCH=amd64 ;; aarch64) DEBARCH=arm64 ;; *) DEBARCH="$ARCH" ;; esac
GLIBC=$(objdump -T "$BIN" 2>/dev/null | grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -1 | sed 's/GLIBC_//')
OUT=dist/packages
rm -rf "$OUT"; mkdir -p "$OUT/stage"

# --- portable tarball
T="$OUT/stage/ri-files-$VER-linux-$ARCH"
mkdir -p "$T"
install -m755 "$BIN" "$T/ri-files"
cp -r LICENSE AI-NOTICE.md THIRD-PARTY.md README.md CHANGELOG.md install.sh packaging "$T/"
rm -f "$T/packaging/build-packages.sh"
tar -C "$OUT/stage" -czf "$OUT/ri-files-$VER-linux-$ARCH.tar.gz" "ri-files-$VER-linux-$ARCH"

# --- .deb
D="$OUT/stage/deb"
install -Dm755 "$BIN" "$D/usr/bin/ri-files"
install -Dm644 packaging/ri-files.desktop "$D/usr/share/applications/ri-files.desktop"
install -Dm644 LICENSE "$D/usr/share/doc/ri-files/copyright"
install -Dm644 THIRD-PARTY.md "$D/usr/share/doc/ri-files/THIRD-PARTY.md"
for dir in packaging/icons/hicolor/*/apps; do
  size=$(basename "$(dirname "$dir")")
  for f in "$dir"/ri-files.*; do install -Dm644 "$f" "$D/usr/share/icons/hicolor/$size/apps/$(basename "$f")"; done
done
mkdir -p "$D/DEBIAN"
MAINT="$(git config user.name 2>/dev/null || echo Maintainer) <$(git config user.email 2>/dev/null || echo noreply@example.com)>"
cat > "$D/DEBIAN/control" <<CTL
Package: ri-files
Version: $VER
Section: utils
Priority: optional
Architecture: $DEBARCH
Maintainer: $MAINT
Depends: libc6 (>= ${GLIBC:-2.31})
Recommends: libglib2.0-bin, udisks2, util-linux, xdg-utils, poppler-utils, p7zip-full, ffmpeg
Description: Fast, lightweight, native file manager
 Ri Files is a native Rust + egui file manager for Linux (Wayland and X11): tabs, split view,
 Photos view, document previews, right-to-left names, undo/redo, archives as folders.
 Run "ri-files", or install.sh from the tarball to also register the D-Bus "Show in folder" service.
CTL
fakeroot dpkg-deb --build --root-owner-group "$D" "$OUT/ri-files_${VER}_${DEBARCH}.deb" >/dev/null
rm -rf "$OUT/stage"
( cd "$OUT" && sha256sum * > SHA256SUMS )
echo "built (needs glibc >= ${GLIBC:-?}):"; ls -la "$OUT" | tail -n +2
