# P3-R02 / R1 — Scores browser and page stack

## Scope
- Library remains the root. A small PageStack owns Library / Scores / Settings navigation; push/pop guard the root and avoid duplicate top pages. Settings now returns to its caller. Existing Gameplay/Replay session loop is untouched.
- Records: one row per saved attempt, newest first (played_at DESC, id DESC as deterministic tie-breaker).
- Songs: one row per chart_id, latest attempt determines order; counts span all rates and engine versions. Best is scoped to latest attempt's rate_key and exact engine_version, then accuracy DESC, combo DESC, id ASC.
- Total Records and Charts Played only, no aggregate PB count. Search is fuzzy over stored title, artist and difficulty, with chronological ordering preserved. Each tab retains query, selection and its own egui scroll state. Dates are local time.
- History is a lightweight snapshot refreshed on entry or explicit Reload scores. No per-frame SQL and no replay/setting payload columns selected. Both lists use virtualized rows. Historical rows remain visible even if charts are missing.
- Theme semantic colors, clipped title cells and compact metrics. Library preview stops when navigating away; returning restores normal preview behavior. Existing settings/score database schema unchanged.

## R2 boundary
Record/Chart row selection is local in this round. Chart History, Recorded Results, direct Watch Replay buttons, Library View history / Replay PB changes, and session-origin navigation are R2 work. Stack currently exposes push/pop; replace/reset can be introduced with actual session transitions rather than unused APIs. No destructive operations. No new dependencies.

## Verification
- Added Rust tests for root protection, duplicate push, back chain; history ordering, same-title distinct charts, mixed rates/versions and PB tie-breaking; fuzzy search and responsive column geometry.
- Executed actual SQL against SQLite in memory with empty and populated schema v2; denied reads of payload columns with SQLite authorizer. Independent SQL oracle verified fixture chronology and scoped PB. This is not execution of the Rust implementation.
- Git patch checks and clean-baseline reconstruction. Rust toolchain absent in development container: cargo test/build and real SDL/egui UI validation pending.

## Manual checks
1. `cargo test --locked -p quatrill-app`; `cargo run --release -p quatrill-app`.
2. Enter Scores from Library. Confirm totals, chronology, separate records of the same chart; Songs collapses only equal chart IDs and uses the latest play for ordering.
3. Search in each tab, scroll, select, switch tabs; go to Settings then Back; return to Library and reopen Scores. Verify query and scroll preservation, theme changes, no continuing preview audio outside Library.
4. Play a new score in Library, reopen Scores; check new record, counts, latest and best. Check a score at another rate. Verify existing Replay and Settings flows.
5. Resize window and check columns/headers, long song titles, and all eight QDS themes. Empty score store should show a useful empty state.
