#!/usr/bin/env python3
"""Fast, offline checks that run before a package builder is provisioned."""
import ast
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
PKG = ROOT/'packaging'


def run(*args):
    subprocess.run(args, cwd=ROOT, check=True)


def main():
    for script in [*PKG.rglob('*.sh'), PKG/'appimage/AppRun',
                   ROOT/'tools/lib/check-cli.sh', ROOT/'tools/generate-media.sh']:
        run('bash', '-n', script)
    for path in PKG.glob('*.py'):
        ast.parse(path.read_text(), filename=str(path))
    run(sys.executable, PKG/'verify-ffmpeg.py', '--fixtures-only')
    for name in ['LICENSE', 'THIRD_PARTY_NOTICES', 'vendor/rssp-core/LICENSE',
                 'assets/config.example.toml', 'assets/themes/example.toml',
                 'crates/content/tests/fixtures/patterns-v1.sm', 'tools/lib/check-cli.sh',
                 'packaging/ffmpeg-cache.py', 'packaging/appimage/AppRun',
                 *[f'packaging/linux/icons/{n}x{n}/quatrill.png' for n in (48, 128, 256, 512)]]:
        if not (ROOT/name).is_file():
            sys.exit('Missing package input: ' + name)
    flags = (PKG/'ffmpeg.flags').read_text().splitlines()
    if len(flags) != len(set(flags)) or not all(re.fullmatch('--(enable|disable)-[a-z0-9-]+', f) for f in flags):
        sys.exit('Invalid or duplicate FFmpeg option')
    required = {'--disable-devices', '--disable-network', '--enable-zlib', '--disable-gpl',
                '--disable-nonfree', '--disable-version3', '--enable-static', '--disable-shared'}
    if not required.issubset(flags):
        sys.exit(f'Missing FFmpeg options: {required - set(flags)}')
    versions = set()
    for platform in ['appimage', 'macos', 'windows']:
        rows = (PKG/platform/'sources.lock').read_text().splitlines()
        rows = [line for line in rows if line and not line.startswith('#')]
        if not all(re.fullmatch(r'[0-9a-f]{64} [\w.+-]+ https://\S+', line) for line in rows):
            sys.exit(f'Invalid source lock for {platform}')
        (ffmpeg,) = [line for line in rows if ' ffmpeg-' in line]
        versions.add(ffmpeg)
    if len(versions) != 1:
        sys.exit('Inconsistent FFmpeg pins')

    # Reproduce the old EXIT regression after the function-local name expires.
    for script in ['packaging/macos/package.sh', 'packaging/windows/package-native.sh']:
        with tempfile.TemporaryDirectory(prefix='package checks ') as tmp:
            child = Path(tmp)/'unpack here'
            child.mkdir()
            run('bash', '-c', '''
                source "$1"
                register() { local build_tmp=$1; cleanup_dirs+=("$build_tmp"); }
                register "$2"
            ''', 'bash', script, child)
            if child.exists():
                sys.exit(f'{script}: EXIT did not clean up')
    print('PASS: scripting, payload inputs, 20 checksums, FFmpeg pins and EXIT cleanup')


if __name__ == '__main__':
    main()
