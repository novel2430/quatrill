//! R5-A: mergeable head-level timing; no replay execution or UI dependencies.
use super::profile::Range;
use crate::scores::ENGINE_VERSION;
use quatrill_core::{judgment::{MISS_POINTS,wife3},patterns::DETECTOR_VERSION};
use rusqlite::{Connection,params};
use serde::{Deserialize,Serialize};
use std::{path::PathBuf,sync::atomic::AtomicBool};

pub const VERSION:u32=1;
pub(crate) const SCHEMA:&str=r#"
CREATE TABLE IF NOT EXISTS score_timing(
 score_id INTEGER PRIMARY KEY, chart_id TEXT NOT NULL, rate REAL NOT NULL,
 played_at INTEGER NOT NULL, engine_version TEXT NOT NULL, accuracy REAL NOT NULL,
 total_heads INTEGER NOT NULL, detector_version INTEGER NOT NULL, timing_version INTEGER NOT NULL,
 payload TEXT, rejection TEXT, CHECK ((payload IS NULL) != (rejection IS NULL))
);
PRAGMA user_version=6;
"#;
pub(super) const MATCH:&str="p.score_id=s.id AND p.chart_id=s.chart_id AND p.rate=s.rate AND p.played_at=s.played_at AND p.engine_version=s.engine_version AND p.accuracy=s.accuracy AND p.total_heads=s.total_heads AND p.detector_version=?1 AND p.timing_version=?2";
fn err(e:impl std::fmt::Display)->String{e.to_string()}

