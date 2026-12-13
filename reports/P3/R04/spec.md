# Quatrill P3-R04 — Navigation System & Vim Keymap

Status: design specification, not implementation. Baseline: `quatrill-current(3).zip` + P3-R03 r1, r2, r2-ui-fix, r2-ui-fix2, r3, r4 (applied in that order; all six `git apply --check` and applications succeeded). No source modifications. Production UI is in scope; lab/CLI debugging UI is not redesigned. The tables below specify target behavior, not claims that behavior already exists. Decisions marked proposed refine previous discussion.

## 1. Contract

- Exactly one logical Navigation Cursor per active surface, or none during exclusive input. Selected, Hover, Active, Editing are distinct. Use existing QDS `focus` color and square outline, no layout shifts. Mouse hover does not move cursor; click transfers it and follows the same business action; mouse-only interaction hides outline until navigation resumes. Mouse scroll keeps logical focus; next keyboard motion reveals focus.
- Normal: directional motion stays in current group, clamps at edges; Tab/Shift+Tab alone cycle available groups, skip empty/disabled groups, wrap at ends. Explicit business actions may transfer across groups. Never infer cross-group movement from geometry. Ordinary groups declare ordered logical rows: left/right stays within a row, up/down enters the first enabled control of the adjacent nonempty row. Virtual lists use logical indices and scroll reveal; score tables preserve the active operation column and skip holes. No geometry-based motion.
- Edit: text (search, paths, keys, numeric text), adjustment (slider/drag value), popup (combo/color). Input owner is exclusive; text/IME and clipboard shortcuts reach egui, no Vim motion or group cycle. Enter commits or accepts; Escape closes/cancels edit before page back. For normal text/numeric adjustment store pre-edit value and restore on explicit cancel (proposed); search Escape keeps live query and restores origin if still valid (proposed); do not undo a committed action. Slider edits use left/right or h/l, optionally up/down for steps, existing bounds; native numeric typing takes priority. Dropdown uses arrows, Enter/Escape; color popup must support keyboard RGB editing and exit without requiring mouse (proposed: use native text fields where practical or shared RGB editor). Tab in a popup belongs to popup, not page. Mouse direct editing still works.
- Exclusive: actual playing and calibration Running; preserve physical SDL scancodes, original timestamps, key-up, repeat rejection, focus loss clear, transport/audio semantics. Running Calibration Escape cancels to Ready; mouse Cancel and toolbar Back remain. Pause, replay dock and completed result are menu surfaces, not lane input. Never feed a consumed GUI key or its text event to gameplay or vice versa.
- Motion: arrows/hjkl; Home/End and gg/G; PageUp/PageDown and Ctrl+u/d half visible viewport (proposed for both); no wrap for items; Tab/Shift+Tab wraps groups. Enter activates; Escape popup/edit -> page back or existing session exit; root Library Escape no-op. `/` and standard Ctrl+f focus searchable page (Ctrl+f proposed), no search on pages without search. `f` favorite, `r` random, +/- rate in Library only, `?` key help (existing spec, proposed scope Normal only). F2/F3 and performance key retained in session; do not globally steal user lane keys. Vim toggle gates Vim-only bindings; ordinary arrows/Tab/Enter/Esc remain. Keep Vim enabled by default (proposed, because existing Library has hjkl). Keymap uses modifiers and logical text where appropriate, including uppercase G and slash, distinguish key repeat for motion vs one-shot actions. No Hint Mode, command mode, custom keymap editor, gamepad implementation, new navigation pages or TUI.
- Focus precedence: explicit successful action target > restore parent stack frame > first entry default > same group legal fallback (nearest stable item by former position) > next available group > no cursor. Group remembers last item; page instance remembers active group, including separate Records/Songs state, chart history instance and rate filter. Fresh entry defaults, Back restores. Do not index by screen coordinates, transient row position or egui auto IDs.

## 2. Page/group inventory (actual controls, proposed grouping)

