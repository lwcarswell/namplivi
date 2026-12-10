#!/usr/bin/env bash
# macOS: assembles Namplivi.app from the application cargo built and the engine
# scripts/build_engine.sh built, into target/<profile>/Namplivi.app. The engine goes beside the
# executable, in Contents/MacOS, where the application looks for it as on Windows.
# Usage: bundle_macos.sh [debug | release], debug by default. Signed ad hoc: enough to run on this
# Mac; scripts/sign_macos.sh signs a release for others with a Developer ID and notarises it.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
profile="${1:-debug}"
app="target/$profile/Namplivi.app"
engine="build/cmake/Release/libNampliviEngine.dylib"
[ -f "target/$profile/namplivi" ] || { echo "target/$profile/namplivi missing: cargo build first" >&2; exit 1; }
[ -f "$engine" ] || { echo "$engine missing: run scripts/build_engine.sh first" >&2; exit 1; }
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/$profile/namplivi" "$app/Contents/MacOS/namplivi"
cp "$engine" "$app/Contents/MacOS/"
# The licence texts the About window names, in the bundle's resources. The Mac's list is
# THIRD-PARTY-LICENSES-macOS.txt in the clone, shipped under the name the About window gives.
cp LICENSE "$app/Contents/Resources/LICENSE"
cp THIRD-PARTY-LICENSES-macOS.txt "$app/Contents/Resources/THIRD-PARTY-LICENSES.txt"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Namplivi</string>
  <key>CFBundleDisplayName</key><string>Namplivi</string>
  <key>CFBundleIdentifier</key><string>com.namplivi.app</string>
  <key>CFBundleExecutable</key><string>namplivi</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Namplivi plays your guitar through its chain: it needs the audio input.</string>
  <key>CFBundleDocumentTypes</key>
  <array><dict>
    <key>CFBundleTypeName</key><string>Namplivi chain</string>
    <key>CFBundleTypeRole</key><string>Editor</string>
    <key>CFBundleTypeExtensions</key><array><string>namplivi</string></array>
  </dict></array>
</dict>
</plist>
PLIST
codesign --force --sign - "$app/Contents/MacOS/libNampliviEngine.dylib"
codesign --force --sign - "$app"
echo "$app"
