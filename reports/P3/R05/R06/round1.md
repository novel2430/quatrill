# P3-R05-R6-r1 — Combo Animation

## Scope

- Ordinary scored combo increments: instant 1.18x scale, cubic remaining-time envelope, 110 ms.
- Every crossed multiple of 100: independent 1.35x scale, quadratic remaining-time envelope, 280 ms; warm-gold tint and one fading, expanding square-cornered outline. The displayed number always reflects the authoritative engine combo, not a delayed milestone counter.
- Scale is the maximum of the two envelopes, never a product or sum. A combo break cancels both. Held/MineAvoided and roll refreshes do not retrigger. No new sound, particles, or screen shake.
- Settings > Hit Feedback > HUD animation, default enabled; persistent `hud_animation` with serde defaults, restored by Gameplay reset. In this round only the new Combo motion is controlled; pre-existing Judgment brightness remains unchanged. Judgment animation is a later round.
- Standard and Minimal HUD use the same animation. Reserve the peak measured combo row height plus 12 logical points so the text, ring, and neighboring rows do not change their layout during the pulse. When disabled, use the previous static layout.
- Real-time nanoseconds from existing game feedback dispatch; independent of frame count and playback rate. Pause/seek/restart clear the transient state; historical replay catch-up reseeds from the current score without firing effects. Ordered judgments mirror the existing J4 combo rules for presentation, with an authoritative score reconciliation guard.
- No modifications to core scoring, note skins, receptor/particle rendering, replay serialization, database schema, or dependencies.

## Checks

Added four envelope/state tests, a real-engine batch/pause/miss integration test, and an Options persistence/defaults test; extended the existing replay seek test. The implementation has no per-hit queue and stores two optional timestamps and one observed count.

Independent numerical envelope and fixed-row geometry checks, strict whitespace check, and forward/reverse patch and tree verification run in the container. Cargo/rustc are unavailable here: Rust compilation and test execution, actual HUD spacing, timing/visual quality and frame-time impact must be verified locally.

Suggested local commands:

```sh
cargo test --locked -p quatrill-app feedback::combo_tests
cargo test --locked -p quatrill-app game::tests
cargo test --locked -p quatrill-app ui::gameplay::tests
cargo run --release --locked -p quatrill-app
```

Check ordinary stream, 99–103 combo, chord crossing, a miss during the gold pulse, replay seek and retry, Reverse, Minimal HUD and toggle off. R6-r2 (Judgment animation) remains deferred until r1 is accepted.
