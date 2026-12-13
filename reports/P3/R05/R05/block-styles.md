# R05-R5 — Block style additions (feedback iteration)

R05-R5 remains open until user explicitly closes it. No fixed sub-round plan.

- Flat Note Style selection: Arrow, Circle, Block Flat, Block Layered, Block Outline.
- `block` is a deserialization alias for `block-flat`; new serialization uses canonical hyphenated IDs. Default remains the old Block rendering, with the original rectangle formula unchanged.
- Layered uses five non-overlapping rectangles (highlight, center, darker sides and bottom). Outline uses four borders and a narrow center line; interior is transparent. Both preserve the original overall width, height and center. Palette-derived color tint, with SDL alpha retained.
- Only Tap and synthetic notes use the two new styles. Existing hold/roll heads and bodies, lift, mine, fake and receptor appearance remain unchanged relative to the base style. No timing, scoring, feedback or animation changes.
- The new styles share normalized rectangles and tint helper across SDL and static egui preview; old shapes retain their original render code. Settings uses a flat vertical choice list with one logical row per item; diagnostic lab exposes the same choices.
- Added tests for legacy config and round-trip, bounds/non-overlap/tint, receptor/special-head fallback. Existing preview test covers all five styles.
- Rust compile/runtime validation must be performed on the user's machine (no Rust toolchain in this container). Thin outline visibility at low resolutions needs visual feedback. No measured performance claims.
