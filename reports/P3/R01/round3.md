# P3-R01-R3 — Replay experience

## Scope
- Replay-only QDS bottom dock: status, original rate, source-audio position/duration, seek slider, pause/resume, +/-5 source seconds, restart, viewing speed and exit. The slider commits on release, not on every drag frame. The lead-in is included in the timeline.
- Space/F3: pause/resume without the gameplay countdown; Left/Right: seek; F2: restart; Esc: exit. Manual gameplay retains its countdown and input isolation.
- Viewing speed is a relative multiplier, with 0.50–2.00x candidate choices constrained by the existing mixer effective-rate range 0.50–2.00x. Original Music Rate, offset, MSD, chart scroll geometry and judgment engine remain unchanged. Audio pitch changes with playback speed, as in the existing mixer.
- Seek pauses intentionally. The audio callback consumes one `SeekPaused` command, clamps source cursor, clears active hit voices and increments epoch. The UI waits for a new paused audio clock epoch; the existing Game epoch reset then creates a fresh engine and resets Playback. Execute only the ordered journal prefix through the target (including offset); suppress reconstructed feedback and update feedback cursors. Resume continues the remaining journal without introducing operations. Seeking to the very end shows Results. Replays never save scores.
- No schema, journal format, judgment algorithm or dependency changes. Both verified legacy and current journals use the same seek path.

## Validation
Added tests in app Game (forward/backward seeking across Hold, stale epoch rejection, silence, final verification), replay (prefix equivalence including Roll/Mine/Lift and late/equal-time events across rates), gameplay (transport acknowledgement, speed range), media mixer (cursor bounds, voice clearing), media clock (paused/new-epoch mapping and rate continuity).

```sh
cargo test --locked -p quatrill-media
cargo test --locked -p quatrill-app
cargo test --locked -p quatrill-core
QUATRILL_REPLAY_DIAGNOSTICS=1 cargo run --release -p quatrill-app
```

Manual acceptance: try old and new replays; drag/release timeline in both directions, seek into a hold/roll, resume and check VERIFIED final score, change viewing speed at 1.0x and non-1.0x original rate, F2 restart, focus loss, MV song, check no new score rows, normal play and F3 countdown. Check dock readability with light/dark themes, reverse and smaller windows.

## Limitations
- Seek reconstructs from the beginning in O(prefix operations), no checkpoints or latency guarantee for very long/high-FPS journals. No historical feedback on seek. Video decoding restarts on epoch changes and can temporarily fall back to static art while catching up; no new random-access video decoder. No pitch-preserving time stretch. No replay export/import or timeline judgment markers. Viewing speed is session-only; no preferences persisted.
- The development container has no Rust toolchain or SDL/audio device; new tests are written but not executed here. Patch application and whitespace checks are performed independently; real compile/UI/audio acceptance remains on the target machine.
