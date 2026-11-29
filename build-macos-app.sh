#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
if [[ "$(uname -s)" != Darwin ]]; then
  echo "Build the macOS app on macOS." >&2
  exit 1
fi
profile="${1:-release}"
case "$profile" in
  release) cargo build --locked --release; ;;
  debug) cargo build --locked; ;;
  *) echo "Usage: $0 [release|debug]" >&2; exit 1 ;;
esac
# Keep generated bundles together with Cargo's other build artifacts.
app="target/$profile/Tickers.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "target/$profile/tickers" "$app/Contents/MacOS/Tickers"
cp licenses/GPUI-Apache-2.0.txt "$app/Contents/Resources/"
iconset="target/$profile/Tickers.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" assets/tickers-macos.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" assets/tickers-macos.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Tickers.icns"
version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>com.belenko.tickers</string>
  <key>CFBundleName</key><string>Tickers</string>
  <key>CFBundleDisplayName</key><string>Tickers</string>
  <key>CFBundleExecutable</key><string>Tickers</string>
  <key>CFBundleIconFile</key><string>Tickers.icns</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSRequiresAquaSystemAppearance</key><false/>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
echo "Built $app (locally signed; distribution requires signing and notarization)."
