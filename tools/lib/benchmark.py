#!/usr/bin/env python3
"""Benchmark coordinator, Python standard library only."""
import argparse
import csv
import hashlib
import json
import math
import os
import platform
import re
import shutil
import signal
import statistics
import sqlite3
import subprocess
import sys
import time
import tarfile
from pathlib import Path

from benchmark_fixture import make
from benchmark_process import run, MEMORY_FIELDS
import benchmark_extended as ext

ROOT = Path(__file__).resolve().parents[2]
QUICK = ('binary', 'renderer', 'idle', 'gameplay', 'audio', 'library')
ALL = (*QUICK, *ext.FULL, 'soak')
CASES = (*ALL, 'pace-120')
PACE = {'pace-60', 'pace-120', 'pace-144', 'pace-240', 'pace-vsync'}
GRAPHICAL = {'renderer', 'idle', 'gameplay', 'audio', *ext.MATRIX, *ext.SCENARIOS, 'soak', 'pace-120'}
SCHEMA = 2


def dump(path, value):
    path.write_text(json.dumps(value, indent=2, allow_nan=False) + '\n', encoding='utf-8')


def read_kv(path):
    return dict(line.split('=', 1) for line in path.read_text().splitlines() if '=' in line)


def read_rows(path, delimiter=','):
    with path.open() as f:
        return list(csv.DictReader(f, delimiter=delimiter))


def output(command, env=None):
    try:
        return subprocess.run(command, env=env, capture_output=True, text=True, timeout=10, check=True).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return None


