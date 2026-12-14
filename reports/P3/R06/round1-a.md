# Quatrill — P3-R06-R1-A: Baseline & Architecture Audit

**Status:** Static audit and baseline tooling delivered; local Rust and graphical baseline pending.
**Source:** `quatrill-current.zip`, archive comment `829ad3faf3f1c0264109828e28538639d3e84941` (R05 complete). The archive has no Git history; original working-tree status cannot be reconstructed.
**Scope:** Architecture and behavior characterization only. No production implementation, dependency, schema, replay-format or UI changes. This document refines the R06 plan's R1 architecture to the subsequently approved hierarchical Activity Stack; R1-B–F are internal implementation stages.

## 1. Baseline inventory

Physical Rust source lines (including whitespace, comments and tests) and literal `#[test]` declarations in `crates/`, excluding vendored RSSP, measured on the unmodified archive. Declaration count is not executed-test count.

| Crate | Rust files | Lines | Test declarations |
|---|---:|---:|---:|
| App | 75 | 14004 | 298 |
| Core | 6 | 853 | 27 |
| Content | 9 | 1077 | 17 |
| Media | 5 | 751 | 21 |
| Total | 95 | 16685 | 363 |

Workspace edition 2024, version 0.0.1, release thin LTO. App uses bundled SDL by default (optional system SDL), egui-sdl3 canvas backend, rusqlite bundled SQLite, nucleo matcher, serde/TOML, SHA-256 and the three internal crates. Core has no external dependencies. Content depends on Core, vendored RSSP, pinned minacalc-rs/sys 527.1.0, rusqlite and SHA-256. Media depends on CPAL 0.18.2 (PipeWire/PulseAudio) and crossbeam-queue. The current crate graph is acyclic and already useful; keep it. No dependency elimination is justified by this static pass alone. Inspect actual resolved features and lint results when Cargo is available.

Existing evidence: `reports/P3/R05/R07/{fixes-01-02,toast-02-03-04,unified-toast}.md` document watchdog/presentation/toast changes and explicitly distinguish source validation from unavailable Rust/real-device validation. Historical reports and test declarations are not proof that this snapshot passes. Existing `phase3-r05-r6-check.sh` executes locked workspace tests and release build; existing capture CLI, `summarize.py`, `summarize-audio.py` and R05 feedback benchmark provide comparable raw measurements. Do not treat synthetic or old reports as measured current baseline.

## 2. Architecture audit (four crates)

Paths are relative to `crates/`; findings are based on the actual R05 source. P0 = required architectural work for R1; P1 = address or document a bounded policy in R1; P2 = review/measure in R2–R4, avoid incidental rewrites. Static risk is not a reproduced fault. This is an architectural boundary audit, not a proof of correctness or exhaustive per-line security review.

