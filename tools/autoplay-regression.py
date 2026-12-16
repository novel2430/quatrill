#!/usr/bin/env python3
"""R4-B: replay the R4-A anomalies and their rate controls without SDL/audio."""
import argparse
from collections import Counter
import csv
import json
import os
import sys
import tarfile
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT/'tools/lib'))
from benchmark_process import run
from validate import environment, isolated

FIXTURE = ROOT/'tests/fixtures/r4-autoplay-cases.tsv'


def rows(path):
    with path.open(newline='') as f:
        return list(csv.DictReader(f, delimiter='\t'))


def outcome(path, summary=None):
    """Independent, exact per-note comparison of the two physical-edge traces."""
    result = {}
    judgments = Counter()
    for row in rows(path):
        if None in row or any(v is None for v in row.values()):
            raise ValueError('malformed trace row')
        if row['record'] != 'judgment':
            continue
        j = row['judgment']
        judgments[j] += 1
        if j in ('W1','W2','W3','W4','W5','Miss'):
            category, cost = 'head', (2**64-1 if j=='Miss' else abs(int(row['offset_real_us'])))
        elif j in ('Held','Dropped'):
            category, cost = 'tail', int(j=='Dropped')
        elif j in ('MineHit','MineAvoided'):
            category, cost = 'mine', int(j=='MineHit')
        else:
            raise ValueError(f'unknown judgment {j}')
        key = (int(row['note']),category)
        if key in result:
            raise ValueError(f'duplicate judgment {key}')
        result[key] = cost
    if not result:
        raise ValueError('empty judgment trace')
    if summary is not None:
        fields={'W1':'w1','W2':'w2','W3':'w3','W4':'w4','W5':'w5','Miss':'miss',
                'Held':'held','Dropped':'dropped','MineHit':'mines_hit','MineAvoided':'mines_avoided'}
        if any(judgments[j]!=int(summary[k]) for j,k in fields.items()):
            raise ValueError('trace judgment counts differ from summary (chart or input baseline may have changed)')
    return result


def compare(old, new):
    if old.keys()!=new.keys():
        raise ValueError('judged note/category sets changed')
    if any(new[k]>v for k,v in old.items()):
        raise ValueError('per-note regression in trace')
    return sum(new[k]<v for k,v in old.items())


