#!/usr/bin/env bash
set -euo pipefail

case "$(uname -s)" in
  Darwin)
    xcode-select -p >/dev/null
    xcrun -sdk macosx metal --version
    echo "Xcode and Metal are available. Install Rust if needed, then run cargo build --locked."
    exit 0
    ;;
  Linux) ;;
  *) echo "Unsupported platform" >&2; exit 1 ;;
esac

sudo_cmd=()
if (( EUID != 0 )); then sudo_cmd=(sudo); fi
"${sudo_cmd[@]}" apt-get update
"${sudo_cmd[@]}" apt-get install -y \
  build-essential pkg-config cmake perl libclang-dev \
  libfontconfig1-dev libfreetype-dev libwayland-dev libxcb1-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libssl-dev libzstd-dev \
  libvulkan1 mesa-vulkan-drivers ca-certificates dpkg-dev
