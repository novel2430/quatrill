#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C
cd /opt/appimage
mkdir inputs ffmpeg
while read -r hash file url extra; do
    [[ -z $hash || $hash == \#* ]] && continue
    [[ $hash =~ ^[0-9a-f]{64}$ && $file =~ ^[A-Za-z0-9._-]+$ && $url == https://* && -z $extra ]] || exit 1
    curl --proto '=https' --tlsv1.2 -fL --retry 3 --output "inputs/$file" "$url"
    printf '%s  %s\n' "$hash" "inputs/$file" | sha256sum -c -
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
