# P2-R02 Fix 11 — Media Cache

Baseline: P2-R02 Fix 10. No changes to the library schema, artwork selection priority, UI layout, gameplay judgement or replay scope.

## Implementation

- Discovery: separate SQLite file next to library.db (`library.media.db` by default). A request key includes the song directory, declared banner/background and selection/decoder revision. Fingerprint covers the ordered candidate inventory and file metadata (path, length, mtime, on Unix also ctime/device/inode). Successful winners only: selected path and decoded dimensions. On miss or failed cached decode, use the existing Fix 10 discovery. On database failure, continue without persistence. Up to 20,000 rows, insertion-order pruning. No original media or decoded pixels on disk.
- Texture cache: UI-thread byte-weighted LRU of egui TextureHandle clones, 32 MiB RGBA payload budget and 256 entry cap. Worker gets a snapshot of cached keys, not GUI objects. On hit it returns the key, without decoding or uploading again. Active texture can retain a reference; backend and transient allocations are outside the cache budget.
- PCM cache: worker-side byte-weighted LRU of Source clones sharing Arc PCM, 32 MiB allocated Vec payload budget and 256 entry cap. Key covers file metadata, start and length, and decoding revision. Preview buffer capacity trimmed after decode. Active audio can retain a reference. No gameplay audio cache and no PCM persisted on disk.
- Worker keeps 220 ms debounce and one in-flight decode. Selection generation rejects stale results (including A→B→A); PCM can still warm from a completed stale request. Refresh completion stops active preview and revalidates on selection. No per-frame directory scan; file edits are checked on reselection or Refresh, not live-watched. Panel resize and theme changes do not decode again.
- File fingerprints are hashes of metadata, NOT whole-file hashes. This avoids large media reads but is not a cryptographic content verification; filesystems with unreliable metadata may require deleting the disposable cache. Positive fallback can remain selected until a candidate changes or the cache is cleared (e.g. a transient decoder failure on a higher priority candidate).
- Direct dependencies rusqlite and sha2 reuse the versions/features already present in quatrill-content. Cargo.lock must be updated by local Cargo, because the uploaded baseline lock is not the user's latest lock.

## Local acceptance

```
cargo check --workspace --all-targets
cargo test -p quatrill-app
cargo test -p quatrill-media
QUATRILL_MEDIA_CACHE_DEBUG=1 cargo run --release -p quatrill-app
```

Select A, wait until its preview is loaded, select B, wait, then return A. Expect `PCM HIT` and `art texture HIT` if both media exist and are still within their budgets. Restart and select A: expect `discovery HIT`, texture and PCM MISS. Discovery hit still decodes the selected image once. Disable preview: audio should stop, image remain usable. Change preview segment, replace an image, add a better banner or replace music, then reselect or Refresh: expect the affected cache miss. Browse enough songs to exceed cache budget: expect LRU evictions, no payload budget overrun. Enter gameplay and return: cache survives while the library screen/context is retained, old audio must not play during gameplay.

Logs via `QUATRILL_MEDIA_CACHE_DEBUG=1`; optionally also set `QUATRILL_ARTWORK_DEBUG=1` for the detailed candidate discovery logs. Cache DB can be removed when the app is stopped, without touching library.db or user preferences.

## Validation scope

Added Rust tests for byte LRU, persisted discovery, metadata invalidation, no-decode texture hits, retry after decode failure, unavailable DB, and Arc-shared preview cache. This container has no cargo/rustc; these tests are written but not run. SQLite statements checked using Python SQLite; Git patch apply and reverse checked. No GUI, real-library performance, RSS or VRAM measurements performed. The 64 MiB combined cache limit is a payload budget, not a total process memory limit.
