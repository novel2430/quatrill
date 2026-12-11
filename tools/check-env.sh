#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
for tool in rustc cargo cc c++ cmake pkg-config; do command -v "$tool" >/dev/null || { echo "Missing: $tool" >&2; exit 1; }; done
rustc -Vv
cargo -V
cmake --version | head -n 1
printf 'SDL3 (system): '; pkg-config --modversion sdl3 || true
printf 'Session=%s DISPLAY=%s WAYLAND_DISPLAY=%s\n' "${XDG_SESSION_TYPE:-}" "${DISPLAY:-}" "${WAYLAND_DISPLAY:-}"