| ID | Evidence / current design | Decision | Stage |
|---|---|---|---|
| A01 P0 | `app/src/main.rs::run` invokes `Screen::run` and `run_session`; direct CLI also invokes `run_session`. Each loop controls events, rendering, timing and exits. | One Runtime owns polling, scheduling, presentation and application exit. Session/Library supply stateful steps. Preserve CLI-only workflows. | C–D |
| A02 P0 | `ui/navigation.rs::PageStack` owns `(Page, NavFrame)`, `ui/library.rs::Screen` owns singleton page models plus `history_pages` and `recorded_pages`. `back_page` and `GoToSong` manually coordinate stacks. | One ActivityEntry owns model + frame. Remove parallel stacks. Preserve current duplicate-push/root/reset semantics and shared cached preferences. | B |
| A03 P0 | `Screen::open_page/back_page/resume`, `history_launch`, `launch`, `replay_id`, `quit`; `run_session` returns `(back,game.is_some(),history)`. | Typed cross-activity requests and one commit boundary. No shadow state; distinguish return vs process exit vs failure. | B–D |
| A04 P0 | `library.rs::run` batches noninteractive events, commits egui at interactive boundaries, tracks text input/focus; `main.rs::Input::event` dispatches physical lane edges and SDL timestamps; calibration consumes its own events first. | Preserve distinct event policies, use one queue authority. Stop SDL text input on transitions, reset transient input, keep source focus memory, prevent old events from activating new activities. | B–D |
| A05 P0 | `Game<'a>` borrows `LoadedChart.chart`; Core Engine owns its own copied notes, timestamps and mutable states; `ScrollIndex` is constructed from loaded data. | Prefer an owned immutable shared chart handle (e.g. `Rc<CompiledChart>` if main-thread only); audit callers before choosing representation. Never introduce self-reference/unsafe or duplicate entire chart for convenience. Preserve Engine and AutoPlayer semantics; optimization of existing copies belongs to R3. | C |
| A06 P0 | `game.rs::sync` rejects older epochs, resets Engine, AutoPlayer/Replay cursors, feedback and journal on newer epoch; `Transport` waits for audio acknowledgement. `main.rs` guards score saving with `saved_result`/`result_epoch`. | Retain epoch as acknowledgement authority; one attempt completion/persistence gate, distinguish replay seek from new manual attempt. Do not persist on failed/abandoned attempts. | C–D |
| A07 P0 | `main.rs::run_session` polls health before advancing live game, has later checks before completing/saving, finalizes tracker and audio, explicitly destroys native texture. `completed_history` opens historical result only after Session teardown. | Typed terminal outcome; media teardown before history replacement; renderer outlives its textures. Do not create an extra suspended live Session for historical results. | C–D |
| A08 P1 | `ui/preview.rs` holds one decode receiver, a generation, PCM/texture LRU caches, current Audio; `stop` invalidates selection but does not cancel in-flight decode. ResultArt workers separately spawn and return through receiver. | Separate long-lived cache from active playback; stale result guard mandatory; measure/limit detached artwork and preview work; actual cancellation or bounded finish. | E |
| A09 P1 | `analytics/rating.rs::Worker` owns JoinHandle/cancel flag; `stop` joins synchronously on launch/calibration. `analytics/session.rs::Writer` uses bounded sync channel and joins in Drop. | Separate request-cancel, completed/reaped, and shutdown. Never weaken terminal write guarantees; bound waits or move out of interactive paths as appropriate. | E |
| A10 P1 | `content/src/library/mod.rs::refresh_background` owns connection/Calc in worker; returns receiver only. Database refresh transaction covers scan; read/write busy timeouts differ. | Retain worker-local connection/Calc and transactional refresh. Explicit application-level worker ownership, completion and exit policy; no DB/Calc moved across threads to simplify API. | E |
| A11 P1 | `media/src/video.rs::Decoder` has bounded queue and Drop cancel; detached supervisor kills/waits child and joins reader. `app/src/background.rs::Slot` destroys native texture explicitly. | Preserve bounded frames and renderer-thread destruction; verify asynchronous child reap and cancellation under repeated entry/exit. | E |
| A12 P1 | `media/src/source.rs` FFmpeg PCM decoder caps decoded bytes (256 MiB), kills on read failure, waits on child. No wall-clock deadline/cancel during blocking read. | Keep immutable PCM sharing; add bounded/cancellable preview/artwork policy if practical, do not add blocking work to frame or callback. Large decode is a measurement candidate, not a proven stall. | E/R3 |
| A13 P0 | `media/src/output.rs::Audio` owns CPAL stream, shared queues, clock, capture; `finish` drops stream then polls/flushed capture. Mixer/audio callback communicates via queues/atomics. | Leave callback boundary intact, keep event/anchor domain, preserve clock/health and explicit finish. No UI lifecycle dispatch or locks in callback. | C–E |
| A14 P1 | `ui_canvas.rs` owns egui State/output/Painter; raw SDL calls and `unsafe_textures` need explicit destruction. `main.rs` creates window/canvas before app and calls `g.destroy()` after closure. | Application owns Canvas; drain Activity/native textures before painter destroy. Audit early `?` cleanup paths, including texture update failure and capture I/O. Avoid a global unsafe texture store. | D–E |
| A15 P1 | `ui/calibration.rs::Screen::reset` drops stream synchronously; Library loop special-cases visual pacing, restores VSync; calibration audio uses covered-position mapping. | Calibration is a full Activity, with its own internal running state. Preserve input capture, audio/visual differences, pacing restore and settings apply/cancel. | B/D/E |
| A16 P2 | `content/src/lib.rs`, `assets.rs`, `background.rs`, `difficulty.rs`: parser and timing adapter, local media resolution, chart identity and pinned native calculator. | Keep parsing/compilation and hash semantics independent of UI. No new content abstraction in R1. Validate fixtures/parity later. | R4 |
| A17 P2 | `core/src/{chart,judgment,autoplay,patterns}`: immutable compiled chart/index, mutable Engine, deterministic journal, pure pattern and autoplay logic; asserts/unwrap tied to local invariants. | Keep platform-independent boundary and scoring algorithm unchanged. Review preconditions (positive finite rate, offset for hit, lane bounds), do not blanket-replace valid assertions. | C/R4 |
| A18 P2 | `ui/profile/*`, `render/*`, `feedback.rs`, `ui/settings/*`, `ui/navigation/*`: reusable design and rendering/nav modules already exist. | Keep existing primitives/controller and visual behavior. Move ownership, not duplicate drawing. QDS consolidation, formatting, graph helpers go to R2. | R2 |

