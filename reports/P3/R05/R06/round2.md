# P3-R05-R6-r2 — Judgment Animation

Baseline: R6-r1 with the accepted milestone-v2-corrected patch.

- Reuse the latest judged-event timestamp and existing judgment/offset, with no additional event queue. Ignore MineAvoided and roll refreshes as before. A new visible judgment replaces the previous one immediately.
- Peak scales: W1 1.15, W2 1.12, W3/Held 1.08, W4 1.04, W5/Miss/Dropped/MineHit 1.00. Cubic remaining-time attack through 100 ms; full opacity through 220 ms; linear fade and 7 pt upward release through 380 ms, then hidden.
- Early/Late follows opacity only, retaining its original size and fixed slot. Preserve existing judgment labels, colors and signed offsets. With HUD animation enabled, unsuccessful judgments (Boo, Miss, Dropped, Mine) omit the old white-brightness pulse; positive judgments retain it. Disabling HUD animation preserves the legacy persistent text and brightness-only pulse during play.
- Reserve the judgment slot for peak font height and upward travel even when empty. This can increase the static HUD stack height compared with r1; neither animated font size nor alpha changes the row positions. Combo and milestone envelopes, feedback sound, scoring and note rendering remain unchanged.
- Clear transient judgment timestamps on non-playing updates, transport pause/seek/restart, and existing Feedback::clear paths. No historical animation on Replay seek. Both HUD animations use one sampled render timestamp. No config or dependency changes.

## Validation

Added three unit tests for judgment envelope peaks, phase boundaries, missing/future events, replacement and clearing, plus one real-engine integration test for hit/offset pairing, avoided mines, pause and restart. Extended existing Replay seek assertions. Rust build/tests and graphical checks require a local Rust/SDL environment; no Rust toolchain is available in the patch-generation container.

Suggested local commands:

```sh
cargo test --locked -p quatrill-app feedback::judgment_tests
cargo test --locked -p quatrill-app feedback::combo_tests
cargo test --locked -p quatrill-app game::tests
cargo test --locked -p quatrill-app ui::gameplay::tests
cargo run --release --locked -p quatrill-app
```
