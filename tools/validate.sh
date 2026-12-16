#!/usr/bin/env bash
# R06-R4: correctness gate, not a performance benchmark.
set -euo pipefail
cd "$(dirname "$0")/.."
exec python3 -B tools/lib/validate.py "$@"