#[derive(Clone,Debug,Default,Serialize,Deserialize,PartialEq)]
pub struct Moments {
    pub counts:[u64;6],pub points:f64,pub offset_sum_ms:f64,pub offset_sq_ms:f64,
    pub early:u64,pub centered:u64,pub late:u64,
}
impl Moments {
    pub fn notes(&self)->u64{self.counts.iter().sum()}
    pub fn hits(&self)->u64{self.counts[..5].iter().sum()}
    pub fn accuracy(&self)->Option<f64>{(self.notes()>0).then(||100.0*self.points/(2.0*self.notes() as f64))}
    pub fn marvelous_pct(&self)->Option<f64>{(self.notes()>0).then(||100.0*self.counts[0] as f64/self.notes() as f64)}
    pub fn miss_pct(&self)->Option<f64>{(self.notes()>0).then(||100.0*self.counts[5] as f64/self.notes() as f64)}
    pub fn mean_offset_ms(&self)->Option<f64>{(self.hits()>0).then(||self.offset_sum_ms/self.hits() as f64)}
    pub fn deviation_ms(&self)->Option<f64>{self.mean_offset_ms().map(|m|(self.offset_sq_ms/self.hits() as f64-m*m).max(0.0).sqrt())}
    fn add(&mut self,k:usize,offset:Option<i64>){
        self.counts[k]+=1;self.points+=offset.map_or(MISS_POINTS,wife3);
        if let Some(us)=offset{let ms=us as f64/1000.0;self.offset_sum_ms+=ms;self.offset_sq_ms+=ms*ms;
            match us.cmp(&0){std::cmp::Ordering::Less=>self.early+=1,std::cmp::Ordering::Equal=>self.centered+=1,std::cmp::Ordering::Greater=>self.late+=1}
        }
    }
    fn merge(&mut self,b:&Self){for(a,b)in self.counts.iter_mut().zip(b.counts){*a+=b;}self.points+=b.points;self.offset_sum_ms+=b.offset_sum_ms;self.offset_sq_ms+=b.offset_sq_ms;self.early+=b.early;self.centered+=b.centered;self.late+=b.late;}
}
/// Sorted sparse 1 ms bins. +180 ms belongs to the final bin, all other
/// intervals are half-open. Quantiles use bin centers (error <=0.5 ms).
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
pub struct Bin{pub lower_ms:i32,pub count:u64}
#[derive(Clone,Debug,Default,Serialize,Deserialize,PartialEq)]
pub struct Distribution{pub moments:Moments,pub bins:Vec<Bin>}
impl Distribution{
    fn insert(&mut self,k:i32,count:u64){match self.bins.binary_search_by_key(&k,|b|b.lower_ms){Ok(i)=>self.bins[i].count+=count,Err(i)=>self.bins.insert(i,Bin{lower_ms:k,count})}}
    fn add(&mut self,k:usize,offset:Option<i64>){self.moments.add(k,offset);if let Some(us)=offset{self.insert(us.div_euclid(1000).clamp(-180,179) as i32,1);}}
    fn merge(&mut self,b:&Self){self.moments.merge(&b.moments);for bin in &b.bins{self.insert(bin.lower_ms,bin.count);}}
    /// Display bins [-180,-175), ..., [175,180], including all successful hits.
    pub fn histogram_5ms(&self)->[u64;72]{let mut out=[0;72];for b in &self.bins{out[((b.lower_ms+180)/5) as usize]+=b.count;}out}
    /// Linear interpolation between adjacent order statistics, using bin centers.
    pub fn quantile_ms(&self,q:f64)->Option<f64>{
        let n=self.moments.hits();if n==0||!q.is_finite()||!(0.0..=1.0).contains(&q){return None;}
        let rank=q*(n-1) as f64;let at=|i:u64|{let mut sum=0;for b in &self.bins{sum+=b.count;if i<sum{return Some(b.lower_ms as f64+0.5);}}None};
        let a=at(rank.floor() as u64)?;let b=at(rank.ceil() as u64)?;Some(a+(b-a)*rank.fract())
    }
}
#[derive(Clone,Debug,Default,Serialize,Deserialize,PartialEq)]
pub struct Stats{pub total:Distribution,pub lanes:[Distribution;4],pub phases:[Moments;10]}
impl Stats{
    pub(super) fn add(&mut self,lane:usize,phase:usize,k:usize,offset:Option<i64>){self.total.add(k,offset);self.lanes[lane].add(k,offset);self.phases[phase].add(k,offset);}
    fn merge(&mut self,b:&Self){self.total.merge(&b.total);for(a,b)in self.lanes.iter_mut().zip(&b.lanes){a.merge(b);}for(a,b)in self.phases.iter_mut().zip(&b.phases){a.merge(b);}}
    /// Standard two-hand lane groups; not inferred physical fingers/hands.
    pub fn lane_pair(&self,right:bool)->Distribution{let i=if right{2}else{0};let mut d=self.lanes[i].clone();d.merge(&self.lanes[i+1]);d}
}
/// Scheduled first-to-last head source time, not elapsed wall clock or note rank.
/// Single-time charts go in phase 0. i128 keeps extreme chart timestamps safe.
pub(super) fn phase(first:i64,last:i64,time:i64)->usize{
    if last<=first{return 0;}
    (((i128::from(time)-i128::from(first))*10)/(i128::from(last)-i128::from(first))).clamp(0,9) as usize
}
#[derive(Debug,Default)]
pub struct Summary{pub eligible:usize,pub analyzed:usize,pub rejected:usize,pub pending:usize,pub stats:Stats}
pub(crate) fn query(conn:&Connection,range:Range)->Result<Summary,String>{
    let today:i64=conn.query_row("SELECT CAST(julianday(date('now','localtime'))-2440587.5 AS INTEGER)",[],|r|r.get(0)).map_err(err)?;
    let eligible=super::patterns::ELIGIBLE;
    let sql=format!("SELECT p.payload,p.rejection FROM scores s LEFT JOIN score_timing p ON {MATCH} WHERE {eligible} AND CAST(julianday(date(s.played_at,'unixepoch','localtime'))-2440587.5 AS INTEGER) BETWEEN ?4 AND ?5");
    let mut q=conn.prepare(&sql).map_err(err)?;let mut rows=q.query(params![DETECTOR_VERSION,VERSION,ENGINE_VERSION,range.first(today),today]).map_err(err)?;
    let mut out=Summary::default();
    while let Some(r)=rows.next().map_err(err)?{
        out.eligible+=1;let payload:Option<String>=r.get(0).map_err(err)?;let rejection:Option<String>=r.get(1).map_err(err)?;
        match payload{Some(p)=>{let stats:Stats=toml::from_str(&p).map_err(err)?;validate(&stats)?;out.stats.merge(&stats);out.analyzed+=1;},None if rejection.is_some()=>out.rejected+=1,None=>out.pending+=1}
    }
    Ok(out)
}
fn validate(s:&Stats)->Result<(),String>{
    for d in std::iter::once(&s.total).chain(&s.lanes){
        if d.bins.iter().any(|b|!(-180..=179).contains(&b.lower_ms)||b.count==0)||d.bins.windows(2).any(|w|w[0].lower_ms>=w[1].lower_ms)||d.bins.iter().map(|b|b.count).sum::<u64>()!=d.moments.hits(){return Err("Invalid cached timing histogram".into());}
    }
    for m in std::iter::once(&s.total.moments).chain(s.lanes.iter().map(|l|&l.moments)).chain(&s.phases){
        if m.early+m.centered+m.late!=m.hits()||![m.points,m.offset_sum_ms,m.offset_sq_ms].iter().all(|v|v.is_finite())||m.offset_sq_ms<0.0{return Err("Invalid cached timing moments".into());}
    }
    for k in 0..6{if s.lanes.iter().map(|l|l.moments.counts[k]).sum::<u64>()!=s.total.moments.counts[k]||s.phases.iter().map(|m|m.counts[k]).sum::<u64>()!=s.total.moments.counts[k]{return Err("Invalid cached timing group counts".into());}}
    Ok(())
}
pub fn cli(library_db:Option<PathBuf>,backfill:bool)->Result<(),String>{
    let path=crate::scores::path()?;let store=crate::scores::Store::open(&path)?;
    if backfill{let library=library_db.map(Ok).unwrap_or_else(quatrill_content::library::default_db_path)?;let n=super::patterns::calculate_timing(&path,&library,&AtomicBool::new(false))?;eprintln!("Newly analyzed timing scores: {n}");}
    let s=store.timing_summary(Range::All)?;
    println!("eligible\tanalyzed\trejected\tpending\n{}\t{}\t{}\t{}",s.eligible,s.analyzed,s.rejected,s.pending);
    fn fmt(v:Option<f64>)->String{v.map(|v|format!("{v:.3}")).unwrap_or_else(||"NA".into())}
    println!("group\tnotes\thits\taccuracy\tmarvelous_pct\tmiss_pct\tmean_offset_ms\tdeviation_ms\tp05_ms\tq1_ms\tmedian_ms\tq3_ms\tp95_ms\tearly\tcentered\tlate\tmarvelous\tperfect\tgreat\tgood\tbad\tmiss");
    let print=|name:&str,m:&Moments,d:Option<&Distribution>|{
        let q=|q|fmt(d.and_then(|d|d.quantile_ms(q)));
        println!("{name}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",m.notes(),m.hits(),fmt(m.accuracy()),fmt(m.marvelous_pct()),fmt(m.miss_pct()),fmt(m.mean_offset_ms()),fmt(m.deviation_ms()),q(0.05),q(0.25),q(0.5),q(0.75),q(0.95),m.early,m.centered,m.late,m.counts[0],m.counts[1],m.counts[2],m.counts[3],m.counts[4],m.counts[5]);
    };
    print("All",&s.stats.total.moments,Some(&s.stats.total));for(i,l)in s.stats.lanes.iter().enumerate(){print(&format!("Lane {}",i+1),&l.moments,Some(l));}
    for (right,label) in [(false,"Lane 1+2"),(true,"Lane 3+4")]{let d=s.stats.lane_pair(right);print(label,&d.moments,Some(&d));}
    for(i,m)in s.stats.phases.iter().enumerate(){print(&format!("{}-{}%",i*10,(i+1)*10),m,None);}
    println!("lower_ms\tupper_ms\tall\tlane1\tlane2\tlane3\tlane4");let bins=s.stats.total.histogram_5ms();let lanes=s.stats.lanes.each_ref().map(|l|l.histogram_5ms());
    for(i,n)in bins.into_iter().enumerate(){let low=-180+i as i32*5;println!("{low}\t{}\t{n}\t{}\t{}\t{}\t{}",low+5,lanes[0][i],lanes[1][i],lanes[2][i],lanes[3][i]);}
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn histogram_boundaries_quantiles_and_exact_moments(){
        let mut s=Stats::default();
        for (i,us) in [-180_000_i64,-175_000,-1,0,4_999,5_000,180_000].into_iter().enumerate(){
            let k=quatrill_core::judgment::WINDOWS_US.iter().position(|&w|us.abs()<=w).unwrap();
            s.add(i%4,i,k,Some(us));
        }
        s.add(0,9,5,None);
        let d=&s.total;let h=d.histogram_5ms();assert_eq!((h[0],h[1],h[35],h[36],h[37],h[71]),(1,1,1,2,1,1));
        assert_eq!(h.iter().sum::<u64>(),7);assert_eq!((d.moments.early,d.moments.centered,d.moments.late),(3,1,3));
        assert_eq!(d.moments.notes(),8);assert_eq!(d.moments.hits(),7);assert_eq!(d.moments.miss_pct(),Some(12.5));
        assert!((d.quantile_ms(0.5).unwrap()-0.0).abs()<=0.5);assert_eq!(d.quantile_ms(0.0),Some(-179.5));assert_eq!(d.quantile_ms(1.0),Some(179.5));
        assert!((d.moments.mean_offset_ms().unwrap()-(-165.002/7.0)).abs()<1e-9);
        validate(&s).unwrap();let decoded:Stats=toml::from_str(&toml::to_string(&s).unwrap()).unwrap();assert_eq!(s,decoded);
        let mut all=Stats::default();all.merge(&s);all.merge(&decoded);validate(&all).unwrap();assert_eq!(all.total.moments.notes(),16);
        assert_eq!(all.total.quantile_ms(0.5),s.total.quantile_ms(0.5));assert_eq!(all.total.moments.deviation_ms(),s.total.moments.deviation_ms());
        assert_eq!(all.lane_pair(false).moments.notes()+all.lane_pair(true).moments.notes(),16);
    }
    #[test]fn empty_misses_and_phase_boundaries(){
        let mut s=Stats::default();assert_eq!(s.total.quantile_ms(0.5),None);assert_eq!(s.total.moments.accuracy(),None);
        s.add(2,0,5,None);assert_eq!(s.total.moments.accuracy(),Some(-275.0));assert_eq!(s.total.moments.deviation_ms(),None);assert_eq!(s.total.histogram_5ms().iter().sum::<u64>(),0);
        for i in 0..=10{assert_eq!(phase(-100,900,-100+i*100),i.min(9) as usize);}assert_eq!(phase(20,20,20),0);
        assert_eq!(phase(i64::MIN,i64::MAX,i64::MAX),9);validate(&s).unwrap();
        s.total.bins.push(Bin{lower_ms:181,count:1});assert!(validate(&s).is_err());
    }
}
