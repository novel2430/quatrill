# Scores, replay and history

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

## Outcome
Phase 03 extended immutable saved manual scores with ordered engine-operation journals (`Input`, `Clear`, `Advance`, including rejected late edges; deduplicate identical consecutive advances). Transactional v2 migration added nullable replay TSV; older rows retain existing payloads. Validate chart ID, engine version, saved rate and effective offset. Preflight regenerates judgment TSV, points, accuracy, max combo, late-edge counts and accepted input/clear histories; verify full score and events again on completion. This is consistency, not cryptographic authenticity.

Legacy scores without journal use best-effort stable ordering; reject irreproducible results without editing stored scores. Even matching legacy judgments cannot prove original dispatch order. Replay is unranked and cannot write new scores; user lane events/focus clears do not alter replay judgment. Seek is paused, clamps source cursor, clears voices, waits for new audio epoch, reconstructs only ordered prefix with feedback suppressed, then resumes remaining operations. Viewing multiplier is constrained by effective mixer rate 0.5–2x and does not change recorded scoring rate or offset. Current visual preferences affect presentation only.

Scores browser separates Records (saved attempts) and Songs (unique chart ID); Recorded Results and Chart History open from stable IDs; replay is a distinct action. History filters by rate, with best scoped to compatible engine/rate; chronological accuracy progression never connects different rate/engine groups. Page return restores navigation state. Profile work later reuses the same scores.

## Evidence and limits
Operator confirmed existing and newly played replay support after initial delivery. Regression tests cover journal parsing, tampering, ordering, cadence/rates, seek, retry, migration and no writes. Optional diagnostics (`QUATRILL_REPLAY_DIAGNOSTICS=1`) report preflight/completion without raw input; logical replay storage audit is not physical disk usage. Final workspace gate passed; no full manual replay matrix was separately confirmed. Phase 03's [release validation](release-candidate-validation.md) records actual coverage.
