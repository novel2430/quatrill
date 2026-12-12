#!/usr/bin/env bash
# Automated regression only; no application launch or changes to personal scores/config.
set -euo pipefail
if [[ $# != 1 ]]; then
    echo "Usage: $0 NEW_OUTPUT_DIR" >&2; exit 2
fi
out=$(realpath -m -- "$1")
[[ ! -e "$out" ]] || { echo 'Choose a new output directory' >&2; exit 2; }
cd "$(dirname "$0")/.."
mkdir -p -- "$out"
{ rustc --version; cargo --version; uname -sm; } > "$out/environment.txt"
cargo test --locked --workspace 2>&1 | tee "$out/workspace-tests.log"
cargo build --locked --release -p quatrill-app 2>&1 | tee "$out/release-build.log"
printf 'Automated regression passed. See reports/P3/R03/round4.md for manual acceptance.\n' | tee "$out/status.txt"
