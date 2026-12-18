"""R3-B headless infrastructure and real captured-data compatibility tests."""
import csv
import json
import tempfile
import unittest
import wave
from pathlib import Path
import benchmark as b
import benchmark_extended as e
from benchmark_fixture import make


class ExtendedTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup);self.root=Path(self.temp.name)

    def write_markers(self, m):
        path=self.root/'stdout.log';path.write_text('normal log\n'+''.join(f'BENCH\t{k}\t{v}\n' for k,v in m.items()));return path

    def test_matrix_and_fixture(self):
        self.assertEqual(len(set(b.CASES)),len(b.CASES));self.assertEqual(len(b.QUICK),6)
        self.assertEqual(len(b.ALL),22);self.assertEqual(len(b.CASES),23)
        self.assertIn('pace-120',b.CASES);self.assertNotIn('pace-120',b.ALL)
        make(self.root/'fixture',0)
        songs=e.make_scenario(self.root/'scenario',self.root/'fixture'/'tone.wav')
        charts=list(songs.rglob('*.sm'));self.assertEqual(len(charts),1000)
        self.assertEqual(len({p.read_text().split('#NOTES:')[1] for p in charts}),1000)
        with wave.open(str(charts[0].parent/'tone.wav')) as f:self.assertEqual(f.getnframes(),4*48000)
        self.assertEqual((charts[0].parent/'tone.wav').stat().st_ino,(charts[1].parent/'tone.wav').stat().st_ino)

    def test_scale_requires_expected_counts_and_repetitions(self):
        m=dict(chart_count=1000,score_count=1000,search_broad_matches=1000,search_fuzzy_matches=100,search_miss_matches=0)
        for key in ('search_broad','search_fuzzy','search_miss','profile','history','top_five'):
            for i in range(7 if key.startswith('search') else 5):m[f'{key}_{i}_ms']=i+1
        path=self.write_markers(m);self.assertEqual(e.scale_metrics(path,1000)['profile_warm_median_ms'],3.5)
        m['score_count']=999
        with self.assertRaises(ValueError):e.scale_metrics(self.write_markers(m),1000)
        m['score_count']=1000;del m['profile_2_ms']
        with self.assertRaises(KeyError):e.scale_metrics(self.write_markers(m),1000)

    def test_markers_reject_duplicate_nonfinite(self):
        path=self.write_markers({'x':1});path.write_text(path.read_text()+'BENCH\tx\t2\n')
        with self.assertRaises(ValueError):e.markers(path)
        with self.assertRaises(ValueError):e.markers(self.write_markers({'x':float('nan')}))

    def test_scenario_separates_idle_and_release_samples(self):
        m=dict(catalog_count=1000,completed_cycles=2,profile_roundtrip=1,first_interactive_ms=500,idle_start_ms=2000,idle_end_ms=14000,
               cycle_1_session_ms=10000,cycle_1_released_ms=25000,cycle_2_session_ms=10000,cycle_2_released_ms=38000)
        rows=[dict(elapsed_s=i,pss_kib=1000+i,rss_kib=2000+i,threads=5,fds=10,cpu_percent_one_core=2) for i in range(42)]
        metrics=e.scenario_metrics(self.write_markers(m),rows,2,12,b.resource_metrics)
        self.assertEqual(metrics['post_release_pss_kib_last_minus_first'],13)
        self.assertEqual(metrics['library_idle_resource_samples'],11)
        m['completed_cycles']=1
        with self.assertRaises(ValueError):e.scenario_metrics(self.write_markers(m),rows,2,12,b.resource_metrics)

    def test_audio_phases_and_soak_progress(self):
        path=self.root/'audio_clock.csv';fields=['callback_ns','source_start','source_end','playing','mapping_residual_ms','continuity_ms']
        with path.open('w',newline='') as f:
            writer=csv.DictWriter(f,fieldnames=fields);writer.writeheader()
            for i in range(301):writer.writerow(dict(callback_ns=i*100000000,source_start=i*4800,source_end=(i+1)*4800,playing=1,mapping_residual_ms=.1,continuity_ms=18 if i==1 else .01))
        m=e.audio_phases(self.root,30,True);self.assertEqual(m['startup_continuity_ms_max'],18);self.assertEqual(m['steady_continuity_ms_max'],.01);self.assertEqual(m['soak_30min_qualified'],0)
        with self.assertRaisesRegex(ValueError,'continuous'):e.audio_phases(self.root,1800,True)

    def test_capture_pacing_and_legacy_summary(self):
        d=self.root; (d/'frames.csv').write_text('elapsed_ms,interval_ms,work_ms,present_ms,note_render_ms\n'+''.join(f'{i*4.17},4.17,1,1,1\n' for i in range(4800)))
        (d/'capture.txt').write_text('dropped_frames=0\ndropped_inputs=0\n')
        (d/'environment.txt').write_text('fps_cap=240\nrequested_vsync=false\nactual_vsync=Some(0)\nanimate=true\n')
        b.dump(d/'summary.json',dict(interval_ms={'n':4000},fps_from_valid_intervals=240,work_ms={},present_ms={},note_render_ms={}))
        m,_=b.capture_metrics(d,'renderer',20,False,240);self.assertEqual(m['long_frames_over_1_5x_budget'],0);self.assertNotIn('long_frames_over_12_5ms',m)
        with self.assertRaises(ValueError):b.capture_metrics(d,'renderer',20,False,120)

if __name__=='__main__':unittest.main()
