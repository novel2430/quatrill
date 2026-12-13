# Overview shared grid

Baseline: quatrill-current(6).zip + quatrill-overview-avatar.patch + quatrill-overview-compact.patch.

- Both rows use one centered grid, 40:60 excluding a 64 pt gutter (32–64 pt at narrower paired widths). Maximum shared width 1200 pt; stack below 840 pt rather than compressing the radar and text. The shared cap replaces the previous independent 280 pt tile-width cap: maximum tile width is 334.8 pt, with height reduced to 76 pt (64–76 in compact layouts).
- Avatar max 180 pt; 120–180 pt in the paired layout depending on available height. Avatar image center equals the 2x2 card block center, independent of Change Avatar, Reset, and wrapping controls. Card rectangles are explicitly laid out in one allocation, with a 12 pt gap. Avatar and radar share a horizontal center; the statistics and Daily Play Time share column edges.
- Row gap 40 pt normally, 24–40 pt under height constraints. Measure actual header and heading consumption from the existing finite scroll viewport, then assign matched 280–420 pt chart bodies. Scroll remains a fallback when space is insufficient, when the picker is open, or on narrow windows. Full-screen fit is a goal, not a guarantee for arbitrary UI scale.
- Reuse the radar painter and measure skill labels within Overview's column to make better use of available space. Existing Skills and Progression renderer retains its original geometry, scales, and tooltip logic. Date filters, metric values, local avatar import, hidden-file policy, and database unchanged.

Validation: independent arithmetic checks over 17,169 width, height and control-row cases; strict Git apply/reverse and tree equality. Rust toolchain unavailable: actual egui layout, compilation and tests are pending local verification. The width cap and compact threshold are design defaults to review in the running application.