def compare_summary(old, new):
    if new['rate']!=old['rate'] or new['heads']!=old['heads']:
        raise ValueError('rate or head count differs from R4-A')
    for a,b in [('held','dropped'),('mines_hit','mines_avoided')]:
        if int(old[a])+int(old[b]) != int(new[a])+int(new[b]):
            raise ValueError(f'{a}/{b} total differs from R4-A')
    if int(new['late_edges']) or any(int(new[k])>int(old[k]) for k in ('miss','dropped','mines_hit')):
        raise ValueError('settlement regression')
    if int(new['w1'])<int(old['w1']) or float(new['wife3'])+1e-6<float(old['wife3']):
        raise ValueError('W1/Wife3 regression')
    if old['perfect']=='true' and new['perfect']!='true':
        raise ValueError('previously perfect case is no longer perfect')


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--songs',type=Path,required=True,help='read-only Etterna Songs root')
    args=parser.parse_args()
    songs=args.songs.expanduser().resolve()
    os.chdir(ROOT)
    base=ROOT/'benchmark-output';base.mkdir(exist_ok=True)
    out=Path(tempfile.mkdtemp(prefix='autoplay-r4-',dir=base))
    env=isolated(out/'isolated',os.environ)
    results=[]; stages={}

    def command(name,argv,timeout=120):
        directory=out/'logs'/name
        directory.mkdir(parents=True,exist_ok=True)
        try:
            status,_=run(argv,directory,env,timeout)
        except OSError as e:
            status={'exit_code':None,'timed_out':False,'error':str(e),'command':list(map(str,argv))}
        (directory/'status.json').write_text(json.dumps(status,indent=2)+'\n')
        if status['exit_code']!=0 or status['timed_out']:
            raise RuntimeError(f'{name}: failed or timed out; see logs')
        return directory/'stdout.log'

    def stage(name,argv,timeout):
        try:
            path=command(name,argv,timeout)
            stages[name]={'status':'PASS'}
            return path
        except (RuntimeError,OSError) as e:
            stages[name]={'status':'FAIL','reason':str(e)}
            return None

    cases=rows(FIXTURE)
    assert len(cases)==54 and sum(r['perfect']=='false' for r in cases)==27
    try:
        environment(out)
        stage('core-tests',['cargo','test','--release','--locked','-p','quatrill-core'],900)
        built=stage('build',['cargo','build','--release','--locked','-p','quatrill-content','--bin','chartcheck'],900)
        metadata=stage('metadata',['cargo','metadata','--locked','--no-deps','--format-version','1'],60) if built else None
        binary=Path(json.loads(metadata.read_text())['target_directory'])/'release/chartcheck' if metadata else None
        for i,old in enumerate(cases):
            label=f'case-{i+1:02d}'
            row={'case':label,'path':old['path'],'chart':old['chart'],'rate':old['rate'],'before_perfect':old['perfect'],'before_wife3':old['wife3'],'after_perfect':'','after_wife3':'','improved_notes':'','status':'UNVERIFIED','reason':''}
            results.append(row)
            if binary is None:
                row['reason']='build unavailable';continue
            path=(songs/old['path']).resolve()
            if not path.is_file():
                row['reason']='chart missing';continue
            try:
                argv=[binary,'auto',path,old['chart'],old['rate']]
                actual=rows(command(label+'/auto',argv))
                if len(actual)!=1:
                    raise ValueError('missing or ambiguous auto summary')
                new=actual[0]
                row.update(after_perfect=new['perfect'],after_wife3=new['wife3'])
                # Trace both plans on every formerly imperfect case, including
                # unchanged ones. Rate controls need only deterministic summaries.
                if old['perfect']=='false' or new['perfect']!='true':
                    argv=[binary,'auto-trace',path,old['chart'],old['rate']]
                    before=outcome(command(label+'/legacy',argv+['--legacy']),old)
                    after=outcome(command(label+'/current',argv),new)
                    row['improved_notes']=str(compare(before,after))
                compare_summary(old,new)
                row['status']='PASS'
                row['reason']='perfect' if new['perfect']=='true' else 'nonperfect; trace retained'
            except (RuntimeError,OSError,ValueError,KeyError,TypeError) as e:
                row.update(status='FAIL',reason=str(e))
            print(f"{label} {row['status']}: {row['reason']}",flush=True)
    except (RuntimeError,OSError,ValueError,KeyError,TypeError) as e:
        stages['runner']={'status':'FAIL','reason':str(e)}
    finally:
        fields=['case','path','chart','rate','before_perfect','before_wife3','after_perfect','after_wife3','improved_notes','status','reason']
        with (out/'summary.tsv').open('w',newline='') as f:
            w=csv.DictWriter(f,fieldnames=fields,delimiter='\t');w.writeheader();w.writerows(results)
        counts={k:sum(r['status']==k for r in results) for k in ('PASS','FAIL','UNVERIFIED')}
        fixed=sum(r['status']=='PASS' and r['before_perfect']=='false' and r['after_perfect']=='true' for r in results)
        report={'stages':stages,'cases':counts,'expected':len(cases),'formerly_imperfect_now_perfect':fixed}
        (out/'report.json').write_text(json.dumps(report,indent=2)+'\n')
        archive=out/'results.tar.gz'
        with tarfile.open(archive,'w:gz') as tf:
            for name in ('summary.tsv','report.json','environment.json','logs'):
                if (out/name).exists():tf.add(out/name,arcname=name)
        print(json.dumps(report,indent=2));print(archive)
    return 0 if len(results)==54 and all(v['status']=='PASS' for v in stages.values()) and counts['PASS']==54 else 1


if __name__=='__main__':
    sys.exit(main())