### Additional risks to explicitly characterize

- `Screen::resume` invalidates Scores/Profile, refreshes recent/PB and reloads *all* open historical models, not merely the current page. Preserve visibility/freshness via explicit score-change invalidation rather than silently removing it. Current page models may retain filters across Pop/reopen because they are singleton fields; retain that behavior through small preference/view-state caches, not another parallel stack of live page instances.
- `Screen::run` drains SDL events into a local `VecDeque`; the remaining queue can disappear when a launch returns. In R1-D distinguish stale interactive events from global window/focus/quit events, do not forward the same edge twice. Test both mouse and Vim/IME boundaries.
- In `main.rs` Watch Replay prepares and sets replay before requesting restart; `Transport::retry` only transitions when audio accepts the command. Review atomicity of that compound operation and queue-saturation path in C, do not claim a reproduced defect. Transport Running acknowledgement for Retry is a newer epoch, not necessarily `playing=true`; actual lane input separately checks the audio clock.
- The persistence guard lives in `run_session`, not in a generic idempotent Store API. `save_with_attempt` inserts a score and links analytics in a transaction, allows the score to survive analytics-link failure, and rejects unranked/replay/incomplete games. Preserve that distinction. Never retry a successful score insert because a post-save history query failed. Review attempt-key uniqueness/transaction behavior before introducing retries.
- `Source::decode`, ResultArt and Preview worker invalidation, analytics Join and library scan lifetime are risks, not established leaks or measurable freezes. R1-E must record which work can survive Activity exit and the upper bound/cleanup evidence. Do not implement universal `TaskManager` merely for naming consistency.
- Raw texture operations, SDL text-input FFI, timing FFI and VSync calls are justified boundary operations. R1 should consolidate call sites only when safe; no new unsafe code to solve chart borrowing. The static review does not establish absence of UB.

## 3. Approved architecture contract (normative for B–F)

The architectural unit is Activity, not Page plus a separate ActiveSession mode. One stack holds both ordinary pages and Gameplay, with typed local state. Use enum dispatch first, no external state-machine framework, no ECS/actor bus, no runtime service locator. Names here are proposals, not a demand to split every type into a separate file.

```text
Application Runtime (single SDL loop)
  runtime: events, scheduling, canvas, input boundary, transition commit
  activities: nonempty stack while interactive
    ActivityEntry { activity: Activity, navigation: NavFrame }
      Library | Settings | Scores | Profile | ChartHistory | RecordedResults
      | Calibration | Gameplay(Session) | direct diagnostic/lab activity
      Gameplay: SessionResources + Attempt + local Transport/result state
  shared services: library/index, config, theme, score store, toast, shared caches
Core / Content / Media retain domain boundaries
```

