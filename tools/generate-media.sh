#!/usr/bin/env bash
# Maintainer only. Review the bytes and the manifest together before committing.
set -euo pipefail
export LC_ALL=C
cd "$(dirname "$0")/.."
# Independently encoded, short synthetic fixtures. The builder's distro FFmpeg
# is deliberately NOT the decoder under test (no circular codec coverage).
fixtures() {
    local out=$1 ext codec
    mkdir -p "$out"
    while read -r ext codec; do
        /usr/bin/ffmpeg -nostdin -hide_banner -v error -y \
            -f lavfi -i 'sine=frequency=440:sample_rate=44100:duration=0.25' \
            -c:a "$codec" "$out/audio.$ext"
    done <<'MEDIA'
wav pcm_s16le
mp3 libmp3lame
ogg libvorbis
flac flac
m4a aac
opus libopus
MEDIA
    # Legacy Etterna assets can contain MP3 frames inside RIFF/WAVE, with
    # an ID3v2.3 tag before RIFF and a misleading .mp3 extension. Generate
    # clean and tagged pairs independently of the bundled decoder.
    /usr/bin/ffmpeg -nostdin -hide_banner -v error -y \
        -f lavfi -i 'sine=frequency=440:sample_rate=48000:duration=0.25' \
        -ac 2 -c:a libmp3lame -f wav "$out/audio.mp3-in-wav.wav"
    python3 - "$out" <<'PYTHON'
from pathlib import Path
import sys

out = Path(sys.argv[1])
# A valid ID3v2.3 TIT2 frame (Latin-1 text) with padding. The tag size
# excludes the ten-byte header and is encoded as a synchsafe integer.
text = b"\x00Quatrill legacy fixture"
frame = b"TIT2" + len(text).to_bytes(4, "big") + b"\x00\x00" + text
body = frame.ljust(4184, b"\x00")
size = bytes((len(body) >> shift) & 0x7f for shift in (21, 14, 7, 0))
tag = b"ID3\x03\x00\x00" + size + body
for original, tagged in (
    ("audio.wav", "audio.id3-pcm.wav"),
    ("audio.mp3-in-wav.wav", "audio.id3-mp3-in-wav.mp3"),
):
    payload = (out / original).read_bytes()
    assert payload[:4] == b"RIFF" and payload[8:12] == b"WAVE"
    (out / tagged).write_bytes(tag + payload)
PYTHON
    while read -r ext codec; do
        local extra=()
        if [[ $codec == libx265 ]]; then extra=(-x265-params pools=1:frame-threads=1:log-level=error); fi
        /usr/bin/ffmpeg -nostdin -hide_banner -v error -y -filter_threads 1 \
            -f lavfi -i 'testsrc2=size=64x64:rate=25:duration=0.24' \
            -c:v "$codec" -threads 1 -pix_fmt yuv420p "${extra[@]}" "$out/video.$ext"
    done <<'MEDIA'
mp4 libx264
mkv libx265
avi mpeg4
mpg mpeg2video
webm libvpx-vp9
MEDIA
    /usr/bin/ffmpeg -nostdin -hide_banner -v error -y -filter_threads 1 \
        -f lavfi -i 'testsrc2=size=64x64:rate=25:duration=0.24' \
        -c:v libvpx -threads 1 "$out/video-vp8.webm"
    for ext in png jpg bmp gif webp; do
        /usr/bin/ffmpeg -nostdin -hide_banner -v error -y -filter_threads 1 \
            -f lavfi -i 'testsrc2=size=64x64:rate=1' -frames:v 1 -threads 1 "$out/image.$ext"
    done
}
fixtures tests/fixtures/media
cd tests/fixtures/media
sha256sum audio.* image.* video* > SHA256SUMS
