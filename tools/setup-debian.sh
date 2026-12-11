#!/usr/bin/env bash
set -euo pipefail
# Debian 13 / trixie. No automatic installation of rustup or privileged network scripts.
sudo apt update
sudo apt install -y build-essential cmake ninja-build pkg-config git curl ca-certificates unzip python3 \
  libsdl3-dev libwayland-dev wayland-protocols libxkbcommon-dev \
  libx11-dev libxext-dev libxcursor-dev libxi-dev libxfixes-dev libxrandr-dev libxss-dev \
  libgl-dev libegl-dev libgles-dev libdrm-dev libgbm-dev libudev-dev libvulkan-dev \
  libasound2-dev libpulse-dev libpipewire-0.3-dev ffmpeg libclang-dev clang
printf '\nInstall/update Rust via https://rustup.rs/ if cargo is missing. Then run tools/check-env.sh.\n'
