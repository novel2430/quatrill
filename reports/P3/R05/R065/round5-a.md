# R6.5-r5-A — Timing Analytics

## Scope
Baseline: quatrill-current(5) + r4-A, B, C and comparison-spacing. No UI or gameplay changes. No new dependencies. No Progression engine yet.

- Reuse strict chart/judgment alignment and cached chart geometry from r4-B. All compatible complete saved scores are eligible, not just PBs. Invalid records are rejected, missing geometry remains pending. Include each judgable head once (tap, hold, roll and lift), even without a pattern. Exclude mine and tail events from timing and head-only Wife3. Misses affect counts and head accuracy but have no offset.
- Global, four lane, two derived lane-pair distributions. Offset sign, exact first/second moments, counts and Wife3 points; population standard deviation. Successful hit offsets are real-time microseconds, not divided by rate again.
- Sparse 1 ms histogram in [-180,180] ms; display 72 bins of 5 ms, final right endpoint inclusive. Quantiles P05/Q1/median/Q3/P95 use linearly interpolated order statistics of bin centers, absolute approximation error <=0.5 ms; not exact raw-data quantiles. No duplicate raw replay.
- Ten phases based on scheduled first-to-last judgable head source time, not elapsed wall clock, note rank or audio duration. Empty phases stay empty. Single-time chart goes in first phase. Phase metrics are note weighted, and do not identify fatigue causally.
- Additive SQLite v6 score_timing cache. Existing scores/SSR/pattern caches preserved. Identity includes score id, chart, rate, completion time, engine, accuracy, head count, detector and timing version. Original scores assumed immutable. Derived cache available when songs removed. A score with neither original chart nor existing geometry stays pending. Rejected scores are cached until identity/version changes.
- Existing single worker runs SSR, pattern, timing serially. Timing reuses geometry but independently parses judgments once per uncached score. Cancellation checked between scores, not inside alignment. No change to play-time thread behavior.
- Local completion-day filtering matches Skills and Patterns; no claim that lane corresponds to a particular physical finger.

## Validation performed in authoring environment
- Extracted actual baseline, applied all four r4 patches with git apply --check.
- Python SQLite: extracted actual DDL and query strings; seeded v5 scores, ratings, pattern caches; verified v6 migration and byte/value preservation of existing rows, date-range coverage, pending/rejection counts, timing-version/rate invalidation.
- Independent Python numerical check: 4,200 quantile comparisons against raw offsets (error <=0.5 ms), 600 random histogram sets matched direct 5 ms binning. This is not Rust execution.
- Added five Rust tests covering alignment/real-time rates, worker cancellation/cache reuse without library, quantile and histogram boundaries, empty/all-miss and phase boundaries, v5 migration. Existing migration tests updated for schema v6.
- No rustc/cargo available; compile, Rust tests, real history, runtime and storage size pending local validation.

## Local commands
Back up the scores database with the game closed before migration (including sidecars if present). Older application versions reject schema v6.

```sh
cargo test --locked -p quatrill-app analytics::timing
cargo test --locked -p quatrill-app analytics::patterns
cargo test --locked -p quatrill-app scores::tests
cargo test --locked -p quatrill-app analytics::rating
cargo run --release --locked -p quatrill-app -- --timing-backfill > timing-backfill.tsv
cargo run --release --locked -p quatrill-app -- --timing-backfill > timing-backfill-second.tsv
cargo run --release --locked -p quatrill-app -- --timing-summary
```
Second run should report Newly analyzed timing scores: 0 on stderr if no new scores or newly available charts. TSV has coverage, overall/lane/pair/phase statistics, and 72 histogram rows. All ranges accessible via Store::timing_summary for r5-C. No UI changes until r5-C.
