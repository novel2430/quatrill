"""Offline regressions for CI scope, media integrity and cache invalidation."""
import importlib.util
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

import validate

ROOT = Path(__file__).resolve().parents[2]
PACKAGING = ROOT / 'packaging'
spec = importlib.util.spec_from_file_location('verify_ffmpeg', PACKAGING / 'verify-ffmpeg.py')
verify = importlib.util.module_from_spec(spec)
spec.loader.exec_module(verify)


class PackageTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix='test package ')
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def test_ci_has_no_private_data_requirement(self):
        stages = validate.selection('ci', None, [])
        self.assertEqual(set(stages), {'tooling', 'workspace', 'release', 'cli', 'media',
                                       'clippy', 'synthetic-library', 'synthetic-charts'})

    def test_corrupt_or_missing_input(self):
        media = self.root / 'media'
        shutil.copytree(verify.MEDIA, media)
        verify.fixtures(media)
        (media / 'audio.wav').write_bytes(b'invalid')
        with self.assertRaisesRegex(ValueError, 'checksum'):
            verify.fixtures(media)
        (media / 'audio.wav').unlink()
        with self.assertRaises(FileNotFoundError):
            verify.fixtures(media)

    def test_pam_frame_boundaries(self):
        header = b'P7\nWIDTH 64\nHEIGHT 64\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n'
        pixels = bytes([10, 13, 0, 255]) * 4096
        frames = header + pixels + header.replace(b'\n', b'\r\n') + pixels
        verify.pam(frames, 2)
        for invalid in (frames[:-1], frames + b'x', header + pixels, b''):
            with self.assertRaises(ValueError):
                verify.pam(invalid, 2)

    def test_cache_miss_hit_and_damage(self):
        # Use a temporary lock and harmless executable, never touch real caches.
        platform = self.root/'appimage'
        platform.mkdir()
        script = self.root/'ffmpeg-cache.py'
        shutil.copyfile(PACKAGING/script.name, script)
        (platform/'sources.lock').write_text('# no downloads\n')
        output = self.root/'output'
        cache = self.root/'dist/appimage-ffmpeg-cache'

        def call(op):
            output.write_text('')
            subprocess.run([sys.executable, script, op, 'appimage'], cwd=self.root,
                           env=dict(os.environ, GITHUB_OUTPUT=str(output)), check=True,
                           stdout=subprocess.PIPE)
            return output.read_text().strip()

        self.assertEqual(call('check'), 'valid=false')
        (cache/'ffmpeg/bin').mkdir(parents=True)
        shutil.copy2('/bin/true', cache/'ffmpeg/bin/ffmpeg')
        for file in ['ffmpeg/configure-args.txt', 'ffmpeg/LICENSE.md', 'ffmpeg/COPYING.LGPLv2.1',
                     'ffmpeg/license-output.txt', 'appimage-ffmpeg-key.txt']:
            (cache/file).write_bytes(b'fixture')
        call('seal')
        self.assertEqual(call('check'), 'valid=true')
        (cache/'ffmpeg/configure-args.txt').write_bytes(b'changed')
        self.assertEqual(call('check'), 'valid=false')
        self.assertFalse(cache.exists())

    def test_windows_manifest_roundtrip(self):
        data = self.root/'sample directory'
        data.mkdir()
        payload = data/'sample file.txt'
        payload.write_bytes(b'first')
        manifest = self.root/'checksums'
        script = PACKAGING/'windows/package-native.sh'
        cmd = ['bash', '-c', 'source "$1"; "$2" "$3" "$4"', 'bash', script]
        subprocess.run([*cmd, 'write_manifest_sha256', data, manifest], check=True)
        verify_cmd = [*cmd, 'verify_manifest_sha256', data, manifest]
        subprocess.run(verify_cmd, check=True)
        payload.write_bytes(b'second')
        result = subprocess.run(verify_cmd, capture_output=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b'checksum mismatch', result.stderr)
