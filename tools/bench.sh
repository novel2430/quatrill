#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source tools/lib/cargo.sh
# Run one benchmark inside the currently active graphical session.
backend=${1:-auto}
fps=${2:-144}
seconds=${3:-30}
mode=${4:-vsync}
case "$backend" in auto|wayland|x11) ;; *) echo 'backend: auto|wayland|x11' >&2; exit 2;; esac
case "$mode" in vsync|no-vsync|idle) ;; *) echo 'mode: vsync|no-vsync|idle' >&2; exit 2;; esac
out="benchmark-output/renderer-${backend}-${fps}-${mode}-$(date +%Y%m%d-%H%M%S)"
mkdir -p "$out"
# Feature flags can be set by building separately; default is bundled SDL.
cargo build --release --locked -p quatrill-app
bin=$(cargo_release_bin quatrill)
args=(dev capture renderer --fps "$fps" --seconds "$seconds" --output "$out")
if [[ $mode == no-vsync ]]; then args+=(--no-vsync); else args+=(--vsync); fi
[[ $mode != idle ]] || args+=(--idle)
{ uname -a; rustc -Vv; cargo -V; printf 'SDL_VIDEODRIVER=%s\n' "$backend"; ldd "$bin"; } > "$out/build-environment.txt"
if [[ $backend != auto ]]; then export SDL_VIDEO_DRIVER="$backend" SDL_VIDEODRIVER="$backend"; fi
"$bin" "${args[@]}" 2>&1 | tee "$out/run.log"
python3 tools/summarize.py "$out"
printf 'Results: %s\n' "$out"
