# P3-R04-R5 — Integration & Regression

Baseline: `quatrill-current(3).zip` plus all six R03 and five R04 patches through R4, including R2 Structured. The accepted page/group/row design remains unchanged. No new features, dependencies, database migration or scoring/timing/render algorithm changes.

## Findings and fixes

| Source | Finding | Resolution |
| --- | --- | --- |
| `ui/library.rs` | Focus loss did not clear IME/suppressed text on every page; queued menu commands could remain. | Clear shared composition/suppression state and pending page commands, cancel editing, ignore keydown/text while unfocused, stop text input. |
| `ui/settings_nav.rs` | Native cancellation released focus after widget registration; repeated focus-loss events could erase pending rollback. | Release before registration and preserve the first pending rollback/release. |
| `main.rs`, `ui/session_nav.rs` | F2/F3 reached the transport before replay adjustment/popup arbitration. | Modal/editor ownership blocks transport shortcuts; non-adjustment keys are consumed in the keyboard draft. Preserve normal F2/F3 and lane handling. |
| `ui/navigation/menu.rs` | Dragging a native slider did not necessarily move logical focus. | Track drag-start as focus-only; never activate the target a second time. |
| `ui/library_nav.rs`, `ui/library.rs` | Difficulty target ID was stable, but its action carried an index that could become stale on refresh. | Carry chart ID and resolve it against the current selected song on activation. |
| `ui/history_nav.rs` | Identity lookup built temporary NavIds for each scanned history row. | Decode score ID once, compare chart IDs directly. Virtualization retained; no timing measurement claimed. |

Existing directory Remove target IDs already use path identity; no change needed. All ordinary Groups still use explicit rows; logical lists remain virtualized. PageStack retains the parent NavFrame. No changes to calibration sampling, gameplay lane timestamps, replay journal, scoring engine or audio mixer. Minimization now follows existing focus-loss handling in sessions.

## Automated validation

```sh
bash tools/phase3-r04-check.sh /tmp/quatrill-r04-check
```

The script runs locked app navigation tests, the entire workspace test suite, and the release build, with separate logs and explicit success/failure status. It does not launch the game, scan songs, or write personal scores/preferences. Use a new output directory. Five additional unit tests cover stable history identity, repeated native rollback, modal ownership, mouse drag focus without duplicate activation, and single-group motion boundaries. Existing tests retain row structure, tab cycles, action transitions, virtual lists, page memory, calibration/Replay and configuration coverage.

Artifact environment: no Rust toolchain; unit tests and release build are **not run**. Patch forward/reverse application, Git whitespace checking and shell syntax check are performed separately. Do not interpret a successful patch application as a passing build or runtime test.

## Manual regression matrix (pending)

| ID | Surface | Procedure and expected result |
| --- | --- | --- |
| N01 | Library | Startup selects Songs; Tab and Shift+Tab cycle Toolbar, Filters, Packs, Songs, Details and conditional Notice; skip unavailable targets; remember each group. |
| N02 | Library | On a non-first control, j/k enters the first legal control of the adjacent row; h/l remains in the row; no boundary wraps. Songs left/right changes difficulty. |
| N03 | Library | gg/G and half-page traverse a long list; cursor reveal follows selection without disturbing ordinary mouse scroll. Confirm Pack -> Songs -> Play -> launch; mouse double-click still launches. |
| N04 | Library | Search with / and Ctrl+f; input hjklgg, punctuation, clipboard and Chinese IME; Enter first result, Escape restore, empty query result remains at Search. |
| N05 | Library | Edit Sort, rate, speed, MSD and song offset; Enter applies, Escape restores; switch groups after editing; refresh/reorder charts and confirm a difficulty without using a stale index. |
| N06 | Library | Favorite, preview, random, clear, unavailable audio, refresh and Dismiss; disabled targets skipped; no accidental action from cursor motion. |
| N07 | Scores | Records/Songs remember their own query, focus and scroll; filter and search; body Enter opens correct page, Replay column skips unavailable entries and preserves column. |
| N08 | History | Rate filter and empty result; navigate Record and Replay columns; open Recorded Results; Back restores previous focus and scroll; Go to song resolves exact chart. |
| N09 | Results | Live Retry and recorded Watch replay defaults; unavailable replay fallback; read-only half-page scroll; Retry, Watch, History and Back activate once. |
| N10 | Replay | Dock rows, ±5s, timeline adjustment and legal speed choices; Enter commits, Escape cancels; F2/F3 do not interrupt an editor/popup; Space/F2/F3 work in Normal. |
| N11 | Gameplay | Custom lanes (including j/k), lane release, pause, countdown, Retry, Resume and Back; no menu navigation while playing. Old scores and replays still reproduce correctly. |
| N12 | Settings | All declared sections reachable by Tab; each dynamic control reachable only when enabled; scroll reveals active target; theme/directory changes preserve stable identity. |
| N13 | Settings | Keyboard drafts and native mouse inputs, RGB/hex, path and key binding fields, timing offsets; text and IME; cancel/commit; mouse drag changes logical focus without duplicate activation. |
| N14 | Calibration | Audio/Visual selection -> Start, exclusive input during run, valid Apply/invalid Retry defaults, cancel/back; no extra score record; settings offset changes only on Apply. |
| N15 | All | Open help and close with Enter/Escape; disable Vim and confirm arrows/Tab remain; toggle indicator, restart; defaults and configuration persist. |
| N16 | All | Focus loss/minimize during edit, popup, navigation and calibration; return focus; no leftover IME, pending gg, repeated Enter or stale shortcut; check mouse/keyboard alternation. |
| N17 | All | Resize narrow/wide; cursor stable, no clipping of required controls; verify all visible controls with each relevant group; no added or duplicate commands. |
| N18 | Runtime | Compare R4 vs R5 using same machine/song/settings: idle usage, preview, FPS/frametime overlay, replay and judgment parity. Record measured values locally, not assumed here. |

## Scope and limitations

- No benchmark was run; the history lookup change removes per-record identity allocations but does not establish a measured CPU/FPS improvement.
- SDL menu shortcuts still use physical scancodes. Native slider text focus and IME arbitration require device validation; no unverified claim of complete input method support.
- Half-page commands apply to logical lists and Results read-only scrolling. Compact control groups retain row motion. Menu command batches may drop later commands after a business action to prevent stale activation; rapid interaction should be checked locally.
- All R04 implementation rounds are delivered. Mark R04 complete only after local regression and manual acceptance; further feature/performance work is outside this patch.
