# P2-R05 — Feedback Tuning, first candidate

## Scope and baseline

Based on R03 closeout archive `quatrill-current(1).zip` plus P2-R04 and R04 Fix 01, applied in order. Roadmap P2-R05 calls for matched H0–H3 trials, tuning, and actual player acceptance. R04 defaults (H3, visual 1.0, Percussive 1.0, field width 0.30) are retained; existing saved preferences are not overwritten. No new user controls, dependency, score, timing or transport changes. R06 multimedia and R07 results remain out of scope.

Reference: existing R04 renderer and mixer; the R04 report, Roadmap and M06 in Feature Specification B. The first candidate responds to the user's observation that 1.0 visual/audio was needed and effects were conservative. It is not yet a final subjective tuning result.

## Tuned parameters

| Parameter | R04 Fix 01 | R05 candidate |
|---|---:|---:|
| Normal burst duration | 170 ms | 185 ms |
| Dense burst duration | 95 ms (binary) | 95–185 ms (continuous) |
| Dense visual gain multiplier | 0.72 | 0.80–1.0 |
| Dense audio gain multiplier | 0.83 | 0.88–1.0 |
| W1/W2/W3/W4/W5 visual weights | 1/.92/.80/.66/.55 | 1/.96/.88/.78/.68 |
| Chord visual boost per additional lane | 9% | 10% (up to 30%) |
| Burst local fill alpha coefficient | 48 | 84 |
| Lane flash alpha coefficient | 32 | 38 |
| Extra local core | none | 128 alpha coefficient, bounded |
| Hit bus gain before limiter | 0.45 | 0.65 |

Instantaneous attack with 8% plateau and smooth finite decay; row cadence transitions at 45–115 ms, same-lane cadence at 55–140 ms. Chords use the existing 35 ms same-row window; already arrived lanes receive the incremental visual chord boost without resetting their start time or replaying their sound. Audio is immediate and remains arrival-order dependent; no waiting for the remaining keys. Mine and roll effects remain distinct. Four particles and one transient per lane, 32 sound voices, no additional per-hit allocations. The local glow is rendered before notes; input-only receptor behavior is unchanged in H0. No combo animation.

Percussive keeps its 55 ms preloaded duration. A downward sweep (800 Hz toward 540 Hz) and short 1730/3100 Hz components replace the old two-tone waveform. The existing music headroom (0.72), output clamp and soft knee (0.20 to asymptotic 0.28) remain; higher hit-bus gain also affects the unchanged mine waveform. At 48 kHz, equivalent isolated unit-gain single-hit sample RMS after the limiter rises from 0.04269 to 0.05407 (approximately 27%, +2.05 dB); peak 0.23478 to 0.24986. These are numerical waveform values, not perceived loudness or device measurements.

## Verification performed in development container

- Reconstructed baseline by applying both R04 patches to the exact supplied archive.
- Equivalent Python envelope check: 10,004 samples across 95/120/185/220 ms; finite, monotone, bounded.
- Equivalent Python waveform/mix check: 1,675,890 sample combinations at 44.1/48/96 kHz, aligned 1/2/4/8/16/32 voices, gains .68/1/1.25, hit volumes 0/.35/1 and constant normalized music -1/0/1. Peak 0.9995143 (rounded upward). This checks the formula, not the real audio callback or every asynchronous voice arrangement.
- Shell syntax and end-to-end capture summary on a disposable stub executable; not a gameplay run.
- Three additional Rust tests (chord, envelope/density, synthesized waveform); existing tests updated for the continuous durations. Rust toolchain unavailable in this container; no actual build or Rust tests executed.

## Matched real-play procedure (pending)

Use a familiar chart for manual play; then a dense chart or charts covering single taps, chords, jacks, streams, holds/rolls and mines. Run:

```
bash tools/phase2-r05-check.sh "$SM_FILE" 0 1.0 /tmp/quatrill-r05-manual manual
bash tools/phase2-r05-check.sh "$SM_FILE" 0 1.0 /tmp/quatrill-r05-auto auto
```

Choose fresh output directories. Direct CLI uses default Gameplay options (C550, field 0.30, visual/audio 1.0), not saved library options. Do not resize, retry or alter device settings between runs. If necessary, repeat the manual comparison in a different order by launching individual modes with the same options to reduce learning/order effects. Each mode captures frame and input CSV, clock and hit CSV, judgment logs, actual feedback settings, and summary JSON. Auto comparisons require a complete run and compare scoring fields and judgment log bytes; frame/audio counters are diagnostic only. Manual scores need not match. No physical latency or hardware xrun claims.

| Mode | Readability (1–5) | Impact (1–5) | Audio (1–5; N/A H0/H1) | Dense/jack/hold notes |
|---|---|---|---|---|
| H0 | | | N/A | |
| H1 | | | N/A | |
| H2 | | | | |
| H3 | | | | |

Inspect comparison.json and audio counters for clipping, queue drops, stream errors, voice steals, frame P95/P99 and capture truncation; inspect any score/judgment mismatch. Real visual/audio subjective checks and timing/performance are pending. R05 remains open until user acceptance; H3 is provisional default carried forward from R04.
