# R05-R6-r3 — NoteSkin-aware Hit Effect

Baseline: accepted R6-r2 (including corrected R1 Milestone v2).

## Implementation

- Map all 11 existing skins exhaustively to Block, Circle, Arrow, Classic.
- Keep Block's existing rectangular lane-local afterglow, outline, core,
  sustain glow and square particles unchanged. All lane flashes and sustain
  rails remain shared.
- Circle uses the existing cached adaptive circle tessellation, with an
  inward-AA thin ring and a circular bright core; particles are round.
- Arrow uses the existing head contour and lane rotation; Classic uses its
  rounded head contour without the note's black/white frame. Both use a
  thin single-colour outline, matching core and diamond particles.
- Preserve original feedback RGB, alpha coefficients/caps, expansion radius,
  four-particle limit, size, travel, reverse direction and drawing order.
  Active hold/roll local glow takes the same family shape. Roll refresh
  and mine use the existing green/red burst semantics, respectively.
- Bound non-Block silhouettes to the lane radius and vertical field limits;
  the AA fringe is inside the outer contour. Tiny/empty geometry is safe.
- Reuse the existing stack-batched SDL mesh renderer. No new resources,
  per-hit state, allocations in geometry generation, dependencies or settings.
- Leave scoring, feedback time/density/strength, audio, receptor animation,
  Combo and Judgment unchanged. This is geometry-only; changing filled area
  can affect perceived intensity even with identical alpha coefficients.

## Verification

- Added Rust tests for all family mappings, finite/bounded meshes and alpha,
  lane rotation, particle bounds and field boundary fitting.
- Independent Python reproduction checked 30,048 polygon contour/size cases
  for bounds, fan winding and non-crossing strips; 116,352 viewport/phase
  cases for radius and particle bounds (normal/reverse, diagnostic/production).
- Patch generated from Git diff, strict whitespace and forward/reverse tree
  verification. Rust toolchain not present in this environment: compile,
  Rust test execution, SDL rendering and frame-time checks remain local.

## Acceptance

Test all four families in gameplay/replay, especially Circle/Arrow/Classic
Outline, normal/reverse, hold/roll and mine, slow/high-density passages and
chords. Compare the visual salience against the unchanged Block baseline.
Commands: `cargo test --locked -p quatrill-app render::hit_effect::tests`;
`cargo run --release --locked -p quatrill-app`.
