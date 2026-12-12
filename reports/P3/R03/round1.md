# P3-R03-R1 — Timing Foundation

Baseline: user-provided `quatrill-current(3).zip` (P3-R02 complete).

## Contract

- Global (`gameplay.offset_ms`, existing) and Visual (`gameplay.visual_offset_ms`, new) are real-time milliseconds. Song corrections are source-audio milliseconds. Each input is finite and bounded to ±500 ms; missing values are zero.
- Positive offsets advance chart time relative to audio. At recorded rate `r`, the effective real-time judgment offset is `G + S/r`; the source judgment shift is `(G + S/r)*r/1000` seconds. The legacy `G*r/1000` operation order is preserved when `S=0`. The render-only shift is `V*playback_rate/1000` seconds, including relative replay viewing speed. The playback speed selection and audible clock can briefly differ while a rate command is queued; this affects visual presentation only.
- The judgment engine, journal, HUD/progress and MV do not receive visual correction. Feedback and judged-note visibility remain tied to the actual engine state, so extreme visual settings may look unnatural. No change to Wife3 or chart IDs.
- New records store the effective real-time judgment offset in the existing `scores.offset_ms` field; snapshot TOML stores the three components and effective value. Replay restores the recorded effective value without recomposition; current visual preferences affect rendering only. Rate-dependent replay bounds accommodate the combined range (up to ±1500 ms at 0.5x). No database migration or engine version bump.
- Local song keys hash the canonical directory, resolved audio path and resolved timing segments/offset using the same resolver as chart compilation. Different note patterns share corrections if audio and timing match. Independent timing/audio are isolated. Corrections are not content-addressed audio fingerprints: moving the directory, renaming audio, or changing timing can create a new key; replacing audio at the same path is not detected. Refresh the library after external file edits. Original SM/SSC files are never modified.
- `library-ui.toml` persists `[song_offsets]`; resetting to zero removes the entry. Lookup is cached for the selected chart and re-read on launch; failure safely falls back to no song correction. Existing preferences remain readable. Simple numeric controls (click to type, drag to adjust, Reset) allow real-device testing before final UI integration.

## Scope / tests

Added Rust tests for offset conversion/limits, exact legacy expression, rendering independence, preference roundtrip, SM/SSC identity and combined-offset SQLite/Replay roundtrip. Existing core, content, media, replay and score tests should be run as regression. No calibration page, diagnostics, Results suggestions, or in-game adjustment in this round. No new dependencies.

Container verification: source review, independent Python arithmetic checks, git diff whitespace check, clean forward application and reverse check. Rust toolchain and SDL device are not available in this container; Rust tests and visual/audio behavior are unverified until local execution.

Suggested commands:

```sh
cargo test --locked -p quatrill-core
cargo test --locked -p quatrill-content
cargo test --locked -p quatrill-app
cargo run --release --locked -p quatrill-app
```

Manual: preserve current Global Offset if already calibrated; test the zero baseline, then set visual to ±50 ms, play at 1.0x and 1.5x, restore it. Set a song correction and switch difficulties and songs, restart the app to verify persistence. Save an attempt with nonzero global/song, change both settings, replay and confirm VERIFIED, including an older record. Test Watch replay immediately from Results and via Scores. Restore preferences after testing. Back up `library-ui.toml` and `scores.db` before testing if desired.
