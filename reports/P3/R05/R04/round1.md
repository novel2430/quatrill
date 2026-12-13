# P3-R05-R4-R1 — Settings Shell & Category Navigation

## Scope
Baseline: `quatrill-current(4).zip` plus R05 R1, R1 test fix, R2, R2 UI fix, R2 Replay spacing, R3 and R3 Scores layout patches. This sub-round changes the shell and registration, not the setting controls' visual design or persisted configuration schema.

- Reuse the R3 fixed header. Add a non-resizable, theme-aware sidebar with eight categories and an independently scrolling content area. On narrow windows the sidebar width scales down.
- Appearance; Library (directories and preview); NoteField; Controls; Hit Feedback; Audio & Display (background/video, audio, frame pacing); Timing & Calibration; Navigation. The original controls and existing Action IDs are retained. The performance-overlay shortcut description stays in Audio & Display.
- Only the active category's controls are rendered. Each category gets a stable GroupId and ScrollArea ID; inactive groups are not registered. Tab cycles Toolbar, Sidebar, active Content, and Notice when present. Sidebar motion selects a category; Enter focuses its remembered content item on the next widget pass. Mouse click selects the category without activating a setting. Native and modal edits retain the R04 input routing.
- PageStack preserves the parent navigation frame across Calibration. The Settings adapter retains its category across that child page and clears transient input. New Settings visits start at Appearance; scroll offsets are owned by egui's per-category state and may survive reopening Settings.
- Preserve existing save policies, including directory refresh, lane key Apply, and calibration confirmation. Save the actual selected theme ID after both selection and reload so a reload fallback is persisted.

## Implementation
- `ui/settings/mod.rs`: category catalog, stable identities, sidebar and content shell.
- `ui/settings_nav.rs`: active category state, dynamic group order, category transitions, input cleanup, calibration suspension.
- `ui/library.rs`: category dispatch and lifecycle integration.
- `ui/gameplay.rs`: original options controls dispatched by category. Individual category extraction and reusable Setting Row/Selection Card styling are deferred to later sub-rounds.

## Verification
Five added Rust tests cover category identity, responsive sidebar width, category motion and memory through the real Menu bridge, Calibration parent restoration, and legacy section/group mapping. Static ID pattern comparison preserves existing registered control IDs. Git whitespace, clean forward application and reverse tree equality checked. Rust toolchain unavailable in this container; tests, build, and visual/scroll behavior are not verified here.

## Local acceptance
- Settings opens on Appearance. Header and sidebar stay in place while the right panel scrolls. All eight categories can be reached with mouse and keyboard; inactive settings cannot be activated.
- Shift+Tab from Content enters Sidebar; j/k switches categories; Enter or Tab returns to remembered Content; each category keeps its own scroll offset. Toolbar Back and conditional Notice still work.
- Adjust settings using mouse and keyboard; cancel edits; change categories; confirm values are saved only under their prior rules. Navigate to Calibration and back; retain Timing & Calibration and its active item. Confirm Vim disabled mode works with arrows.
- Check normal and narrow windows; long labels and existing control rows may still need spacing adjustments in the subsequent UI styling round.
