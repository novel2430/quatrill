# Configuration system and avatar loading

> Quatrill v1.0.0 development cycle · Phase 03 · Historical engineering record.

## Outcome
Split preferences into `config.toml` (user settings) and `state.toml` (favorites, song offsets, browsing state); migrate legacy `library-ui.toml` without removing backup. Independent dirty/protected halves: malformed or unknown keys are errors; valid half still writable. Normalize before baseline, preserve unchanged file comments, compare original text before changed save. Same-directory unique temporary file, sync then atomic publication; initial hard-link publication avoids clobbering concurrent creation. Resolve existing symlinks to targets. No cross-process locking or two-file atomic transaction; edit while closed, no hot reload. Actual changes may regenerate formatting/comments via Serde.

Use six-digit `#RRGGBB` (uppercase output, case-insensitive, legacy arrays accepted); distinguish omitted Songs roots from explicit `[]` (no displayed cached charts, preserve cache). CLI roots/discovery do not persist absent explicit Settings Apply. Preserve unavailable theme ID until user changes selection. `docs/Configuration.md` is authoritative for current schema.

`[profile].avatar` accepts local PNG/JPG/JPEG/WebP regular files; relative path resolves against logical config directory. Omitted field uses legacy `profile-avatar.pam` if present; empty uses wordmark; invalid explicit path uses wordmark + one warning, never legacy fallback. Remove picker/import/cache writes. Reuse cancellable 15-second, 1024×1024 artwork decode and reaper; cancel pending on Overview exit, retain completed texture, no repeated per-frame errors. No copying or source writes.

## Evidence
Static schema/example coverage (24 gameplay fields, 11 sections), Python tooling tests, real FFmpeg fixture command (32×16 PAM, 2048 RGBA bytes), authored Rust migration and avatar tests. Final gate executed explicit FFmpeg avatar fixture. Not a full manual migration or GUI persistence matrix; later RC measured binary differs from earlier Soak.
