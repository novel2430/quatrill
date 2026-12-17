# Quatrill

**Four keys. One flow.**

A lightweight, low-latency 4K rhythm game written in Rust, focused on precise timing, responsive hit feedback, and keyboard-first interaction. Linux first; reads Etterna-compatible SM/SSC charts.

**Status:** Phase 3 R06 accepted and closed; ready for R07 — Linux Packaging & Release. The release-candidate source passed the required automated regression gate, X11/Wayland runtime captures and operator-reported core gameplay on both backends. See [final acceptance and known limitations](reports/v1.0.0/phase03/release-candidate-validation.md), [application lifecycle report](reports/v1.0.0/phase03/application-lifecycle-refactoring.md), [component consolidation report](reports/v1.0.0/phase03/component-and-domain-consolidation.md) and [validation coverage](docs/Validation_Coverage.md). Long-duration performance evidence is historical; full independent Etterna parity, repository/licensing work and distribution-package acceptance remain outstanding. Reference repositories are not build dependencies.

Quick start (after setup):

```bash
cargo run --release -p quatrill-app -- play /path/to/chart.sm --chart 0 --buffer 128
```

Executable: `target/release/quatrill`. Headless diagnostic: `target/release/chartcheck`.
Default XDG paths: `~/.config/quatrill/`, `~/.local/share/quatrill/`, `~/.cache/quatrill/` (preferences, scores and library cache). User settings live in `config.toml`; favorites, per-song offsets and browsing state live in `state.toml`. See [Configuration](docs/Configuration.md) and [the example](assets/config.example.toml). Existing `library-ui.toml` files migrate automatically and are retained as backups.

## Verification and maintenance

```bash
./tools/validate.sh --quick            # tests + release build + CLI + format
./tools/validate.sh --full --songs "$HOME/.local/share/etterna/Songs" # release regression
./tools/validate.sh --case media       # targeted FFmpeg fixtures
./tools/benchmark.sh --quick           # automated short performance measurements
./tools/benchmark.sh --full            # comprehensive benchmark (unattended)
./tools/benchmark.sh --soak            # 30-minute continuous audio (unattended)
```

See [CLI reference](docs/CLI.md) for the supported commands and migration from old flags.
See [Testing and benchmark tools](docs/Testing.md) and [developer tooling report](reports/v1.0.0/phase03/developer-tooling-and-regression.md) for targeted tests, real-library checks, reference oracles, and specialized diagnostics. Performance capture is not a substitute for correctness or manual UI acceptance. The remaining phase-numbered sections and [versioned reports](reports/README.md) record historical development context.

## P2-R01 — Local library (headless)

The library uses rusqlite (bundled SQLite) and sha2. Use the committed lockfile:

```bash
cargo check -p quatrill-content --all-targets --locked
cargo test -p quatrill-content --locked
cargo build --release -p quatrill-content --bin librarycheck --locked
SONGS="$HOME/.local/share/etterna/Songs"
target/release/librarycheck scan "$SONGS"
target/release/librarycheck scan             # warm refresh, saved roots
target/release/librarycheck list 1.0
target/release/librarycheck errors
```

Use `librarycheck --db /tmp/quatrill-test/library.db scan "$SONGS"` for an isolated
cache. Explicit roots replace the previous root set. Scan accepts multiple roots.
The default cache is `$XDG_CACHE_HOME/quatrill/library.db` or
`~/.cache/quatrill/library.db`. Source songs are never written by the scanner.

```bash
./tools/validate.sh --case library --songs "$SONGS"
```

Results land in `benchmark-output/library-check-*/`. See `reports/v1.0.0/phase02/local-library.md` for
implementation decisions and acceptance limits. UI direction is recorded in
`docs/UI_Design_v0.1.md`; the Phase 01 gameplay and CLI remain available.

## 1. Setup (Debian 13 / trixie)

```bash
bash tools/setup-debian.sh
```

