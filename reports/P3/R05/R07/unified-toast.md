# R05-R7: Unified feedback

Baseline: current(7) + fixes-01-02 + fixes-01-02-test-fix + toast-02-03-04.

- Shared queue: semantic success/warning/error bar, four-second lifetime, bounded and deduplicated; Library and live Results share one queue. No toast in active Gameplay or calibration. Existing session-error priority retained.
- Remove old inline Notice panels and Dismiss navigation groups. Technical errors log to stderr; concise status/empty-state/progress remain in the normal UI. Preview/art failures log only.
- Settings: validate key drafts; success only after preferences are written, including unchanged valid drafts. Reset preserves timing. Theme reload reports warnings or success; directory validation warns. No notifications for routine adjustments.
- Library: startup scan success silent; manual success only after scan, reload and preference save succeed, and no root failed. Root warnings once per scan; completed scan metrics log to stderr. Clear progress after finish/failure.
- Calibration: explicit application success only after saving; start/interruption/focus-loss failures notify once. No changes to measurement protocol.
- Scores/history: use last valid snapshot on refresh failure; unknown initial counts display a dash. Results: preserve Not saved and replay verification status, notify save/replay/history failures. Replay preparation failure returns to Library with specific feedback.
- Profile: explicit refresh reports current tab query result (not completion of analytics worker); avatar reports success only after async worker completes. Existing per-stage analytics failures and audio watchdog use the same queue.
- No fullscreen, new dependency, schema change, or gameplay/scoring change.

Validation in this environment: strict patch application, forward/reverse tree equivalence, source-level integration assertions. Rust toolchain and actual SDL/egui environment unavailable; compile, unit tests and pointer/focus/render checks must run locally. Existing toast tests updated for typed messages; new semantic queue test and existing reset test assertion added.
