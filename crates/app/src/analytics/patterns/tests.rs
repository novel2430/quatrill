use super::*;
use quatrill_core::{chart::{CompiledChart,Note,NoteKind},judgment::{Engine,Edge,Score, wife3}};
fn note(row:i32,lane:u8,kind:NoteKind,hit_us:i64,end_us:Option<i64>)->Note{Note{row,lane,kind,hit_us,end_us,tail_row:end_us.map(|_|row+48),judgable:true,keysound_index:None}}
fn jack()->CompiledChart{CompiledChart::new((0..6).map(|i|note(i,1,NoteKind::Tap,i64::from(i)*100_000,None)).collect())}
fn expected(s:&Score)->Expected{Expected{counts:s.counts,held:s.held,dropped:s.dropped,mines_hit:s.mines_hit,mines_avoided:s.mines_avoided,total:s.total_heads,points:s.points}}
fn played(c:&CompiledChart,rate:f64)->(String,Expected){
    let mut e=Engine::new(c,rate);
    // Three centered hits, one early, one late, one miss. Releases separate presses.
    for (i,delta) in [(0,0),(1,-10_000),(2,10_000),(4,0),(5,0)]{
        let t=i*100_000+(delta as f64*rate).round() as i64;
        e.input(Edge{source_us:t,lane:1,down:true});e.input(Edge{source_us:t+1_000,lane:1,down:false});
    }
    e.advance(2_000_000);assert!(e.finished());
    (crate::replay::judgments(c,&e),expected(&e.score))
}
#[test]fn exact_alignment_and_rate_aware_buckets(){
    let c=jack();let g=Geometry::build(&c).unwrap();assert_eq!(g,Geometry::decode(&g.encode()).unwrap());
    for rate in [1.0,1.5]{
        let (raw,e)=played(&c,rate);let s=metrics::analyze(&g,&raw,rate,&e).unwrap();let jack=&s.patterns[Pattern::Jack as usize];
        assert_eq!(jack.total.counts,[5,0,0,0,0,1]);assert_eq!(jack.total.notes(),6);assert_eq!(jack.total.hits(),5);
        let wanted=100.0*(6.0+2.0*wife3(10_000)-5.5)/12.0;
        assert!((jack.total.accuracy().unwrap()-wanted).abs()<1e-9);assert!(jack.total.mean_offset_ms().unwrap().abs()<1e-9);
        assert!((jack.total.deviation_ms().unwrap()-40.0_f64.sqrt()).abs()<1e-9);
        assert_eq!(jack.buckets.len(),1);assert_eq!(jack.buckets[0].lower_rps,(10.0*rate) as u32);
        assert!((jack.total.mean_rps().unwrap()-10.0*rate).abs()<1e-9);assert_eq!(jack.total.mean_nps(),jack.total.mean_rps());
        let encoded=toml::to_string(&s).unwrap();let decoded:Stats=toml::from_str(&encoded).unwrap();assert_eq!(decoded,s);
        let mut sum=Stats::default();sum.merge(&s);sum.merge(&decoded);let m=&sum.patterns[Pattern::Jack as usize].total;assert_eq!(m.notes(),12);assert_eq!(m.accuracy(),jack.total.accuracy());assert_eq!(m.deviation_ms(),jack.total.deviation_ms());
    }
}
#[test]fn rejects_missing_duplicate_wrong_identity_and_wrong_summary(){
    let c=jack();let g=Geometry::build(&c).unwrap();let(raw,e)=played(&c,1.0);
    let last=raw.lines().last().unwrap();let missing=raw.lines().take(raw.lines().count()-1).collect::<Vec<_>>().join("\n");
    assert!(metrics::analyze(&g,&missing,1.0,&e).is_err());assert!(metrics::analyze(&g,&format!("{raw}{last}\n"),1.0,&e).is_err());
    assert!(metrics::analyze(&g,&raw.replacen("0\t0\t1\tW1","0\t0\t2\tW1",1),1.0,&e).is_err());
    assert!(metrics::analyze(&g,&raw,1.5,&e).is_err());let mut wrong=e.clone();wrong.points+=1.0;assert!(metrics::analyze(&g,&raw,1.0,&wrong).is_err());
    assert!(metrics::analyze(&g,"",1.0,&e).is_err());
}
#[test]fn special_notes_are_separate_and_missed_hold_counts_once(){
    let c=CompiledChart::new(vec![note(0,0,NoteKind::Hold,0,Some(100_000)),note(1,1,NoteKind::Roll,500_000,Some(600_000)),note(2,2,NoteKind::Mine,1_000_000,None),note(3,3,NoteKind::Lift,1_500_000,None),note(4,0,NoteKind::Hold,2_000_000,Some(2_100_000))]);
    let mut e=Engine::new(&c,1.0);
    for (t,lane,down) in [(0,0,true),(110_000,0,false),(500_000,1,true),(610_000,1,false),(1_400_000,3,true),(1_500_000,3,false)]{e.input(Edge{source_us:t,lane,down});}
    e.advance(3_000_000);assert!(e.finished());
    let s=metrics::analyze(&Geometry::build(&c).unwrap(),&crate::replay::judgments(&c,&e),1.0,&expected(&e.score)).unwrap();
    assert_eq!(s.special.iter().map(|x|(x.success,x.failure)).collect::<Vec<_>>(),vec![(1,1),(1,0),(1,0),(1,0)]);
    assert!(s.patterns.iter().all(|p|p.total.notes()==0&&p.total.accuracy().is_none()));
}
fn db()->Connection{
    let c=Connection::open_in_memory().unwrap();c.execute_batch("CREATE TABLE scores(id INTEGER PRIMARY KEY,chart_id TEXT,rate REAL,played_at INTEGER,engine_version TEXT,accuracy REAL,total_heads INTEGER,judged_heads INTEGER,grade TEXT,w1 INTEGER,w2 INTEGER,w3 INTEGER,w4 INTEGER,w5 INTEGER,miss INTEGER,held INTEGER,dropped INTEGER,mines_hit INTEGER,mines_avoided INTEGER,points REAL,judgments_tsv TEXT); PRAGMA user_version=4;").unwrap();c.execute_batch(SCHEMA).unwrap();c
}
fn insert(c:&Connection,id:i64,day:i64,engine:&str,raw:&str,e:&Expected){
    c.execute("INSERT INTO scores VALUES(?1,'jack',1.0,CAST(strftime('%s','now') AS INTEGER)+?2*86400,?3,80,?4,?4,'A',?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)",params![id,day,engine,e.total,e.counts[0],e.counts[1],e.counts[2],e.counts[3],e.counts[4],e.counts[5],e.held,e.dropped,e.mines_hit,e.mines_avoided,e.points,raw]).unwrap();
}
#[test]fn cache_versions_range_rejection_and_geometry_reuse(){
    let c=db();assert_eq!(c.query_row("PRAGMA user_version",[],|r|r.get::<_,i64>(0)).unwrap(),5);
    let chart=jack();let g=Geometry::build(&chart).unwrap();let(raw,e)=played(&chart,1.0);
    for (id,day,engine) in [(1,0,ENGINE_VERSION),(2,-100,ENGINE_VERSION),(3,0,ENGINE_VERSION),(4,0,ENGINE_VERSION),(5,0,"old")]{insert(&c,id,day,engine,&raw,&e);}
    let jobs=pending(&c,false).unwrap();assert_eq!(jobs.len(),4);
    for p in &jobs{match p.id{1|2=>cache(&c,p,metrics::analyze(&g,&raw,1.0,&e)).unwrap(),3=>cache(&c,p,Err("bad judgment".into())).unwrap(),_=>{}}}
    let week=query(&c,Range::Days7).unwrap();let all=query(&c,Range::All).unwrap();assert_eq!((week.eligible,week.analyzed,week.rejected,week.pending),(3,1,1,1));assert_eq!((all.eligible,all.analyzed,all.rejected,all.pending),(4,2,1,1));assert_eq!(all.stats.patterns[Pattern::Jack as usize].total.notes(),12);
    c.execute("INSERT INTO chart_patterns VALUES('jack',?1,?2,?3)",params![DETECTOR_VERSION,METRICS_VERSION,g.encode()]).unwrap();assert_eq!(geometry(&c,"jack",&HashMap::new()).unwrap(),Some(g));
    c.execute("UPDATE score_patterns SET metrics_version=0 WHERE score_id=1",[]).unwrap();assert_eq!(pending(&c,false).unwrap().len(),2);
    c.execute("UPDATE scores SET rate=1.5 WHERE id=2",[]).unwrap();assert_eq!(pending(&c,false).unwrap().len(),3);
    c.execute("UPDATE chart_patterns SET detector_version=0",[]).unwrap();assert!(geometry(&c,"jack",&HashMap::new()).unwrap().is_none());
    assert_eq!(query(&c,Range::All).unwrap().analyzed,0);
}
#[test]fn empty_statistics_are_not_zero_accuracy(){let s=Stats::default();let m=&s.patterns[0].total;assert_eq!(m.notes(),0);assert_eq!(m.accuracy(),None);assert_eq!(m.mean_offset_ms(),None);assert_eq!(m.deviation_ms(),None);}
#[test]fn overlap_is_per_category_and_misses_remain_negative(){
    let c=CompiledChart::new((0..6).map(|i|note(i,1+(i%2) as u8,NoteKind::Tap,i64::from(i)*100_000,None)).collect());
    let g=Geometry::build(&c).unwrap();let mut e=Engine::new(&c,1.0);e.advance(2_000_000);
    let s=metrics::analyze(&g,&crate::replay::judgments(&c,&e),1.0,&expected(&e.score)).unwrap();
    for p in [Pattern::Stream,Pattern::Trill]{let m=&s.patterns[p as usize].total;assert_eq!(m.notes(),6);assert_eq!(m.accuracy(),Some(-275.0));assert_eq!(m.miss_pct(),Some(100.0));assert_eq!(m.mean_offset_ms(),None);}
    assert_eq!(s.patterns[Pattern::Jack as usize].total.notes(),0);
}
#[test]fn timing_reuses_strict_alignment_and_real_time_offsets(){
    let c=jack();let g=Geometry::build(&c).unwrap();
    for rate in [1.0,1.5]{
        let(raw,e)=played(&c,rate);let s=metrics::analyze_timing(&g,&raw,rate,&e).unwrap();let m=&s.total.moments;
        assert_eq!(m.counts,[5,0,0,0,0,1]);assert_eq!(s.lanes[1].moments,*m);assert_eq!(s.lanes[0].moments.notes(),0);
        assert!(m.mean_offset_ms().unwrap().abs()<1e-9);assert!((m.deviation_ms().unwrap()-40.0_f64.sqrt()).abs()<1e-9);
        assert_eq!((s.phases[0].notes(),s.phases[2].notes(),s.phases[4].notes(),s.phases[6].notes(),s.phases[8].notes(),s.phases[9].notes()),(1,1,1,1,1,1));
        assert_eq!(s.phases[6].counts[5],1);
        assert!(metrics::analyze_timing(&g,&raw.replacen("0\t0\t1\tW1","0\t0\t2\tW1",1),rate,&e).is_err());
    }
}
#[test]fn timing_worker_reuses_geometry_and_caches_independently(){
    use std::{fs,time::{SystemTime,UNIX_EPOCH}};
    let dir=std::env::temp_dir().join(format!("quatrill-timing-{}-{}",std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&dir).unwrap();let path=dir.join("scores.db");let library=dir.join("absent.db");
    let c=db();c.execute_batch(super::super::timing::SCHEMA).unwrap();
    let chart=jack();let g=Geometry::build(&chart).unwrap();let(raw,e)=played(&chart,1.0);
    for(id,day,engine)in [(1,0,ENGINE_VERSION),(2,-100,ENGINE_VERSION),(3,0,ENGINE_VERSION),(4,0,"old")]{insert(&c,id,day,engine,if id==3{"bad header"}else{&raw},&e);}
    c.execute("INSERT INTO chart_patterns VALUES('jack',?1,?2,?3)",params![DETECTOR_VERSION,METRICS_VERSION,g.encode()]).unwrap();
    // VACUUM INTO makes a real DB copy without enabling rusqlite's backup feature.
    c.execute("VACUUM INTO ?1",[path.to_str().unwrap()]).unwrap();drop(c);
    let stop=AtomicBool::new(true);assert_eq!(calculate_timing(&path,&library,&stop).unwrap(),0);stop.store(false,Ordering::Relaxed);
    assert_eq!(calculate_timing(&path,&library,&stop).unwrap(),2);assert_eq!(calculate_timing(&path,&library,&stop).unwrap(),0);
    let c=Connection::open(&path).unwrap();let week=super::super::timing::query(&c,Range::Days7).unwrap();let all=super::super::timing::query(&c,Range::All).unwrap();
    assert_eq!((week.eligible,week.analyzed,week.rejected,week.pending),(2,1,1,0));assert_eq!((all.eligible,all.analyzed,all.rejected,all.pending),(3,2,1,0));assert_eq!(all.stats.total.moments.notes(),12);
    assert_eq!(c.query_row("SELECT COUNT(*) FROM score_patterns",[],|r|r.get::<_,i64>(0)).unwrap(),0);
    c.execute("UPDATE score_timing SET timing_version=0 WHERE score_id=1",[]).unwrap();assert_eq!(pending(&c,true).unwrap().len(),1);drop(c);
    assert_eq!(calculate_timing(&path,&library,&stop).unwrap(),1);fs::remove_dir_all(dir).unwrap();
}
