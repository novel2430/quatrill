#!/usr/bin/env bash
# Bounded headless regression; no GUI, no 30-minute benchmark. Run from anywhere.
# Usage: tools/check-charts.sh SONGS_ROOT [MAX_FILES=500]
set -euo pipefail
root=$(realpath "${1:?Usage: $0 SONGS_ROOT [MAX_FILES]}")
limit=${2:-500}
[[ -d $root && $limit =~ ^[1-9][0-9]*$ ]] || { echo 'invalid songs directory or file limit' >&2; exit 2; }
cd "$(dirname "$0")/.."
out="benchmark-output/chart-check-$(date +%Y%m%d-%H%M%S)-$$"
mkdir -p "$out"
{ uname -a; rustc -V; cargo -V; git rev-parse HEAD; git status --short; } > "$out/environment.txt"
failed=0
run() {
    local label=$1; shift
    local code=0
    "$@" > "$out/$label.tsv" 2> "$out/$label.log" || code=$?
    printf '%s\t%s\n' "$label" "$code" | tee -a "$out/status.tsv"
    if ((code != 0)); then failed=1; fi
}
printf 'test\texit_code\n' > "$out/status.tsv"
run build cargo build --release --locked -p quatrill-content --bin chartcheck
# Never accidentally use a stale binary after a failed build.
if [[ $(tail -n1 "$out/status.tsv" | cut -f2) == 0 ]]; then
    target=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
    bin="$target/release/chartcheck"
    run scan "$bin" scan "$root" "$limit"
    run scan-msd "$bin" scan-msd "$root" "$limit"
    run auto-1x "$bin" scan-auto "$root" "$limit" 1.0
    run auto-08x "$bin" scan-auto "$root" "$limit" 0.8
    run auto-15x "$bin" scan-auto "$root" "$limit" 1.5
else
    echo 'Skipping chart checks: release build failed.' >&2
fi
printf 'Results: %s\n' "$out"
exit "$failed"
