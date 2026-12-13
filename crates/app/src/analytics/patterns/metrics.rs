//! Mergeable note-weighted metrics. No replay execution and no database access.
use quatrill_core::{chart::{CompiledChart, NoteKind}, judgment::{Judgment, MISS_POINTS, wife3}, patterns::{self, Pattern}};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fmt::Write};

const HEADER: &str = "note\trow\tlane\tjudgment\treal_us\toffset_real_us";
pub const MAX_BUCKET: u32 = 30; // [0,1), ... [29,30), [30,infinity) RPS

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Geometry { notes: Vec<Head> }
#[derive(Clone, Debug, PartialEq)]
struct Head { index: usize, row: i32, lane: u8, kind: NoteKind, hit_us: i64, speeds: Vec<(usize, f64, f64)> }
fn kind_id(k: NoteKind) -> u8 { match k { NoteKind::Tap=>0, NoteKind::Hold=>1, NoteKind::Roll=>2, NoteKind::Mine=>3, NoteKind::Lift=>4, NoteKind::Fake=>5 } }
fn kind(id: u8) -> Result<NoteKind,String> { Ok(match id {0=>NoteKind::Tap,1=>NoteKind::Hold,2=>NoteKind::Roll,3=>NoteKind::Mine,4=>NoteKind::Lift,_=>return Err("Invalid cached note kind".into())}) }
fn number<T: std::str::FromStr>(v: &str) -> Result<T,String> {v.parse().map_err(|_|"Invalid pattern number".into())}
impl Geometry {
    pub(super) fn build(chart: &CompiledChart) -> Result<Self,String> {
        let a=patterns::analyze(chart)?;
        let mut notes=Vec::new(); let mut map=HashMap::new();
        for (index,n) in chart.notes().iter().enumerate() {
            if !n.judgable || n.kind==NoteKind::Fake {continue;}
            map.insert(index,notes.len());
            notes.push(Head{index,row:n.row,lane:n.lane,kind:n.kind,hit_us:n.hit_us,speeds:vec![]});
        }
        for (p,pattern) in Pattern::ALL.into_iter().enumerate() {
            for (i,r) in a.matching_rows(pattern) {
                let speed=a.speed_at(i,pattern,1.0).ok_or("Missing local pattern speed")?;
                for index in r.note_indices() {notes[map[&index]].speeds.push((p,speed.rps,speed.nps));}
            }
        }
        Ok(Self{notes})
    }
    // Sparse text geometry: stable original note index, exact identity, source-rate speeds.
    // No full chart or audio is needed after a successful cache write.
    pub(super) fn encode(&self) -> String {
        let mut out=String::new();
        for n in &self.notes {
            write!(out,"{}\t{}\t{}\t{}\t{}",n.index,n.row,n.lane,kind_id(n.kind),n.hit_us).unwrap();
            for &(p,rps,nps) in &n.speeds {write!(out,"\t{p},{rps},{nps}").unwrap();}
            out.push('\n');
        }
        out
    }
    pub(super) fn decode(raw: &str) -> Result<Self,String> {
        let mut notes:Vec<Head>=Vec::new();
        for line in raw.lines() {
            let mut f=line.split('\t');
            let index=number(f.next().ok_or("Missing note index")?)?;
            let row=number(f.next().ok_or("Missing note row")?)?;
            let lane=number(f.next().ok_or("Missing note lane")?)?;
            let kind=kind(number(f.next().ok_or("Missing note kind")?)?)?;
            let hit_us=number(f.next().ok_or("Missing note time")?)?;
            if lane>=4 || notes.last().is_some_and(|n|n.index>=index) {return Err("Invalid geometry order/lane".into());}
            let mut speeds=Vec::new();
            for entry in f {
                let parts:Vec<_>=entry.split(',').collect();
                let [p,r,n]=parts.as_slice() else{return Err("Invalid geometry speed".into());};
                let p:usize=number(p)?;let r:f64=number(r)?;let n:f64=number(n)?;
                if p>=Pattern::ALL.len() || !r.is_finite() || !n.is_finite() || r<=0.0 || n<=0.0 || speeds.iter().any(|&(k,_,_)|k==p) || matches!(kind,NoteKind::Mine|NoteKind::Lift) {return Err("Invalid geometry membership".into());}
                speeds.push((p,r,n));
            }
            notes.push(Head{index,row,lane,kind,hit_us,speeds});
        }
        Ok(Self{notes})
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Metrics {
    pub counts:[u64;6], pub points:f64,
    pub offset_sum_ms:f64, pub offset_sq_ms:f64,
    pub rps_sum:f64, pub nps_sum:f64,
}
impl Metrics {
    pub fn notes(&self)->u64 {self.counts.iter().sum()}
    pub fn hits(&self)->u64 {self.counts[..5].iter().sum()}
    pub fn accuracy(&self)->Option<f64> {(self.notes()>0).then(||100.0*self.points/(2.0*self.notes() as f64))}
    pub fn marvelous_pct(&self)->Option<f64> {(self.notes()>0).then(||100.0*self.counts[0] as f64/self.notes() as f64)}
    pub fn miss_pct(&self)->Option<f64> {(self.notes()>0).then(||100.0*self.counts[5] as f64/self.notes() as f64)}
    pub fn mean_offset_ms(&self)->Option<f64> {(self.hits()>0).then(||self.offset_sum_ms/self.hits() as f64)}
    pub fn deviation_ms(&self)->Option<f64> {self.mean_offset_ms().map(|m|(self.offset_sq_ms/self.hits() as f64-m*m).max(0.0).sqrt())}
    pub fn mean_rps(&self)->Option<f64> {(self.notes()>0).then(||self.rps_sum/self.notes() as f64)}
    pub fn mean_nps(&self)->Option<f64> {(self.notes()>0).then(||self.nps_sum/self.notes() as f64)}
    fn add(&mut self, event: Hit, rps:f64,nps:f64) {
        self.counts[event.index]+=1; self.points+=event.offset.map_or(MISS_POINTS,wife3);
        if let Some(us)=event.offset {let ms=us as f64/1000.0;self.offset_sum_ms+=ms;self.offset_sq_ms+=ms*ms;}
        self.rps_sum+=rps;self.nps_sum+=nps;
    }
    pub(crate) fn merge(&mut self,b:&Self) {for (a,v) in self.counts.iter_mut().zip(b.counts){*a+=v;}self.points+=b.points;self.offset_sum_ms+=b.offset_sum_ms;self.offset_sq_ms+=b.offset_sq_ms;self.rps_sum+=b.rps_sum;self.nps_sum+=b.nps_sum;}
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Bucket {pub lower_rps:u32,pub metrics:Metrics}
#[derive(Clone,Debug,Default,Serialize,Deserialize,PartialEq)]
pub struct PatternStats {pub total:Metrics,pub buckets:Vec<Bucket>}
impl PatternStats {
    fn bucket(&mut self,k:u32)->&mut Metrics {
        let i=match self.buckets.binary_search_by_key(&k,|b|b.lower_rps){Ok(i)=>i,Err(i)=>{self.buckets.insert(i,Bucket{lower_rps:k,metrics:Metrics::default()});i}};
        &mut self.buckets[i].metrics
    }
    fn add(&mut self,hit:Hit,rps:f64,nps:f64){self.total.add(hit,rps,nps);self.bucket((rps.floor() as u32).min(MAX_BUCKET)).add(hit,rps,nps);}
    fn merge(&mut self,b:&Self){self.total.merge(&b.total);for bucket in &b.buckets {self.bucket(bucket.lower_rps).merge(&bucket.metrics);}}
}
#[derive(Clone,Debug,Default,Serialize,Deserialize,PartialEq)]
pub struct Special {pub success:u64,pub failure:u64}
#[derive(Clone,Debug,Default,Serialize,Deserialize,PartialEq)]
pub struct Stats {
    // Pattern::ALL order; special order = Hold, Roll, Mine, Lift.
    pub patterns:[PatternStats;10], pub special:[Special;4],
}
impl Stats {pub(crate) fn merge(&mut self,b:&Self){for (a,b) in self.patterns.iter_mut().zip(&b.patterns){a.merge(b);}for (a,b) in self.special.iter_mut().zip(&b.special){a.success+=b.success;a.failure+=b.failure;}}}
#[derive(Clone,Copy,Debug)] struct Hit {index:usize,offset:Option<i64>}
#[derive(Default)] struct Events {head:Option<Hit>, outcome:Option<bool>}
#[derive(Clone,Debug)] pub(super) struct Expected {pub counts:[u64;6],pub held:u64,pub dropped:u64,pub mines_hit:u64,pub mines_avoided:u64,pub total:u64,pub points:f64}

/// Strictly align every stored judgment, including non-pattern notes and tails.
/// A missing, duplicate or mismatched event rejects the entire score. Real-time
/// offset is already rate-adjusted by the engine: never divide it by rate again.
fn align(g:&Geometry,raw:&str,rate:f64,expected:&Expected)->Result<Vec<Events>,String>{
    if !rate.is_finite() || !(0.5..=2.0).contains(&rate) {return Err("Invalid score rate".into());}
    let mut lines=raw.lines();if lines.next()!=Some(HEADER){return Err("Unsupported judgment header".into());}
    let map:HashMap<_,_>=g.notes.iter().enumerate().map(|(i,n)|(n.index,i)).collect();
    let mut events:Vec<Events>=(0..g.notes.len()).map(|_|Events::default()).collect();
    let mut counts=[0u64;6];let mut points=0.0;let(mut held,mut dropped,mut mines_hit,mut mines_avoided)=(0,0,0,0);
    for line in lines {
        let f:Vec<_>=line.split('\t').collect();let [index,row,lane,label,real,offset]=f.as_slice() else{return Err("Invalid judgment columns".into());};
        let index:usize=number(index)?;let pos=*map.get(&index).ok_or("Unknown or ignored judgment note")?;let n=&g.notes[pos];let ev=&mut events[pos];
        if number::<i32>(row)?!=n.row || number::<u8>(lane)?!=n.lane {return Err("Judgment row/lane mismatch".into());}
        let real:i64=number(real)?;let offset=if offset.is_empty(){None}else{Some(number::<i64>(offset)?)};
        let center=(n.hit_us as f64/rate).round() as i64;
        if let Some(o)=offset {if real.checked_sub(center)!=Some(o){return Err("Judgment time/offset mismatch".into());}}
        let hit_index=match *label {"W1"=>Some(0),"W2"=>Some(1),"W3"=>Some(2),"W4"=>Some(3),"W5"=>Some(4),"Miss"=>Some(5),_=>None};
        if let Some(k)=hit_index {
            if n.kind==NoteKind::Mine || ev.head.is_some(){return Err("Invalid or duplicate head judgment".into());}
            if k==5 {if offset.is_some(){return Err("Miss has an offset".into());}}
            else if offset.and_then(Judgment::tap)!=Some([Judgment::W1,Judgment::W2,Judgment::W3,Judgment::W4,Judgment::W5][k]) {return Err("Hit outside stored window".into());}
            ev.head=Some(Hit{index:k,offset});counts[k]+=1;points+=offset.map_or(MISS_POINTS,wife3);
        } else {
            let success=match *label {
                "Held"|"Dropped" if matches!(n.kind,NoteKind::Hold|NoteKind::Roll) && ev.head.is_some() && offset.is_none()=>{if *label=="Held" {if ev.head.is_some_and(|h|h.index==5){return Err("Missed head marked held".into());}held+=1;true}else{dropped+=1;points+=quatrill_core::judgment::DROP_POINTS;false}},
                "MineAvoided" if n.kind==NoteKind::Mine && offset.is_none()=>{mines_avoided+=1;true},
                "MineHit" if n.kind==NoteKind::Mine && offset.is_some_and(|o|(-quatrill_core::judgment::MINE_US..=0).contains(&o))=>{mines_hit+=1;points+=quatrill_core::judgment::MINE_POINTS;false},
                _=>return Err("Invalid special-note judgment".into()),
            };
            if ev.outcome.replace(success).is_some(){return Err("Duplicate special-note outcome".into());}
        }
    }
    if counts!=expected.counts || counts.iter().sum::<u64>()!=expected.total || (held,dropped,mines_hit,mines_avoided)!=(expected.held,expected.dropped,expected.mines_hit,expected.mines_avoided){return Err("Judgments disagree with saved score counts".into());}
    if !expected.points.is_finite() || (points-expected.points).abs()>1e-6 {return Err("Judgments disagree with saved Wife3 points".into());}
    for (n,ev) in g.notes.iter().zip(&events) {
        if n.kind==NoteKind::Mine {ev.outcome.ok_or("Missing mine outcome")?;continue;}
        ev.head.ok_or("Missing head judgment")?;
        if matches!(n.kind,NoteKind::Hold|NoteKind::Roll) {ev.outcome.ok_or("Missing hold/roll outcome")?;}
    }
    Ok(events)
}
pub(super) fn analyze(g:&Geometry,raw:&str,rate:f64,expected:&Expected)->Result<Stats,String>{
    let events=align(g,raw,rate,expected)?;
    let mut stats=Stats::default();
    for (n,ev) in g.notes.iter().zip(events) {
        if n.kind==NoteKind::Mine {let ok=ev.outcome.ok_or("Missing mine outcome")?;let s=&mut stats.special[2];if ok{s.success+=1}else{s.failure+=1}continue;}
        let hit=ev.head.ok_or("Missing head judgment")?;
        let special=match n.kind {NoteKind::Hold=>Some((0,ev.outcome.ok_or("Missing hold outcome")?)),NoteKind::Roll=>Some((1,ev.outcome.ok_or("Missing roll outcome")?)),NoteKind::Lift=>Some((3,hit.index!=5)),_=>None};
        if let Some((i,ok))=special {let s=&mut stats.special[i];if ok{s.success+=1}else{s.failure+=1}}
        for &(p,rps,nps) in &n.speeds {stats.patterns[p].add(hit,rps*rate,nps*rate);}
    }
    Ok(stats)
}

/// Timing counts each head once, independently of pattern membership.
/// Phase uses scheduled source time from first to last judgable head (not note rank).
pub(super) fn analyze_timing(g:&Geometry,raw:&str,rate:f64,expected:&Expected)->Result<crate::analytics::timing::Stats,String>{
    let events=align(g,raw,rate,expected)?;
    let mut times=g.notes.iter().filter(|n|n.kind!=NoteKind::Mine).map(|n|n.hit_us);
    let first=times.next().ok_or("No timing heads")?;
    let last=times.last().unwrap_or(first);
    let mut stats=crate::analytics::timing::Stats::default();
    for (n,ev) in g.notes.iter().zip(events) {
        if let Some(hit)=ev.head {
            let phase=crate::analytics::timing::phase(first,last,n.hit_us);
            stats.add(n.lane as usize,phase,hit.index,hit.offset);
        }
    }
    Ok(stats)
}
