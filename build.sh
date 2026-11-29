#!/usr/bin/env bash
# Builds Tickers for the current platform:
#   macOS: target/<profile>/Tickers.app
#   Linux: target/<profile>/tickers, plus a .deb in target/debian for release
#          builds when cargo-deb is installed.
set -euo pipefail
cd "$(dirname "$0")"

usage() { echo "Usage: $0 [release|debug]" >&2; exit 1; }
(( $# <= 1 )) || usage
profile="${1:-release}"
case "$profile" in
  release) cargo_flags=(--locked --release) ;;
  debug) cargo_flags=(--locked) ;;
  *) usage ;;
esac

build_macos_app() {
  # Keep generated bundles together with Cargo's other build artifacts.
  local app="target/$profile/Tickers.app"
  local iconset="target/$profile/Tickers.iconset"
  rm -rf "$app" "$iconset"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$iconset"
  cp "target/$profile/tickers" "$app/Contents/MacOS/Tickers"
  cp licenses/GPUI-Apache-2.0.txt "$app/Contents/Resources/"

  local size double
  for size in 16 32 128 256 512; do
    double=$((size * 2))
    sips -z "$size" "$size" assets/tickers-macos.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
    sips -z "$double" "$double" assets/tickers-macos.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
  done
  iconutil -c icns "$iconset" -o "$app/Contents/Resources/Tickers.icns"

  local version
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
}

build_linux() {
  echo "Built target/$profile/tickers."
  if [[ "$profile" != release ]]; then
    return
  fi
  # The Debian package's assets reference target/release/tickers.
  if command -v cargo-deb >/dev/null 2>&1; then
    cargo deb -p tickers --no-build
    echo "Built Debian package in target/debian (install with ./reinstall-deb.sh)."
  else
    echo "Skipping the Debian package; install cargo-deb to build it: cargo install cargo-deb"
  fi
}

case "$(uname -s)" in
  Darwin)
    cargo build "${cargo_flags[@]}"
    build_macos_app
    ;;
  Linux)
    cargo build "${cargo_flags[@]}"
    build_linux
    ;;
  *)
    echo "Unsupported platform: $(uname -s). Tickers builds on Linux and macOS." >&2
    exit 1
    ;;
esac
