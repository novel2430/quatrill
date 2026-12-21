#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C

script_dir=$(cd -- "$(dirname -- "$0")" && pwd)
repo_root=$(cd -- "$script_dir/../.." && pwd)
cache_dir=${QUATRILL_MACOS_FFMPEG_DIR:-"$repo_root/dist/macos-ffmpeg-cache"}
deploy_target=${MACOSX_DEPLOYMENT_TARGET:-13.0}
export MACOSX_DEPLOYMENT_TARGET="$deploy_target"

[[ $(uname -s) == Darwin && $(uname -m) == arm64 ]] || {
    echo 'FAIL: Expected macOS arm64 host.' >&2
    exit 1
}

mkdir -p "$cache_dir/inputs" "$cache_dir/ffmpeg"

cache_key=$(
    {
        printf 'macos-arm64-deploy=%s\n' "$deploy_target"
        cat "$script_dir/sources.lock" "$script_dir/prepare.sh"
    } | shasum -a 256 | awk '{print $1}'
)

verify_inputs() {
    local dir=$1 hash file url extra
    while read -r hash file url extra; do
        [[ -z $hash || $hash == \#* ]] && continue
        [[ $hash =~ ^[0-9a-f]{64}$ && $file =~ ^[A-Za-z0-9._-]+$ && $url == https://* && -z $extra ]] || return 1
        [[ -f "$dir/$file" ]] || return 1
        printf '%s  %s\n' "$hash" "$dir/$file" | shasum -a 256 -c - >/dev/null || return 1
    done < "$script_dir/sources.lock"
}

if [[ -f "$cache_dir/macos-ffmpeg-key.txt" ]] \
    && [[ $(cat "$cache_dir/macos-ffmpeg-key.txt") == "$cache_key" ]] \
    && verify_inputs "$cache_dir/inputs" \
    && [[ -x "$cache_dir/ffmpeg/bin/ffmpeg" ]] \
    && [[ -f "$cache_dir/ffmpeg/configure-args.txt" ]] \
    && [[ -f "$cache_dir/ffmpeg/COPYING.LGPLv2.1" ]] \
    && [[ -f "$cache_dir/ffmpeg/LICENSE.md" ]] \
    && [[ -f "$cache_dir/ffmpeg/license-output.txt" ]]; then
    echo "macOS FFmpeg cache hit ($cache_key)"
    codesign --verify --strict "$cache_dir/ffmpeg/bin/ffmpeg"
    "$cache_dir/ffmpeg/bin/ffmpeg" -version
    exit 0
fi

while read -r hash file url extra; do
    [[ -z $hash || $hash == \#* ]] && continue
    [[ $hash =~ ^[0-9a-f]{64}$ && $file =~ ^[A-Za-z0-9._-]+$ && $url == https://* && -z $extra ]] || exit 1
    if [[ -f "$cache_dir/inputs/$file" ]] \
        && printf '%s  %s\n' "$hash" "$cache_dir/inputs/$file" | shasum -a 256 -c - >/dev/null 2>&1; then
        continue
    fi
    curl --proto '=https' --tlsv1.2 -fL --retry 3 --output "$cache_dir/inputs/$file" "$url"
    printf '%s  %s\n' "$hash" "$cache_dir/inputs/$file" | shasum -a 256 -c -
done < "$script_dir/sources.lock"

archives=("$cache_dir"/inputs/ffmpeg-*.tar.xz)
[[ ${#archives[@]} == 1 && -f ${archives[0]} ]] || {
    echo 'FAIL: Expected single ffmpeg source archive.' >&2
    exit 1
}

tmp=$(mktemp -d "${TMPDIR:-/tmp}/quatrill-macos-ffmpeg.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
tar -xf "${archives[0]}" --strip-components=1 -C "$tmp"

rm -rf "$cache_dir/ffmpeg" "$cache_dir/macos-ffmpeg-key.txt"
mkdir -p "$cache_dir/ffmpeg/bin"

cd "$tmp"
options=(
    --prefix="$cache_dir/ffmpeg"
    --enable-static --disable-shared
    --disable-autodetect --enable-zlib --disable-network --disable-devices
    --disable-doc --disable-ffplay --disable-ffprobe --disable-debug
    --disable-gpl --disable-nonfree --disable-version3
    "--extra-cflags=-mmacosx-version-min=$deploy_target"
    "--extra-ldflags=-mmacosx-version-min=$deploy_target"
)
printf '%s\n' "${options[@]}" > "$cache_dir/ffmpeg/configure-args.txt"
./configure "${options[@]}"

jobs=$(sysctl -n hw.ncpu)
(( jobs <= 8 )) || jobs=8
make -j "$jobs" ffmpeg

install -m 755 ffmpeg "$cache_dir/ffmpeg/bin/ffmpeg"
strip -x "$cache_dir/ffmpeg/bin/ffmpeg"
codesign --force --sign - "$cache_dir/ffmpeg/bin/ffmpeg"
codesign --verify --strict "$cache_dir/ffmpeg/bin/ffmpeg"

install -m 644 COPYING.LGPLv2.1 LICENSE.md "$cache_dir/ffmpeg/"
"$cache_dir/ffmpeg/bin/ffmpeg" -version
"$cache_dir/ffmpeg/bin/ffmpeg" -L > "$cache_dir/ffmpeg/license-output.txt"
grep -qi 'Lesser General Public License' "$cache_dir/ffmpeg/license-output.txt"

printf '%s\n' "$cache_key" > "$cache_dir/macos-ffmpeg-key.txt"
echo "Populated macOS FFmpeg cache ($cache_key)"
