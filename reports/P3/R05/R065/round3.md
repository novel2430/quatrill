# P3-R05-R6.5-r3 — SSR & Skillset Rating

## Scope

Add the Skills page, two Overview metrics, versioned SSR cache (score DB schema
3 -> 4), and one cancellable Library worker. No changes to score/replay recording,
Activity layout, judgment, game feedback, or MinaCalc default configuration.
Difficulty Frontier is explicitly out of scope. Timing, patterns and rating history
remain later rounds.

## Rating definition

- Serialize with the existing `difficulty::serialize_chart` (version 1), apply the
  recorded rate exactly once, and call minacalc-rs 527.1.0 in SSR mode with saved
  J4 Wife3 percentage divided by 100. Preserve native goal cap 0.965, low-score
  scaling and grind scaling. The original Etterna SSRNormPercent and chart validity
  / chord-cohesion metadata are not available; this is an Etterna-style Quatrill
  rating, not a claim of cross-game equivalence.
- Include completed, current-engine, positive <=100% scores with all heads judged,
  positive rate and a valid grade; never synthesize SSR from MSD. Retain all eight
  native SSRs, including legitimate zero values for short charts. Missing/failed
  charts stay uncached and are retried at a future refresh.
- Player aggregation follows Etterna `ScoresForChart::SetTopScores`,
  `ScoreManager::CalcPlayerRating` and `MinaCalcHelpers.h::aggregate_skill`.
  Select the best accuracy per chart/milli-rate, then the two highest Overall SSR
  rate PBs per chart; deterministic tie breaks by combo and ID for PB selection,
  ID for SSR selection. Aggregate seven skillsets with the original 11-iteration
  f32 grid / f64 erfc sum, multiplier 1.05, clamp 0..100. Overall is the mean of
  those seven aggregate skillsets. Uses Unix system libm (no Cargo dependency).
  Unlike Etterna's loaded-chart filter, retain cached ratings for deleted charts.
- Player Rating and the radar/bars are all-time; Peak SSR, Rated Charts and
  Top Performances are scoped to the local completion date filter. The latter uses
  up to 10 selected PBs per skillset, with the two-rate-per-chart policy applied
  within that range; they need not be the same set as the all-time aggregate.
  An incomplete cache can temporarily give partial ratings. Coverage is in tooltip;
  absent values use an em dash, not a fabricated zero.

## Storage and lifecycle

Migration adds only a derived table. Cache keys are score ID, chart identity, rate,
accuracy, engine and calc/serialization/rating versions. Existing scores and replay
payloads are untouched. New and missing scores are processed at Library startup,
return from gameplay, refresh or explicit Profile reload. Worker owns its native
calculator and SQLite connection, reuses serialized rows per chart, tries alternate
matching locators, and checks cancellation between calculations. It is stopped and
joined before starting gameplay or calibration and on quit; the current native
calculation/file read/SQLite write may finish before launch. No calculation runs
in gameplay. There is no periodic full-history recalculation. Profile snapshots
are refreshed when the worker finishes; no replay blobs or per-frame SQL reads.

## Checks performed in the development container

- Native standalone Etterna v527 reference: 256 synthetic rows, four rates, five
  accuracy goals (20 cases, 160 skillset values); compared with the uploaded
  minacalc-rs C++ API/Guarded wrapper after applying its own configurable-calc
  build patch. Maximum absolute difference 0.0 for these inputs. Rust regression
  fixture in `crates/content/tests/fixtures/minacalc-v527-ssr-synthetic.tsv`.
- 66 upstream aggregate fixtures generated using actual MinaCalcHelpers.h;
  independent Python simulation with f32 rounding and f64 erfc agreed to < 1e-7.
  Rust aggregate, PB selection, version invalidation and scope tests included.
- SQLite in-memory using actual v3/v4 schema and production SQL: original score
  rows / replay text unchanged; positive eligibility, missing cache, version and
  input invalidation, local date scopes, integrity check all passed.
- Reproduce native references via `tools/etterna-ssr-reference.sh <etterna-root> ssr`
  and `tools/etterna-ssr-reference.sh <etterna-root> aggregate`.

## Remaining local validation

No Rust toolchain or SDL display in container: cargo build/test, real song SSR
parity, visual layout, and worker latency on real libraries are unverified. Native
oracle is a synthetic comparison, not complete serializer/Etterna parity. Back up
scores.db (closed game, include any WAL/SHM as appropriate) before schema upgrade;
older binaries reject schema 4. Test new and historical score caching, Profile
range switching, clicking a performance and returning, no rating while autoplay
or replay runs, removal/reappearance of an original chart, and measured launch
latency while historical backfill is active.
