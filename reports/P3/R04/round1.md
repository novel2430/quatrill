# P3-R04-R1 — Navigation Foundation

Baseline: `quatrill-current(3).zip` plus R03 r1, r2, r2-ui-fix, r2-ui-fix2, r3 and r4. This round introduces reusable infrastructure, not full UI navigation. No dependencies, scoring, replay, audio, schema or config changes.

## Implementation

- `ui/navigation/controller.rs`: stable structured IDs, ordered groups, spatial and borrowed logical providers, disabled/empty target resolution, directional motion, half-page motion, group wrap and memory, per-page focus state, explicit action transitions, edit origin, exclusive state, mouse-focus visibility. Logical providers do not create offscreen egui widgets. `Intent` carries screen-local typed actions and `FocusChanged` carries the target ID/slot for selection and scroll reveal. `ActionOutcome<PageTransition<P,S>>` lets the page perform domain mutation and return its desired focus transition. Resolve against the post-action registry; a failed action should not request a transfer.
- `ui/navigation/keymap.rs`: Standard and Vim share `NavCommand`. Modifier handling, 700 ms gg sequence, one-shot/repeat rules, native text/popup and adjustment routes, exclusive pass-through. Text editor completion is reported by the widget; adjustment Enter/Escape are owned by the router.
- `ui/navigation/sdl.rs`: physical SDL menu scancode adapter for existing Library. This preserves current physical-key mapping; logical keyboard layout and paired text-event arbitration are integration work, not claimed solved here.
- `ui/navigation/widgets.rs`: egui response geometry and clipped square QDS focus outline; no layout mutation.
- `ui/navigation.rs`: one `NavFrame` per existing stack entry; transient edit state resets on push/pop/reset, parent focus memory survives. Session surfaces can own the same frame/controller; real session routing remains R3.
- `ui/library.rs`: existing shortcut dispatch now uses the shared Keymap/InputRouter. Existing Enter still launches directly; old arrows/hjkl, Home/End, / and ten-row page movement retained. gg/G and Ctrl+f/u/d available in Library Normal state. Tab still has native behavior; no group registry or cursor paint is connected to production pages in R1. Prefix reset on page transition, resume, mouse down and focus loss. Calibration's running event handler still takes precedence. Settings remains native and existing text focus flags gate the transitional adapter.

## Integration pattern

1. Register groups in Tab order with default item; create a borrowed logical provider for virtual lists. `NavId::dynamic` accepts structured `OsString` keys, including paths. `locate` must validate stable ID and `target` must report disabled holes.
2. Map each raw menu key exactly once to a route. For native text, pass through IME/clipboard and let the widget finish the edit. For exclusive, route physical events to existing session/calibration code.
3. For a command, call `NavFrame::command`. `FocusChanged` updates follow-selection and scroll target, not activation. `Activate`/`BeginEdit` carry a screen-local action. Mouse uses the same business handler with `mouse_focus`.
4. Execute domain action. Rebuild/reborrow registry after mutation, then apply returned `FocusTransition`. Begin edit *before* transferring to a search field to preserve opener. `finish_edit` applies the success/cancel transition and clears edit origin. Enter/leave exclusive explicitly for gameplay and calibration; `None` alone is not a lasting suppression of default focus.
5. Use `widgets::paint_cursor` on the focused response, not selected data. A group that is empty or absent is skipped; stable identity survives reordering, fallback uses former slot. Normal directional motion never crosses groups.

## Test and remaining scope

Pure Rust tests cover default focus, boundaries, forward/reverse cycle, disabled/empty groups, action transfer, edit restore, dynamic reorder, missing group, mouse visibility, exclusive state, spatial selection, a 5,438-row virtual table with bounded target lookups, keymap equivalence, repeat, modifier and gg timeout. Stack tests cover returning to original focus and clearing transient edit state.

Run `cargo test --locked -p quatrill-app ui::navigation` and `cargo run --release --locked -p quatrill-app`. The container has no Rust toolchain, so these tests have been authored but not compiled or executed here. Verify patch application independently. The previous design is retained in `spec.md`.

R2 must connect all Library groups, actual scroll reveal, search transfer and common Action handlers, replace legacy dispatch, and solve same-batch mouse/keyboard focus and paired SDL text arbitration. R3 connects scores/history/session surfaces and transport priorities; R4 connects Settings/Calibration/native editing and persisted Vim preferences/help. Do not consider those behaviors complete based on this foundation alone. Ordinary controls' offscreen registration/reveal and spatial group page scrolling are page integration work.
