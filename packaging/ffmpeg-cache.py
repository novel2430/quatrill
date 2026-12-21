#!/usr/bin/env python3
"""Validate restored payloads before allowing Actions to skip a native build."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent


def digest(path):
    with path.open('rb') as f:
        return hashlib.file_digest(f, 'sha256').hexdigest()


def inventory(root, platform):
    paths = ['ffmpeg/configure-args.txt', 'ffmpeg/LICENSE.md', 'ffmpeg/COPYING.LGPLv2.1',
             'ffmpeg/license-output.txt', platform + '-ffmpeg-key.txt']
    exe = 'ffmpeg/bin/ffmpeg' + ('.exe' if platform == 'windows' else '')
    paths.append(exe)
    if platform == 'windows':
        paths.append('zlib/LICENSE')
    for line in (HERE/platform/'sources.lock').read_text().splitlines():
        if line and not line.startswith('#'):
            sha, name, _ = line.split()
            path = 'inputs/' + name
            if digest(root/path) != sha:
                raise ValueError('bad source: ' + name)
            paths.append(path)
    result = {p: digest(root/p) for p in paths}
    if not all((root/p).stat().st_size for p in paths):
        raise ValueError('empty cache entry')
    return result, root/exe


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('operation', choices=['check', 'seal'])
    parser.add_argument('platform', choices=['macos', 'windows', 'appimage'])
    args = parser.parse_args()
    root = Path('dist') / (args.platform + '-ffmpeg-cache')
    stamp = root/'inventory.json'
    try:
        items, exe = inventory(root, args.platform)
        if args.operation == 'check' and json.loads(stamp.read_text()) != items:
            raise ValueError('cache inventory mismatch')
        if args.platform == 'macos':
            subprocess.run(['codesign', '--verify', '--strict', exe], check=True)
        subprocess.run([exe, '-version'], check=True, timeout=15)
        if args.operation == 'seal':
            stamp.write_text(json.dumps(items, sort_keys=True))
            return
        valid = True
    except (ValueError, OSError, subprocess.SubprocessError) as err:
        if args.operation != 'check':
            sys.exit(f'Failed to seal FFmpeg cache: {err}')
        valid = False
        print('FFmpeg cache absent or invalid:', err)
        if root.exists():
            shutil.rmtree(root)
    with open(os.environ['GITHUB_OUTPUT'], 'a') as output:
        print('valid=' + str(valid).lower(), file=output)


if __name__ == '__main__':
    main()