Order shown is Tab order; `*` indicates default. Footer Notice is conditional, appended at end on pages with existing Dismiss. Read-only headings, art, metrics, graphs, separators, text labels, splitter handles, scrollbar thumb are not cursor targets; scroll content through list navigation or page scroll. No fabricated toolbar in session screens.

| Surface | Group | Targets in actual source | Default / rules |
|---|---|---|---|
| Library | Toolbar | Settings, Scores, Refresh | Refresh disabled scanning; preserve original error handling |
| Library | Filters | Search, Clear, Sort (Relevance/Title/Msd/Recent), MSD range toggle, min/max, Rate, Random | disabled min/max skipped; range coupling retained |
| Library | Packs | All songs, Favorites, Recently played, virtual pack rows | stable root+pack identity; j/k changes scope and preview; Enter -> Songs |
| Library | Songs* | virtual song rows | current selection; j/k changes selected song and preview; existing h/l chart step remains within this logical group (proposed), not cross-group; Enter -> Details/Play |
| Library | Details | Play, View history, Replay PB, difficulty tiles, C-Mod/X-Mod, current speed slider, Song Offset numeric + Reset, Autoplay, Favorite/Unfavorite, Preview | first Play if available, otherwise first legal; difficulty tiles select on activation; empty details skipped |
| Library | Notice | Dismiss | conditional |
| Scores | Toolbar | Settings, Back to library, Reload scores | combine reload from body header with top buttons |
| Scores | Tabs & Filters | Records, Songs, current tab Search, Clear | tab activation -> corresponding list, empty -> search/filter |
| Scores | Score List* | Records row body + replay, or Songs row body (actual current table has no replay button) | newest/last played first on fresh entry; remember tab-specific identity; row body activation Details/Chart respectively |
| Scores | Notice | Dismiss | conditional |
| Chart History | Toolbar | Back | |
| Chart History | Filters | All rates, each available rate | selection -> History (first or remembered valid item); no records -> Filters |
| Chart History | History* | record body + replay | newest visible, independent rate identity |
| Chart History | Notice | Dismiss | conditional |
| Recorded Results | Toolbar | Back | |
| Recorded Results | Actions* | Watch replay, Play again, Go to song | first enabled Watch replay, then Play again, Go to song; if none Toolbar |
| Recorded Results | Notice | Dismiss | conditional |
| Live Results | Actions* | Back/Quit, Retry or Replay again, Watch replay, View full history | Retry (Replay again if replay result); Preview -> Back/Quit; Watch replay only Saved, full history only library+Saved; no interactive top toolbar |
| Replay (running/paused) | Playback Controls* | timeline, Play/Pause, -5s, +5s, Restart, View speed dropdown, Back/Quit | Play/Pause; transport disabled controls skipped; only existing bottom dock, no Toolbar; actual viewing rate limits preserved |
| Gameplay running | none | configured 4 lanes, F2, F3, performance, Escape | exclusive |
| Gameplay paused | Pause Actions* | Resume, Retry, Back/Quit | Resume; Countdown: Cancel, Retry, Back/Quit; Pausing/Resuming/Restarting: only actual enabled Retry and exit; return to exclusive on resume/retry |
| Calibration Ready | Toolbar | Back | |
| Calibration Ready | Mode Selection | Audio, Visual | mode activation -> Start (proposed) |
| Calibration Ready | Actions* | Start | Start -> exclusive Running |
| Calibration Running | none | existing mouse Back/Cancel, Escape cancel, lane sampling | no normal navigation, no score creation |
| Calibration Results | Toolbar | Back | |
| Calibration Results | Actions* | Apply offset, Retry, Discard | Apply if suggestion valid else Retry; Apply/Discard -> Ready/Start; Retry -> Running |
| Calibration Ready/Results | Notice | Dismiss | conditional |

### Settings (actual `library.rs::settings`, `gameplay.rs::options_ui`, `timing_ui`)

