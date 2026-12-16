# Application lifecycle refactoring

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

## Motivation and result
R06 consolidated the previously split browse/session loops, parallel navigation histories and resource ownership. One `ui::runtime::run` application loop with `FrameDriver` owns SDL events, pacing, paint/present and window state. `Root::Browse` owns BrowseState, an `ActivityStack<LibraryActivity>` (non-poppable Library root, owning child pages/NavFrames or Gameplay) and shared services; direct CLI uses `ActivityStack<()>` without personal browse/store initialization. Page transitions remain nested within BrowseState to preserve egui/IME boundaries, cross-session transitions coordinated by Runtime. No ECS/event bus/framework introduced.

## Ownership invariants
- Activity owns page state, navigation and transient work. Suspend input/speculative media; retain meaningful model/cache state; restore parent NavFrame. Preparation failure leaves parent reachable.
- Session owns chart, audio, background, transport and attempt. Game shares immutable chart and owns engine state. Retry acknowledges a new audio epoch, resets attempt without opening new device. Record a completed epoch at most once, interrupt without ranked score. `finish` consumes Session before parent return or shutdown.
- Audio liveness watchdog checks CPAL errors and last completed callback; five seconds without a callback (including startup) is a failure, not inferred from paused song position. A detected interruption returns to the owning surface without a new ranked score or replay. Callback heartbeat is a relaxed atomic store; no new allocation/lock. No automatic device hot-switch.
- FrameDriver owns one production Pacer and shared presentation path. Native texture ownership via `OwnedTexture`; destroy Painter textures before canvas.
- Workers use explicit cancellation/generation, bounded channels and Reaper ownership. Stale success AND failure cannot settle a new selection. Retire cancelled Preview/Background without live-frame blocking join; poll finished jobs even during play. Disconnect full video queue before final join. Durable writes drain; speculative work cancels. Shutdown converges after Session cleanup. OS IO/native calc/SQLite may not cancel instantly; no arbitrary thread kill.

## Evidence and limits
Baseline R05 snapshot `829ad3faf3f1c0264109828e28538639d3e84941`. Operator reported intermediate validation and short captures; ownership, navigation, epoch and stale-worker tests added. Final candidate gate includes later workspace results. Eight historical scenario cycles restored 5 threads/15 FDs, but not proof of no leaks. Panic/kill recovery and complete fault-injection/device-loss paths remain limited. See [performance](benchmark-and-performance.md) and [release validation](release-candidate-validation.md).
