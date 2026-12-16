# Phase03-R06-R4-B — Autoplay Correctness Patch

## Scope and baseline

- Base archive `quatrill-current(10).zip`, commit marker `07a07a79d3ba3f79ff8b8f975d889da5f4222f3f`, with the already accepted R4-A patch applied.
- Evidence: `results.tar(7).gz` real-charts auto-08x/1x/15x logs, and R4-B source audit. 27 nonperfect settlements, 18 charts in 17 files; 27 additional previously perfect rate controls for the same charts. The fixture contains relative pack paths and aggregate results only, not copyrighted chart or audio contents.
- Change only the assisted/unranked input planner, diagnostic CLI, and regression tools. No production changes to `Engine::input`, deadlines, Wife3, windows, MinaCalc, media, timing, or Replay. `judgment.rs` has a test-only addition.

## Changes

1. The existing physical input generation is retained as a reference/fallback. A candidate stops Roll refreshes once the remaining planned tail is covered by the real-time roll grace period (500 ms minus 1 ms rounding margin; otherwise retain the 200 ms refresh interval). This avoids gratuitous late presses that can steal a following head. Candidate generation uses the same source-time scale as the old plan.
2. Where a Tap/Hold/Roll release would fall in the next Lift's timing window, keep the key down and use the Lift's own release. Distant Lifts retain the old behavior. The candidate does not attach an intent to physical edges or force judgments.
3. For charts with judgable Rolls/Lifts, when the candidate differs, settle both plans through the unchanged full-chart Engine. Accept the candidate only if both settle, every note's absolute head offset (miss ordered last) and tail/mine failure flags are non-worse, and at least one cost improves or the edge count falls. Otherwise retain the old plan, e.g. when retaining a press across a Mine would introduce a MineHit. Compare whole charts because simultaneous cross-lane edges can affect deadline ordering. There is no per-frame work added; the assisted planner may incur two additional offline Engine settlements and transient storage at construction. A mixed chart with conflicting improvements may conservatively retain the entire legacy plan; this is not an exhaustive optimal-input solver. The guard protects the direct settlement criteria, not all possible live frame-dispatch or presentation behavior.
4. `autoplay::check` generates the selected plan once and clones it for the existing immediate/60/144/240 FPS comparison. This keeps the original check and avoids repeating the new planning work for every cadence.
5. Six new core tests: Roll→Tap/Hold (five rates), Tap/Hold/Roll→Lift (five rates), Mine fallback, long Roll refresh, distant Lift rest, and adjacent-Hold characterization. The last test records existing differences between processing the tail first and issuing a press at the exact tail timestamp. It does not change the engine or establish Etterna parity. Real simfile reachability remains unverified.
6. `chartcheck auto-trace FILE INDEX RATE [--legacy]` outputs planned edge calls (including accepted/rejected edges) and emitted judgments, with note index, row, lane, kind, source hit/tail and real-time offset. `call` identifies the input/advance call that emitted an event, not necessarily the edge that caused a passive deadline. `--legacy` selects the historical plan only for diagnostics; no player setting is introduced.
7. `tools/autoplay-regression.py` builds chartcheck, runs locked release core tests, then checks the 54 original rate combinations, with both traces on the 27 previously imperfect cases (and on any new imperfect control). It independently compares per-note outcomes, legacy trace totals against historical summary, current trace totals against the current summary, deterministic auto summaries, previously perfect controls, and settlement counts. Missing charts are UNVERIFIED; failed build/test/trace or regressions produce a nonzero exit. Remaining nonperfect cases are retained for investigation, not falsely marked fixed. Results archive excludes chart/audio files and temporary XDG homes; logs can include local paths. Fixture paths may differ if the user's packs were moved or edited; historical log counts do not uniquely identify chart bytes.

## Developer-side validation

- 23 Python tool tests passed on final run (19 existing + 4 new). An earlier run of the same suite failed the existing `test_sample_real_process` with exit -15; rerun passed. This pre-existing timing-sensitive process test is not modified and the cause of the one failure is not established.
- New tests cover the fixture coverage, per-note regression rejection, TSV trace validation/counts, and perfect control regression.
- Executed the new runner with unavailable cargo: it produced a result archive, core/build FAIL and all 54 cases UNVERIFIED, and exited 1. No invented pass counts.
- Verified trace format has 14 columns for all record types and checked Python syntax and Git diff/patch applicability.
- Rust toolchain and the user's real charts are not available in the container. No Rust test, build, actual chart trace, or Autoplay improvement count is claimed. The six Rust tests are authored but unexecuted. No independent Etterna reference comparison was performed.

## Local verification

```bash
git apply --check ~/Downloads/quatrill-p3-r06-r4-b-autoplay.patch
git apply ~/Downloads/quatrill-p3-r06-r4-b-autoplay.patch
python3 -B tools/autoplay-regression.py --songs "$HOME/.local/share/etterna/Songs"
```

Use the same Songs root as R4-A (or its resolved path). Upload the printed `results.tar.gz`, including if any case fails. No game window, player input, Full Benchmark, or Soak required. Optional individual diagnostic:

```bash
cargo run --release --locked -p quatrill-content --bin chartcheck -- auto-trace "$SM_FILE" 4 1.0
```

The previous Soak is evidence for the unchanged audio/clock/pacing path, but the new binary hash will no longer match; document the scoped change rather than claiming binary identity. Final app release build and manual UI acceptance still belong to R4-B. Do not mark the 27 cases resolved until the new result archive is reviewed. Do not change player judgment ordering without independent reference/fixture evidence.
