#!/usr/bin/env bash
# Correctness gate, not a performance benchmark.
set -euo pipefail
cd "$(dirname "$0")/.."
exec python3 -B tools/lib/validate.py "$@"
