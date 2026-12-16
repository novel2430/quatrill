# Judgment and engine integration

> Quatrill v1.0.0 development cycle · Phase 01 · Historical engineering record.

## Outcome
A headless J4 engine, transport integration, scored HUD/results and deterministic autoplay completed the core play loop. Timestamp matching chooses the nearest eligible head (future on ties), with inclusive W1–W5 windows; convert source time differences by fixed music rate. Passive judgments use deadlines, initially with a 30 ms delayed advancement allowance for event jitter. Reject/count late edges rather than roll back. Clear keys without judging lifts on focus/UI transitions.

Initial sustain rules: holds allow 250 ms release grace, rolls require new presses within 500 ms, mines check held keys at crossing and a 75 ms early press window. Combo counts W1–W3 per note, not Etterna row combo. No fail condition. Wife3 curve, judgment constants and major grade thresholds were ported from Etterna under MIT (`licenses/Etterna-MIT.txt`): head maximum +2, missed head -5.5, missed/dropped sustain -4.5, mine -7. Maximum excludes sustain tails/mines; negative accuracy is possible.

## Integration decisions
- Silent pre-roll covers at least two real seconds before zero/first negative note; post-roll covers last note plus one real second or audio end, whichever is later. Retry starts a new audio epoch.
- C-style remains default. X-style uses RSSP displayed beat, scroll and speed segments; initial spacing 64 px/beat at 720p, 1x. Hold geometry is not pixel-for-pixel Etterna ArrowEffects.
- Positive global offset advances chart time: `chart_time = audio_time + offset_ms * rate / 1000` in source seconds. Phase 03 later separates visual and song offsets.
- Autoplay drives the same judgment engine with synthetic press/release edges, including sustains and lifts; it is unranked, not a forced 100% score. No physical input latency claims.

## Evidence
An independent C++ reference generated eight J4 Wife3 values for Rust regression fixtures; initial Rust/UI tests were pending. The final release gate exercises these core paths, including the later [autoplay correction](../phase03/release-candidate-validation.md). Exact independent Etterna sustain, row-combo and dense-note parity were not established.
