#!/usr/bin/env bash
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
ffmpeg_cache=${QUATRILL_MACOS_FFMPEG_DIR:-"$repo_root/dist/macos-ffmpeg-cache"}
out_dir=${QUATRILL_OUT_DIR:-"$repo_root/dist/macos-build"}
deploy_target=${MACOSX_DEPLOYMENT_TARGET:-13.0}
export MACOSX_DEPLOYMENT_TARGET="$deploy_target"

check_platform() {
    [[ $(uname -s) == Darwin && $(uname -m) == arm64 ]] || fail 'Expected macOS arm64 host.'
}

check_macho() {
    local binary=$1 out_prefix=$2 info deps minos
    info=$(file "$binary")
    printf '%s\n' "$info"
    grep -Eq 'Mach-O 64-bit executable arm64' <<< "$info" || fail "Expected Mach-O arm64 executable: $binary"

    otool -L "$binary" > "${out_prefix}-otool.txt"
    deps=$(tail -n +2 "${out_prefix}-otool.txt" | awk '{print $1}')
    printf '%s\n' "$deps" | tee "${out_prefix}-deps.txt"
    [[ -n $deps ]] || fail "No Mach-O dylib imports found: $binary"

    # Gate: allow only Apple system libraries/frameworks; reject Homebrew, /usr/local, and @rpath dylibs.
    while IFS= read -r dep; do
        [[ -z $dep ]] && continue
        if [[ $dep != /usr/lib/* && $dep != /System/Library/Frameworks/* ]]; then
            fail "Unexpected non-system dylib dependency in $binary: $dep"
        fi
    done <<< "$deps"

    otool -l "$binary" > "${out_prefix}-loadcmds.txt"
    minos=$(awk '/LC_BUILD_VERSION/{f=1} f && $1=="minos"{print $2; exit}' "${out_prefix}-loadcmds.txt")
    [[ -n $minos ]] || fail "Missing LC_BUILD_VERSION minos in $binary"
    python3 - "$minos" "$deploy_target" "$binary" <<'PY'
import sys
def parse(v):
    return tuple(int(x) for x in v.split('.'))
minos, target, binary = sys.argv[1], sys.argv[2], sys.argv[3]
if parse(minos) > parse(target):
    raise SystemExit(f"FAIL: {binary} minos {minos} exceeds MACOSX_DEPLOYMENT_TARGET {target}")
print(f"Verified {binary} minos={minos} (<= {target})")
PY

    codesign --verify --strict "$binary"
}

write_manifest_sha256() {
    local dir=$1 out_file=$2
    python3 - "$dir" "$out_file" <<'PY'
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

build() {
    check_platform
    cd "$repo_root"
    mkdir -p "$out_dir"

    [[ -x "$ffmpeg_cache/ffmpeg/bin/ffmpeg" ]] || fail "Missing cached macOS FFmpeg at $ffmpeg_cache (run packaging/macos/prepare.sh first)."

    local version stage_parent root stage binary decoder archive_name
    version=$(python3 -c 'import tomllib; print(tomllib.load(open("Cargo.toml", "rb"))["workspace"]["package"]["version"])')
    [[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "Unsupported Cargo version: $version"

    {
        sw_vers
        uname -a
        echo "MACOSX_DEPLOYMENT_TARGET=$MACOSX_DEPLOYMENT_TARGET"
        rustc -Vv
        cargo -V
        clang --version
        cmake --version
    } > "$out_dir/build-environment.txt"

    if [[ ${1:-} != archive ]]; then
        cargo build --release --locked -p quatrill-app --bin quatrill
    fi
    if [[ ${1:-} == compile ]]; then return 0; fi

    stage_parent=$(mktemp -d "${TMPDIR:-/tmp}/quatrill-macos-stage.XXXXXX")
    cleanup_dirs+=("$stage_parent")
    root="Quatrill-$version-macos-arm64"
    stage="$stage_parent/$root"
    binary="$stage/bin/quatrill"
    decoder="$stage/libexec/quatrill/ffmpeg"

    mkdir -p "$stage/bin" "$stage/libexec/quatrill" "$stage/licenses/ffmpeg" "$stage/examples/themes"
    install -m 755 target/release/quatrill "$binary"
    strip -x "$binary"
    codesign --force --sign - "$binary"

    install -m 755 "$ffmpeg_cache/ffmpeg/bin/ffmpeg" "$decoder"
    codesign --verify --strict "$decoder"

    check_macho "$binary" "$out_dir/quatrill"
    check_macho "$decoder" "$out_dir/ffmpeg"

    "$binary" --version
    "$decoder" -version | tee "$out_dir/ffmpeg-version.txt"
    "$decoder" -L > "$out_dir/ffmpeg-license.txt"
    grep -qi 'Lesser General Public License' "$out_dir/ffmpeg-license.txt" || fail 'Expected LGPL FFmpeg.'
    "$decoder" -decoders > "$out_dir/ffmpeg-decoders.txt" 2>&1
    "$decoder" -formats > "$out_dir/ffmpeg-formats.txt" 2>&1

    cp "$script_dir/sources.lock" "$out_dir/sources.lock"
    cp "$ffmpeg_cache/ffmpeg/configure-args.txt" "$out_dir/ffmpeg-configure-args.txt"
    mkdir -p "$out_dir/corresponding-source-inputs"
    cp "$ffmpeg_cache"/inputs/ffmpeg-*.tar.xz "$out_dir/corresponding-source-inputs/"

    install -m 644 LICENSE "$stage/LICENSE"
    install -m 644 THIRD_PARTY_NOTICES "$stage/THIRD_PARTY_NOTICES"
    cp -R licenses/. "$stage/licenses/"
    install -m 644 vendor/rssp-core/LICENSE "$stage/licenses/rssp-core-MIT.txt"
    cp "$ffmpeg_cache/ffmpeg/COPYING.LGPLv2.1" \
       "$ffmpeg_cache/ffmpeg/LICENSE.md" \
       "$ffmpeg_cache/ffmpeg/configure-args.txt" \
       "$ffmpeg_cache/ffmpeg/license-output.txt" \
       "$stage/licenses/ffmpeg/"
    install -m 644 "$script_dir/sources.lock" "$stage/licenses/sources.lock"
    install -m 644 assets/config.example.toml "$stage/examples/config.example.toml"
    install -m 644 assets/themes/example.toml "$stage/examples/themes/example.toml"

    cat > "$stage/MACOS-NOTICES.txt" <<NOTICE
macOS Apple Silicon (arm64) binary archive (deployment target: macOS $MACOSX_DEPLOYMENT_TARGET+).
bin/quatrill: compiled with bundled static SDL3, SQLite, and MinaCalc; ad-hoc signed.
libexec/quatrill/ffmpeg: separate executable compiled from unmodified upstream FFmpeg source with system zlib; LGPL 2.1 or later, no GPL/nonfree extensions enabled. Upstream source archive and configure args are retained in build evidence.

Gatekeeper note:
This archive is ad-hoc signed and not notarized with an Apple Developer ID.
- Downloading via curl (e.g. curl -fL <url> | tar -xz) avoids the browser quarantine attribute.
- If downloaded via a browser, clear quarantine once before running:
  xattr -dr com.apple.quarantine ./$root
NOTICE

    write_manifest_sha256 "$stage" "$out_dir/tarball-files.sha256"

    archive_name="$root.tar.gz"
    COPYFILE_DISABLE=1 tar -czf "$out_dir/$archive_name" -C "$stage_parent" "$root"
    (cd "$out_dir" && shasum -a 256 "$archive_name" > SHA256SUMS)
    stat -f '%N %z bytes' "$binary" "$decoder" "$out_dir/$archive_name"
    echo 'PASS: macOS arm64 tarball build and Mach-O dependency audit'
}

test_archive() {
    check_platform
    cd "$repo_root"

    local archives=("$out_dir"/Quatrill-*-macos-arm64.tar.gz)
    [[ ${#archives[@]} == 1 && -f ${archives[0]} ]] || fail "Expected single macOS archive in $out_dir"

    local test_tmp root
    test_tmp=$(mktemp -d "${TMPDIR:-/tmp}/quatrill-macos-test.XXXXXX")
    cleanup_dirs+=("$test_tmp")
    mkdir -p "$test_tmp/extract with spaces"
    tar -xzf "${archives[0]}" -C "$test_tmp/extract with spaces"

    local dirs=("$test_tmp/extract with spaces"/Quatrill-*-macos-arm64)
    [[ ${#dirs[@]} == 1 && -d ${dirs[0]} ]] || fail 'Expected single top-level Quatrill-*-macos-arm64 directory.'
    root=${dirs[0]}

    for required in \
        bin/quatrill libexec/quatrill/ffmpeg LICENSE THIRD_PARTY_NOTICES MACOS-NOTICES.txt \
        licenses/ffmpeg/COPYING.LGPLv2.1 licenses/ffmpeg/configure-args.txt \
        licenses/ffmpeg/license-output.txt licenses/sources.lock; do
        [[ -f "$root/$required" ]] || fail "Missing archive payload: $required"
    done

    (cd "$root" && shasum -a 256 -c "$out_dir/tarball-files.sha256" >/dev/null)
    check_macho "$root/bin/quatrill" "$test_tmp/quatrill"
    check_macho "$root/libexec/quatrill/ffmpeg" "$test_tmp/ffmpeg"

    # Headless CLI validation against the extracted release binary.
    mkdir -p "$test_tmp/cli-out"
    bash tools/lib/check-cli.sh "$root/bin/quatrill" "$test_tmp/cli-out"

    unset QUATRILL_FFMPEG
    python3 "$repo_root/packaging/verify-ffmpeg.py" --bundled "$root/libexec/quatrill/ffmpeg"
    "$root/bin/quatrill" dev media-check "$repo_root/tests/fixtures/media" --expect-ffmpeg "$root/libexec/quatrill/ffmpeg"
    echo 'PASS: macOS tarball extraction, payload integrity, Mach-O audit, CLI and private FFmpeg media tests'
}

# Allow the preflight test to exercise cleanup without starting a build.
if [[ ${BASH_SOURCE[0]} != "$0" ]]; then return 0; fi
case "${1:-}" in
    build|compile|archive) [[ $# == 1 ]] || fail 'expected one subcommand'; build "$1" ;;
    test) [[ $# == 1 ]] || fail 'test takes no arguments'; test_archive ;;
    *) fail 'Expected build, compile, archive or test.' ;;
esac
