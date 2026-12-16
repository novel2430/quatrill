# Local library, cache and chart identity

> Quatrill v1.0.0 development cycle · Phase 02 · Historical engineering record.

## Outcome
Introduce multi-root Pack/Song/Chart indexing and a disposable XDG cache using SQLite WAL and transactions. Scan conventional root/pack/song SM/SSC paths case-insensitively; both formats may coexist. Root symlinks resolve; pack/song/file symlinks are not traversed at this stage. Missing roots are unavailable, intentionally removed roots are removed, and failed enumeration retains prior snapshots. Source simfiles remain read-only.

Full-file SHA-256 fingerprints skip unchanged parsing, compilation and MSD. Cache native 14 × 8 f32 tables by serialized rows and calculator/serialization versions, allowing metadata edits or relocations to reuse ratings. Validate cache blobs on read. `q1:` chart identity hashes compiled note events (row/lane/kind/time/tail/judgability/keysound), not path, metadata or music; equivalent streams share IDs while retaining distinct locators. Not Etterna SHA1 ChartKey or an audio fingerprint. Full simfile bytes are read on every refresh to detect same-size edits. Cache resides outside Songs roots; refresh is not a filesystem snapshot. No nested pack discovery, non-UTF8 path support or automatic duplicate suppression.

## Evidence
The operator's initial library acceptance reported 1,500 simfiles, 5,438 compiled charts, 5,190 calculations, 248 cache hits, 34.060 s cold and 59 ms warm, 41 unsupported files, no reported parse/compile/MSD failures. These are Phase 02 scan measurements, not time to first interactive frame or universal corpus coverage. Later versions introduced more comprehensive isolated library and scale tests.
