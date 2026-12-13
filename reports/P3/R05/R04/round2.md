# P3-R05-R4-R2 — QDS Setting Components & Theme Preview

## Scope
Baseline: R05-R4-R1. Establish reusable Settings visual primitives and finish Appearance and Sidebar styling. Do not change preference schema, save policies, calibration, gameplay rendering or the navigation controller.

## Implementation
- `ui/settings/components.rs`: section heading and optional description; Setting Row with left labels/right controls and stacking below 480 pt; native segmented choices; native RGB swatch; sidebar item; generic Selection Card with a painter callback; responsive card grid (1–3 columns, 160–250 pt target width, 132 pt height, 12 pt horizontal gap).
- Theme miniature uses actual candidate background, surface, text, selected, muted, accent, on-accent, border colors. No assets or texture uploads. Both built-in and custom themes use the same renderer. Card selection is visible independently of the navigation cursor. Candidate style does not modify global egui state.
- `ui/settings/appearance.rs`: extract category UI and return selected index/reload request to Screen. Theme card NavIds retain existing theme ID; each actual grid row gets its own logical row. Reload and persistence logic remain in Screen. Long labels are clipped with full-name tooltip.
- `ui/icons.rs`: eight original category glyphs. Sidebar retains one native response per category, full label tooltip, and omits its icon below 140 pt item width to prioritize text.
- C/X-Mod uses the segmented primitive as an initial integration; RGB editor uses the swatch primitive. Other category content remains for R3/R4. No new dependencies.

## Verification
Three added Rust tests cover responsive card grid boundaries, aligned independent native card responses, and separate responses for the reusable controls. No Rust toolchain in the container; tests and build not executed. The patch was checked for whitespace, forward/reverse application and Git tree equality against an independently reconstructed baseline.

## Local acceptance
- Eight built-in themes and any custom themes appear with accurate previews and selected check mark; mouse/keyboard selection applies immediately, persists across restart, reload and fallback behavior remains intact.
- Resize from wide to narrow; cards arrange in 1–3 columns, no horizontal overflow under normal window widths; h/l move within each actual row, j/k move to first enabled card of adjacent row. Cursor remains stable by theme ID when grid changes.
- Sidebar icons/labels, current-category state, hover tooltip and keyboard navigation work with light and dark themes. Narrow items may clip label text but show full tooltip.
- C/X-Mod and color editor behave as before. Settings Row layout switches from two columns to stacked on narrow content. Other categories remain unchanged except those two controls.
