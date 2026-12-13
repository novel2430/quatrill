# R05-R6-r5 — Integration & Regression

Baseline: accepted R6-r4 (including accepted Milestone v2 corrected patch).
This round closes the feedback-specific engineering work, not the broader
P3-R05-R7 integration or P3-R06/R07 engineering and reliability work.

## Accepted visual contract (unchanged)

- Combo: 1.18x / 110 ms cubic decay. Each crossed multiple of 100 triggers
  an independent 1.40x pulse (70 ms hold, 250 ms total), warm-gold tint
  (140/420 ms) and 2.2 pt outline (70/350 ms). No additive scaling; breaks
  cancel the milestone. The fixed HUD slot reserves the maximum height.
- Judgment: W1 1.15x, W2 1.12x, W3/Held 1.08x, W4 1.04x, other judgments
  1.00x. Attack 100 ms, full visibility through 220 ms, fade and 7 pt rise
  through 380 ms. Timing text fades in place. New judgment replaces old.
- Four effect families for eleven skins; Block retains its original geometry.
  Circle local gain 1.10, Arrow/Classic 1.15. No changes to geometry or alpha
  caps. The fixed-size SDL mesh batches and per-lane state remain bounded.
- Receptor: idle .90, input 1.00 / 70 ms, reference full hit 1.16,
  24 ms plateau and 95–130 ms duration; roll 16/80 ms, mine no hit rebound.
  Ordinary dynamic burst duration 95–185 ms, density weight 0.95–1.00,
  24 ms plateau; special bursts keep their existing parameters. Audio gain
  during active gameplay is unchanged.
- HUD animation is independent of visual intensity and dynamic feedback.
  With zero visual intensity, physical/assisted press feedback still exists,
  but enhanced hit flashes and hit-driven receptor rebound are suppressed.
  HUD animation off retains the legacy static judgment/Combo presentation.

## Findings and targeted fix

`collect_feedback` previously suppressed audio and HUD pulses when the audio
clock was paused, yet still triggered lane bursts, roll refreshes and density
history. Assisted playback could also store a new press timestamp during a
paused update. During the transport acknowledgement window these transients
could reappear on resume. The transport guard previously cleared only HUD state.

Consume the real engine events and roll counters silently when feedback is
inactive; retain the latest static judgment and offset, reconcile the Combo to
engine score, clear all presentation state including density and auto-press.
Gate the update path on both the actual audio playing state and production
transport, while leaving engine advancement, edge times and score untouched.
Clear again if a transport is inactive and the clock is unavailable. No new
settings or dependencies; no changes to accepted active-play animation curves,
NoteSkin geometry, judgment engine or audio gain formula. No speculative
render optimization before profiling.

## Tests and capture

- Two new Game regression tests: real roll refresh plus paused catch-up,
  static score/offset preservation, no replayed pulses, density reset and
  fresh resume; assisted paused catch-up and restart.
- 264 Options round trips and render-option mappings (11 skins x 2 reverse x
  3 intensities x 2 dynamic x 2 HUD). Existing Combo/Judgment, geometry,
  replay, input, navigation and score tests remain in the workspace suite.
- `tools/phase3-r05-r6-check.sh NEW_OUTPUT_DIR` runs all locked workspace tests
  and a locked release build, saves logs and failure stage. No GUI launch.
- `tools/phase3-r05-r6-bench.sh SIMFILE CHART_INDEX RATE NEW_OUTPUT_DIR
  [SECONDS=30] [smoke|full]` runs production autoplay, unranked and independent
  of user preferences and scores. `smoke`: eight cases (four families and four
  one-factor variations); `full`: 21 cases (all eleven skins plus variations,
  fixed60/unlimited/vsync). Not a full factorial. Use multiple representative
  charts to cover sparse, stream/jack, chord, hold/roll workloads; use the
  manual library/replay flow for Replay, MineHit, pause/seek and Vim checks.
  Autoplay may avoid mines. Keep focus, window size and OBS state constant.
  Background video/image is disabled for the matrix to isolate feedback cost.
  The optional `--capture-options FILE` is restricted to direct autoplay
  capture and accepts a standalone gameplay Options TOML, not library prefs.
- `frames.csv` appends optional `note_render_ms`: CPU wall time of
  `render::draw`, excluding egui HUD, background, present and pacing; not GPU
  time. Only measured in captures. `work_ms` still covers full pre-present
  loop; frame interval percentiles retain their existing definition. Older
  captures without the new column remain readable by `tools/summarize.py`.
  Output includes actual feedback options, per-case capture and summary CSV.
  Incomplete/truncated captures flagged; capture success is not a performance
  pass. No allocator or GPU instrumentation added. No claim of measured
  improvement; actual frame time and GPU/heap behavior need local profiling.

## Acceptance commands

```sh
bash tools/phase3-r05-r6-check.sh benchmark-output/p3-r05-r6-check
bash tools/phase3-r05-r6-bench.sh "$SM_FILE" 0 1.0 benchmark-output/p3-r05-r6-smoke 30 smoke
# For all skins and additional pacing modes, use a fresh output directory:
bash tools/phase3-r05-r6-bench.sh "$SM_FILE" 0 1.0 benchmark-output/p3-r05-r6-full 30 full
```

Manual acceptance: pause near a hit or roll refresh, resume, retry, focus
loss, replay seek both ways while paused/running; inspect HUD and lane effects
with animations enabled/disabled, zero/reference/max intensity and Reverse.
Check Settings persistence/Vim and Results transitions. In actual gameplay
use F4 (first unused F4–F8) performance overlay if needed; keep overlay off in
comparative captures. Compare like-for-like frame/work time with earlier
captures where available, preferably fixed60 with OBS off. VSync/OBS known
30 FPS issue is not a new R6 regression. Do not infer GPU or allocation
cost from CPU wall time. No prior matching multi-skin benchmark is assumed.

## Verification status

Git patch forward/reverse strict checks and tree identity, shell syntax and
Python capture summarizer compatibility checked in container. No Rust
compiler or SDL/audio graphical session here; workspace build/tests, warning
review, performance capture and manual acceptance remain local tasks.
