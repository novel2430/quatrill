# Building Quatrill

Choose the instructions for your machine. Each section builds the game and runs a headless check before opening the song library.

| Platform | Rust host | Default release binary |
| --- | --- | --- |
| [Linux](#linux) (Debian 13 or Ubuntu 24.04) | `x86_64-unknown-linux-gnu` | `target/release/quatrill` |
| [macOS](#macos) (Apple Silicon) | `aarch64-apple-darwin` | `target/release/quatrill` |
| [Windows](#windows) (x86_64) | `x86_64-pc-windows-msvc` | `target\release\quatrill.exe` |

Install [rustup](https://rustup.rs/) and Git. Open a terminal in the repository root, the directory containing `Cargo.toml`. To get the source with Git, run these commands first.

```sh
git clone https://github.com/novel2430/quatrill.git
cd quatrill
```

Keep the hidden `.cargo` directory and the `tests/fixtures` directory if you copy the source. Even a source ZIP needs Git on `PATH` because MinaCalc applies a patch to a temporary copy of its C++ sources during compilation.

Run `rustup toolchain install` from this directory to use the version in [rust-toolchain.toml](../rust-toolchain.toml). Use `--locked` to honor [Cargo.lock](../Cargo.lock). Cargo builds SDL3 from source by default. Quatrill calls FFmpeg as a separate executable for audio, video and images. A prebuilt FFmpeg is sufficient for local development.

## Linux

Install native build tools, X11/Wayland/graphics/audio headers, Clang (for `minacalc-sys` bindings), and FFmpeg:

```sh
bash tools/setup-debian.sh
```

To inspect the exact package list without running `apt`:

```sh
bash tools/setup-debian.sh --print-packages
```

For CJK glyph fallback in song titles, optionally install `fonts-noto-cjk`.

Build and run from a shell at the repository root.

```sh
rustup toolchain install
bash tools/check-env.sh
cargo build --release --locked
./target/release/quatrill --version
./target/release/quatrill dev media-check tests/fixtures/media
./target/release/quatrill
```

## macOS

Use a native Apple Silicon terminal. If the [Xcode Command Line Tools](https://developer.apple.com/documentation/xcode/installing-the-command-line-tools/) are missing, run `xcode-select --install` and finish the installer before continuing. They supply Git, Apple Clang and the macOS SDK.

With [Homebrew](https://brew.sh/), install CMake and FFmpeg. You can also install both independently and put their executables on `PATH`.

```sh
brew install cmake ffmpeg
```

Check that `uname -m` prints `arm64` and the `host` line from Rust reads `aarch64-apple-darwin`.

```sh
uname -m
xcrun --find clang
git --version
cmake --version
ffmpeg -version
rustup toolchain install
rustc -vV
```

Build and run in the same terminal. The deployment target matches the macOS 13 baseline used by the portable archive.

```sh
export MACOSX_DEPLOYMENT_TARGET=13.0
cargo build --release --locked
./target/release/quatrill --version
./target/release/quatrill dev media-check tests/fixtures/media
./target/release/quatrill
```

### macOS troubleshooting

- **The host is x86_64.** Open Terminal without Rosetta and use an ARM64 installation of Rust and your build tools.
- **Missing `sse2neon.h`.** The [vendored header](../vendor/sse2neon/sse2neon.h) is configured by [.cargo/config.toml](../.cargo/config.toml). A pre-existing `CPLUS_INCLUDE_PATH` takes precedence. Run `unset CPLUS_INCLUDE_PATH` in the build shell or add `$PWD/vendor/sse2neon` to the existing list.
- **Unable to find libclang.** Check the active developer directory with `xcode-select -p`. If you use Homebrew LLVM, run `export LIBCLANG_PATH="$(brew --prefix llvm)/lib"` after installing `llvm`.

## Windows

Use an **x64 Developer PowerShell for Visual Studio**. Install these tools first, then open a fresh shell so it picks up their paths.

1. [Microsoft C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with **Desktop development with C++**, the x64 MSVC compiler and a Windows SDK. See [Microsoft's Rust setup guide](https://learn.microsoft.com/en-us/windows/dev-environment/rust/setup).
2. [Git for Windows](https://gitforwindows.org/), [CMake](https://cmake.org/download/) and [64-bit LLVM](https://github.com/llvm/llvm-project/releases) including `libclang.dll`. MinaCalc uses libclang to generate Rust bindings.
3. [rustup](https://rustup.rs/) with the x64 MSVC host and an [FFmpeg Windows build](https://ffmpeg.org/download.html#build-windows). Add the directory containing `ffmpeg.exe` to `PATH`, or use the local executable option below.

From the Quatrill repository root, verify the compiler and Rust host. Expect `x86_64-pc-windows-msvc` in the `host` line.

```powershell
Get-Command cl.exe, link.exe, git.exe, cmake.exe
rustup toolchain install
rustc -vV
```

Use the same static C runtime settings as the Windows CI job. Cargo configures Rust through [.cargo/config.toml](../.cargo/config.toml). The following commands configure CMake for the bundled native build in this PowerShell session. Adjust the LLVM directory if you installed it elsewhere.

```powershell
$env:LIBCLANG_PATH = 'C:\Program Files\LLVM\bin'
Get-Item "$env:LIBCLANG_PATH\libclang.dll"
$env:CMAKE_TOOLCHAIN_FILE = Join-Path $env:TEMP 'quatrill-msvc-static-crt.cmake'
Set-Content -LiteralPath $env:CMAKE_TOOLCHAIN_FILE -Encoding Ascii -Value 'set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded" CACHE STRING "" FORCE)'
cargo build --release --locked
.\target\release\quatrill.exe --version
```

If FFmpeg is outside `PATH`, copy `ffmpeg.exe` and any DLLs required by that build next to `quatrill.exe`, or set `$env:QUATRILL_FFMPEG = 'C:\Tools\ffmpeg\bin\ffmpeg.exe'` to its actual absolute path. Then check media and start the game.

```powershell
.\target\release\quatrill.exe dev media-check tests\fixtures\media
.\target\release\quatrill.exe
```

### Windows troubleshooting

- **Missing `link.exe` or Windows SDK headers.** Check the Visual Studio workload and restart the x64 developer shell. Run `Get-Command link.exe` to confirm the path points to MSVC.
- **Rust reports a GNU host.** Use the MSVC host for this checkout. MSYS2 UCRT64 is only used to compile the private FFmpeg for the Windows release ZIP.
- **Runtime library mismatch (LNK2038).** Make sure the CMake setting above was present before the first build. If you already built SDL3 with another runtime, run `cargo clean -p sdl3-sys --release` to remove its cached release build and repeat the build commands.

## Tests & Diagnostics

Run the workspace test suite with:

```sh
cargo test --workspace --locked
```

A successful `dev media-check` prints the selected decoder and ends with `PASS: Quatrill media-check (20 files)`. It does not open a window or audio device. If decoding fails, check the selected [FFmpeg path](#ffmpeg-resolution-at-runtime) first.

For the native CI checks, install Python 3.12 and run `bash tools/validate.sh --ci` from Bash (Git Bash on Windows). See [Testing](Testing.md) for additional validation modes.

### Auxiliary diagnostic binaries

`quatrill-content` provides headless CLI tools for chart and library inspection:

```sh
cargo build --release --locked -p quatrill-content --bin chartcheck
cargo build --release --locked -p quatrill-content --bin librarycheck
```

## Advanced Options

### SDL3 linking

`quatrill-app` requires **exactly one** SDL3 linking feature (`bundled-sdl` or `system-sdl`; `--all-features` is intentionally rejected at compile time).

- **Default (`bundled-sdl`):** Compiles SDL3 statically into `quatrill`, so no system `libsdl3-dev` or `libSDL3.so` is required at build or run time. On Linux, even with static SDL3, SQLite (`rusqlite` bundled), and MinaCalc (`minacalc-sys`), the binary is not fully static: CPAL, graphics/windowing backends, `glibc`, C++ runtime libraries, and the external `ffmpeg` executable remain system dependencies.
- **Optional on Linux (`system-sdl`):** Links against a system-installed SDL3 library instead:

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

On Windows, use Developer PowerShell.

```powershell
dumpbin /DEPENDENTS .\target\release\quatrill.exe
Get-FileHash .\target\release\quatrill.exe -Algorithm SHA256
```

Default (`bundled-sdl`) builds should have no `libSDL3` dynamic dependency, no unresolved symbols, and no build-directory `RPATH`/`RUNPATH`.

## Building distributable packages

The release profile enables Thin LTO. Avoid `target-cpu=native` for binaries you plan to distribute. For package layouts, private FFmpeg builds and archive validation, see the [packaging guide](../packaging/README.md).
