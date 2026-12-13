# P3-R04-R3 — Scores & Session Navigation

Base: Phase03 R03-R4, R04-R1, R04-R2 and R04-R2-structured applied in order to the user-supplied P3-R02 snapshot.

## Implementation

- `navigation/menu.rs`: shared declared-row registry, current-frame intent resolution, explicit outcome/focus transitions, mouse focus, scroll reveal and read-only half-page scroll.
- `history_nav.rs`: shared virtual logical table provider. Stable chart ID for Songs and attempt ID for Records and Chart History. Replay is a separate logical column where the source UI actually exposes it. Disabled replay cells are skipped, preserving the operation column on vertical motion. No egui widgets for offscreen rows.
- Scores: top toolbar (including Reload on a separate logical row), tab/filter group, list, conditional notice; separate tab queries, scroll state and active ID. Search uses native text editing and commits to the first visible record or search field if empty. Escape restores the origin and preserves query. Switching tabs restores the target tab's valid last item or first item.
- Chart History: top Back, rate filter row, logical history table, conditional notice. Selecting a nonempty rate moves to its newest attempt.
- Recorded Results: toolbar and action row, fallback from unavailable replay to legal Play/Go to song. Live Results: one action row with Retry/Replay again default or Back for Preview. Read-only result body scrolls with PageUp/Down or Ctrl+u/d.
- `session_nav.rs`: shared row controller with independent session surface state. Replay timeline first row and dock buttons second row; Play/Pause default. Timeline keyboard draft (one source second per step) and legal viewing-speed draft commit on Enter, discard on Escape. Original mouse seek and speed dropdown retained. Gameplay pause/countdown controls register only those present; Resume or Cancel default, Retry fallback in transition.
- SDL: ordinary navigation routed only on menu surfaces; production Gameplay running still goes through the preexisting timestamped lane path. Existing F2/F3, performance key and replay Space remain. Replay Left/Right now navigate rather than seek. Calibration untouched.

## Decisions / limitations

- Scores Songs has no independent Replay button in the actual R02 UI. No new button added; use chart history for replay. The original spec corrected accordingly.
- History table provider builds a vector of borrowed record references per draw, not full row widgets or replay payloads. Cursor reconciliation occurs after current-frame registration, with reveal on the next draw.
- Speed keyboard adjustment is a draft on the existing control, not a separate popup. Native mouse popup retains egui handling. Session event batches stop resolving queued normal commands after a business action, so a very fast edit sequence may need additional UX work. Settings, calibration navigation, help and configurable keymap remain R4.
- This container has no Rust toolchain; compilation, native popup behavior, focus/IME, transport and deterministic replay require local tests. New unit tests are supplied but unexecuted here. Patch checked in an independent baseline and reverse checked; no claim of runtime verification.

## Local checks

```
cargo test --locked -p quatrill-app
cargo run --release --locked -p quatrill-app
```

Exercise: Records/Songs search, empty results, tab memory, unavailable replays, filter transfer, history return, Go to song, saved/preview/replayed result actions, half-page scroll, Replay timeline/speed commit/cancel, native popup escape, pause/countdown/transition controls, custom gameplay keys, old replay determinism.
