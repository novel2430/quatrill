#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
fail() { echo "FAIL: $*" >&2; exit 1; }
check_elf() {
    local binary=$1 result
    result=$(ldd -r "$binary" 2>&1) || fail "$result"
    printf '%s\n' "$result"
    if grep -Ei 'not found|undefined symbol|libSDL3[^ ]*\.so|libav(codec|format|util|filter|device)[^ ]*\.so|libsw(scale|resample)[^ ]*\.so' <<< "$result"; then
        fail "Unexpected linkage: $binary"
    fi
    if grep -E '\((RPATH|RUNPATH)\)' <<< "$(readelf -d "$binary")"; then
        fail "Unexpected RPATH/RUNPATH: $binary"
    fi
}
check_platform() {
    . /etc/os-release
    [[ $(dpkg --print-architecture) == amd64 ]] || fail 'Expected amd64.'
}
build() {
    check_platform
    [[ $ID == ubuntu && $VERSION_ID == 24.04 ]] || fail 'Expected Ubuntu 24.04 builder.'
    cd /src
    export CARGO_TARGET_DIR=/tmp/quatrill-target
    unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS CARGO_PROFILE_RELEASE_LTO CARGO_PROFILE_RELEASE_STRIP
    local version tmp stage doc binary decoder asset tool rt glibc
    version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "Unsupported Cargo version: $version"
    {
        cat /etc/os-release; getconf GNU_LIBC_VERSION
        rustc -Vv; cargo -V; cc --version; cmake --version
        dpkg-query -W -f='${Package}\t${Version}\n'
    } > /out/build-environment.txt
    python3 packaging/verify-ffmpeg.py --bundled /opt/appimage/ffmpeg/bin/ffmpeg
    cargo build --release --locked -p quatrill-app --bin quatrill
    find "$CARGO_TARGET_DIR" -name CMakeCache.txt -type f -print -exec cat {} \; > /out/cmake-cache.txt
    tmp=$(mktemp -d)
    stage=$tmp/Quatrill.AppDir
    doc=$stage/usr/share/doc/quatrill
    binary=$stage/usr/bin/quatrill
    decoder=$stage/usr/libexec/quatrill/ffmpeg
    install -Dm755 "$CARGO_TARGET_DIR/release/quatrill" "$binary"
    install -Dm755 /opt/appimage/ffmpeg/bin/ffmpeg "$decoder"
    strip --strip-all "$binary" "$decoder"
    for asset in "$binary" "$decoder"; do
        readelf -h -l -d -V "$asset" > "/out/$(basename "$asset")-elf.txt"
        check_elf "$asset" | tee "/out/$(basename "$asset")-ldd.txt"
        # Ubuntu 24.04 ABI gate. Other symbol versions are recorded and
        # resolved by ldd in each independent test environment.
        glibc=$(grep -oE 'GLIBC_[0-9]+(\.[0-9]+)+' "/out/$(basename "$asset")-elf.txt" | sort -Vu | tail -1)
        [[ -n $glibc ]] || fail "No GLIBC version evidence: $asset"
        dpkg --compare-versions "${glibc#GLIBC_}" le 2.39 || fail "glibc exceeds Ubuntu 24.04 baseline: $asset ($glibc)"
    done
    "$binary" --version
    "$decoder" -version | tee /out/ffmpeg-version.txt
    "$decoder" -L > /out/ffmpeg-license.txt
    grep -qi 'Lesser General Public License' /out/ffmpeg-license.txt || fail 'Expected LGPL FFmpeg.'
    "$decoder" -decoders > /out/ffmpeg-decoders.txt 2>&1
    "$decoder" -formats > /out/ffmpeg-formats.txt 2>&1
    cp /opt/appimage/sources.lock /out/sources.lock
    cp /opt/appimage/ffmpeg/configure-args.txt /out/ffmpeg-configure-args.txt
    mkdir -p /out/corresponding-source-inputs
    cp /opt/appimage/inputs/ffmpeg-*.tar.xz /out/corresponding-source-inputs/
    QUATRILL_FFMPEG="$decoder" cargo test --release --locked -p quatrill-media ffmpeg_fixture -- --ignored
    bash tools/lib/check-cli.sh "$binary" "$tmp"
    install -Dm755 packaging/appimage/AppRun "$stage/AppRun"
    install -Dm644 packaging/linux/quatrill.desktop "$stage/quatrill.desktop"
    install -Dm644 packaging/linux/quatrill.desktop "$stage/usr/share/applications/quatrill.desktop"
    desktop-file-validate "$stage/quatrill.desktop"
    install -Dm644 packaging/linux/icons/256x256/quatrill.png "$stage/quatrill.png"
    for size in 48 128 256 512; do
        install -Dm644 "packaging/linux/icons/${size}x${size}/quatrill.png" \
            "$stage/usr/share/icons/hicolor/${size}x${size}/apps/quatrill.png"
    done
    ln -s quatrill.png "$stage/.DirIcon"
    install -Dm644 LICENSE "$doc/copyright"
    install -m644 THIRD_PARTY_NOTICES "$doc/THIRD_PARTY_NOTICES"
    cp -R licenses "$doc/licenses"
    install -Dm644 vendor/rssp-core/LICENSE "$doc/licenses/rssp-core-MIT.txt"
    install -Dm644 assets/config.example.toml "$doc/examples/config.example.toml"
    install -Dm644 assets/themes/example.toml "$doc/examples/themes/example.toml"
    mkdir -p "$doc/licenses/ffmpeg"
    cp /opt/appimage/ffmpeg/{COPYING.LGPLv2.1,LICENSE.md,configure-args.txt,license-output.txt} "$doc/licenses/ffmpeg/"
    install -m644 /opt/appimage/sources.lock "$doc/sources.lock"
    cat > "$doc/APPIMAGE-NOTICES.txt" <<'NOTICE'
Development candidate; not cleared for public distribution.
FFmpeg: upstream source archive and configure args in build evidence; LGPL 2.1 or later, no GPL/nonfree extensions enabled. FFmpeg is a separate executable.
Type-2 runtime: https://github.com/AppImage/type2-runtime/releases/tag/20251108
The runtime's complete component notices and corresponding source, all bundled
Quatrill component notices/source and final branding are release gates.
NOTICE
    (cd "$stage" && find . -type f -print0 | sort -z | xargs -0 sha256sum) > /out/appdir-files.sha256
    tool=/opt/appimage/inputs/appimagetool-x86_64.AppImage
    rt=/opt/appimage/inputs/runtime-x86_64
    # No network lookup for the runtime, no FUSE or privileged builder.
    ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tool" --no-appstream --runtime-file "$rt" \
        "$stage" "/out/Quatrill-$version-x86_64.AppImage"
    chmod 755 "/out/Quatrill-$version-x86_64.AppImage"
    (cd /out && sha256sum "Quatrill-$version-x86_64.AppImage" > SHA256SUMS)
    stat -c '%n %s bytes' "$binary" "$decoder" "/out/Quatrill-$version-x86_64.AppImage"
    echo 'PASS: AppImage build, ELF and bundled media tests'
}
test_image() {
    check_platform
    [[ $ID == ubuntu && $VERSION_ID == 24.04 || $ID == debian && $VERSION_ID == 13 ]] || fail 'Unexpected test distro.'
    export DEBIAN_FRONTEND=noninteractive
    if [[ $ID == ubuntu && -n ${QUATRILL_UBUNTU_MIRROR:-} ||
          $ID == debian && -n ${QUATRILL_DEBIAN_MIRROR:-} ]]; then
        bash /apt-mirror.sh
    fi
    # Explicit desktop runtime baseline, not an assertion about a bare image.
    # No builder, host libraries, or system FFmpeg are present.
    apt-get -o APT::Update::Error-Mode=any update
    apt-get install -y --no-install-recommends libasound2t64 libpipewire-0.3-0t64 libstdc++6 libgcc-s1 zlib1g binutils
    for tool in cargo rustc cc c++ cmake ffmpeg; do
        if command -v "$tool" >/dev/null; then fail "Unexpected tool: $tool"; fi
    done
    local tmp image root home
    tmp=$(mktemp -d)
    chmod 755 "$tmp"
    mkdir -p "$tmp/path with spaces" "$tmp/other cwd"
    image="$tmp/path with spaces/Quatrill.AppImage"
    install -m755 /input/Quatrill.AppImage "$image"
    home=$tmp/home
    mkdir -p "$home"; chown nobody:nogroup "$home"
    export HOME="$home" XDG_CONFIG_HOME="$home/config" XDG_DATA_HOME="$home/data" XDG_CACHE_HOME="$home/cache" XDG_STATE_HOME="$home/state"
    unset QUATRILL_FFMPEG LD_LIBRARY_PATH LD_PRELOAD
    cd "$tmp/other cwd"
    runuser -u nobody -- env HOME="$home" XDG_CONFIG_HOME="$XDG_CONFIG_HOME" XDG_DATA_HOME="$XDG_DATA_HOME" XDG_CACHE_HOME="$XDG_CACHE_HOME" XDG_STATE_HOME="$XDG_STATE_HOME" APPIMAGE_EXTRACT_AND_RUN=1 "$image" --version | tee "$tmp/version.txt"
    grep -Eq '^quatrill [0-9]+\.[0-9]+\.[0-9]+$' "$tmp/version.txt" || fail 'Version CLI.'
    runuser -u nobody -- env HOME="$home" APPIMAGE_EXTRACT_AND_RUN=1 "$image" --help >/dev/null
    runuser -u nobody -- env HOME="$home" APPIMAGE_EXTRACT_AND_RUN=1 "$image" charts /input/chart.sm | tee "$tmp/charts.txt"
    [[ -s $tmp/charts.txt ]] || fail 'Charts CLI.'
    runuser -u nobody -- env HOME="$home" XDG_DATA_HOME="$XDG_DATA_HOME" XDG_CONFIG_HOME="$XDG_CONFIG_HOME" XDG_CACHE_HOME="$XDG_CACHE_HOME" APPIMAGE_EXTRACT_AND_RUN=1 "$image" analytics summary timing
    [[ -f $XDG_DATA_HOME/quatrill/scores.db ]] || fail 'XDG scores database not created.'
    "$image" --appimage-extract >/dev/null
    root=$PWD/squashfs-root
    [[ -f $root/usr/share/doc/quatrill/licenses/ffmpeg/COPYING.LGPLv2.1 && -f $root/quatrill.desktop && -f $root/quatrill.png && -e $root/.DirIcon ]] || fail 'AppDir payload.'
    check_elf "$root/usr/bin/quatrill"
    check_elf "$root/usr/libexec/quatrill/ffmpeg"
    "$root/usr/libexec/quatrill/ffmpeg" -version
    "$root/AppRun" dev media-check /input/media --expect-ffmpeg "$root/usr/libexec/quatrill/ffmpeg"
    # Verify direct AppRun relocation without
    # claiming --version invokes FFmpeg (it deliberately does not).
    "$root/AppRun" --version | grep -Fx "$(cat "$tmp/version.txt")"
    echo "PASS: $ID $VERSION_ID extract-and-run, relocation, CLI, XDG, ELF and private decoder"
    echo 'UNVERIFIED: FUSE mount, GPU/audio devices, application-level decoder selection in live GUI, actual system FFmpeg override on this distro'
}
case "${1:-}" in
    build) [[ $# == 1 ]] || fail 'build takes no arguments'; build ;;
    test) [[ $# == 1 ]] || fail 'test takes no arguments'; test_image ;;
    *) fail 'Expected build or test.' ;;
esac
