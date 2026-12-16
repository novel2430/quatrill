# Quatrill configuration

Quatrill loads settings at startup. Edit `config.toml` with any text editor while Quatrill is closed, then launch it. GUI Settings remains available and uses the same runtime preferences. There is no hot reload or file watcher.

## Files and migration

The directory is `$XDG_CONFIG_HOME/quatrill` when `XDG_CONFIG_HOME` is an absolute path, otherwise `$HOME/.config/quatrill`.

| File | Purpose |
| --- | --- |
| `config.toml` | User settings, including controls, colors and global calibration |
| `state.toml` | Application-maintained selection, collections, layout and individual song offsets |
| `themes/*.toml` | Existing custom theme format; see `assets/themes/example.toml` |
| `library-ui.toml` | Old combined preferences, retained unchanged as a migration backup |

A normal first Library launch creates the two new files from defaults. When either new file is absent, Quatrill migrates that half from the old file if present. An existing new file always takes precedence; a malformed new file is not replaced by a legacy copy. An interrupted migration can resume without overwriting the successful half. Keep a backup of `state.toml`: favorites and per-song offsets are user data, not disposable cache. Do not copy the old `library-ui.toml` over current files; the backup is not updated after migration. If a new file is removed while the legacy backup remains, the missing half will migrate again from that backup at the next launch. To deliberately reset settings without migrating again, move the legacy backup and the specific new file out of this directory first.

Scores, Replay, library databases and imported avatar assets are not moved or modified by migration. XDG data and cache locations stay unchanged.

## Configuration fields

The complete defaults are shown in [`assets/config.example.toml`](../assets/config.example.toml). A partial file is valid: missing sections and fields use defaults. Only recognized fields are accepted; typos and unsupported fields are reported as configuration errors.

| Section | Field | Default / meaning |
| --- | --- | --- |
| `appearance` | `theme` | `fog`; also `linen`, `matcha`, `coast`, `graphite`, `midnight`, `forest`, `dusk`, `user:NAME` |
| `profile` | `avatar` | Omitted: use the old imported PAM if present. Empty: default wordmark. Otherwise: local PNG/JPEG/WebP path. |
| `library` | `songs_dirs` | Omitted: use existing cached roots, otherwise discover the standard Etterna directories. Explicit `[]`: no active roots; old cache remains on disk. Absolute paths only. |
| `library` | `preview` | `true`; auto-preview selected songs |
| `navigation` | `vim`, `indicator` | `true`, `true` |
| `controls` | `keys` | `["D", "F", "J", "K"]`; four distinct SDL scancode names; reserved controls are not valid lane keys |
| `notefield` | `style` | `block-flat`; see below |
| `notefield` | `coloring` | `lane` or `beat` |
| `notefield` | `reverse` | `false` |
| `notefield` | `speed` | `550.0`; C-Mod, 150–1200 |
| `notefield` | `xmod`, `x_multiplier` | `false`, `2.0`; multiplier 0.25–10 |
| `notefield` | `width`, `opacity` | `0.30` (0.25–0.55), `0.65` (0–1) |
| `notefield` | `lane_colors`, `beat_colors` | Four lane colors and five beat colors, respectively; see example |
| `hud` | `style`, `animation` | `standard` or `minimal`; animation `true` |
| `feedback` | `visual_intensity`, `dynamic` | `0.65`, `true` |
| `feedback` | `hit_sound`, `hit_volume` | `percussive` or `off`; volume `0.65` |
| `audio` | `music_volume` | `0.75` |
| `display` | `background_video`, `background_brightness` | `true`, `0.20` |
| `display` | `vsync`, `fps_limit` | `false`, `120`; cap 0 for unlimited, max 1000 |
| `timing` | `offset_ms`, `visual_offset_ms` | `0.0`, `0.0`; −500 to +500 ms |

NoteSkin values: `block-flat`, `block-layered`, `block-outline`, `circle-flat`, `circle-layered`, `circle-outline`, `circle-orbit`, `arrow-flat`, `arrow-layered`, `arrow-outline`, `classic`.

