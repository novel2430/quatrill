//! Ordered engine operations, independent of the playback frame rate.
use quatrill_core::{chart::CompiledChart,judgment::{Edge,Engine,Judged,Operation,Score}};
use std::{fmt::Write,time::Instant};

const HEADER:&str="quatrill-replay-v1";
const MAX_TIME:i64=1_000_000_000_000;
fn number<T:std::str::FromStr>(s:&str)->Result<T,String>{s.parse().map_err(|_|"Invalid replay number".into())}
fn time(s:&str)->Result<i64,String>{let t:i64=number(s)?;if !(-MAX_TIME..=MAX_TIME).contains(&t){return Err("Replay timestamp out of range".into());}Ok(t)}
fn edge(t:&str,l:&str,d:&str)->Result<Edge,String>{
    let lane=number(l)?;if lane>=4{return Err("Invalid replay lane".into());}
    let down=match d{"0"=>false,"1"=>true,_=>return Err("Invalid replay edge".into())};
    Ok(Edge{source_us:time(t)?,lane,down})
}
pub fn encode(ops:&[Operation])->String{
    let mut out=format!("{HEADER}\n");
    for op in ops {match *op{
        Operation::Advance(t)=>writeln!(out,"A\t{t}"),
        Operation::Clear(t)=>writeln!(out,"C\t{t}"),
        Operation::Input(e)=>writeln!(out,"I\t{}\t{}\t{}",e.source_us,e.lane,u8::from(e.down)),
    }.expect("writing to String");}out
}
fn decode(text:&str)->Result<Vec<Operation>,String>{
    let mut lines=text.lines();if lines.next()!=Some(HEADER){return Err("Unsupported replay format".into());}
    lines.map(|line|{
        let mut fields=line.split('\t');
        let op=match (fields.next(),fields.next(),fields.next(),fields.next()) {
            (Some("A"),Some(t),None,None)=>Operation::Advance(time(t)?),
            (Some("C"),Some(t),None,None)=>Operation::Clear(time(t)?),
            (Some("I"),Some(t),Some(l),Some(d))=>Operation::Input(edge(t,l,d)?),
            _=>return Err("Invalid replay operation".into()),
        };
        if fields.next().is_some(){return Err("Invalid replay operation".into());}
        Ok(op)
    }).collect()
}
pub fn judgments(chart:&CompiledChart,engine:&Engine)->String{
    let mut out=String::from("note\trow\tlane\tjudgment\treal_us\toffset_real_us\n");
    for e in &engine.events {let n=&chart.notes()[e.note];writeln!(out,"{}\t{}\t{}\t{:?}\t{}\t{}",e.note,n.row,n.lane,e.kind,e.at_us,e.offset_us.map(|v|v.to_string()).unwrap_or_default()).expect("writing to String");}out
}
pub fn inputs(engine:&Engine)->String {
    let mut out=String::from("source_us\tlane\tdown\n");
    for e in &engine.edges {writeln!(out,"{}\t{}\t{}",e.source_us,e.lane,u8::from(e.down)).expect("writing to String");}
    out
}
pub fn clears(engine:&Engine)->String {
    engine.clears.iter().map(|t|format!("{t}\n")).collect()
}
fn diagnostics()->bool {std::env::var_os("QUATRILL_REPLAY_DIAGNOSTICS").as_deref()==Some(std::ffi::OsStr::new("1"))}
/// Legacy rows lack the relative ordering of clears/inputs and frame advances.
/// Try stable timestamp ordering; never claim a match unless the original judgments and summary agree.
fn legacy(chart:&CompiledChart,rate:f64,inputs:&str,clears:&str)->Result<Vec<Operation>,String>{
    let mut lines=inputs.lines();if lines.next()!=Some("source_us\tlane\tdown"){return Err("Invalid legacy input header".into());}
    let mut ops=Vec::new();for line in lines{let p:Vec<_>=line.split('\t').collect();match p.as_slice(){[t,l,d]=>ops.push(Operation::Input(edge(t,l,d)?)),_=>return Err("Invalid legacy input".into())}}
    for line in clears.lines(){ops.push(Operation::Clear(time(line)?));}
    ops.sort_by_key(|op|op.source_us());
    let last=chart.notes().iter().map(|n|n.hit_us.max(n.end_us.unwrap_or(n.hit_us))).max().unwrap_or(0);
    let end=last.saturating_add((rate*500_000.0).ceil() as i64).max(ops.last().map(|o|o.source_us()).unwrap_or(0));
    ops.push(Operation::Advance(end));
    // Provide passive timeout/mine/hold feedback during legacy playback too.
    // Stay strictly before the next input in real microseconds (rate <= 2).
    let first=chart.notes().first().map(|n|n.hit_us).unwrap_or(0).min(0);
    let mut tick=first.saturating_sub(2_000_000).min(ops[0].source_us());
    let step=(rate*16_000.0).round() as i64;
    let mut expanded=Vec::new();
    for op in ops{
        while tick<op.source_us().saturating_sub(2){
            if expanded.len()>=1_000_000{return Err("Legacy replay too long".into());}
            expanded.push(Operation::Advance(tick));tick=tick.saturating_add(step);
        }
        tick=tick.max(op.source_us().saturating_add(1));
        expanded.push(op);
    }
    Ok(expanded)
}
#[derive(Debug)]
pub struct Record {
    pub id:i64,pub rate:f64,pub offset_ms:f64,pub engine_version:String,
    pub journal:Option<String>,pub inputs:String,pub clears:String,pub judgments:String,
    pub accuracy:f64,pub points:f64,pub combo:i64,pub late_edges:i64,
}
pub struct Playback {
    pub id:i64,pub legacy:bool,pub rate:f64,pub offset_ms:f64,
    ops:Vec<Operation>,cursor:usize,watermark:i64,expected:Vec<Judged>,score:Score,late_edges:u64,
}
impl Record {
    pub fn prepare(self,chart:&CompiledChart)->Result<Playback,String>{
        if self.engine_version!=crate::scores::ENGINE_VERSION{return Err("Replay uses a different judgment engine".into());}
        if !self.rate.is_finite()||!(0.5..=2.0).contains(&self.rate)||!crate::timing::valid_recorded_offset(self.offset_ms,self.rate){return Err("Invalid replay rate or offset".into());}
        let started=Instant::now();
        let is_legacy=self.journal.is_none();
        let ops=if let Some(s)=&self.journal{decode(s)?}else{legacy(chart,self.rate,&self.inputs,&self.clears)?};
        let mut e=Engine::new(chart,self.rate);for &op in &ops{op.apply(&mut e);}
        if !e.finished()||judgments(chart,&e)!=self.judgments||e.score.final_accuracy().to_bits()!=self.accuracy.to_bits()||e.score.points.to_bits()!=self.points.to_bits()||e.score.max_combo as i64!=self.combo||(!is_legacy&&e.late_edges as i64!=self.late_edges){
            return Err(if is_legacy{"Legacy replay cannot reproduce the original judgments; score preserved"}else{"Replay verification failed; score preserved"}.into());
        }
        // New journals must also reproduce accepted input/clear histories. Legacy
        // reconstruction cannot promise dispatch-order identity, so retain its old contract.
        if !is_legacy && (inputs(&e)!=self.inputs || clears(&e)!=self.clears) {
            return Err("Replay input/clear history mismatch; score preserved".into());
        }
        if diagnostics(){eprintln!("Replay preflight: id={} legacy={} ops={} journal_bytes={} elapsed_ms={:.3}",self.id,is_legacy,ops.len(),self.journal.as_ref().map_or(0,String::len),started.elapsed().as_secs_f64()*1000.0);}
        Ok(Playback{id:self.id,legacy:is_legacy,rate:self.rate,offset_ms:self.offset_ms,ops,cursor:0,watermark:i64::MIN,expected:e.events,score:e.score,late_edges:e.late_edges})
    }
}
impl Playback {
    pub fn reset(&mut self){self.cursor=0;self.watermark=i64::MIN;}
    pub fn advance(&mut self,e:&mut Engine,target:i64){
        // Keep dispatch order, including late operations and equal-time clears.
        // Never insert extra frame-driven Engine::advance calls.
        while let Some(&op)=self.ops.get(self.cursor){
            let due=self.watermark.max(op.source_us());if due>target{break;}
            op.apply(e);self.watermark=due;self.cursor+=1;
        }
    }
    pub fn done(&self)->bool{self.cursor==self.ops.len()}
    pub fn report_completion(&self,e:&Engine){
        if diagnostics(){eprintln!("Replay completion: id={} legacy={} consumed={}/{} verified={} judgments={} late_edges={}",self.id,self.legacy,self.cursor,self.ops.len(),self.verified(e),e.events.len(),e.late_edges);}
    }
    pub fn verified(&self,e:&Engine)->bool{self.done()&&e.finished()&&e.events==self.expected&&e.score==self.score&&e.late_edges==self.late_edges}
}

