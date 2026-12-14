# Quatrill — P3-R06-R1-B: Activity Foundation & Page Migration

Status: implementation and static patch verification complete; local Rust build/test and real-window smoke test pending.

Baseline: Project archive at `829ad3faf3f1c0264109828e28538639d3e84941`, plus the exact delivered `quatrill-p3-r06-r1-a.patch`. Apply B on top of A, not directly to the original archive.

## 1. Boundary and inherited evidence

R1-A workspace tests and locked release build passed on the user's Linux machine. The retried low-density 120 FPS gameplay capture reported 120.000 FPS, 8.590 ms frame-interval P99, 0.292 ms work P99, 0.369 ms audio mapping-residual P99 and zero reported stream/command/clock/hit errors. The initial paused capture was invalid; the later capture is a useful short reference, not a full performance acceptance. The original capture quality-gate status was not re-run. Keep these files unchanged for R1-D/R3 comparisons.

B migrates ordinary activity ownership. It does not refactor Game, Attempt, Transport, scoring, replay formats, audio callback, renderer, or SDL scheduling. No dependency, database schema, theme, widget geometry or feature change is intended. C extracts the Session; D unifies the application runtime; E reviews worker lifetimes; F removes remaining migration boundaries and performs acceptance.

## 2. Owning stack

```text
Screen (temporary browse runtime + existing shared services)
  ActivityStack (one logical stack)
    LibraryActivity (non-poppable root, model + NavFrame)
    children: Vec<Entry { activity: Activity, nav: NavFrame }>
      Scores(History<Scores::Screen>)
      Profile(Profile::Screen)
      Settings(SettingsNav)
      Calibration(Calibration::Screen)
      ChartHistory(History<ChartHistory::Screen>)
      RecordedResults(History<Recorded>)
    retained Scores/Profile data slots (empty while the relevant entry exists)
  Preview/media cache, catalog, config, score Store, rating worker, Toast
  global input router, IME/text-suppression flags, existing Session launch bridge
```

- `ui/activity.rs` defines the owning stack, concrete Activity variants, derived `Kind`, typed `Destination` and `Transition`. Root Library is stored as an explicit typed field, and only children are stored in the Vec. This is one logical stack, not a separate root navigation system; the split makes root non-removal structural and allows disjoint Rust borrows of Library model and NavFrame. Direct-session/CLI roots are deliberately deferred to D.
- Delete `navigation::Page`, `PageStack`, and the unused generic `PageTransition`. Navigation remains reusable and independent of page ownership. Remove `history_pages`, `recorded_pages`, the always-resident Settings/Calibration/Scores/Profile page instances, and the shared history menu field from `Screen`.
- Move Library-specific query, row, selection, PB, scroll, editor and action state into `LibraryActivity`. Catalog/index data, Preferences and media cache are still services in the temporary browse runtime. Move shared IME/text-suppression flags out of the Library UI model.
- `History<T>` owns its own history menu together with its model; navigation frames are owned by entries. Suspended views do not receive another view's commands.
- Settings owns its `SettingsNav`. Shared preference drafts (`root_input` and `key_draft`) remain long-lived exactly as before, not as duplicate Settings page instances. Calibration owns its sampler/stream; popping it drops the entire page, so no separate reset call is necessary.

## 3. Transition contract

`Screen::transition(Transition)` is the only browse-level page mutation entry (including initial Settings, GoToSong, and completed-history bridge). `Destination` carries chart/record identity. The existing event/UI dispatch boundaries remain in place until D. Database-dependent pages are prepared before source input/preview is changed; invalid history/recorded lookups show the existing Toast and do not commit. A recorded result with a failed auxiliary top-five query remains openable, matching existing behavior.

| Operation | Ownership and effects |
| --- | --- |
| Push | Reject root/duplicate top, prepare destination, clear shared transient input, stop preview, stop rating work for Calibration, move retained model on commit, reset parent input and suspend its menu, create child NavFrame. Preserve navigation visibility propagation. |
| Pop | Protect root, dispose top entry, move only retained data out, restore parent's NavFrame and clear transient input. Settings category survives Calibration round trip. |
| ResetToRoot | Dispose children top-first, reset root input, stop preview; caller applies GoToSong selection/filter and persists it explicitly. |
| Quit | Existing loop exits and resets stack top-first, then stops preview and saves selection. Application-wide teardown remains D/E. |
| Session return | Existing `resume()` invalidates score/profile data and refreshes all suspended History/Recorded entries in the owning stack. Existing live-result-to-history bridge remains after Gameplay resources release. |

