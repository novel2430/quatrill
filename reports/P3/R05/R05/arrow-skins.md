# R05-R5 — Arrow skins

Feedback-driven iteration; no transition to R06.

- Keep legacy Arrow geometry and settings index, rename display/serialized ID to Arrow Flat / `arrow-flat`; accept the old `arrow` ID. Append Arrow Layered and Arrow Outline as complete flat-list packs. No Chevron/Split/Double options.
- Replace the legacy triangular scanline head with a shared AA triangle mesh. Mitered contours preserve sharp corners; inner and outer alpha fringes use physical-pixel width with a small-size cap. Layered has strong light/dark edges and an inset face; Outline has a transparent core, filled only by existing receptor feedback.
- New packs have their own Hold/Roll, tail, diamond/X mine and lane-oriented release mark. Outline rail endpoints intersect the outer/inner arrow boundaries independently at each rail edge, accounting for lane rotation, scroll direction and active receptor scale. Tail is a shallow rectangular cap. Roll chevrons are anchored to the true tail, clipped to the body and decorative only.
- Share mesh submission with Circle (no change to Circle geometry) and static Settings Preview. No new dependencies, timing logic, external textures or shaders. Legacy special elements and Block/Circle appearance unchanged.

## Validation

Independent Python/Shapely checks on the source polygon constants verified area partition and valid triangles for head, diamond, tail, X, and chevron, across five sizes, with no gaps/overlap; 48 rail configurations (four lanes, three head scales, two directions and two rails) overlap the outer stroke without entering the hole. Added Rust tests for rotation/coverage, AA, receptor feedback, rail geometry and clipping; expanded config roundtrip test. No Rust toolchain in the container; build, Rust tests, visual and performance checks remain for local validation.
