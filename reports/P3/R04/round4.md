# P3-R04-R4 — Settings & Calibration

Baseline: P3-R04-R3, after the accepted R2 structured-navigation amendment. No dependencies, schema, scoring or timing algorithm changes.

## Implemented

- Shared `Menu::finish_ordered` accepts an explicit page-specific group cycle. Mouse origin is tracked separately so the settings adapter never replays a mouse action as a keyboard activation.
- Settings: Toolbar → Appearance → Songs Directories → Preview → NoteField → Lane Keys → Hit Feedback → Background → Audio / Display → Timing & Calibration → Keyboard Navigation → Notice. Default Appearance. Each group declares logical rows. Themes and paths use stable IDs. Disabled controls are registered as disabled; conditional controls appear only when applicable. Keyboard focus reveal uses the response's scroll target.
- Keyboard activation of ordinary controls is resolved against the current registry and consumed by the corresponding widget on the next UI draw. Existing mouse behavior uses the same widget helper. Keyboard edits are isolated drafts; native mouse text and numeric controls remain available and capture their prior value for Escape. Native slider text-focus capture is heuristic and needs actual egui/SDL testing.
- Enter opens an egui modal for keyboard text, offset, slider adjustment, and RGB edits. Enter/Apply commits, Escape/Cancel discards; number validation rejects NaN/Infinity and bounds the value. RGB swatches now open the shared RGB editor on mouse or keyboard (hex input and mouse RGB sliders) rather than the original native color popup.
- Calibration Ready: Toolbar → Mode Selection → Actions → Notice (when present), default Start. Audio/Visual selection transfers to Start. Running is exclusive; original timestamped input/Cancel/Back remain unchanged. Results default Apply if valid, otherwise Retry. Apply/Discard/Cancel return to Ready/Start. Calibration changes only the selected offset on explicit Apply.
- Navigation preferences stored under `[navigation]` in library-ui.toml (`vim = true`, `indicator = true` defaults). Applied to library/history/settings/calibration and passed separately into session menus; standard keys remain available. No change to gameplay options snapshot. F1 (standard) and ? (Vim) open shared modal help in normal menus; Enter/Escape closes it. No help or navigation indicator in active gameplay/calibration. Session help does not pause replay or countdown.
- Mode indicator in library/settings, history, calibration ready/results, and session menus. It is optional, not a new navigable target.

## Tests added (not executed in the build environment)

- Explicit group cycle order and skip disabled groups.
- RGB and numeric validation, bounded adjustment, text/IME route, adjustment cancellation, no Tab group cycle while editing.
- Legacy navigation preferences default and persistence round trip.
- Session Vim-disabled standard navigation and help.
- Calibration exclusive-to-results transition and invalid report fallback.

## Local validation needed

Run `cargo test --locked -p quatrill-app` and `cargo run --release --locked -p quatrill-app`. Verify settings focus/scroll, each dynamic section, text and clipboard/IME, native slider and offset mouse edits, keyboard draft cancellation, theme reload, path management, keyboard bindings, RGB swatches, no calibration record writes, calibration start/cancel/result/apply/retry, global Vim disabled and indicator hidden in all pages, F1/? help, replay and gameplay isolation. No Rust toolchain in the artifact environment, so compilation and runtime have not been verified. R5 will perform cross-page regression and any UI fixes.
