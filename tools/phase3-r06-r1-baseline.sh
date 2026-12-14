#!/usr/bin/env bash
# Short R06-R1 baseline / comparison capture; no personal data or manual play.
# The optional capture uses the existing capture CLI/summarizers, not a new benchmark engine.
set -euo pipefail
if [[ $# -gt 2 || ( $# == 2 && $2 != --capture ) ]]; then
    echo "Usage: $0 [NEW_OUTPUT_DIR] [--capture]" >&2; exit 2
fi
cd "$(dirname "$0")/.."
out=$(realpath -m -- "${1:-benchmark-output/r06-r1-baseline-$(date +%Y%m%d-%H%M%S)-$$}")
[[ ! -e "$out" ]] || { echo 'Choose a new output directory' >&2; exit 2; }
mkdir -p -- "$out"
stage=setup
trap 'rc=$?; if (( rc != 0 )); then printf "FAIL: %s (exit %s)\n" "$stage" "$rc" > "$out/status.txt"; fi' EXIT
# Keep Quatrill data isolated but retain the real graphical/audio session and Cargo home.
export XDG_CONFIG_HOME="$out/isolated/config" XDG_DATA_HOME="$out/isolated/data" XDG_CACHE_HOME="$out/isolated/cache"
mkdir -p "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_CACHE_HOME"
unset QUATRILL_FEEDBACK_MODE QUATRILL_DEBUG_RESULTS QUATRILL_UI_LEGACY_BLEND
{
    printf 'source_head='; git rev-parse HEAD
    printf 'expected_r05=829ad3faf3f1c0264109828e28538639d3e84941\n'
    git status --short
    printf 'session=%s\nSDL_VIDEO_DRIVER=%s\nSDL_VIDEODRIVER=%s\n' "${XDG_SESSION_TYPE:-}" "${SDL_VIDEO_DRIVER:-}" "${SDL_VIDEODRIVER:-}"
    uname -sm
    command -v rustc && rustc -Vv || :
    command -v cargo && cargo -V || :
    command -v ffmpeg && ffmpeg -version | sed -n '1p' || :
    printf 'RUSTFLAGS=%s\nCARGO_ENCODED_RUSTFLAGS=%q\nCARGO_TARGET_DIR=%s\n' "${RUSTFLAGS:-}" "${CARGO_ENCODED_RUSTFLAGS:-}" "${CARGO_TARGET_DIR:-}"
    sha256sum Cargo.lock
} > "$out/environment.txt"
# Preserve actual tracked diff and untracked file names; no assumption of a clean checkout.
git diff --binary HEAD -- > "$out/source-diff.patch"
git ls-files --others --exclude-standard > "$out/untracked.txt"
stage=toolchain
if ! command -v cargo >/dev/null || ! command -v rustc >/dev/null; then
    printf 'UNVERIFIED: cargo/rustc unavailable; no tests/build/capture executed.\n' | tee "$out/status.txt"
    exit 0
fi
# Reuse R05 automated check. It already runs locked workspace tests and builds release.
stage=workspace
./tools/phase3-r05-r6-check.sh "$out/check"
if [[ ${2:-} != --capture ]]; then
    printf 'PASS: workspace tests and release build; capture NOT RUN (optional --capture).\n' | tee "$out/status.txt"
    exit 0
fi
stage=capture-prerequisites
# Resolve the effective Cargo target directory (including .cargo/config overrides).
target=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
bin="$target/release/quatrill"
[[ -x "$bin" ]]
command -v timeout >/dev/null
command -v ffmpeg >/dev/null
mkdir -p "$out/fixture" "$out/renderer" "$out/gameplay"
# Deterministic 32s chart and audio; no external song assets or profile DB.
python3 - "$out/fixture" <<'PY'
import sys, wave
from pathlib import Path
p=Path(sys.argv[1])
measure='1000\n0100\n0010\n0001'
(p/'baseline.sm').write_text('#TITLE:R06 synthetic baseline;\n#ARTIST:Quatrill;\n#MUSIC:baseline.wav;\n#OFFSET:0;\n#BPMS:0=120;\n#NOTES:\n dance-single:\n baseline:\n Easy:\n 4:\n 0,0,0,0,0:\n'+',\n'.join([measure]*16)+'\n;\n')
with wave.open(str(p/'baseline.wav'),'wb') as w:
    w.setnchannels(2); w.setsampwidth(2); w.setframerate(48000)
    for _ in range(32): w.writeframesraw(bytes(48000*4))
(p/'options.toml').write_text('style = "block-flat"\nbackground_brightness = 0.0\nbackground_video = false\nhit_volume = 0.0\n')
PY
printf 'Keep the window focused; do not resize, pause or change OBS/desktop conditions. Two short captures; no key presses needed.\n'
stage=renderer
timeout -k 5s 90s "$bin" --capture "$out/renderer" --seconds 20 --no-vsync --fps 120 2>&1 | tee "$out/renderer/run.log"
python3 tools/summarize.py "$out/renderer" > "$out/renderer/summary.stdout.json"
stage=gameplay
timeout -k 5s 90s "$bin" --simfile "$out/fixture/baseline.sm" --chart 0 --rate 1.0 --autoplay --seconds 20 --capture "$out/gameplay" --capture-options "$out/fixture/options.toml" --no-vsync --fps 120 2>&1 | tee "$out/gameplay/run.log"
python3 tools/summarize.py "$out/gameplay" > "$out/gameplay/summary.stdout.json"
python3 tools/summarize-audio.py "$out/gameplay" > "$out/gameplay/audio-summary.json"
stage=capture-quality
python3 - "$out" <<'PY'
import csv,json,sys
from pathlib import Path
p=Path(sys.argv[1]); problems=[]
for name in ('renderer','gameplay'):
    d=p/name; s=json.loads((d/'summary.json').read_text()); c=dict(line.split('=',1) for line in (d/'capture.txt').read_text().splitlines() if '=' in line)
    with (d/'frames.csv').open() as f: span=max((float(r['elapsed_ms']) for r in csv.DictReader(f)),default=0)
    if s['interval_ms']['n']<60 or span<18000 or c.get('dropped_frames')!='0': problems.append(name+': short/truncated capture')
    if name=='gameplay':
        with (d/'judgments.tsv').open() as f: hits=sum(r['judgment'] in ('W1','W2','W3','W4','W5') for r in csv.DictReader(f,delimiter='\t'))
        a=json.loads((d/'audio-summary.json').read_text())
        if hits<10 or a['duration_s']<15 or a['counters'].get('stream_errors')!=0: problems.append('gameplay: insufficient judgments or audio coverage/errors')
if problems:
    print('\n'.join(problems),file=sys.stderr); sys.exit(1)
# Keep the full JSON/CSV, but show the useful comparison fields in one place.
rows=[]
for name in ('renderer','gameplay'):
    s=json.loads((p/name/'summary.json').read_text())
    for label, key, field in [('interval_p95_ms','interval_ms','p95'),('interval_p99_ms','interval_ms','p99'),('interval_max_ms','interval_ms','max'),('work_mean_ms','work_ms','mean'),('work_p99_ms','work_ms','p99'),('present_p99_ms','present_ms','p99'),('note_render_p99_ms','note_render_ms','p99')]:
        if field in s[key]: rows.append((name,label,s[key][field]))
    rows.extend((name,label,s[key]) for label,key in [('fps','fps_from_valid_intervals'),('warm_frames','frames_after_warmup')])
a=json.loads((p/'gameplay'/'audio-summary.json').read_text())
for label,key,field in [('mapping_p99_ms','mapping_abs_residual_ms','p99'),('continuity_p99_ms','continuity_abs_residual_ms','p99'),('playback_lead_p50_ms','predicted_playback_lead_ms','p50')]:
    if field in a[key]: rows.append(('audio',label,a[key][field]))
rows.extend(('audio',k,v) for k,v in a['counters'].items())
text='scope\tmetric\tvalue\n'+''.join(f'{scope}\t{metric}\t{value:.9g}\n' for scope,metric,value in rows)
(p/'short-summary.tsv').write_text(text)
print(text,end='')
PY
printf 'CAPTURED: tests/build passed; short measurements collected, not performance acceptance.\n' | tee "$out/status.txt"
