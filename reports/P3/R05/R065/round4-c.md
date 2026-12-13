# R6.5-r4-C — Patterns UI

Baseline: quatrill-current(5).zip + r4-A + r4-B. No detector, metric, cache format, dependency or schema changes (v5 remains).

- Patterns tab queries the existing cached `Store::pattern_summary(range)` lazily. Refresh, date changes, entry, and analytics worker completion invalidate the snapshot; selections, comparison toggles and scroll position remain separate from the snapshot. No raw judgment reads or per-frame DB queries.
- Overview: ten fixed rows, shared header/body painter coordinates, full-row selection, hover, navigation, no outer border. Accuracy, Marvelous %, Miss %, Notes. Missing metrics use an em dash, not zero.
- Resizable two-column body, default left fraction 0.45 subject to minimum widths 450/350 pt and 28 pt divider. Below 828 pt available content width, stack; horizontally scroll the overview if below 450 pt. Split fraction lives in the Profile screen, not persisted to disk. Default selected pattern is Stream.
- Detail: Accuracy, Notes, Mean Offset, Deviation; judgment distribution with the six approved labels (Bad is W5; existing Gameplay/Results still say Boo). Gameplay-derived colors with darkened light-theme variants. No always-visible technical explanations; coverage and exact judgment counts/percentages in tooltips. Conditional incomplete/working state remains visible.
- Two independent metric selectors (Accuracy/Miss %/Deviation), comparison toggles for all ten patterns (Stream, Jack, Trill initially enabled). RPS buckets in order, gaps stay gaps, samples below 30 shown hollow, negative accuracy retained, empty/all-miss timing omitted rather than zero. Tooltips include exact bucket bounds, RPS/NPS means, sample counts and performance. The comparison uses the same drawing path and common axis for enabled series. No sample-count subplot.
- Special notes: Hold, Roll, Mine, Lift success/failure and success percentage; missing sample percentage is an em dash. Semantics available on hover.
- Existing Profile pages and scoring behavior unchanged. New navigation targets registered with distinct IDs; split divider mouse-driven.

## Verification

- Added Rust tests for layout widths, header/row anchors, negative/constant axes, missing buckets, sparse threshold, distinct navigation IDs and refresh state retention. Rust toolchain unavailable in this container; compile and tests not run.
- Independent Python mirror of axis/split rules against the provided backfill TSV: 38 bucket rows, eight populated patterns, one negative-accuracy bucket, ten low-sample buckets, three nonadjacent gaps; 765 metric/subset axis cases and 8,865 width/fraction combinations passed. This is a numerical model check, not a Rust or rendered UI test.
- Git patch strict apply, reverse, and tree identity verified against clean reconstructed baseline.

## Local acceptance

`cargo test --locked -p quatrill-app ui::profile`

`cargo test --locked -p quatrill-app analytics::patterns`

`cargo run --release --locked -p quatrill-app`

Open Profile > Patterns, All; compare the table to `--pattern-summary`. Select Stream, Jack, Chordjack, and a no-sample pattern. Check the missing 7–8 RPS Stream bucket, hollow <30-note points, negative Chordjack bucket, metric switches, toggles, date ranges, splitter, narrow layout and keyboard navigation. Check automatic refresh after a new complete score. Real rendering and input remain to be verified locally.
