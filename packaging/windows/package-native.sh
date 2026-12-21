#!/usr/bin/env bash
# Native Windows x86_64 portable zip builder and runtime verifier (Git Bash).
set -euo pipefail
export LC_ALL=C

fail() { echo "FAIL: $*" >&2; exit 1; }

# compile creates no staging tree. Keep the array bound on Bash 3.2 with nounset.
cleanup_dirs=('')
cleanup() {
    local d
    for d in "${cleanup_dirs[@]}"; do
        if [[ -n $d ]]; then rm -rf -- "$d"; fi
    done
}
trap cleanup EXIT

script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
repo_root=$(cd -- "$script_dir/../.." && pwd)
ffmpeg_cache=${QUATRILL_WINDOWS_FFMPEG_DIR:-"$repo_root/dist/windows-ffmpeg-cache"}
out_dir=${QUATRILL_OUT_DIR:-"$repo_root/dist/windows-build"}
py=$(command -v python || command -v python3 || true)
[[ -n $py ]] || fail 'Missing python3/python.'

native_path() {
    if command -v cygpath >/dev/null 2>&1; then
        cygpath -w "$1"
    else
        printf '%s\n' "$1"
    fi
}

ensure_static_crt_toolchain() {
    if [[ -z ${CMAKE_TOOLCHAIN_FILE:-} ]]; then
        local toolchain="${RUNNER_TEMP:-/tmp}/msvc-static-crt.cmake"
        printf 'set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded" CACHE STRING "" FORCE)\n' > "$toolchain"
        export CMAKE_TOOLCHAIN_FILE
        CMAKE_TOOLCHAIN_FILE=$(native_path "$toolchain")
    fi
}

find_pe_tool() {
    local candidate
    for candidate in \
        llvm-readobj \
        "/c/Program Files/LLVM/bin/llvm-readobj.exe" \
        objdump \
        "/c/msys64/ucrt64/bin/objdump.exe"; do
        if command -v "$candidate" >/dev/null 2>&1; then
            printf '%s\n' "$candidate"
            return 0
        fi
    done
    return 1
}

