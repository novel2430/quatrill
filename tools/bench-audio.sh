#!/usr/bin/env bash
set -euo pipefail
# Usage: bench-audio.sh [default|128|256|512] [seconds] [optional audio file]
cd "$(dirname "$0")/.."
buffer=${1:-default}; seconds=${2:-30}
if [[ $buffer != default && ! $buffer =~ ^[0-9]+$ ]]; then echo "invalid buffer" >&2; exit 2; fi
out="benchmark-output/audio-${buffer}-$(date +%Y%m%d-%H%M%S)-$$"
mkdir -p "$out"
args=(--audio --seconds "$seconds" --capture "$out" --fps 144 --no-vsync)
if [[ $buffer != default ]]; then args+=(--buffer "$buffer"); fi
if [[ $# -ge 3 ]]; then args+=(--music "$3"); fi
{ uname -a; rustc -V; cargo -V; ffmpeg -version | sed -n '1p'; git rev-parse HEAD; } > "$out/build-environment.txt"
cargo build --release --locked -p quatrill-app 2>&1 | tee "$out/build.log"
./target/release/quatrill "${args[@]}" 2>&1 | tee "$out/run.log"
python3 tools/summarize-audio.py "$out" | tee "$out/audio-summary.json"
echo "Results: $out"
