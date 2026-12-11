#!/usr/bin/env python3
"""Summarize callback CSV; estimates, not physical latency or verified xruns."""
import csv, json, math, sys
from pathlib import Path

def stats(values):
    x = sorted(v for v in values if math.isfinite(v))
    if not x: return None
    def q(p): return x[max(0, math.ceil(p*len(x))-1)]
    return dict(n=len(x), p50=q(.5), p95=q(.95), p99=q(.99), max=x[-1], min=x[0])

def main(path):
    with (path/'audio_clock.csv').open() as f: rows=list(csv.DictReader(f))
    with (path/'audio_hits.csv').open() as f: hits=list(csv.DictReader(f))
    def field(rows,key,absval=False):
        return [abs(float(r[key])) if absval else float(r[key]) for r in rows if r.get(key,'')!='']
    leads=[(int(r['playback_ns'])-int(r['callback_ns']))/1e6 for r in rows]
    # Internal clock comparison, not an independent hardware drift measurement.
    span=(int(rows[-1]['callback_ns'])-int(rows[0]['callback_ns']))/1e9 if len(rows)>1 else 0
    offsets=[(int(r['sdl_observed_ns'])-int(r['callback_ns']))/1e6 for r in rows]
    k=min(100,len(offsets)); drift=None
    if k and len(offsets)>=2*k:
        drift=stats(offsets[-k:])['p50']-stats(offsets[:k])['p50']
    info=(path/'audio_environment.txt').read_text().splitlines() if (path/'audio_environment.txt').exists() else []
    counters={}
    for line in info[1:]:
        if '=' in line:
            key,value=line.split('=',1)
            try: counters[key]=int(value)
            except ValueError: pass
    return dict(callback_rows=len(rows),duration_s=span,buffer_frames=stats(field(rows,'frames')),
        predicted_playback_lead_ms=stats(leads),mapping_abs_residual_ms=stats(field(rows,'mapping_residual_ms',True)),
        continuity_abs_residual_ms=stats(field(rows,'continuity_ms',True)),mapping_offset_change_ms=drift,
        input_to_predicted_buffer_ms=stats(field(hits,'estimated_event_to_buffer_ms')),counters=counters,
        caveat='Backend estimates; stream errors and continuity gaps are not a direct hardware xrun count.')
if __name__=='__main__':
    print(json.dumps(main(Path(sys.argv[1])),indent=2))
