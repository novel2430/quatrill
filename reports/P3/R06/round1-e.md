# P3-R06-R1-E — Resource & Worker Lifecycle

## Baseline and scope

- Base: R05 snapshot `829ad3faf3f1c0264109828e28538639d3e84941` + R1-A/B/C/D incremental patches. R1-D workspace tests, release build and short capture were confirmed on the user's machine. The current worktree was reconstructed from those exact patches; local changes not in the supplied patches are not assumed.
- Keep the unified Runtime and Activity Stack, the existing clock/judgment/Replay algorithms, score schema, UI appearance, and user-facing controls. No new dependencies or Cargo feature changes.
- Distinguish **request cancellation**, **reject stale results**, **stop active resources**, and **reap completed work**. These are separate operations. The scope owner decides whether work is speculative, interruptible, or durable. There is no universal task manager.

## Changes and ownership contract

| Scope / resource | Active policy | Cancellation / recovery |
| --- | --- | --- |
| Library preview audio | Selected Library song only | Drop stream on selection change, suspension or exit; no audio device is opened by decode worker. |
| Preview decoding | One in-flight job, generation-based acceptance | Selection change signals cancellation; old job is retained until complete; next job starts only after previous job is reaped. Stale generation remains independently rejected. |
| Result artwork | Visible history/recorded/live Results only, reuse cached texture if available | Deferred start; suspend cancels speculative decode and keeps request for resume. Pop/finish retires job, never installs result into another page. |
| Retired image/preview worker | Browse media scope | A small main-thread `Reaper` holds only retired join handles, never page models, results, or worker execution logic. Normal polling joins finished jobs only; shutdown joins remaining cancelled work. |
| Finite FFmpeg PCM / artwork | Media decode scope | Supervisor owns child, reader owns stdout. Cancellation, deadline, reader error or output limit trigger kill/reap. Read work and waits occur outside audio callback and rendering hot path. |
| Analytics rating/pattern/timing | Application scope; no new jobs during Gameplay or Calibration | Cooperative cancellation without a transition-time join; retain existing job until finished, then reap and restart dirty work. Existing stage notification behavior retained. |
| Library refresh | Application scope; allowed to continue across pages and gameplay | Owned `RefreshJob`, cooperative cancel at exit; cancellation rolls back outer transaction if not already committed. Preserve previous library snapshot. No forced interruption of MinaCalc or filesystem calls. |
| Profile avatar | Retained Profile Memory; explicit user operation | Import/reset may finish after leaving Profile; final teardown joins outstanding durable work rather than losing the requested update. |
| Video/background | Session scope; slots may change on cue/epoch | Retire decoder by requesting stop and disconnecting bounded channel; collect finished handles without waiting in frame; session teardown joins retired and active supervisors before renderer destruction. |
| Attempt checkpoints | Session scope; bounded writer queue | Close sender, drain accepted snapshots, join at session end; terminal UPSERT protection remains unchanged. Writer panic logged. |
| SDL native textures | Renderer-dependent activity/Session/Painter scope | `OwnedTexture` RAII wrapper for background, lab and Painter textures; `Painter::drop` clears textures before its canvas drops. Runtime still destroys activities before canvas. |
| Calibration | Calibration Activity | Existing Run owns Audio; stack reset/pop drops stream. No new calibration state machine. |

### Finite FFmpeg adapter

New `crates/media/src/process.rs` supervises directly spawned processes, polls every 5 ms while decoding, and reaps the process and reader before returning. PCM is still parsed incrementally into the original frame vector; no second full PCM copy. Existing 256 MiB PCM bound is preserved. Artwork stdout is bounded to 1024x1024 RGBA plus 512-byte PAM header. `stderr` is inherited for diagnostics (rather than retaining an unbounded stderr buffer).

Policy selected for this round: **15 seconds per preview/artwork decode and 120 seconds per full PCM decode**; these are new failure limits for unusually slow or corrupt media, not performance targets. Full PCM remains synchronous during session preparation. Directory metadata, SQLite, OS I/O and individual native calculator calls cannot be forcibly cancelled by this adapter; no absolute wall-time guarantee is claimed. The adapter assumes a directly spawned child, not a shell with descendants inheriting stdout. These are deliberate limits to avoid indefinite FFmpeg waits while preserving ordinary decoding semantics.

