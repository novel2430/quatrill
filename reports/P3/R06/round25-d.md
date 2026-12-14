# R06-R2.5-D — Bottom Line Consolidation

Baseline: quatrill-current(9).zip + R2.5-A + R2.5-B + Terminal Color + VSync Color Fix. No compatibility changes to preference serialization, score storage, replay formats or CLI. No dependency changes.

## Presentation contract

- `ui/qds/bottom_line.rs`: 32 logical point page strip, 20 point inset matching Header, 12 point text, theme surface/border/accent/warning/muted. Mode left; context and help right; a separator only when both are present. Measure text and omit context first at narrow widths, then mode if necessary; no wrapping or overlap. Empty state reserves no panel. Reuse the text layout for pause and Replay summary; Replay controls keep priority over the trailing help hint.
- Navigation preferences now project mode and shortcut into presentation data, with no GroupId exposure. `[NORMAL]` / `[EDIT]`; `? Help` or `F1 Help` for normal input, `Esc Cancel` for editing. Mode indicator preference hides only the mode, not the shortcut. Exclusive input hides both. No changes to the controller, router, target IDs or bindings.
- Library counts both songs and charts from the filtered rows. A scan replaces the counts with short progress, and logs root paths to stderr. Settings never shows chart counts; Library settings may show its relevant scan/setup status. Profile, Scores, Chart History and non-running Calibration use the same strip.
- Live and Recorded Results share the action panel inset, spacing and 13 point action font; the status line is below actions. Disabled Watch replay explains the failure in its tooltip. Live Preview with no visible action does not reserve an empty action panel.
- Replay summary above the timeline, transport controls below, no mode or group shown. Help hint at right when space permits; draft editing shows Esc Cancel. Original rate remains accessible from the speed control tooltip. Existing timeline target, seek/commit, control identities and navigation routing retained.
- Gameplay keeps the existing progress bar and unranked indication; removes only the developer overlay shortcut from the normal HUD text. The actual overlay key remains active. Visual Calibration instruction shortened, Cancel unchanged.
- Toast keeps a 12 point clearance above the ordinary 32 point strip, with shared inset; no toast lifetime or queue changes.

## Validation

Five added Rust test declarations cover narrow-width selection, context-only/empty state, allocated row height, navigation mode and preference behavior, and filtered counts. Existing tests retained. Static patch and source checks only; Cargo/rustc and interactive SDL execution are unavailable in this environment.

Run `./tools/check.sh benchmark-output/r06-r25-d`. Brief visual check: Library normal/search/scan, Settings/Profile, live/recorded Results and disabled replay tooltip, Replay controls/timeline and narrow window. Toggle Vim keymap and Mode indicator if practical. No required performance capture for this presentation-only change.

Limitations: actual panel geometry, wrapping of Replay controls and tooltips require local visual verification; the shared toast clearance is for ordinary status strips, not an adaptive reservation for every action panel. No screenshots or measured performance are claimed.
