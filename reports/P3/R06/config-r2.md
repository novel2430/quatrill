# Config-R2 — Avatar Simplification & Integration

Status: implemented, awaiting local Rust and GUI validation.

## Baseline and scope

Latest supplied source archive `quatrill-current(20261216-150002).zip` (Config-R1 baseline b42f0e6c1761142afaa75d117a1083acb6d5ddd9), with the delivered Config-R1 patch applied unchanged. The user confirmed Config-R1. This is an incremental patch, not a replacement of the repository. No dependencies, Cargo.lock changes, game-engine changes or new config schema. No network, hot reload, new picker, or modification of source/legacy images.

## Implementation

- `[profile].avatar` now drives the existing centered square avatar in Profile Overview. Absolute paths are used directly; relative paths resolve from the logical XDG Quatrill config directory (not a symlink target's parent). No shell expansion. PNG/JPG/JPEG/WebP extensions are case-insensitive. Only regular local files are accepted.
- Omitted `avatar` loads the existing `profile-avatar.pam` next to scores.db if present; explicitly empty string selects the default wordmark. Invalid explicit path displays the wordmark and emits one warning Toast plus terminal diagnostic; it never falls back to the old PAM. Missing legacy file is normal; malformed/oversized legacy data is rejected. All avatar loading is read-only, including compatibility with the old PAM.
- Remove Change Avatar / Reset controls, directory enumeration and sorting, file picker modal, picker-specific actions/groups and focus transitions, import/cache-write/reset logic. Keep Overview metric layout, image crop, fallback wordmark, six Profile pages, date filters and regular navigation.
- Reuse `preview::image_cancellable`, its 15-second decoder deadline and 1024x1024 output bounds, and existing `media_job::Job`/`Reaper`. Only pending work is cancelled and retired on leaving Overview; a completed texture remains in retained Profile memory. Reopening Overview after cancellation can retry; a settled success/error does not trigger per-frame decoding or repeated error messages. Explicitly empty config never spawns a worker. No new runtime state owner. No blocking join of a running worker during frame processing. Shutdown reaps retired jobs via the existing media scope.
- `assets/config.example.toml`, `docs/Configuration.md` and validation coverage updated. `validate.sh` media stage additionally runs the ignored real FFmpeg avatar fixture, verifying its test actually executed. No full benchmark or soak requested.

## Tests and evidence

Development container:
- Source archive unpacked and Config-R1 patch applied successfully; R2 is generated against that tree.
- All 23 existing Python tool tests passed (`python3 -B -m unittest discover -s tools/lib -p 'test_*.py' -q`).
- Independently executed the exact FFmpeg PNG fixture generation and existing artwork decoder commands; got a 32x16 PAM with 2048 RGBA payload bytes. This is not execution of the Rust integration test.
- TOML example parsed; all 11 sections remain present; omitted avatar means legacy compatibility.
- Reviewed removed picker references and unchanged crop/picture drawing code; `git diff --check` and actual incremental patch application checked.

Rust tests in `ui::profile::avatar::tests`: existing crop invariant retained; path selection, read-only legacy compatibility/size bounds, invalid path rejection, empty path without worker, cancellation/reaper behavior (six ordinary tests including crop); plus one ignored FFmpeg fixture for actual PNG decode and corrupt-file rejection. Existing distinct Profile navigation ID test adjusted for removed controls. These are not executed in the development container: cargo/rustc are unavailable. Actual release build, Rust tests, texture appearance, and runtime integration still need local verification.

## Local acceptance

Apply the incremental patch after Config-R1, then:

```sh
cargo test --release --locked -p quatrill-app --bin quatrill
cargo test --release --locked -p quatrill-app --bin quatrill configured_image_decodes_without_modifying_source -- --ignored
```

Close the game, set `[profile] avatar = "avatar.png"` in the existing config section and place a PNG in the config directory. Launch normally, open Profile Overview, verify image/crop and absent picker buttons. If desired, restart with `avatar = ""` (wordmark), an invalid path (wordmark + warning), or omitted field (legacy PAM if present). No need to repeat all manual variants if the automated checks pass. Do not upload personal avatar or config/state data.

Remaining limitations: no image/config hot reload; no image file copying; relative path semantics as documented; no special support for concurrently modified local images or filesystem races. Avatar uses existing FFmpeg; missing FFmpeg degrades to wordmark. R3 performance evidence is from earlier binaries; no audio, timing, judgment or frame-pacer implementation changed here, so no new Full/Soak planned. Final RC correctness and subjective checks remain R4-B tasks.
