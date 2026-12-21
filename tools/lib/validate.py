"""Release correctness gate. Reuse existing tests; never launch benchmarks by default."""
import argparse
import csv
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tarfile
import time
from pathlib import Path

def run(args, directory, env, timeout):
    """Run correctness checks independently of Linux benchmark sampling."""
    cmd = [str(a) for a in args]
    if cmd[0] == 'bash' and os.name == 'nt':
        cmd[0] = os.environ.get('QUATRILL_CI_BASH', 'bash')
    start = time.monotonic()
    expired = False
    with (directory/'stdout.log').open('wb') as stdout, (directory/'stderr.log').open('wb') as stderr:
        proc = subprocess.Popen(cmd, env=env, stdin=subprocess.DEVNULL, stdout=stdout,
                                stderr=stderr, start_new_session=os.name != 'nt')
        try:
            proc.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            expired = True
        finally:
            if proc.poll() is None:
                if os.name == 'nt':
                    subprocess.run(['taskkill', '/F', '/T', '/PID', str(proc.pid)], check=False)
                else:
                    try:
                        os.killpg(proc.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                proc.kill()
                proc.wait()
    return dict(exit_code=proc.returncode, timed_out=expired, command=cmd,
                wall_s=round(time.monotonic()-start, 3)), []


ROOT = Path(__file__).resolve().parents[2]

# All selected stages are required; a subset never certifies a release.
STAGES = {
    'tooling': True, 'workspace': True, 'release': True, 'cli': True,
    'python': True, 'media': True, 'synthetic-charts': True, 'synthetic-library': True,
    'real-charts': True, 'clippy': True, 'format': True, 'real-library': True,
}

CI = ('tooling', 'workspace', 'media', 'clippy', 'release', 'cli', 'synthetic-charts', 'synthetic-library')
QUICK = ('tooling', 'python', 'workspace', 'release', 'format', 'cli')
FULL = (*QUICK, 'media', 'clippy', 'synthetic-charts', 'synthetic-library', 'real-charts')
TARGETS = ('charts', 'library', 'media', 'clippy', 'format', 'cli')
FMT = ['cargo', 'fmt', '-p', 'quatrill-app', '-p', 'quatrill-core', '-p', 'quatrill-content', '-p', 'quatrill-media', '--', '--check']


def selection(mode, case, songs):
    if mode == 'ci': return CI
    if mode == 'quick': return QUICK
    if mode == 'full': return FULL
    stages = {'charts': ('real-charts' if songs else 'synthetic-charts',),
              'library': ('real-library' if songs else 'synthetic-library',),
              'media': ('media',), 'clippy': ('clippy',), 'format': ('format',), 'cli': ('cli',)}
    return (
        'tooling', *(['release'] if case in ('charts', 'library', 'cli') else []), *stages[case])


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + '\n')


def isolated(root, base):
    env = dict(base)
    for name in ('CONFIG', 'DATA', 'CACHE', 'STATE'):
        path = root / name.lower()
        path.mkdir(parents=True, exist_ok=True)
        env[f'XDG_{name}_HOME'] = str(path)
    # Explicit invalid drivers protect the headless CLI from accidental GUI dispatch.
    env.update(SDL_VIDEO_DRIVER='quatrill-invalid', SDL_VIDEODRIVER='quatrill-invalid',
               SDL_AUDIO_DRIVER='quatrill-invalid', NO_COLOR='1', CARGO_TERM_COLOR='never')
    for key in list(env):
        if key.startswith('QUATRILL_'):
            env.pop(key)
    return env


def scan_counts(text):
    """Require an actual nonempty corpus; chartcheck exits zero for an empty tree."""
    matches = re.findall(r'\bfiles=(\d+) charts=(\d+) ok=(\d+).*?\berrors=(\d+)', text)
    if len(matches) != 1:
        raise ValueError('missing or ambiguous chartcheck summary')
    files, charts, ok, errors = map(int, matches[0])
    if files == 0 or charts == 0 or ok != charts or errors:
        raise ValueError(f'incomplete chart coverage: {files=} {charts=} {ok=} {errors=}')
    return files, charts


def read_tsv(path):
    with path.open(newline='') as f:
        return list(csv.DictReader(f, delimiter='\t'))


