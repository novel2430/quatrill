#!/usr/bin/env bash
# Unified Linux performance measurements (no manual play).
set -euo pipefail
cd "$(dirname "$0")/.."
exec python3 -B tools/lib/benchmark.py "$@"
