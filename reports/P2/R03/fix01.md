# R03 Fix 01 — HUD typography and SDL alpha compositing

Baseline: `quatrill-current.zip` plus `quatrill-P2-R03.patch`.

## Findings

- The R03 HUD uses fractional responsive font sizes and anchors, and shares the same egui renderer as the library.
- egui Color32 and its atlas use premultiplied RGBA. The egui-sdl3 0.4.0 Canvas painter uploads that data unchanged but chooses normal SDL alpha blending, which applies alpha again to RGB. This attenuates antialiased edges and can make light text appear thin or muddy. This source-level mismatch is confirmed; its contribution to the user's actual display has not yet been measured.
- The old painter also truncated clip origin and width separately, which could remove an edge pixel at fractional positions.

## Implementation

- Keep egui-sdl3's State and EguiRunOutput (event routing, platform handling, texture delta collection); use an application-local SDL mesh/texture pass with premultiplied blending, explicit linear sampling, and independently rounded/clamped clip edges. Retain one renderer and one present per frame. Native gameplay shapes retain their ordinary SDL blend mode. Do not change Cargo dependencies or user fonts.
- Probe SDL blend-mode support once; retain the prior blend mode on unsupported renderers and log the selection. `QUATRILL_UI_LEGACY_BLEND=1` forces the original alpha blend for comparison, but retains the clipping and HUD snapping changes.
- Round HUD font size and final aligned galley origin in physical pixels. Layout, color, and game timing remain otherwise unchanged.

## Acceptance

`cargo check --workspace --all-targets`, `cargo test -p quatrill-app ui_canvas::tests`, `cargo test -p quatrill-app hud_snap_pixels`, and compare the same chart/window in normal and legacy blend modes. Also check dark/light library themes, artwork transparency, scroll bounds, pause dialog and gameplay notes.

Patch application and arithmetic checked in the editing environment; no Rust toolchain or SDL3 runtime available here, so compilation, real GPU support and visual effect remain unverified.

References: https://docs.rs/egui-sdl3/0.4.0/egui_sdl3/ ; https://docs.rs/egui-sdl3/latest/src/egui_sdl3/canvas/painter.rs.html ; https://doc.servo.org/egui/struct.Color32.html ; https://wiki.libsdl.org/SDL3/SDL_BlendMode
