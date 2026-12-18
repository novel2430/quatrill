# NoteSkin and hit feedback development

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

## Outcome
Expand flat choices to complete procedural skin packs: Block Flat/Layered/Outline; Circle Flat/Layered/Outline/Orbit; Arrow Flat/Layered/Outline; Classic. Keep original options compatible via canonical hyphenated IDs and legacy aliases (`block`, `circle`, `arrow`). Each pack covers tap, hold/roll heads/bodies/tails, mines, lifts and receptors. Classic adds StepMania-inspired outlined arrow geometry without copied textures. Layered/Outline/Orbit retain distinct geometry; roll decoration tail-anchored and clipped to visible span.

Use shared AA triangles/rectangle emission, cached unit directions and bounded batches (Circle SDL stack batch 1,536 vertices); no additional per-note heap allocations. Outline joins connect to ring stroke rather than center. Later the Settings preview switched from a parallel egui mesh to production native field rendering.

Ordinary combo pulse peaks at 1.18× for a 110 ms cubic envelope. Every crossed 100 combo uses a 1.40× milestone, 70 ms plateau and recovery through 250 ms; gold tint decays through 420 ms and outline through 350 ms. Use max, not sum/product, of envelopes; a break clears them. Judgment animation peaks at 1.15× for W1 and tapers by category, full opacity through 220 ms and fade through 380 ms. Skin-aware hit/receptor effects preserve scoring, visibility and audio timing. Time-based animation is independent of frame rate; pause/seek/restart clear transient effects. Procedural audio/visual effects remain independent controls. Default playback/presentation tuning simplified the feedback choices rather than introducing extra modes. Preserve established look across shared renderer refactoring.

## Validation and limits
Geometry, sustain and special-note tests were added with synthetic captures, including reverse and dense chart paths. Historical Full measured four tested skins stable at 120 FPS on a 60 Hz display (software frame timing). Not an exhaustive all-skin, all-density visual matrix or physical refresh measurement. See [benchmark](benchmark-and-performance.md).
