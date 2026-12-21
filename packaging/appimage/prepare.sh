#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
cd /opt/appimage
mkdir -p inputs ffmpeg

cache_dir=/cache
cache_key=$(sha256sum sources.lock prepare.sh | sha256sum | awk '{print $1}')

verify_inputs() {
    local dir=$1 hash file url extra
    while read -r hash file url extra; do
        [[ -z $hash || $hash == \#* ]] && continue
        [[ $hash =~ ^[0-9a-f]{64}$ && $file =~ ^[A-Za-z0-9._-]+$ && $url == https://* && -z $extra ]] || return 1
        [[ -f "$dir/$file" ]] || return 1
        printf '%s  %s\n' "$hash" "$dir/$file" | sha256sum -c - >/dev/null || return 1
    done < sources.lock
}

if [[ -d $cache_dir && -f $cache_dir/appimage-ffmpeg-key.txt ]] \
    && [[ $(cat "$cache_dir/appimage-ffmpeg-key.txt") == "$cache_key" ]] \
    && verify_inputs "$cache_dir/inputs" \
    && [[ -f $cache_dir/ffmpeg/bin/ffmpeg ]] \
    && [[ -f $cache_dir/ffmpeg/configure-args.txt ]] \
    && [[ -f $cache_dir/ffmpeg/COPYING.LGPLv2.1 ]] \
    && [[ -f $cache_dir/ffmpeg/LICENSE.md ]] \
    && [[ -f $cache_dir/ffmpeg/license-output.txt ]]; then
    echo "AppImage FFmpeg cache hit ($cache_key)"
    cp -a "$cache_dir/inputs/." inputs/
    cp -a "$cache_dir/ffmpeg/." ffmpeg/
    chmod 755 inputs/appimagetool-x86_64.AppImage ffmpeg/bin/ffmpeg
    /opt/appimage/ffmpeg/bin/ffmpeg -version
    exit 0
fi

while read -r hash file url extra; do
    [[ -z $hash || $hash == \#* ]] && continue
    [[ $hash =~ ^[0-9a-f]{64}$ && $file =~ ^[A-Za-z0-9._-]+$ && $url == https://* && -z $extra ]] || exit 1
    if [[ -f "$cache_dir/inputs/$file" ]] && printf '%s  %s\n' "$hash" "$cache_dir/inputs/$file" | sha256sum -c - >/dev/null 2>&1; then
        cp -a "$cache_dir/inputs/$file" "inputs/$file"
    else
        curl --proto '=https' --tlsv1.2 -fL --retry 3 --output "inputs/$file" "$url"
        printf '%s  %s\n' "$hash" "inputs/$file" | sha256sum -c -
    fi
done < sources.lock
chmod 755 inputs/appimagetool-x86_64.AppImage
# Run the upstream packer without FUSE and explicitly provide the pinned runtime.
# Keep the original source tarball for corresponding-source preparation.
archives=(inputs/ffmpeg-*.tar.xz)
[[ ${#archives[@]} == 1 && -f ${archives[0]} ]]
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
tar -xf "${archives[0]}" --strip-components=1 -C "$tmp"
cd "$tmp"
options=(--prefix=/opt/appimage/ffmpeg --enable-static --disable-shared
    --disable-autodetect --enable-zlib --disable-network --disable-doc
    --disable-ffplay --disable-ffprobe --disable-debug --disable-gpl
    --disable-nonfree --disable-version3)
printf '%s\n' "${options[@]}" > /opt/appimage/ffmpeg/configure-args.txt
./configure "${options[@]}"
# Avoid unbounded parallelism on small machines; still cache the completed layer.
jobs=$(nproc)
(( jobs <= 8 )) || jobs=8
make -j "$jobs" ffmpeg
install -Dm755 ffmpeg /opt/appimage/ffmpeg/bin/ffmpeg
install -m644 COPYING.LGPLv2.1 LICENSE.md /opt/appimage/ffmpeg/
/opt/appimage/ffmpeg/bin/ffmpeg -version
/opt/appimage/ffmpeg/bin/ffmpeg -L > /opt/appimage/ffmpeg/license-output.txt

if [[ -d $cache_dir && -w $cache_dir ]]; then
    echo "Populating AppImage FFmpeg cache ($cache_key)"
    rm -rf "$cache_dir/inputs" "$cache_dir/ffmpeg" "$cache_dir/appimage-ffmpeg-key.txt"
    mkdir -p "$cache_dir/inputs" "$cache_dir/ffmpeg"
    cp -a /opt/appimage/inputs/. "$cache_dir/inputs/"
    cp -a /opt/appimage/ffmpeg/. "$cache_dir/ffmpeg/"
    printf '%s\n' "$cache_key" > "$cache_dir/appimage-ffmpeg-key.txt"
fi
