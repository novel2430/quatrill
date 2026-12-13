# R05-R2 — Compact transport and aligned toolbar controls

- Replay seek buttons are icon-only; Play/Pause, Restart and Back/Quit show only their shortcut suffix. Full action descriptions remain in tooltips and widget metadata. Playback logic, menu actions and navigation IDs are unchanged.
- QDS compact toolbar height: 36 logical points. Library search, clear and sort; Scores search and clear; Replay transport and native speed selector use this sizing. Single-line editors use native TextEdit with centered text and adjusted frame margins. The native speed ComboBox uses scoped minimum interaction height, not the popup-height setting. No global spacing or other page layout change.
- Added a headless geometry regression test for actual response heights and centers, with 1-point rounding tolerance. Test locally via `cargo test --locked -p quatrill-app ui::widgets::tests`. Verify at the application's real font/DPI settings, including mouse/keyboard search and Replay speed popup.
- No Rust toolchain in development container; compilation and visual verification remain pending.
