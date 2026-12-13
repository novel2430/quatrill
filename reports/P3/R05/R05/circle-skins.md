# R05-R5 — Circle skins (feedback iteration)

Baseline: complete Block skins patch. Keep R05-R5 open.

- `circle-flat` keeps the previous Circle implementation; read legacy `circle` as an alias. Append three independent complete skins to the existing list without changing existing navigation indices. Default remains `block-flat`.
- Layered: upper light / lower dark outer band, solid inset center. Continuous layered hold body and round layered roll beads.
- Outline: transparent circular ring, hollow hold rails, ring roll beads. Receptor interior lights from existing input/hit/sustain state.
- Orbit: solid center, four static diagonal arcs, dashed outer hold rails, center axis or solid roll beads. Idle receptor uses a smaller dim core. No rotation.
- All three have smaller circular tails, circular X mines and release-chevron lifts. Existing palette, sustain state, judgment, hit timings, scrolling and replay logic remain unchanged. New special-note dimensions fit within the original Circle tap bounds.
- SDL and egui use shared geometry (`render/circle_skin.rs`). Fixed stack batches in SDL; 32 scanlines for full heads, 16 for small roll markers; no added dependency or heap allocation in the new gameplay geometry. Clip bodies, circle tail rectangles and partial beads to the visible span; patterns anchor to the actual tail.
- Tests added: tap geometry / shape identity, receptor states, special and tail bounds, visible body clipping, tail-anchored marks. Existing configuration roundtrip and static preview tests cover all eight skins.

Validation: strict git patch checks and forward/reverse tree comparison; separate numerical mirror checks for head bounds, overlap, receptor shape and tail anchor. Rust toolchain unavailable in the container; compilation, Rust tests, visual and FPS validation require local verification. The mirror is not a replacement for Rust tests.
