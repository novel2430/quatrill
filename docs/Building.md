# Building Quatrill

Quatrill's primary packaged target is Linux `x86_64` (tested on Debian 13 and Ubuntu 24.04). Building from source is also supported on macOS Apple Silicon (`aarch64-apple-darwin`), which is validated in CI for workspace compilation and tests (no prebuilt macOS `.app`/`.dmg` packages are published yet). All build commands below assume you are at the repository root.

## Prerequisites

### System dependencies

#### Linux (Debian 13 / Ubuntu 24.04)

Install native build tools, X11/Wayland/graphics/audio headers, Clang (for `minacalc-sys` bindings), and FFmpeg:

```sh
bash tools/setup-debian.sh
```

To inspect the exact package list without running `apt`:

```sh
bash tools/setup-debian.sh --print-packages
```

For CJK glyph fallback in song titles, optionally install `fonts-noto-cjk`.

#### macOS (Apple Silicon)

Install the Xcode Command Line Tools (provides Clang, `libclang`, `make`, and macOS SDKs) and CMake (required to build bundled SDL3 from source):

```sh
xcode-select --install
brew install cmake
```

If you do not use Homebrew, any standard CMake installation on `PATH` works.

For runtime audio, video, artwork, and avatar decoding, install FFmpeg (for example `brew install ffmpeg`) or point `QUATRILL_FFMPEG` to an absolute `ffmpeg` binary path.

`minacalc-sys` requires `sse2neon.h` on ARM64 targets; it is already vendored at [`vendor/sse2neon/sse2neon.h`](../vendor/sse2neon/sse2neon.h) and wired via [`.cargo/config.toml`](../.cargo/config.toml), so no separate `sse2neon` installation or `CPATH` override is needed. Note that if your shell already defines `CPLUS_INCLUDE_PATH`, Cargo will not overwrite it—either unset it or include `vendor/sse2neon`.

### Rust toolchain

Quatrill pins its Rust toolchain in [`rust-toolchain.toml`](../rust-toolchain.toml) (minimal profile with `rustfmt` and `clippy`). Install [rustup](https://rustup.rs/), then set up the pinned toolchain:

```sh
rustup toolchain install
```

On Linux, you can also verify your build environment with:

```sh
bash tools/check-env.sh
```

(`tools/check-env.sh` checks Linux-specific tools such as `pkg-config` and X11/Wayland session variables and is not required for default `bundled-sdl` builds on macOS.)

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
2. On Windows, `ffmpeg.exe` next to `quatrill.exe`.
3. `<prefix>/libexec/quatrill/ffmpeg` relative to an installed `<prefix>/bin/quatrill` (used by AppImage and macOS archives).
4. `ffmpeg` on `PATH` (used by source and DEB builds).

### Inspecting built binaries

For verifying local builds before packaging or distribution:

On Linux:

```sh
readelf -h -l -d -V target/release/quatrill
ldd -r target/release/quatrill
sha256sum target/release/quatrill
```

On macOS:

```sh
otool -L target/release/quatrill
shasum -a 256 target/release/quatrill
```

Default (`bundled-sdl`) builds should have no `libSDL3` dynamic dependency, no unresolved symbols, and no build-directory `RPATH`/`RUNPATH`.

For containerized DEB and AppImage builds, see [packaging/README.md](../packaging/README.md).
