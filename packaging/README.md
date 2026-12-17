# Linux builds and distribution

## Source build (Linux x86_64)

From the repository root on Debian 13:

```sh
./tools/setup-debian.sh
rustup toolchain install
cargo build --release --locked
```

Rust 1.100.1 is pinned because the previous release candidate used it. It is
not a claim about the minimum Rust version. Cargo.lock pins SDL3 (3.4.14),
MinaCalc v527, and other crate versions. Keep the release profile at Thin LTO
until a measured comparison justifies a change. Do not use `target-cpu=native`
for distributed binaries. Record native compiler and library versions as well.

Default `bundled-sdl` builds SDL3 from source and requests static linking.
SQLite and MinaCalc remain bundled. This is not a fully static Linux binary:
CPAL, system audio/graphics components, glibc and C++ runtime may still need
system libraries. FFmpeg remains an external executable (see runtime layout below).
The Debian setup and CI explicitly include X11 extensions, Wayland decorations
and D-Bus/IBus development headers rather than relying on dependencies pulled
in by libsdl3-dev. Backend support still needs runtime validation.

For an optional system SDL3 build:

```sh
./tools/setup-debian.sh --system-sdl
pkg-config --modversion sdl3
cargo build --release --locked -p quatrill-app --no-default-features --features system-sdl
```

Exactly one SDL linking feature is supported; `--all-features` is not a valid
app build. The system library must provide the symbols and behavior used by
Quatrill and its bindings; older versions are not guaranteed compatible. A
successful pkg-config lookup is not proof of compatibility. Test the actual
linked binary. Switch back to the default with `cargo build --release --locked`.

## Binary audit

For a locally built, trusted binary (do not use ldd on untrusted executables):

```sh
readelf -h -l -d -V target/release/quatrill
ldd -r target/release/quatrill
stat -c '%s bytes' target/release/quatrill
sha256sum target/release/quatrill
```

Default builds must have no SDL3 shared-library dependency, no unresolved
libraries/symbols and no build-directory RPATH/RUNPATH. System builds should
link to a system SDL3 shared library. Record versioned GLIBC, GLIBCXX and CXXABI
requirements; these describe ELF requirements, not the entire runtime support
floor (transitive libraries and dlopen backends also matter). Verify X11 and
Wayland in native sessions, with OpenGL and Vulkan when supported, using the
existing benchmark and normal gameplay. Do not infer GPU backend availability
from the ELF table. Release build, workspace tests and actual device checks
are required before packaging acceptance.

DEB and AppImage packaging are subsequent work. No package compatibility or
minimum supported Linux ABI is claimed until builds on the selected baselines
and runtime tests have been completed.

## Linux runtime layout

Quatrill does not need the source tree or an assets directory to start. Built-in
skins, themes, default configuration and UI drawing are part of the executable.
The example files in `assets/` are documentation, not runtime inputs.

FFmpeg selection is independent of SDL linking and of the current directory:

1. `QUATRILL_FFMPEG`: an absolute executable path, including paths with spaces.
   An empty, relative, missing or broken explicit override is an error; never
   silently substitute a different decoder.
2. For an installed `PREFIX/bin/quatrill`, use
   `PREFIX/libexec/quatrill/ffmpeg` if present (including a broken symlink, which
   reports a launch error). A missing private decoder falls through to PATH.
3. Otherwise invoke `ffmpeg` through the existing PATH.

```sh
QUATRILL_FFMPEG=/usr/bin/ffmpeg quatrill
```

Normal Library startup performs one bounded two-second `-version` check and
shows a warning Toast on failure; configuration, library and score functions
remain available. This check is not a guarantee of codec support. Direct-play
and developer CLI sessions report actual decode errors when they need media;
`--help`, `--version` and headless chart/analytics commands do not probe FFmpeg.
All audio, video, artwork and avatar decoding share the same selection policy.
Source and DEB use system FFmpeg; AppImage will supply the private decoder.
No FFmpeg payload is included yet. Installed private FFmpeg binaries must be
trusted, executable, and shipped with their required libraries and notices.
The process supervisor expects a direct decoder executable, not a shell
wrapper that leaves descendant processes holding its media pipes open.

Configuration and state remain under `XDG_CONFIG_HOME/quatrill` (default
`~/.config/quatrill`), scores/replays under `XDG_DATA_HOME/quatrill` (default
`~/.local/share/quatrill`), and the library database under
`XDG_CACHE_HOME/quatrill` (default `~/.cache/quatrill`). Empty/relative XDG
values are ignored; HOME must be absolute when used as a fallback. No data
migration, portable mode or new settings are introduced. Explicit CLI paths
still follow the documented CLI rules. Fontconfig and installed fonts remain
system-provided with egui's bundled fallback; full CJK coverage requires suitable
system fonts.

`linux/quatrill.desktop` is the shared desktop entry for DEB and AppImage.
The `quatrill` icon is a named resource to be supplied in the identity round;
there is no new icon payload or file association in this round.

For an isolated, relocated runtime check after a locked release build:

```sh
root=$(mktemp -d)
mkdir -p "$root/usr/bin" "$root/config" "$root/data" "$root/cache" "$root/state" "$root/Songs"
install -m 755 target/release/quatrill "$root/usr/bin/quatrill"
# Run from outside the repository; choose an explicit empty Songs root.
(cd /tmp && env -u QUATRILL_FFMPEG \
    XDG_CONFIG_HOME="$root/config" XDG_DATA_HOME="$root/data" \
    XDG_CACHE_HOME="$root/cache" XDG_STATE_HOME="$root/state" \
    "$root/usr/bin/quatrill" --songs "$root/Songs")
```

For media playback, substitute a real Songs root (read-only use) and repeat with
an explicit FFmpeg override, then with a private decoder in `usr/libexec/quatrill`.
A broken absolute override must show a warning without falling back. Keep all
XDG directories isolated and close the application before removing the temporary
workspace. Do not add these local artifacts to Git.
