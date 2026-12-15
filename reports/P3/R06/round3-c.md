# R06-R3-C — Evidence-based performance audit

Status: source changes delivered; Rust regression and targeted Scale measurement pending.
Baseline: Project snapshot `94bab1d6a119123fed3f1c2a3d8c60373b3c8177` + R3-A + R3-B + R3-B-Fix1 patches. Evidence: the two R3-A Quick runs, R3-B Full (`results.tar(2).gz`) and Scenario/Startup supplement (`results.tar(3).gz`). No Soak was executed; deferred to R4 by agreement.

## 1. Measurements and real call paths

All times below are warm medians (ms) from the user's Full run, not estimates of the new patch's performance.

| Case | 1K | 10K | 50K |
| --- | ---: | ---: | ---: |
| Library broad (empty query, unscoped full catalog rebuild) | 0.714 | 13.407 | 84.852 |
| Library fuzzy (10% matches) | 0.140 | 1.511 | 8.522 |
| Library miss | 0.021 | 0.184 | 0.896 |
| Profile All (activity summary, not all tabs) | 2.360 | 23.811 | 127.266 |
| History snapshot (not full Scores page render) | 1.622 | 16.869 | 94.189 |
| Top Five | 0.025 | 0.061 | 0.076 |

- `ui/library.rs::rebuild` calls `model::query` synchronously when dirty (filter, sort, selection scope, refresh). Rendering is virtualized, but this full data rebuild is not. The existing `broad` benchmark is **empty search/full catalog**, not a nonempty fuzzy query that matches all songs.
- `ui/profile/mod.rs::Screen::draw` calls `refresh_slot` synchronously for visible slots; cached results are reused across ordinary frames, but entering/reloading the Profile or changing its range invalidates them. The underlying activity-summary query is a real UI-thread cost. Other tabs have independent queries; R3-B did not measure all of them.
- `ui/scores.rs::Screen::reload` calls `Store::history` synchronously and rebuilds the two visible index lists. History caches summary data (no replay payloads), and rows are virtualized; `ActivityStack::push` invalidates the retained model on reopening Scores. The scale benchmark does not include the UI filtering/rendering work.

## 2. Minimal changes

### Library query — `crates/app/src/ui/model.rs`

- Group by borrowed `(root, pack, song)` keys; construct the owned `SongKey` only for a newly inserted song. Previously cloned two owned keys per candidate and eagerly constructed a row even for an existing group.
- Compute lowercase representative title once per group instead of two string allocations per comparison when the primary sort key ties. Cache MSD/recency primary keys once per row only for their respective sort modes. The existing inner chart MSD/index sort chooses the representative first.
- Sort the temporary decorated rows by the same primary, lowercase title and unique SongKey tie-breaker. An unstable sort is valid because different groups cannot compare equal under the final key. Temporary keys are dropped when the result is returned; no persistent index or dependency added. Sorting may use additional transient storage; actual CPU and peak memory benefit remains to be measured.
- Same matcher, relevance, collection membership, rate/MSD filtering, fallback title, grouping identity and deterministic chart order. Test compares exact row keys, indices and scores against the pre-change implementation across 240 combinations (scope, pack, text, sort, difficulty filter), including Unicode, equal ratings, missing ratings and multiple charts per song.

### Profile activity summary — `crates/app/src/analytics/profile.rs`

- Remove SQL `ORDER BY day`: day totals are already aggregated in a `BTreeMap`, and the remaining aggregation is order-independent. The date filter, local calendar conversion, UNION, attempt/score deduplication and legacy fallback are unchanged.
- Build the catalog metadata map only if a legacy row appears in the requested range. Modern attempts already persist pack and active time. Preserve conflict handling for duplicate chart IDs and unknown pack/duration behavior; no schema change. Existing regression test now counts legacy lookups and checks a modern-only range with older legacy rows.
- Independent Python SQLite 3.46.1 audit used the real schema, indexes, seed INSERT statements and the old/new SQL with 50K linked modern attempts. Row multisets were identical for 7D/30D/90D/All, both before and after introducing legacy scores, unlinked abandoned attempts, linked timestamps crossing a day and a shadowed attempt key. `EXPLAIN QUERY PLAN` removes `USE TEMP B-TREE FOR ORDER BY`. Ten alternating runs per query, SQL plus Python row materialization, in-memory DB: medians **374.741 -> 270.742 ms** (about 27.8% lower in this isolated experiment; individual runs noisy). This is not an end-to-end Rust Profile benchmark, and must not be compared numerically to the user's 127.266 ms baseline.

