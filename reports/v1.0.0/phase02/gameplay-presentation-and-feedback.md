# Gameplay presentation and hit feedback

> Quatrill v1.0.0 development cycle · Phase 02 · Historical engineering record.

## Outcome
Gameplay gained production HUD, controls, compact NoteField, pause/retry and calibrated presentation defaults. Separate physical lane highlights from successful judgment effects; preserve score/timestamp semantics. Correct SDL/egui alpha compositing and keep typography and note visibility consistent. Presentation is configurable, not an alternate scoring engine.

Hit feedback development compared H0–H3 (disabled/visual/audio combinations) with a matched chart, rate and renderer/audio settings. Synthesized effects avoid external samples; independent visual/audio intensity allows tuning without changing Wife3. Later tuning reduced overbearing effects, simplified sound selection and kept readable dense patterns. The operator's experiential acceptance selected the default; no controlled multi-user comparison was supplied. Phase 03 expanded the complete skins and combo/judgment animations.

## Evidence and limits
The matched-capture protocol compared completed autoplay scores and judgment logs; manual performance need not match. Frame intervals and audio counters diagnose runtime, not physical latency. Subjective feedback quality and exact perceptual impact were not quantitatively established. Current verification is described in the Phase 03 [performance](../phase03/benchmark-and-performance.md) and [release](../phase03/release-candidate-validation.md) records.
