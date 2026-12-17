"""Release-gate tests do not need Rust, FFmpeg or a display."""
import argparse
import contextlib
import io
import json
import os
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import validate as v


class ValidateTests(unittest.TestCase):
    def setUp(self):
        t=tempfile.TemporaryDirectory(); self.addCleanup(t.cleanup); self.root=Path(t.name)

    def test_scan_requires_real_coverage(self):
        self.assertEqual(v.scan_counts('Autoplay rate=1 files=500 charts=510 ok=510 imperfect=3 errors=0'),(500,510))
        for text in ('files=0 charts=0 ok=0 errors=0','files=500 charts=0 ok=0 errors=0',
                     'files=2 charts=2 ok=1 errors=1','no summary','files=2 charts=2 ok=2 errors=0\nfiles=2 charts=2 ok=2 errors=0'):
            with self.assertRaises(ValueError): v.scan_counts(text)

    def test_library_requires_reuse_and_entries(self):
        a=dict(roots_ok='1',roots_failed='0',files_seen='2',diagnostics_new='0',charts_compiled='2')
        b=dict(a,files_reused='2',charts_compiled='0',files_parsed='0',msd_calculated='0')
        v.check_library([a],[b],[{'msd':'1'},{'msd':'2'}],[])
        with self.assertRaises(ValueError): v.check_library([a],[dict(b,files_reused='1')],[{'msd':'1'},{'msd':'2'}],[])
        with self.assertRaises(ValueError): v.check_library([a],[b],[{'msd':'1'}],[])

    def test_isolation_and_fixtures(self):
        env=v.isolated(self.root/'isolated',{'HOME':'/not-touched','XDG_DATA_HOME':'/personal','QUATRILL_DEBUG_RESULTS':'1'})
        self.assertEqual(env['HOME'],'/not-touched')
        self.assertNotIn('QUATRILL_DEBUG_RESULTS',env)
        for name in ('CONFIG','DATA','CACHE','STATE'):
            self.assertTrue(Path(env[f'XDG_{name}_HOME']).is_dir())
        songs=v.fixtures(self.root/'fixtures')
        self.assertEqual(len(list(songs.rglob('*.sm'))),1)
        self.assertEqual(len(list(songs.rglob('*.ssc'))),1)

    def test_full_gate_requires_format_and_coverage(self):
        for expected,missing,failed in [(0,False,False),(2,True,False),(1,False,True)]:
            out=self.root/str(expected);out.mkdir();g=v.Gate(out,{})
            with contextlib.redirect_stdout(io.StringIO()):
                for name in v.FULL:
                    if missing and name=='real-charts': continue
                    g.record(name,'FAIL' if failed and name=='format' else 'PASS','fixture')
                self.assertEqual(g.report(),expected)
            data=json.loads((out/'validation.json').read_text())
            self.assertEqual(data['status'],{0:'PASS',1:'FAIL',2:'INCOMPLETE'}[expected])
            if missing:self.assertEqual(data['stages']['real-charts']['status'],'UNVERIFIED')

    def test_scopes_do_not_claim_release_pass(self):
        self.assertNotIn('clippy', v.QUICK)
        self.assertIn('format', v.QUICK)
        self.assertIn('real-charts', v.FULL)
        self.assertEqual(v.selection('case','library',[self.root]), ('tooling','release','real-library'))
        self.assertEqual(v.selection('case','charts',[]), ('tooling','release','synthetic-charts'))
        g=v.Gate(self.root,{},v.QUICK,'quick')
        with contextlib.redirect_stdout(io.StringIO()):
            for name in v.QUICK: g.record(name,'PASS','fixture')
            self.assertEqual(g.report(),0)
        data=json.loads((self.root/'validation.json').read_text())
        self.assertFalse(data['release_gate_passed'])
        self.assertEqual(set(data['stages']),set(v.QUICK))

    def test_targeted_format_dispatch_does_not_build_or_run_other_checks(self):
        g=v.Gate(self.root,{},v.selection('case','format',[]),'case:format')
        with patch.object(g,'command',return_value=self.root) as cmd, contextlib.redirect_stdout(io.StringIO()):
            v.execute(g,argparse.Namespace(songs=[],max_files=500))
            self.assertEqual(g.report(),0)
        self.assertEqual([c.args[:2] for c in cmd.call_args_list],[('tooling','check-env'),('format','check')])
        self.assertEqual(cmd.call_args.args[2],v.FMT)
        self.assertNotIn('--all',v.FMT)

    def test_timeout_nonzero_and_archive_excludes_data(self):
        g=v.Gate(self.root,dict(os.environ)); (self.root/'isolated').mkdir(); (self.root/'isolated'/'scores.db').write_text('not shared')
        with contextlib.redirect_stdout(io.StringIO()):
            g.stage('cli',lambda:g.command('cli','timeout',[sys.executable,'-c','import time;time.sleep(10)'],.15))
            g.stage('workspace',lambda:g.command('workspace','failure',[sys.executable,'-c','raise SystemExit(7)'],2))
            self.assertEqual(g.report(),1)
        self.assertEqual(g.results['cli']['status'],'FAIL')
        self.assertEqual(g.results['workspace']['status'],'FAIL')
        with tarfile.open(self.root/'results.tar.gz') as f:
            names=f.getnames(); self.assertIn('logs/cli/timeout/result.json',names);self.assertNotIn('isolated/scores.db',names)


if __name__=='__main__': unittest.main()
