#!/usr/bin/env bash
# Headless correctness check. No game launch or benchmark.
set -euo pipefail
if [[ $# -gt 1 ]]; then echo "Usage: $0 [NEW_OUTPUT_DIR]" >&2; exit 2; fi
cd "$(dirname "$0")/.."
source tools/lib/cargo.sh
out=$(realpath -m -- "${1:-benchmark-output/check-$(date +%Y%m%d-%H%M%S)-$$}")
mkdir -p -- "$(dirname "$out")"
mkdir -- "$out" || { echo 'Choose a new output directory' >&2; exit 2; }
stage=environment
trap 'rc=$?; if (( rc != 0 )); then printf "FAILED: %s (exit %s)\n" "$stage" "$rc" > "$out/status.txt"; fi' EXIT
export XDG_CONFIG_HOME="$out/isolated/config" XDG_DATA_HOME="$out/isolated/data" XDG_CACHE_HOME="$out/isolated/cache"
mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
{ rustc -Vv; cargo -V; uname -sm; git rev-parse HEAD; git status --short; sha256sum Cargo.lock; } 2>&1 | tee "$out/environment.txt"
stage=workspace
cargo test --locked --workspace 2>&1 | tee "$out/workspace-tests.log"
stage=release
cargo build --locked --release -p quatrill-app 2>&1 | tee "$out/release-build.log"
stage=cli-help
bin=$(cargo_release_bin quatrill)
"$bin" --help | tee "$out/help.txt"
bash tools/check-cli.sh "$bin" "$out"
printf 'PASS: workspace tests, application release build and headless CLI checks; no GUI or performance capture.\n' | tee "$out/status.txt"
