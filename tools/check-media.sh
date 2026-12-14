#!/usr/bin/env bash
# Opt-in FFmpeg integration fixtures; ordinary media tests are in check.sh.
set -euo pipefail
if [[ $# -gt 1 ]]; then echo "Usage: $0 [NEW_OUTPUT_DIR]" >&2; exit 2; fi
cd "$(dirname "$0")/.."
out=$(realpath -m -- "${1:-benchmark-output/media-check-$(date +%Y%m%d-%H%M%S)-$$}")
mkdir -p -- "$(dirname "$out")"
mkdir -- "$out" || { echo 'Choose a new output directory' >&2; exit 2; }
stage=ffmpeg
trap 'rc=$?; if (( rc != 0 )); then printf "FAILED: %s (exit %s)\n" "$stage" "$rc" > "$out/status.txt"; fi' EXIT
command -v ffmpeg >/dev/null || { echo 'FFmpeg is required' >&2; exit 1; }
ffmpeg -version > "$out/environment.txt"
stage=fixtures
cargo test --locked -p quatrill-media ffmpeg_fixture -- --ignored --color never 2>&1 | tee "$out/ffmpeg.log"
# A mistyped filter must not count as successful integration coverage.
grep -Eq '^test source::tests::ffmpeg_fixture +\.\.\. ok$' "$out/ffmpeg.log"
grep -Eq '^test frame::tests::ffmpeg_fixture_rgba +\.\.\. ok$' "$out/ffmpeg.log"
printf 'PASS: opt-in FFmpeg fixtures. No audio device or GUI required.\n' | tee "$out/status.txt"
