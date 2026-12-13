# R05-R5 — Classic

Feedback-driven addition after Arrow Skins. Classic is a single peer skin, not a Gloss/Flat submenu. The approved Flat Fill prototype is the reference: a continuous symmetric rounded arrow silhouette, black outer band, pale inner band, flat configurable face. No sprite resources, gradients, new dependencies or animations.

- `classic_skin.rs`: shared AA triangles for all lane directions; solid bordered body and pointed tail (tip at the tail position in either scroll direction), tail-anchored double-chevron Roll marks, toothed Mine with dark center and X, gray double-chevron Lift, silver-gray idle Receptor. AA only interpolates edge coverage; each triangle has a constant tint. No per-note heap allocation in the geometry generation. Body alpha 210 for judged notes; ignored-note alpha preserved. Existing receptor pulse/scale and active sustain colors retained.
- `render.rs`: append `classic` ID and label without renumbering other options; route Gameplay/Replay through Classic only. Keep legacy skins and defaults unchanged.
- `settings/preview.rs`: same shape, body, special-note and idle receptor geometry, with reverse and configured Tap colors.

Validation: independent Python/Shapely port of the contour/triangle formulas checked five sizes (12, 24, 48, 100, 160) for head, chevron, tail, gear and disc; valid nested contours, no triangle area overlap or uncovered area per individual shape. Solid chevron and X also checked at three AA widths. Intentional special-mark overlays not included in the partition claim. Rust tests cover constant tint, winding, AA, clipping/direction and Roll marks; existing preference roundtrip and preview tests now include Classic. No Rust toolchain available here; compilation, in-game appearance and performance remain unverified. Geometry is more detailed than Arrow Flat; verify using the existing benchmark overlay if needed.

Remain in R05-R5 pending user feedback.