If Rust is not installed, use the official installer at https://rustup.rs/ (or your existing rustup installation):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/quatrill-rustup.sh
# Inspect the installer first if desired.
sh /tmp/quatrill-rustup.sh -y --profile minimal
. "$HOME/.cargo/env"
rustup update stable
rustup component add rustfmt clippy
bash tools/check-env.sh
```

The default Cargo feature builds the SDL3 native library from source using the version selected by sdl3-rs; it does not require you to replace Debian's SDL3 installation. This is to avoid older system ABI/version mismatches. The other native packages support X11/Wayland/graphics. To try the system version instead:

```bash
pkg-config --modversion sdl3
cargo build -p quatrill-app --release --no-default-features --features system-sdl
```

Use the bundled default first. System SDL may be too old for the crate; if so, use the default build. The first Cargo invocation needs network access to crates.io and to any source dependencies. The committed Cargo.lock locks transitive dependencies; use `--locked` for reproducible builds. Rust toolchain is stable, not yet pinned to an exact release.

## 2. Build and run

```bash
cargo build --workspace --locked 2>&1 | tee build.log
cargo test --workspace --locked 2>&1 | tee test.log
cargo run --release --locked -p quatrill-app
```

Optional after build: `./tools/validate.sh --case format`, `cargo clippy --workspace --all-targets`. If the build fails, send the full first error block and `bash tools/check-env.sh` output; don't change several dependency versions simultaneously.

In the render lab: DFJK triggers four visual lane pulses, F1 toggles UI text input vs game input, Escape quits in game mode. Click the text box in UI mode to test typing, clipboard and IME. The debug window allows changing style, scroll speed, synthetic note density, width, opacity, effects, reverse, animation, VSync and FPS cap. The checkerboard at the top right is a native SDL streaming texture; the debug panel is egui. Without audio or simfile flags, this diagnostic mode performs no judgment or audio. The temporary stage is on the right to leave space for debugging.

## 3. Reference projects (optional, user-managed)

See `references/README.md`. SDL3-rs, egui-sdl3, DeadSync, Etterna, RSSP, CPAL and MinaCalc are useful references. Etterna can be linked from your existing local copy. Do not add reference sources to the workspace.

## 4. Acceptance and measurements

```bash
# VSync only: cap 0 avoids interference from a second limiter.
./tools/benchmark.sh --case renderer --fps 0 --seconds 30 --vsync
# Native Wayland (run within a Wayland session)
SDL_VIDEO_DRIVER=wayland ./tools/benchmark.sh --case renderer --fps 0 --seconds 30 --vsync
# X11; under Wayland this may be XWayland, not a native X11 session.
SDL_VIDEO_DRIVER=x11 ./tools/benchmark.sh --case renderer --fps 0 --seconds 30 --vsync
# Explicit software cap, no vsync
./tools/benchmark.sh --case renderer --fps 144 --seconds 30 --no-vsync
# No continuous animation: event-driven UI wakeups
./tools/benchmark.sh --case idle
```

If a session isn't available, leave that check pending. Test at the actual monitor refresh (144 Hz if supported). Use a real X11 session to claim native X11 validation. For a manual capture with no time limit, run `cargo run --release -p quatrill-app -- dev capture renderer --output benchmark-output/manual`, then exit normally.

The benchmark output includes per-case raw frames.csv, inputs.csv, summary.json, capture.txt, environment.txt and command logs, with run-level reports and results.tar.gz. Frame interval = time between consecutive frame starts, work = CPU-side time before present, present = time spent in the present call. None of these are GPU completion timestamps or physical input-to-display latency. Input event age = SDL monotonic now minus SDL event timestamp, and is not end-to-end latency. Captures are bounded and dropped rows are counted. For controlled FPS runs leave the animation and rendering settings unchanged; use separate captures for each setting. Idle summaries are not comparable to continuous-animation FPS.

See `reports/v1.0.0/phase01/foundation-and-rendering.md` for historical context and [Testing](docs/Testing.md) for current checks. Package actual results after running:

```bash
tar -czf P1-R01-results.tar.gz benchmark-output reports/v1.0.0/phase01/foundation-and-rendering.md build.log test.log Cargo.lock
```

## 5. Architecture

- `quatrill-core` (`crates/core`): native chart, input, deterministic judgment, Wife3 and autoplay.
- `quatrill-content` (`crates/content`): RSSP adapter, timing, MinaCalc and chartcheck.
- `quatrill-media` (`crates/media`): CPAL audio clock, mixer and FFmpeg process decoding.
- `quatrill-app` (`crates/app`): SDL3 event pump, egui, rendering, gameplay and capture tools.
- `docs`: confirmed feature scope, technical stack and roadmap.

The egui adapter owns one Canvas; the game draws into the public Painter canvas, then egui paints and one present happens. The only SDL FFI calls in our main module concern VSync, text input, monotonic ticks and explicit texture destruction (adapter uses unsafe_textures). The standalone render lab uses absolute demo time; real gameplay uses the CPAL-backed audio clock rather than frame increments.

API references: https://docs.rs/egui-sdl3/0.4.0/egui_sdl3/ ; https://docs.rs/sdl3/0.18.4/sdl3/ ; https://wiki.libsdl.org/SDL3/SDL_SetRenderVSync ; https://wiki.libsdl.org/SDL3/SDL_GetTicksNS .

## P1-R02 Audio Lab

See [audio foundation report](reports/v1.0.0/phase01/audio-foundation.md). Install FFmpeg and CPAL Linux build dependencies, then `cargo run --release -p quatrill-app -- dev lab --audio` or `quatrill dev lab --music /path/song.ogg`. `--buffer 128` is an optional device buffer request. R01 remains available without audio flags.

## P1-R04: real gameplay and scoring

See `reports/v1.0.0/phase01/judgment-and-engine-integration.md` for implementation and initial validation. Use `cargo run --release -p quatrill-app -- play /path/to/chart.sm --chart 0 --buffer 128` for gameplay. DFJK judges notes, F2 retries, F1 switches input mode, Esc quits in game mode. `--rate` fixes rate for an attempt, `dev capture gameplay FILE --output DIR` exports judgment/input/score logs on exit. The audio and render labs remain available without a simfile. R04 was compiled and a complete manual gameplay session was validated locally; full parity is pending.

## P1-R05: chart difficulty (MinaCalc v527)

See [MinaCalc integration report](reports/v1.0.0/phase01/minacalc-integration.md). Install a C++20 compiler, Git, clang and libclang (`sudo apt install build-essential git clang libclang-dev`). Cargo uses exact crates.io releases `minacalc-rs` and `minacalc-sys` 527.1.0. Run `cargo build --workspace --locked`, then `cargo test --workspace --locked`. Reference repositories are not build dependencies.

```sh
cargo run --release -p quatrill-content --bin chartcheck -- msd /path/to/chart.sm 0 all
cargo run --release -p quatrill-content --bin chartcheck -- msd /path/to/chart.sm 0 1.05
cargo run --release -p quatrill-content --bin chartcheck -- msd-rows /path/to/chart.sm 0
cargo run --release -p quatrill-content --bin chartcheck -- scan-msd /path/to/Songs 50
```

Gameplay shows MSD at its fixed music rate, with an expandable breakdown of eight skillsets. Calculation happens before SDL/audio startup and is not performed in the game loop; errors are displayed as unavailable, not a gameplay blocker. Ratings at standard tenths are calculated once per load, with Etterna-style interpolation/extrapolation for other rates. Persistent library caching and large-scale parity testing are deferred. No hit-feedback, scoring-window or mixing changes in this round.

## P1-R06: Engine integration

```sh
cargo run --release -p quatrill-app -- play "$SM_FILE" --chart 0 --buffer 128
cargo run --release -p quatrill-app -- play "$SM_FILE" --chart 0 --autoplay --xmod 2.0
cargo run --release -p quatrill-app -- play "$SM_FILE" --chart 0 --offset-ms 20
cargo run --release -p quatrill-content --bin chartcheck -- auto "$SM_FILE" 0 1.0
./tools/validate.sh --case charts --songs "$HOME/.local/share/etterna/Songs" --max-files 500
```

F3 pauses/resumes; F2 retries. C-Mod remains default; X-Mod uses beat-based RSSP
SCROLLS/SPEEDS. Positive `--offset-ms` advances chart time relative to audio in
real milliseconds. Autoplay is unranked, does not play hit sounds, and exercises
the same judge rather than forcing a score. `--exit-on-complete` is useful with
`dev capture gameplay FILE --output DIR` for unattended single-chart integration checks. CPAL tries an
explicit requested buffer first, then larger standard sizes and backend default
on stream creation/start failure; inspect the selected and actual size in logs.
See `reports/v1.0.0/phase01/judgment-and-engine-integration.md` for scope and outstanding validation.

## P2-R02 — Library UI and QDS

Default `quatrill` opens the Library. `dev lab` opens the original synthetic renderer;
`play FILE` and `dev capture` run directly. Start with:

```sh
cargo run --release -p quatrill-app -- --songs "$HOME/Games/etterna/Songs"
```

The previous Library database is reused; `--songs` is repeatable and `--library-db`
selects a different cache. Roots can also be configured in Settings. Current keyboard
navigation is documented in the P3-R04 section below.
Settings offers eight square-geometry QDS themes and user TOML themes, with live switching.
Copy `assets/themes/example.toml` into `${XDG_CONFIG_HOME:-$HOME/.config}/quatrill/themes/`
and reload themes. For Japanese/Chinese glyph fallback on Debian, optionally install
`fonts-noto-cjk`. Preview and artwork use installed FFmpeg. Preferences are separate from
original simfiles and the cache. See `reports/v1.0.0/phase02/library-ui-and-media-preview.md` for limitations and acceptance.

```sh
./tools/validate.sh --quick
./tools/validate.sh --case media
```

## P2-R03 — Gameplay Presentation & Control

Normal Library play and direct `play FILE` now use a centered NoteField and
Standard/Minimal HUD. Library Settings exposes note shape, lane/beat colors,
width, opacity, reverse and four SDL scancode bindings. Settings persist in
`config.toml` (formerly `library-ui.toml`); C-Mod/X-Mod, rate and autoplay are chosen before launching.
F3 pauses/resumes with a three-second cancellable countdown; F2 retries, Esc
exits. Focus loss pauses. Held keys are cleared on pause; re-grip after resume.
No Fail remains the sole mode, and autoplay is unranked. The full results screen,
background media and formal hit-feedback system are later rounds.

Use `dev lab --simfile FILE` to retain the diagnostic windows and F1
input-mode switch. `--output DIR` records timing/score logs for `dev lab` or `dev capture`.
See `reports/v1.0.0/phase02/gameplay-presentation-and-feedback.md` for historical scope and validation limits.

## P2-R09 — Frame stability (local acceptance pending)

During gameplay press **F4** to toggle the read-only performance overlay (off by
default). If F4 is already a lane key, the first unused key in F4–F8 is shown in
Settings and the HUD. F3 pauses, F2 retries. The overlay includes application FPS,
frame interval P95/P99/max, recent history, long-frame count, work/Present times,
SDL display refresh and renderer VSync state. It does not measure display scanout.

Settings → Audio / timing / display offers VSync, Fixed FPS and Unlimited.
Fixed 120 FPS is now the default after local acceptance. Existing saved
presentation settings are retained. Explicit FPS caps use absolute-deadline
pacing. Use `--vsync --fps 0` to benchmark uncapped VSync. See
`reports/v1.0.0/phase02/frame-pacing-and-diagnostics.md` and the targeted pacing cases in [Testing](docs/Testing.md).


## P3-R04 — Navigation and Vim keymap

The mouse remains supported. Keyboard navigation uses a single logical cursor within
an explicitly declared group; the Standard and optional Vim keymaps share that cursor.
Use Settings → Keyboard Navigation to enable/disable Vim and the mode indicator.

| Action | Standard | Vim |
| --- | --- | --- |
| Move in current group | Arrows | h/j/k/l |
| Cycle groups | Tab / Shift+Tab | same |
| First / last target | Home / End | gg / G |
| Half page (lists / Results body) | PageUp / PageDown | Ctrl+u / Ctrl+d |
| Activate / confirm | Enter | same |
| Cancel edit / back | Escape | same |
| Search (Library / Scores) | Ctrl+f | / |
| Help | F1 | ? |

Left/right stay in the current declared row; up/down go to the first enabled
item in the adjacent nonempty row. Score tables preserve the action column.
Lists are virtualized and reveal the selected row. Group and page focus are
remembered. Library Songs preserves left/right difficulty switching.
Confirm a pack to enter Songs; confirm a song to focus Play; confirm Play to start.
Search updates live, and Enter focuses the first result (or stays at Search if
empty). Escape leaves the search text intact. In Library, a nonblank search
matches all packs and Songs roots without changing the browsing selection;
Favorites and Recently played search only their own charts. Search rows show
pack names (hover for the root path). Clear the query to resume the selected
pack or collection. MSD/rate and sort still apply. Vim f/r toggle favorite / choose a
random song; +/− adjust music rate. Keyboard editing suppresses normal navigation.

In active gameplay and running calibration, lane input is exclusive. F2/F3 retain
retry/pause/resume in the gameplay session, except when a Replay editor or modal
owns input. Replay arrows navigate the dock; select the −5s/+5s buttons to seek,
or edit the timeline with Enter, left/right and Enter/Escape to commit/cancel.
Space toggles replay playback in Normal. F1/? help is a menu function, not a
new gameplay shortcut.

```sh
./tools/validate.sh --quick --output /tmp/quatrill-check
cargo test --locked -p quatrill-app ui::navigation
```

See the [keyboard navigation report](reports/v1.0.0/phase03/keyboard-navigation.md).
