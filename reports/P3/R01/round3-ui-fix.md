# P3-R01-R3 — Compact Replay dock fix

- Replay timeline uses local QDS border/track, accent elapsed fill and outlined square handle instead of a surface-colored track. No global theme changes.
- Compact two-row layout at normal window widths: timeline above transport/status; narrow windows may wrap controls. 4-point vertical padding, 20-point minimum interaction height, 12-point fonts. Keyboard hints moved to tooltips. All transport functions and time/rate/status remain available.
- HUD feedback reserves the actual dock top rather than a fixed 110-point gap. No change to seek, score, or input semantics.
- Manual check: light and dark themes, timeline at start/middle/end and during drag, disabled state while seeking, small windows, reverse HUD, and ordinary gameplay. No local Rust toolchain or graphical runtime to verify compilation or layout.
