#!/usr/bin/env bash
set -euo pipefail
# Debian 13 / trixie. No automatic installation of rustup or privileged network scripts.
case "${1:-}" in
  '') sdl_packages=() ;;
  --system-sdl) sdl_packages=(libsdl3-dev) ;;
  --print-packages) sdl_packages=() ;;
  -h|--help) echo "Usage: $0 [--system-sdl | --print-packages]"; exit 0 ;;
  *) echo "Usage: $0 [--system-sdl | --print-packages]" >&2; exit 2 ;;
esac
if (( $# > 1 )); then echo "Usage: $0 [--system-sdl | --print-packages]" >&2; exit 2; fi
packages=(
  build-essential cmake ninja-build pkg-config git curl ca-certificates unzip python3 binutils
  libwayland-dev wayland-protocols libxkbcommon-dev libdecor-0-dev libdbus-1-dev libibus-1.0-dev
  libx11-dev libxext-dev libxcursor-dev libxi-dev libxfixes-dev libxrandr-dev libxss-dev libxtst-dev libxinerama-dev
  libgl-dev libegl-dev libgles-dev libdrm-dev libgbm-dev libudev-dev libvulkan-dev
  libasound2-dev libpulse-dev libpipewire-0.3-dev ffmpeg libclang-dev clang
  "${sdl_packages[@]}"
)
if [[ ${1:-} == --print-packages ]]; then
  printf '%s\n' "${packages[@]}"
  exit 0
fi
sudo apt update
sudo apt install -y "${packages[@]}"
printf '\nInstall Rust via https://rustup.rs/ if cargo is missing. Then run tools/check-env.sh.\n'
if [[ ${1:-} == --system-sdl ]]; then
  printf 'System SDL3: '; pkg-config --modversion sdl3
  printf 'Check the system SDL3 link and runtime compatibility before using it.\n'
fi
