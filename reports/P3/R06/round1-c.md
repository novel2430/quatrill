# Phase03-R06 · R1-C — Session & Attempt Refactoring

**Status:** implementation and static checks complete; local Rust build, tests and real device smoke test pending.

## 1. Baseline and scope

- Reconstructed from Project `quatrill-current.zip` (R05 baseline `829ad3faf3f1c0264109828e28538639d3e84941`) plus the delivered R1-A and R1-B patches, applied in that order.
- User confirmed R1-B local verification passed. No additional local changes were supplied; the patch assumes the delivered R1-B source.
- R1-C owns the former gameplay/lab runtime state. It does **not** yet put gameplay on the browse Activity Stack or remove the two top-level drivers. Those are R1-D tasks. No new UI, scoring, replay format, database schema, dependency or configuration option.

## 2. Architecture

```text
main::run_session (temporary R1-C driver)
    Session::start -> owned Session (or rejected replay / error)
    loop Session::step -> Continue / Finished / Err
    Session::finish(self, outcome) -> SessionExit / Err

Session
    selected chart + options + theme snapshot
    loaded chart, scroll index, audio, background, lab texture
    attempt: Option<Game>
        judgment engine, journal, feedback, autoplay/replay cursor, epoch
    AttemptResults (save status, epoch, timing bins, score history)
    input/transport/navigation, analytics tracker, rendering/capture state
```

`Session` is lifetime-free; it has no references to the caller's chart entry, theme, configuration, store, canvas or event pump. The store, canvas and toasts are borrowed for each call. `Session::step` processes one iteration, including existing waits and presents; it never runs its own outer loop. `advance_attempt` handles judgment progression and result commit; `draw_ui` handles the production HUD/results and existing debug UI. `main.rs` retains only the temporary driver. R1-D will integrate scheduling, event dispatch and Activity transitions without reintroducing a nested event loop.

`SessionExit::Quit` and `SessionExit::Back { history }` replace `(back, had_game, history)` and the separate exit/history flags. The previously returned `had_game` was unused. Live Results history requests reach the browse runtime only after `finish` has consumed the session and cleaned media resources. Direct CLI completion or timeout still exits; a library replay that fails preparation returns to its source and reports the same session toast.

## 3. Chart ownership and attempt semantics

`Game<'a>` previously borrowed `CompiledChart`, preventing a normal owning Session containing both the loaded chart and the game. `CompiledChart` now stores its immutable notes and visibility index in one `Arc<ChartData>`; its public constructor, `notes`, `visible`, `visible_range` and `Clone` interfaces remain intact. `Game` owns a cheap clone of that handle. No self-referential structure, unsafe lifetime extension, new crate, or additional full chart copy is introduced. This adds one shared allocation per compiled chart; refcount operations occur at clone/drop boundaries, not in the judgment or rendering loop. Existing Engine-owned note copies and per-attempt initialization are deliberately unchanged.

The existing Game is the attempt driver rather than introducing a second scoring object. It contains mode/rate configuration required for resetting its local state. Session owns the audio stream, loaded chart, background and scroll index across Retry. Existing `Game::sync`, `restart_from`, `seek_from`, `Transport`, stale-epoch protection, journal reset, replay cursor reset and visual feedback rules retain their logic; only chart ownership/signatures change. `AttemptResults::needs_record` preserves the prior save guard (missing status or different epoch); its call is still gated on a completed, non-restarting production attempt. A failed save is not automatically retried every frame.

The synthetic renderer/audio lab deliberately has no Game, hence `Option<Game>`. This is not a second production session implementation.

## 4. Runtime order and cleanup

The iteration maintains the existing order: time/exit check; audio poll and watchdog; analytics checkpoint; transport observation; idle wait or SDL event dispatch; another health check; judgment progression and score commit; UI; text input transition; analytics checkpoint; renderer pass and present; metrics and pacing. The pre-draw audio-clock sample still occurs immediately before note rendering. No extra audio poll, per-frame chart clone, callback work or new lock is introduced. `Frame.work_ms`, capture file names/columns, absolute-deadline pacing, VSync/fixed/unlimited, debug lab and replay seeking remain on the existing paths.

