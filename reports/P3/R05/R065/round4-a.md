# P3-R05-R6.5-r4-A — Pattern Detector v1

## Scope

Pure chart geometry in `quatrill-core::patterns`; no changes to gameplay,
judgment, replay recording, scores/SSR, SQLite or Profile UI. No new dependencies.
Detector version 1 is intended as a heuristic baseline for later corpus review,
not a standardized Etterna/MinaCalc trick taxonomy. B will consume stable note
indices, add score alignment, metrics and caches; C will add the agreed split UI.

## Rule definitions

Eligible press heads: judgable Tap, Hold and Roll. Mine, Lift and explicit Fake
are not press heads; non-judgable notes are ignored. Holds, rolls, mines, lifts
have their own index lists; hold/roll heads may also appear in press patterns.
Group by exact (source time, musical row) and retain each original lane/index.
Reject duplicate press heads and invalid playable lanes. Distinct musical rows
with equal times, decreasing musical row order, or gaps over 375 ms cannot be
joined by a match. A 3–6-row window must have max/min consecutive source gaps
<= 1.5. These thresholds apply to source time, not playback Rate; a sufficiently
slow base-chart pattern will not become eligible by speeding it up. This is a
first-pass heuristic, not a complete stop/warp-aware rhythmic segmentation.

| Pattern | v1 rule |
|---|---|
| Stream | 4 single rows, >=2 distinct lanes |
| Jack | 3 single rows, same lane |
| Trill | 4 single rows, ABAB, A != B |
| Staircase | 4 single rows, all lanes, consistent cyclic +/-1 step (including wrap) |
| Anchor | 5 single rows ABACA, B/C distinct and not A; optional adjacent offbeats in regular 6-row windows |
| Jumpstream | 6 rows, singles/doubles only, >=2 each |
| Handstream | 6 rows, >=2 singles, >=2 chord rows, >=1 triple/quad |
| Chordjack | 3 chord rows, adjacent pairs share >=1 lane (not necessarily the same lane throughout) |
| Jumptrill | 4 double rows, ABAB, disjoint pairs |
| Split Trill | 6 singles ABCDAB, all four lanes, left/right hands alternate (0/1 left, 2/3 right) |

Union matching windows per category via edge bitsets; a row/head contributes once
per category even when windows overlap. Distinct categories may overlap; counts
must not be added to infer total notes. All heads of a matched chord are included,
not just repeated lanes. The algorithm is linear in notes + rows, with bounded
windows, and deterministic. No claim of classification precision on human-labeled
charts yet.

Speed uses only matching adjacent edges at a given row: RPS = transitions /
source seconds; NPS = sum of endpoint chord-size averages / source seconds.
Both are scaled by Rate once. Endpoints use one edge, interior rows may use two.
No interpolation across nonmatching edges. This is local density, not a measure
of active held keys or hand-specific fatigue.

## Checks and usage

13 core regression tests (including ten fully specified positive fixtures,
negative examples, source timing, exact index mapping, special notes, invalid
input, 50k rows, deterministic random invariants). One SM parser integration test.
Independent Python enumeration checked all 100 expected category counts from the
10 positive fixtures. This validates fixture expectations, not Rust execution.
The development container has no cargo or rustc; actual Rust tests and real
library validation remain pending. No user song corpus is included in the code zip.

```
cargo test --locked -p quatrill-core patterns
cargo test --locked -p quatrill-content --test patterns
cargo run --release --locked -p quatrill-content --bin chartcheck -- patterns crates/content/tests/fixtures/patterns-v1.sm 0 1.5
cargo run --release --locked -p quatrill-content --bin chartcheck -- scan-patterns "$HOME/.local/share/etterna/Songs" 100 > patterns-scan.tsv
```

`patterns` emits per-pattern row/mask, exact note indices and rate-scaled RPS/NPS
as TSV; summaries and diagnostic timing go to stderr. `scan-patterns` emits one
row per chart with head counts by category and special notes, including zero-count
categories; parse/detector errors are reported and yield nonzero exit status.
Use counts for coverage and manually review sampled rows before refining v1.
