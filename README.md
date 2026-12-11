# Rhythm — P1-R01 Rendering Foundation

Temporary project name: Rhythm. This is an **uncompiled source delivery**, not an accepted R01 release. It includes the minimum R00 workspace initialization and the R01 render lab; it does not play real charts yet. Audio, CPAL, FFmpeg, timing, scoring and MinaCalc will be implemented in later rounds. No reference repositories are build dependencies.

## 1. Setup (Debian 13 / trixie)

```bash
bash tools/setup-debian.sh
```

If Rust is not installed, use the official installer at https://rustup.rs/ (or your existing rustup installation):

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o /tmp/rhythm-rustup.sh
# Inspect the installer first if desired.
sh /tmp/rhythm-rustup.sh -y --profile minimal
. "$HOME/.cargo/env"
rustup update stable
rustup component add rustfmt clippy
bash tools/check-env.sh
```

The default Cargo feature builds the SDL3 native library from source using the version selected by sdl3-rs; it does not require you to replace Debian's SDL3 installation. This is to avoid older system ABI/version mismatches. The other native packages support X11/Wayland/graphics. To try the system version instead:

```bash
pkg-config --modversion sdl3
cargo build -p rhythm-app --release --no-default-features --features system-sdl
```

Use the bundled default first. System SDL may be too old for the crate; if so, use the default build. The first Cargo invocation needs network access to crates.io and to any source dependencies. No fabricated Cargo.lock is shipped; generate it locally and commit after the first successful resolution. Rust toolchain is stable, not yet pinned to an exact release. Direct SDL and adapter versions are pinned; their transitive versions are not locked until Cargo runs.

## 2. Build and run

```bash
cargo generate-lockfile
cargo build --workspace 2>&1 | tee build.log
cargo test --workspace 2>&1 | tee test.log
cargo run --release -p rhythm-app -- --fps 0
```

Optional after build: `cargo fmt --all`, `cargo clippy --workspace --all-targets`. The supplied source has not been rustfmt'd by a Rust toolchain. If the build fails, send the full first error block and `bash tools/check-env.sh` output; don't change several dependency versions simultaneously.

In the render lab: DFJK triggers four visual lane pulses, F1 toggles UI text input vs game input, Escape quits in game mode. Click the text box in UI mode to test typing, clipboard and IME. The debug window allows changing style, scroll speed, synthetic note density, width, opacity, effects, reverse, animation, VSync and FPS cap. The checkerboard at the top right is a native SDL streaming texture; the debug panel is egui. No judgment or audio is performed. The temporary stage is on the right to leave space for debugging.

## 3. Reference projects (optional, user-managed)

See `references/README.md`. For this round, SDL3-rs, egui-sdl3 and DeadSync are the most relevant. Etterna can be linked from your existing local copy. Do not add reference sources to the workspace.

## 4. Acceptance and measurements

```bash
# VSync only: cap 0 avoids interference from a second limiter.
bash tools/bench.sh auto 0 30 vsync
# Native Wayland (run within a Wayland session)
bash tools/bench.sh wayland 0 30 vsync
# X11; under Wayland this may be XWayland, not a native X11 session.
bash tools/bench.sh x11 0 30 vsync
# Explicit software cap, no vsync
bash tools/bench.sh auto 144 30 no-vsync
# No continuous animation: event-driven UI wakeups
bash tools/bench.sh auto 0 30 idle
```

If a session isn't available, leave that check pending. Test at the actual monitor refresh (144 Hz if supported). Use a real X11 session to claim native X11 validation. For a manual capture with no time limit, run `cargo run --release -p rhythm-app -- --capture benchmark-output/manual`, then exit normally.

The output directory includes frames.csv, inputs.csv, summary.json, capture.txt, environment.txt, run.log and build-environment.txt. Frame interval = time between consecutive frame starts, work = CPU-side time before present, present = time spent in the present call. None of these are GPU completion timestamps or physical input-to-display latency. Input event age = SDL monotonic now minus SDL event timestamp, and is not end-to-end latency. Captures are bounded and dropped rows are counted. For controlled FPS runs leave the animation and rendering settings unchanged; use separate captures for each setting. Idle summaries are not comparable to continuous-animation FPS.

See `reports/P1/R01/report.md` for the test checklist. Package actual results after running:

```bash
tar -czf P1-R01-results.tar.gz benchmark-output reports/P1/R01 build.log test.log Cargo.lock
```

## 5. Architecture

- crates/core: input edges, time-based visual envelope and pure position function; future judgment core.
- crates/app: SDL3 event pump, egui integration, game renderer, capture tools.
- crates/media and crates/content: empty reserved crates, no extra native dependencies.
- docs: the three confirmed design documents, copied without edits.

The egui adapter owns one Canvas; the game draws into the public Painter canvas, then egui paints and one present happens. The only SDL FFI calls in our main module concern VSync, text input, monotonic ticks and explicit texture destruction (adapter uses unsafe_textures). Rendering uses absolute demo time rather than frame increments; this is NOT the authoritative production audio clock.

API references: https://docs.rs/egui-sdl3/0.4.0/egui_sdl3/ ; https://docs.rs/sdl3/0.18.4/sdl3/ ; https://wiki.libsdl.org/SDL3/SDL_SetRenderVSync ; https://wiki.libsdl.org/SDL3/SDL_GetTicksNS .

## P1-R02 Audio Lab

See [R02 test protocol](reports/P1/R02/report.md). Install FFmpeg and CPAL Linux build dependencies, then `cargo run --release -p rhythm-app -- --audio` or `--music /path/song.ogg`. `--buffer 128` is an optional device buffer request. R01 remains available without audio flags.

## P1-R04: real gameplay and scoring

See `reports/P1/R04/report.md` for implementation and initial validation. Use `cargo run --release -p rhythm-app -- --simfile /path/to/chart.sm --chart 0 --buffer 128` for gameplay. DFJK judges notes, F2 retries, F1 switches input mode, Esc quits in game mode. `--rate` fixes rate for an attempt, `--capture DIR` exports judgment/input/score logs on exit. The audio and render labs remain available without a simfile. R04 is source delivery pending compile and local gameplay validation.

## P1-R05: chart difficulty (MinaCalc v527)

See [R05 report](reports/P1/R05/report.md). Install a C++20 compiler, Git, clang and libclang (`sudo apt install build-essential git clang libclang-dev`). Cargo uses exact crates.io releases `minacalc-rs` and `minacalc-sys` 527.1.0. Run `cargo build --workspace` to resolve/update the existing lockfile, then `cargo test --workspace`. Reference repositories are not build dependencies.

```sh
cargo run --release -p rhythm-content --bin chartcheck -- msd /path/to/chart.sm 0 all
cargo run --release -p rhythm-content --bin chartcheck -- msd /path/to/chart.sm 0 1.05
cargo run --release -p rhythm-content --bin chartcheck -- msd-rows /path/to/chart.sm 0
cargo run --release -p rhythm-content --bin chartcheck -- scan-msd /path/to/Songs 50
```

Gameplay shows MSD at its fixed music rate, with an expandable breakdown of eight skillsets. Calculation happens before SDL/audio startup and is not performed in the game loop; errors are displayed as unavailable, not a gameplay blocker. Ratings at standard tenths are calculated once per load, with Etterna-style interpolation/extrapolation for other rates. Persistent library caching and large-scale parity testing are deferred. No hit-feedback, scoring-window or mixing changes in this round.

## P1-R06: Engine integration

```sh
cargo run --release -p rhythm-app -- --simfile "$SM_FILE" --chart 0 --buffer 128
cargo run --release -p rhythm-app -- --simfile "$SM_FILE" --chart 0 --autoplay --xmod 2.0
cargo run --release -p rhythm-app -- --simfile "$SM_FILE" --chart 0 --offset-ms 20
cargo run --release -p rhythm-content --bin chartcheck -- auto "$SM_FILE" 0 1.0
bash tools/phase1-check.sh "$HOME/.local/share/etterna/Songs" 500
```

F3 pauses/resumes; F2 retries. C-Mod remains default; X-Mod uses beat-based RSSP
SCROLLS/SPEEDS. Positive `--offset-ms` advances chart time relative to audio in
real milliseconds. Autoplay is unranked, does not play hit sounds, and exercises
the same judge rather than forcing a score. `--exit-on-complete` is useful with
`--capture DIR` for unattended single-chart integration checks. CPAL tries an
explicit requested buffer first, then larger standard sizes and backend default
on stream creation/start failure; inspect the selected and actual size in logs.
See `reports/P1/R06/report.md` for scope and outstanding validation.
