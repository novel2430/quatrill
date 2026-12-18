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
    # Stream dictionaries instead of retaining all callback rows: a 30 minute
    # 128-frame run can exceed 675,000 rows. Keep only numeric columns for exact
    # quantiles, and the first/last 100 clock offsets for the drift estimate.
    from array import array
    from collections import deque
    fields={key:array('d') for key in ('frames','mapping_residual_ms','continuity_ms')}
    leads=array('d'); offsets_first=[]; offsets_last=deque(maxlen=100)
    first=None; last=None; count=0
    with (path/'audio_clock.csv').open() as f:
        for row in csv.DictReader(f):
            stamp=int(row['callback_ns']);first=stamp if first is None else first;last=stamp;count+=1
            leads.append((int(row['playback_ns'])-stamp)/1e6)
            offset=(int(row['sdl_observed_ns'])-stamp)/1e6
            if len(offsets_first)<100:offsets_first.append(offset)
            offsets_last.append(offset)
            for key,values in fields.items():
                if row.get(key,'')!='':
                    value=float(row[key]);values.append(value if key=='frames' else abs(value))
    with (path/'audio_hits.csv').open() as f:
        hits=array('d',(float(r['estimated_event_to_buffer_ms']) for r in csv.DictReader(f) if r.get('estimated_event_to_buffer_ms','')!=''))
    span=(last-first)/1e9 if count>1 else 0
    drift=stats(offsets_last)['p50']-stats(offsets_first)['p50'] if count>=200 else None
    info=(path/'audio_environment.txt').read_text().splitlines() if (path/'audio_environment.txt').exists() else []
    counters={}
    for line in info[1:]:
        if '=' in line:
            key,value=line.split('=',1)
            try: counters[key]=int(value)
            except ValueError: pass
    return dict(callback_rows=count,duration_s=span,buffer_frames=stats(fields['frames']),
        predicted_playback_lead_ms=stats(leads),mapping_abs_residual_ms=stats(fields['mapping_residual_ms']),
        continuity_abs_residual_ms=stats(fields['continuity_ms']),mapping_offset_change_ms=drift,
        input_to_predicted_buffer_ms=stats(hits),counters=counters,
        caveat='Backend estimates; stream errors and continuity gaps are not a direct hardware xrun count.')
if __name__=='__main__':
    print(json.dumps(main(Path(sys.argv[1])),indent=2))