check_pe() {
    local binary=$1 out_prefix=$2 tool imports
    if command -v file >/dev/null 2>&1; then
        local info
        info=$(file "$binary")
        printf '%s\n' "$info"
        grep -Eq 'PE32\+ executable.*x86-64' <<< "$info" || fail "Expected PE32+ x86-64 executable: $binary"
    fi

    tool=$(find_pe_tool) || fail 'Neither llvm-readobj nor objdump found for PE import audit.'
    if [[ $tool == *llvm-readobj* ]]; then
        "$tool" --file-headers --coff-imports "$(native_path "$binary")" > "${out_prefix}-pe.txt"
        imports=$(grep -E '^[[:space:]]*Name:[[:space:]]+' "${out_prefix}-pe.txt" | awk '{print $2}' | tr -d '\r' | sort -u)
    else
        "$tool" -p "$binary" > "${out_prefix}-pe.txt"
        imports=$(grep -E '^[[:space:]]*DLL Name:[[:space:]]+' "${out_prefix}-pe.txt" | awk '{print $3}' | tr -d '\r' | sort -u)
    fi

    printf '%s\n' "$imports" | tee "${out_prefix}-imports.txt"
    [[ -n $imports ]] || fail "No PE import table entries found: $binary"

    # Only the UCRT64 decoder may import the OS-provided Universal CRT.
    if [[ ${binary##*/} != ffmpeg.exe ]] && grep -Ei '^(ucrtbase|api-ms-win-crt-)' <<< "$imports"; then
        fail "Expected static MSVC runtime in $binary"
    fi
    if grep -Ei '^(msvcp|vcruntime|concrt|vccorlib|libwinpthread|libgcc_|libstdc\+\+|zlib|SDL3|avcodec|avformat|avutil|avfilter|avdevice|swscale|swresample)' <<< "$imports"; then
        fail "Unexpected non-system DLL import in $binary"
    fi
}

write_manifest_sha256() {
    local dir=$1 out_file=$2
    "$py" - "$(native_path "$dir")" "$(native_path "$out_file")" <<'PY'
import hashlib, pathlib, sys
root = pathlib.Path(sys.argv[1])
out_path = pathlib.Path(sys.argv[2])
files = sorted(p for p in root.rglob('*') if p.is_file())
lines = []
for p in files:
    h = hashlib.sha256(p.read_bytes()).hexdigest()
    rel = p.relative_to(root).as_posix()
    lines.append(f"{h}  ./{rel}\n")
out_path.write_text(''.join(lines), encoding='utf-8')
PY
}

verify_manifest_sha256() {
    local dir=$1 manifest=$2
    "$py" - "$(native_path "$dir")" "$(native_path "$manifest")" <<'PY'
import hashlib, pathlib, sys
root = pathlib.Path(sys.argv[1])
manifest = pathlib.Path(sys.argv[2])
for line in manifest.read_text(encoding='utf-8').splitlines():
    if not line.strip():
        continue
    expected, rel = line.split('  ', 1)
    p = root / rel.removeprefix('./')
    if not p.is_file():
        raise SystemExit(f"FAIL: missing file {rel}")
    actual = hashlib.sha256(p.read_bytes()).hexdigest()
    if actual != expected:
        raise SystemExit(f"FAIL: checksum mismatch for {rel}: expected {expected}, got {actual}")
PY
}

build() {
    cd "$repo_root"
    mkdir -p "$out_dir"

    [[ -f "$ffmpeg_cache/ffmpeg/bin/ffmpeg.exe" ]] || fail "Missing cached Windows FFmpeg at $ffmpeg_cache (run packaging/windows/prepare-native.sh in MSYS2 UCRT64 first)."

    ensure_static_crt_toolchain

    local version build_tmp root stage binary decoder zip_name
    version=$("$py" -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"], end="")')
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "Unsupported Cargo version: $version"

    {
        uname -a
        echo "CMAKE_TOOLCHAIN_FILE=$CMAKE_TOOLCHAIN_FILE"
        rustc -Vv
        cargo -V
        cmake --version
    } > "$out_dir/build-environment.txt"

    if [[ ${1:-} != archive ]]; then
        cargo build --release --locked -p quatrill-app --bin quatrill
    fi
    if [[ ${1:-} == compile ]]; then return 0; fi

    build_tmp=$(mktemp -d)
    cleanup_dirs+=("$build_tmp")
    root="Quatrill-$version-x86_64-windows"
    stage="$build_tmp/$root"
    binary="$stage/quatrill.exe"
    decoder="$stage/ffmpeg.exe"

    mkdir -p "$stage/licenses/ffmpeg" "$stage/licenses/zlib" "$stage/examples/themes"
    cp target/release/quatrill.exe "$binary"
    cp "$ffmpeg_cache/ffmpeg/bin/ffmpeg.exe" "$decoder"

    check_pe "$binary" "$out_dir/quatrill.exe"
    check_pe "$decoder" "$out_dir/ffmpeg.exe"

    "$binary" --version
    "$decoder" -version | tee "$out_dir/ffmpeg-version.txt"
    "$decoder" -L > "$out_dir/ffmpeg-license.txt"
    grep -qi 'Lesser General Public License' "$out_dir/ffmpeg-license.txt" || fail 'Expected LGPL FFmpeg.'
    "$decoder" -decoders > "$out_dir/ffmpeg-decoders.txt" 2>&1
    "$decoder" -formats > "$out_dir/ffmpeg-formats.txt" 2>&1

    cp "$script_dir/sources.lock" "$out_dir/sources.lock"
    cp "$ffmpeg_cache/ffmpeg/configure-args.txt" "$out_dir/ffmpeg-configure-args.txt"
    mkdir -p "$out_dir/corresponding-source-inputs"
    cp "$ffmpeg_cache"/inputs/ffmpeg-*.tar.xz "$ffmpeg_cache"/inputs/zlib-*.tar.xz "$out_dir/corresponding-source-inputs/"

    cp LICENSE "$stage/LICENSE"
    cp THIRD_PARTY_NOTICES "$stage/THIRD_PARTY_NOTICES"
    cp -R licenses/. "$stage/licenses/"
    cp vendor/rssp-core/LICENSE "$stage/licenses/rssp-core-MIT.txt"
    cp "$ffmpeg_cache/ffmpeg/COPYING.LGPLv2.1" \
       "$ffmpeg_cache/ffmpeg/LICENSE.md" \
       "$ffmpeg_cache/ffmpeg/configure-args.txt" \
       "$ffmpeg_cache/ffmpeg/license-output.txt" \
       "$stage/licenses/ffmpeg/"
    cp "$ffmpeg_cache/zlib/LICENSE" "$stage/licenses/zlib/LICENSE"
    cp "$script_dir/sources.lock" "$stage/licenses/sources.lock"
    cp assets/config.example.toml "$stage/examples/config.example.toml"
    cp assets/themes/example.toml "$stage/examples/themes/example.toml"

    cat > "$stage/WINDOWS-NOTICES.txt" <<'NOTICE'
Windows x86_64 portable archive.
quatrill.exe: compiled for x86_64-pc-windows-msvc with static CRT (+crt-static) and bundled static SDL3, SQLite, and MinaCalc. No VC++ Redistributable is required.
ffmpeg.exe: separate executable compiled from unmodified upstream FFmpeg source with static zlib; LGPL 2.1 or later, no GPL/nonfree extensions enabled. Upstream source archives and configure args are retained in build evidence.
NOTICE

    write_manifest_sha256 "$stage" "$out_dir/zip-files.sha256"

    zip_name="$root.zip"
    "$py" - "$(native_path "$build_tmp")" "$root" "$(native_path "$out_dir/$zip_name")" <<'PY'
import pathlib, sys, zipfile
base = pathlib.Path(sys.argv[1])
root_name = sys.argv[2]
out_zip = pathlib.Path(sys.argv[3])
root_dir = base / root_name
with zipfile.ZipFile(out_zip, 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
    for p in sorted(root_dir.rglob('*')):
        if p.is_file():
            zf.write(p, p.relative_to(base).as_posix())
PY

    (cd "$out_dir" && sha256sum "$zip_name" > SHA256SUMS)
    ls -lh "$binary" "$decoder" "$out_dir/$zip_name"
    echo 'PASS: Windows portable zip build and PE import audit'
}

test_archive() {
    cd "$repo_root"

    local zips=("$out_dir"/Quatrill-*-x86_64-windows.zip)
    [[ ${#zips[@]} == 1 && -f ${zips[0]} ]] || fail "Expected single Windows zip in $out_dir"

    local test_tmp root
    test_tmp=$(mktemp -d)
    cleanup_dirs+=("$test_tmp")
    mkdir -p "$test_tmp/extract with spaces"

    "$py" - "$(native_path "${zips[0]}")" "$(native_path "$test_tmp/extract with spaces")" <<'PY'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1], 'r') as zf:
    zf.extractall(sys.argv[2])
PY

    local dirs=("$test_tmp/extract with spaces"/Quatrill-*-x86_64-windows)
    [[ ${#dirs[@]} == 1 && -d ${dirs[0]} ]] || fail 'Expected single top-level Quatrill-*-x86_64-windows directory.'
    root=${dirs[0]}

    for required in \
        quatrill.exe ffmpeg.exe LICENSE THIRD_PARTY_NOTICES WINDOWS-NOTICES.txt \
        licenses/ffmpeg/COPYING.LGPLv2.1 licenses/ffmpeg/configure-args.txt \
        licenses/ffmpeg/license-output.txt licenses/zlib/LICENSE licenses/sources.lock; do
        [[ -f "$root/$required" ]] || fail "Missing archive payload: $required"
    done

    verify_manifest_sha256 "$root" "$out_dir/zip-files.sha256"
    check_pe "$root/quatrill.exe" "$test_tmp/quatrill.exe"
    check_pe "$root/ffmpeg.exe" "$test_tmp/ffmpeg.exe"

    # Headless CLI validation against the extracted release binary.
    mkdir -p "$test_tmp/cli-out"
    bash tools/lib/check-cli.sh "$root/quatrill.exe" "$test_tmp/cli-out"

    unset QUATRILL_FFMPEG
    "$py" "$(native_path "$repo_root/packaging/verify-ffmpeg.py")" --bundled "$(native_path "$root/ffmpeg.exe")"
    "$root/quatrill.exe" dev media-check "$(native_path "$repo_root/tests/fixtures/media")" --expect-ffmpeg "$(native_path "$root/ffmpeg.exe")"
    echo 'PASS: Windows zip extraction, payload integrity, PE audit, CLI and private FFmpeg media tests'
}

# Allow the preflight test to exercise cleanup without starting a build.
if [[ ${BASH_SOURCE[0]} != "$0" ]]; then return 0; fi
case "${1:-}" in
    build|compile|archive) [[ $# == 1 ]] || fail 'expected one subcommand'; build "$1" ;;
    test) [[ $# == 1 ]] || fail 'test takes no arguments'; test_archive ;;
    *) fail 'Expected build, compile, archive or test.' ;;
esac
