# P3-R05-R3 — Unified Page Header & Results Polish

## Scope

Baseline: user-provided R04-complete snapshot `quatrill-current(4).zip`, plus R05-R1, R1-test-fix, R2, R2-ui-fix and R2-replay-spacing in order. No dependency, configuration, replay schema, scoring or audio-clock changes.

## UI

- `ui/header.rs`: shared non-resizable top panel, 68 pt nominal height (36 pt controls + 16 pt top/bottom), 20 pt horizontal inset, 10 pt gap, 24 pt page title, theme separator. Actual height can expand if font/layout demands it. Library preserves its brand and tagline; tagline is hidden when space for tools is limited. Library filters live in a separate fixed panel.
- Scores, Chart History, Settings, Calibration, Live and Recorded Results: Back on the left, followed by page title. Scores reload moves to the top-right, before Settings. Duplicate body headings removed where redundant; calibration stage titles and chart title remain.
- Replay: Back (Esc) / Quit (Esc) in the leading HUD corner via a small transparent overlay, including Minimal HUD. Song metadata starts after the actual button bounds and is clipped before the accuracy area. The NoteField, timeline, playback controls, spacing, and speed dropdown remain unchanged. No opaque full-width header on Replay.
- Pause/countdown: centered modal retained, order Back/Quit, Retry, Resume/Cancel. Resume/Cancel primary; Retry and Back shortcut-only text with complete tooltip. Transitional menus retain Back and Retry.
- Results: remove Previous best, Pack, Charter lines in shared player/song components. Keep subtitle, history, grade, new-best indicator, metrics, charts, layout, and stored data. Previous-best snapshot remains in SaveStatus (explicit allowance for now-unused field).

## Navigation

- Scores toolbar visual and logical order Back, Reload, Settings. Library existing RTL registration still yields Refresh, Scores, Settings. No new IDs for existing actions.
- Session Back registers in TOOLBAR for Replay and Live Results. Playback controls / results actions remain in ACTIONS, with existing Toggle / Retry default. Preview Results with no actions falls back to Back. Pause remains one group; default Resume/Cancel remains unchanged. Session input routing and actual exit destinations unchanged (CLI Quit preserved).
- Settings overall content redesign, NoteSkin, and gameplay HUD animation remain R4–R6 respectively.

## Validation

Added tests for header size and leading Back placement, session default focus, Tab to header and activation, and Preview fallback. Rust build/tests not executed in this environment (no cargo/rustc). Local acceptance: check all page headers, Scores reload, Tab order, Replay minimal/standard HUD and narrow windows, Pause and Countdown, ordinary/preview/replay/recorded results, calibration Back while running, and all theme presets. Verify no Previous best/Pack/Charter text in Results and no loss of history, song identity or score-save behavior.
