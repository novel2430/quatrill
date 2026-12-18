# Results and basic score persistence

> Quatrill v1.0.0 development cycle · Phase 02 · Historical engineering record.

## Outcome
Introduce Results with Wife3, grade, max combo, MSD, mean offset, judgments and timing histogram; retry/back and basic settings. Persist completed manual Library attempts in XDG data `quatrill/scores.db`, separate from library cache. Store summary and raw input/clear/judgment TSV atomically with engine/config version. Direct CLI and assisted runs do not affect official scores. Save once per completed epoch before Retry; no ranked score for abort. PB keys chart ID, milli-rate and engine version; tie breaks combo then earliest ID. Recent list contains up to 100 unique completed charts, not historical launch-only entries.

## Evidence and limits
Python SQLite exercised actual schema, insert/reopen, PB/recent and raw-data checks; initial Rust/device UI tests were pending. Phase 03 introduced replay journal, history, analytics and migrations. Do not interpret Phase 02 records as complete replay verification; see [scores and replay](../phase03/scores-and-replay.md).
