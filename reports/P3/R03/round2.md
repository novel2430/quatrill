# P3-R03-R2 — Audio Calibration

Base: current Phase03 R02 archive plus accepted P3-R03-R1 patch.

## Scope

- One new PageStack page, accessible from Settings, with Ready, Running and Results states. Visual mode arrives in R3.
- Finite PCM at the media crate's 48 kHz source rate: 120 BPM, 1 s silent lead-in, 8 warm-up clicks, 32 scored clicks, 21.25 s total. Same CPAL mixer and 128-frame request/fallback as normal Library gameplay; current music volume; no hitsounds or FFmpeg.
- SDL physical lane bindings and SDL event timestamps. Existing clock mapping supplies raw audible song time. Calibration-only covered-block query rejects stale/uncovered timestamps without changing gameplay's clock behavior.
- First non-repeat press per nearest beat, within ±200 ms raw time; warm-up, duplicate, invalid and missing taps do not contribute. Stop after the fixed PCM duration, independent of tap count.
- Current judgment error = raw tap error + current Global Offset. New offset = current offset − median judgment error, rounded to 0.1 ms. Mean, median, population standard deviation, count and adaptive 21-bin histogram. Apply enabled only with ≥24 accepted taps and SD ≤45 ms (initial heuristic thresholds, subject to real-device tests). The periodic stimulus cannot distinguish offsets separated by a whole beat and does not measure hardware-only latency.
- The running screen uses a continuous elapsed-audio progress bar, not per-tap or beat flashes; sample count is shown in results. Retry starts fresh. Cancel/Escape, Back, focus loss/minimize, stream/clock failures, stalled audio and application quit discard transient audio. Only Apply changes Global Offset via normal preference persistence. No score, replay, chart or song offset writes.
- No diagnostics, Results changes, or new dependencies. Final Settings layout remains R4.

## Checks

- Added Rust unit tests for PCM timing, sign with existing offsets, duplicates, warm-up, missing taps, quality gates, jitter, histogram counts, covered clock segments and navigation restoration. Rust toolchain unavailable in this container: these tests and compilation are not executed here.
- Independent Python reference: 666 offset/jitter combinations, four quality/boundary checks, and 40 beat frame locations. This is not execution of the Rust implementation.
- Patch generated from the R1 baseline using git diff; forward/reverse checks on a separate reconstruction.

## Local acceptance

1. `cargo test --locked -p quatrill-media` and `cargo test --locked -p quatrill-app`.
2. Settings → Calibrate → Start: audible clicks and no hit feedback, test ends even with no taps; custom lane bindings work.
3. Follow beats naturally; inspect histogram and suggestion. Retry; intentionally miss many beats (Apply unavailable).
4. Cancel via UI/Escape/Back, and switch focus during a test; no residual audio or settings mutation.
5. Apply a valid recommendation; Settings and app restart retain the value. Verify a normal game and prior Replay; score history unchanged by calibration.
