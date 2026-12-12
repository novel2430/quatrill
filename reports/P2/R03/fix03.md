# P2-R03 Fix 03 — Feedback spacing

Based on Fix 02 with the local `timing_size: f32` compilation correction.

- Increase receptor-to-feedback gap from 6% of field width (20–38 points) to 13% (44–78 points).
- Lay out the actual galleys once and use their measured heights to compute subsequent row origins. Preserve pixel snapping from Fix 01.
- Reserve the judgment and Standard timing slots even when their text is absent; keep the existing vertical order and reverse positioning.
- Preserve all judgment, combo, scoring and transport behavior. No new dependencies.
- Add geometry tests for row gaps, pixel snapping and reverse placement.
- Very short windows may require clamping the stack closer to the receptor; no new minimum window size is imposed.
