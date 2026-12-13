# R6.5 r5-C — Timing UI

Baseline: quatrill-current(5) plus r4-A/B/C, comparison spacing, r5-A/B and B TSV fix.

- Add Timing tab, independent scroll offset, stable Vim navigation IDs for histogram lane and phase metric controls.
- Load `Store::timing_summary(range)` only on entry, range change, reload or analytics cache invalidation. Derive the two lane-pair distributions once on snapshot load; no replay, database queries or chart loading in painter.
- Global tiles: mean offset, deviation, median, Marvelous. Lane controls affect only the histogram. Full-width 5 ms counts, J4 background zones from `WINDOWS_US`, zero reference and hover bin counts/percent of hits.
- Offset by Lane: actual cached P05/Q1/median/Q3/P95 for four lanes and two lane pairs on a shared symmetric scale. Empty groups have no fabricated quantile.
- Stability During Play: 10 phase bins, Accuracy/Deviation/Mean Offset/Miss %/Marvelous %. Signed or negative values retained; absent values break lines; hollow nodes mark fewer than 30 relevant samples (hits for offset metrics, heads otherwise).
- Side-by-side 320 pt charts with 60 pt gap at content widths >=1020 pt; stack below. Histogram height 320 pt, control gap 27 pt, section gap 32 pt (additional to normal egui widget spacing). Lane table 40 pt rows, shared header/row cell painter from Patterns, horizontal scroll below 790 pt. Square geometry, theme colors, no persistent explanatory captions; incomplete/working states are visible and details are tooltips.
- Schema remains 6. No changes to timing statistics, existing Pattern charts, SSR, gameplay, or dependencies.

Validation: strict Git apply and reverse/tree verification; independent axis/geometry checks. Rust unit tests for width, signed axes, empty data, sample counts, navigation IDs and state refresh added; Rust toolchain unavailable in this environment, so compilation, tests and rendering require local verification.
