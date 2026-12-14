#!/usr/bin/env bash
# Headless correctness check. No game launch or benchmark.
set -euo pipefail
if [[ $# -gt 1 ]]; then echo "Usage: $0 [NEW_OUTPUT_DIR]" >&2; exit 2; fi
cd "$(dirname "$0")/.."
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
target=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
"$target/release/quatrill" --help | tee "$out/help.txt"
printf 'PASS: workspace tests, application release build and CLI help; no GUI or performance capture.\n' | tee "$out/status.txt"
