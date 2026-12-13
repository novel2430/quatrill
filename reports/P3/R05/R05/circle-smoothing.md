# R05-R5 — Circle smoothing and Outline joins

Feedback-driven update after `circle-skins.patch`. No new NoteSkin or settings.

- Replace fixed rectangle scanlines for all four Circle heads/receptors, and custom Circle tail rings and roll beads, with shared triangle geometry. SDL uses untextured `SDL_RenderGeometry`; the preview uses an egui mesh. The radius and hit center are unchanged. The adaptive 24/36/72-sided contours have approximately one physical pixel of alpha feathering at external/internal ring boundaries; Orbit arc caps also feather. Layered keeps its existing tint values and uses a narrow transition at the concentric seam.
- The geometry uses cached unit directions and a bounded stack batch of 1536 SDL vertices, with no additional per-note heap allocation in gameplay. Triangle count is higher than the old scanline renderer; actual frame time and anti-alias quality require a local run on the target renderer.
- Outline Hold/Roll rails connect to the stroke of the head and tail rings, not their centers. The join is calculated from the true endpoints, rail position and ring radius before viewport clipping. Active heads follow the existing receptor scale; Reverse and negative scroll directions use the true spatial direction. Roll beads are trimmed outside both endpoint circles; overlapping/very short endpoints do not generate inverted rails. Existing colors, timing, input feedback and pattern anchoring are preserved.
- Block and Arrow geometry, Circle Flat's legacy rectangular special notes/body, and configuration IDs are untouched. The existing Mine/Lift symbols inside custom circles retain their geometry. No dependencies, shader or texture resources added.

## Verification

- Reconstructed the baseline from the R04-final archive and all R05 patches through Circle Skins.
- Seven Rust geometry tests cover coverage ramps, transparent holes, orbit gaps, receptor feedback, special/tail clipping, rail joins in both directions and active scales, roll bead clearance, viewport bounds and stable tail-anchored patterns. These are not executed in this container (no Rust toolchain).
- An independent Python numerical mirror verified radial coverage (0.5 at the nominal outer/inner boundary), four Orbit gaps, bounds, sampled chord error, and ring join positions for both directions and three active scales. This is a mathematical check, not a Rust compile or renderer test.
- Patch forward/reverse and tree equality checked against an independent baseline copy.

Local checks:

```sh
cargo test --locked -p quatrill-app render::circle_skin::tests
cargo run --release --locked -p quatrill-app
```

Compare circle edges against the previous version, play Outline Hold/Roll in normal and Reverse, and compare the benchmark overlay in dense charts. Still in R05-R5.