| Group order | Targets |
|---|---|
| Toolbar | Back |
| Appearance* | theme tiles (dynamic registry), Reload themes |
| Songs Directories | each Remove (disabled while refresh or only one root), path text input, Add, Apply and refresh |
| Preview | Automatically preview selected song |
| Gameplay / NoteField | Arrow/Circle/Block, Lane/Beat, active 4 lane or 5 beat color editors, HUD Standard/Minimal, width, opacity, Reverse, C-Mod/X-Mod, active speed |
| Gameplay / Lane Keys | 4 key-name text inputs, Apply keys, Reset gameplay defaults |
| Gameplay / Hit Feedback | Visual intensity, Off/Percussive, Hit sound volume (disabled if Off), Dynamic hit feedback |
| Gameplay / Background | Background brightness, Background video |
| Gameplay / Audio & Display | Music volume, VSync/Fixed FPS/Unlimited, FPS cap + 60/120/144/240 presets (Fixed FPS only) |
| Timing & Calibration | Global Offset + Reset, Visual Offset + Reset, Calibrate |
| Keyboard Navigation (new) | Vim enabled, Show mode indicator, Keybindings help |
| Notice | Dismiss, only when notice exists |

Appearance default selected theme, else first. Settings subdivisions within existing Gameplay section are logical only; no need to rearrange UI. Color popup keyboard editing is part of keyboard-first coverage. Editing root path/key draft does not implicitly Add/Apply; activation of Add/Apply validates existing business rules. Gameplay Reset keeps offsets (R03). Help overlay has its own close action and restores opener. Status indicator uses existing footer where appropriate, not a new large bar.

## 3. Action transitions

| Action | On success | On failure/empty |
|---|---|---|
| Search start (Library, Scores) | save origin; focus Search, enter Edit | no-op on pages without search |
| Search typing | live query, focus stays on edit | empty results allowed |
| Search Enter | Normal, first matching row (or retained current if still valid; proposed use first for explicit search submit) | Normal, search field active; never target empty list |
| Search Esc | Normal, keep query, restore origin if legal | search field / nearest legal fallback |
| Clear search | clear query, Stay at Clear (proposed) | no-op |
| Move pack/song | update selection, preview and filter using existing model, Stay | clamp at boundary |
| Confirm pack | Songs/current visible selection | Stay in Packs if empty |
| Confirm song | Details/Play; does not launch automatically | Details first enabled; stay Songs if no legal Details |
| Difficulty tile activation | select chart, Stay tile | revalidate chart |
| Random | select random row, Songs/selected row, reveal | Stay if no rows |
| Favorite / preview / toggles / Reset / sort / slider changes | Stay; if target disappears reconcile | notice, no double action |
| Play | validated launch -> exclusive Gameplay | preserve origin and notice |
| Scores tab activation | switch tab, restore target tab last row or first; transfer list | stay filters if empty |
| Rate filter Chart History | History/remembered valid or first row | stay filter if empty |
| Score row body | Records -> RecordedResults; Songs -> ChartHistory; History -> RecordedResults | stay row, notice |
| Replay row action | launch existing recorded replay from Records or Chart History | disabled skipped / notice; never use best unless PB action |
| Go to song | reset stack/filter via existing action, Library/Songs exact chart, reveal | stay RecordedResults, notice |
| Settings/History/RecordedResults/Calibration open | Page default | Stay on error |
| Back from stacked page | restore exact parent frame and cursor | root no-op |
| Back from gameplay/replay/results | restore launching surface | existing CLI quit behavior retained |
| View full history from live saved result | existing `completed_history` creates historical equivalent then history, default History | notice; preserve existing stack semantics |
| Replay timeline | enter Edit, draft seek; commit once on Enter/drag release; Esc discard | disabled until transport allows; no queue flooding |
| Replay speed | keyboard Adjustment draft or mouse popup select valid rate; Stay dock control | retain current speed |
| Replay Restart / Results Retry | existing transport action; reset surface default after actual restart | no repeated activation |
| Pause/resume/countdown | pause menu default Resume, then exclusive upon resume; countdown Cancel -> Paused | follow real transport state |
| Calibration Select | Ready/Start | Stay if unchanged (proposed) |
| Calibration Start/Retry | exclusive Running | Ready/Start, notice |
| Calibration complete | Results/Apply or Retry | Ready/Start on error |
| Calibration Apply/Discard/Cancel | Ready/Start; only Apply persists correct mode offset | no action if invalid suggestion |
| Help popup close | Restore opener | fallback if opener vanished |

