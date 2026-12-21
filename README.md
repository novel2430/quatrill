<p align="center">
  <img src="docs/img/logo_with_title_768.png" alt="Quatrill" width="260" />
</p>

<p align="center">
  A lightweight, low-latency 4K rhythm game written in Rust for Linux, macOS, and Windows.
</p>

## Features

- **Read-only Etterna compatibility:** Loads StepMania/Etterna `.sm` and `.ssc` charts directly from existing libraries.
- **Lightweight and low-latency:** Built in Rust for focused 4K gameplay.
- **X11 and Wayland support:** Runs natively across both X11 and Wayland Linux environments.
- **Vim-style navigation:** Supports mouse and standard keys, with Vim-style bindings (`h`/`j`/`k`/`l`, `/`, `?`) enabled by default for keyboard-first browsing.
- **Personal progress tracking:** Records scores and replays locally to track improvement over time.

## Screenshots

<table>
  <tr>
    <td width="50%" align="center">
      <img src="docs/img/library.png" alt="Library" width="100%" /><br/>
      <sub>Library</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/img/play.png" alt="Gameplay" width="100%" /><br/>
      <sub>Gameplay</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center">
      <img src="docs/img/overview.png" alt="Profile" width="100%" /><br/>
      <sub>Profile</sub>
    </td>
    <td width="50%" align="center">
      <img src="docs/img/skill.png" alt="Skill" width="100%" /><br/>
      <sub>Skill</sub>
    </td>
  </tr>
</table>

## Installation

Download the archive for your platform from [GitHub Releases](https://github.com/novel2430/quatrill/releases). Verify it against the release’s `SHA256SUMS` before installing.

### macOS and Windows

- **macOS 13+ (Apple Silicon)** — Extract `Quatrill-<version>-macos-arm64.tar.gz` and run `bin/quatrill` from the extracted folder. The executable is ad-hoc signed and has not been notarized by Apple.
- **Windows (x86_64)** — Extract `Quatrill-<version>-x86_64-windows.zip` and run `quatrill.exe`. The executable is unsigned.

Keep the extracted folder together so Quatrill can find its bundled FFmpeg decoder.

### Linux packages

Debian 13 uses the system FFmpeg package. The x86_64 AppImage includes its own decoder.

```sh
# Debian 13 (amd64)
sudo apt install ./quatrill_<version>-1_amd64.deb

# AppImage (x86_64)
chmod +x Quatrill-<version>-x86_64.AppImage
./Quatrill-<version>-x86_64.AppImage
```

### Build from source

On Debian 13 / Ubuntu 24.04 with Rust installed via [rustup](https://rustup.rs/):

```sh
bash tools/setup-debian.sh
rustup toolchain install
cargo build --release --locked
```

On macOS (Apple Silicon) with Xcode Command Line Tools (`xcode-select --install`), CMake, FFmpeg, and [rustup](https://rustup.rs/):

```sh
brew install cmake ffmpeg
rustup toolchain install
cargo build --release --locked
```

The resulting binary is `target/release/quatrill`. See [Building from Source](docs/Building.md) for full details (including non-Homebrew macOS setups and SDL3 linking options).

## Usage

```sh
# Open the song library (auto-discovers standard Etterna directories if unconfigured)
quatrill

# Scan one or more song directories explicitly
quatrill --songs "$HOME/.local/share/etterna/Songs"

# Play a single chart directly without opening the library
quatrill play /path/to/chart.sm --chart 0
```

Song directories can also be managed in **Settings -> Library** or via `songs_dirs` in `~/.config/quatrill/config.toml`.

- Config and UI state: `~/.config/quatrill/` (`config.toml`, `state.toml`, `themes/`)
- Scores and replays: `~/.local/share/quatrill/`
- Library index cache: `~/.cache/quatrill/`

## Default Controls

**Gameplay:**

- `D`, `F`, `J`, `K` — Four note lanes (rebindable in Settings or `config.toml`)
- `F2` — Retry current chart
- `F3` — Pause / resume (with 3-second countdown)
- `F4` — Toggle performance overlay
- `Esc` — Exit current chart

**Library and menus:**

Mouse and keyboard navigation are both supported. Standard navigation uses Arrow keys, `Tab` / `Shift+Tab`, `Enter`, `Esc`, `Ctrl+F` (search), and `F1` (help). Optional Vim-style bindings (`h`/`j`/`k`/`l`, `/`, `?`) are enabled by default and can be toggled in Settings.

## Documentation

- [Building from Source](docs/Building.md) — Dependencies, Rust toolchain, and SDL3 linking
- [Configuration](docs/Configuration.md) — `config.toml`, `state.toml`, themes, and keybindings
- [CLI Reference](docs/CLI.md) — Commands, options, and developer subcommands
- [Architecture](docs/Architecture.md) — Workspace crates, lifecycle, audio clock, and data flow
- [Testing and Benchmarks](docs/Testing.md) — Validation suites, benchmarks, and diagnostics
- [Packaging](packaging/README.md) — Native builds, package verification and release gates
- [Changelog](CHANGELOG.md) — Unreleased changes and release history
- [Engineering Reports](reports/README.md) — Historical development and validation records

## License

Quatrill's original source code is licensed under [GPL-3.0-only](LICENSE). Third-party components retain their own licenses and notices; see [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES) and [`licenses/`](licenses/).
