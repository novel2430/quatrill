# P3-R05-R2 — QDS Icon System & Common Widgets

Baseline: `quatrill-current(4).zip` + R05-R1 + R05-R1 test fix.

## Implementation

- `ui/icons.rs`: 24 original pictograms in normalized 24-point coordinates, painted by egui using paths, circles, rectangular primitives and filled polygons. No font glyph, external asset, SVG decoder or dependency required.
- `ui/widgets.rs`: icon-only, icon+text, primary and selected toggle buttons; semantic theme foregrounds, native egui response/state handling, square geometry, tooltips (including disabled) and labels in widget metadata. `cell_icon` reuses the existing table cell ID and allocation. Passive search glyph is not a navigation target.
- Migrate Library toolbar, clear, sort, random, Play, History, Replay PB, Favorite, Preview, reset and notice; top-level Back and Settings, score reload and search, shared history replay cells, both Results footers, Replay/Pause, Calibration actions and basic Settings directory/theme/key/timing actions.
- Favorite and Preview use selected visuals and distinct filled/on/off pictograms. Preview's mouse activation is now queued through the same Action as keyboard activation; its preference save is unchanged.
- Existing page positions, group/row registration, NavIds, keyboard bindings, application actions and enabled conditions remain. The normal native response is still registered with the R04 controller. No changes to scoring, playback, chart selection or gameplay timing.
- No new dependency or preference schema; eight built-in and custom themes provide semantic colors. No forced icons on checkboxes, sliders, tabs, theme swatches, pack rows or difficulty cards. Editor/help modal buttons retain text pending Settings redesign; debug/benchmark controls remain unchanged.
- Back positions are intentionally unchanged (R3). Settings layout (R4), Results metadata removal (R3), NoteSkin (R5), HUD animation (R6) are not implemented in this patch.

## Verification

Added `ui::widgets::tests` for semantic foregrounds across all eight built-in themes, icon-only sizing, label spacing, full-width primary minimum and taller label sizing.

```sh
cargo test --locked -p quatrill-app ui::widgets::tests
cargo test --locked -p quatrill-app
cargo run --release --locked -p quatrill-app
```

Manual acceptance:

1. Library toolbar, search clear, random, favorite and preview: test mouse, Enter, Vim shortcuts and tooltips. Verify selected icons and preference persistence. Clear search restores original pack.
2. Test Play, History and Replay PB (also unavailable), Scores and Chart History replay cells; no change in cursor row/column or action. Check tooltips in disabled cells.
3. Both Results variants, replay transport/seek buttons and Pause/Countdown: retain labels and F2/F3/Esc, correct disabled states and Edit isolation.
4. Settings basic actions, calibration start/cancel/apply/discard and centered result buttons, no change in behavior. Back stays in its old place.
5. Switch all eight built-in themes and a custom theme; check readable glyphs, square frames, pointer hover/pressed/selected/disabled states and independent navigation outline. Resize panels/windows and check fractional scaling for alignment, clipping and button widths.

Development container has no cargo/rustc. Source checks, patch validation and reverse tree equality are not a substitute for Rust compilation or real SDL/egui visual and interaction testing. Actual icon crispness, native button geometry/state rendering and label metadata remain to be verified locally.
