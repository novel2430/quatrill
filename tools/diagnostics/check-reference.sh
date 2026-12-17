#!/usr/bin/env bash
# Native Etterna v527 oracle outputs (not a full parser or scoring parity verdict).
set -euo pipefail
repo=$(cd "$(dirname "$0")/../.." && pwd)
usage(){ echo "Usage: $0 msd ROWS.tsv [ETTERNA_ROOT] | ssr [ETTERNA_ROOT] | aggregate [ETTERNA_ROOT]" >&2; exit 2; }
case "${1:-}" in
    msd)
        [[ $# == 2 || $# == 3 ]] || usage
        rows=$(realpath -- "$2"); root=$(realpath -- "${3:-$repo/references/etterna}")
        cd "$repo"; exec tools/lib/etterna-msd-reference.sh "$rows" "$root";;
    ssr|aggregate)
        [[ $# == 1 || $# == 2 ]] || usage
        root=$(realpath -- "${2:-$repo/references/etterna}")
        cd "$repo"; exec tools/lib/etterna-ssr-reference.sh "$root" "$1";;
    *) usage;;
esac
