# P2-R02 Fix 05 — Difficulty outline and primary action

Base: R02 + Fix 01–04. No dependency, database, preference, preview, or gameplay changes.

- Difficulty tiles use an outer border fill and inset surface fill instead of four strokes centered on their clipped edges. All four sides remain visible; the border uses the theme's existing `border` token for every state. Selection adds only a 3-point leading mark inside the border using `focus`, consistent with the existing song-list selection mark. Hover still changes the surface fill.
- Move Charter to the small-text song metadata group, then place the full-width primary Play button immediately after that group and before the responsive statistics. Button text is simply `Play`; Enter remains a shortcut. Missing-audio/root diagnostics remain adjacent to the primary action. The launch path still revalidates the selected chart; Favorite uses the newly selected chart in the click frame.
- Preserve split widths, responsive metric/difficulty columns, and all other actions and controls.

Verification: reconstructed Fix 04 baseline and checked patch application, reversal, and whitespace. Rust toolchain unavailable; compilation and visual verification across themes and DPI scales remain local acceptance tasks.
