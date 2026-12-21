#!/usr/bin/env python3
"""Check the same media inputs with either a system or packaged decoder."""
import argparse
import hashlib
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
MEDIA = HERE.parent / 'tests/fixtures/media'
FLAGS = (HERE / 'ffmpeg.flags').read_text().split()
AUDIO = 'wav mp3 ogg flac m4a opus id3-pcm.wav mp3-in-wav.wav id3-mp3-in-wav.mp3'.split()
FILES = (['audio.' + ext for ext in AUDIO] +
         ['image.' + ext for ext in 'bmp gif jpg png webp'.split()] +
         ['video.' + ext for ext in 'mp4 mkv avi mpg webm'.split()] + ['video-vp8.webm'])


def require(ok, message):
    if not ok:
        raise ValueError(message)


def fixtures(root):
    rows = (root / 'SHA256SUMS').read_text().splitlines()
    require(len(rows) == len(FILES), 'expected 20 media fixtures')
    hashes = {name: digest for digest, name in (row.split('  ') for row in rows)}
    require(set(hashes) == set(FILES), 'wrong fixture names or duplicates')
    for name in FILES:
        require(hashlib.sha256((root / name).read_bytes()).hexdigest() == hashes[name],
                f'fixture checksum mismatch: {name}')


def run(*args):
    result = subprocess.run(args, stdin=subprocess.DEVNULL, capture_output=True, timeout=30)
    if result.returncode:
        raise ValueError(f'{args!r}: exit {result.returncode}: {os.fsdecode(result.stderr)}')
    return result.stdout


def bundled(exe):
    version = run(exe, '-version').decode(errors='replace')
    lock = (HERE / 'appimage/sources.lock').read_text()
    expected = re.search(r' ffmpeg-([0-9.]+)\.tar\.xz ', lock)[1]
    require(version.startswith(f'ffmpeg version {expected} '), version.splitlines()[:1])
    config = next(line for line in version.splitlines() if 'configuration:' in line)
    missing = set(FLAGS) - set(config.split())
    require(not missing, f'missing flags: {missing}')
    require(b'lesser general public license' in run(exe, '-L').lower(), 'expected LGPL FFmpeg')


def pam(data, frames):
    for _ in range(frames):
        header, marker, data = data.partition(b'ENDHDR')
        require(marker and len(header) < 512 and data.startswith((b'\n', b'\r\n')), 'bad PAM header')
        lines = header.splitlines()
        require(lines and lines[0] == b'P7', 'bad PAM magic')
        fields = dict(line.split(None, 1) for line in lines[1:] if not line.startswith(b'#'))
        for key, value in [(b'WIDTH', b'64'), (b'HEIGHT', b'64'), (b'DEPTH', b'4'),
                           (b'MAXVAL', b'255'), (b'TUPLTYPE', b'RGB_ALPHA')]:
            require(fields.get(key) == value, f'bad PAM {fields}')
        data = data[2 if data.startswith(b'\r') else 1:]
        size = 64 * 64 * 4
        require(len(data) >= size and any(data[3:size:4]), 'truncated or invisible frame')
        data = data[size:]
    require(not data, 'trailing frame bytes')


def decode(exe, root):
    pcm = {}
    for name in FILES:
        cmd = [exe, '-nostdin', '-v', 'error', '-threads', '2', '-filter_threads', '1', '-i', root / name]
        if name.startswith('audio.'):
            data = run(*cmd, '-map', '0:a:0', '-vn', '-sn', '-dn', '-ac', '2', '-ar', '48000',
                       '-f', 'f32le', 'pipe:1')
            require(len(data) >= 64000 and len(data) % 8 == 0 and any(data), f'bad PCM: {name}')
            pcm[name] = data
        else:
            movie = name.startswith('video')
            frames = 2 if movie else 1
            vf = ('setpts=PTS-STARTPTS,fps=30:start_time=0,scale=64:64,setsar=1' if movie else
                  "scale=w='min(1024,iw)':h='min(1024,ih)':force_original_aspect_ratio=decrease")
            data = run(*cmd, '-map', '0:v:0', '-an', '-sn', '-dn', '-vf', vf, '-frames:v', str(frames),
                       '-pix_fmt', 'rgba', '-c:v', 'pam', '-threads', '1', '-fps_mode', 'passthrough',
                       '-f', 'image2pipe', 'pipe:1')
            pam(data, frames)
        print('PASS:', name, flush=True)
    for plain, tagged in [('audio.wav', 'audio.id3-pcm.wav'),
                          ('audio.mp3-in-wav.wav', 'audio.id3-mp3-in-wav.mp3')]:
        require(pcm[plain] == pcm[tagged], f'ID3 changed PCM: {tagged}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group(required=True)
    modes.add_argument('--system', action='store_true')
    modes.add_argument('--bundled', type=Path, metavar='EXE')
    modes.add_argument('--fixtures-only', action='store_true')
    parser.add_argument('--fixtures', type=Path, default=MEDIA)
    args = parser.parse_args()
    fixtures(args.fixtures)
    if args.fixtures_only:
        return
    exe = args.bundled or shutil.which('ffmpeg')
    require(exe and Path(exe).is_file(), f'missing FFmpeg: {exe}')
    print('Testing', exe, flush=True)
    if args.bundled:
        bundled(exe)
    decode(exe, args.fixtures)
    fixtures(args.fixtures)
    print('PASS: 20 fixtures and both ID3 PCM comparisons')


if __name__ == '__main__':
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as exc:
        sys.exit(f'FAIL: {exc}')
