# P1-R04 — Judgment & Wife3 (source delivery)

Base: user-supplied committed R03 archive (`rhythm-current(1).zip`). No new Cargo or native dependencies. Original renderer/audio labs still work without `--simfile`.

## Implemented

- Headless J4 engine with per-lane timestamp matching, nearest eligible notes (future on tie), inclusive W1–W5 boundaries, source-time divided by fixed music rate, deadline heap for passive judgments. Tap/hold/roll/mine/lift/fake/warp states. Holds have 250 ms release grace; rolls require new presses within 500 ms; mine early press window 75 ms and held-key check at crossing. These rules are an initial implementation, not proven Etterna parity. Combo is per-note W1–W3, not row-combo parity. No fail condition.
- Wife3 curve and weights ported from supplied Etterna `src/RageUtil/Utils/RageUtil.h`; constants from `GameConstantsAndTypes.h` and `Player.cpp`. License preserved in `licenses/Etterna-MIT.txt`. Major grade thresholds from `Grade.cpp` (midgrades omitted; theme major grade labels). Hit head +2 maximum; missed head -5.5; missed/dropped sustain -4.5; mine -7. Maximum excludes mines and sustain tails. Negative score allowed.
- Audio callback silent pre-roll (at least 2 real seconds before zero/first negative note) and post-roll through last note +1 real second or music end, whichever is later; restart uses a new audio epoch. Audio clock maps SDL timestamps; chart rate fixed per attempt. Current input sound and burst are restricted to successful head/lift judgments; existing key-down highlights remain. Hold/roll body state visible. F2 retries, Esc exits; Audio Lab pause/resume remains available, no resume countdown yet.
- HUD and final results; `--capture DIR` exports judgment events, accepted input edges, key clears, score summary (last attempt), in addition to R01/R02 metrics. Not a full replay format. 30 ms delayed passive advancement allows typical event queue jitter; late edges counted/rejected, not rolled back. Clock rejects tracked. Focus/UI-mode clear keys without judging lifts.

## Verify locally

```bash
cargo test -p quatrill-core
cargo test --workspace
cargo build --release -p quatrill-app
cargo run --release -p quatrill-app -- --simfile /path/to/chart.sm --chart 0 --buffer 128 --capture benchmark-output/r04-play
```

- [ ] Compile and unit tests pass; core tests cover reference curve vectors, inclusive windows, rate, chords, missed holds, mine, lift, roll, fake and advancement determinism.
- [ ] Play a familiar chart: correct key removes note; missed note expires; feedback only on valid hit. W1–W5, miss, combo and accuracy change.
- [ ] Hold and roll sustain/release; mine avoided/struck; lift release. Check restart (F2) resets score and clock and plays pre-roll.
- [ ] Finish song: Results panel appears, final score printed; capture files written on exit. Test at 0.8x and 1.5x using `--rate`.
- [ ] Test negative-offset chart and short audio relative to chart; pause and resume, focus loss.
- [ ] R06: cross-engine exact timing/scoring parity and long-run/audio physical timing validation.

## Verification at delivery

Git diff/check/apply validated against fresh archive; Rust compiler unavailable in delivery environment. C++ reference function compiled independently to obtain 8 J4 reference values; Rust unit tests contain these expected values but have not been executed. No GUI or CPAL execution. No claim of full Etterna parity. Known gaps: exact dense-note matching and sustain/mine/row combo rules, pause countdown, configurable offsets, autoplay, full replay, scoring grade polish, mine-specific effects/audio, X-mod, physical synchronization and buffer fallback. R01/R02 deferred checks remain deferred. Avoid adding unrelated changes until initial local gameplay validation.
