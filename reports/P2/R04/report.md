# P2-R04 — Hit Feedback Implementation

Baseline: user-supplied R03-complete `quatrill-current(1).zip` (default field width 0.30). Scope: Roadmap v0.1 R04 / Feature Specification B M06; R05 remains the experiential tuning stage.

## Implementation

- Input press timestamps and held state drive the receptor regardless of judgment; manual press does not wait for chord detection. Autoplay observes accepted engine edges.
- Judgment events are consumed once via a cursor, including passive mine events. Successful heads and mine impacts get distinct audio and visual feedback. Valid roll re-press counters are recorded by the engine without changing scores/deadlines; roll sustain re-press is visual only. Active hold/roll state is read in O(1) per lane.
- Fixed per-lane burst slots, time-based quadratic decay, local afterglow, low-alpha lane flash, at most 4 particles per lane. Drawn behind incoming notes; particles move away from the incoming direction. Feedback is cleared at retry/epoch changes and pause; production effects are suppressed outside Running. Visual intensity 0 retains basic press feedback. Judgment gets a brightness pulse, not movement; Combo Pulse is excluded per M06.
- H0 basic visual, H1 enhanced visual, H2 enhanced visual + sound, H3 enhanced visual + sound + dynamic. `QUATRILL_FEEDBACK_MODE=H0|H1|H2|H3` overrides the mode at session creation; restart the program to change this override. Normal default H2; Dynamic checkbox selects H3. Sound Off/volume and intensity remain respected under override. H3 uses already-arrived same-row lanes within 35 ms, 70 ms distinct-row / 95 ms lane density thresholds and judgment quality. No delay waiting for additional keys. Parameters are provisional.
- Existing three synthesized sounds retained with a short tail fade; distinct low-frequency mine sound added. Four 55 ms mono sample buffers generated before the audio callback. Fixed 32 voices with existing stealing policy, bounded command queue, per-voice gain and continuous soft knee on effect bus. Music remains at existing 0.72 headroom multiplier. For normalized music, effect bus is bounded by 0.28; final safety clamp and telemetry remain for overshoot. Pause/retry clear voices. No new dependencies.
- Gameplay preferences: visual_intensity (0.75), hit_sound (percussive), hit_volume (0.35), dynamic_feedback (false). Old TOML loads via serde defaults, existing R03 layout and note field width preserved. No new external skin, audio file import, background video or score changes.

## Test procedure

```
cargo check --workspace --all-targets
cargo test --workspace
cargo build --release -p quatrill-app
QUATRILL_FEEDBACK_MODE=H0 target/release/quatrill
QUATRILL_FEEDBACK_MODE=H1 target/release/quatrill
QUATRILL_FEEDBACK_MODE=H2 target/release/quatrill
QUATRILL_FEEDBACK_MODE=H3 target/release/quatrill
```

Use the same song/chart/rate/speed in all four runs; keep Visual intensity >0 and Sound not Off when comparing. Check empty presses, single/double/quad hits, jacks, dense alternating streams, held keys, rolls, mines, Reverse, all 3 note styles, retry and pause. For a direct CLI capture use `--simfile FILE --chart N --capture DIR` with one directory per mode; capture includes existing frame, audio and judgment diagnostics. Autoplay sounds are dispatched when the main thread processes the judgments, not scheduled sample-accurately; this is a presentation path and does not change judgment times.

## Validation and limitations

- Added 10 Rust tests across app feedback/game/UI, core roll observation and media mixer. Tests are not executed in the authoring container (no Rust toolchain).
- Equivalent Python DSP sweep: 2,268 cases across 3 sample rates, 4 waveforms, 7 simultaneous voice counts, 3 gains, 3 hit volumes and 3 normalized music levels; peak 0.999381, finite and <=1. This is not a CPAL or acoustic latency test.
- Actual SDL3 rendering, physical input latency, audio quality, clipping on real tracks and FPS require local verification. H3 density is a lightweight recent-hit heuristic, not chart-wide prediction; multiple autoplay events in one frame can collapse visual transients on a lane. Voice stealing may occur under extreme overload; bounded memory is not proof of no audible artifacts.
- Scope does not include final default tuning (R05), arbitrary effect editors or full audio settings (R07).
