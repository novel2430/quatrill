# P3-R05-R4-R3 — Settings content redesign

Baseline: R05-R4-R2. Migrate Library, Controls, Audio & Display, Timing & Calibration, Navigation to independent modules using the QDS Settings components. NoteField and Hit Feedback stay on their existing UI until R4-R4.

## Changes
- Shared Setting Row explicitly allocates equal label/control columns across rows, stacks below 480 logical pt. Native text edits use the existing 36 pt toolbar helper. Row sliders keep native value editing and adjustment drafts, but avoid duplicating the row label; slider width adapts to available room.
- Library: path-based remove IDs, absolute and unique directory drafts, add/remove tool icons, separate Apply and refresh and immediate Auto preview. Screen still owns the scan and persistence. At least one directory must remain; add/remove/apply stay unavailable while scanning.
- Controls: responsive 1–4 lane input columns with stable IDs. Apply retains the same SDL validation. Move Gameplay defaults to a separate section with explicit inline confirmation; Escape, switching category, loss of focus or leaving Settings cancels the confirmation. Confirm calls the existing reset method and preserves timing offsets. No changes to reserved keys.
- Audio & Display: split Audio, Background / Video, Display; common rows and segmented controls; preserve present mode transitions, legacy combined mode note, conditional cap and all four presets, performance shortcut help.
- Timing: shared rows for both offsets and reset buttons (36 pt), preserve ranges, normalization, editor semantics, calibration launch and round-trip focus.
- Navigation: shared rows for both persisted flags and Keybindings; Screen continues to reset router on Vim change and save changed preferences.
- No dependencies or schema changes. Existing navigation IDs retained; two new IDs for reset confirmation. Ordinary UI logical rows follow declaration even if they wrap; key binding input columns follow the responsive grid.

## Validation
Added seven Rust tests covering directory draft validation, responsive key columns, invalid bindings, present-mode transitions, control-column alignment, reset confirmation/cancellation and preservation of timing offsets. Rust toolchain unavailable here; compilation, tests and UI require local verification. Git diff and patch forward/reverse checks performed separately.

## Local acceptance
- Library: directory drafts and remove last restriction, apply scan, preview, keyboard edit and long path wrapping.
- Controls: keys on one or more rows, invalid/duplicate/reserved key feedback, Apply, reset confirmation Cancel/Escape/Confirm, calibration offsets unchanged.
- Audio & Display: switch all three modes, cap and presets, legacy combined configuration, native slider edits and draft cancellation.
- Timing: both offsets and reset, calibration launch/back, scroll/focus memory.
- Navigation: immediate Vim and indicator toggles, help; restart persistence. Narrow content stacks labels above controls; wide content aligns columns. No Gameplay, Replay or NoteField regressions.
