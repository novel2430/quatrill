"""Headless tests for the R3-A Python infrastructure, not Rust/SDL validation."""
import argparse
import contextlib
import io
import csv
import hashlib
import json
import os
import sys
import tempfile
import unittest
import wave
from pathlib import Path
from unittest.mock import patch

import benchmark as b
from benchmark_fixture import make
from benchmark_process import run, parse_rollup, MEMORY_FIELDS


class BenchmarkTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def test_fixture_repeatable_and_balanced(self):
        for name in ('a','b'):
            make(self.root/name, 100)
        a, z = self.root/'a', self.root/'b'
        for name in ('low.sm','medium.sm','high.sm','tone.wav','options.toml'):
            self.assertEqual(hashlib.sha256((a/name).read_bytes()).digest(), hashlib.sha256((z/name).read_bytes()).digest())
        with wave.open(str(a/'tone.wav')) as audio:
            self.assertEqual((audio.getnchannels(), audio.getframerate(), audio.getnframes()), (2,48000,1920000))
            self.assertNotEqual(audio.readframes(100), bytes(400))
        charts = list((a/'Songs').rglob('*.sm'))
        self.assertEqual(len(charts),100)
        self.assertEqual(len({p.read_text().split('#NOTES:')[1] for p in charts}),100)
        for p in [*charts,*(a.glob('*.sm'))]:
            self.assertTrue((p.parent/'tone.wav').is_file())
            body = p.read_text().split('#NOTES:')[1].split(':',5)[-1].strip().rstrip(';')
            active = set()
            for line in body.replace(',', '\n').splitlines():
                if not line or line==',': continue
                self.assertEqual(len(line),4)
                for lane, symbol in enumerate(line):
                    if symbol in '24':
                        self.assertNotIn(lane,active); active.add(lane)
                    elif symbol=='3':
                        self.assertIn(lane,active); active.remove(lane)
                    elif symbol!='0': self.assertNotIn(lane,active)
            self.assertFalse(active)

    def test_rollup_classification_and_missing_fields(self):
        text = 'Pss: 100 kB\nPss_Anon: 70 kB\nPss_File: 25 kB\nPss_Shmem: 5 kB\nPrivate_Dirty: 60 kB\nSwapPss: 0 kB\n'
        self.assertEqual(parse_rollup(text), (100,70,25,5,None,60,0))
        self.assertEqual(parse_rollup('Pss: 100 kB\n'), (100,None,None,None,None,None,None))
        row = dict(elapsed_s=3, pss_kib=100, pss_anon_kib=70, rss_kib=200,threads=1,fds=3,cpu_percent_one_core=0)
        m=b.resource_metrics([row])
        self.assertEqual(m['pss_anon_kib_warm_median'],70)
        self.assertNotIn('pss_file_kib_peak',m)

    def test_sample_real_process(self):
        result, rows = run([sys.executable,'-c','import time; time.sleep(2.4)'],self.root/'sample',os.environ,5,True)
        self.assertEqual(result['exit_code'],0)
        self.assertFalse(result['timed_out'])
        self.assertGreaterEqual(len(rows),2)
        self.assertGreater(max(r['rss_kib'] for r in rows),0)
        self.assertTrue((self.root/'sample'/'resources.tsv').is_file())
        self.assertIn('rss_kib_peak',b.resource_metrics(rows))
        self.assertTrue(all(k in rows[-1] for k in MEMORY_FIELDS))

    def test_timeout_and_child_cleanup(self):
        code = 'import subprocess, time, sys; p=subprocess.Popen([sys.executable,"-c","import time; time.sleep(60)"]); print(p.pid,flush=True); time.sleep(60)'
        directory=self.root/'timeout'
        result,_=run([sys.executable,'-c',code],directory,os.environ,3.0,True)
        self.assertTrue(result['timed_out'])
        self.assertNotEqual(result['exit_code'],0)
        pid=int((directory/'stdout.log').read_text())
        stat=Path(f'/proc/{pid}/stat')
        try:
            self.assertEqual(stat.read_text().rsplit(')',1)[1].split()[0],'Z')
        except FileNotFoundError: pass

    def sample_capture(self):
        p=self.root/'capture'; p.mkdir()
        (p/'frames.csv').write_text('elapsed_ms,interval_ms,work_ms,present_ms,note_render_ms\n'+''.join(f'{i*10},10,1,1,1\n' for i in range(2001)))
        (p/'capture.txt').write_text('dropped_frames=0\ndropped_inputs=0\n')
        (p/'environment.txt').write_text('fps_cap=120\nrequested_vsync=false\nactual_vsync=Some(0)\nanimate=true\n')
        b.dump(p/'summary.json',dict(interval_ms={'n':1800,'p99':10},fps_from_valid_intervals=100,work_ms={},present_ms={},note_render_ms={}))
        return p

    def test_capture_quality_and_idle_semantics(self):
        p=self.sample_capture()
        metrics,_=b.capture_metrics(p,'renderer',20,True)
        self.assertEqual(metrics['fps'],100)
        (p/'capture.txt').write_text('dropped_frames=1\ndropped_inputs=0\n')
        with self.assertRaisesRegex(ValueError,'dropped'): b.capture_metrics(p,'renderer',20,True)
        (p/'capture.txt').write_text('dropped_frames=0\ndropped_inputs=0\n')
        (p/'environment.txt').write_text('fps_cap=120\nrequested_vsync=false\nactual_vsync=Some(0)\nanimate=false\n')
        idle,_=b.capture_metrics(p,'idle',20,True)
        self.assertNotIn('fps',idle)

    def test_gameplay_audio_and_progress_gate(self):
        p=self.sample_capture()
        with (p/'environment.txt').open('a') as f: f.write('unattended=true\n')
        audio=dict(duration_s=19,callback_rows=100,counters={key:0 for key in ('stream_errors','clock_drops','command_drops','hit_drops')})
        for key in ('mapping_abs_residual_ms','continuity_abs_residual_ms','predicted_playback_lead_ms'):
            audio[key]={'n':100,'p99':1.0}
        b.dump(p/'audio-summary.json',audio)
        (p/'judgment-summary.txt').write_text('autoplay=true\ncomplete=false\n')
        (p/'judgments.tsv').write_text('judgment\treal_us\n'+''.join(f'W1\t{i*500000}\n' for i in range(35)))
        metrics,_=b.capture_metrics(p,'gameplay',20,True)
        self.assertEqual(metrics['autoplay_hits'],35)
        audio['counters']['clock_drops']=1
        b.dump(p/'audio-summary.json',audio)
        with self.assertRaisesRegex(ValueError,'clock_drops'): b.capture_metrics(p,'gameplay',20,True)
        audio['counters']['clock_drops']=0
        b.dump(p/'audio-summary.json',audio)
        (p/'judgment-summary.txt').write_text('autoplay=true\ncomplete=true\n')
        with self.assertRaisesRegex(ValueError,'chart ended'): b.capture_metrics(p,'gameplay',20,True)

    def test_targeted_options_keep_default_suites_unchanged(self):
        chart=self.root/'song.sm';chart.touch()
        audio=self.root/'song.wav';audio.touch()
        a,_=b.parse_args(['--full'])
        self.assertEqual(a.mode,'full'); self.assertIsNone(a.fps); self.assertIsNone(a.vsync)
        self.assertIsNone(a.buffer); self.assertEqual(a.rate,1.0)
        a,_=b.parse_args(['--case','renderer','--vsync','--fps','0'])
        self.assertTrue(a.vsync); self.assertEqual(a.fps,0)
        a,_=b.parse_args(['--case','audio','--buffer','128','--audio-file',str(audio)])
        self.assertEqual(a.buffer,128);self.assertEqual(a.audio_file,audio)
        a,_=b.parse_args(['--case','pace-120','--simfile',str(chart),'--rate','1.5'])
        self.assertEqual(a.case,['pace-120']);self.assertEqual(a.rate,1.5)
        for args in (['--full','--fps','60'], ['--case','renderer','--buffer','128'],
                     ['--case','audio','--buffer','1'], ['--case','gameplay','--rate','1.5'],
                     ['--case','audio','--audio-file',str(audio),'--output',str(self.root/'inside')]):
            with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                b.parse_args(args)

    def test_missing_toolchain_report(self):
        args=argparse.Namespace(case=['binary'],library_count=1,songs=[])
        with patch.object(b.shutil,'which',return_value=None):
            self.assertFalse(b.execute(args,self.root,{'commit':'test'}))
        data=json.loads((self.root/'metrics.json').read_text())
        self.assertEqual(data['cases']['binary']['status'],'UNVERIFIED')
        self.assertIn('missing toolchain',data['cases']['binary']['reason'])
        self.assertTrue((self.root/'status.txt').read_text().startswith('INCOMPLETE'))

    def test_report_mixed_outcomes(self):
        cases={'a':dict(status='CAPTURED',reason='ok',metrics={'rss_kib_peak':123}),
               'b':dict(status='SKIP',reason='no display',metrics={})}
        self.assertFalse(b.report(self.root,{'commit':'test'},cases))
        with (self.root/'summary.tsv').open() as f:
            self.assertIn('SKIP',[r['status'] for r in csv.DictReader(f,delimiter='\t')])
        self.assertTrue(b.report(self.root,{'commit':'test'},{'a':cases['a']}))


if __name__=='__main__': unittest.main()
