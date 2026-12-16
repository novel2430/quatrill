# Keyboard navigation and input ownership

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

## Outcome
Implement shared logical cursor and keyboard-first navigation across Library, Scores, History, Results, Settings, calibration and replay. Cursor identity is stable by domain ID, not pixel position or transient row index. Selected, hover, active and editing are distinct; square focus outline causes no layout shift. Mouse transfers focus on interaction, hover does not.

Directional arrows/hjkl stay in current group; explicit rows and virtual lists define motion. Tab/Shift+Tab cycle available groups, skip disabled/empty; Home/End, gg/G and page motions support long lists. Business actions can transfer groups; geometry cannot. Restore parent NavFrame on Back; root Escape is a no-op. Vim toggle gates Vim-only shortcuts, not standard keyboard navigation.

Exclusive editing (text/IME, numeric draft, popup) owns input before ordinary navigation or transport. Escape cancels edit before Back; modal/draft keys do not reach F2/F3 or gameplay. Physical lane events retain SDL scancodes/timestamps, key-up and focus-loss clearing; gameplay and running calibration exclude menu motion. Focus loss clears composition, queued commands and editing; stable chart IDs avoid stale selection after refresh. Mouse drag moves logical focus without duplicate activation.

## Validation
Tests for logical rows, virtual lists, group cycles, modal ownership, focus rollback, stable IDs and parent restoration. The original design spec included proposals that were not independently established by the spec alone; the later runtime refactor preserved navigation semantics. Final workspace regression passed, with actual manual coverage limited as recorded in [release validation](release-candidate-validation.md).
