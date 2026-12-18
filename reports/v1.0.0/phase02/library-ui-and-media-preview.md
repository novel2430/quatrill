# Library UI and media preview

> Quatrill v1.0.0 development cycle · Phase 02 · Historical engineering record.

## Outcome
The default launch became a keyboard-first Library, with one SDL window and selected ChartEntry verification before play. Group by root/pack/song; Nucleo fuzzy matching on song, artist, pack and charter; rate-aware MSD filters and virtualized lists. Favorite/recent selection uses chart identity. Early preferences were atomic XDG TOML; later phases changed navigation and config ownership.

QDS uses square geometry, semantic palette, eight initial built-in themes and custom TOML; no default shadow. Resizable split view and responsive detail panel separate selection from difficulty and primary Play. Artwork keeps natural aspect ratio, favors usable banners and avoids black-padding/cropping by default. Asset candidate selection is deterministic and geometry-aware. Preview/audio decoding runs off the UI thread, loops and respects independent preview gain; stale media must not replace the new selection. Discovery cache stores winning paths and dimensions in `library.media.db` (20,000 rows initially); fingerprints candidate metadata, not full media bytes. Texture/PCM LRUs each use 32 MiB and ≤256 entries; active references and GPU/backend overhead are outside payload budgets. Preview worker debounce 220 ms and selection generation guard stale results. Refresh/reselection revalidates; no live filesystem watcher or persisted PCM.

## Validation and limits
Initial reports contain UI/readability adjustments and separate decoder/cache checks, not a single measured end-to-end UI benchmark. Real library acceptance is recorded in [local library](local-library.md). Phase 03 later introduces cross-pack query scope, common QDS and unified worker lifetimes. The original report's local acceptance checklist is superseded by the final regression scope; no blanket manual UI claim follows.
