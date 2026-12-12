#!/usr/bin/env bash
# No game data is modified; the optional storage audit opens the score DB read-only.
set -euo pipefail
if [[ $# -lt 1 || $# -gt 2 ]]; then
    echo "Usage: $0 NEW_OUTPUT_DIR [SCORES_DB]" >&2; exit 2
fi
out=$(realpath -m -- "$1")
[[ ! -e "$out" ]] || { echo 'Choose a new output directory' >&2; exit 2; }
db=(); if [[ $# == 2 ]]; then db=(--db "$(realpath -- "$2")"); fi
cd "$(dirname "$0")/.."
mkdir -p -- "$out"
{ rustc --version; cargo --version; uname -sm; } > "$out/environment.txt"
cargo test --locked -p quatrill-core 2>&1 | tee "$out/core-tests.log"
cargo test --locked -p quatrill-app 2>&1 | tee "$out/app-tests.log"
cargo test --locked --release -p quatrill-app replay::tests::journal_benchmark -- --ignored --nocapture --test-threads=1 2>&1 | tee "$out/journal-benchmark.log"
python3 tools/replay-audit.py "${db[@]}" | tee "$out/storage-before.json"
printf '\nRun manual tests with QUATRILL_REPLAY_DIAGNOSTICS=1; capture terminal output, then rerun replay-audit.py.\n'
