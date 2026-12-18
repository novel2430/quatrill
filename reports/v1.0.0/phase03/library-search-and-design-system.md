# Cross-pack search and design system

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

## Outcome
Nonblank Library search covers all indexed roots/packs, while Favorites and Recently Played retain chart-level membership. Clearing restores selected scope; pack changes do not mutate the query. Nucleo field scoring and deterministic sort retained. Avoid per-frame query rebuilds; virtualize rows.

Original 24 procedural icon pictograms, shared square buttons/tooltips and semantic palette, compact 36 pt toolbar, unified page header and Back affordance. Results and replay retain their native controls. Settings shell groups Appearance, Library, NoteField, Controls, Hit Feedback, Audio & Display, Timing & Calibration and Navigation. Only active controls register focus; responsive rows stack on narrow widths. Native numeric/color draft editors commit on Apply; theme preview uses candidate palette without external assets.

Later consolidation moved shared visual primitives to `ui/qds`, common chart coordinates/axes/legend/tooltip helpers and bottom-line status presentation. Single bounded Toast queue handles semantic success/warning/error, deduplication and session-failure priority; no technical inline errors or active-gameplay/calibration toast. Log technical details to stderr; only confirmed writes get success feedback. Optional preview/art errors log without blocking play. This records decisions, not every spacing/visual adjustment.

## Validation and limits
Headless widget geometry, search behavior, navigation and theme regression tests added. Visual experience was accepted iteratively; no pixel-perfect screenshot or full accessibility audit. Final candidate workspace gate passed; no separate all-settings manual matrix claimed.
