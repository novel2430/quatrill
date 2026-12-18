# Frame pacing and diagnostics

> Quatrill v1.0.0 development cycle · Phase 02 · Historical engineering record.

## Motivation and decision
Early 30-second captures on 60 Hz X11/OpenGL with VSync on showed ~59.6 application FPS and occasional ~33 ms intervals both with OBS closed/open; OBS-on with VSync off/144 FPS cap was more regular (~142 FPS). Those captures did not reproduce the original complaint. Later operator tests reported stable 30 FPS with OBS recording + VSync, while fixed/unlimited modes avoided it; Fixed FPS became the default. This is not proof of a specific compositor/driver fault.

## Implementation
Absolute monotonic deadlines, sleep plus 150 µs final spin, reset schedule on overrun or state/mode changes (no catch-up loop). Settings offer VSync, Fixed (60/120/144/240) and Unlimited. Visual note time resampled from already-polled audio anchors before draw; require matching playing epoch, otherwise use prior snapshot. Scoring/offset rules unchanged.

Optional F4 performance overlay (fallback unused F4–F8 if lane conflict), off by default; rolling 10-second/10,000-sample maximum, percentiles refreshed every 250 ms, long frame ≥1.5× reference period. No continuous diagnostic history/sorting when capture and overlay are off. Present call duration is not scanout; SDL readback does not prove physical refresh. Later [performance](../phase03/benchmark-and-performance.md) records fixed-rate measurements and limits.
