#!/usr/bin/env bash
# R6 integration checks: no game launch, no personal data changes.
set -euo pipefail
if [[ $# != 1 ]]; then
    echo "Usage: $0 NEW_OUTPUT_DIR" >&2; exit 2
fi
out=$(realpath -m -- "$1")
[[ ! -e "$out" ]] || { echo 'Choose a new output directory' >&2; exit 2; }
cd "$(dirname "$0")/.."
mkdir -p -- "$out"
stage=environment
trap 'rc=$?; if (( rc != 0 )); then printf "FAILED: %s (exit %s)\n" "$stage" "$rc" > "$out/status.txt"; fi' EXIT
{ rustc --version; cargo --version; uname -sm; } 2>&1 | tee "$out/environment.txt"
stage=workspace
cargo test --locked --workspace 2>&1 | tee "$out/workspace-tests.log"
stage=release
cargo build --locked --release -p quatrill-app 2>&1 | tee "$out/release-build.log"
printf 'PASS: automated tests and release build only; manual acceptance and performance capture are separate.\n' | tee "$out/status.txt"