def check_library(cold, warm, entries, diagnostics):
    if len(cold) != 1 or len(warm) != 1:
        raise ValueError('missing library scan summary')
    a, b = cold[0], warm[0]
    for row in (a, b):
        if int(row['roots_ok']) != 1 or int(row['roots_failed']) or int(row['files_seen']) != 2 or int(row['diagnostics_new']):
            raise ValueError('unexpected synthetic library coverage or diagnostic')
    if int(a['charts_compiled']) != 2 or int(b['files_reused']) != 2 or any(int(b[k]) for k in ('files_parsed','msd_calculated','charts_compiled')):
        raise ValueError('cold/warm library invariants failed')
    if len(entries) != 2 or any(not e['msd'] for e in entries) or diagnostics:
        raise ValueError('unexpected library entries, MSD or diagnostics')


def fixtures(root):
    songs = root / 'Songs'
    rows = '1000\n0100\n0010\n0001'
    measures = ',\n'.join([rows]*8)
    for name, ext, bpm in [('SM', 'sm', 120), ('SSC', 'ssc', 150)]:
        directory = songs / 'Pack' / name
        directory.mkdir(parents=True)
        common = f'#TITLE:{name};#ARTIST:Quatrill;#MUSIC:missing.wav;#OFFSET:0;#BPMS:0={bpm};'
        if ext == 'sm':
            content = common + '#NOTES:dance-single::Easy:3:0,0,0,0,0:\n' + measures + '\n;'
        else:
            content = '#VERSION:0.83;' + common + '#NOTEDATA:;#STEPSTYPE:dance-single;#DIFFICULTY:Easy;#METER:3;#NOTES:\n' + measures + '\n;'
        (directory / ('chart.' + ext)).write_text(content)
    return songs


class Gate:
    def __init__(self, out, env, selected=FULL, scope='full'):
        self.out, self.env, self.results = out, env, {}
        self.selected, self.scope = selected, scope

    def record(self, name, status, reason):
        self.results[name] = dict(status=status, required=STAGES[name], reason=reason)
        print(f'{status:10} {name}: {reason}', flush=True)

    def command(self, stage, name, args, timeout=900, expected=0, env=None):
        directory = self.out/'logs'/stage/name
        directory.mkdir(parents=True, exist_ok=True)
        write_json(directory/'command.json', {'command': [str(x) for x in args], 'timeout_s': timeout, 'expected_exit': expected})
        result, _ = run(args, directory, env or self.env, timeout)
        write_json(directory/'result.json', result)
        if result['timed_out'] or result['exit_code'] != expected:
            raise ValueError(f'{name}: exit {result["exit_code"]}, timeout={result["timed_out"]}; see logs/{stage}/{name}')
        return directory

    def stage(self, name, function):
        if name not in self.selected:
            return
        start = time.monotonic()
        try:
            reason = function()
            self.record(name, 'PASS', reason or 'completed')
        except CoverageGap as exc:
            self.record(name, 'UNVERIFIED', str(exc))
        except (OSError, ValueError, KeyError, subprocess.SubprocessError) as exc:
            self.record(name, 'FAIL', str(exc))
        self.results[name]['seconds'] = round(time.monotonic() - start, 3)

    def report(self):
        for name in self.selected:
            if name not in self.results:
                self.record(name, 'UNVERIFIED', 'not reached or interrupted')
        # Required UNVERIFIED is distinct from a tested failure, but cannot certify release.
        failed = any(r['required'] and r['status']=='FAIL' for r in self.results.values())
        incomplete = any(r['required'] and r['status']!='PASS' for r in self.results.values())
        status = 'FAIL' if failed else 'INCOMPLETE' if incomplete else 'PASS'
        write_json(self.out/'validation.json', {'status':status, 'scope':self.scope, 'release_gate_passed':self.scope=='full' and status=='PASS', 'stages':self.results})
        with (self.out/'status.tsv').open('w', newline='') as f:
            w=csv.writer(f,delimiter='\t'); w.writerow(['stage','status','required','reason'])
            for name,r in self.results.items(): w.writerow([name,r['status'],r['required'],r['reason']])
        lines = ['# Quatrill validation', '', f'**{self.scope} validation: {status}**', '',
                 '| Stage | Status | Policy | Seconds | Evidence / reason |', '|---|---|---|---:|---|']
        for name,r in self.results.items():
            reason=r['reason'].replace('|','\\|').replace('\n',' ')
            lines.append(f'| {name} | {r["status"]} | {"required" if r["required"] else "advisory"} | {r.get("seconds", "-")} | {reason} |')
        lines += ['', '## Outside this automated gate', '',
                  '- Full/Quick benchmark and 30-minute Soak: separate performance evidence.',
                  '- Native Etterna oracle: not rerun; committed v527 golden fixtures run in workspace tests. Full parity is not certified.',
                  '- Real audio/display backends, graphical Replay navigation and visual/subjective acceptance: UNVERIFIED by this headless run.',
                  '- Quick and targeted PASS apply only to selected stages, never to the full release gate.',
                  '- See docs/Validation_Coverage.md for feature-level coverage and remaining gaps. Automated PASS is not RC approval.']
        (self.out/'report.md').write_text('\n'.join(lines)+'\n')
        (self.out/'status.txt').write_text(status+'\n')
        # Explicit allowlist: no generated database, fixtures, personal data or source diff.
        with tarfile.open(self.out/'results.tar.gz','w:gz') as archive:
            for path in sorted(self.out.rglob('*')):
                rel=path.relative_to(self.out)
                if path.is_file() and not path.is_symlink() and (rel.parts[0]=='logs' or str(rel) in ('validation.json','status.tsv','status.txt','report.md','environment.json')):
                    archive.add(path,arcname=str(rel),recursive=False)
        print(f'Report: {self.out}/report.md\nShare: {self.out}/results.tar.gz', flush=True)
        return 1 if failed else 2 if incomplete else 0