Headless analytics/list-charts commands can exit before constructing Runtime. Standalone CLI game/lab is a valid root activity; root Back follows existing CLI exit semantics rather than inventing a Library page. A normal interactive launch starts Library (may push Settings when no roots). Prefer small concrete services and borrowed context per step; no long-lived self-borrow, no duplicated `ActivityKind` that can drift from the enum, no stored `active` flag duplicating stack position. If a diagnostic activity shares Session machinery, preserve that shared implementation rather than a second runtime. SessionNav stays local to Gameplay menus and may reuse its current navigation primitives; not a second application stack.

### Transition specification

A destination request contains data (chart ID/rate/replay ID/options snapshot as applicable), not an already-playing Activity. Factory/preflight may be fallible. Runtime stages effects, commits the transition once, and restores the source on failure. Source Suspend must stop exclusive audio before destination opens a stream; if construction then fails, resume source and show a safe toast. App-level effects occur outside egui borrow/event dispatch; exact step timing must preserve current boundary commits. A single transition is consumed once; stale requests from a removed activity cannot mutate the new top. Root Pop is a no-op for Library, explicit Quit for direct CLI as above. `ResetToRoot` removes intervening activities in reverse ownership order; explicit GoToSong selection effect applies to root after reset. Do not put database writes in generic Pop/Drop hooks; explicit domain operations and terminal outcomes own persistence.

| Operation | Contract |
|---|---|
| Push | Prepare/validate; suspend top; enter new Activity; rollback and restore on failure. Parent NavFrame retained, transient edit/keyboard state cleared. |
| Pop | Exit/drop top, restore parent, refresh invalidated data, reset transient input. Guard root. |
| Replace | Exit old activity and enter replacement while preserving parent. Fallible preparation must have an explicit rollback or safe fallback. |
| ResetToRoot | Dispose nested activity resources top-first; restore root once; apply typed target effect. |
| Quit | Stop accepting transitions, finalize active Attempt according to outcome, stop exclusive media, dispose stack, resolve application workers, release renderer textures, destroy canvas/window. |
| Local state | Pause, Resume, Retry, seek, Watch Replay, results, settings sections and profile tabs stay within their Activity. No application-level push for these. |

Lifecycle semantics: Enter once on committed construction; Suspend loses active input/exclusive media but retains retained state; Resume restores only required resources and invalidation; Exit disposes activity scope once. Top-of-stack is active, others suspended; no redundant explicit active flag. RAII handles ownership, explicit lifecycle is for fallible effects, controlled shutdown and suspension. Not every activity requires every hook. Frame policy is declarative (on-demand/poll interval/continuous existing FPS+VSync), separate from local business clocks.

### Ownership map

| Owner / scope | Data/resources | Suspension / release |
|---|---|---|
| Runtime/Application | SDL/video/event pump, EguiCanvas, global event queue/focus, frame scheduling, shared services | Live until shutdown; renderer destroyed after all native textures |
| Shared services | Config/theme, score Store, library index/catalog and refresh state, long-lived media caches, Rating Worker, Toast | Available across Activity navigation; rating work gated during real-time use; explicit worker shutdown |
| ActivityEntry | Concrete page model and NavFrame | Source retained on Push; edit/modal/key transient reset; exit drops instance |
| Library Activity | Search, filter, selected chart, scroll, preview target/current stream | Stop active preview on Suspend, retain selection and shared cache; preferences save where appropriate |
| Settings / Profile / Scores | Section/filter/view state, navigation, drafts, query snapshots | Preserve prior observable reopening semantics through compact saved view-state/cache; no second owner of a live model |
| History / Recorded Results | Record identity, query results, artwork/receiver | Exactly one per entry; invalidated on new score; cancel or discard art on exit |
| Calibration | Calibration samples/phase and its Audio | Stop on exit, restore normal scheduling, retain Settings parent state |
| Gameplay Session | Loaded chart, scroll index, options/timing snapshot, current audio/background, transport, replay source, result art, navigation | No other exclusive active audio; Retry reuses safe resources; release on return/history/quit |
| Attempt | Engine/journal, score, feedback, autoplay/replay cursor reset, manual analytics tracker identity/completion result | Epoch acknowledgement governs reset; terminal persistence once; abandon/interruption not ranked |
| Worker | Handle or explicit bounded detached policy, cancel flag, receiver, request ID | A canceled request cannot publish; cleanup tracked separately from invalidation |
| Frame | SDL event batch, transient geometry, metrics sample | No references retained beyond owner lifetime; one Present per rendered frame |

