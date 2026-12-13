# P3-R05-R4-R4 — NoteField & Hit Feedback

Baseline: R4-R3 plus Controls alignment fix. Keep the work limited to Settings.

- NoteField uses Appearance, Field Layout and Scrolling sections with common Setting Row, Segmented Control, Color Swatch and row slider components. Preserve the existing option ranges, NavId families, draft editor and immediate-save behavior. No new preferences. Beat/Lane swatches retain the existing RGB editor.
- Hit Feedback uses Visual and Sound sections; the four original settings remain. Volume is disabled for Off, with its stored value preserved. No changes to gain mapping, feedback or audio code.
- Static preview: egui Painter only, fixed 16:9 synthetic backdrop (up to 480 logical points wide); centered production-style lane geometry, receptor size and position, Arrow/Circle/Block, actual lane and five beat colors, opacity and Reverse. A small sample HUD differentiates Standard/Minimal. Draw after control changes, no new navigation target, texture, time source, audio, session or repaint loop. C/X-Mod speed is not visualized in a static sample. Arrow and Circle use smooth approximate geometry rather than the SDL strip rasterization; actual chart backgrounds, holds/rolls/mines and hit effects are not simulated. R05-R5 will own shared NoteSkin geometry.
- Split remaining UI from gameplay.rs into settings/notefield.rs, feedback.rs, preview.rs. Remove now-unused labeled SettingsNav slider wrapper; native slider and draft behavior unchanged.

## Validation
Static audit: all 15 original option fields and 16 NavId key families are retained. Four preview tests cover centered field and mirrored geometry, actual palette index mapping, arrow lane orientation, and read-only painter rendering. No Rust toolchain in the container; tests and real UI remain local checks. Patch forward/reverse and whitespace checks performed separately.

## Acceptance
- Switch Arrow/Circle/Block, Lane/Beat and edit any swatch; preview responds and committed preferences persist.
- Width, opacity, Reverse and HUD update preview. Speed mode and range remain unchanged; no continuous preview animation.
- Hit Feedback: visual intensity, dynamic checkbox, Off/Percussive and disabled volume; original gameplay behavior preserved.
- Tab/row navigation, edit commit/cancel, category memory, scrolling and resizing remain functional. Preview is not selectable.
