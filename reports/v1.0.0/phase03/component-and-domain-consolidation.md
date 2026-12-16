# Component and domain consolidation

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

## Outcome
Preserve UI/engine semantics while sharing genuinely equivalent components: QDS navigation/widgets, common chart plotting and Results presentation, native NoteField rendering and RGBA media frame parser, domain/analytics backfill primitives. No new framework or scoring/replay/schema change. R2 source inventory moved from 100 Rust files/17,923 lines/394 test declarations to 115/18,526/422; improved boundaries, not claimed net LOC reduction.

- One `render::draw_field` with explicit physical bounds serves gameplay, lab, calibration and static Settings preview. Typed `PreviewPaint` at original egui primitive position invokes native SDL drawing with clipped framebuffer coordinates; unclipped rectangle defines geometry. Restore premultiplied alpha and clip state afterwards. Preview uses a fixed synthetic chart and no Session/audio/extra texture. No pixel-identical preview promise.
- `quatrill_media::frame::{RgbaFrame, Limits, read, decode}` centralizes PAM format/checked payload length. Artwork 1024×1024; video 960×540; header 512 bytes. Single image rejects trailing bytes, stream EOF before header normal; incomplete payload/header fails. Shared pixel representation; queue/decoder policies retained.
- Shared strict chart/judgment alignment and backfill pipeline for Pattern/Timing; preserve stage-specific cache versions, missing/invalid behavior and legacy payloads. A shared pass is not proof of 2× speedup, and first-stage feedback may wait for the other stage.

## Evidence and limits
Intermediate authoring checked SQL in Python, static code/patches and added Rust regression tests; later final gate passed Rust workspace plus explicit FFmpeg fixtures. Native preview visual coverage and every existing user-cache state are not independently certified. Component unification was not an excuse to change algorithms or media budgets.
