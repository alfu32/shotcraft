#!/usr/bin/env bash
set -euo pipefail
if [[ $# != 2 ]]; then echo 'usage: package.sh VERSION TARGET' >&2; exit 2; fi
release_version=$1
release_target=$2
release_root=$(cd "$(dirname "$0")/../.." && pwd)
release_assets="$release_root/target/release-assets"
release_name="shotcraft-$release_version-$release_target"
release_stage="$release_root/target/macos-package-$release_target"
# All stage paths are fixed beneath target; never remove a user-supplied path.
rm -rf "$release_stage"
mkdir -p "$release_stage/input" "$release_stage/disk"
ditto -x -k "$release_assets/$release_name.zip" "$release_stage/input"
release_app="$release_stage/disk/Shotcraft.app"
mkdir -p "$release_app/Contents/MacOS" "$release_app/Contents/Resources"
cp -R "$release_stage/input/$release_name/." "$release_app/Contents/Resources/"
mv "$release_app/Contents/Resources/shotcraft" "$release_app/Contents/MacOS/shotcraft"
chmod +x "$release_app/Contents/MacOS/shotcraft"
cat > "$release_app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>org.shotcraft.desktop</string>
<key>CFBundleName</key><string>Shotcraft</string>
<key>CFBundleDisplayName</key><string>Shotcraft</string>
<key>CFBundleExecutable</key><string>shotcraft</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$release_version</string>
<key>CFBundleVersion</key><string>$release_version</string>
<key>CFBundleIconFile</key><string>shotcraft.icns</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSScreenCaptureUsageDescription</key><string>Shotcraft captures your screen so you can annotate the picture.</string>
</dict></plist>
PLIST
mkdir -p "$release_stage/shotcraft.iconset"
for release_size in 16 32 128 256 512; do
  sips -z "$release_size" "$release_size" "$release_root/packaging/shotcraft.png" --out "$release_stage/shotcraft.iconset/icon_${release_size}x${release_size}.png" >/dev/null
  release_double=$((release_size * 2))
  sips -z "$release_double" "$release_double" "$release_root/packaging/shotcraft.png" --out "$release_stage/shotcraft.iconset/icon_${release_size}x${release_size}@2x.png" >/dev/null
done
iconutil --convert icns "$release_stage/shotcraft.iconset" --output "$release_app/Contents/Resources/shotcraft.icns"
# Ad-hoc signatures make the ARM executable structurally valid; no identity/notarization secrets.
codesign --force --deep --sign - "$release_app"
codesign --verify --deep --strict "$release_app"
ln -s /Applications "$release_stage/disk/Applications"
release_dmg="$release_assets/shotcraft-$release_version-macos-${release_target%%-*}.dmg"
hdiutil create -volname "Shotcraft $release_version" -srcfolder "$release_stage/disk" -format UDZO -ov "$release_dmg"
hdiutil verify "$release_dmg"
(cd "$release_assets" && shasum -a 256 "$(basename "$release_dmg")" > "$(basename "$release_dmg").sha256")
