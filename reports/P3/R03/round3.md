# P3-R03-R3 — Visual Calibration

Baseline: P3-R03-R2 plus both calibration UI fixes. No third-party dependencies, database migration or score engine change.

## Implementation

- Compact Audio / Visual selection on Ready, no repeated page heading. Results reuse R2's centered, upward-biased layout, apply only the selected mode's setting.
- Visual uses a transient constant-120-BPM 4-lane tap chart (8 warm-up, 32 test beats, 0/2/1/3 lane cycle), silent PCM and the existing audio timestamp mapping. Visual runs 22.25 s, extending R2 by 1 s for large negative offsets. Audio remains 21.25 s.
- Same native SDL NoteField renderer, production geometry, C-/X-mod, reverse, colors, size and opacity as gameplay. No judgment engine, hit sounds or hit flashes. Notes cross the receptor even if pressed. No score, replay or library entry.
- The visual test requests the gameplay VSync/FPS (including CLI FPS/no-vsync overrides), uses the existing frame pacer, samples the clock immediately before rendering, restores Library VSync at end/cancel. Audio retains R2's loop behavior.
- Match visual presses by nearest shifted crossing and corresponding lane; one press per beat; ±200 ms matching window relative to displayed crossing. Reuse R2 sample count and variability gates.
- With raw tap at t and nominal note at b, error e=(t-b)*1000+G (late positive). Audio suggestion G'=G-median(e); visual suggestion V'=V+median(e). Visual uses current calibrated Global Offset as reference, not a separate physical display latency measurement. Audio recommended first; no enforced prerequisite. Visual test never changes Global or Song Offset.
- Cancel, Escape, focus loss, Back and quit drop the stream. Visual does not require nonzero music volume, but still requires a working audio device/clock.

## Verification

Independent Python calculations: 343 visual correction/matching cases (10,976 sample computations) and 30 audio correction cases. Added Rust tests for visual matching, wrong lane, duplicates, variability, chart/clock alignment and silence. Existing R2 sampler tests retained. Rust compiler and cargo are unavailable in this environment; compilation and actual frame presentation/device behavior must be verified on the user's machine. Patch checked with git diff --check and independently reconstructed baseline (forward apply, reverse check).

## Manual acceptance

1. Settings > Calibrate > Visual > Start. No audible beat or hit sound; 4K field matches gameplay settings.
2. Follow the matching lane; results should appear automatically. Only Visual Offset changes on Apply. Retry, Discard and Escape work.
3. Verify Audio mode still works, including with an existing nonzero Global Offset; no scores or replay created.
4. Repeat with reverse, different C-/X-mod, Fixed FPS and VSync; test cancel, focus loss and Back. Restart and check persisted Visual Offset.
5. For small windows ensure the overlay does not obscure the receptor. Running visual uses the normal dark gameplay background and no hit-feedback cues, not the menu theme behind notes.
