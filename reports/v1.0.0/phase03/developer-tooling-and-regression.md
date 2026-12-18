# Developer tooling and regression consolidation

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

## Outcome
Reduce repeated shell builds/tests; preserve distinct core, content, replay, media, lifecycle, UI and persistence contracts. Extract 22 related test modules from 13 App files with stable owning module/test paths; shared test-only note constructor and exclusive RAII temporary-directory fixture. Cleanup is best-effort on drop, not guaranteed on process abort. No new dev/runtime dependencies. Consolidate CLI into task-oriented parser/dispatch/help with migration hints for unsupported legacy root flags (no compatibility parser); see current `docs/CLI.md` for supported syntax. Historic scripts migrated to task names where useful; no mandatory duplicate capture.

Validation suite uses locked builds, Rust/Python tests, CLI, synthetic/real charts/library and explicit ignored FFmpeg fixtures, isolated XDG data and read-only local packs. Required stages report PASS/FAIL/UNVERIFIED; advisory formatting does not override required gate. See `docs/Testing.md` and `docs/Validation_Coverage.md` for current tooling, not old per-patch commands.

## Autoplay correctness follow-up
Earlier real-chart validation identified imperfect synthetic edges in some roll/lift transitions. Candidate plan preserves releases/refreshes and reuses the unchanged judgment engine. For changed charts with judgable rolls/lifts, settle legacy and candidate through full engine; accept only if each note's absolute head error (miss worst) and tail/mine failures are non-worse, with at least one improvement or fewer edges. Otherwise use legacy (e.g. mine risk). No forced judgments, no per-frame planner work; not exhaustive optimal solver. `chartcheck auto-trace` exposes exact calls and judgments; legacy mode diagnostic only. Targeted runner covers 54 historical combinations, missing charts UNVERIFIED. Six core tests and Python trace/fixture tests added. Final gate later measured 5,631 rate/chart cases, all perfect; no independent Etterna equality claim.

## Evidence and limits
Authoring Python tool checks and SQL fixtures do not substitute for Rust. Final required 10/10 gate and 470 Rust tests passed on the RC. Rustfmt advisory failure (missing vendor module and format differences) and residual Clippy warnings were handed to R07; not fixed in this historical report.
