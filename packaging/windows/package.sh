#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
fail() { echo "FAIL: $*" >&2; exit 1; }

check_pe() {
    local binary=$1 out_prefix=$2 info imports
    info=$(file "$binary")
    printf '%s\n' "$info"
    grep -Eq 'PE32\+ executable.*x86-64' <<< "$info" || fail "Expected PE32+ x86-64 executable: $binary"
    llvm-readobj --file-headers --coff-imports "$binary" > "${out_prefix}-pe.txt"
    imports=$(grep -E '^[[:space:]]*Name:[[:space:]]+' "${out_prefix}-pe.txt" | awk '{print $2}' | sort -u)
    printf '%s\n' "$imports" | tee "${out_prefix}-imports.txt"
    [[ -n $imports ]] || fail "No PE import table entries found: $binary"
    # Gate: zero VC++ runtime DLLs, zero MinGW runtime DLLs, zero bundled library DLLs.
    if grep -Ei '^(msvcp|vcruntime|concrt|vccorlib|ucrtbase|api-ms-win-crt-|libwinpthread|libgcc_|libstdc\+\+|zlib|SDL3|avcodec|avformat|avutil|avfilter|avdevice|swscale|swresample)' <<< "$imports"; then
        fail "Unexpected non-system DLL import in $binary"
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
    local version stage root doc binary decoder zip_name
    version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "Unsupported Cargo version: $version"
    {
        cat /etc/os-release
        rustc -Vv; cargo -V; cargo xwin --version
        clang-cl --version; lld-link --version; cmake --version
        x86_64-w64-mingw32-gcc --version
        dpkg-query -W -f='${Package}\t${Version}\n'
    } > /out/build-environment.txt

    cargo xwin build --release --locked --target x86_64-pc-windows-msvc -p quatrill-app --bin quatrill
    find "$CARGO_TARGET_DIR" -name CMakeCache.txt -type f -print -exec cat {} \; > /out/cmake-cache.txt

    build_tmp=$(mktemp -d)
    trap 'rm -rf -- "$build_tmp"' EXIT
    root="Quatrill-$version-x86_64-windows"
    stage="$build_tmp/$root"
    doc="$stage"
    binary="$stage/quatrill.exe"
    decoder="$stage/ffmpeg.exe"

    install -Dm755 "$CARGO_TARGET_DIR/x86_64-pc-windows-msvc/release/quatrill.exe" "$binary"
    install -Dm755 /opt/windows/ffmpeg/bin/ffmpeg.exe "$decoder"

    check_pe "$binary" /out/quatrill.exe
    check_pe "$decoder" /out/ffmpeg.exe

    cp /opt/windows/sources.lock /out/sources.lock
    cp /opt/windows/ffmpeg/configure-args.txt /out/ffmpeg-configure-args.txt
    mkdir -p /out/corresponding-source-inputs
    cp /opt/windows/inputs/ffmpeg-*.tar.xz /opt/windows/inputs/zlib-*.tar.xz /out/corresponding-source-inputs/

    install -Dm644 LICENSE "$doc/LICENSE"
    install -m644 THIRD_PARTY_NOTICES "$doc/THIRD_PARTY_NOTICES"
    cp -R licenses "$doc/licenses"
    install -Dm644 vendor/rssp-core/LICENSE "$doc/licenses/rssp-core-MIT.txt"
    mkdir -p "$doc/licenses/ffmpeg" "$doc/licenses/zlib"
    cp /opt/windows/ffmpeg/{COPYING.LGPLv2.1,LICENSE.md,configure-args.txt} "$doc/licenses/ffmpeg/"
    cp /opt/windows/zlib/LICENSE "$doc/licenses/zlib/LICENSE"
    install -m644 /opt/windows/sources.lock "$doc/licenses/sources.lock"
    install -Dm644 assets/config.example.toml "$doc/examples/config.example.toml"
    install -Dm644 assets/themes/example.toml "$doc/examples/themes/example.toml"

    cat > "$doc/WINDOWS-NOTICES.txt" <<'NOTICE'
Development candidate; not cleared for public distribution.
quatrill.exe: cross-compiled for x86_64-pc-windows-msvc with static CRT (+crt-static) and bundled static SDL3, SQLite, and MinaCalc.
ffmpeg.exe: separate executable cross-compiled from unmodified upstream FFmpeg source with static zlib; LGPL 2.1 or later, no GPL/nonfree extensions enabled. Upstream source archives and configure args are retained in build evidence.
Real Windows runtime validation (WASAPI audio, SDL3 rendering, media decoding) and final corresponding-source/notice review remain release gates.
NOTICE

    (cd "$stage" && find . -type f -print0 | sort -z | xargs -0 sha256sum) > /out/zip-files.sha256
    zip_name="$root.zip"
    (cd "$build_tmp" && zip -r -9 "/out/$zip_name" "$root")
    (cd /out && sha256sum "$zip_name" > SHA256SUMS)
    stat -c '%n %s bytes' "$binary" "$decoder" "/out/$zip_name"
    echo 'PASS: Windows portable zip build and PE import audit'
}

test_archive() {
    local root
    test_tmp=$(mktemp -d)
    trap 'rm -rf -- "$test_tmp"' EXIT
    mkdir -p "$test_tmp/extract with spaces"
    unzip -q /input/Quatrill-windows.zip -d "$test_tmp/extract with spaces"
    local dirs=("$test_tmp/extract with spaces"/Quatrill-*-x86_64-windows)
    [[ ${#dirs[@]} == 1 && -d ${dirs[0]} ]] || fail 'Expected single top-level Quatrill-*-x86_64-windows directory.'
    root=${dirs[0]}
    for required in \
        quatrill.exe ffmpeg.exe LICENSE THIRD_PARTY_NOTICES WINDOWS-NOTICES.txt \
        licenses/ffmpeg/COPYING.LGPLv2.1 licenses/ffmpeg/configure-args.txt \
        licenses/zlib/LICENSE licenses/sources.lock; do
        [[ -f "$root/$required" ]] || fail "Missing archive payload: $required"
    done
    check_pe "$root/quatrill.exe" "$test_tmp/quatrill.exe"
    check_pe "$root/ffmpeg.exe" "$test_tmp/ffmpeg.exe"
    (cd "$root" && sha256sum -c /input/zip-files.sha256 >/dev/null)
    echo 'PASS: Windows zip extraction, payload integrity, and PE import audit'
    echo 'UNVERIFIED: live Windows GUI, WASAPI audio, SDL3 GPU rendering, runtime ffmpeg.exe decoding'
}

case "${1:-}" in
    build) [[ $# == 1 ]] || fail 'build takes no arguments'; build ;;
    test) [[ $# == 1 ]] || fail 'test takes no arguments'; test_archive ;;
    *) fail 'Expected build or test.' ;;
esac
