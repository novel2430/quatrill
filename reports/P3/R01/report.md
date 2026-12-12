# P3-R01 / Replay System — Round 1

Status: implementation candidate; Rust build, automated Rust tests and live SDL/audio acceptance pending on developer machine.

## Design

- Live manual attempts opt in to the ordered Engine operation journal. `Input`, `Clear`, and `Advance` retain call order, including rejected late inputs. Identical consecutive advances are deduplicated. Existing accepted edges, clears and judgments remain stored as before. Scoring semantics and ENGINE_VERSION are unchanged.
- SQLite schema v2 adds nullable `replay_tsv` in a transaction. Old rows and PB indexes are preserved. Future schema versions are rejected. Phase02 binaries cannot open v2; back up the database before testing.
- Replay records are keyed by score ID and chart ID, use saved rate and offset, and validate the engine version. Before playing, a fresh engine executes the journal and compares the original judgment TSV, exact points, accuracy, max combo and (new rows) late-edge count. Playback reuses the same engine without adding frame-driven advances. A second check compares all regenerated judgment events and the full computed Score with the preflight result.
- For Phase02 rows (NULL journal), a best-effort candidate uses stable time ordering of old edges and clears plus interleaved clock advances. An irreproducible row is rejected; no score is modified. Even successful legacy replays cannot certify original dispatch order or rejected input details.
- Current completed saved attempt: Results → Watch replay. Existing attempts: Library → Watch replay → one of Top 5 for selected chart and rate. Replays use current presentation options, and saved rate/offset; F2 restarts playback, F3 pauses/resumes with countdown, Esc returns to Library. User lane inputs and focus/pause clearing cannot mutate the replay judgment engine. Replay is explicitly unranked and never inserts a score. Full history UI belongs to R02.

## Acceptance

```sh
cargo test -p quatrill-core
cargo test -p quatrill-app
cargo build --release -p quatrill-app
cargo run --release -p quatrill-app
```

New unit tests cover ordered journal, late edges, clear/input ties, legacy success/rejection, malformed journal, tampering, multiple rates and simulated frame cadences, retry/reset, database migration/id guard, and no replay writes.

Manual checklist:

1. Back up the closed app's scores database (include any WAL/SHM files if present). Start the new app and verify existing PBs persist.
2. Play a song manually, finish, note grade/accuracy/combo/judgments; choose Watch replay. Compare final numbers and REPLAY · VERIFIED label. Retry with F2 and repeat.
3. During a replay press DFJK, pause/resume (F3), switch focus, and confirm playback remains unchanged. Exit to Library and confirm no new score or PB change.
4. Select a different saved Top 5 entry via Library → Watch replay. Test a non-1.0 rate and nonzero original offset; alter current offset before starting the replay to confirm it uses the saved value. Try 60 and 120/240 FPS.
5. Replay a Phase02 score; expect LEGACY REPLAY · JUDGMENTS MATCH or an explicit verification error, never a new attempt.
6. Play normally again and confirm a new attempt can be saved after exiting replay.

## Validation performed in authoring environment

- `git diff --check` and patch applicability against provided Phase02 snapshot.
- Python SQLite smoke test using extracted Rust SQL: v1 row survives migration; v2 column nullable; 35-parameter insert and user_version verified.
- Rust toolchain not installed in authoring container: no cargo compilation/tests or runtime verification performed.

## Deliberate limits

No arbitrary seek/speed change, external replay export/import, audio-file fingerprint, full history UI or Vim work in this candidate. Chart identity validates compiled note data, not source audio bytes: replacing audio while preserving the chart may alter audiovisual alignment even if judgments match. New journal uses per-frame advance records (deduplicated only when identical); size/overhead and compression belong to subsequent measurement. Playback presentation depends on frame rate and current visual settings; exact judgment equivalence is not a claim of identical pixels or audio feedback timestamps. Legacy reconstruction is only validated against stored outcomes, not exact original input dispatch. No unrelated Phase02 defaults, reports, or UI layout are changed.
