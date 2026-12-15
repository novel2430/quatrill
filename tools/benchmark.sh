#!/usr/bin/env bash
# R06-R3: unified Linux performance measurements (no manual play).
set -euo pipefail
cd "$(dirname "$0")/.."
exec python3 -B tools/lib/benchmark.py "$@"
