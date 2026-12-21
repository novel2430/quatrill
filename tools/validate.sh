#!/usr/bin/env bash
# Correctness gate, not a performance benchmark.
set -euo pipefail
cd "$(dirname "$0")/.."
if command -v cygpath >/dev/null && command -v python >/dev/null; then
    export QUATRILL_CI_BASH
    QUATRILL_CI_BASH=$(cygpath -w /usr/bin/bash.exe)
    exec python -B tools/lib/validate.py "$@"
fi
exec python3 -B tools/lib/validate.py "$@"