### Real-time contract

Current `main.rs::run_session` performs audio poll/health, tracker accounting, transport observation, SDL dispatch, game update/health/completion, draw, present and pacing. Preserve ordering and checks; notably manual advance uses 30 ms dispatch slack, physical hits use SDL event time, note render samples already-polled audio clock immediately before drawing, visual offset is rendering-only, video follows raw source clock. Calibration uses `covered_position_at`; preserve it. Keep `Pacer` absolute-deadline behavior and reset on presentation policy changes. Current Library waits with bounded polling (33ms when preview/scan/calibration active, otherwise 250ms cap; 16ms minimum before elapsed subtraction), commits egui per interactive boundary, uses normal UI VSync behavior except explicit override. Do not promise true zero idle CPU or change default UI scheduling in R1. Visual calibration has its own FPS/VSync request and restoration, Live Results has a separate pacing branch. Reuse existing logic first; measure later.

### Business path matrix / preservation requirements

| Path | Existing behavior to preserve / R1 gate |
|---|---|
| Startup with/without roots | Library, optional Settings; cached catalog not rebuilt for every Pop |
| Scores → History → Recorded → Back | Correct instance and navigation focus restored, no duplicate top push |
| Scores/Profile/History/Recorded → Play or Replay | Capture launch metadata, stop preview/rating and SDL text input; retain exact source; invalid replay/audio returns with toast |
| Library Play/Autoplay | Selected chart/options/offset and rate snapshot; persisted selection; unranked autoplay |
| Settings → Calibration → Back | Suspend Settings, reset calibration and restore settings nav; apply uses correct offsets |
| Playing → Pause → Resume | Countdown for manual play, replay resume immediate command; wait for transport acknowledgement; no key leakage |
| Retry | No new chart/media load solely for reset; reset after new epoch, reject old epochs, finalize previous manual tracker as Retried when applicable |
| Live Results | Completion only after engine/audio conditions; save once, retain result until new attempt; no save on autoplay/replay/debug |
| Live Results → Watch Replay | Prepare same saved record, verify rate/offset, restart on acknowledgement; replay unranked, no new manual attempt |
| Replay seek / speed | New paused seek epoch; rebuild replay silently, no historical feedback, original scored rate retained |
| Live Results → Chart History | End Session and finish audio/video first; current `completed_history` conditionally inserts recorded result/history or reloads existing history; preserve source and no duplicate History |
| Go To Song | Reset to Library, select chart/rate and restore focus; clear obsolete history path |
| Focus loss / close / audio fault | Clear/cancel input, pause as existing; close means process exit; failed audio interrupts manual tracker, no new score; existing saved results not rolled back |
| CLI --lab/--capture/--seconds/--exit-on-complete | Same no-library session, existing output formats, auto exit and debug controls; no personal DB |

## 4. Internal implementation sequence

- B: Introduce minimal Activity/Entry/Stack, migrate History and Recorded first, then Scores/Profile/Settings/Calibration/Library. Integrate with existing loop temporarily. Delete parallel stacks and old PageStack by B end; migrate or explicitly cache previously singleton view-state; no gameplay behavior changes.
- C: Extract owned Session and step functions from `run_session`; resolve safe chart ownership; preserve capture, replay, save/epoch logic. Temporary `run_session` driver permitted only until D. Add failure and save/Retry regression tests against real extracted code.
- D: Make both former drivers step-based under one Runtime; no nested application loops. Move dispatch/pacing/present without flattening event policies. Exercise real CLI and source-return paths. Delete temporary drivers and duplicate flags.
- E: Complete ownership/cancel/reap/shutdown review, media/DB/worker tests. Keep valid existing bounded queues and RAII, resolve resource ordering risks. Do not silently change persistence or background task semantics.
- F: Review diff/old symbols, cleanup, build/test, short baseline comparison and narrow manual smoke. R2 owns visual/component consolidation; R3 owns comprehensive benchmarks; R4 owns release regression and soak. No unbounded manual test matrix.

