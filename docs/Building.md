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

Quatrill pins its Rust toolchain in [`rust-toolchain.toml`](../rust-toolchain.toml) (minimal profile with `rustfmt` and `clippy`). Install [rustup](https://rustup.rs/), then set up the pinned toolchain and verify your environment:

```sh
rustup toolchain install
bash tools/check-env.sh
```

Always pass `--locked` to Cargo so builds honor [`Cargo.lock`](../Cargo.lock), which pins SDL3, MinaCalc, CPAL, and `egui-sdl3`.

## Quick Build (Release)

The default release build compiles SDL3 from Cargo-locked sources and links it statically into the binary:

```sh
cargo build --release --locked
```

The main application binary is written to `target/release/quatrill`. To build and check all workspace crates together, run `cargo build --workspace --locked`.

The release profile enables Thin LTO (`lto = "thin"` in [`Cargo.toml`](../Cargo.toml)). Avoid setting `target-cpu=native` when building binaries intended for distribution.

## Tests & Diagnostics

Run the workspace test suite with:

```sh
cargo test --workspace --locked
```

See [Testing](Testing.md) for the full validation suite (`./tools/validate.sh`).

### Auxiliary diagnostic binaries

`quatrill-content` provides headless CLI tools for chart and library inspection:

```sh
cargo build --release --locked -p quatrill-content --bin chartcheck
cargo build --release --locked -p quatrill-content --bin librarycheck
```

## Advanced Options

### SDL3 linking

`quatrill-app` requires **exactly one** SDL3 linking feature (`bundled-sdl` or `system-sdl`; `--all-features` is intentionally rejected at compile time).

- **Default (`bundled-sdl`):** Compiles SDL3 statically into `quatrill`, so no system `libsdl3-dev` or `libSDL3.so` is required at build or run time. Even with static SDL3, SQLite (`rusqlite` bundled), and MinaCalc (`minacalc-sys`), the binary is not fully static: CPAL, graphics/windowing backends, `glibc`, C++ runtime libraries, and the external `ffmpeg` executable remain system dependencies.
- **Optional (`system-sdl`):** Links against a system-installed SDL3 library instead:

```sh
bash tools/setup-debian.sh --system-sdl
pkg-config --modversion sdl3
cargo build --release --locked -p quatrill-app --no-default-features --features system-sdl
```

The system SDL3 must match the symbols and behavior expected by the pinned `sdl3` and `egui-sdl3` crates in `Cargo.lock`. Verify the linked binary at runtime rather than relying on `pkg-config` alone.

### FFmpeg resolution at runtime

Quatrill invokes FFmpeg as an external process for audio, video, artwork, and avatar decoding, resolving the binary in this order:

1. `QUATRILL_FFMPEG` environment variable (must be an absolute path; errors if invalid, never silently falls back).
2. `<prefix>/libexec/quatrill/ffmpeg` relative to an installed `<prefix>/bin/quatrill` (used by AppImage).
3. `ffmpeg` on `PATH` (used by source and DEB builds).

### Inspecting built binaries

For verifying local builds before packaging or distribution:

```sh
readelf -h -l -d -V target/release/quatrill
ldd -r target/release/quatrill
sha256sum target/release/quatrill
```

Default (`bundled-sdl`) builds should have no `libSDL3` dynamic dependency, no unresolved symbols, and no build-directory `RPATH`/`RUNPATH`.

For containerized DEB and AppImage builds, see [packaging/README.md](../packaging/README.md).