Every driver exit after successful initialization invokes the consuming `finish`, including a `step` error. Failed audio paths skip the final tracker poll against stale audio anchors and terminate the existing attempt as interrupted. Audio finish, texture destruction, background cancellation/drop, capture writing and text-input teardown remain explicit, on the live renderer thread. Two narrow cleanup corrections: destroy a lab texture when its initial upload fails; stop SDL text input before a fallible background report write. The temporary texture creator can be dropped after creation, as already done by Background and EguiCanvas; the canvas remains alive. `finish` must precede renderer destruction; the caller is responsible for that ordering (not panic-safe RAII for every resource). Worker cancellation and shutdown contracts are still R1-E work.

## 5. Files and tests

- `crates/app/src/session.rs`: owning state, lifecycle, typed exit, UI and judgment passes; three new tests.
- `crates/app/src/main.rs`: delegates to the new session driver; retains browse orchestration until D.
- `crates/app/src/game.rs`: owning chart handle, one new test.
- `crates/core/src/chart.rs`: shared immutable backing, one new test.
- `crates/app/src/{scores.rs,analytics/session.rs,ui/gameplay.rs,ui/results.rs,ui/session_nav.rs}`: remove obsolete Game lifetime annotations; no changes to these functions' business logic.

New test declarations (5):
1. `clone_shares_immutable_chart_storage`: pointer identity and survival after original handle drops.
2. `attempt_outlives_its_chart_source_and_resets_independently`: original chart goes out of scope, valid judgment, Retry rejects old epoch and resets journal/score, new attempt judges independently.
3. `completed_epoch_is_recorded_once_even_if_save_failed`: existing result guard across epoch and failed-save status.
4. `exit_destination_depends_on_session_origin`: Library back vs direct CLI quit.
5. `session_owns_its_state_without_borrowing_the_source`: compile-time `'static` constraint, not a device/resource-leak test.

Preserved all existing tests, including R1-A epoch characterization and R1-B navigation tests. Tests 1–5 are declared, not executed in the editing environment.

## 6. Verification and local command

Static checks: all changed Rust files have balanced delimiters; obsolete Game lifetime references removed; source ordering and cleanup guard spot checks passed; strict git whitespace and independent apply/reverse verification performed for delivered patch. These are not substitutes for Rust type checking or execution. Cargo/Rustc are unavailable in the editing environment; the baseline script correctly reports UNVERIFIED there. No live benchmark or hardware validation was performed.

```bash
git apply --check ~/Downloads/quatrill-p3-r06-r1-c.patch
git apply ~/Downloads/quatrill-p3-r06-r1-c.patch
./tools/phase3-r06-r1-baseline.sh benchmark-output/r06-r1-c
```

No `--capture` required for this stage by default: the full short capture comparison is deferred to R1-D (or use it now if a runtime problem is suspected). For a short manual check, launch normally, play a familiar short chart, F3 pause/resume, F2 Retry, finish, open Replay, then return to the originating view. If convenient use Live Results' history action instead of testing many navigation combinations. Check that the recorded score appears once and that the game can be closed normally. The target is one normal song session, not repeated long play. If a capture is needed, use a fresh output directory and keep the window focused; the R1-A focus-loss issue has not been changed.

## 7. Remaining work and risk

- R1-D: integrate `Session` into the single Activity ownership model; direct CLI roots, unified Application loop and scheduling, remove `Screen::run`/temporary `run_session` wrappers. Preserve the input/IME boundaries and event order noted in R1-A.
- R1-E: formalize media and worker cancellation, joins, resource cleanup under exceptional shutdown, and renderer lifetime constraints. No claim of leak-free operation.
- The new Arc allocation and extraction of frame methods need real compile/runtime verification. In particular, Rust borrow-checker behavior, SDL texture lifetimes and the runtime timing effects cannot be validated by static checks alone. No performance improvement claimed.
