#!/usr/bin/env python3
"""R01 capture summaries; Python standard library only."""
import csv, json, math, statistics, sys
from pathlib import Path

def describe(vals):
    if not vals: return {"n": 0}
    v = sorted(vals)
    def q(p): return v[max(0, math.ceil(p*len(v))-1)]
    return {"n":len(v), "mean":statistics.mean(v), "p50":q(.5),"p95":q(.95),"p99":q(.99),"max":v[-1]}

def main():
    d=Path(sys.argv[1]); rows=list(csv.DictReader((d/'frames.csv').open()))
    # Exclude the first two seconds for continuous-animation summaries.
    warm=[r for r in rows if float(r['elapsed_ms'])>=2000]
    vals=[float(r['interval_ms']) for r in warm if float(r['interval_ms'])>0]
    inputs=list(csv.DictReader((d/'inputs.csv').open()))
    ages=[(int(r['received_ns'])-int(r['event_ns']))/1e6 for r in inputs if int(r['received_ns'])>=int(r['event_ns']) and int(r['event_ns'])>0]
    summary={"frames_total":len(rows),"frames_after_warmup":len(warm),"fps_from_valid_intervals":1000/statistics.mean(vals) if vals else None,
             "interval_ms":describe(vals),"work_ms":describe([float(r['work_ms']) for r in warm]),"present_ms":describe([float(r['present_ms']) for r in warm]),
             "note_render_ms":describe([float(r["note_render_ms"]) for r in warm if r.get("note_render_ms")]),
             "lane_events":len(inputs),"event_queue_age_ms":describe(ages),"invalid_event_timestamps":len(inputs)-len(ages),
             "note":"Idle samples are event-triggered and not a continuous FPS measurement. Queue age is not physical input latency."}
    (d/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
    print(json.dumps(summary,indent=2))
if __name__=='__main__': main()
