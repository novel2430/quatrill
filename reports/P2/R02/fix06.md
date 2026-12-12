# P2-R02 Fix 06 — Pixel-aligned difficulty outline

Base: R02 + Fix 01–05. No changes to themes, selection, navigation, audio, database, or gameplay.

- Replace nested anti-aliased rectangle fills with non-overlapping opaque mesh quads. Snap outer and inner bounds inward to physical pixels, retaining a two-device-pixel guard on every side and a consistent border thickness of round(pixels_per_point), at least one pixel. Paint geometry using the parent scroll clip, keep per-widget clipping for text. Selected tiles keep the focus-colored leading mark only; normal and selected borders use the same theme token.
- Re-measure width at the difficulty section and round cell widths down with one device pixel of row slack, instead of relying on the earlier metric width. Full tile allocation remains clickable.
- Add a geometry regression test covering eight DPI scales, 16 fractional origins, and 581 widths per scale (74,368 cases). This tests geometry, not GPU rasterization. Partial viewport clipping while scrolling remains intentional.

Suspected cause: fractional geometry, shape feathering, or SDL clip rounding. The exact renderer behavior is not confirmed. No global anti-aliasing changes. Rust compilation and screenshots during resizing remain local acceptance tests.
