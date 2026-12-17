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

The DEB builder below targets Debian 13 amd64. AppImage remains subsequent
work. No broader package compatibility or minimum supported Linux ABI is
claimed until target builds and runtime tests have been completed.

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

## Debian 13 amd64 package

On the host, install and configure rootless Podman (plus Git and tar), then:

```sh
./packaging/build.sh deb
```

The builder reads the current workspace version from `Cargo.toml` and uses
Debian revision `1` by default. `QUATRILL_DEB_REVISION=2` can build another
revision without changing the Cargo version. Maintainer metadata uses the
configured Git `user.name` and `user.email` unless explicitly overridden:

```sh
QUATRILL_MAINTAINER='Your Name <your-email@example.org>' ./packaging/build.sh deb
```

Use a real, publication-appropriate name and email; these are embedded in
public DEB metadata. No address is invented. The example is a placeholder.
The source snapshot includes selected tracked and nonignored untracked
working-tree files (including uncommitted packaging edits), not host `target/`,
HOME, Songs or local score databases. Review the recorded source status before
publishing; only a known clean release commit should be distributed.

The Debian 13 builder image installs the same native package list used by
`tools/setup-debian.sh` and CI, plus Debian packaging tools. It installs the
pinned Rust toolchain, compiles the default static SDL3 release binary into a
fresh container-local target directory, strips a copy and checks ELF linkage.
Only the image layers are cached at present; Cargo target/registry caches are
not shared between runs or with the host. The image tag and apt inputs are
mutable during development; image IDs, installed package versions, source
file hashes and toolchain details are recorded, not a reproducibility claim.

`dpkg-shlibdeps` derives versioned ELF dependencies. FFmpeg and SDL3's
non-ELF (dlopen) graphics/window/audio dependencies are declared explicitly;
fontconfig, Noto fonts and GTK window decorations are recommended. The actual
window system, GPU driver/ICD and audio server are provided by the user system.
No `-dev` packages, private FFmpeg, SDL3 shared library or maintenance scripts
are installed by Quatrill. The icon name is reserved for R07-R3; the current
package intentionally has no Quatrill icon payload.

A separate fresh Debian 13 container installs a synthetic older revision and
upgrades to the new candidate through APT with `--no-install-recommends`.
It verifies ELF linkage, version/help, chart listing, system FFmpeg and
remove/purge with isolated user-data sentinels. This tests package upgrade
mechanics, not an older application's database migration or real GPU/audio
runtime. The package is moved to `dist/` only after the gate passes.

```sh
sudo apt install ./dist/quatrill_0.0.1-1_amd64.deb
quatrill
sudo apt remove quatrill
```

Per-run build evidence (including failures) is under `dist/deb-build.*`:
image identities, source hashes, native package versions, ELF and dependency
reports, package manifest, SHA256 and build/install logs. A failed run does
not replace a previously accepted DEB. No automatic host installation occurs.
The test package is not an official release: final source/notice compliance,
immutable build inputs, desktop icon and real Linux runtime validation remain
release gates. Only the repository's existing license and notice evidence is
included at this stage; it is not a final binary SBOM or corresponding-source
bundle. Do not distribute the test DEB publicly before those gates pass.
