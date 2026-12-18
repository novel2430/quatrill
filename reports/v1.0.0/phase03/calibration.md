# Timing offsets and calibration

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

## Outcome
Global G and visual V are real-time ms, song S is source-audio ms; each finite and bounded ±500 ms. Positive advances chart time. At rate r, effective real-time judgment correction is `G + S/r`, source shift `(G + S/r)*r/1000` seconds. Render-only shift is `V*playback_rate/1000`, including replay viewing speed. Preserve legacy operation order for zero S. Judgment, journal, HUD/progress and background receive no visual offset. Replay records/restores the effective offset without recomposition, supports combined bounds up to ±1500 ms at 0.5x.

Song correction key hashes canonical directory, resolved audio path and timing segments; different note patterns can share a key. Moving/renaming or timing edits may change key; replacement audio at same path is not detected. Never modify SM/SSC. Zero resets entry. Config split later moved state into `state.toml`.

Calibration: 120 BPM finite 48 kHz stimulus, 1 s lead-in, 8 warm-up and 32 scored beats. Audio uses clicks (21.25 s); visual uses silent PCM and production 4-lane field (22.25 s). Accept first nonrepeat press per nearest beat within ±200 ms; covered clock block required. Audio suggestion `G' = G − median(e)`; visual suggestion `V' = V + median(e)`, with `e = (tap − nominal_beat)*1000 + G` (late positive, seconds converted to ms). Visual uses the current Global Offset as reference and matches the shifted crossing and lane. Round suggestions to 0.1 ms. Apply quality gate ≥24 accepted and population SD ≤45 ms; periodic stimulus cannot resolve whole-beat ambiguity or measure hardware-only latency. Cancel/focus loss/error discards transient session; only Apply changes selected preference. Reset gameplay defaults preserves timing offsets.

## Evidence
Independent Python checked 666 offset/jitter cases plus quality/beat boundaries; authored Rust tests for offsets, audio/visual timing, navigation and replay roundtrip were later part of workspace testing. No separate complete real-device calibration acceptance was recorded for the final candidate.