### Session exit order

`Session::finish` still records its final accounting sample first (unless audio failed) and preserves the original terminal outcome decision. Stop text input, close/finish audio, release standalone texture, collect background report in memory and drop background (cancel/reap), finalize the open attempt and drain the checkpoint writer, then write remaining capture reports. In particular a failed background report write no longer precedes background/writer cleanup. Audio finish may still write its own capture data before later cleanup; its errors are retained without skipping the subsequent cleanup. Existing checkpoint/terminal storage SQL and score/replay write policy are unchanged.

`Screen::shutdown` stops input and preview audio, requests analytics/scan cancellation, resets the stack (drops calibration/audio and retires artwork), reaps media and analytics, joins the scan, and persists preferences. The retained avatar state joins its user-requested work at final drop. Main no longer manually invokes canvas destruction; `Painter` clears its owned textures before the renderer field drops. On ordinary transition, no running preview, artwork, analytics or video-cue worker is joined synchronously. At final Session or Application teardown joining is intentional.

## Tests

Nine new test declarations, including three process tests (Unix `sleep`/`printf` fixtures; no SDL/CPAL):

1. cancellation before process spawn;
2. blocked subprocess cancellation and timeout;
3. finite output byte limit and successful read;
4. retired media worker cancellation without waiting in the interactive poll;
5. result artwork suspension retains request and retires its job;
6. analytics suspension retains running job until reaped;
7. explicit avatar operation is joined on final state drop;
8. library refresh cancellation rolls back root replacement and preserves old chart;
9. video retirement disconnects a full bounded channel before join.

The R1-A stale Preview generation test is retained and now exercises the production `accept` boundary directly; no real audio device needed. Existing FFmpeg fixture is still ignored by default; run it separately if available. Core, score storage and replay algorithms are not changed. Tests are source-level additions, not claimed as executed in this environment.

## Validation and limitations

- Reconstructed A-D base with `git apply --check` for each patch; generated an incremental E patch. Checked whitespace and lexical delimiter balance of changed Rust files. Independently apply/reverse verification is performed for the patch delivery.
- Environment contains FFmpeg but lacks Cargo/Rustc. No Rust compilation, test execution, actual SDL texture destruction, device capture, thread/FD measurements or real video playback verified here.
- Cooperative stop is not immediate preemption: analytics may still finish one expensive native calculation or SQLite operation after suspend, scan may still finish one file/chart or wait on a filesystem operation. Active library scanning is intentionally not paused during gameplay (existing behavior); measure competition in R3. Cancel concurrent with final SQLite commit can still finish the commit; committed data is not rolled back.
- Retired workers can briefly coexist during quick navigation/cue changes. There is no unconditional hard wall-clock bound for OS uninterruptible I/O; shutdown joins can wait. Video supervisor still has its existing 5-second consumer stall policy, not a global video-duration timeout. No long-run leak-free claim, panic/kill-process recovery guarantee, or performance improvement claim.
- Artwork not already cached now appears after entering Results instead of speculative decoding during play. Slow or broken files may now fail on deadline instead of waiting indefinitely. These are intentional behavior changes. Ordinary UI layout and scoring semantics are unchanged by design; local validation is required.
- R1-F: final consistency sweep, no new architecture; rerun short performance baseline once after E/F, review thread/FD/resource tests with R3/R4. Do not require repeated captures for each intermediate patch.

## Local verification

```sh
git apply --check ~/Downloads/quatrill-p3-r06-r1-e.patch
git apply ~/Downloads/quatrill-p3-r06-r1-e.patch
./tools/phase3-r06-r1-baseline.sh benchmark-output/r06-r1-e
```

Optional existing FFmpeg fixture (not part of default workspace tests):

```sh
cargo test -p quatrill-media ffmpeg_fixture -- --ignored
```

If convenient, use a song with video background and quickly change song selection, enter gameplay, Retry, return, then close. Observe preview sound stops, no obvious transition freeze, and results artwork appears. No need to repeat the R1-D capture at this checkpoint; defer it to F. Real hardware/long-session validation remains R3/R4.