class CoverageGap(Exception):
    pass


def source_digest():
    # Include untracked Rust/source tooling files, not personal data or build output.
    h=hashlib.sha256()
    paths=[ROOT/'Cargo.toml',ROOT/'Cargo.lock',ROOT/'rust-toolchain.toml']
    for folder in ('crates','vendor','tools','tests','assets'):
        paths.extend(p for p in (ROOT/folder).rglob('*') if p.is_file() and not p.is_symlink() and '__pycache__' not in p.parts and '.git' not in p.parts and 'target' not in p.parts)
    for p in sorted(paths):
        h.update(str(p.relative_to(ROOT)).encode()+b'\0')
        h.update(hashlib.sha256(p.read_bytes()).digest())
    return h.hexdigest()


def environment(out):
    def get(args):
        try:
            p=subprocess.run(args, capture_output=True, text=True, timeout=30, check=False)
            return {'exit':p.returncode,'stdout':p.stdout.strip(),'stderr':p.stderr.strip()}
        except (OSError, subprocess.SubprocessError) as exc:
            return {'error':str(exc)}
    write_json(out/'environment.json', {
        'head':get(['git','rev-parse','HEAD']), 'status':get(['git','status','--short']),
        'tracked_diff':get(['git','diff','--stat','HEAD']),
        'lock_sha256':hashlib.sha256((ROOT/'Cargo.lock').read_bytes()).hexdigest(), 'source_tree_sha256':source_digest(),
        'rustc':get(['rustc','-Vv']), 'cargo':get(['cargo','-V']), 'system':get(['uname','-sm']),
        'session':os.environ.get('XDG_SESSION_TYPE'), 'rustflags':os.environ.get('RUSTFLAGS'),
        'cargo_encoded_rustflags':os.environ.get('CARGO_ENCODED_RUSTFLAGS'), 'cargo_target_dir':os.environ.get('CARGO_TARGET_DIR'),
    })


