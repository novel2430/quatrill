# P3-R06-R4-B · Config-R1 — Configuration System

## Baseline and scope

Input: `quatrill-current(20261216-150002).zip`, archive comment `b42f0e6c1761142afaa75d117a1083acb6d5ddd9`. This snapshot already contains R4-A and the accepted Autoplay correctness change. The patch is incremental against this exact snapshot. No changes to the runtime/activity architecture, judgment, scoring, replay format, audio, graphics pipeline, or Avatar picker/loader.

## Implementation

- Introduce a split persistence boundary in `ui/model/persistence.rs`; the current runtime `Preferences` remains the source consumed by Library, Settings and Gameplay. The typed TOML schema maps all 24 existing `Options` fields, navigation, theme, preview, root list and a reserved optional avatar path across the 11 agreed groups.
- `config.toml` contains user settings. `state.toml` contains the nine application-managed fields, including favorites and per-song offsets. Existing GUI saves are routed to the appropriate half; launch/shutdown also persist NoteField controls edited directly in Library. Unchanged canonical values do not cause file rewrites.
- On first Library launch create both files, or migrate missing halves from `library-ui.toml`. Existing new files take precedence. The legacy file is retained unchanged for normal migrations; partial migration is recoverable. No score, Replay or media database migrations are introduced.
- Parse and read failures protect the affected half from writes for the session, including malformed legacy files when migration is required. Valid halves remain independently writable. Unknown config keys are errors rather than silently discarded values. Existing gameplay normalization is applied before capturing the dirty-check baseline.
- Compare the original text before writing changed data to avoid overwriting external edits. Save via a uniquely named same-directory temporary file, sync its content, then publish atomically. Initial creation uses hard-link publication to avoid clobbering a concurrently created destination. Existing symlinks are resolved to their targets so the link remains. This is not a cross-process transaction or a lock; simultaneous writers are unsupported.
- Use `#RRGGBB` for lane and beat colors, with uppercase serialization, case-insensitive input, fixed array lengths and legacy RGB array input. Reject alpha, shorthand and malformed values. The existing custom-theme format already uses six-digit HEX; it now shares the parser without changing theme fields or rendering behavior.
- Preserve `songs_dirs` omission versus explicit `[]`. An empty configured list does not display cached charts; the cache itself is kept. Startup discovery and `--songs` do not write root arguments into `config.toml`; explicit Settings Apply persists them. Omitted roots use the old cache/discovery behavior. Standalone direct play and developer CLI semantics are unchanged.
- Preserve an unavailable theme ID until the player explicitly chooses another theme. The fallback visual theme remains available.
- `[profile].avatar` is stored but intentionally inactive during Config-R1. Omission is distinct from an explicit empty path so R2 can preserve a legacy imported avatar while supporting an explicit reset. Avatar picker and PAM file are untouched.
- Add `assets/config.example.toml`, `docs/Configuration.md`, and update the README. No new dependency declarations or Cargo.lock changes.

## Decisions and remaining limitations

Only real user setting changes rewrite the config. Existing comments and layout are preserved on ordinary browsing and on unchanged saves. When GUI changes actually save, the existing Serde serializer generates the known schema again; comments and formatting can be lost. No formatting-preserving document-editing dependency is introduced. Edit while Quatrill is closed. On unsupported filesystems that cannot create hard links, initial automatic publication can fail and is reported. A crash between the two independent initial writes is recoverable from the retained legacy file; there is no two-file atomic transaction. A removed new file can re-migrate from a retained legacy backup, documented reset steps avoid that. No hot reload. New config defaults are generated at normal Library startup, not a headless developer command. No Avatar behavior change before R2.

## Verification

Executed in the development container:

- Static field coverage: all 24 existing Gameplay Options fields mapped, all 11 example sections present; six-digit colors and sample array lengths checked with Python `tomllib`. Example include path checked.
- `python3 -B -m unittest discover -s tools/lib -p 'test_*.py' -v`: 23 tests passed.
- Git diff and patch application checks against the uploaded archive.

New Rust regression coverage: 16 tests in `ui/model/persistence/tests.rs`, replacing two obsolete single-file persistence tests while keeping the legacy serialization roundtrip. Cases include default and complete mapping, all Options, migration and interrupted migration, independent corruption protection, legacy error, unchanged comments, external edits, empty vs missing, color syntax, normalization, no-clobber creation, symlinks, nonregular paths, documented example. These are **not executed** here: no Rust/Cargo toolchain is installed in the development container. The actual app build, test assertions and UI migration remain pending local validation. Python tests validate existing developer tools, not Rust behavior.

## Local acceptance

```sh
cargo test --release --locked -p quatrill-app --bin quatrill
cargo run --release --locked -p quatrill-app --bin quatrill
```

Use a normal launch to check the two new files, the unchanged legacy backup, and that old settings/favorites still appear. Change one GUI setting and one favorite; confirm the respective file changes. Close, manually edit one setting (e.g. `appearance.theme`) and restart. Do not upload private state or scores. If a test or migration fails, send the terminal output, not personal files.

Full Benchmark and Soak are out of scope. This patch changes application persistence and therefore the binary hash; prior real-time performance evidence remains historical, not a fresh measurement of this build. Config-R2 will handle actual avatar loading and removal of the file browser after R1 acceptance.
