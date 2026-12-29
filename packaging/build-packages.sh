#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Ri-Files
# Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
# Builds distributable Linux packages from a release binary:  packaging/build-packages.sh [path/to/ri-files]
#   dist/packages/ri-files-<ver>-linux-<arch>.tar.gz   portable (works on any distro new enough for the binary's glibc)
#   dist/packages/ri-files_<ver>_<debarch>.deb          Debian, Ubuntu, Mint, Pop!_OS, …
#   dist/packages/ri-files-<ver>-1.<arch>.rpm           Fedora, openSUSE, RHEL, AlmaLinux, … (needs rpmbuild)
#   dist/packages/ri-files-<ver>-1-<arch>.pkg.tar.zst   Arch, CachyOS, Manjaro, …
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
# --- .rpm: the same files as the .deb. Libraries are asked for by file name, which Fedora and openSUSE both understand.
if command -v rpmbuild >/dev/null; then
  R="$PWD/$OUT/stage/rpm"; mkdir -p "$R"
  cp -r "$D" "$R/files"; rm -rf "$R/files/DEBIAN"
  {
    printf 'Name: ri-files\nVersion: %s\nRelease: 1\nSummary: Fast, lightweight, native file manager\n' "$VER"
    printf 'License: LicenseRef-Ri-Files\nURL: https://github.com/OmarHawash-Ri/Ri-files\nAutoReqProv: no\n'
    printf 'Requires: glibc >= %s\n' "${GLIBC:-2.31}"
    for so in libxkbcommon.so.0 libxkbcommon-x11.so.0 libwayland-client.so.0 libwayland-egl.so.1 libEGL.so.1 libGL.so.1 libX11.so.6 libXcursor.so.1 libXi.so.6; do printf 'Requires: %s()(64bit)\n' "$so"; done
    printf '%%description\nFast, lightweight, native file manager written in Rust. Made by Ri (Omar).\n'
    printf '%%install\ncp -a %s/files/. %%{buildroot}/\n' "$R"
    printf '%%files\n/usr/bin/ri-files\n/usr/share/applications/ri-files.desktop\n/usr/share/doc/ri-files\n/usr/share/icons/hicolor/*/apps/ri-files.*\n'
  } > "$R/ri-files.spec"
  rpmbuild -bb --quiet --define "_topdir $R/top" --define "_build_id_links none" --define "__os_install_post %{nil}" "$R/ri-files.spec"
  cp "$R"/top/RPMS/*/*.rpm "$OUT/"
else
  echo "rpmbuild not found: no .rpm"
fi

# --- Arch package
A="$OUT/stage/arch"
cp -r "$D" "$A"; rm -rf "$A/DEBIAN"
{
  printf 'pkgname = ri-files\npkgbase = ri-files\npkgver = %s-1\npkgdesc = Fast, lightweight, native file manager\n' "$VER"
  printf 'url = https://github.com/OmarHawash-Ri/Ri-files\nbuilddate = %s\npackager = Ri\n' "$(date +%s)"
  printf 'size = %s\narch = %s\nlicense = LicenseRef-Ri-Files\n' "$(du -sb "$A" | cut -f1)" "$ARCH"
  for dep in glibc libxkbcommon libxkbcommon-x11 wayland libglvnd libx11 libxcursor libxi; do printf 'depend = %s\n' "$dep"; done
} > "$A/.PKGINFO"
tar -C "$A" --zstd --owner=0 --group=0 --numeric-owner -cf "$OUT/ri-files-$VER-1-$ARCH.pkg.tar.zst" .PKGINFO usr
rm -rf "$OUT/stage"
( cd "$OUT" && sha256sum * > SHA256SUMS )
echo "built (needs glibc >= ${GLIBC:-?}):"; ls -la "$OUT" | tail -n +2
