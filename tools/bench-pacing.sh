#!/usr/bin/env bash
# Run once per OBS condition; OBS is controlled by the operator, not this script.
set -euo pipefail
if [[ $# -lt 4 || $# -gt 5 ]]; then
    echo "Usage: $0 SIMFILE CHART_INDEX RATE NEW_OUTPUT_DIR [SECONDS=30]" >&2
    exit 2
fi
simfile=$(realpath -- "$1"); chart=$2; rate=$3; out=$(realpath -m -- "$4"); seconds=${5:-30}
[[ -f "$simfile" && "$chart" =~ ^[0-9]+$ ]] || { echo 'Invalid simfile or chart index' >&2; exit 2; }
[[ ! -e "$out" ]] || { echo 'Choose a new output directory' >&2; exit 2; }
cd "$(dirname "$0")/.."
source tools/lib/cargo.sh
cargo build --release -p quatrill-app --locked
bin=$(cargo_release_bin quatrill)
mkdir -p -- "$out"
printf 'simfile=%s\nchart=%s\nrate=%s\nseconds=%s\n' "$simfile" "$chart" "$rate" "$seconds" > "$out/session.txt"
args=(dev capture gameplay "$simfile" --chart "$chart" --rate "$rate" --autoplay --seconds "$seconds" --exit-on-complete)
for mode in vsync fixed60 fixed120 fixed144; do
    case "$mode" in
        vsync) flags=(--vsync --fps 0);;
        fixed60) flags=(--no-vsync --fps 60);;
        fixed120) flags=(--no-vsync --fps 120);;
        fixed144) flags=(--no-vsync --fps 144);;
    esac
    mkdir -p -- "$out/$mode"
    echo "Run $mode: keep game focused, do not toggle overlay or resize."
    "$bin" "${args[@]}" "${flags[@]}" --output "$out/$mode" 2>&1 | tee "$out/$mode/run.log"
    python3 tools/summarize.py "$out/$mode" > /dev/null
done
python3 - "$out" <<'PY'
import json,sys
from pathlib import Path
root=Path(sys.argv[1])
print('mode       FPS      P95 ms   P99 ms   MAX ms')
for mode in ('vsync','fixed60','fixed120','fixed144'):
    s=json.loads((root/mode/'summary.json').read_text())
    d=s['interval_ms']; fps=s['fps_from_valid_intervals']
    if fps is None:
        print(f'{mode:10} no continuous samples'); continue
    print(f'{mode:10} {fps:7.2f}  {d["p95"]:7.3f}  {d["p99"]:7.3f}  {d["max"]:7.3f}')
PY