### History snapshot — `crates/app/src/scores.rs`

- Records are already sorted newest first (played_at DESC, id DESC). Per-chart latest fixes the scope of its displayed best; update that best in the existing grouping pass only when candidate rate key and engine version match the latest record. Count all attempts as before.
- Eliminate the second best-by-(chart,rate,engine) hash table and final per-song lookup pass. No change to the SQL, replay handling, score storage, latest ordering, accuracy/combo/id best tie-breaker or best scope. Extended history regression test covers switching latest rate and engine version as well as existing ties.

## 3. Reviewed but intentionally unchanged

| Area | Decision and evidence |
| --- | --- |
| Startup / Library idle | 196.22 ms cached startup, 502.83 ms fresh database with 1K charts, PSS about 96.8 MiB and median CPU 0%. Catalog metadata, fuzzy haystacks, fonts, UI and renderer resources have legitimate uses; aggregate PSS cannot isolate their contributions. No evidence for deleting persistent caches or changing fonts. RSS about 175.1 MiB remains above 100 MiB. |
| Gameplay first frame | R3-A two captures show ~39 ms initial frame; `Session::draw_ui` installs fonts for direct CLI sessions and applies the theme on the first production frame. Egui tessellation and texture upload are also on this path. No per-stage timing isolates the cause; Library launches reuse installed fonts. Do not shift unknown work into the audio clock or change normal timing for a one-time spike. |
| Search/History/Profile worker design | Queries really are synchronous on invalidation; they are not secretly background queries. No new async worker, pagination or debounce in this patch: complexity and changed interaction semantics are not justified without targeted post-change measurements. If 50K-scale latency remains material, consider a follow-up after profiling with real workload. |
| Core gameplay, frame pacer, NoteSkin | Fixed 60–240 FPS stable in R3-B (60 Hz display), all four tested skins stable at 120 FPS. No changes. VSync can miss refresh cycles; fixed FPS remains default. |
| Audio and FFmpeg | Short captures show low software clock residual and zero reported drops/errors. Video increases memory/CPU but maintains pacing. No changes to media, buffer or timing. Long audio Soak/hardware xrun/physical latency not established. |
| Lifecycle | Eight scenario cycles restore 5 threads/15 FDs and post-release PSS plateaus near 100 MiB. No new resource-ownership changes; eight short cycles are not proof of no leaks. |
| MinaCalc, replay, binary dependencies | No measured bottleneck justifying change; no new dependencies. |

## 4. Verification and acceptance

- `git diff --check`: PASS.
- Python benchmark infrastructure: 13/13 tests passed (`python3 -B -m unittest discover -s tools/lib -p 'test_benchmark*.py' -v`). No changes to benchmark fixtures/measurement definitions.
- Independent SQLite equivalence/query-plan experiment: PASS, as described above.
- Rust regression suite: UNVERIFIED (this container has neither cargo nor rustc). New tests are provided but not claimed to have executed. The Python tests do not validate Rust compilation or UI behavior.
- New actual search/Profile/History timings and process peak memory: UNVERIFIED until local scale benchmark. No claimed speedup from source inspection alone.

Minimal local acceptance, after applying this incremental patch:

```bash
cargo test --release --locked -p quatrill-app --bin quatrill && \
  ./tools/benchmark.sh --case scale-50000 --label r3c
```

If compilation or a regression fails, send the log. Otherwise send the generated `results.tar.gz`. This isolated benchmark uses synthetic data, no gameplay, no personal DB and no Soak. Compare the same warm medians and raw repeats against the Full 50K baseline; also check `search_fuzzy`, `search_miss`, `top_five` and peak memory if available. Small variations are not proof of regressions; if there is no useful improvement or if memory/behavior regresses, revert the relevant optimization rather than adding complexity. Full/Quick/Scenario need not be rerun in this round because their production paths were not changed except for the library/query operations; comprehensive regression and the single 30-minute Soak are still planned for R4. No optimization is declared accepted until the targeted evidence is returned.
