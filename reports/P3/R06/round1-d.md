# Phase03-R06 · R1-D — Unified Application Runtime

**Status:** implementation and static/patch checks complete; local compilation, regression, GUI/audio integration and performance comparison pending.

## 1. Baseline and scope

Reconstructed `quatrill-current.zip` (R05 commit `829ad3faf3f1c0264109828e28538639d3e84941`), then applied the delivered R1-A, R1-B and R1-C patches in order. The user confirmed B and C local verification passed. This incremental patch assumes those delivered patches, not unspecified local changes. No Core, Content or Media changes, dependency changes, schema or replay-format changes, new player features, or intended UI redesign.

R1-D removes the two outer interactive loops, puts the live Session into the owning Activity Stack, and makes the application runtime own the event pump, queued OS events, frame pacer and Present boundary. R1-E remains responsible for background task cancellation, worker joins, texture lifetime and comprehensive resource shutdown; R1-F remains responsible for final consolidation and acceptance.

## 2. Resulting architecture

```text
main::run (CLI routing and SDL/window initialization)
  ui::runtime::run
    FrameDriver (one SDL EventPump, one event queue, one Pacer)
    Root::Browse { Screen, BrowseFrame }
      Screen.activities: ActivityStack<LibraryActivity>
        Library root -> optional browse activities -> optional Gameplay(Session)
      Screen services (catalog, DB, configuration, preview, workers, toast)
    OR Root::Direct { ActivityStack<()>, Toasts }
      Gameplay(Session) root, no browse model/database/preferences
    loop: dispatch top activity, consume typed results, apply transitions
```

The two root variants are mutually exclusive bootstrap forms, not separate event loops or two simultaneously live stacks. The direct root uses the same entry representation and generic `drive_session` path, without creating a fake Library or opening a personal score database. The existing typed Library root remains separately stored inside its stack, preserving its ordinary borrow boundaries. A gameplay entry owns a `Box<Session>` and its existing `SessionNav`; it has no second unused `NavFrame`. Ordinary entries retain their original `NavFrame` and owned model. A page pop/reset cannot silently discard a live Session: runtime must consume it with `finish` before resuming the source or destroying the renderer.

The old `Screen::run()` and `main::run_session()` are removed, not wrapped. `Screen::step()` processes one browse iteration and returns `Continue` or `Launch`. `Session::step()` processes one session iteration. Both use `FrameDriver` for polling, waiting, fixed-deadline pacing and final egui paint/Present. Local UI event batching, SDL text-input and gameplay audio-clock scheduling decisions stay with the activity; forcing identical update order for every activity is intentionally avoided. Ordinary page preparation and in-pass Push/Pop still execute through `Screen::transition` and the same stack, to retain egui focus/IME behavior. This is a specialized page-transition entry, not an additional runtime. R1-F can consolidate naming and remaining non-runtime responsibilities; this round does not introduce a universal command bus or generic manager framework.

## 3. Session transitions and resource boundaries

- Library or history produces the existing typed `Launch` request, containing chart identity, options, artwork, rate, offset and replay identity. Runtime performs one `suspend_for_session` before acquiring gameplay audio: stop preview, stop text input, stop rating worker. Replay loading and `Session::start` remain fallible; commit the gameplay entry only on successful start. A rejected replay or initialization error restores browse VSync, source state and workers, with existing Toast semantics.
- During Gameplay, only Session is stepped; underlying browse activity objects stay alive but are not updated. Retry/Pause/Resume/Replay seek and Live Results remain local to Session. No second stack is used for these states.
- `drive_session` is shared by browse and direct CLI. It takes the owned Session from the stack and consumes it using `finish` on normal termination and `step` errors. Live Results history requests run `completed_history` only after `finish` releases media resources, then refresh the source's history/profile/score models and resume browse. Direct completion or timeout exits without initializing browse services.
- A window close is an application-level event, not a page flag. A close already queued behind a browse interactive event prevents a new Session from starting. If close competes with a history request or cleanup error, shutdown wins. On browse-launched gameplay quit, the ordinary browse shutdown path now runs after Session cleanup as well (stops workers/preview, saves selected preferences, releases page models and stops text input). CLI errors still propagate to the process exit status. Panic/unwind recovery is not claimed; the established `finish` contract still handles Result paths, not arbitrary panics.
- At a browse/session boundary, already-buffered activity-local input is discarded while window and quit events retain order. Focus is tracked at the event driver and seeds a newly launched library Session. No SDL event timestamp is altered; events not yet polled from SDL remain in its own queue. This is not a guarantee against every possible stale native input event or held physical key; actual navigation/focus smoke testing is still required. Direct CLI keeps its previous initial focus assumption and focus-loss pause behavior; the R1-A capture focus issue can still recur. R3 will address unattended benchmark focus handling without changing player safety behavior.

