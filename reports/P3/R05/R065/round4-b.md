# R6.5-r4-B — Pattern metrics and storage

Baseline: user-supplied quatrill-current(5).zip + accepted r4-A patch. Detector
v1 is unchanged. No Profile layout, scoring engine, replay format or Cargo
dependency changes.

## Data contract

- Completed saved manual scores only, current `ENGINE_VERSION`, complete heads,
  rate 0.5–2.0. Abandoned/retried sessions do not contain saved per-note data.
- Resolve exact compiled chart identity (`ChartEntry::load` checks chart_id).
  Validate note index, row, lane, hit offset against engine time, judgment window,
  uniqueness, all head/tail/mine events, saved counts and saved Wife3 points.
  No replay resimulation. Missing geometry is pending, malformed records rejected.
- Hold/roll heads participate in press patterns; tails are separate success/failure.
  Mines use avoided/hit, lifts use hit/miss. Never count hold drops or mine hits
  as additional press notes. Missed hold head counts as one failed hold.
- Local Wife3 = 100 * sum(head points) / (2 * heads), no clamp (can be negative).
  Marvelous and miss percentages are note-weighted. Timing uses recorded real
  offsets for hits only, population standard deviation, pooled sufficient stats.
  Missing samples are None, not zero. RPS/NPS source speed times rate exactly once.
  Buckets are [k,k+1) RPS, final 30+; NPS and RPS means are note-weighted.
  Overlap across categories permitted, each note once within each category.
- Completion local date, same as Skills, not Activity attempt start date. All
  eligible completed plays (not just personal bests) contribute.

## Persistence and lifecycle

Schema v4 -> v5 adds `chart_patterns` (versioned sparse note identity and source
speed geometry) and `score_patterns` (versioned mergeable per-pattern totals and
RPS bins plus special note outcomes). Original scores, replay and SSR untouched.
The geometry is persisted only for charts needed by pending scores, reused
across plays and restarts, and usable after a chart is removed. Missing charts
are retried on next refresh. Rejected scores are cached with reasons until an
input identity or version changes; normal scores are immutable. The cache does
not detect arbitrary manual edits to raw judgment payloads with unchanged score
identity. Version changes invalidate derived data. Backup score DB before migration.

The existing Library worker runs SSR first, then patterns, serially with the
same stop flag and join before gameplay/calibration. Skills refreshes on SSR
completion. Pattern failures are logged independently. One pending score payload
and one chart geometry are processed at a time; initial library listing and
pending metadata are also loaded. Stop is cooperative, not instantaneous.
`Store::pattern_summary(Range)` reads only derived aggregates, for r4-C to use.

Headless validation (close GUI first):

```
cargo test --locked -p quatrill-core patterns
cargo test --locked -p quatrill-app analytics::patterns
cargo test --locked -p quatrill-app scores::tests
cargo test --locked -p quatrill-app analytics::rating
cargo run --release --locked -p quatrill-app -- --pattern-backfill > patterns-backfill.tsv
cargo run --release --locked -p quatrill-app -- --pattern-summary > patterns-summary.tsv
```

`--pattern-backfill` performs the same analysis synchronously and prints coverage,
per-pattern totals/buckets, and special outcomes; `--pattern-summary` skips
backfill (normal Store initialization can migrate and recover attempts). Re-run
backfill to confirm cache reuse (`Newly analyzed scores: 0` on stderr when no
new records can be analyzed). Custom library path: `--library-db FILE`.

## Validation status

- Python sqlite3 executed production schemas and extracted production SQL for
  v4 -> v5, unchanged scores/ratings/sessions, eligibility/range filters,
  version/rate cache invalidation, pending/rejected distinction and constraints.
- Rust regression tests written using actual Engine-generated judgments, geometry
  round-trip, rate-adjusted speed and real timing, Wife3, special note outcomes,
  missing/duplicate/wrong identity, overlap and negative accuracy, TOML cache
  round-trip, range filtering and cache invalidation, actual Store migration.
- No Rust toolchain installed in the development container: compilation, tests,
  and real score backfill are NOT verified. No measured runtime or storage size.
- Detector labels remain heuristics, not MinaCalc skillsets. Speed buckets and
  population deviation are initial engineering choices; r4-C visualization next
  only after B acceptance.