def execute(g, args):
    g.stage('tooling', lambda: g.command('tooling','check-env',(['cargo','-V'] if g.scope=='ci' else ['bash','tools/check-env.sh']),60) and 'Rust/native prerequisites')
    g.stage('python', lambda: g.command('python','unittest',[sys.executable,'-B','-m','unittest','discover','-s','tools/lib','-p','test_*.py','-v'],180) and 'benchmark and validation tool tests')
    if g.results['tooling']['status']!='PASS':
        return
    g.stage('workspace', lambda: g.command('workspace','tests',['cargo','test','--locked','--workspace'],1800) and 'workspace tests including committed golden fixtures')
    binary_packages = {'quatrill':'quatrill-app', 'chartcheck':'quatrill-content', 'librarycheck':'quatrill-content'}
    names = ('quatrill','chartcheck','librarycheck') if g.scope in ('quick','full','ci') else (
        ('chartcheck',) if g.scope=='case:charts' else ('librarycheck',) if g.scope=='case:library' else ('quatrill',))
    build=['cargo','build','--locked','--release']
    if g.scope in ('quick','full','ci'):
        build+=['--workspace','--bins']
    else:
        build+=['-p',binary_packages[names[0]],'--bin',names[0]]
    g.stage('release', lambda: g.command('release','build',build,1800,env=os.environ.copy()) and 'locked release binaries')
    def media():
        if not shutil.which('ffmpeg'):
            raise CoverageGap('FFmpeg unavailable; external decode fixtures not run')
        g.command('media','formats',[sys.executable,'packaging/verify-ffmpeg.py','--system'],180)
        d=g.command('media','fixtures',['cargo','test','--locked','-p','quatrill-media','ffmpeg_fixture','--','--ignored','--color','never','--test-threads=1'],300)
        text=(d/'stdout.log').read_text()
        for test in ('source::tests::ffmpeg_fixture','frame::tests::ffmpeg_fixture_rgba'):
            if not re.search(r'^test '+re.escape(test)+r'\s+\.\.\. ok$',text,re.M): raise ValueError('missing passed fixture: '+test)
        d=g.command('media','avatar',['cargo','test','--locked','-p','quatrill-app','--bin','quatrill','configured_image_decodes_without_modifying_source','--','--ignored','--color','never','--test-threads=1'],300)
        text=(d/'stdout.log').read_text()
        test='ui::profile::avatar::tests::configured_image_decodes_without_modifying_source'
        if not re.search(r'^test '+re.escape(test)+r'\s+\.\.\. ok$',text,re.M): raise ValueError('missing passed fixture: '+test)
        return 'audio, RGBA and configured avatar FFmpeg fixtures passed'
    g.stage('media',media)
    g.stage('clippy',lambda: g.command('clippy','lint',['cargo','clippy','--locked','--workspace','--all-targets'],900) and 'Clippy completed; warnings retained in log (not -D warnings)')
    g.stage('format',lambda: g.command('format','check',FMT,120) and 'rustfmt check')
    if 'release' not in g.selected or g.results['release']['status']!='PASS': return
    # Resolve actual release target directory, including Cargo config overrides.
    try:
        meta=g.command('release','metadata',['cargo','metadata','--locked','--no-deps','--format-version','1'],60,env=os.environ.copy())
        target=Path(json.loads((meta/'stdout.log').read_text())['target_directory'])/'release'
    except (OSError,ValueError,KeyError) as exc:
        g.record('release','FAIL',f'cannot resolve release binaries: {exc}'); return
    suffix = '.exe' if os.name == 'nt' else ''
    names = tuple(name + suffix for name in names)
    for name in names:
        if not os.access(target/name,os.X_OK):
            g.record('release','FAIL',f'missing release binary: {name}'); return
    info=json.loads((g.out/'environment.json').read_text())
    info['release_binary_sha256']={name:hashlib.sha256((target/name).read_bytes()).hexdigest() for name in names}
    write_json(g.out/'environment.json',info)
    def cli():
        try:
            g.command('cli','dispatch',['bash','tools/lib/check-cli.sh',target/('quatrill'+suffix),g.out/'isolated'],120)
            if g.scope in ('ci', 'full'):
                g.command('cli','media-check',[target/('quatrill'+suffix),'dev','media-check',
                                               ROOT/'tests/fixtures/media'],240)
        finally:
            # Preserve detailed CLI evidence even on failure; never archive its DB or fixture.
            source=g.out/'isolated'/'cli'
            evidence=g.out/'logs'/'cli'/'cases'; evidence.mkdir(parents=True,exist_ok=True)
            if source.is_dir():
                for p in source.iterdir():
                    if p.is_file() and (p.name=='status.tsv' or p.suffix in ('.stdout','.stderr')):
                        shutil.copyfile(p,evidence/p.name)
        return 'headless dispatch, exit codes, color and isolated analytics'
    g.stage('cli',cli)
    songs=fixtures(g.out/'fixtures') if any(n in g.selected for n in ('synthetic-charts','synthetic-library')) else None
    def scans(stage, root, limit):
        counts=[]
        for name,cmd in [('parse','scan'),('msd','scan-msd'),('auto-08x','scan-auto'),('auto-1x','scan-auto'),('auto-15x','scan-auto')]:
            extra={'auto-08x':['0.8'],'auto-1x':['1.0'],'auto-15x':['1.5']}.get(name,[])
            d=g.command(stage,name,[target/('chartcheck'+suffix),cmd,root,limit,*extra],900)
            counts.append(scan_counts((d/'stderr.log').read_text()))
            if stage=='synthetic-charts' and cmd=='scan-auto':
                rows=read_tsv(d/'stdout.log')
                if len(rows)!=2 or any(r['perfect']!='true' for r in rows):
                    raise ValueError('synthetic tap autoplay must be perfect')
        if len(set(counts))!=1: raise ValueError('chart coverage differs across scans')
        return counts[0]
    def synthetic():
        if scans('synthetic-charts',songs,2)!=(2,2): raise ValueError('expected two 4K fixtures')
        return 'SM and SSC, MSD, autoplay settlement at 0.8x/1x/1.5x'
    g.stage('synthetic-charts',synthetic)
    def library():
        base=[target/('librarycheck'+suffix),'--db',g.out/'isolated'/'library.db']
        d=[g.command('synthetic-library',name,[*base,*cmd],120) for name,cmd in [('cold',['scan',songs]),('warm',['scan']),('list',['list']),('errors',['errors'])]]
        check_library(*(read_tsv(p/'stdout.log') for p in d))
        return 'two charts compiled; warm cache reuses both; no diagnostics'
    g.stage('synthetic-library',library)
    def real():
        if not args.songs: raise CoverageGap('no --songs provided; real chart compatibility not tested')
        files,charts=scans('real-charts',args.songs[0],args.max_files)
        if g.scope=='full' and min(files,charts)<500: raise CoverageGap(f'{files} files / {charts} charts passed, below 500-file and 500-chart release coverage target')
        return f'{files} files / {charts} 4K charts, parse/MSD/autoplay scans at three rates; not independent Etterna parity'
    g.stage('real-charts',real)
    def real_library():
        base=[target/('librarycheck'+suffix),'--db',g.out/'isolated'/'real-library.db']
        d=[g.command('real-library',name,[*base,*cmd],900) for name,cmd in
           [('cold',['scan',*args.songs]),('warm',['scan']),('list',['list']),('errors',['errors'])]]
        a,b,entries,diagnostics=(read_tsv(p/'stdout.log') for p in d)
        if len(a)!=1 or len(b)!=1: raise ValueError('missing library scan summary')
        a,b=a[0],b[0]
        if int(a['files_seen'])<=0 or int(a['charts_compiled'])<=0 or not entries:
            raise ValueError('empty real library')
        if any(int(r['roots_failed']) for r in (a,b)) or int(a['roots_ok'])!=len(args.songs):
            raise ValueError('library root failure')
        if a['files_seen']!=b['files_seen'] or b['files_reused']!=b['files_seen'] or any(int(b[k]) for k in ('files_parsed','msd_calculated','charts_compiled')):
            raise ValueError('real library warm cache not fully reused')
        return f"{a['files_seen']} files / {len(entries)} entries; {len(diagnostics)} diagnostics (see logs); warm cache reused"
    g.stage('real-library',real_library)


