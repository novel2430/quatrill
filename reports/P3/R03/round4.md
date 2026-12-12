# P3-R03-R4 — Integration & Validation

Baseline: P3-R03-R3, including both R2 UI fixes. R1/R2/R3 accepted by the user. R4 is a small integration and regression pass; it adds no pages, libraries, database migration or diagnostics.

## Final interaction

- Settings has one TIMING & CALIBRATION section containing Global Offset, Visual Offset, individual Reset controls and Calibrate. Audio/display and timing are no longer mixed. Existing numeric controls accept typed decimal ms or drag, with the same +/-500 ms limits and 0.1 ms display precision. Equal-width value fields; labels wrap above the controls in narrow panels.
- Library's Song Offset uses the same control, directly after scroll speed and before Autoplay. It still addresses the selected chart's audio/timing identity, not an entire pack or a title string. No simfile modification.
- Reset gameplay defaults now preserves Global/Visual Offset; reset each timing parameter explicitly in its own section. Song offsets remain independent. This is an intentional behavior change to avoid losing a completed calibration while resetting visual/gameplay preferences.
- Calibration retains the accepted R2/R3 layout and modes. Apply routes through a shared normalized setter that changes only the selected offset. Back/Cancel/Discard do not apply a recommendation. No changes to calibration protocol or threshold, timing arithmetic, audio backend, engine, replay serialization or historical results.

## Automated regression

Run `bash tools/phase3-r03-check.sh /tmp/quatrill-r03-check` (choose a fresh output directory). It runs the locked workspace tests and release build, keeping logs; it does not launch the application. Added tests cover mode-specific application and TOML round-trip, reset isolation, calibration convergence when reapplying/retesting stable synthetic timing, and pause/resume/restart with combined offsets at five rates. Existing R1-R3 tests cover song identity, offset normalization, audio/visual sampling, rendering-only visual correction, replay snapshot recovery, legacy replays and navigation.

Verification in delivery environment: complete source baseline reconstructed from the user's P3-R02 archive plus R1/R2/UI fixes/R3; git patch forward/reverse checks, diff whitespace check and shell syntax validation. No Rust toolchain is available here; Rust tests and release build remain unexecuted. Independent formula calculations are not a replacement for native tests.

## Manual acceptance (pending on R4)

1. Settings: check the new timing section, decimal input, individual Reset, and Calibrate; verify the prior centered calibration layout is unchanged. Reset gameplay defaults with nonzero offsets; verify they survive.
2. Library: adjust one song, select its other difficulty (same timing/audio), then another song; reset and restart the app. Confirm the original SM/SSC files are untouched.
3. Audio: start, cancel, retry, complete, apply; with a nonzero initial Global Offset confirm recalibration converges rather than accumulating. Visual: test with audio-calibrated Global Offset, confirm only Visual changes, no sound. Both: cancel with Escape/Back/focus loss; confirm no residual audio and no new score/replay.
4. Play at 1.0x and another rate, pause/resume and restart. Try both signs of visual offset; judge on the unchanged clock. Save a nonzero combined-offset attempt, change settings and verify new and old replays (including seek). Confirm visual-only settings do not alter recorded judgment.
5. Check narrow/wide windows, available themes, normal playback after exiting visual calibration, and the existing score/replay/history flow.

Calibration is a player-dependent timing estimate, not a physical latency measurement. The existing sample quality limits and song identity path limitations remain as documented in R1-R3. Results-page adjustment, diagnostics, and live offset mutation are intentionally excluded. Mark R03 complete after native tests and manual acceptance.
