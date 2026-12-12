#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if (( $# < 1 )); then echo "Usage: $0 SONGS_ROOT [SONGS_ROOT ...]" >&2; exit 1; fi
# Separate throwaway database; never writes inside the user's song directories.
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
out="${QUATRILL_R01_OUTPUT:-$PWD/benchmark-output/p2-r01}"
mkdir -p "$out"
cargo test -p quatrill-content --locked 2>&1 | tee "$out/tests.log"
cargo build --release -p quatrill-content --bin librarycheck --locked
bin=target/release/librarycheck
"$bin" --db "$work/library.db" scan "$@" | tee "$out/cold.tsv"
"$bin" --db "$work/library.db" scan | tee "$out/warm.tsv"
"$bin" --db "$work/library.db" list | tee "$out/charts.tsv" >/dev/null
"$bin" --db "$work/library.db" errors | tee "$out/errors.tsv" >/dev/null
python3 - "$out" <<'PY'
import csv, pathlib, sys
p=pathlib.Path(sys.argv[1])
def report(name):
    with (p/name).open() as f: return next(csv.DictReader(f, delimiter='\t'))
a,b=report('cold.tsv'),report('warm.tsv')
assert int(a['files_seen'])>0, 'No simfiles found'
assert int(a['charts_compiled'])>0, 'No 4K charts compiled'
assert a['files_seen']==b['files_seen'], 'Library changed during check'
assert b['files_reused']==b['files_seen'], 'Warm scan did not reuse every file'
assert int(b['files_parsed'])==int(b['msd_calculated'])==int(b['charts_compiled'])==0
print('R01 real-library warm cache PASS; inspect errors.tsv for per-chart diagnostics')
print('Cold:',a['elapsed_ms'],'ms; warm:',b['elapsed_ms'],'ms')
PY
