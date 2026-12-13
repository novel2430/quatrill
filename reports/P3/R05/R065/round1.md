# R05-R6.5-r1 — Analytics Foundation & Play Tracking

Baseline: accepted R05-R6-r5. Profile UI, SSR, patterns and timing analysis remain future rounds. Difficulty Frontier excluded per user decision.

## Implementation

- Add `analytics/{session,storage,activity}.rs`, using existing score database, no dependencies.
- Additive v1/v2 → v3 migration: `play_sessions`, nullable unique `scores.attempt_key`. Existing score/replay payloads unchanged. Read schema version under the migration transaction's writer lock.
- Each manual Library attempt starts once transport is Running, focus is present, audio position reports playback, and the game epoch matches. Use SDL monotonic nanoseconds; accumulate active/paused/elapsed independently and floor to milliseconds only on persistence. Normal song lead-in and outro during playable transport count; loading, Results, and restart waiting do not. Playback/focus transitions are sampled at frame and input-event boundaries, not audio sample exact. No capture, autoplay, replay, debug preview, calibration or direct CLI attempts.
- Retry closes the current session while the old engine is intact; next session starts after epoch sync. Completed scores stay Completed if retried from Results. Exit or runtime error finalizes a partial session without a ranked score.
- Initial and 30-second checkpoints go through a bounded background SQLite writer (capacity 4); no database I/O during ordinary frame samples. Terminal writes use the existing foreground connection at Retry/Results/exit. Writer drains at session teardown. A queue/DB error may lose a checkpoint; stderr reports failures. Late queued snapshots cannot overwrite terminal rows. Completion links the score and session in the same transaction when possible; if analytics statement fails, preserve score and use its nullable attempt key to suppress the unlinked checkpoint from aggregate totals. Rare whole-transaction/disk failures still affect score persistence as before.
- Linux recovery checks boot ID, PID and process start ticks; mark only demonstrably dead owners Interrupted at their last persisted checkpoint. Unknown owner identity is left In Progress. An abnormal exit may lose up to roughly 30 seconds under normal checkpoint operation, more if checkpoint writes fail. No claim to recover unrecorded time.
- Activity query uses a single SQL read snapshot, excludes replay blobs, deduplicates via score link and fallback attempt key. Historical duration estimate is chart duration / rate; missing/invalid duration counted separately. Counts of retries/abandonment before tracking are unknown. Date range is half-open UTC milliseconds. Daily buckets attribute whole attempts to start date (legacy scores to recorded completion); local-day or cross-midnight splitting deferred to UI work.
- `--analytics-summary` prints TOML aggregate and daily buckets before SDL initialization. It opens/migrates the normal score database and runs conservative recovery; optional `--library-db` selects the source of legacy duration estimates.

## Validation

- Rust tests authored for monotonic accumulation, legacy estimates, date range deduplication, v2 migration with existing score/replay, stale checkpoint ordering, analytics failure fallback, process identity and recovery. Existing v1 migration test updated.
- Actual SQL strings extracted and executed using Python SQLite: v2 migration preserved old row data, score link, range deduplication, trigger-injected analytics failure fallback, 1,000 stale-checkpoint interleavings, integrity check passed.
- No Rust toolchain or SDL runtime available in this container: Rust tests and real transport/clock/worker performance require local verification. No benchmark claim.

## Local acceptance

1. Back up score DB (close game first; preserve WAL if present). Apply patch and run `cargo test --locked -p quatrill-app analytics` plus `cargo test --locked -p quatrill-app scores::tests`.
2. Run `cargo run --release --locked -p quatrill-app -- --analytics-summary` before playing; note legacy counts.
3. Manual Library: play, pause 5 seconds, resume after countdown, retry, play again, quit, finish a third attempt. Compare totals and outcomes. Results Retry must not rewrite completed outcome. Autoplay and Replay must not increment attempts.
4. Test an abnormal exit only against a disposable data directory if desired; reopen and confirm last checkpoint Interrupted, not full elapsed time. No new UI this round.

Schema v3 cannot be opened by the prior v2 binary. Restore the backup if rolling back to v2; simply reversing the code patch does not downgrade the database.
