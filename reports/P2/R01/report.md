# P2-R01 — Pack Library

Status: implementation delivered; Rust build and local acceptance pending.

## Specification and reference review

Roadmap §4: multiple local Songs roots, Pack/Song/Chart index, manual Refresh,
SQLite, incremental cache, MSD cache, stable identity, diagnostics, source read-only,
background work. Reviewed RSSP ParsedSimfileData/ParsedChartEntry, timing BPM API,
Quatrill Phase 01 compiler and MinaCalc serializer, Etterna SongManager directory
enumeration and Steps::GenerateChartKey. Keep existing Phase 01 compilation and
native MinaCalc calls; do not import Etterna runtime. Etterna's SHA1 ChartKey is not
claimed to be reproduced.

## Implementation

- `quatrill-content::library`: XDG cache, SQLite schema v1, WAL, transactions,
  roots and file/pack/song/chart source locators, chart metadata and diagnostics.
- Scan conventional `<root>/<pack>/<song>/*.{sm,ssc}` case-insensitively. Scan both
  formats if present; duplicate compiled charts share an identity but keep locators.
  Symlink roots resolve; symlink pack/song/files are intentionally not traversed.
  UTF-8 paths required. File I/O/root enumeration failure retains previous root snapshot.
  Missing roots are marked unavailable; intentionally removed roots are deleted.
- SHA-256 file fingerprint uses full simfile bytes; unchanged path/revision/content
  skips parsing/compilation/MSD. Changed files compile from a single parse. MSD cache
  uses exact serialized rows plus calculator/serialization versions; metadata edits
  and directory moves can reuse it. 14×8 f32, little-endian BLOB, validated on read.
- `q1:` identity SHA-256 over versioned compiled note events (row, lane, kind,
  source time, tail, judgability, keysound). Independent of path/index/metadata.
  Equivalent note streams share IDs, even across different music. Not an audio
  fingerprint, not full TimingData or Replay identity. Later score/replay design
  should check audio and rules compatibility; do not use path as persistent ID.
- ChartEntry provides metadata, BPM min/max, chart end time (not audio duration),
  paths for declared music/banner/background, preview bounds and optional MSD.
  SM description is mapper-credit fallback; SSC uses chart credit. No missing-asset
  inference, media probing, or fallback artwork discovery yet. Check assets at use.
- Worker runs scanner and native calculator on separate thread; WAL supports reads
  of the previous committed snapshot. Query API and ChartEntry::load are synchronous;
  UI must call expensive catalog reads/chart loads outside the render loop (R02).
- CLI `librarycheck` scan/list/errors/roots; explicit roots replace the configuration,
  scan without roots reuses the database's stored roots. A root error exits scan with 2;
  per-chart diagnostics are recorded without aborting the scan. CLI has no SDL dependency.
- UI direction saved in docs/UI_Design_v0.1.md; no GUI changes.

## Verification

Executed in delivery environment: Python SQLite schema creation, sample insert,
reader query and foreign-key cascade smoke test. PASS. Shell syntax and archive
integrity checked before delivery. Rust toolchain absent, network DNS unavailable;
Cargo.lock cannot be regenerated here. Existing lock is unchanged; run an unlocked
`cargo check -p quatrill-content --all-targets` once to resolve new dependencies,
then commit regenerated Cargo.lock. No claims of Rust compile/test success.

Added integration tests for cold/warm scan, metadata/timing changes, moves, deletion,
multiple roots, offline root preservation, corrupt/unsupported charts, SSC split
metadata, background worker, and rejecting cache inside Songs root. Run them locally.
`tools/phase2-r01-check.sh` runs content tests, real-library cold/warm benchmark and
exports charts/diagnostics. No measured performance numbers in this delivery.

## Limits / follow-up

Single scanner worker; reads all simfile bytes on every refresh to detect same-size
edits. No unbounded native workers. Progress is sampled; no cancellation or live
filesystem monitoring. Old MSD rows retained for reuse; cache compaction/eviction
is deferred. Invalid charts/MSD errors remain cached until source or revision changes.
No automatic SM/SSC duplicate suppression, nested pack discovery, symlink traversal,
non-UTF8 path support or full Etterna ChartKey parity. Root refresh not a filesystem
snapshot: avoid editing files during scans; a subsequent refresh reconciles changes.
The cache is disposable, not the future scores database. UI refresh wiring, search,
favorites, previews, and theme implementation are R02+. Acceptance pending local tests.
