# P3-R01 — Round 2: correctness and measurement

R1 user acceptance: compilation succeeded; both existing and newly played scores can be replayed. Detailed pause/focus/rate and load measurements remain pending.

## Changes

- New-format replay preflight now also compares regenerated accepted input and clear histories with their stored counterparts. Existing legacy verification is unchanged. No schema or scoring version changes. The TSV serializers are shared with the score store. This is consistency checking, not cryptographic authenticity.
- Journal parser avoids allocating a temporary vector for every line; malformed fields and trailing fields are rejected.
- Optional `QUATRILL_REPLAY_DIAGNOSTICS=1` prints `Replay save`, `Replay preflight` and `Replay completion` with sizes/times, operation counts and verification status. No per-frame logging and no raw input or song names in these additional lines.
- Tests cover irregular clock steps, repeated/backward clock samples, restart epoch isolation, rate endpoints, changed stored input/clear history, and malformed fields. Synthetic benchmarks compare the same engine operation sequence with journaling off/on, at 60/240/1000 simulated FPS for 180/600 source seconds, seven alternating runs per configuration. Report median total operation-loop wall time, logical operation payload bytes (not allocated capacity or process RSS), TSV size, encode/decode, preflight, and batch playback timings. This is not an end-to-end FPS benchmark.
- Read-only storage audit reports logical database page size and payload totals (not physical WAL size or isolated disk space attributable to journal). No score title or raw input export.

## Developer acceptance

```sh
bash tools/phase3-r01-check.sh /tmp/quatrill-p3-r01-r2
QUATRILL_REPLAY_DIAGNOSTICS=1 cargo run --release -p quatrill-app 2>&1 | tee /tmp/quatrill-p3-r01-r2/manual.log
python3 tools/replay-audit.py | tee /tmp/quatrill-p3-r01-r2/storage-after.json
```

1. In the normal library, play a fresh score at 1.0x. Use Watch replay in Results; confirm `verified=true` and consumed=total. Press lane keys during replay; F3 pause and resume; switch focus and resume; confirm final results identical. Retry F2 once during playback and once from results.
2. Repeat at 0.7x and/or 1.4x and nonzero offset; change current global offset before launching from Library. The recorded rate/offset must still be used. Try Fixed 60 and 240 FPS. Confirm the label and terminal output remain verified.
3. Replay a legacy score if available. Legacy rejection remains allowed if stored judgments cannot be reproduced; never modify its score. New manual attempts must remain savable after leaving replay.
4. Compare storage before/after. Only intentional completed manual runs should add rows. No replay attempts should appear. Record how many manual completions were performed.
5. Send the logs, JSON reports, and manual observations. Logs from the ordinary app may contain local chart names/paths; inspect before sharing. Do not send scores.db.

## Limits and author validation

No compression, seek, new dependencies, UI controls, or changes to timing semantics. No claims of measured speed or exact audiovisual reproduction. Container has no Rust toolchain; Rust tests and release benchmark require developer execution. Python audit smoke test, shell syntax and patch applicability checked separately.
