# P1-R01 — Delivery / acceptance record

Status: source implementation delivered; **local compilation and acceptance pending**.

## Static delivery
- Workspace with four crates and pinned direct rendering dependencies.
- SDL3 / egui shared canvas, synthetic four-lane render, style and speed controls.
- SDL key down/up timestamps, repeat suppression, focus loss reset, input feedback.
- Native texture, resize-aware rendering, debug UI and separate UI/game input.
- VSync request, frame cap, event-driven idle path and bounded CSV capture.
- Pure helper tests and frame statistics test (not executed here).

## Local acceptance
- [ ] `cargo build --workspace` and release build pass; commit Cargo.lock.
- [ ] `cargo test --workspace` passes.
- [ ] Native SDL texture and egui fonts appear simultaneously with moving notes.
- [ ] Arrow/Circle/Block, reverse, density and speed change normally.
- [ ] DFJK single presses, simultaneous four presses, long holds and rapid re-presses give correct feedback; repeat doesn't increase count.
- [ ] Alt-tab while holding keys clears lane state; no stuck lanes.
- [ ] F1 UI mode: typing DFJK does not trigger lanes; copy/paste and IME work; F1 returns to game mode.
- [ ] Resize window, maximize, move between DPI settings; no clipping or mismatched pointer coordinates.
- [ ] Record native Wayland results if available.
- [ ] Record native X11 results if available; distinguish from XWayland.
- [ ] Record VSync-only at monitor refresh, and capped/no-vsync results; report P50/P95/P99.
- [ ] Animation disabled: GUI remains responsive; measure CPU externally (e.g. top/pidstat); no continuous render loop when no repaint is requested.
- [ ] No SDL or adapter errors in logs; inspect requested vsync status.

144 Hz target corresponds to ~6.94 ms frame intervals. The acceptance target applies only to appropriate hardware/display configuration; no measured performance is asserted. Record failures rather than marking skipped tests passed.

## Known limits
- Container has no rustc/cargo and cannot resolve crates.io; Rust build, unit tests and display behavior have not been verified.
- System SDL ABI may not match Rust binding. Default bundled source build is chosen provisionally.
- The adapter's text input/clipboard/HiDPI behavior needs actual session tests. Input mode is a debug switch, not full Vim navigation.
- No production audio clock or judgment; this round's timing is synthetic. Captured inputs are debug lane edges, not production replays; focus resets aren't encoded as synthetic key-ups.
- Visual pulses are input feedback, not hit judgments. Final note styles and effects are subject to later tuning.
- Frame cap uses OS sleep and may overshoot; record actual pacing. VSync request does not prove compositor presentation timing.
- Reference repos and actual music packs are not shipped. No final license chosen for original project code.

## Delivery-side checks

- TOML syntax parsed with Python tomllib: PASS.
- Shell script syntax (`bash -n`): PASS.
- Python summary on synthetic CSV fixture: PASS.
- Rust compilation / Rust tests / GUI runtime: NOT RUN.
