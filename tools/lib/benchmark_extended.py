"""R3-B case definitions and validated reports. No external Python packages."""
import csv
import math
import os
import statistics
import wave
from pathlib import Path

from benchmark_fixture import chart

# A one-factor matrix, not a costly full factorial. Gameplay 120 medium from A
# remains the baseline. Every tuple: chart density, skin, fixed fps, vsync, video.
MATRIX = {
    'gameplay-low': ('low', 'block-flat', 120, False, False),
    'gameplay-high': ('high', 'block-flat', 120, False, False),
    'skin-circle': ('high', 'circle-orbit', 120, False, False),
    'skin-arrow': ('high', 'arrow-layered', 120, False, False),
    'skin-classic': ('high', 'classic', 120, False, False),
    'pace-60': ('high', 'block-flat', 60, False, False),
    'pace-144': ('high', 'block-flat', 144, False, False),
    'pace-240': ('high', 'block-flat', 240, False, False),
    'pace-vsync': ('high', 'block-flat', 0, True, False),
    'video': ('high', 'block-flat', 120, False, True),
}
SCALE = {f'scale-{n}': n for n in (1000, 10000, 50000)}
SCENARIOS = ('startup-cold', 'scenario')
FULL = (*SCENARIOS, *SCALE, *MATRIX)


SCENARIO_CHARTS = 1000

def make_scenario(root, tone, count=SCENARIO_CHARTS):
    """Short real songs, not mock sessions; no external media or symlinks outside fixture."""
    root.mkdir()
    for name in ('config', 'data', 'cache', 'state'):
        (root/name).mkdir()
    songs = root/'Songs'; songs.mkdir()
    # Two measures at 120 BPM, 4 s of audio. Distinct charts, four lanes.
    with wave.open(str(tone), 'rb') as src, wave.open(str(root/'short.wav'), 'wb') as dst:
        dst.setparams(src.getparams()); dst.writeframes(src.readframes(4*48000))
    lanes = ('1000', '0100', '0010', '0001')
    for i in range(count):
        song = songs/f'Pack-{i//10:02d}'/f'Scenario-{i:03d}'; song.mkdir(parents=True)
        variant = '\n'.join(lanes[(i >> (2*j)) & 3] for j in range(8))
        (song/'chart.sm').write_text(chart(f'Scenario {i:03d}', ['\n'.join(lanes), variant]))
        # Hardlinks share the fixture PCM without duplicating audio on disk.
        os.link(root/'short.wav',song/'tone.wav')
    return songs


def markers(path):
    result = {}
    for line in path.read_text().splitlines():
        if not line.startswith('BENCH\t'):
            continue
        parts = line.split('\t')
        if len(parts) != 3 or parts[1] in result:
            raise ValueError(f'invalid or duplicate BENCH marker: {line}')
        v = float(parts[2])
        if not math.isfinite(v) or v < 0:
            raise ValueError(f'invalid BENCH value: {line}')
        result[parts[1]] = v
    return result


def quantile(values, p):
    values = sorted(values)
    return values[max(0, math.ceil(p*len(values))-1)]


def repeated_metrics(metrics, key, reps):
    vals = [metrics[f'{key}_{i}_ms'] for i in range(reps)]
    metrics[f'{key}_first_ms'] = vals[0]
    metrics[f'{key}_warm_median_ms'] = statistics.median(vals[1:])
    metrics[f'{key}_warm_max_ms'] = max(vals[1:])


