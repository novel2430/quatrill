#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p benchmark-output/p2-r02
out=benchmark-output/p2-r02
# First check resolves R02 dependencies; subsequent steps must use that lockfile.
cargo check --workspace --all-targets 2>&1 | tee "$out/check.log"
cargo test --workspace --locked 2>&1 | tee "$out/tests.log"
cargo build --release -p quatrill-app --locked 2>&1 | tee "$out/build.log"
target/release/quatrill --help | tee "$out/help.txt"
if command -v ffmpeg >/dev/null; then
  cargo test -p quatrill-media --locked ffmpeg_fixture -- --ignored 2>&1 | tee "$out/ffmpeg.log"
fi
printf '\nBuild/test stage complete. Run GUI acceptance separately:\n'
printf '  target/release/quatrill --songs %q\n' "${1:-$HOME/Games/etterna/Songs}"
printf '  See reports/P2/R02/report.md for interactive checks.\n'
