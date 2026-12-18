#!/usr/bin/env bash
# Opt-in replay microbenchmark; never reads or writes personal score data.
set -euo pipefail
if [[ $# -gt 1 ]]; then echo "Usage: $0 [NEW_OUTPUT_DIR]" >&2; exit 2; fi
cd "$(dirname "$0")/../.."
out=$(realpath -m -- "${1:-benchmark-output/replay-$(date +%Y%m%d-%H%M%S)-$$}")
mkdir -p -- "$(dirname "$out")"
mkdir -- "$out" || { echo 'Choose a new output directory' >&2; exit 2; }
{ rustc -Vv; cargo -V; uname -sm; git rev-parse HEAD; } > "$out/environment.txt"
cargo test --locked --release -p quatrill-app replay::tests::journal_benchmark -- --ignored --nocapture --test-threads=1 2>&1 | tee "$out/journal-benchmark.log"
# Reject an accidental zero-match benchmark filter.
grep -q 'REPLAY_BENCH ' "$out/journal-benchmark.log"