Scores/Profile have one live entry at most, matching current reachable flows. The guard also prevents a future duplicate entry from stealing its retained model. Nested History/Recorded instances of different identities remain legal. No stored `active` flag; stack position is the authority. Root Back remains a no-op. `Replace`, Gameplay and CLI transitions are not invented prematurely in B.

Small intentional changes: a rejected duplicate request no longer clears source input/preview; Profile queued commands are cleared during suspend/resume; GoToSong reset consistently clears shared transient input and preview. These are lifecycle cleanup, not new navigation features. Actual native focus/IME and visual parity require a local smoke test.

## 4. Retained data vs. live activities

`Scores::Memory` and `Profile::Memory` contain the data needed to preserve reopening behavior: view choices, queries, selections, scroll, snapshots, and caches. Move them between a vacant slot and a live screen with `Option::take` / move on exit, never clone or preserve a second live page. Scores editor flags, Profile menu and explicit reload flag do not survive Pop. Both re-open with the previous invalidation behavior so fresh queries run when appropriate; the last successful data remains a fallback on query failure.

Profile's Avatar state intentionally remains in retained memory because existing import/reset jobs and their completion Toasts can survive navigation. The browse runtime polls either the live or retained model, not both. The file picker closes on exit; job cancellation/cleanup policy is deferred to E. Artwork receiver ownership follows History/Recorded entries; detached decode cancellation remains E, not a claimed fix here.

## 5. Regression coverage

All six existing PageStack tests (including two R1-A characterization tests) are migrated to the actual owning stack and keep their names. The existing Settings/Calibration test now exercises the Settings instance owned by the production stack, rather than a separate test SettingsNav. All previously present test names remain in the source.

Six new tests:

- `nested_recorded_results_keep_distinct_payloads_and_drop_top_only`
- `retained_models_have_one_owner_and_reset_reclaims_them`
- `history_commands_do_not_leak_between_activities`
- `activity_reopen_preserves_queries_scroll_and_snapshot_but_not_editor`
- `activity_reopen_preserves_profile_data_without_live_menu`
- `failed_database_destination_does_not_suspend_or_pop_source`

Tests use synthetic records/default models and missing-store preflight without touching real data, starting SDL/CPAL, or playing songs. The repeated navigation test executes 100 nested round trips.

## 6. Verification and local acceptance

Static verification: no legacy parallel stack symbols remain under `crates/app/src`; source delimiter scan using a Rust lexer; test-name preservation; `git diff --check`; strict apply to a fresh reconstruction of R05+A, reverse apply and compare files. No Rust toolchain in the authoring environment: compilation, borrow-checking, actual test execution, GUI behavior and native resource cleanup are UNVERIFIED until the user's local run. Static checks are not equivalent to compiling.

After applying B on top of A:

```bash
./tools/phase3-r06-r1-baseline.sh benchmark-output/r06-r1-b
```

No `--capture` is needed. The existing tool runs workspace tests and release build using isolated paths; choose a new output directory if repeating. Return `status.txt` or the first compiler/test failure. A short navigation smoke test is useful, but no long manual play or new benchmark is required in B: Library→Scores→History→Recorded→Back; Profile and Scores reopen with previous filters; Settings→Calibration→Back (no calibration run required); GoToSong resets to Library. If available, confirm Replay still returns to its source, otherwise defer to C–D integrated smoke test.

## 7. Remaining implementation boundaries

`Screen::run()` and `run_session()` still exist by design; this is not yet the complete Activity runtime. The browse orchestration remains in `ui/library.rs` and Library references the owned root model directly, rather than moving all UI code in this step. D will make the runtime and Activity dispatch boundaries explicit; C must solve Game's borrowed chart safely before integrating Gameplay. No separate legacy PageStack is kept as a compatibility layer. Native media cleanup, cancellation latency, clock/performance comparison and full release validation remain E/R3/R4. No source change to Core, Content or Media in B.
