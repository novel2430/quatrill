# P3-R04-R2 — Structured Navigation follow-up

Baseline: R04-R2 applied. No new round or dependency. Replaces geometry-scored ordinary navigation with declared row order, retaining logical providers, stable focus, ActionOutcome, editing, and Group Cycle.

## Rules

- Left/right: previous/next enabled target in the same row; no wrap.
- Up/down: first enabled target in the next/previous nonempty row; no wrap, no cross-group movement.
- First/Last: first/last enabled target in row-major order. Half-page remains the existing virtual-list operation.
- PreserveColumn is available for tables; existing logical providers retain that behavior, skipping holes in the requested column.
- Disabled or missing targets reconcile by stable ID first, then nearest legal slot in the same group, then normal group fallback.

## Library rows

- Toolbar: Refresh, Scores, Settings (actual left-to-right; RTL draw registration reversed).
- Filters: [Search, Clear, Sort]; [MSD Range, Min, Max, Rate, Random]. Wrapped controls retain declared logical row membership.
- Details: [Play]; [History, Replay PB]; one row per actual responsive difficulty-tile row; [C-Mod, X-Mod]; [Speed]; [Song Offset, Reset]; [Autoplay]; [Favorite, Preview]. Unavailable controls and empty rows are skipped.
- Notice: Dismiss. Packs/Songs unchanged, including Songs h/l difficulty shortcut.

## Verification

New Rust tests cover ragged rows, empty/disabled rows, boundaries, column preservation, identity reconciliation after reflow, RTL registration, and Library group transitions. Rust compilation/runtime verification is pending (no rustc/cargo in current environment). Patch application and whitespace checks are performed separately.
