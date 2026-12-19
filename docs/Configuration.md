# Quatrill Configuration

Quatrill loads settings at startup. Edit `config.toml` with any text editor while Quatrill is closed, then launch it. GUI **Settings** uses the same runtime preferences. There is no hot reload or file watcher.

## Files

The configuration directory is `$XDG_CONFIG_HOME/quatrill` when `XDG_CONFIG_HOME` is an absolute path, otherwise `$HOME/.config/quatrill`.

| File | Purpose |
| --- | --- |
| `config.toml` | User settings (controls, colors, display, global timing) |
| `state.toml` | App-maintained UI state, favorites, layout, and per-song offsets |
| `themes/*.toml` | Custom themes; see `assets/themes/example.toml` |
| `library-ui.toml` | Legacy combined preferences (retained as a migration backup) |

For dotfiles, `config.toml` can be version-controlled cleanly. Back up `state.toml` separately—favorites and per-song offsets are user data, not disposable cache.

## Profile Avatar

Customize the avatar in `[profile]` while Quatrill is closed:

```toml
[profile]
avatar = "avatar.png"
```

- **Path resolution:** Relative paths resolve against the logical Quatrill config directory (`$XDG_CONFIG_HOME/quatrill` or `$HOME/.config/quatrill`), even if `config.toml` is a symlink. Absolute paths are used as written; shell expansion (`~`, `$HOME`) is not performed.
- **Supported files:** Local regular files with PNG, JPEG (`.jpg` / `.jpeg`), or WebP extensions (case-insensitive).
- **Fallback behavior:** Omit `avatar` to retain a legacy imported `profile-avatar.pam` if present. Set `avatar = ""` to force the default wordmark. An invalid explicit path never falls back to the legacy PAM—it shows the wordmark and logs a one-time warning.
- **Loading:** Loaded lazily via the bounded, cancellable FFmpeg decoder (max `1024×1024`, preserving aspect ratio, centered square crop) when Profile Overview is visible. Restart Quatrill after changing the config or image file.

## Configuration Fields

Complete defaults are available in [`assets/config.example.toml`](../assets/config.example.toml). Partial files are valid: omitted sections and fields fall back to defaults. Only recognized fields are accepted; typos and unknown fields are reported as configuration errors.

| Section | Field | Default / meaning |
| --- | --- | --- |
| `appearance` | `theme` | `fog`; built-ins: `linen`, `matcha`, `coast`, `graphite`, `midnight`, `forest`, `dusk`, or `user:NAME` |
| `profile` | `avatar` | Omitted: use legacy imported PAM if present. `""`: default wordmark. Path: local PNG/JPEG/WebP file. |
| `library` | `songs_dirs` | Omitted: cached roots or standard Etterna dirs. `[]`: no active roots. Absolute paths only. |
| `library` | `preview` | `true`; auto-preview selected songs |
| `navigation` | `vim`, `indicator` | `true`, `true` |
| `controls` | `keys` | `["D", "F", "J", "K"]`; four distinct SDL scancode names (no reserved controls) |
| `notefield` | `style` | `block-flat` (see NoteSkins below) |
| `notefield` | `coloring` | `lane` or `beat` |
| `notefield` | `reverse` | `false` |
| `notefield` | `speed` | `550.0` (C-Mod, `150`–`1200`) |
| `notefield` | `xmod`, `x_multiplier` | `false`, `2.0` (`0.25`–`10`) |
| `notefield` | `width`, `opacity` | `0.30` (`0.25`–`0.55`), `0.65` (`0`–`1`) |
| `notefield` | `lane_colors`, `beat_colors` | Four lane colors and five beat colors; see example |
| `hud` | `style`, `animation` | `standard` or `minimal`; animation `true` |
| `feedback` | `visual_intensity`, `dynamic` | `0.65`, `true` |
| `feedback` | `hit_sound`, `hit_volume` | `percussive` or `off`; volume `0.65` |
| `audio` | `music_volume` | `0.75` |
| `display` | `background_video`, `background_brightness` | `true`, `0.20` |
| `display` | `vsync`, `fps_limit` | `false`, `120` (`0` = unlimited, max `1000`) |
| `timing` | `offset_ms`, `visual_offset_ms` | `0.0`, `0.0` (`-500` to `+500` ms) |

### Formatting & fallback rules

- **NoteSkins:** `block-flat`, `block-layered`, `block-outline`, `circle-flat`, `circle-layered`, `circle-outline`, `circle-orbit`, `arrow-flat`, `arrow-layered`, `arrow-outline`, `classic`.
- **Colors:** User-facing RGB colors use `#RRGGBB` (case-insensitive input, serialized as uppercase; no alpha or 3-digit shorthand). Legacy numeric RGB arrays are still accepted and rewritten as HEX on save.
- **Invalid values:** Invalid, duplicate, or reserved lane keys revert to the default four bindings. Missing or invalid theme IDs fall back to the built-in theme without overwriting the configured ID just by opening Appearance.
- **CLI overrides:** Passing `--songs` on launch overrides configured roots for that session only and does not write to `config.toml`. Use **Settings → Library → Apply and refresh** to persist a new root list.

## State File (`state.toml`)

`state.toml` stores `pack`, `root`, `scope`, `favorites`, `recent`, `selected`, `pack_panel_width`, `detail_panel_width`, and `song_offsets`. Avoid editing chart IDs manually unless you know their format. This file is separate from `config.toml` and does not replace backups of the score database.

## Safe Editing & Write Behavior

- **Independent error handling:** `config.toml` and `state.toml` are loaded independently. A syntax, schema, HEX, or read error uses temporary defaults for that file and blocks writes to it until Quatrill restarts with a valid file. The other file remains usable. Errors are logged to the terminal and surfaced as a UI toast.
- **Atomic writes & external edits:** Unchanged files are not rewritten. Saving GUI settings serializes the full known schema (formatting and comments may be regenerated). Writes go through a same-directory temporary file and atomic rename; if an external edit or removal is detected before saving, Quatrill refuses to overwrite it.
- **Symlinks & hard links:** Existing symlinks are preserved (writes target the resolved file). First creation uses a hard link to avoid clobbering a concurrently created file; filesystems without hard-link support may require creating the file manually before GUI saves work.
- **Concurrency:** Simultaneous writers are not supported; edit files while Quatrill is closed for predictable results.

## Legacy Migration (`library-ui.toml`)

On a normal first Library launch, `config.toml` and `state.toml` are created from defaults. If either file is absent while `library-ui.toml` exists, Quatrill migrates only the missing half without modifying `library-ui.toml`, scores, replays, library databases, or avatars.

- An existing new file always takes precedence; malformed new files are never overwritten by the legacy backup.
- If a legacy file fails to parse during migration, missing new halves are protected until it is fixed or moved away.
- Do not copy `library-ui.toml` over current files. To deliberately reset settings without re-migrating, move both `library-ui.toml` and the target file out of the config directory first.
