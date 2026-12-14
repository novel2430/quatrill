# R06-R2-D — Unified Domain Primitives & Analytics

Base: R2-C (user-validated workspace tests/build and short capture). This patch closes the planned four-part R2 implementation; local acceptance remains pending.

## Implementation

- `analytics/attempt.rs` owns pending selection, shared read snapshot, job union, cached geometry, raw judgment reads, preparation, independent cache writes and coverage queries. The background worker requests Both; headless Pattern and Timing backfills still request only their own stage. A chart/id job is visited once, with one geometry and one validated judgment stream, then each requested analyzer receives a borrowed `ValidatedAttempt`. Two metadata queries remain intentionally independent to isolate cache-table failures. Geometry encoding and strict alignment moved unchanged in semantics to `attempt/validated.rs`. Missing chart stays pending; malformed judgment becomes a rejection; cancellation checks protect durable writes. A failed stage stops that stage but does not stop the other. Already committed work survives cancellation. Both stage results are reported when the combined pass returns (rather than one immediately after its separate pass). SSR remains separate.
- `analytics/judgment.rs::HeadStats` unifies head-level counts, Wife3 head points, mean/deviation, merge and accumulation. Pattern-specific speed sums and Timing-specific direction counts/bins stay separate. Full-attempt Wife3, including sustain/mine penalties, remains in Core. `serde(flatten)` is intended to retain the original TOML keys; schema/version constants are unchanged. Existing CLI column names, including `bad`, remain stable.
- `ui/search.rs::FuzzyQuery` shares nucleo matching configuration and scratch storage. Library relevance/group/scope filtering and Scores ordering remain independent. Empty queries avoid matcher construction. `qds/format.rs` shares finite measurement/signed offset UI formatting; CLI retains NA and caller-specific precision. Profile cache coverage text is shared. README reflects R2.

## Automated coverage

All 415 existing test declarations are retained, including migrated Pattern/Timing tests. Seven additions: union/de-dup and combined-versus-independent backfills; stale-stage isolation; write failure and recovery; missing cache table isolation; flat legacy payload compatibility and full round trips; fuzzy matching equivalence; missing/signed display formatting. SQLite fixtures use temporary DBs. The cache compatibility tests are authored, not executed in this environment.

## R2 summary

R1-F: 100 Rust files, 17,923 lines, 394 test declarations. R2-A: 107/18,074/400. R2-B: 109/18,185/407. R2-C: 110/18,270/415. R2-D: 115/18,526/422. Net R2: +603 lines (+3.36%), +28 tests. No claim of net production LOC reduction. Shared QDS/navigation surface, charts/results, SDL NoteField rendering/PAM decoder and domain pipeline are now in place. No new dependencies, no Cargo.lock change, no intentional score/replay/schema change. Independent UI and CLI formatting contracts retained. R2-C's native preview and ignored FFmpeg test still need confirmation if not already done.

## Verification and limitations

Static checks: staged diff whitespace; original test names preserved; SQL prepare/execute smoke in Python SQLite for both cache stages; independent baseline reconstruction and forward/reverse patch verification (see accompanying delivery). No Cargo or rustc in this environment, so compile/test, Rust TOML serialization, real user-cache compatibility and timing results are not confirmed. One combined pass may still scan metadata twice and does not guarantee a 2x speedup. Shared pipeline can delay first-stage UI feedback until both stages finish. No benchmark claim for backfill until R3. Do not delete existing caches to test.

## Local acceptance

```
./tools/phase3-r06-r1-baseline.sh benchmark-output/r06-r2-d --capture
```

Check existing Profile Patterns/Timing show prior statistics with no cache errors and Library/Scores search behaves as before. Short capture is synthetic and not a long-run or analytics benchmark. Optional outstanding R2-C fixture: `cargo test -p quatrill-media --locked ffmpeg_fixture_rgba -- --ignored`. R3/R4 own representative backfill, high density/long resource tests and release acceptance.