def main():
    parser=argparse.ArgumentParser(description='Headless correctness validation; no performance captures')
    modes=parser.add_mutually_exclusive_group()
    modes.add_argument('--ci', action='store_const', const='ci', dest='mode')
    modes.add_argument('--quick', action='store_const', const='quick', dest='mode')
    modes.add_argument('--full', action='store_const', const='full', dest='mode')
    modes.add_argument('--case', choices=TARGETS, help='one targeted check')
    parser.add_argument('--songs',type=Path,action='append',default=[],help='read-only Songs root; repeatable for library case')
    parser.add_argument('--max-files',type=int,default=500,help='limit real corpus scans (default 500)')
    parser.add_argument('--output',type=Path,help='new output directory')
    args=parser.parse_args()
    if args.max_files<1: parser.error('max-files must be positive')
    args.mode=args.mode or ('case' if args.case else 'full')
    args.songs=[p.resolve() for p in args.songs]
    if any(not p.is_dir() for p in args.songs): parser.error('Songs root missing')
    if len(args.songs)>1 and args.case!='library': parser.error('multiple Songs roots require --case library')
    if args.songs and args.mode!='full' and args.case not in ('charts','library'): parser.error('--songs requires full, charts or library validation')
    out=(args.output or ROOT/'benchmark-output'/f'validate-{time.strftime("%Y%m%d-%H%M%S")}-{os.getpid()}').resolve()
    if any(out==p or p in out.parents for p in args.songs): parser.error('output must be outside Songs')
    try: out.mkdir(parents=True,exist_ok=False)
    except OSError as exc: parser.error(f'choose new output directory: {exc}')
    def interrupt(*_): raise KeyboardInterrupt
    signal.signal(signal.SIGTERM,interrupt)
    g=Gate(out,isolated(out/'isolated',os.environ),selection(args.mode,args.case,args.songs),
           f'case:{args.case}' if args.case else args.mode)
    try:
        environment(out)
        execute(g,args)
    except KeyboardInterrupt:
        print('Interrupted: writing incomplete report',file=sys.stderr)
    except (OSError,ValueError,KeyError,subprocess.SubprocessError) as exc:
        print(f'Validation interrupted by error: {exc}',file=sys.stderr)
    return g.report()


if __name__=='__main__':
    os.chdir(ROOT)
    sys.exit(main())