#[cfg(test)]mod tests{
    use super::*;
    use quatrill_core::chart::{Note,NoteKind};
    fn note(t:i64,l:u8,k:NoteKind,tail:Option<i64>)->Note{Note{row:0,lane:l,kind:k,hit_us:t,tail_row:tail.map(|_|48),end_us:tail,judgable:true,keysound_index:None}}
    fn chart()->CompiledChart{CompiledChart::new(vec![note(0,0,NoteKind::Hold,Some(900_000)),note(0,1,NoteKind::Roll,Some(900_000)),note(300_000,2,NoteKind::Mine,None),note(600_000,3,NoteKind::Lift,None),note(1_000_000,0,NoteKind::Tap,None)])}
    fn record(c:&CompiledChart,rate:f64)->Record{
        let mut e=Engine::new(c,rate);e.record_operations();
        let i=|t,lane,down|Operation::Input(Edge{source_us:t,lane,down});
        for op in [i(0,0,true),i(0,1,true),Operation::Advance(200_000),i(200_000,2,true),Operation::Clear(200_000),i(200_000,0,true),i(199_999,1,true),i(300_000,1,true),i(400_000,3,true),i(600_000,3,false),i(750_000,1,false),i(750_000,1,true),Operation::Advance(2_000_000)]{op.apply(&mut e);}
        Record{id:1,rate,offset_ms:17.0,engine_version:crate::scores::ENGINE_VERSION.into(),journal:Some(encode(e.operations().unwrap())),inputs:inputs(&e),clears:clears(&e),judgments:judgments(c,&e),accuracy:e.score.final_accuracy(),points:e.score.points,combo:e.score.max_combo as i64,late_edges:e.late_edges as i64}
    }
    #[test]fn exact_order_rate_frame_cadence_retry(){let c=chart();for rate in [0.7,1.0,1.4]{let mut p=record(&c,rate).prepare(&c).unwrap();for fps in [30,60,144,240]{p.reset();let mut e=Engine::new(&c,rate);let step=(rate*1e6/fps as f64) as usize;for t in (0..2_100_000).step_by(step){p.advance(&mut e,t);}assert!(p.verified(&e));}}}
    #[test]fn tampering_and_invalid_format(){let c=chart();let mut r=record(&c,1.0);r.points+=1.0;assert!(r.prepare(&c).is_err());assert!(decode("quatrill-replay-v1\nI\t0\t4\t1\n").is_err());assert!(decode("future\n").is_err());}
    #[test]fn legacy_match_and_mismatch(){let c=CompiledChart::new(vec![note(0,0,NoteKind::Tap,None)]);let mut e=Engine::new(&c,1.0);e.input(Edge{source_us:0,lane:0,down:true});e.advance(500_000);let make=||Record{id:2,rate:1.0,offset_ms:0.0,engine_version:crate::scores::ENGINE_VERSION.into(),journal:None,inputs:"source_us\tlane\tdown\n0\t0\t1\n".into(),clears:String::new(),judgments:judgments(&c,&e),accuracy:100.0,points:2.0,combo:1,late_edges:0};assert!(make().prepare(&c).unwrap().legacy);let mut r=make();r.inputs="source_us\tlane\tdown\n".into();assert!(r.prepare(&c).is_err());}

    #[test]
    fn rejects_changed_accepted_history_and_extra_fields(){
        let c=chart();let mut r=record(&c,1.0);r.inputs.push_str("2000000\t3\t1\n");assert!(r.prepare(&c).is_err());
        let mut r=record(&c,1.0);r.clears.clear();assert!(r.prepare(&c).is_err());
        for line in ["A\t0\t", "I\t0\t0\t1\textra", "C\t0\t1", "I\t0\t0\t2", "A\t1000000000001"] {
            assert!(decode(&format!("{HEADER}\n{line}\n")).is_err());
        }
    }
    #[test]
    fn seek_prefix_matches_linear_playback_at_every_target(){
        let c=chart();
        for rate in [0.5,1.0,1.4,2.0]{
            let mut p=record(&c,rate).prepare(&c).unwrap();
            for target in [750_000,0,200_000,199_999,900_000,400_000,-1_000_000,2_000_000]{
                let mut direct=Engine::new(&c,rate);p.reset();p.advance(&mut direct,target);
                let mut linear=Engine::new(&c,rate);p.reset();
                for t in (-2_000_000..target).step_by(17_000){p.advance(&mut linear,t);}
                p.advance(&mut linear,target);
                assert_eq!(direct.events,linear.events);assert_eq!(direct.score,linear.score);
                assert_eq!(direct.edges,linear.edges);assert_eq!(direct.clears,linear.clears);
                assert_eq!(direct.roll_refreshes,linear.roll_refreshes);assert_eq!(direct.late_edges,linear.late_edges);
                for lane in 0..4{assert_eq!(direct.key_down(lane),linear.key_down(lane));assert_eq!(direct.active_kind(lane),linear.active_kind(lane));}
                for i in 0..c.notes().len(){assert_eq!(direct.state(i),linear.state(i));}
                p.advance(&mut linear,2_000_000);assert!(p.verified(&linear));
            }
        }
    }
    #[test]
    fn irregular_clock_pause_regression_and_reset(){
        let c=chart();
        for rate in [0.5,0.7,1.0,1.4,2.0] {
            let mut p=record(&c,rate).prepare(&c).unwrap();
            let mut e=Engine::new(&c,rate);
            p.advance(&mut e,-2_000_000);assert!(e.events.is_empty());
            p.advance(&mut e,200_000);
            let snapshot=(e.events.clone(),e.edges.clone(),e.clears.clone(),e.score.clone(),e.late_edges,p.cursor);
            for t in [200_000,199_999,-10_000,200_000]{p.advance(&mut e,t);}
            assert_eq!(snapshot,(e.events.clone(),e.edges.clone(),e.clears.clone(),e.score.clone(),e.late_edges,p.cursor));
            assert!(!p.verified(&e));
            p.advance(&mut e,2_000_000);assert!(p.verified(&e));
            p.reset();let mut e=Engine::new(&c,rate);
            for t in [-500_000,1,17_000,211_000,210_000,650_000,650_000,1_001_000,2_000_000]{p.advance(&mut e,t);}
            assert!(p.verified(&e));
        }
    }
    #[test]
    #[ignore = "opt-in synthetic benchmark; run in release mode"]
    fn journal_benchmark(){
        // 3 and 10 minute source charts with 8 taps/sec, four lanes,
        // simulated source-time frame calls and accepted down/up edges.
        for seconds in [180_i64,600] {
            let end=seconds*1_000_000;
            let c=CompiledChart::new((0..seconds*8).map(|i|note(i*125_000,(i%4) as u8,NoteKind::Tap,None)).collect());
            for fps in [60_i64,240,1000] {
                let mut ops=Vec::new();
                for frame in -2*fps..=(seconds+1)*fps {ops.push(Operation::Advance(frame*1_000_000/fps));}
                for n in c.notes(){ops.push(Operation::Input(Edge{source_us:n.hit_us,lane:n.lane as usize,down:true}));ops.push(Operation::Input(Edge{source_us:n.hit_us+40_000,lane:n.lane as usize,down:false}));}
                ops.sort_by_key(|op|op.source_us());
                let run=|journal:bool|{
                    let mut e=Engine::new(&c,1.0);if journal{e.record_operations();}
                    let start=Instant::now();for &op in &ops{op.apply(&mut e);}
                    (e,start.elapsed().as_secs_f64()*1000.0)
                };
                // Alternate order and report medians, rather than a single timing.
                let mut off=Vec::new();let mut on=Vec::new();
                for i in 0..7 {
                    let ((a,ta),(b,tb))=if i%2==0{(run(false),run(true))}else{let b=run(true);(run(false),b)};
                    assert!(a.finished()&&b.finished());assert_eq!(a.events,b.events);assert_eq!(a.score,b.score);assert_eq!(a.edges,b.edges);assert_eq!(a.late_edges,b.late_edges);
                    off.push(ta);on.push(tb);
                }
                off.sort_by(f64::total_cmp);on.sort_by(f64::total_cmp);
                let (e,_)=run(true);let journal=e.operations().unwrap();
                let start=Instant::now();let text=encode(journal);let encode_ms=start.elapsed().as_secs_f64()*1000.0;
                let bytes=text.len();let count=journal.len();let start=Instant::now();
                let decoded=decode(&text).unwrap();let decode_ms=start.elapsed().as_secs_f64()*1000.0;assert_eq!(journal,decoded.as_slice());
                let r=Record{id:1,rate:1.0,offset_ms:0.0,engine_version:crate::scores::ENGINE_VERSION.into(),journal:Some(text),inputs:inputs(&e),clears:clears(&e),judgments:judgments(&c,&e),accuracy:e.score.final_accuracy(),points:e.score.points,combo:e.score.max_combo as i64,late_edges:e.late_edges as i64};
                let start=Instant::now();let mut p=r.prepare(&c).unwrap();let prepare_ms=start.elapsed().as_secs_f64()*1000.0;
                let mut playback=Engine::new(&c,1.0);let start=Instant::now();p.advance(&mut playback,end+1_000_000);let playback_ms=start.elapsed().as_secs_f64()*1000.0;assert!(p.verified(&playback));
                println!("REPLAY_BENCH seconds={seconds} fps={fps} ops={count} journal_bytes={bytes} operation_payload_bytes={} off_median_ms={:.3} on_median_ms={:.3} encode_ms={encode_ms:.3} decode_ms={decode_ms:.3} prepare_ms={prepare_ms:.3} playback_ms={playback_ms:.3}",std::mem::size_of_val(journal),off[3],on[3]);
            }
        }
    }
}
