# R04 Fix 01 — Feedback defaults and sound simplification

User playtest: intensity and volume feel best at 1.0; the other normal sounds are not distinct enough to retain. Set both defaults to 1.0 and enable dynamic feedback (H3). Retain Off and Percussive, including the separate Mine waveform. Remove Click/Digital from synthesis, the mixer selector command and Lab UI. Legacy TOML click/digital aliases load as percussive; existing explicit volume, intensity and dynamic choices remain untouched. H0–H3 override behavior and DSP headroom remain unchanged. No new gain beyond the previous slider maximum or animation retuning in this fix.

Tests: update defaults, add legacy configuration and ordinary-hit routing tests; existing peak/headroom and mine tests retained. Rust compilation and real playback pending on host.
