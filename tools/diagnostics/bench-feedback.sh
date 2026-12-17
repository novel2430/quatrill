#!/usr/bin/env bash
# Same chart and fixed direct-CLI defaults in all four modes. No library writes.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
if [[ $# -lt 4 || $# -gt 5 ]]; then
    echo "Usage: $0 SIMFILE CHART_INDEX RATE NEW_OUTPUT_DIR [manual|auto]" >&2
    exit 2
fi
simfile=$(realpath -- "$1"); chart=$2; rate=$3; out=$(realpath -m -- "$4"); kind=${5:-manual}
[[ -f "$simfile" ]] || { echo 'Missing simfile' >&2; exit 2; }
[[ "$chart" =~ ^[0-9]+$ ]] || { echo 'Invalid chart index' >&2; exit 2; }
[[ "$kind" == manual || "$kind" == auto ]] || { echo 'Use manual or auto' >&2; exit 2; }
song_dir=$(dirname -- "$simfile")
[[ "$out" != "$song_dir" && "$out" != "$song_dir/"* ]] || { echo 'Output must be outside the song directory' >&2; exit 2; }
[[ ! -e "$out" ]] || { echo 'Choose a new output directory' >&2; exit 2; }
mkdir -p -- "$out"
cd "$repo"
source tools/lib/cargo.sh
# Build once, so every mode runs the identical binary.
cargo build --release --locked -p quatrill-app
bin=$(cargo_release_bin quatrill)
export XDG_CONFIG_HOME="$out/isolated/config" XDG_DATA_HOME="$out/isolated/data" XDG_CACHE_HOME="$out/isolated/cache" XDG_STATE_HOME="$out/isolated/state"
mkdir -p -- "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$XDG_STATE_HOME"
args=(dev capture gameplay "$simfile" --chart "$chart" --rate "$rate" --buffer 128 --exit-on-complete)
if [[ "$kind" == auto ]]; then args+=(--autoplay); fi
printf 'simfile=%s\nchart=%s\nrate=%s\nkind=%s\n' "$simfile" "$chart" "$rate" "$kind" > "$out/session.txt"
for mode in H0 H1 H2 H3; do
    mkdir -- "$out/$mode"
    if [[ "$kind" == manual ]]; then
        printf '\n%s: press Enter here to start; play the entire chart without retrying or resizing.\n' "$mode"
        read -r
    fi
    QUATRILL_FEEDBACK_MODE="$mode" "$bin" "${args[@]}" --output "$out/$mode" | tee "$out/$mode/run.log"
    grep -qx 'complete=true' "$out/$mode/judgment-summary.txt" || { echo "$mode incomplete; comparison stopped" >&2; exit 1; }
    python3 tools/lib/summarize.py "$out/$mode" > /dev/null
    python3 tools/lib/summarize-audio.py "$out/$mode" > "$out/$mode/audio-summary.json"
done
python3 - "$out" "$kind" <<'PY'
import json, sys
from pathlib import Path
out=Path(sys.argv[1]); kind=sys.argv[2]; modes=['H0','H1','H2','H3']
def kv(path):
    return dict(line.split('=',1) for line in path.read_text().splitlines() if '=' in line)
rows=[]
for mode in modes:
    d=out/mode
    f=json.loads((d/'summary.json').read_text()); a=json.loads((d/'audio-summary.json').read_text()); j=kv(d/'judgment-summary.txt')
    rows.append(dict(mode=mode,frame_p95_ms=f['interval_ms'].get('p95'),frame_p99_ms=f['interval_ms'].get('p99'),work_p95_ms=f['work_ms'].get('p95'),audio=a['counters'],score=j,capture=kv(d/'capture.txt'),settings=kv(d/'feedback-settings.txt')))
# Autoplay only: compare score and judgment semantics, not hardware timing or human performance.
keys=['counts','points','judged_heads','total_heads','final_accuracy','max_combo','held','dropped','mines_hit','mines_avoided']
score_equal=all(all(r['score'].get(k)==rows[0]['score'].get(k) for k in keys) for r in rows) if kind=='auto' else None
judgments_equal=all((out/m/'judgments.tsv').read_bytes()==(out/'H0'/'judgments.tsv').read_bytes() for m in modes) if kind=='auto' else None
summary=dict(kind=kind,autoplay_score_equal=score_equal,autoplay_judgments_equal=judgments_equal,runs=rows,note='Frame/audio counters are software observations, not physical latency. Manual runs need subjective ratings; do not infer effect causality from differing scores.')
(out/'comparison.json').write_text(json.dumps(summary,indent=2)+'\n')
print('mode  frame-p95  frame-p99  work-p95  stream-errors  clipped  score')
for r in rows:
    a=r['audio']; print(r['mode'],r['frame_p95_ms'],r['frame_p99_ms'],r['work_p95_ms'],a.get('stream_errors'),a.get('clipped_samples'),r['score']['final_accuracy'],sep='\t')
print('Autoplay score equality:',score_equal,'judgment equality:',judgments_equal)
print('Full report:',out/'comparison.json')
if kind=='auto' and not (score_equal and judgments_equal): sys.exit('Autoplay comparison mismatch; inspect captures.')
PY
