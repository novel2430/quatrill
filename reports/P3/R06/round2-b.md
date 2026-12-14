# Phase03-R06-R2-B — Unified Data Visualization & Results

## Baseline and scope

Baseline: `quatrill-current(8).zip` plus the R2-A patch, which the user reported passing local validation. R2-B changes presentation only; no changes to Core, Content, Media, score storage, replay, analytics cache, application runtime or dependency manifests. The remaining NoteField/media and domain/analytics consolidations belong to R2-C and R2-D.

## Public chart layer

- Move `ui/profile/charts.rs` to `ui/qds/charts/mod.rs` (remove old path). Retain stacked bars, donut, wrapped/inline legends and the old empty-state treatment. Move the seven-axis skill chart family from Skills into `qds/charts/radar.rs`, including accepted Overview label-fit and Skills/Progression scale variants and their original tests. The chart remains deliberately skillset-specific; it accepts cached values, not a database or analytics summary. Move generic centered layout to `qds/layout.rs`. Move rating coverage text to Profile's common domain presentation layer, not QDS.
- `qds/charts/plot.rs`: one implementation of numeric nice-step selection, seeded axis range, forward/inverse coordinates, horizontal grid and labels, dashed segment, line/step/dashed-step connection geometry, nearest point, hollow/solid markers, proportional bars, histogram bin geometry, count distribution and heatmap cell paint. All are used by existing screens; no new chart framework/dependency. Parameters preserve each caller's margins, tick choices and highlight policies.
- Overview/Activity use the QDS bars/donut/legend and common heat cells/proportional bars; Skills, Overview and Progression share the radar. Patterns and Timing share seeded axes, grid, coordinate/nearest-point/marker/connection logic; Timing and Results share histogram geometry. Profile Progression and Chart History share numeric scales, tick selection, grid and dash drawing. Chart History keeps its own record grouping, polyline, mouse click routing and range padding. Timing retains quantile/offset-window presentation; Activity retains dates, cell placement and NavIds. Progression retains cached-series reduction, gap detection, date labels and domain hover details. Do not merge date windows, SSR/accuracy range rules, or selection semantics just because their graphs are similar.
- Results history cells now use the QDS normalized cell geometry with zero inset. No new large table abstraction.

## Results

`ResultsView<'a>` is a borrowed presentation model, with constructors for live Game/LoadedChart and stored RecordedScore. Both call `ResultsView::draw`, which uses the existing common player/song columns, timing histogram, artwork and score-history table. The source-specific adapters preserve the original labels, grade/accuracy source, optional timing data, replay verification, current-record highlighting, and recorded sustain/mine details. No historical score is recomputed using today's engine.

Both paths use common typography scaling, footer panel, `FooterAction<A>` and `footer_actions`. SessionNav and HistoryMenu retain their own action payloads, NavIds, and eligibility rules. Live Preview hides Retry; replay uses Replay again; saved scores permit Watch and library history. Recorded controls remain visible but disabled when unavailable. Recorded header remains in BrowseState's existing header pipeline; live header remains in Session. The scroll IDs, footer font variants and live-only navigation indicator remain unchanged.

## Tests and acceptance

Seven new test declarations:

- `coordinates_round_trip_and_singleton`
- `connections_keep_step_corner_and_nearest_radius`
- `histogram_preserves_gap_and_empty_bins`
- `ticks_keep_negative_and_ignore_missing`
- `live_actions_keep_preview_replay_and_saved_rules`
- `live_model_uses_engine_score_and_replay_source`
- `recorded_model_preserves_stored_score_and_optional_timing`

All original 400 `#[test]` declarations are retained (three radar tests relocated); 407 total. Named test comparison also preserves all 398 conventionally named prior test matches. Rust files 107 → 109; Rust lines 18,074 → 18,185 (+111, including tests). No forced LOC target. Common code now has a public owner, but this patch does not claim net source reduction.

Static checks: Git apply against independently extracted R1-F ZIP + R2-A, strict whitespace, byte-for-byte staged tree verification, reverse apply restoration, lexical bracket balance, old module reference inspection and test declaration comparison. Actual Rust compile/test and visual/runtime validation are UNVERIFIED in this environment (Cargo/Rustc absent).

Local acceptance (no capture required):

```sh
git apply --check ~/Downloads/quatrill-p3-r06-r2-b.patch
git apply ~/Downloads/quatrill-p3-r06-r2-b.patch
./tools/phase3-r06-r1-baseline.sh benchmark-output/r06-r2-b
```

Inspect Profile Overview / Activity / Skills / Patterns / Timing / Progression at normal window size, hover a chart and change one control; open a Chart History progression point; finish a short song and open its Recorded Results, checking history/highlight, timing and actions. One representative theme and one narrow-window check are enough for smoke testing. R2-C/D own the next short capture; no long manual test needed.

Implementation decisions: keep established graph policies distinct and avoid creating a universal chart type; preserve live and recorded lifecycle/navigation adapters and their footer styles. Shared histogram draws nonempty bins, clamps narrow gaps, preserves left-aligned Results trailing gap vs symmetric Timing gaps. Numeric mapping and tick drawing may cause tiny floating-point/pixel differences. Visual equivalence has not been verified by screenshots. Full manual UI/interaction and actual compile are the outstanding acceptance gates.
