"""Tests for the headless R4-B comparison and trace reader."""
import csv
import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('autoplay_regression', Path(__file__).resolve().parents[1]/'diagnostics/autoplay-regression.py')
auto = importlib.util.module_from_spec(spec)
spec.loader.exec_module(auto)


class AutoplayRegressionTests(unittest.TestCase):
    def test_fixture_has_exact_anomalies_and_rate_controls(self):
        rows=auto.rows(auto.FIXTURE)
        self.assertEqual(len(rows),54)
        self.assertEqual(sum(r['perfect']=='false' for r in rows),27)
        self.assertEqual(len({(r['path'],r['chart']) for r in rows}),18)
        self.assertEqual(len({(r['path'],r['chart'],r['rate']) for r in rows}),54)
        self.assertTrue(all(not Path(r['path']).is_absolute() and '..' not in Path(r['path']).parts for r in rows))

    def test_per_note_compare_cannot_hide_regression(self):
        old={(1,'head'):100,(2,'mine'):0}
        self.assertEqual(auto.compare(old,{(1,'head'):0,(2,'mine'):0}),1)
        with self.assertRaisesRegex(ValueError,'regression'):
            auto.compare(old,{(1,'head'):0,(2,'mine'):1})
        with self.assertRaisesRegex(ValueError,'sets changed'):
            auto.compare(old,{(1,'head'):0})

    def test_trace_reader(self):
        fields=['record','call','source_us','real_us','lane','down','accepted','note','row','note_kind','hit_source_us','tail_source_us','judgment','offset_real_us']
        with tempfile.TemporaryDirectory() as d:
            p=Path(d)/'trace.tsv'
            with p.open('w',newline='') as f:
                w=csv.writer(f,delimiter='\t');w.writerow(fields)
                w.writerow(['edge',0,0,0,0,'true','true','','','','','','',''])
                w.writerow(['judgment',0,0,0,0,'','',1,0,'Tap',0,'','W1',0])
                w.writerow(['judgment',1,100,100,0,'','',2,48,'Mine',100,'','MineAvoided',''])
            self.assertEqual(auto.outcome(p),{(1,'head'):0,(2,'mine'):0})
            baseline=dict(w1='1',w2='0',w3='0',w4='0',w5='0',miss='0',held='0',dropped='0',mines_hit='0',mines_avoided='1')
            self.assertEqual(auto.outcome(p,baseline),auto.outcome(p))
            with self.assertRaisesRegex(ValueError,'counts differ'):
                auto.outcome(p,{**baseline,'w1':'0'})
            with p.open('a') as f:f.write('judgment\tbroken\n')
            with self.assertRaisesRegex(ValueError,'malformed'):
                auto.outcome(p)

    def test_summary_rejects_control_regression(self):
        old=next(r for r in auto.rows(auto.FIXTURE) if r['perfect']=='true')
        auto.compare_summary(old,old)
        with self.assertRaisesRegex(ValueError,'regression'):
            auto.compare_summary(old,{**old,'w1':str(int(old['w1'])-1)})
        with self.assertRaisesRegex(ValueError,'no longer perfect'):
            auto.compare_summary(old,{**old,'perfect':'false'})


if __name__=='__main__':
    unittest.main()
