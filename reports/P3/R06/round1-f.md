# Quatrill — R06-R1-F · Consolidation & Acceptance

- Baseline: Project R05 source snapshot `829ad3faf3f1c0264109828e28538639d3e84941`, with the delivered R1-A/B/C/D/E patches applied in order. User reported local validation of B, C and E and provided the successful A/D short measurements. The reconstructed tree is not a fresh export of the user's working tree; unrelated local changes, if any, are outside this patch.
- Scope: finish R1 architecture consolidation. No new product features, dependencies, database migrations, score/replay formats, or rendering redesign. R2 remains the component and duplication cleanup round; R3/R4 own comprehensive performance and release validation.
- State: implementation and static delivery checks completed; **final local Rust tests/build, F capture and actual device smoke test pending**.

## 1. Final architecture

```text
main (CLI / SDL initialization)
  └─ ui::runtime::run — one application loop
       ├─ FrameDriver: SDL events / pacing / paint-present / window state
       └─ Root (exactly one at runtime)
            ├─ Browse: BrowseState + per-activation BrowseFrame
            │    ├─ ActivityStack<LibraryActivity>
            │    │    ├─ non-poppable Library root
            │    │    └─ owning child entries (browse model + NavFrame,
            │    │       or Gameplay Session with its own SessionNav)
            │    └─ shared browse services (catalog, preferences, scores,
            │         preview/reaper, analytics, scan, theme, toasts)
            └─ Direct: ActivityStack<()> + toasts
                 └─ Gameplay Session, no personal browse/store initialization
```

The Session owns the chart, audio, background, transport and attempt; Game owns the judgment state and a shared immutable chart. Retry acknowledges a new audio epoch rather than rebuilding the application or opening a new device. `drive_session` consumes the Session via `finish` before returning to the source or shutting down. Normal page transitions commit within BrowseState to protect the existing IME/egui boundaries; cross-session transitions are coordinated in Runtime. These are nested business scopes, not parallel application lifecycles. Scores/Profile retain transferable data, not a second set of active page instances.

Source inspection: no remaining `PageStack`, `history_pages`, `recorded_pages`, `library::Screen`, `run_session()` or independent browse/session `run()` definitions. One production Pacer construction in FrameDriver; SDL event access is confined to FrameDriver; both activities use its presentation path. The direct CLI path shares `drive_session`. Explicit SDL texture destruction is confined to OwnedTexture (R1-E); Painter releases texture objects before its canvas is dropped.

## 2. F findings and changes

| Finding | Change | Files |
|---|---|---|
| Browse coordinator still had the old Screen name | Rename it BrowseState, documenting that it holds shared services and the owning stack, rather than representing a single page | ui/library.rs, ui/runtime.rs |
| Two normal browse exit branches each invoked teardown | Consolidate into one post-loop shutdown; Session is consumed first | ui/runtime.rs |
| Artwork suspension duplicated at ordinary push and pre-session startup | Reuse Activity::suspend_media; both preflight and commit may call it safely | ui/activity.rs, ui/library.rs |
| Failed or panicking stale Preview job could settle the new selection (only successful payloads carried generation) | Move generation to the job envelope, check identity before both success and failure handling | ui/preview.rs |
| Stopped Preview retained an in-flight job during Gameplay | Transfer cancelled job to existing Reaper on stop; poll retired browse media even while a Gameplay activity is active | ui/preview.rs, ui/library.rs, ui/runtime.rs |
| Background draw error immediately dropped Background, whose Drop joins workers | Disable background in place, release slots, retire decoder handles; reap finished work without blocking the live frame, join at Session destruction | background.rs, session.rs |
| Direct Decoder drop requested cancellation but detached supervisor | Disconnect bounded queue before joining as fallback; ordinary frame paths still use retire() to transfer the handle without waiting | media/video.rs |
| Final short capture required opening separate JSON files | Reuse current capture/quality checks; print a compact TSV and retain all raw data | tools/phase3-r06-r1-baseline.sh |

No new manager, event bus, state machine library or generic worker system. The F changes are intentionally limited; the high-risk scoring, timing, replay, input-routing algorithms, absolute-deadline Pacer, storage and chart compiler were not rewritten. Core and Content have no F source changes. All Cargo manifests and Cargo.lock are unchanged in F.

## 3. Ownership and cleanup invariants

| Scope | Authority | Exit/suspend behavior |
|---|---|---|
| Application | Runtime and BrowseState (when browsing) | normal exits converge on one shutdown; stop input/audio, cancel scan and analytics, reset child entries, drain owned tasks, save preferences before Renderer drops |
| Activity | owning ActivityStack entry | suspend input and speculative media; retain meaningful state, pop only the top; restore parent NavFrame; failed preparation leaves parent reachable |
| Session | owning Gameplay entry | finish once on normal/error exit, stop audio and SDL text input, release native textures/background and complete accepted accounting writes before parent/renderer teardown |
| Attempt | Game plus result/accounting state | reset with audio epoch; record a completed epoch at most once; interruption does not create a formal score |
| Worker | owner or explicitly transferred join handle | cancel/disconnect speculative work, poll completed handles, join outstanding work at the owning boundary; durable operations drain rather than cancel |

Not a promise of instantaneous cancellation: OS IO, FFmpeg, MinaCalc and SQLite can have non-interruptible portions. No arbitrary thread is force-killed. A live video may keep its bounded queue and resources while in Results until Retry or Session finish, preserving existing Session semantics. F does not impose a new cache/texture or video policy. Panic/kill-process recovery and long-run resource growth are not certified by static review.

## 4. New regression coverage

Four new Rust test declarations, plus migration of the existing stale-generation test to the new result acceptance boundary:

