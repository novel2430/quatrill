# R05-R7 audit fixes 01 and 02

Baseline: quatrill-current(7).zip, no prior patch overlay.

## 01 — default presentation

New/default gameplay settings and renderer defaults: VSync off, fixed 120 FPS. Reset gameplay retains timing offsets. Explicit saved VSync/cap settings remain unchanged. CLI `--vsync` explicitly requests VSync (no cap unless `--fps` is supplied), mutually exclusive with `--no-vsync`. Updated the three benchmark scripts to keep their VSync cases explicit. Visual calibration follows the same presentation override; event-driven Library/menu VSync behavior is unchanged.

## 02 — audio liveness

Main-thread gameplay checks CPAL error count and the most recent completed callback timestamp, including startup before the first callback. Five seconds without a callback is a failure. A healthy paused/silent/seek stream still supplies callbacks, so song position is deliberately not used as the watchdog. The heartbeat uses one relaxed atomic store with the existing SDL timestamp, independent of clock queue capacity. No allocation, lock, extra time read or logging in the real-time callback.

Before input processing, engine update and newly completed result acceptance, a detected audio failure exits through the existing error/cleanup path. An already-started manual attempt is finalized Interrupted; final stale-clock accounting is skipped. No ranked score or replay is saved for a detected interrupted attempt. Before the first active attempt there may be no activity record. Existing saved Results remain intact; Retry re-enters the health check. Library sessions return to their source page with the existing notice, direct CLI sessions return an error. Autoplay and replay remain unranked. No database migration.

This does not implement device hot-switching or guarantee recovery from a backend whose stream destruction itself blocks. The five-second threshold is a conservative initial policy, not a measured backend latency requirement.

## Validation

Added Rust tests for startup/stall boundary, fresh callbacks while paused, CPAL error priority, default/persisted presentation settings, offset-preserving reset and CLI overrides. Rust/CPAL toolchain and real device unavailable in the review container: tests are supplied but not executed. Git patch forward/reverse tree verification and changed shell script syntax checks performed. Local acceptance: run the test suites; check fresh/default preferences, existing preferences, manual play, F3 pause >5 seconds, F2 retry, replay seek, and an output-device failure during a disposable manual attempt. Verify interruption notice, Interrupted activity entry if attempt started, no new ranked score or replay, then successful play after restoring audio. Do not interrupt audio services shared with other work.
