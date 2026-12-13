# R05-R6-r4 — Receptor & Dynamic Hit Feedback

Baseline: accepted R6-r3, reconstructed from the R04 archive and all accepted patches.

## Implementation

- Independent input and receptor hit envelopes. Input keeps its original
  quadratic decay but ends at 70 ms instead of 95 ms. At visual reference
  0.65: idle scale 0.90, empty press 1.00, full-quality hit 1.16. Use the
  maximum of the input and hit contributions rather than adding them; a
  successful hit can reach its peak without a physical key event (Replay).
  Ordinary hit rebound holds for 24 ms and ends at min(130 ms, burst duration).
  Roll refresh has a lighter existing weight (0.80) and a 16/80 ms rebound;
  mine flashes never contribute to a successful-hit rebound. Latest physical
  or assisted press wins, so stale manual timestamps do not mask replay input.
  Flat skins receive the same hit tint as the other styles. Active hold/roll
  outline joins follow the same receptor scale, and sustain stays steady once
  the transient has expired. No new animation state or allocations.
- Dynamic visual density multiplier: 1 - 0.05*density instead of
  1 - 0.20*density. Keep 95–185 ms burst duration, judgment quality,
  chord weight, density thresholds, and the existing audio gain formula.
  Ordinary burst peak holds 24 ms, then uses the existing polynomial tail.
  Special-note flashes retain their prior 8% plateau and 120/220 ms lengths.
- Local silhouette/core brightness compensation: Block 1.00, Circle 1.10,
  Arrow/Classic 1.15. Apply also to the local sustain glow, not full-lane
  flashes, rails or particle alpha. Existing alpha caps remain authoritative;
  compensation can saturate at high intensity. Geometry, particle count,
  color semantics, render order and all settings remain unchanged.
- No changes to Combo, Judgment, scoring, timing, input dispatch, audio or
  persisted settings. HUD Animation remains separate from hit feedback.

## Verification

- Added three feedback tests and one family compensation test. Existing
  feedback and HUD tests retained (one density test renamed).
- Independent float32 numerical checks: 80,002,362 ordinary-envelope samples,
  152,712 receptor-scale combinations, and 442,002 special-burst samples
  compared against the original curve (max absolute difference < 1e-6).
  Checked monotonic decay, finite bounds, plateau/end, and maximum lane width.
- Source comparisons verified original HUD, visual reference and audio gain
  expressions are unchanged. Git diff strict whitespace and forward/reverse
  tree checks performed against the reconstructed accepted baseline.
- No Rust toolchain in container: Rust compilation, actual tests, GPU timing
  and perceived intensity are unverified until local testing.

## Acceptance

Run `cargo test --locked -p quatrill-app feedback::tests` and
`cargo test --locked -p quatrill-app render::hit_effect::tests`, then
`cargo run --release --locked -p quatrill-app`. Compare sparse and dense
streams, jacks, chords, all skin families, holds, rolls, mine warnings,
Replay, Reverse, visual intensity 0 / 0.65 / 1, and Dynamic feedback off/on.
At slider 1.0 the existing visual headroom permits scale up to 1.30, not 1.16.
