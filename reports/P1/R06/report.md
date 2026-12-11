# P1-R06 — Engine Integration (source delivery)

Base: rhythm-current(3).zip (post-R05). No new dependency, no changes to Wife3,
judgment rules, audio effects, or the established visual feedback style.

## Delivered

- Explicit CPAL buffer request first; try larger standard buffers then default
  only when opening or starting a stream fails. Keep backend-default diagnostic
  mode when no buffer is requested in the non-chart audio lab. Immutable PCM is
  shared across retries, and the requested/selected buffer is logged separately.
  A successful stream open is not proof of glitch-free playback or actual size.
- Optional X-style scroll: `--xmod 2.0`, or switch C/X in Render Lab. Uses RSSP's
  current beat, SCROLLS displayed beat and SPEEDS multiplier. 64 px/beat at 720p
  and 1x is this prototype's spacing convention; X is not pixel-for-pixel Etterna
  ArrowEffects parity. Spatial index handles descending coordinates; hold bodies
  use straight segments between endpoints, not segmented curves through reversals.
  Zero multiplier uses a bounded time neighborhood. C-style remains default.
- `--offset-ms N` (-500..500, default zero): positive advances chart time by
  N real milliseconds relative to audio; negative delays. In source coordinates
  `chart_time = audio_time + offset_ms * rate / 1000`. Rendering and judgment
  share this correction; chart, audio and MSD data remain unchanged. This is a
  per-launch global offset prototype, not persisted settings or visual-only calibration.
- `--autoplay`: unranked synthetic presses/releases through the actual judgment
  engine, including hold/roll/lift. No synthesized hit audio or physical-input
  latency samples; normal manual feedback is unchanged. Complex overlapping or
  ambiguous notes may be imperfect. Autoplay does not force 100%.
- F3 pause/resume, F2 retry resets engine and autoplay at playback epoch boundary;
  optional `--exit-on-complete` saves capture and exits after settlement.
- `chartcheck auto` / `scan-auto`: compare events, points, finalization and late
  edges for identical synthetic inputs at direct, 60/144/240 FPS dispatch cadence.
  Skips idle frames; not a GUI frame-pacing benchmark or Etterna oracle. Imperfect
  charts are recorded separately, not hidden or counted as perfect.
- `tools/phase1-check.sh` captures locked build, workspace tests, parser and MSD
  scan, synthetic judgment regression at 0.8/1.0/1.5x. Exit nonzero on build or
  determinism/settlement errors; imperfect auto scores need manual inspection.

## Local acceptance (not run by author)

- [ ] `cargo test --workspace --locked` and `cargo build --release --workspace --locked`.
- [ ] Known chart: manual and autoplay complete, notes/holds/score settle.
- [ ] X/C toggle, BPM change, stop, reverse, pause/resume and F2 reset.
- [ ] Offset +/- 40 ms and nonstandard rate (verify sign by watching chart position).
- [ ] `bash tools/phase1-check.sh "$HOME/.local/share/etterna/Songs" 500`.
- [ ] Review imperfect autoplay cases (do not treat all as engine failures).
- [ ] Real-device buffer fallback behavior, Wayland and X11 rendering.
- [ ] Long-run 128-frame audio test (deferred by user; may remain explicit debt).
- [ ] Independent full Etterna timing/judgment/serialization parity.

## Known debt / scope

FFmpeg process decoder, linear resampling, physical output latency calibration,
full reference parity, X-Mod extreme cases, pause countdown, robust device loss
and complete input replay remain pending. No Phase 2 UI or sound tuning in R06.
No Rust compiler or audio/GUI device available in author environment; only patch
and shell/static checks performed there. Phase 1 tag requires local acceptance;
any deferred checks should be noted in the tag/report rather than marked passed.