def finite(value):
    return isinstance(value, (int, float)) and math.isfinite(value)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def resource_metrics(rows):
    warm = [r for r in rows if r['elapsed_s'] >= 2]
    result = {'resource_samples': len(rows), 'resource_warm_samples': len(warm)}
    for key in ('rss_kib', 'pss_kib', 'threads', 'fds', 'cpu_percent_one_core', *MEMORY_FIELDS):
        all_values = [r[key] for r in rows if finite(r.get(key))]
        values = [r[key] for r in warm if finite(r.get(key))]
        if all_values:
            result[key+'_peak'] = max(all_values)
        if values:
            result[key+'_warm_median'] = statistics.median(values)
    for key in ('rss_kib','pss_kib','threads','fds'):
        values=[r[key] for r in warm if finite(r.get(key))]
        if len(values)>=6:
            n=min(10,len(values)//3)
            result[key+'_end_minus_start']=statistics.median(values[-n:])-statistics.median(values[:n])
    return result


def capture_metrics(directory, kind, seconds, synthetic_gameplay, fps=120, vsync=False, soak=False):
    frames = read_rows(directory / 'frames.csv')
    capture = read_kv(directory / 'capture.txt')
    require(capture.get('dropped_frames') == '0' and capture.get('dropped_inputs') == '0', 'capture dropped rows')
    require(frames, 'no frames captured')
    summary = json.loads((directory / 'summary.json').read_text())
    actual = read_kv(directory / 'environment.txt')
    require(actual.get('fps_cap') == str(fps) and actual.get('requested_vsync') == str(vsync).lower(), 'unexpected pacing settings')
    require(actual.get('actual_vsync') == f'Some({int(vsync)})', 'requested vsync could not be verified')
    span = max(float(row['elapsed_ms']) for row in frames) / 1000
    result = {'frames': len(frames), 'frame_span_s': span}
    if kind != 'idle':
        require(span >= seconds*.9, 'short frame capture')
        require(summary['interval_ms']['n'] >= 60 and finite(summary['fps_from_valid_intervals'])
                and summary['fps_from_valid_intervals'] > 0, 'insufficient continuous frame intervals')
        result['fps'] = summary['fps_from_valid_intervals']
        for key in ('interval_ms', 'work_ms', 'present_ms', 'note_render_ms'):
            for stat in ('n', 'mean', 'p50', 'p95', 'p99', 'max'):
                val = summary[key].get(stat)
                if finite(val):
                    result[key+'_'+stat] = val
        if fps==120 and not vsync:
            result['long_frames_over_12_5ms'] = sum(float(r['interval_ms']) > 12.5 for r in frames if float(r['elapsed_ms']) >= 2000)
        if fps:
            result['long_frames_over_1_5x_budget']=sum(float(r['interval_ms'])>1500/fps for r in frames if float(r['elapsed_ms'])>=2000)
        startup=[float(r['interval_ms']) for r in frames if float(r['elapsed_ms'])<2000 and float(r['interval_ms'])>0]
        if startup: result['startup_interval_max_ms']=max(startup)
        if soak: require(span>=seconds*.98,'soak frame capture ended early')
    else:
        # Event-driven capture has no meaningful continuous FPS or frame span.
        require(actual.get('animate') == 'false', 'idle renderer unexpectedly animating')
    if kind in ('gameplay', 'audio'):
        audio = json.loads((directory / 'audio-summary.json').read_text())
        require(audio['duration_s'] >= seconds*.75, 'short audio callback capture')
        for key in ('stream_errors', 'clock_drops', 'command_drops', 'hit_drops'):
            require(audio['counters'].get(key) == 0, f'audio {key} nonzero or unknown')
        for key in ('mapping_abs_residual_ms', 'continuity_abs_residual_ms', 'predicted_playback_lead_ms'):
            require(audio.get(key) and audio[key]['n'] > 0, f'missing audio {key}')
            result[key+'_p99'] = audio[key]['p99']
        result.update(audio_duration_s=audio['duration_s'], audio_callback_rows=audio['callback_rows'])
        if 'callbacks' in audio['counters']:
            require(audio['counters']['callbacks']==audio['callback_rows'],'audio row count mismatch')
        if (directory/'audio_clock.csv').exists():
            result.update(ext.audio_phases(directory,seconds,soak))
        elif soak: raise ValueError('soak audio CSV missing')
        for key, value in audio['counters'].items():
            result['audio_'+key] = value
        if finite(audio.get('mapping_offset_change_ms')):
            result['audio_mapping_offset_change_ms'] = audio['mapping_offset_change_ms']
    if kind == 'gameplay':
        require(actual.get('unattended') == 'true', 'unattended policy not confirmed')
        judgments = read_rows(directory / 'judgments.tsv', '\t')
        hits = [r for r in judgments if r['judgment'] in ('W1', 'W2', 'W3', 'W4', 'W5')]
        require(len(hits) >= 10, 'insufficient autoplay judgments')
        if synthetic_gameplay:
            require(max(int(r['real_us']) for r in hits)-min(int(r['real_us']) for r in hits) >= (seconds-5)*1e6,
                    'autoplay did not progress through the timed window')
        result['autoplay_hits'] = len(hits)
        judgment = read_kv(directory / 'judgment-summary.txt')
        require(judgment.get('autoplay') == 'true', 'capture was not autoplay')
        require(judgment.get('complete') == 'false', 'chart ended during capture; use a longer chart')
    return result, actual


def environment(out, args):
    cpu = next((line.split(':', 1)[1].strip() for line in Path('/proc/cpuinfo').read_text().splitlines()
                if line.startswith('model name')), None)
    keys = ('XDG_SESSION_TYPE', 'SDL_VIDEO_DRIVER', 'SDL_VIDEODRIVER', 'SDL_RENDER_DRIVER',
            'SDL_AUDIO_DRIVER', 'DISPLAY', 'WAYLAND_DISPLAY', 'RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS',
            'CARGO_TARGET_DIR', 'CARGO_BUILD_TARGET', 'PIPEWIRE_LATENCY', 'PULSE_LATENCY_MSEC', 'LIBGL_ALWAYS_SOFTWARE', 'MESA_LOADER_DRIVER_OVERRIDE')
    info = dict(schema=SCHEMA, commit=output(['git','rev-parse','HEAD']),
                git_status=output(['git','status','--short']), kernel=platform.release(), arch=platform.machine(),
                cpu=cpu, logical_cpus=os.cpu_count(), rustc=output(['rustc','-Vv']), cargo=output(['cargo','-V']),
                ffmpeg=output(['ffmpeg','-version']), env={key:os.environ.get(key) for key in keys},
                cargo_lock_sha256=hashlib.sha256((ROOT/'Cargo.lock').read_bytes()).hexdigest(),
                label=args.label, conditions=args.conditions, sample_interval_s=1, fps=120, gpu_utilization='UNVERIFIED',
                seconds=args.seconds, library_count=args.library_count, mode=args.mode, cycles=args.cycles, soak_seconds=args.soak_seconds,
                fps_override=args.fps, vsync_override=args.vsync, rate=args.rate, buffer=args.buffer, audio_file=str(args.audio_file) if args.audio_file else None,
                simfile=str(args.simfile) if args.simfile else None, chart=args.chart,
                songs=[str(p) for p in args.songs])
    diff = output(['git','diff','--binary','HEAD','--'])
    info['tracked_diff_sha256'] = hashlib.sha256(diff.encode()).hexdigest() if diff is not None else None
    dump(out/'environment.json', info)
    (out/'environment.txt').write_text('\n'.join(f'{k}={v}' for k,v in info.items())+'\n')
    return info


def report(out, info, cases):
    dump(out/'metrics.json', dict(schema=SCHEMA, environment=info, cases=cases))
    with (out/'summary.tsv').open('w', newline='') as f:
        writer = csv.writer(f, delimiter='\t'); writer.writerow(['case','status','metric','value'])
        for name, case in cases.items():
            writer.writerow([name,case['status'],'reason',case['reason']])
            for key,value in sorted(case.get('metrics', {}).items()):
                writer.writerow([name,case['status'],key,value])
    lines = ['# Quatrill benchmark', '', f"Source: `{info.get('commit')}`", '',
             '| Case | Status | Reason |', '| --- | --- | --- |']
    for name, case in cases.items():
        lines.append(f"| {name} | {case['status']} | {case['reason'].replace('|', '/').replace(chr(10), ' ')} |")
    lines += ['', 'Share archive omits fixtures, isolated data and library databases; logs may include local paths.',
              'CAPTURED means usable measurements, not a performance or correctness pass.',
              'CPU: one logical core = 100%; sampled process group, short-lived children may be missed.',
              'RSS sums shared pages; PSS is preferred; missing metrics are omitted, not zero.',
              'PSS anon/file/shmem classify resident memory when supported by Linux smaps_rollup. Private clean/dirty overlap those classes; swap PSS is nonresident. These are not per-component heap or GPU measurements.',
              'Idle is synthetic; startup-cold/scenario measure the real Library with preview disabled. No idle FPS.',
              'Audio clock metrics are software estimates, not physical latency or hardware xruns.',
              'Scale uses production queries on synthetic catalog metadata and linked score/attempt summaries, not Replay payloads or all Profile tabs.',
              'Startup: launch before SDL to first presented Library frame with selection; cold means fresh DB, not dropped OS caches.',
              'Soak: continuous synthetic metronome at 60 FPS; software timestamps only. GPU utilisation not measured (UNVERIFIED).',
              'Post-release resources are sampled estimates; growth alone is not proof of a leak.', '',
              '## Metrics', '', '| Case | Metric | Value |', '| --- | --- | ---: |']
    for name,case in cases.items():
        for key,value in sorted(case.get('metrics',{}).items()):
            lines.append(f'| {name} | {key} | {value:.6g} |' if finite(value) else f'| {name} | {key} | {value} |')
    (out/'report.md').write_text('\n'.join(lines)+'\n')
    complete = bool(cases) and all(c['status']=='CAPTURED' for c in cases.values())
    (out/'status.txt').write_text(('CAPTURED: measurements collected' if complete else 'INCOMPLETE: see report.md')+'\n')
    return complete


def graphical(env):
    return any(env.get(k) for k in ('DISPLAY','WAYLAND_DISPLAY','SDL_VIDEO_DRIVER','SDL_VIDEODRIVER'))

def execute(args, out, info):
    selected = args.case or {'quick':QUICK,'full':(*QUICK,*ext.FULL),'soak':('soak',),'all':ALL}[getattr(args,'mode','quick')]
    cases = {name:dict(status='UNVERIFIED', reason='not run', metrics={}, commands=[]) for name in selected}
    env = dict(os.environ)
    for name in ('CONFIG', 'DATA', 'CACHE', 'STATE'):
        path = out/'isolated'/name.lower(); path.mkdir(parents=True)
        env[f'XDG_{name}_HOME'] = str(path)
    for name in list(env):
        if name.startswith('QUATRILL_'):
            env.pop(name)
    # Retain HOME, XDG_RUNTIME_DIR, graphical/audio session and Cargo credentials.
    raw = out/'raw'; raw.mkdir()
    logs = out/'logs'; logs.mkdir()
    try:
        fixture = out/'fixture'
        songs = make(fixture, args.library_count if 'library' in selected and not args.songs else 0)
        missing = [name for name in ('cargo','rustc') if not shutil.which(name)]
        if missing:
            raise RuntimeError('missing toolchain: '+', '.join(missing))
        build = ['cargo','build','--locked','--release','-p','quatrill-app','--bin','quatrill']
        if 'library' in selected or any(n in ext.SCENARIOS for n in selected):
            build = ['cargo','build','--locked','--release','-p','quatrill-app','-p','quatrill-content','--bin','quatrill','--bin','librarycheck']
        # Build with original environment: isolate application runs, not Cargo's caches.
        build += ['--message-format=json-render-diagnostics']
        print('Building locked release binaries...', flush=True)
        result, _ = run(build, logs/'build', os.environ.copy(), 1800)
        dump(logs/'build'/'command.json', result)
        require(result['exit_code']==0 and not result['timed_out'], 'release build failed or timed out (logs/build)')
        binaries = {}
        with (logs/'build'/'stdout.log').open() as f:
            for line in f:
                try:
                    event = json.loads(line)
                except ValueError:
                    continue
                if event.get('reason') == 'compiler-artifact' and event.get('executable'):
                    name = event.get('target', {}).get('name')
                    if name in ('quatrill','librarycheck'):
                        binaries[name] = Path(event['executable'])
        binary = binaries.get('quatrill')
        require(binary and binary.is_file() and os.access(binary, os.X_OK), 'release binary missing')
        if 'library' in selected or any(n in ext.SCENARIOS for n in selected):
            require('librarycheck' in binaries and os.access(binaries['librarycheck'],os.X_OK), 'librarycheck binary missing')
        info['binary_sha256'] = hashlib.sha256(binary.read_bytes()).hexdigest()
        info['fixture_sha256'] = {p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(fixture.iterdir()) if p.is_file()}
        if args.simfile:
            info['local_simfile_sha256'] = hashlib.sha256(args.simfile.read_bytes()).hexdigest()
        if 'library' in selected or any(n in ext.SCENARIOS for n in selected):
            info['librarycheck_sha256'] = hashlib.sha256(binaries['librarycheck'].read_bytes()).hexdigest()
        dump(out/'environment.json', info)
        (out/'environment.txt').write_text('\n'.join(f'{k}={v}' for k,v in info.items())+'\n')
        for name in selected:
            case = cases[name]; directory = raw/name; directory.mkdir()
            print(f'[{name}]', flush=True)
            def command(argv, path, timeout, sample=False, command_env=None):
                result, rows = run(argv, path, command_env or env, timeout, sample)
                case['commands'].append(result)
                if sample:
                    case['metrics'].update(resource_metrics(rows))
                require(not result['timed_out'], 'command timed out')
                require(result['exit_code']==0, f"command exited {result['exit_code']}; see {path.relative_to(out)}")
                return rows
            try:
                if name == 'binary':
                    case['metrics']['binary_bytes'] = binary.stat().st_size
                    require(shutil.which('readelf') and shutil.which('ldd'), 'readelf/ldd unavailable')
                    command(['readelf','-d',binary], directory/'elf', 15)
                    command(['ldd',binary], directory/'ldd', 15)
                    elf = (directory/'elf'/'stdout.log').read_text()
                    ldd = (directory/'ldd'/'stdout.log').read_text()
                    case['metrics']['elf_direct_needed'] = len(re.findall(r'\(NEEDED\)', elf))
                    require('not found' not in ldd, 'unresolved dynamic dependency')
                elif name == 'library':
                    db = directory/'library.db'
                    lib = binaries['librarycheck']
                    roots = args.songs or [songs]
                    for phase, suffix in [('cold', roots), ('warm', [])]:
                        command([lib,'--db',db,'scan',*suffix], directory/phase, 180)
                        rows = read_rows(directory/phase/'stdout.log', '\t')
                        require(len(rows)==1, f'{phase}: missing scan summary')
                        for key,value in rows[0].items():
                            case['metrics'][phase+'_'+key] = int(value)
                    m = case['metrics']
                    require(m['cold_files_seen']>0 and m['cold_charts_compiled']>0, 'empty library')
                    require(m['warm_files_seen']==m['cold_files_seen'] and m['warm_files_reused']==m['warm_files_seen']
                            and m['warm_files_parsed']==m['warm_charts_compiled']==m['warm_msd_calculated']==0, 'warm cache not fully reused')
                    if not args.songs:
                        require(m['cold_files_seen']==args.library_count and m['cold_charts_compiled']==args.library_count
                                and m['cold_diagnostics_new']==0, 'synthetic fixture did not compile cleanly')
                    command([lib,'--db',db,'errors'], directory/'errors', 30)
                elif name in ext.SCALE:
                    count=ext.SCALE[name]
                    db=fixture/f'{name}.db'
                    command([binary,'--color','never','dev','scale',count,db],directory,300,True)
                    case['metrics'].update(ext.scale_metrics(directory/'stdout.log',count))
                    case['metrics']['database_bytes']=db.stat().st_size
                    case['parameters']={'count':count,'fixture':'linked-score-summary-v1'}
                elif name in ext.SCENARIOS:
                    if not graphical(env):
                        case.update(status='SKIP',reason='no graphical session advertised');continue
                    workspace=fixture/name
                    roots=ext.make_scenario(workspace,fixture/'tone.wav')
                    local_env=dict(env)
                    for key in ('config','data','cache','state'):
                        local_env[f'XDG_{key.upper()}_HOME']=str(workspace/key)
                    cycles=0 if name=='startup-cold' else args.cycles
                    case['parameters']={'charts':ext.SCENARIO_CHARTS,'cycles':cycles,'idle_seconds':12,'cached_db':name=='scenario'}
                    if name=='scenario':
                        command([binaries['librarycheck'],'--db',workspace/'library.db','scan',roots],directory/'prewarm',180)
                        scan=read_rows(directory/'prewarm'/'stdout.log','\t')
                        require(len(scan)==1 and int(scan[0]['files_seen'])==ext.SCENARIO_CHARTS and int(scan[0]['charts_compiled'])==ext.SCENARIO_CHARTS and int(scan[0]['diagnostics_new'])==0,'scenario prewarm incomplete')
                    rows=command([binary,'--color','never','dev','scenario',workspace,cycles,12],directory,90+cycles*30,True,local_env)
                    case['metrics'].update(ext.scenario_metrics(directory/'stdout.log',rows,cycles,12,resource_metrics))
                    case['capture_environment']=read_kv(workspace/'scenario-environment.txt')
                    require(case['capture_environment'].get('actual_vsync')=='Some(0)','scenario VSync could not be verified')
                    # Unranked scenario must not create personal scores or attempts.
                    db=workspace/'data'/'quatrill'/'scores.db'
                    require(db.is_file(),'scenario scores database missing')
                    from contextlib import closing
                    with closing(sqlite3.connect(db.as_uri()+'?mode=ro',uri=True)) as conn:
                        require(conn.execute('SELECT count(*) FROM scores').fetchone()[0]==0,'scenario wrote ranked scores')
                        require(conn.execute('SELECT count(*) FROM play_sessions').fetchone()[0]==0,'scenario wrote ranked attempts')
                else:
                    if not graphical(env):
                        case.update(status='SKIP', reason='no graphical session advertised'); continue
                    kind = 'renderer' if name == 'idle' else ('gameplay' if name in ext.MATRIX or name=='pace-120' else 'audio' if name=='soak' else name)
                    fps,vsync,seconds=120,False,args.seconds
                    source=args.simfile or fixture/'medium.sm'
                    options=fixture/'options.toml'
                    local=bool(args.simfile) and kind=='gameplay'
                    if name in ext.MATRIX or name=='pace-120':
                        density,skin,fps,vsync,video=ext.MATRIX.get(name, ('high','block-flat',120,False,False))
                        local=bool(args.simfile) and bool(args.case) and name in PACE
                        source=args.simfile if local else fixture/f'{density}.sm'
                        options=directory/'options.toml'
                        text=(fixture/'options.toml').read_text().replace('block-flat',skin)
                        if video:
                            if not shutil.which('ffmpeg'):
                                case.update(status='SKIP',reason='FFmpeg unavailable');continue
                            command(['ffmpeg','-nostdin','-hide_banner','-loglevel','error','-f','lavfi','-i','testsrc2=size=1280x720:rate=30','-t','40','-c:v','mpeg4','-q:v','5','-threads','2',fixture/'benchmark.mp4'],directory/'video-fixture',120)
                            source=fixture/'video.sm';source.write_text((fixture/'high.sm').read_text().replace('#NOTES:', '#BGCHANGES:0=benchmark.mp4=1=0=0=1;\n#NOTES:',1))
                            text=text.replace('background_video = false','background_video = true').replace('background_brightness = 0.0','background_brightness = 0.2')
                        options.write_text(text)
                    if name in ('renderer','idle','gameplay','audio'):
                        if args.fps is not None: fps=args.fps
                        if args.vsync is not None:
                            vsync=args.vsync
                            if vsync and args.fps is None: fps=0
                    if name=='soak':fps,seconds=60,args.soak_seconds
                    case['parameters']=dict(kind=kind,fps=fps,vsync=vsync,seconds=seconds,source=source.name if kind=='gameplay' else None,skin=ext.MATRIX[name][1] if name in ext.MATRIX else None,
                                            rate=args.rate if local else 1.0, buffer=args.buffer if name=='audio' else (128 if name=='soak' else None),
                                            audio_file=str(args.audio_file) if name=='audio' and args.audio_file else None)
                    argv = [binary,'--color','never','dev','capture',kind]
                    if kind=='gameplay':
                        argv += [source,'--chart',args.chart if local else 0,'--autoplay','--unattended','--capture-options',options]
                        if local: argv += ['--rate',args.rate]
                    elif name=='idle':
                        argv += ['--idle']
                    elif name=='audio':
                        argv += ['--music',args.audio_file or fixture/'tone.wav']
                        if args.buffer is not None: argv += ['--buffer',args.buffer]
                    elif name=='soak':
                        argv += ['--buffer','128'] # infinite metronome; real CPAL output, no 40s EOF
                    argv += ['--output',directory,'--seconds',seconds,'--vsync' if vsync else '--no-vsync','--fps',fps]
                    rows = command(argv, directory, seconds+90, True)
                    require(len(rows) >= 5 and rows[-1]['elapsed_s'] >= seconds*.75, 'insufficient resource sample duration')
                    require(case['metrics'].get('resource_warm_samples',0) >= 3, 'insufficient warm resource samples')
                    # Reuse historical summarizers; never export idle FPS.
                    command([sys.executable,'-B',ROOT/'tools/lib/summarize.py',directory], directory/'frame-summary', 90 if name=='soak' else 30)
                    if kind in ('gameplay','audio'):
                        command([sys.executable,'-B',ROOT/'tools/lib/summarize-audio.py',directory], directory/'audio-summary', 180 if name=='soak' else 30)
                        shutil.copyfile(directory/'audio-summary'/'stdout.log',directory/'audio-summary.json')
                    case['capture_environment']=read_kv(directory/'environment.txt')
                    metrics, _ = capture_metrics(directory,'idle' if name=='idle' else kind,seconds,not local,fps,vsync,name=='soak')
                    if name=='video':
                        bg=read_kv(directory/'background-summary.txt')
                        require(int(bg['uploads'])>0 and int(bg['failures'])==0,'background video did not decode/upload successfully')
                        metrics.update({'video_'+k:float(v) for k,v in bg.items()})
                    case['metrics'].update(metrics)
                    if kind in ('gameplay','audio'):
                        case['audio_device']=(directory/'audio_environment.txt').read_text().splitlines()[0]
                case.update(status='CAPTURED', reason='measurements collected')
            except (OSError, ValueError, KeyError, IndexError, RuntimeError, sqlite3.Error) as exc:
                case.update(status='FAIL', reason=str(exc))
            finally:
                dump(directory/'case.json',case)
                report(out,info,cases)
            print(f"  {case['status']}: {case['reason']}", flush=True)
    except (OSError, ValueError, RuntimeError, KeyboardInterrupt) as exc:
        for case in cases.values():
            if case['status']=='UNVERIFIED':
                case['reason']=str(exc) or 'interrupted'
        print(str(exc) or 'Interrupted',file=sys.stderr)
    return report(out,info,cases)


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description='Quatrill benchmark (no manual play)')
    modes=parser.add_mutually_exclusive_group()
    for mode in ('quick','full','soak','all'):
        modes.add_argument('--'+mode,dest='mode',action='store_const',const=mode,help={'quick':'original short six cases (default)','full':'quick plus comprehensive cases','soak':'30 minute continuous audio','all':'full and soak'}[mode])
    parser.add_argument('--case', action='append', choices=CASES, help='run only this case; repeatable')
    parser.add_argument('--output', type=Path, help='new output directory')
    parser.add_argument('--label', default=None, help='run label')
    parser.add_argument('--conditions', default='unspecified', help='e.g. OBS off; desktop idle')
    parser.add_argument('--seconds', type=int, default=20, choices=range(10,31), metavar='10..30', help='per capture (default 20)')
    parser.add_argument('--library-count', type=int, default=None, choices=range(1,50001), metavar='1..50000')
    parser.add_argument('--songs', type=Path, action='append', default=[], help='existing Songs root, read-only; repeatable')
    parser.add_argument('--simfile', type=Path, help='optional long local chart; read-only')
    parser.add_argument('--chart', type=int, default=0)
    parser.add_argument('--rate', type=float, default=1.0, help='local gameplay/pacing chart rate (0.5..2.0)')
    parser.add_argument('--fps', type=int, help='targeted renderer/idle/gameplay/audio cap (0..1000)')
    pacing=parser.add_mutually_exclusive_group()
    pacing.add_argument('--vsync', dest='vsync', action='store_true', default=None)
    pacing.add_argument('--no-vsync', dest='vsync', action='store_false')
    parser.add_argument('--buffer', type=int, help='targeted audio buffer request (32..8192)')
    parser.add_argument('--audio-file', type=Path, help='targeted audio input, read-only')
    parser.add_argument('--cycles',type=int,default=8,choices=range(1,51),metavar='1..50',help='scenario Session cycles')
    parser.add_argument('--soak-seconds',type=int,default=1800,choices=range(20,1801),metavar='20..1800',help='shorter runs are diagnostic only')
    args=parser.parse_args(argv)
    if args.mode and args.case: parser.error('benchmark mode and --case are mutually exclusive')
    selected=set(args.case or [])
    if args.fps is not None or args.vsync is not None:
        if not selected or not selected <= {'renderer','idle','gameplay','audio'}:
            parser.error('pacing overrides require targeted renderer/idle/gameplay/audio cases')
        if args.fps is not None and not 0<=args.fps<=1000: parser.error('FPS must be 0..1000')
    if args.audio_file or args.buffer is not None:
        if 'audio' not in selected: parser.error('audio overrides require --case audio')
        if args.buffer is not None and not 32<=args.buffer<=8192: parser.error('buffer must be 32..8192')
        if args.audio_file:
            args.audio_file=args.audio_file.resolve()
            if not args.audio_file.is_file(): parser.error('audio file missing')
    if not 0.5<=args.rate<=2.0 or (args.rate!=1.0 and (not args.simfile or not selected.intersection({'gameplay',*PACE}))):
        parser.error('rate must be 0.5..2.0 and a non-default rate requires targeted local gameplay/pacing')
    args.mode=args.mode or 'quick'
    args.label=args.label or ('selected' if args.case else args.mode)
    args.library_count=args.library_count or (1000 if args.mode in ('full','all') else 100)
    if args.case and len(set(args.case))!=len(args.case): parser.error('duplicate --case')
    if not re.fullmatch(r'[A-Za-z0-9_-]{1,40}',args.label): parser.error('invalid label')
    if args.chart < 0 or (args.chart and not args.simfile): parser.error('--chart requires a local simfile for nonzero index')
    if args.simfile:
        args.simfile=args.simfile.resolve()
        if not args.simfile.is_file(): parser.error('simfile missing')
    args.songs=[p.resolve() for p in args.songs]
    if any(not p.is_dir() for p in args.songs): parser.error('Songs root missing')
    if sys.platform!='linux': parser.error('Linux /proc required')
    out=(args.output or ROOT/'benchmark-output'/f"benchmark-{args.label}-{time.strftime('%Y%m%d-%H%M%S')}-{os.getpid()}").resolve()
    # Never create an output inside an explicitly supplied local media tree.
    if any(out==p or p in out.parents for p in [*args.songs,*([args.simfile.parent] if args.simfile else []), *([args.audio_file.parent] if args.audio_file else [])]):
        parser.error('output must be outside local media directories')
    if out.exists(): parser.error('choose a new output directory')
    return args, out


def main():
    args,out=parse_args()
    try:
        out.mkdir(parents=True,exist_ok=False)
    except OSError as exc:
        print(f'choose a new output directory: {exc}',file=sys.stderr)
        return 2
    def interrupt(_sig,_frame):
        raise KeyboardInterrupt
    signal.signal(signal.SIGTERM,interrupt)
    info=environment(out,args)
    print(f'Output: {out}',flush=True)
    complete=execute(args,out,info)
    # A small shareable result archive: no fixtures, song copies, score or library databases.
    bundle = out/'results.tar.gz'
    with tarfile.open(bundle, 'w:gz') as archive:
        for path in sorted(out.rglob('*')):
            relative = path.relative_to(out)
            if (relative.parts[0] in ('fixture','isolated') or path == bundle or not path.is_file()
                or path.is_symlink() or path.name.startswith('library.db')):
                continue
            archive.add(path, arcname=str(relative), recursive=False)
    print(f'Report: {out}/report.md\nShare:  {bundle}',flush=True)
    return 0 if complete else 1


if __name__=='__main__':
    os.chdir(ROOT)
    sys.exit(main())
