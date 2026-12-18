#!/usr/bin/env bash
# Production autoplay capture; isolated temporary Options, no personal data changes.
set -euo pipefail
if [[ $# -lt 4 || $# -gt 6 ]]; then
    echo "Usage: $0 SIMFILE CHART_INDEX RATE NEW_OUTPUT_DIR [SECONDS=30] [smoke|full]" >&2; exit 2
fi
simfile=$(realpath -- "$1"); chart=$2; rate=$3; out=$(realpath -m -- "$4"); seconds=${5:-30}; suite=${6:-smoke}
[[ -f "$simfile" && "$chart" =~ ^[0-9]+$ ]] || { echo 'Invalid simfile or chart index' >&2; exit 2; }
song_dir=$(dirname -- "$simfile")
[[ "$out" != "$song_dir" && "$out" != "$song_dir/"* ]] || { echo 'Output must be outside the song directory' >&2; exit 2; }
[[ ! -e "$out" ]] || { echo 'Choose a new output directory' >&2; exit 2; }
case "$suite" in smoke|full) ;; *) echo 'suite: smoke|full' >&2; exit 2;; esac
cd "$(dirname "$0")/../.."
source tools/lib/cargo.sh
mkdir -p -- "$out"
stage=build
trap 'rc=$?; if (( rc != 0 )); then printf "FAILED: %s (exit %s)\n" "$stage" "$rc" > "$out/status.txt"; fi' EXIT
cargo build --release --locked -p quatrill-app 2>&1 | tee "$out/build.log"
bin=$(cargo_release_bin quatrill)
export XDG_CONFIG_HOME="$out/isolated/config" XDG_DATA_HOME="$out/isolated/data" XDG_CACHE_HOME="$out/isolated/cache" XDG_STATE_HOME="$out/isolated/state"
mkdir -p -- "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME" "$XDG_STATE_HOME"
{ printf 'simfile=%s\nchart=%s\nrate=%s\nseconds=%s\nsuite=%s\n' "$simfile" "$chart" "$rate" "$seconds" "$suite"; git rev-parse HEAD; git status --short; uname -sm; rustc -Vv; } > "$out/session.txt"
# Do not let debug environment override the per-case settings.
unset QUATRILL_FEEDBACK_MODE QUATRILL_DEBUG_RESULTS
printf 'Keep game focused, do not resize, pause or toggle overlay. Use same OBS condition for all cases.\n'
run_case(){
    local name=$1 style=$2 reverse=$3 intensity=$4 dynamic=$5 hud=$6 pace=${7:-fixed60}
    stage=$name
    local dir="$out/$name"
    mkdir -p -- "$dir"
    cat > "$dir/options.toml" <<TOML
style = "$style"
reverse = $reverse
visual_intensity = $intensity
dynamic_feedback = $dynamic
hud_animation = $hud
background_brightness = 0.0
background_video = false
TOML
    local -a flags
    case "$pace" in
        fixed60) flags=(--no-vsync --fps 60);;
        unlimited) flags=(--no-vsync --fps 0);;
        vsync) flags=(--vsync --fps 0);;
        *) return 2;;
    esac
    printf '\n=== %s ===\n' "$name"
    "$bin" dev capture gameplay "$simfile" --chart "$chart" --rate "$rate" --autoplay --seconds "$seconds" --exit-on-complete --output "$dir" --capture-options "$dir/options.toml" "${flags[@]}" 2>&1 | tee "$dir/run.log"
    python3 tools/lib/summarize.py "$dir" > /dev/null
}
styles=(block-flat circle-flat arrow-flat classic)
if [[ $suite == full ]]; then
    styles=(block-flat block-layered block-outline circle-flat circle-layered circle-outline circle-orbit arrow-flat arrow-layered arrow-outline classic)
fi
for style in "${styles[@]}"; do run_case "$style" "$style" false 1.0 true true; done
# One-factor comparisons with the Circle Flat baseline, not a full factorial.
run_case circle-hud-off circle-flat false 1.0 true false
run_case circle-dynamic-off circle-flat false 1.0 false true
run_case circle-intensity-zero circle-flat false 0.0 true true
run_case circle-reverse circle-flat true 1.0 true true
if [[ $suite == full ]]; then
    run_case circle-reference circle-flat false 0.65 true true
    run_case circle-all-off circle-flat true 0.0 false false
    run_case arrow-reverse arrow-flat true 1.0 true true
    run_case classic-reverse classic true 1.0 true true
    run_case circle-unlimited circle-flat false 1.0 true true unlimited
    run_case circle-vsync circle-flat false 1.0 true true vsync
fi
stage=summary
python3 - "$out" <<'PY'
import csv,json,sys
from pathlib import Path
root=Path(sys.argv[1]); results=[]
for p in sorted(root.glob('*/summary.json')):
    s=json.loads(p.read_text()); interval=s['interval_ms']; render=s['note_render_ms']; work=s['work_ms']
    with (p.parent/'judgments.tsv').open() as f:
        hits=sum(r['judgment'] in ('W1','W2','W3','W4','W5') for r in csv.DictReader(f,delimiter='\t'))
    drops=dict(line.split('=',1) for line in (p.parent/'capture.txt').read_text().splitlines() if '=' in line)
    status='captured' if interval.get('n',0)>=60 and render.get('n',0)>=60 and hits>0 and drops.get('dropped_frames')=='0' else 'insufficient/truncated'
    results.append(dict(case=p.parent.name,status=status,hits=hits,frames=interval.get('n',0),fps=s['fps_from_valid_intervals'],p95_ms=interval.get('p95'),p99_ms=interval.get('p99'),max_ms=interval.get('max'),work_mean_ms=work.get('mean'),note_render_mean_ms=render.get('mean'),note_render_p99_ms=render.get('p99')))
with (root/'summary.csv').open('w',newline='') as f:
    w=csv.DictWriter(f,fieldnames=list(results[0])); w.writeheader(); w.writerows(results)
print((root/'summary.csv').read_text(),end='')
if any(r['status']!='captured' for r in results):
    print('WARNING: Insufficient/truncated cases; do not use for performance conclusions.',file=sys.stderr)
    (root/'status.txt').write_text('INCOMPLETE: insufficient/truncated captures; inspect summary.csv.\n')
else:
    (root/'status.txt').write_text('CAPTURED: measurements only, not a performance acceptance verdict.\n')
PY
printf 'Results: %s\n' "$out"
