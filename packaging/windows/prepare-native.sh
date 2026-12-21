#!/usr/bin/env bash
# Build or reuse static LGPLv2.1 ffmpeg.exe inside MSYS2 MINGW64 on Windows x86_64.
set -euo pipefail
export LC_ALL=C

script_dir=$(cd -- "$(dirname -- "$0")" && pwd)
repo_root=$(cd -- "$script_dir/../.." && pwd)
cache_dir=${QUATRILL_WINDOWS_FFMPEG_DIR:-"$repo_root/dist/windows-ffmpeg-cache"}

[[ ${MSYSTEM:-} == MINGW64 ]] || {
    echo "FAIL: Expected MSYS2 MINGW64 environment (got MSYSTEM=${MSYSTEM:-unset})." >&2
    exit 1
}

mkdir -p "$cache_dir/inputs" "$cache_dir/ffmpeg" "$cache_dir/zlib"

cache_key=$(
    {
        printf 'windows-x86_64-mingw64\n'
        cat "$script_dir/sources.lock" "$script_dir/prepare-native.sh"
    } | sha256sum | awk '{print $1}'
)

verify_inputs() {
    local dir=$1 hash file url extra
    while read -r hash file url extra; do
        [[ -z $hash || $hash == \#* ]] && continue
        [[ $hash =~ ^[0-9a-f]{64}$ && $file =~ ^[A-Za-z0-9._-]+$ && $url == https://* && -z $extra ]] || return 1
        [[ -f "$dir/$file" ]] || return 1
        printf '%s  %s\n' "$hash" "$dir/$file" | sha256sum -c - >/dev/null || return 1
    done < "$script_dir/sources.lock"
}

if [[ -f "$cache_dir/windows-ffmpeg-key.txt" ]] \
    && [[ $(cat "$cache_dir/windows-ffmpeg-key.txt") == "$cache_key" ]] \
    && verify_inputs "$cache_dir/inputs" \
    && [[ -f "$cache_dir/ffmpeg/bin/ffmpeg.exe" ]] \
    && [[ -f "$cache_dir/ffmpeg/configure-args.txt" ]] \
    && [[ -f "$cache_dir/ffmpeg/COPYING.LGPLv2.1" ]] \
    && [[ -f "$cache_dir/ffmpeg/LICENSE.md" ]] \
    && [[ -f "$cache_dir/ffmpeg/license-output.txt" ]] \
    && [[ -f "$cache_dir/zlib/LICENSE" ]]; then
    echo "Windows FFmpeg cache hit ($cache_key)"
    "$cache_dir/ffmpeg/bin/ffmpeg.exe" -version
    exit 0
fi

while read -r hash file url extra; do
    [[ -z $hash || $hash == \#* ]] && continue
    [[ $hash =~ ^[0-9a-f]{64}$ && $file =~ ^[A-Za-z0-9._-]+$ && $url == https://* && -z $extra ]] || exit 1
    if [[ -f "$cache_dir/inputs/$file" ]] \
        && printf '%s  %s\n' "$hash" "$cache_dir/inputs/$file" | sha256sum -c - >/dev/null 2>&1; then
        continue
    fi
    curl --proto '=https' --tlsv1.2 -fL --retry 3 --output "$cache_dir/inputs/$file" "$url"
    printf '%s  %s\n' "$hash" "$cache_dir/inputs/$file" | sha256sum -c -
done < "$script_dir/sources.lock"

jobs=$(nproc)
(( jobs <= 8 )) || jobs=8

tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

rm -rf "$cache_dir/ffmpeg" "$cache_dir/zlib" "$cache_dir/windows-ffmpeg-key.txt"
mkdir -p "$cache_dir/ffmpeg/bin" "$cache_dir/zlib" "$tmp/prefix/lib" "$tmp/prefix/include"

# Build static zlib for MINGW64 (PNG / compressed header support).
zlib_archives=("$cache_dir"/inputs/zlib-*.tar.xz)
[[ ${#zlib_archives[@]} == 1 && -f ${zlib_archives[0]} ]]
mkdir -p "$tmp/zlib"
tar -xf "${zlib_archives[0]}" --strip-components=1 -C "$tmp/zlib"
cd "$tmp/zlib"
make -f win32/Makefile.gcc -j "$jobs" libz.a
install -Dm644 libz.a "$tmp/prefix/lib/libz.a"
install -m644 zlib.h zconf.h "$tmp/prefix/include/"
install -Dm644 LICENSE "$cache_dir/zlib/LICENSE"

# Build static LGPLv2.1 ffmpeg.exe with x86_64 assembly enabled.
ffmpeg_archives=("$cache_dir"/inputs/ffmpeg-*.tar.xz)
[[ ${#ffmpeg_archives[@]} == 1 && -f ${ffmpeg_archives[0]} ]]
mkdir -p "$tmp/ffmpeg"
tar -xf "${ffmpeg_archives[0]}" --strip-components=1 -C "$tmp/ffmpeg"
cd "$tmp/ffmpeg"
options=(
    --prefix="$cache_dir/ffmpeg"
    --arch=x86_64 --target-os=mingw32
    "--extra-cflags=-I$tmp/prefix/include"
    "--extra-ldflags=-L$tmp/prefix/lib -static"
    --enable-static --disable-shared
    --disable-autodetect --enable-zlib --disable-network --disable-devices
    --disable-doc --disable-ffplay --disable-ffprobe --disable-debug
    --disable-gpl --disable-nonfree --disable-version3
)
printf '%s\n' "${options[@]}" > "$cache_dir/ffmpeg/configure-args.txt"
./configure "${options[@]}"
make -j "$jobs" ffmpeg.exe
strip ffmpeg.exe
install -Dm755 ffmpeg.exe "$cache_dir/ffmpeg/bin/ffmpeg.exe"
install -m644 COPYING.LGPLv2.1 LICENSE.md "$cache_dir/ffmpeg/"

"$cache_dir/ffmpeg/bin/ffmpeg.exe" -version
"$cache_dir/ffmpeg/bin/ffmpeg.exe" -L > "$cache_dir/ffmpeg/license-output.txt"
grep -qi 'Lesser General Public License' "$cache_dir/ffmpeg/license-output.txt"

printf '%s\n' "$cache_key" > "$cache_dir/windows-ffmpeg-key.txt"
echo "Populated Windows FFmpeg cache ($cache_key)"
