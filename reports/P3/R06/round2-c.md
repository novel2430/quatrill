# R06-R2-C — Unified Rendering & Media

## Baseline and scope

R1-F archive `quatrill-current(8).zip` plus the exact R2-A and R2-B patches, both locally accepted by the developer. This is the third of four R2 rounds. No dependency, database schema, score, replay, frame scheduling, audio, or Activity changes.

## Implementation

### One NoteField renderer

- `render::draw` remains the full-window entry used by Gameplay, Visual Calibration and Debug Lab. It performs the existing SDL state reset, then calls `draw_field` with full-output physical bounds.
- `FieldBounds` / `FieldGeometry` express an offset and physical size. Normal and Lab geometry are retained. The common body starting at palette initialization, including chart culling, skin dispatch, sustain, receptors, feedback and synthetic Lab branch, is byte-identical to R2-B.
- `PreviewPaint` carries only a render settings snapshot. A lazily constructed, constant 120 BPM in-memory chart and its scroll index supply a fixed eight-note example: five beat palette entries, four lanes, Tap/Hold/Roll/Mine/Lift. A fixed C-mod framing speed is deliberate: this appearance preview is not a transport simulation. It does not initialize Session, judgment, audio, a window or textures. The same renderer draws its neutral background and the playfield; HUD text is still egui.
- `ui/settings/preview.rs` keeps the layout reservation and text overlay, but removes its separate skin dispatch, geometry, egui mesh generation and sustain/special-note rendering.

### Native paint integration

- The egui SDL painter recognizes one typed `PaintCallback` payload (`PreviewPaint`); unknown callbacks continue to be skipped. Native paint runs at the original location in the tessellated primitive sequence. There is no new pass, intermediate texture, backend-specific OpenGL call or general callback framework.
- Bounds use independently rounded physical endpoints. Clip is the intersection of the logical callback rectangle, egui clip, and framebuffer. Crucially the unclipped bounds define layout, so scrolling cannot resize the field. Empty or invalid regions are skipped.
- The native pass draws in absolute framebuffer coordinates with straight-alpha Blend. It does not change viewport, scale or target. The painter restores premultiplied alpha when enabled, invalidates the cached clip, and continues drawing later egui meshes even if the preview reports a drawing error (unless restoring renderer state itself fails). Final clip/blend cleanup and texture freeing remain unchanged.
- Native antialiasing, fixed pixel thicknesses and the example note locations may differ from the old egui preview. This is intentional under the approved visual flexibility. Real backend behavior must be checked on the developer's machine. No claim of pixel parity.

### One PAM parser and RGBA frame representation

- `quatrill_media::frame::{RgbaFrame, Limits, read, decode}` owns the bounded header parser, magic and format validation, checked payload length, and shared pixel representation. A streaming frame reads exactly its payload; single-image decoding rejects trailing data and reuses the existing buffer. EOF before a header is normal only for a stream. Incomplete/oversized headers and short payloads fail. `ENDHDR` must be a complete line; CRLF is also recognized.
- `Artwork` is now an alias of `RgbaFrame`; `video::Frame` owns the same representation plus PTS. The background texture upload uses its dimensions and bytes. Existing artwork candidate/cache logic and avatar on-disk PAM format are unchanged.
- Limits remain 1024x1024 for artwork, 960x540 for video, and 512 bytes for PAM header. The finite decode supervisor, FFmpeg filter settings, video timestamping, queue/backpressure and cancellation policies are unchanged. The two small entry-point adapters only select the consumer's limits and add timestamps; they are not duplicate parsers.

## Tests

Existing preview geometry/palette tests are migrated to the native sample; all 407 R2-B test declarations remain. Eight new declarations (seven ordinary, one ignored FFmpeg integration) bring the total to 415:

- Full-window geometry equals old Gameplay and Lab formulas at several sizes and both directions.
- Preview options preserve style, lane/beat colors and reverse while fixing sample transport.
- Native region preserves physical layout under fractional DPI and partial clipping; rejects empty/invalid bounds (two tests).
- Streaming/owned PAM decoding equivalence including consecutive frames and EOF.
- Consumer-specific bounds, exact payload and truncated payload handling.
- Malformed/oversized header and exact end marker handling.
- Optional `ffmpeg_fixture_rgba` uses real FFmpeg two-frame image2pipe output and compares both read modes and alpha.

## Verification and limitations

Static work performed in the editing environment: exact R1-F + A + B reconstruction, unchanged shared draw body comparison, no old preview skin painter or second PAM header parser, Git whitespace and lexical delimiter checks, independent forward apply/tree and reverse apply/tree checks. Local FFmpeg generated two complete identical 16x8 RGBA PAM frames with opaque alpha for the optional fixture; this verifies the fixture input, not execution of the Rust tests.

Rust toolchain is absent in the editing environment. Rust build/type checking, tests, real SDL callback execution, UI screenshot/scroll/DPI checks, video playback and runtime performance remain unverified until local acceptance. No SDL Render Target Texture fallback added: direct callback is the chosen implementation and must be validated before deciding if any fallback is needed. Existing SDL Renderer backend selection remains intact (OpenGL/Vulkan/etc.).

Baseline Rust source: 109 files / 18,185 lines / 407 test declarations. After: 110 files / 18,270 lines / 415 test declarations. Net +85 lines including tests. The old Settings preview file is reduced from 204 to 54 lines. No dependency changes.

## Local acceptance

```bash
git apply --check ~/Downloads/quatrill-p3-r06-r2-c.patch
git apply ~/Downloads/quatrill-p3-r06-r2-c.patch
./tools/phase3-r06-r1-baseline.sh benchmark-output/r06-r2-c --capture
cargo test -p quatrill-media --locked ffmpeg_fixture_rgba -- --ignored
```

Send `short-summary.tsv` (script prints it). Keep capture window focused. R1-F comparison: gameplay 120 FPS, frame interval P99 8.527291 ms, work mean 0.130843412 ms, work P99 0.348648 ms, note render P99 0.018229 ms, audio mapping P99 0.401502 ms, no audio error/drop counters. Renderer P99 8.599717 ms. Short synthetic capture is not a high-density or long-run performance guarantee.

Minimal manual acceptance: Settings NoteField switch Block/Circle/Arrow/Classic, Lane/Beat, Reverse and width; scroll the preview partially out of view and verify no UI bleed or overlay corruption. Start one song (prefer a video background if convenient), check Gameplay appearance and return. If using Vulkan as well, optionally repeat the short Settings check with `SDL_RENDER_DRIVER=vulkan` (not required for the baseline OpenGL run). No new R2 sub-rounds; R2-D follows local acceptance.
