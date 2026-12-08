#!/usr/bin/env bash
# Build target/bundle/Atticus.app: release binary, icon, Info.plist, ad-hoc signature.
# macOS only (uses qlmanage, sips, iconutil, plutil, codesign).
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=target/bundle/Atticus.app
work=target/bundle/work

cargo build --release -p atticus-app

rm -rf "$app" "$work"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$work/Atticus.iconset"
cp target/release/atticus-app "$app/Contents/MacOS/atticus-app"

# Icon: SVG → 1024 px PNG → all iconset sizes → .icns
qlmanage -t -s 1024 -o "$work" assets/icon.svg >/dev/null 2>&1
png="$work/icon.svg.png"
[ -f "$png" ] || { echo "icon render failed" >&2; exit 1; }
for s in 16 32 128 256 512; do
  sips -z $s $s "$png" --out "$work/Atticus.iconset/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) "$png" --out "$work/Atticus.iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$work/Atticus.iconset" -o "$app/Contents/Resources/Atticus.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Atticus</string>
  <key>CFBundleDisplayName</key><string>Atticus</string>
  <key>CFBundleIdentifier</key><string>dev.atticus.app</string>
  <key>CFBundleExecutable</key><string>atticus-app</string>
  <key>CFBundleIconFile</key><string>Atticus</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key>
  <string>Atticus records the measurement microphone (UMIK-1) and the DATS V3 while it plays test sweeps.</string>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist" >/dev/null

# Ad-hoc signature (no Apple developer account needed; Gatekeeper may still ask once).
codesign --force --deep --sign - "$app"
codesign --verify --verbose=1 "$app"
rm -rf "$work"
echo "Built $app ($version)"