1. Stale Preview failure does not settle the new request; current failure still settles its own request.
2. Stopping Preview retires the worker without waiting, requests cancellation and joins it on shutdown.
3. Disabling Background leaves a running retired worker owned until the final boundary (no immediate join).
4. Direct Decoder drop disconnects a full queue and joins the supervisor; existing retire path still separately tested.

These tests use synthetic data/channels, no real SDL renderer or audio device. Existing characterization/ownership/epoch/worker tests are preserved. Rust compilation and execution are pending because the delivery environment has no Cargo/Rustc. The two waiting fixtures have a bounded receiver timeout to avoid hanging indefinitely on the specific regression.

## 5. R1 evidence and final local acceptance

A/D results below are from the user's terminal logs, not a new run in this delivery environment. A is the successful manual capture retry, not the first paused capture. D passed the capture-quality gate. Both were X11/OpenGL, PipeWire 48 kHz stereo F32, 128-frame buffer, 120 FPS, low-density 64-note synthetic chart. A/D contain 2,160 post-warmup intervals each; audio callback counts 7,415 and 7,414. The song progressed for slightly different durations; no claim of statistical significance.

| Metric | R1-A | R1-D | R1-F |
|---|---:|---:|---|
| FPS | 120.000011 | 119.999994 | Pending |
| Frame interval P95 (ms) | 8.366242 | 8.335876 | Pending |
| Frame interval P99 (ms) | 8.589805 | 8.513344 | Pending |
| Work mean (ms) | 0.121459 | 0.122843 | Pending |
| Work P99 (ms) | 0.292356 | 0.337265 | Pending |
| Present P99 (ms) | 0.268052 | 0.260021 | Pending |
| Audio mapping residual P99 (ms) | 0.368789 | 0.399210 | Pending |
| Audio playback lead P50 (ms) | 5.333333 | 5.333333 | Pending |
| Stream errors / command, clock, hit drops | 0 / 0, 0, 0 | 0 / 0, 0, 0 | Pending |

Internal audio residual is not end-to-end physical latency or an xrun counter. Autoplay has no real lane-input timestamps. This is a short regression indicator, not a performance certification. Preserve A/D raw outputs and compare F on the same hardware/backend/config, with the same focus and OBS conditions; investigate substantial reproducible regressions rather than overinterpreting tiny deltas.

```bash
git apply --check ~/Downloads/quatrill-p3-r06-r1-f.patch
git apply ~/Downloads/quatrill-p3-r06-r1-f.patch
./tools/phase3-r06-r1-baseline.sh benchmark-output/r06-r1-f --capture
```

One command reuses locked workspace tests, release build and two 20-second captures. The final console prints `short-summary.tsv` (also written in the output root); send that output and `status.txt`. Full raw CSV/TSV/JSON remain available. The prior focus/pause failure is still possible because the production pause behavior is deliberately preserved; a failed capture does not imply test/build failure. Do not rerun full validation solely because focus was lost. A no-capture invocation remains supported; mark performance pending. Source provenance records Git HEAD, tracked diff, environment and untracked filenames (not the contents of untracked source files); retain actual applied patches to reproduce a dirty checkout.

If earlier manual smoke tests were completed, no need to repeat every workflow. For F specifically, quickly change Preview selection, enter a video-enabled song, Retry/Back, then close normally; verify no obvious freeze or lost audio/preview state. This is separate from automated capture and is not evidence of long-run memory or FD stability.

## 6. R1 acceptance and handoff

| Item | Evidence / status |
|---|---|
| A: architecture audit and characterization | Delivered, user reports tests/build; A retry short data available |
| B: owning stack; remove parallel page stacks | Delivered, local validation confirmed by user |
| C: owned Session/Attempt; shared chart | Delivered, local validation confirmed by user |
| D: one runtime; one production frame driver | Delivered, local tests/build and short capture reported by user |
| E: scoped task cancellation, reaping, texture ownership | Delivered, local validation confirmed by user |
| F: consolidation and new regression source | Implemented; static delivery verification below; local tests/build/capture pending |

Counts (same scope as R1-A: all `.rs` under `crates/`, including integration tests, not vendor): R05 95 files / 16,685 lines / 363 test declarations; E 100 / 17,820 / 390; F 100 / 17,923 / 394. These are source counts, not executed test counts. Growth primarily reflects new runtime boundaries, tests and cleanup machinery. Do not use line count as a release gate; the goal is fewer competing authorities and clearer ownership.

R2: extract truly repeated QDS/chart/table/formatting/render helpers, preserve existing visuals, no second lifecycle. R3: unified benchmark suite, startup/idle/real gameplay and memory/thread/FD/long-run measures, including library scan/analytics contention. R4: complete functional correctness, real-pack/Etterna parity, Wayland/X11, audio soak and release candidate. Original roadmap performance tasks remain pending; README status updated without declaring an RC.

## 7. Static delivery checks

- Rebuilt A–E from the exact Project archive by applying each patch with strict whitespace validation. No local user checkout is assumed to be accessible.
- Checked changed Rust source delimiter balance with a lexer; this is not a Rust parser/type checker. Checked no reintroduction of the old symbols and reviewed F diff against ownership boundaries.
- `bash -n` passes for the baseline script. Missing-toolchain path produces UNVERIFIED. Exercised the capture-quality/TSV Python block on temporary synthetic valid and insufficient-judgment fixtures; both behaved as expected. Not an actual benchmark.
- Confirmed F leaves Cargo manifests/lock, Core, Content, game/scoring/replay/timing/pacing files unchanged. Four Rust tests added, not executed. No actual graphical/audio test here.
- Incremental patch application and reverse verification are performed against an independent A–E reconstruction for the delivered patch.