All user-facing RGB colors use `#RRGGBB` (exactly six hex digits after `#`). Input is case-insensitive; generated settings use uppercase. No alpha or three-digit shorthand. The existing numeric RGB arrays are also accepted for compatibility and serialized as HEX on a subsequent write. Rendering colors, field opacity and theme transparency behavior have not changed. Custom theme files already use six-digit HEX and keep their existing schema.

Global offsets and numeric gameplay settings use existing normalization rules; invalid/duplicate/reserved lane keys revert to the default four bindings. Missing/invalid theme IDs fall back to the built-in theme without silently overwriting the requested ID merely by visiting Appearance. User edits in Settings change only user configuration; selecting songs, favorites, per-song correction and layout changes are persisted separately in state. A Library launch with explicit `--songs` overrides the configured roots for that invocation and does not silently persist the CLI argument into `config.toml`. Use Settings → Library → Apply and refresh to save a new root list. The existing library database cache still tracks scanned roots. Developer/direct-play CLI modes retain their previous independent defaults and overrides.

## Safe editing

Files are read independently. A syntax, schema, invalid HEX or read error uses temporary defaults for that half and blocks writing it until a restart with a valid file. The other half remains usable. Detailed errors are written to the terminal; a Toast provides UI feedback. No malformed file is automatically replaced. If the old file cannot be parsed during migration, missing new halves are also protected until the old file is repaired or moved away.

Unchanged files are not rewritten. A state save does not touch configuration. Actual GUI configuration changes serialize the full known config schema; comments and formatting may be regenerated. If an external edit or removal is detected before a save, Quatrill refuses to overwrite the file; restart to load it. Existing file symlinks are preserved (writes target the resolved file). Simultaneous writers are not supported; this check is not a cross-process lock. Writes use a same-directory temporary file and atomic publication; the two halves are independent, not a multi-file transaction. First creation uses a hard link to avoid clobbering a newly created destination. Linux filesystems without hard-link support may require a manually created file before GUI saving is available.

For dotfiles, keep `config.toml` under version control if desired. Keep `state.toml` backed up separately. Edit while the application is closed for predictable results.

## State fields

`state.toml` contains `pack`, `root`, `scope`, `favorites`, `recent`, `selected`, `pack_panel_width`, `detail_panel_width` and `song_offsets`. Do not edit chart IDs manually unless you understand their meaning. Recent scores may be refreshed from the score database as before. This file is independent of `config.toml` but is not a replacement for score database backups.

## Profile avatar

Edit the `[profile]` section while Quatrill is closed:

```toml
[profile]
avatar = "avatar.png"
```

Relative paths are resolved against the logical Quatrill configuration directory (`$XDG_CONFIG_HOME/quatrill` or `$HOME/.config/quatrill`), even if `config.toml` is a symlink. Absolute paths are used as written. Shell expansion (`~`, `$HOME`) is not performed. PNG, JPEG (`.jpg` / `.jpeg`) and WebP extensions are accepted case-insensitively. Only local regular files are supported.

Omit `avatar` to retain the old imported `profile-avatar.pam` in the existing Quatrill data directory, if present. Use `avatar = ""` to explicitly select the default wordmark, even when an old PAM exists. An invalid explicit path never silently falls back to the old avatar: the wordmark is shown and a one-time warning is emitted when Overview tries to load it. No source image or old PAM is created, modified or removed by avatar loading. The old picker and Change/Reset buttons are removed; all customization uses this field.

The avatar is loaded lazily when Profile Overview is visible. The existing bounded, cancellable FFmpeg artwork decoder preserves aspect ratio and limits dimensions to 1024×1024; the existing centered square crop is used for display. Legacy PAM uses the existing bounded parser. A finished texture is retained in Profile memory as before, while unfinished work is cancelled when Overview is left. Restart to load changes to the configuration or source image. No file watcher or hot reload is introduced.
