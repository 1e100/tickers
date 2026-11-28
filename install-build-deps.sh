#!/usr/bin/env bash
set -euo pipefail

sudo_cmd=()
if (( EUID != 0 )); then sudo_cmd=(sudo); fi
"${sudo_cmd[@]}" apt-get update
"${sudo_cmd[@]}" apt-get install -y \
  build-essential pkg-config cmake perl libclang-dev libcairo2-dev \
  libfontconfig1-dev libfreetype-dev libwayland-dev libxcb1-dev \
  libxkbcommon-dev libxkbcommon-x11-dev libssl-dev libzstd-dev \
  libvulkan1 mesa-vulkan-drivers ca-certificates dpkg-dev
