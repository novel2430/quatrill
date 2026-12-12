# P3-R02 R2 — History & Navigation

Baseline: Phase02 snapshot + P3-R01 R1/R2/R3/UI fix + P3-R02 R1/UI fix.

## Changes

- Records: click the row body for Recorded Results, the separate right-side square play button for Replay.
- Songs: click a chart row to open Chart History, initially at the latest recorded rate.
- Library: View history (all-rate attempt count) opens the same Chart History at the current rate; Replay PB replaces the previous Top 5 menu.
- Chart History: newest-first, rate selector (including All rates), attempt count and PB/best combo for a single compatible group, virtualized rows and internal separators only. Accuracy trend is deferred to R3.
- Historical Results: reuse the live Results player/song columns and histogram, reading the stored values directly. Only selected judgment TSV is loaded for timing bins; malformed timing data is labeled unavailable. The selected score's scoring version is used for the Top 5 query. No gameplay engine or audio stream is created to view history. Watch replay / Play again / Go to song actions.
- Page Stack: preserve Records/Songs and history filters/scroll IDs; history and recorded page models are held until popped. Sessions run outside the stack and return to the unchanged active page. Saved live Results can open full history after releasing the session; returning from that history restores a recorded view rather than the live session. Go to song explicitly resets the stack and clears Library filters to reveal the target.
- Replay preflight and score save rules are unchanged. Replay buttons are disabled for unavailable charts/audio in the current Library snapshot and incompatible scoring versions. Availability is checked again before launch; legacy or malformed replay payloads may fail existing preflight and produce a visible notice. Deleted charts' recorded results remain readable.

## Verification

- Python SQLite tests: actual schema and extracted SQL, chart-specific chronological ordering, count, detail columns, missing record, version/rate isolation, and authorizer denying replay/input/clear/settings payload reads. Row count unchanged.
- Rust test code: page-stack history navigation, replay eligibility and separate body hit target, selected record roundtrip and timing histogram.
- No new dependencies or schema changes. No Rust toolchain in development container; Cargo tests and SDL/egui visual acceptance pending.

## Manual acceptance

1. Scores > Records: body opens correct recorded Results; play icon starts correct replay without opening Results. Esc from replay or Back after its final Results restores the initiating list.
2. Scores > Songs: click a chart; check default rate, All rates, PB scope, date sorting. Open a row and return; replay a row directly and return.
3. Library > View history: current rate selected; replay PB works; return preserves Library selection. Live saved Results > View full history > Back returns to recorded Results.
4. Historical Results: compare grade, accuracy, combo, judgments and timing distribution with original; no new score is saved. Play again is a fresh manual attempt. Go to song locates the chart.
5. Missing/offline chart, incompatible engine version, legacy preflight failure: history remains readable and errors are visible; records are not altered.
6. Search, scroll, tab state, theme, narrow window and repeated back operations; verify ordinary Gameplay, Replay and Settings still work.

## Deliberate limits

Chart History curve, score deletion and data protection remain R3. Mixed rates or scoring versions do not show a single PB. File availability is cached at Library refresh, checked before launch; replay validity is only fully known after existing preflight. Nested sessions are not retained, and replay completion keeps the normal verification Results until Back/Esc. UI sizing and end-to-end runtime behavior require real-device confirmation.
