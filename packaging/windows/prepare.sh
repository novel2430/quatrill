#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
cd /opt/windows
mkdir -p inputs prefix ffmpeg zlib
while read -r hash file url extra; do
    [[ -z $hash || $hash == \#* ]] && continue
    [[ $hash =~ ^[0-9a-f]{64}$ && $file =~ ^[A-Za-z0-9._-]+$ && $url == https://* && -z $extra ]] || exit 1
    curl --proto '=https' --tlsv1.2 -fL --retry 3 --output "inputs/$file" "$url"
    printf '%s  %s\n' "$hash" "inputs/$file" | sha256sum -c -
done < sources.lock

jobs=$(nproc)
(( jobs <= 8 )) || jobs=8

tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT

# Build static zlib for x86_64-w64-mingw32 (PNG / compressed header support).
zlib_archives=(inputs/zlib-*.tar.xz)
[[ ${#zlib_archives[@]} == 1 && -f ${zlib_archives[0]} ]]
mkdir -p "$tmp/zlib"
tar -xf "${zlib_archives[0]}" --strip-components=1 -C "$tmp/zlib"
cd "$tmp/zlib"
make -f win32/Makefile.gcc PREFIX=x86_64-w64-mingw32- -j "$jobs" libz.a
install -Dm644 libz.a /opt/windows/prefix/lib/libz.a
install -d /opt/windows/prefix/include
install -m644 zlib.h zconf.h /opt/windows/prefix/include/
install -Dm644 LICENSE /opt/windows/zlib/LICENSE

# Cross-compile static LGPLv2.1 ffmpeg.exe with x86_64 assembly enabled.
cd /opt/windows
ffmpeg_archives=(inputs/ffmpeg-*.tar.xz)
[[ ${#ffmpeg_archives[@]} == 1 && -f ${ffmpeg_archives[0]} ]]
mkdir -p "$tmp/ffmpeg"
tar -xf "${ffmpeg_archives[0]}" --strip-components=1 -C "$tmp/ffmpeg"
cd "$tmp/ffmpeg"
options=(--prefix=/opt/windows/ffmpeg
    --arch=x86_64 --target-os=mingw32 --cross-prefix=x86_64-w64-mingw32-
    --extra-cflags=-I/opt/windows/prefix/include
    --extra-ldflags="-L/opt/windows/prefix/lib -static"
    --enable-static --disable-shared
    --disable-autodetect --enable-zlib --disable-network --disable-devices
    --disable-doc --disable-ffplay --disable-ffprobe --disable-debug
    --disable-gpl --disable-nonfree --disable-version3)
printf '%s\n' "${options[@]}" > /opt/windows/ffmpeg/configure-args.txt
./configure "${options[@]}"
make -j "$jobs" ffmpeg.exe
x86_64-w64-mingw32-strip ffmpeg.exe
install -Dm755 ffmpeg.exe /opt/windows/ffmpeg/bin/ffmpeg.exe
install -m644 COPYING.LGPLv2.1 LICENSE.md /opt/windows/ffmpeg/
