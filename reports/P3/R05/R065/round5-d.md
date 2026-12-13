# R6.5-r5-D — Progression UI

Baseline: quatrill-current(5).zip + R4 A/B/C/spacing + R5 A/B/TSV fix/C.

- Sixth Profile tab. All-time Player Rating/Peak Rating/Peak SSR, selected-range Rating Change; All compares earliest rated day. Missing historical comparison is unavailable, not zero.
- Date-aligned rating and skillset step charts; attempt-ordinal-aligned SSR/MSD/Wife3 scatter, rolling average and peak SSR staircase. Hover uses original unthinned score data and shares the x cursor; click near a score marker opens Recorded Results.
- First Recorded/7D/30D/90D radar comparison reuses Skills sizing and common axes; missing prior snapshot renders only current. Pattern history supports all ten patterns, All and 0–30+ RPS, daily/weekly/monthly, accuracy/miss/deviation, explicit gaps and low sample markers.
- No SQL schema or scoring changes; existing score query now also retains title and rate for all completed scores. History survives date filter changes. Rendering reductions preserve endpoints and extrema within each contiguous run and x bin; fragmented data may exceed the usual bin budget. Reduction affects drawing only. First history query still runs synchronously on entry; long histories need profiling in r6. No new dependencies.
- Defaults: 20 scores, all skill curves, First Recorded, Stream, All RPS, Daily, Accuracy. Pattern/speed selectors have keyboard navigable previous/next buttons. The plotted score marker itself is mouse-activated.
- Sizes: 320pt rating/skill/pattern charts, 240pt each performance plot, +27pt control gap, +32pt section gap. Narrow radar layout stacks. No persistent explanatory footnotes.
- Rust tests added for reduction/gaps, axes, controls, dates, stable navigation IDs. Cargo/rustc not present in this environment; compile, tests and actual UI rendering must be run on the target machine.
