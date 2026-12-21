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

The DEB builder targets Debian 13 amd64; AppImage targets Ubuntu 24.04
(x86_64). No broader compatibility or minimum supported Linux ABI is claimed
until target builds and runtime tests have been completed.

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
Source and DEB use system FFmpeg; AppImage supplies the private decoder.
Installed private FFmpeg binaries must be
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

`linux/quatrill.desktop` is the shared desktop entry for DEB and AppImage, and
`linux/icons/{48x48,128x128,256x256,512x512}/quatrill.png` provides the shared
hicolor application icons (AppImage also links `.DirIcon` to the 256x256 PNG).
No file association is added.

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
are installed by Quatrill. Desktop icons are installed under
`/usr/share/icons/hicolor/{48x48,128x128,256x256,512x512}/apps/quatrill.png`.

A separate fresh Debian 13 container installs a synthetic older revision and
upgrades to the new candidate through APT with `--no-install-recommends`.
It verifies ELF linkage, version/help, chart listing, system FFmpeg and
remove/purge with isolated user-data sentinels. This tests package upgrade
mechanics, not an older application's database migration or real GPU/audio
runtime. The package is moved to `dist/` only after the gate passes.

```sh
sudo apt install ./dist/quatrill_<version>-1_amd64.deb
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

## AppImage (Linux x86_64)

Use the same rootless Podman setup as DEB. No host compiler, FFmpeg build
packages, FUSE device or privileged container is needed for packaging:

```sh
./packaging/build.sh appimage
# Both independently tested targets, in order:
./packaging/build.sh all
```

If the official APT endpoints are unreachable, optionally select mirrors:

```sh
export QUATRILL_UBUNTU_MIRROR=http://mirrors.tuna.tsinghua.edu.cn/ubuntu/
export QUATRILL_DEBIAN_MIRROR=http://mirrors.tuna.tsinghua.edu.cn/debian/
./packaging/build.sh appimage
# The Debian setting also applies to the DEB builder and install test:
./packaging/build.sh deb
```

Each setting applies only to its distribution, including the fresh runtime
test containers. Ubuntu uses the same mirror for archive and security.
The Debian mirror URL must end in `/debian` (optional trailing slash); the
security URI is derived from its sibling `/debian-security` on the same
host. Select a mirror that serves both repositories. APT connects directly
to the selected mirror; existing proxy variables and Podman network settings
are unchanged for Rust, Cargo, FFmpeg and appimagetool downloads. Unset or
empty settings retain official sources and existing proxy behavior. APT
signature verification and strict update checks remain enabled. Mirrors can
lag security updates; prefer official sources for release builds when
reachable. HTTP mirrors work before CA certificates are installed; HTTPS
mirrors require trusted CA certificates already available in the base image.

The output is `dist/Quatrill-<Cargo version>-x86_64.AppImage`, executable,
only promoted after both Ubuntu 24.04 and Debian 13 tests succeed. `all`
builds the targets sequentially and is not an atomic multi-package release.
DEB-specific maintainer/revision settings do not affect AppImage. Keep
source files unchanged during the build; each target captures its own snapshot.
The Ubuntu 24.04 builder reuses the native package list and Rust toolchain,
with independent Cargo target and cached image layers for FFmpeg.

`appimage/sources.lock` records the pinned source tarball and release asset
URLs with SHA256 digests, including FFmpeg 9.1, appimagetool 1.9.1 and the
Type-2 runtime 20251108. All three downloads must match before use. The
FFmpeg hash is cross-checked against the Termux and Flathub Kdenlive manifests;
the tool/runtime hashes are from the upstream expanded release asset lists.
Build FFmpeg from unmodified official source with its own libraries linked
statically and a dynamically linked system libc, disable external library
autodetection, explicitly enable system zlib (PNG), disable network, GPL,
nonfree and version3 components, and omit ffplay/ffprobe. Native codecs and
filters are not individually trimmed. No network protocols are needed by
Quatrill's local media playback. This is a candidate build policy, not an
assertion that all possible codecs or containers are supported.

The builder reads the versioned synthetic inputs from `tests/fixtures/media`,
runs the existing ignored media tests with the newly compiled private FFmpeg,
and validates 20 audio/video/image fixtures, including legacy MP3-in-WAV
with a leading ID3v2.3 tag and misleading .mp3 extension. Tagged WAV pairs
must decode to identical PCM as their untagged originals. FFmpeg 9.1 is
pinned to address the legacy WAV parsing regression observed with 8.1.3
(upstream commit 6bae3bd38558363542fca509cb7677d727f2beb9). Only the new private executable
is shipped, at `usr/libexec/quatrill/ffmpeg`. The upstream appimagetool is
executed in extract-and-run mode with an explicit runtime file; the packer
itself is not included in the output.

This first candidate intentionally leaves system libraries on the host rather
than copying the builder's `ldd` closure. The baseline is a Linux desktop with
compatible glibc (2.39 or newer), libstdc++, libgcc, zlib, ALSA and PipeWire
client libraries, system window/graphics/audio stacks and drivers; fontconfig
and suitable fonts are recommended. In particular this is not a self-contained
bare-container image, and installations without PipeWire client libraries may
require those libraries even when using ALSA. Do not copy system GPU drivers,
PipeWire plugins or libc into the AppDir. If ABI/linkage tests demonstrate a
need for private libraries, review each library and its dependency closure
before adopting a relative RUNPATH. No global LD_LIBRARY_PATH or PATH injection
is used. FUSE support is needed for conventional mounting; extract-and-run is
available as an alternative. For example:

```sh
chmod +x dist/Quatrill-<version>-x86_64.AppImage
./dist/Quatrill-<version>-x86_64.AppImage
APPIMAGE_EXTRACT_AND_RUN=1 ./dist/Quatrill-<version>-x86_64.AppImage
QUATRILL_FFMPEG=/usr/bin/ffmpeg ./dist/Quatrill-<version>-x86_64.AppImage
```

Fresh Ubuntu 24.04 and Debian 13 containers install only direct runtime
libraries and binutils for auditing. They assert no system FFmpeg or compiler,
check extracted ELF linkage, run CLI as nobody from a different working
folder with spaces, create an isolated XDG score DB, and decode the synthetic
fixtures with the extracted private decoder. These checks are not live GUI,
FUSE, GPU, audio-device or actual system-FFmpeg override tests; perform those
on real Linux desktops before release. Results, source/tool hashes, FFmpeg configuration and codec inventory,
original FFmpeg source tarball (`corresponding-source-inputs/`) and logs are
retained under `dist/appimage-build.*`. Failed builds do not replace an earlier
accepted image. Final corresponding source and attribution for Quatrill, FFmpeg,
Type-2 runtime and all incorporated dependencies (including runtime libraries),
security review and official icon remain release gates. Do not publish the
development candidate as a release yet.

## Windows portable zip (x86_64)

### Native Windows build (GitHub Actions / Windows host)

On a native Windows `x86_64` host (such as the GitHub Actions `windows-latest`
runner), build a self-contained portable zip with native MSVC (`quatrill.exe`)
and MSYS2 `UCRT64` static FFmpeg (`ffmpeg.exe`):

1. In an MSYS2 `UCRT64` shell (with `mingw-w64-ucrt-x86_64-gcc`,
   `mingw-w64-ucrt-x86_64-nasm`, `make`, `diffutils`, `tar`, `xz`, `curl`):

```sh
bash packaging/windows/prepare-native.sh
```

2. In Git Bash (with Rust + MSVC + CMake):

```sh
bash packaging/windows/package-native.sh build
bash packaging/windows/package-native.sh test
```

The output is `dist/windows-build/Quatrill-<Cargo version>-x86_64-windows.zip`.
`prepare-native.sh` caches the compiled static `ffmpeg.exe`, static `zlib`
notices, and locked source archives under `QUATRILL_WINDOWS_FFMPEG_DIR`
(default `dist/windows-ffmpeg-cache`), keyed by `packaging/windows/sources.lock`,
`packaging/ffmpeg.flags`, and `packaging/windows/prepare-native.sh`. `package-native.sh test` extracts
the archive into a path with spaces, audits PE imports for zero non-system DLLs,
runs headless CLI checks (`tools/lib/check-cli.sh`), and runs
`packaging/verify-ffmpeg.py` against the extracted private `ffmpeg.exe`
and `quatrill.exe dev media-check` on the full 20-file corpus. Only the native
FFmpeg build may import the Universal CRT from Windows. The MSVC application
retains its static CRT check. The Linux cross-build below uses its own MinGW
toolchain and remains a separate PE-only fallback.

### Linux cross-compile fallback (Podman)

Cross-compile a self-contained Windows x86_64 portable archive from a Linux
x86_64 host using the same rootless Podman workflow:

```sh
./packaging/build.sh windows
```

Optional environment overrides:

```sh
export QUATRILL_UBUNTU_MIRROR=http://mirrors.tuna.tsinghua.edu.cn/ubuntu/
export QUATRILL_PODMAN_NETWORK=host   # if using a local host proxy (e.g. 127.0.0.1:7890)
./packaging/build.sh windows
```

The output is `dist/Quatrill-<Cargo version>-x86_64-windows.zip`, promoted only
after the archive extraction and PE import audit gates pass:

- **`quatrill.exe`**: cross-compiled for `x86_64-pc-windows-msvc` via
  `cargo-xwin` (`clang-cl` 19 + `lld-link` 19) with static CRT (`+crt-static`
  in `.cargo/config.toml`) and bundled static SDL3, SQLite, and MinaCalc. No
  VC++ Redistributable (`MSVCP140.dll` / `VCRUNTIME140.dll`) is required.
- **`ffmpeg.exe`**: separate executable cross-compiled in the same container
  from pinned upstream `ffmpeg-9.1.tar.xz` and `zlib-1.3.1.tar.xz`
  (`packaging/windows/sources.lock`) via `x86_64-w64-mingw32-gcc` + `nasm`,
  with the same LGPLv2.1 policy as AppImage (`--disable-gpl --disable-nonfree
  --disable-version3 --disable-network --disable-devices`). Shipped next to
  `quatrill.exe` for automatic discovery and spawned with `CREATE_NO_WINDOW`.
- **PE audit gate**: both executables are checked with `file` and
  `llvm-readobj --coff-imports` to reject any non-system DLL imports (VC++,
  MinGW, zlib, SDL3, or FFmpeg shared libraries).
- **Build evidence**: retained under `dist/windows-build.*` (environment,
  CMake cache, PE import reports, `sources.lock`, FFmpeg configure arguments,
  `corresponding-source-inputs/`, `SHA256SUMS`, and logs). Live Windows GUI,
  WASAPI audio latency, SDL3 rendering, and runtime `ffmpeg.exe` decoding must
  still be verified on real Windows hardware before any public release.

## macOS binary archive (Apple Silicon arm64)

On an Apple Silicon macOS host (such as the GitHub Actions `macos-15` runner):

```sh
MACOSX_DEPLOYMENT_TARGET=13.0 bash packaging/macos/prepare.sh
MACOSX_DEPLOYMENT_TARGET=13.0 bash packaging/macos/package.sh build
MACOSX_DEPLOYMENT_TARGET=13.0 bash packaging/macos/package.sh test
```

The output is `dist/macos-build/Quatrill-<Cargo version>-macos-arm64.tar.gz`,
containing a plain Unix prefix layout (`bin/quatrill` and
`libexec/quatrill/ffmpeg`) so Quatrill's existing private decoder lookup works
without any `.app` bundle or code changes:

- **`bin/quatrill`**: compiled with bundled static SDL3, SQLite, and MinaCalc,
  stripped (`strip -x`), and ad-hoc signed (`codesign --force --sign -`).
- **`libexec/quatrill/ffmpeg`**: separate executable compiled from pinned
  upstream `ffmpeg-9.1.tar.xz` (`packaging/macos/sources.lock`) using Apple
  Clang and system `zlib`, with the same LGPLv2.1 policy (`--disable-gpl
  --disable-nonfree --disable-version3 --disable-network --disable-devices`).
  Cached under `QUATRILL_MACOS_FFMPEG_DIR` (default `dist/macos-ffmpeg-cache`),
  keyed by `MACOSX_DEPLOYMENT_TARGET`, `sources.lock`, `ffmpeg.flags`, and `prepare.sh`.
- **Mach-O audit & runtime test gates**: both binaries are checked with `file`,
  `otool -L` (rejecting any non-system/Homebrew dylib), `otool -l` (`minos <=
  MACOSX_DEPLOYMENT_TARGET`), and `codesign --verify --strict`. The archive is
  extracted into a path with spaces and verified with `tools/lib/check-cli.sh`
  plus `packaging/verify-ffmpeg.py` against the extracted private `ffmpeg`.
- **Gatekeeper note**: binaries are ad-hoc signed and not notarized.
  Downloading via `curl` avoids browser quarantine; if downloaded via a browser,
  clear quarantine once with `xattr -dr com.apple.quarantine ./Quatrill-<ver>-macos-arm64`.

## Decoder and archive validation

Run `python3 packaging/preflight.py` from the repository root before building.
All private builds read `packaging/ffmpeg.flags` and disable devices. Synthetic
fixtures are committed, so neither a capture device nor the lavfi input is
needed. The system check accepts distribution FFmpeg versions and licenses.
The private check also requires the pinned version, shared flags and LGPL text.

```sh
python3 packaging/verify-ffmpeg.py --system
python3 packaging/verify-ffmpeg.py --bundled /absolute/path/to/ffmpeg
/path/to/bin/quatrill dev media-check tests/fixtures/media --expect-ffmpeg /path/to/libexec/quatrill/ffmpeg
```

The last command runs the application without SDL or CPAL initialization.
It checks decoder selection, fixture hashes, full audio, a bounded preview,
artwork and multi-frame playback. Unset `QUATRILL_FFMPEG` for relocation
tests. The assertion never selects a decoder. DEB uses the installed system
decoder. AppImage checks the extracted AppRun in both clean containers.

Native macOS and Windows jobs run `compile`, save Cargo outputs, then run
`archive` and `test`. For local use, `build` still compiles and archives in
one call. Only use `archive` immediately after a successful compile of the same
checkout. AppImage reuses the exact Podman image ID prepared earlier in its job.
Actions checks restored FFmpeg inventories and locked inputs before reuse.
Cache keys include a build-specific suffix so a damaged entry can be replaced
by a newer valid one under the same restore prefix. Evidence artifacts include
the source inputs from the private builds. These are separate from user packages.

## GitHub Actions packaging and release

Packaging and release automation cover all four release targets with shared
FFmpeg build caching across runs:

- **Manual package build (`.github/workflows/packages.yml`)**: triggered via
  `workflow_dispatch` with target selection (`all`, `deb`, `appimage`,
  `macos`, or `windows`), optional `deb_maintainer`, and `deb_revision`.
  - Linux `deb` and `appimage` run on `ubuntu-24.04` with rootless Podman;
    `appimage` caches its compiled private FFmpeg and locked inputs via
    `QUATRILL_FFMPEG_CACHE_DIR` + `actions/cache@v4`.
  - `macos` runs natively on `macos-15` (Apple Silicon) with FFmpeg and Cargo
    caches.
  - `windows` runs natively on `windows-latest` (MSYS2 `UCRT64` for FFmpeg +
    MSVC for `quatrill.exe`) with FFmpeg and Cargo caches.
  It uploads packages, `SHA256SUMS`, and build evidence as workflow artifacts
  and never creates a GitHub Release.
- **Semi-automated draft release (`.github/workflows/release.yml`)**: triggered
  by pushing a version tag (`vX.Y.Z`). It verifies that the tag matches
  `Cargo.toml` (`[workspace.package].version`), runs CI validation, calls
  `packages.yml` with `target: all` (DEB, AppImage, macOS arm64 tarball,
  Windows x86_64 portable zip), checks the four package versions and their individual checksums, generates a combined `SHA256SUMS`, and creates
  a **Draft** GitHub Release. A maintainer must review artifacts and release
  gates before publishing manually.

To set a persistent Debian maintainer identity for GitHub Actions without
hardcoding it in the repository, configure the repository variable
`QUATRILL_DEB_MAINTAINER` (for example `Your Name <you@example.org>`).

## Release gates

Before publishing an official binary release:

1. **Corresponding source & notices**: verify complete GPL-3.0-only
   corresponding source (including vendored/bundled dependencies, FFmpeg source
   tarball for AppImage, and MPL-2.0 / MIT / font notices) for the exact
   distributed binaries. See [`THIRD_PARTY_NOTICES`](../THIRD_PARTY_NOTICES)
   and [`reports/v1.0.0/phase03/license-audit.md`](../reports/v1.0.0/phase03/license-audit.md).
2. **Real-machine runtime validation**: test installed `.deb` and `.AppImage`
   artifacts on actual Linux desktops (X11 and Wayland, GPU/audio playback,
   FUSE mount vs `APPIMAGE_EXTRACT_AND_RUN=1`, and `QUATRILL_FFMPEG` override).
3. **Branding & metadata**: replace placeholder AppImage icon and confirm DEB
   desktop icon and maintainer metadata.
4. **Clean release commit & version**: bump `Cargo.toml` version intentionally,
   update [`CHANGELOG.md`](../CHANGELOG.md), and tag a clean commit on `main`.