Replay collision (R3 implementation): arrows and hjkl navigate the declared dock rows in Normal. Space/F3 retain pause/resume, F2 restart, and the explicit -5s/+5s controls seek. Timeline keyboard adjustment moves in 1-second steps and commits once on Enter; Escape discards the draft. Viewing speed keyboard adjustment walks legal rates; the original mouse dropdown remains. Native popup input is passed to egui, including Escape. R5 blocks F2/F3 while a Replay draft, native popup or help modal owns input; outside those states F2/F3 retain their transport priority. Results support half-page scrolling of the read-only body. Verify on device.

## 4. Reusable interface sketch (not compiled)

```rust
// navigation owns only routing/focus; screens own domain actions.
enum InputMode { Normal, Edit(EditKind), Exclusive(ExclusiveKind) }
enum EditKind { Text, Search, Number, Adjust, Popup }
enum NavCommand { Move(Direction), First, Last, HalfPage(i8), CycleGroup(i8), Activate, Back, Search, Help }
enum FocusTransition { Stay, Group(GroupId), Item(NavId), Restore, PageDefault, None }
enum PageTransition { Stay, Push(Page), Pop, ResetToLibrary, Launch(SessionRequest) }
struct ActionOutcome { page: PageTransition, focus: FocusTransition, /* error/notice via existing owner */ }
struct NavTarget<A> { id: NavId, group: GroupId, enabled: bool, rect: Option<Rect>, kind: TargetKind, action: A }
enum TargetKind { Button, Toggle, Select, Text, Number, Slider, Popup, RowBody, RowAction }
```

Use generic screen-local typed action enum or adapter; do not centralize all domain mutation in NavController. Registry `register` for drawn response and `register_list`/logical provider for virtual rows; `resolve(command) -> Intent`, page handler returns `ActionOutcome`; same action from mouse and keyboard. `FocusTransition` applied after layout/data changes, not before a failed action. For list movement emit selection intent where follow-selection is required, not activation. `NavFrame` belongs to stack frame or session surface; store active group/item, last item per group, edit origin, visibility; keep last item per tab/filter where needed. Use `SongKey` (root, pack, song), chart_id, score.id, rate_key, theme.id, directory path, stable static control IDs; for Songs scores use chart_id rather than latest score ID. Reconcile after reload/filter/delete, do not reset to first on every frame. Virtual providers expose count/index/id/enabled/action and reveal offset; do not construct rects/egui widgets for all rows. Declare rows and left-to-right order explicitly (`NavRows`, `NavRow`, `VerticalPolicy::FirstEnabled`); geometry is only for cursor painting and scroll reveal. Use `PreserveColumn` for score tables (logical providers preserve columns by default). Skip disabled items and empty rows; no wrap. Stable IDs survive layout changes. One owner per raw event; avoid double Enter activation from egui and dispatcher, suppress paired text only for consumed command, keep IME and key release intact. Reset pending gg sequence on mode/page change, nonmatching key and timeout. Keep navigation independent of audio/render hot path.

## 5. Implementation order and acceptance

