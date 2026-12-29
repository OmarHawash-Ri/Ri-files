#!/bin/bash
# Builds "Ri Files.app" for Apple Silicon and Intel and puts it in a .dmg under dist/packages. Run on a Mac.
set -euo pipefail
cd "$(dirname "$0")/.."
v=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
for t in aarch64-apple-darwin x86_64-apple-darwin; do cargo build --release --target "$t"; done

root=dist/mac
app="$root/Ri Files.app"
rm -rf "$root"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" dist/packages
lipo -create -output "$app/Contents/MacOS/ri-files" target/{aarch64,x86_64}-apple-darwin/release/ri-files

set_dir=$(mktemp -d)/ri.iconset; mkdir "$set_dir"
png() { cp "packaging/icons/hicolor/$1x$1/apps/ri-files.png" "$set_dir/icon_$2.png"; }
png 16 16x16; png 32 16x16@2x; png 32 32x32; png 64 32x32@2x
png 128 128x128; png 256 128x128@2x; png 256 256x256; png 512 256x256@2x; png 512 512x512
iconutil -c icns -o "$app/Contents/Resources/ri-files.icns" "$set_dir"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Ri Files</string>
  <key>CFBundleDisplayName</key><string>Ri Files</string>
  <key>CFBundleIdentifier</key><string>io.github.omarhawash-ri.ri-files</string>
  <key>CFBundleExecutable</key><string>ri-files</string>
  <key>CFBundleIconFile</key><string>ri-files</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$v</string>
  <key>CFBundleVersion</key><string>$v</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
# signed without an Apple developer identity, so macOS asks before the first launch
codesign --force --deep -s - "$app"

cp LICENSE AI-NOTICE.md THIRD-PARTY.md "$root/"
ln -s /Applications "$root/Applications"
hdiutil create -volname "Ri Files" -srcfolder "$root" -ov -format UDZO "dist/packages/Ri-Files-$v-macos.dmg"