## 5. Characterization tests added (production paths unchanged)

| Test | Verifies | Does not verify |
|---|---|---|
| `navigation::tests::r06_repeated_nested_navigation_preserves_root_and_clears_edit` | 100 nested navigation cycles, root safety, edit reset on Push/Pop | Screen's actual model parallel stacks or real egui events |
| `navigation::tests::r06_reset_discards_nested_navigation_and_preserves_root_focus_mode` | Reset discards nested stack, normal input mode, root protected | Native focus/scroll restoration (existing `parent_nav_frame_is_preserved` covers NavFrame focus) |
| `game::tests::r06_repeated_attempt_epochs_reject_stale_audio_and_reset_journal` | 100 manual-score/restart cycles, journal retained until ack, new epoch resets score and rejects stale updates | CPAL delivery, real save gate or tracker writes |
| `preview::tests::r06_stopped_preview_discards_inflight_generation` | Injected in-flight stale art result ignored after stop; no audio/pending art | FFmpeg worker cancellation or real resource reaping |

Existing `game.rs` tests cover timing across rates, paused feedback, replay seek and journal isolation; `ui/gameplay.rs` covers transport acknowledgements; `scores.rs` covers migrations, score/replay roundtrip and assisted gating; Core/Content/Media tests cover engine, parser, MinaCalc fixtures, audio mapping, mixer and health. Retain these tests. Add integration tests for actual Activity model ownership, failed Push rollback, input boundaries, save/quit paths in B–D once their real testable interfaces exist; do not write a mock parallel runtime in A. Real worker/renderer/device cleanup belongs to E/R3/R4.

## 6. Baseline runner and local acceptance

One command from the original repository after applying this patch (before B):

```bash
./tools/phase3-r06-r1-baseline.sh benchmark-output/r06-r1-a --capture
```

Use a new output directory. Optional `--capture` runs two 20-second captures (synthetic renderer and real production autoplay with generated 32s SM/WAV fixture, fixed 120 FPS, no VSync, no video, muted hit audio). No manual play, no personal charts/scores. Keep the real graphical window focused; do not resize or alter OBS conditions. First build/test cost depends on local cache. Runner reuses the locked R05 tests/build and existing capture CLI and summaries. Output includes source HEAD, expected baseline, dirty status, tracked diff/untracked names, environment, raw frame/audio/judgment logs and summary JSON. The short capture quality gate checks frame coverage/truncation and audio span, hits, and stream errors; it is NOT a performance threshold or hardware-latency claim. If devices are unavailable run without `--capture`; status explicitly marks capture not run. Do not call missing baseline passed. Test output should remain local; review tracked diff/path metadata before sharing any logs.

For minimum feedback, return `status.txt`, the two `summary.json` files, `gameplay/audio-summary.json`, or the failure stage/log. Full Benchmark/Soak deferred. The baseline cannot establish cold startup, idle RSS/CPU, GPU, true hardware latency, library scale or leakage; these belong to R3. Archive this run, repeat identical conditions after D/F if possible; R3 may remeasure original baseline using its own suite. No synthetic fabricated values in this report.

## 7. Actual validation and open gates

- Archive inventory, source review and baseline SHA from ZIP comment: done.
- Four new tests written against existing types, not run here; no production code or dependency change.
- Bash syntax and missing-toolchain path tested locally: `UNVERIFIED: cargo/rustc unavailable; no tests/build/capture executed.` Current environment lacks Cargo/Rustc; SDL/CPAL physical-device tests are not run. Fixture/capture branch still needs real local verification.
- Patch forward/reverse application and whitespace check are performed against a clean reconstruction of the archive; not a substitute for Rust compilation.
- B entry gate: archive/patch identity plus user local build/test result; preserve baseline capture if available. A static deliverable is complete, dynamic evidence pending. If tests fail, resolve before migrating runtime. Record any missing device evidence, not as PASS.

No R05 reopening or R1-B code migration in this patch. The decisions here specify the previously approved Activity Stack; exact Rust types, chart handle, worker policy, and event queue boundary will be finalized against implementation and tests in B–E. No newly demonstrated production failure or performance claim.
