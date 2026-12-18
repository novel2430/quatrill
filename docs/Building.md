# Building Quatrill

Quatrill targets Linux `x86_64` (tested on Debian 13 and Ubuntu 24.04). All build commands below assume you are at the repository root.

## Prerequisites

### System dependencies

Install native build tools, X11/Wayland/graphics/audio headers, Clang (for `minacalc-sys` bindings), and FFmpeg:

```sh
bash tools/setup-debian.sh
```

To inspect the exact package list without running `apt`:

```sh
bash tools/setup-debian.sh --print-packages
```

For CJK glyph fallback in song titles, optionally install `fonts-noto-cjk`.

### Rust toolchain

Quatrill pins its Rust toolchain in [`rust-toolchain.toml`](../rust-toolchain.toml) (`1.100.1`, minimal profile with `rustfmt` and `clippy`). Install [rustup](https://rustup.rs/), then let it install the pinned toolchain:

```sh
rustup toolchain install
bash tools/check-env.sh
```

Use `--locked` with Cargo commands so builds honor the committed [`Cargo.lock`](../Cargo.lock), which pins SDL3 (`3.4.14` via `sdl3 0.18.4`), MinaCalc (`527.1.0`), CPAL (`0.18.2`), and `egui-sdl3` (`0.4.0`).

## Building

### Release build (default: bundled static SDL3)

```sh
cargo build --release --locked
```

Outputs:

- Main application: `target/release/quatrill`
- Workspace crates can also be built and checked together with `cargo build --workspace --locked`.

The release profile enables Thin LTO (`lto = "thin"` in [`Cargo.toml`](../Cargo.toml)). Do not pass `target-cpu=native` when building binaries intended for distribution.

### Auxiliary diagnostic binaries

`quatrill-content` provides headless CLI tools for chart and library inspection:

```sh
cargo build --release --locked -p quatrill-content --bin chartcheck
cargo build --release --locked -p quatrill-content --bin librarycheck
```

### Workspace tests

```sh
cargo test --workspace --locked
```

See [Testing](Testing.md) for the full validation suite (`./tools/validate.sh`).

## SDL3 Linking Options

`quatrill-app` requires **exactly one** SDL3 linking feature (`bundled-sdl` or `system-sdl`; `--all-features` is intentionally rejected at compile time).

### Default: `bundled-sdl`

The default build compiles SDL3 from Cargo-locked sources and links it statically into `quatrill`. No system `libsdl3-dev` or `libSDL3.so` is required at build or run time.

Even with static SDL3, SQLite (`rusqlite` bundled), and MinaCalc (`minacalc-sys`), the resulting binary is not fully static: CPAL, graphics/windowing backends, `glibc`, C++ runtime libraries, and the external `ffmpeg` executable remain system dependencies.

### Optional: `system-sdl`

To link against a system-installed SDL3 library instead:

```sh
bash tools/setup-debian.sh --system-sdl
pkg-config --modversion sdl3
cargo build --release --locked -p quatrill-app --no-default-features --features system-sdl
```

The system SDL3 must match the symbols and behavior expected by `sdl3 0.18.4` and `egui-sdl3 0.4.0`. Always test the linked binary at runtime rather than relying on `pkg-config` alone.

## FFmpeg Resolution at Runtime

Quatrill invokes FFmpeg as an external process for audio, video, artwork, and avatar decoding. It resolves the binary in this order:

1. `QUATRILL_FFMPEG` environment variable (must be an absolute path; errors if invalid, never silently falls back).
2. `<prefix>/libexec/quatrill/ffmpeg` relative to an installed `<prefix>/bin/quatrill` (used by AppImage).
3. `ffmpeg` on `PATH` (used by source and DEB builds).

## Inspecting Built Binaries

For a locally built binary:

```sh
readelf -h -l -d -V target/release/quatrill
ldd -r target/release/quatrill
sha256sum target/release/quatrill
```

Default (`bundled-sdl`) builds should have no `libSDL3` dynamic dependency, no unresolved symbols, and no build-directory `RPATH`/`RUNPATH`.

For containerized DEB and AppImage builds, see [packaging/README.md](../packaging/README.md).