def scale_metrics(path, count):
    m = markers(path)
    for key, expected in [('chart_count',count), ('score_count',count), ('search_broad_matches',count),
                          ('search_fuzzy_matches',count//10), ('search_miss_matches',0)]:
        if m.get(key) != expected:
            raise ValueError(f'scale {key} missing or incorrect')
    for name in ('search_broad','search_fuzzy','search_miss'):
        repeated_metrics(m,name,7)
    for name in ('profile','history','top_five'):
        repeated_metrics(m,name,5)
    return m


def scenario_metrics(path, rows, cycles, idle, resource_metrics):
    m = markers(path)
    if m.get('catalog_count') != SCENARIO_CHARTS or m.get('completed_cycles') != cycles or (cycles and m.get('profile_roundtrip') != 1):
        raise ValueError('scenario did not finish all transitions')
    start,end = m['idle_start_ms']/1000,m['idle_end_ms']/1000
    if not 0 <= m['first_interactive_ms']/1000 <= start <= end or end-start < idle:
        raise ValueError('scenario startup/idle markers inconsistent')
    # Runtime clock starts immediately after process spawn. Leave one sample
    # interval around stage boundaries to avoid mixing startup or transitions.
    idle_rows = [dict(r,elapsed_s=r['elapsed_s']-start+2) for r in rows if start+1<=r['elapsed_s']<=end-1]
    if len(idle_rows)<3:
        raise ValueError('too few real Library idle samples')
    m.update({'library_idle_'+k:v for k,v in resource_metrics(idle_rows).items()})
    releases = []
    for i in range(1,cycles+1):
        released = m[f'cycle_{i}_released_ms']/1000
        if m[f'cycle_{i}_session_ms']<=0 or (releases and released<=releases[-1]):
            raise ValueError('scenario cycle markers inconsistent')
        releases.append(released)
    # Sample after release, while same app instance is back in Library. One
    # sample per cycle is noisy; retain the raw series instead of claiming leaks.
    for i,t in enumerate(releases,1):
        candidates = [r for r in rows if t+.5<=r['elapsed_s']<=t+1.9]
        if candidates:
            r=candidates[-1]
            for key in ('pss_kib','rss_kib','threads','fds'):
                if r[key] is not None:
                    m[f'cycle_{i}_post_release_{key}']=r[key]
    for key in ('pss_kib','rss_kib','threads','fds'):
        values=[m[f'cycle_{i}_post_release_{key}'] for i in range(1,cycles+1) if f'cycle_{i}_post_release_{key}' in m]
        if len(values)>=2:
            m[f'post_release_{key}_last_minus_first']=values[-1]-values[0]
    if cycles and sum(f'cycle_{i}_post_release_rss_kib' in m for i in range(1,cycles+1)) < max(1,cycles-1):
        raise ValueError('insufficient post-release resource sampling')
    return m


def audio_phases(directory, duration, soak=False):
    """Preserve startup anomalies; avoid interpreting residuals as physical xruns."""
    from array import array
    groups={name:{field:array('d') for field in ('mapping_residual_ms','continuity_ms')} for name in ('startup','steady')}
    counts={'startup':0,'steady':0}; origin=None; first_source=None; last=None; last_source=None; playing=0
    with (directory/'audio_clock.csv').open() as f:
        for r in csv.DictReader(f):
            stamp=int(r['callback_ns'])
            if origin is None: origin=stamp;first_source=float(r['source_start'])
            last=stamp;last_source=float(r['source_end']);playing+=r['playing']=='1'
            name='startup' if stamp-origin<2e9 else 'steady';counts[name]+=1
            for field,values in groups[name].items():
                if r[field]:
                    value=abs(float(r[field]))
                    if not math.isfinite(value):raise ValueError(f'invalid {name} {field}')
                    values.append(value)
    n=sum(counts.values())
    if n<2:raise ValueError('too few audio rows')
    m={}
    for name,fields in groups.items():
        for field,values in fields.items():
            if not values:raise ValueError(f'missing {name} {field}')
            m[f'{name}_{field}_p99']=quantile(values,.99)
            m[f'{name}_{field}_max']=max(values)
        m[f'{name}_callbacks']=counts[name]
    if soak:
        span=(last-origin)/1e9
        progress=(last_source-first_source)/48000
        if span<duration*.98 or playing/n<.99 or progress<duration*.98:
            raise ValueError('soak did not sustain continuous audio playback')
        m.update(soak_callback_span_s=span,soak_playing_fraction=playing/n,soak_source_progress_s=progress,
                 soak_30min_qualified=int(duration>=1800 and span>=1798 and progress>=1798))
        if duration>=1800 and not m['soak_30min_qualified']:
            raise ValueError('30 minute soak ended early')
    return m
