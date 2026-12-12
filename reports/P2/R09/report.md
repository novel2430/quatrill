# P2-R09 — Frame Stability & Diagnostics

Base: Phase02 snapshot `258339e5293e1b7e05f432366331b57e9625707d`.

## Motivation

R09-A's three 30-second CLI autoplay captures on a 60 Hz X11/OpenGL system showed similar VSync-on results with OBS closed/open (~59.6 application FPS and occasional ~33 ms intervals). OBS-on with VSync disabled and a 144 FPS cap was much more regular (~142 application FPS). The original subjective OBS stutter was not reproduced. This is evidence for investigating pacing/presentation, not proof of an OBS, compositor or driver fault.

## Implementation

- `pacing.rs`: explicit FPS caps use monotonic absolute deadlines, a sleep and short (150 µs) final spin. Missed deadlines reset the schedule without a catch-up loop. Idle, minimized, result transitions and cap changes reset pacing. VSync-only and unlimited modes do not use the CPU limiter. Existing CLI combined VSync+cap behavior remains available.
- `performance.rs`: non-interactive, QDS-colored square-corner overlay in the left gutter, clipped on narrow windows. Off by default at each song launch; F4 toggles during play, including pause. If F4 is a lane binding, use the first unused key among F4–F8 (shown in Settings, HUD and terminal). F3 remains pause; F2 remains retry. Overlay state survives retry within the same session, but it is hidden on Results. No config migration or score writes for diagnostics.
- Rolling recent frame samples: up to 10 seconds, maximum 10,000 samples; percentile/statistics refresh at 250 ms intervals, graph shows the most recent 120 intervals. Long frames are intervals at least 1.5 times the reference period (the slower of active VSync and explicit FPS cap; display period alone in unlimited mode). No percentile sorting, history recording or overlay drawing in normal production when both overlay and capture are off. Lab and explicit captures retain diagnostics.
- Query SDL display refresh and renderer VSync readback at session start and periodically while overlay is visible. SDL-reported VSync state is not proof of actual scanout/compositor timing. Unknown values are represented as unknown.
- Settings exposes VSync, Fixed FPS, Unlimited; fixed mode offers 60/120/144/240 FPS shortcuts and an adjustable cap. Selecting Fixed FPS from uncapped mode initializes it to 120. Old config fields, CLI flags, and default VSync-on/cap-zero remain intact. Legacy combined settings are displayed as such.
- Visual note time is sampled immediately before note drawing from already-polled audio anchors; apply the same chart offset, require running transport, matching epoch and a playing anchor, otherwise fall back to the prior frame's snapshot. No engine, scoring, input timestamp, audio output or offset rule changes. No extra clock extrapolation beyond the existing audio mapping.
- Capture CSV schemas unchanged. `work_ms` now includes the audio poll and transport observation before input processing; don't compare work values as exactly identical to earlier captures. Environment includes renderer VSync readback, SDL refresh, and pacing strategy. Frame intervals measure application loop starts; Present measures call duration, not display scanout.

## Local acceptance (pending)

```bash
cargo build --workspace --locked
cargo test --workspace --locked
cargo build --release -p quatrill-app --locked
./target/release/quatrill
```

1. Launch a song normally: overlay must not appear. Press F4 twice, verify it appears/disappears without pausing, clearing lanes or affecting scores. Test held F4 (no repeated toggle), F3 pause, F2 retry, Esc return, results, and a custom F4 lane binding. Check light and dark themes, small windows and resized window.
2. Compare VSync, Fixed 60, Fixed 120, Fixed 144 with the same chart, OBS scene and window. Run with OBS off and on. Check for tearing, subjective note motion, P95/P99/max and long-frame count. 60 Hz VSync reference: 16.67 ms, long-frame threshold 25 ms; 120 cap: 8.33 ms / 12.5 ms.
3. Use the provided `tools/phase2-r09-check.sh` for reproducible captures; leave the overlay off for baseline benchmarks. Verify audio/score regression using existing Phase1/Phase2 checks; direct CLI runs do not write library scores.
4. Do not promote a new default until manual validation. The VSync-only path can still miss refreshes; the CPU pacer cannot force actual display pacing or prevent scheduling stalls.

## Delivery validation

Static source review, diff whitespace check, shell syntax check and archive/patch verification only. Rust toolchain and a graphical/audio test environment were unavailable here, so compilation, unit test execution, screenshots and real benchmark results are pending. New unit tests cover deadline drift, overrun recovery, reset/mode changes, overlay window/threshold, shortcut collisions and refresh/cap reference selection. No Cargo dependency or lockfile changes.