## 4. Timing and frame scheduling

| Path | Policy retained |
| --- | --- |
| Ordinary browse | Drain SDL into the runtime queue, stop at interactive boundaries, commit egui focus/IME, wait for repaint or 33/250 ms bounded poll |
| Visual calibration | Gameplay presentation settings, shared absolute-deadline pacer, restore browse VSync on exit |
| Gameplay and CLI lab | Audio poll/watchdog -> tracking/transport -> dispatch SDL events -> judgment/save -> UI -> sample audio immediately before drawing notes -> Present -> metrics -> pace |
| Static lab | Bounded event wait with no continuous drawing when idle |
| Live Results | Existing approximately 16 ms wait and pacer reset |
| Minimized/zero drawable | Existing 50 ms wait and timing reset |

The existing `Pacer` algorithm is unchanged; reset at activity boundary and prior local FPS/VSync/phase changes. No new per-frame chart allocation, callback work, lock or generic event dispatch allocation was introduced to Gameplay. Browse's already-existing queue is moved to the runtime. The `work_ms` and `present_ms` timestamps retain the same measurement boundary (after egui paint / around Present). No change to `advance_attempt`, scoring, audio epoch, Replay verification, or media implementation. This is a source-level preservation statement; actual timing equivalence needs a measured comparison. Window focus handling and close priority are intentional behavioral fixes rather than a claim of bit-for-bit identical event behavior.

## 5. Tests and verification

Three new unit tests in `ui/runtime.rs` exercise actual shared helpers: transition filtering preserves window/quit event order; focus loss is not global quit but CloseRequested is; global close wins over a history request or cleanup error, while ordinary audio failure permits recovery. Existing R1-A/B/C navigation, Attempt, Preview, chart ownership, score guard and Pacer tests remain. These tests do not simulate SDL, CPAL, or a real Session start/finish; those require integration checks.

Static checks: clean incremental patch apply on independently reconstructed A–C baseline; `git diff --check` and `git apply --check --whitespace=error`; file content identity after application and reverse restoration; changed Rust files have balanced delimiters under a Rust lexer; one top-level loop in runtime and no `Screen::run` or `run_session` implementation; SDL polling/wait and `g.present()` only in the runtime driver within application source; Session `advance_attempt`/`draw_ui`/`finish` bodies are unchanged. Delimiter/static checks are not Rust syntax or type checking.

**UNVERIFIED:** Cargo and rustc are unavailable in the development environment. No build, unit test, graphical, audio, performance, device-loss or resource-leak verification was performed here. No claim of performance improvement or zero resource leaks is made. R1-E owns worker/renderer shutdown and cancel/join audit; R1-F owns the final cleanup/acceptance.

## 6. Local acceptance (one short automated capture + one short interaction)

Apply the incremental patch and use the existing isolated baseline tool. Choose a fresh output directory:

```sh
git apply --check ~/Downloads/quatrill-p3-r06-r1-d.patch
git apply ~/Downloads/quatrill-p3-r06-r1-d.patch
./tools/phase3-r06-r1-baseline.sh benchmark-output/r06-r1-d --capture
```

The tool runs workspace tests, release build, and two approximately 20-second captures. No real score or song data is needed. Keep OBS, window system, resolution, focus and audio settings comparable to the R1-A baseline. R1-A valid gameplay retry: 120.0000 FPS, interval P99 8.589805 ms, work mean 0.121459 ms, present P99 0.268052 ms, audio mapping residual P99 0.368789 ms, 7415 callbacks and all reported errors/drops zero. The retry started a new epoch, and original full capture-quality gate was not re-run, so this is a reference short measurement, not formal acceptance. Report R1-D `status.txt`, `renderer/summary.json`, `gameplay/summary.json`, and `gameplay/audio-summary.json`. If automatic gameplay is paused after focus changes, only the invalid gameplay capture needs replacement; do not rerun successful tests/build or renderer capture. If retrying via F2, record that fact and the epoch; compare equivalent windows cautiously. Do not interpret callback timing as physical latency or backend counters as hardware xruns.

One ordinary UI smoke pass (roughly 3–5 minutes of interaction depending on song length): open a song after an IME search; Pause/Resume and Retry, finish or use an existing history replay, return to source and confirm Preview resumes; from Live Results open Chart History when a saved score is available; return from Calibration and check visual test pacing if convenient. Window close during an active session is worth a single optional check. Do not repeat the full R1-C checklist if already exercised. If issues appear, provide the first compiler error or relevant logs; otherwise no lengthy manual test is requested.