- R1 foundation: types, keymap, input routing, stable IDs, group registry, focus transition, stack/session boundaries, mock unit tests. Migrate existing `Screen::key` rather than running parallel routers. Test same-group motion, Tab wrap/skip/remember, Action transfer, edit priority, repeat/shift/IME, mouse path, empty/disabled groups.
- R2 Library: all five groups + Notice, virtual lists, difficulty tile + legacy h/l behavior, search and Clear, settings-independent offset input, toolbar and footer, Preview follow selection. Test 5000+ charts, scroll boundaries, resize, filtering, random, missing audio, refresh, favorite removing current item, offset edit and playback return.
- R3 Scores/Chart History/Results/Replay/Pause: two-column logical row navigation, separate tab and filter focus, history paths, session surface defaults, transport guards and shortcut collisions. Test no replay, stale chart, no records, reload changes latest record, Go to song, saved/unranked/preview/replay Results, timeline seek and speed, paused transport/countdown, old replay determinism.
- R4 Settings/Calibration/help: every control listed, nested popup/number/text edit, dynamic conditional controls, mode switch, reset timing isolation, help and indicator, Vim toggle persists. Test arbitrary lane mappings (including arrows/Space/Tab if permitted), IME text, disabled options, root remove/add/refresh, themes reload, cancellation and focus loss, Calibration no score and unchanged timing.
- R5 final integration/regression: every enabled production control reachable by keyboard, no mouse required for primary flows, mouse path unchanged; no clipping at narrow windows, no unwanted cursor jump after redraw, no duplicate actions, no fps/clock/replay regression; update README and docs keymap (old docs Tab=chart, h/l=group is obsolete). No optional Hint Mode round.

## 6. Source audit notes

- `ui/navigation.rs` currently stores only enum Page and stack of page kinds; production live Results, Replay and Pause run in `main.rs::run_session`, outside stack. Need shared controller in both loops, not only `library.rs`.
- `ui/library.rs::key` currently hardcodes j/k, h/l difficulty, Home/End, fixed 10-row PageUp/Down, Enter launches immediately, slash search; modifier filter blocks Ctrl. Current focus flags are `search_focus`, `offset_focus`, scores search flag, Settings text always enabled. Replace gradually; ensure Ctrl/Shift and SDL text input/egui focus ownership are handled, including same event batch.
- `ui/library.rs::draw/top/settings` includes conditional bottom Dismiss, in Library/Settings and other stack pages; top title is read-only. `ui/scores.rs`, `ui/chart_history.rs` use `show_rows` and separate replay hit targets, not one focus target per data column. `ui/results.rs` live top is read-only, recorded results has different buttons. `ui/gameplay.rs::replay_dock` has timeline and buttons, no toolbar. `main.rs::Input::event` currently handles replay arrows/Space before normal lane routing and reserves F2/F3, Esc. `ui/calibration.rs::event` consumes running keyboard events and cancels on focus loss; keep precedence.
- No physical rendering/compile tests or source modifications in this design turn. Implementation proposals still to confirm include fine keymap/default Vim enabled, search cancellation semantics, legacy h/l chart stepping, popup RGB editor, replay shortcut collision resolution, Settings logical subdivisions and help placement. Existing actual UI sizes/theme retained.

### R4 implementation decisions

- Settings explicitly declares section group order and row structure; conditional/disabled controls are skipped. The shared settings adapter uses modal drafts for keyboard edits, with native mouse slider/text/offset controls retained. The RGB swatch uses the same hex/RGB draft editor for mouse and keyboard. Standard F1 help remains available with Vim disabled; `?` is a Vim alias. Help closes with Enter or Escape. Preferences live outside gameplay snapshots, and both menu loops receive the same settings.
- Calibration Mode Selection is an explicit group. Start and test completion move into exclusive input and back to the appropriate action default. The original calibration sampling/clock and score isolation are unchanged.


### R5 integration decisions

- Stable identity applies to business action payloads as well as Cursor IDs. Library difficulty actions resolve the chart ID against the current song after any refresh; history lookups decode scalar identity once per lookup.
- Focus loss/minimize resets the IME state, pending commands, modal/editor state and text suppression. Settings native rollback/release is idempotent across repeated loss events. No normal menu keydown or text input is dispatched while unfocused.
- Shared Menu tracks native drag-start as a focus-only event, without emitting a second business action. Session transport shortcuts are blocked by Replay editors and modal ownership.
- Normal navigation remains row-based and group-bounded. No Hint Mode or new dependency. The half-page command applies to logical lists and the read-only Results body, not ordinary compact control groups. Menu commands after the first business action in a batch may be discarded to avoid stale activation across state changes.
- `tools/phase3-r04-check.sh` runs navigation tests, workspace tests and the locked release build. Runtime SDL/egui, IME, Replay parity and measured performance are still local acceptance items; see `round5.md`.
