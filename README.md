# Quatrill

A lightweight, low-latency 4K rhythm game written in Rust for Linux. Quatrill reads StepMania/Etterna `.sm` and `.ssc` charts and works directly with existing Etterna song libraries without modifying chart files.

<!-- Screenshots: add gameplay and library screenshots under docs/images/ when ready. -->

## Installation

### Linux packages

Prebuilt packages (Debian 13 `amd64` `.deb` and Linux `x86_64` `.AppImage`) can be built locally via Podman or obtained from GitHub Releases once published:

```sh
# Debian 13 (amd64)
sudo apt install ./quatrill_<version>-1_amd64.deb

# AppImage (x86_64)
chmod +x Quatrill-<version>-x86_64.AppImage
./Quatrill-<version>-x86_64.AppImage
```

See [packaging/README.md](packaging/README.md) for package details, runtime requirements, and local Podman builds.

### Build from source

On Debian 13 / Ubuntu 24.04 with Rust installed via [rustup](https://rustup.rs/):

```sh
bash tools/setup-debian.sh
rustup toolchain install
cargo build --release --locked
```

The resulting binary is `target/release/quatrill`. See [docs/Building.md](docs/Building.md) for system dependencies, toolchain setup, and SDL3 linking options.

## Usage

```sh
# Open the song library (auto-discovers standard Etterna directories if unconfigured)
quatrill

# Scan one or more song directories explicitly
quatrill --songs "$HOME/.local/share/etterna/Songs"

# Play a single chart directly without opening the library
quatrill play /path/to/chart.sm --chart 0
```

Song directories can also be managed in **Settings -> Library** or via `songs_dirs` in `~/.config/quatrill/config.toml`. Quatrill treats song folders as read-only and stores its own data under standard XDG directories:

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
- [Linux Packaging](packaging/README.md) — DEB and AppImage packaging and release gates
- [Changelog](CHANGELOG.md) — Unreleased changes and release history
- [Engineering Reports](reports/README.md) — Historical development and validation records

## License

Quatrill's original source code is licensed under [GPL-3.0-only](LICENSE). Third-party components retain their own licenses and notices; see [THIRD_PARTY_NOTICES](THIRD_PARTY_NOTICES) and [`licenses/`](licenses/).
