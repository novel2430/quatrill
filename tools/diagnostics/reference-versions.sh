#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
mkdir -p references
{
  for p in references/*; do
    [[ -d "$p" ]] || continue
    if git -C "$p" rev-parse --is-inside-work-tree >/dev/null 2>&1 && [[ "$(git -C "$p" rev-parse --show-toplevel)" == "$(cd "$p" && pwd -P)" ]]; then
      printf '%s %s %s\n' "${p##*/}" "$(git -C "$p" rev-parse HEAD)" "$(git -C "$p" remote get-url origin 2>/dev/null || echo local)"
    fi
  done
} > references/versions.lock
cat references/versions.lock
