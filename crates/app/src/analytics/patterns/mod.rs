//! R4-B: derived pattern statistics, independent of the Profile painter.
mod metrics;
pub use metrics::{Metrics, Stats, MAX_BUCKET};
use metrics::{Expected, Geometry};
use super::profile::Range;
use crate::scores::ENGINE_VERSION;
use quatrill_core::patterns::{DETECTOR_VERSION,Pattern};
use quatrill_content::library::{Library,ChartEntry};
use rusqlite::{Connection,OpenFlags,OptionalExtension,params};
use std::{collections::HashMap,path::{Path,PathBuf},sync::atomic::{AtomicBool,Ordering},time::Duration};

pub const METRICS_VERSION:u32=1;
pub(crate) const SCHEMA:&str=r#"
CREATE TABLE IF NOT EXISTS chart_patterns(
 chart_id TEXT PRIMARY KEY, detector_version INTEGER NOT NULL, metrics_version INTEGER NOT NULL,
 geometry TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS score_patterns(
 score_id INTEGER PRIMARY KEY, chart_id TEXT NOT NULL, rate REAL NOT NULL,
 played_at INTEGER NOT NULL, engine_version TEXT NOT NULL, accuracy REAL NOT NULL,
 total_heads INTEGER NOT NULL, detector_version INTEGER NOT NULL, metrics_version INTEGER NOT NULL,
 payload TEXT, rejection TEXT, CHECK ((payload IS NULL) != (rejection IS NULL))
);
PRAGMA user_version=5;
"#;
pub(super) const ELIGIBLE:&str="s.engine_version=?3 AND s.rate BETWEEN 0.5 AND 2.0 AND s.total_heads>0 AND s.judged_heads=s.total_heads AND s.grade!='N/A'";
pub(super) const MATCH:&str="p.score_id=s.id AND p.chart_id=s.chart_id AND p.rate=s.rate AND p.played_at=s.played_at AND p.engine_version=s.engine_version AND p.accuracy=s.accuracy AND p.total_heads=s.total_heads AND p.detector_version=?1 AND p.metrics_version=?2";
fn err(e:impl std::fmt::Display)->String{e.to_string()}
#[derive(Debug,Default)]
pub struct Summary {pub eligible:usize,pub analyzed:usize,pub rejected:usize,pub pending:usize,pub stats:Stats}

/// Completion-day date filtering, like Skills. No raw judgment or replay reads.
pub(crate) fn query(conn:&Connection,range:Range)->Result<Summary,String>{
    let today:i64=conn.query_row("SELECT CAST(julianday(date('now','localtime'))-2440587.5 AS INTEGER)",[],|r|r.get(0)).map_err(err)?;
    let sql=format!("SELECT p.payload,p.rejection FROM scores s LEFT JOIN score_patterns p ON {MATCH} WHERE {ELIGIBLE} AND CAST(julianday(date(s.played_at,'unixepoch','localtime'))-2440587.5 AS INTEGER) BETWEEN ?4 AND ?5");
    let mut q=conn.prepare(&sql).map_err(err)?;let mut rows=q.query(params![DETECTOR_VERSION,METRICS_VERSION,ENGINE_VERSION,range.first(today),today]).map_err(err)?;
    let mut out=Summary::default();
    while let Some(r)=rows.next().map_err(err)? {
        out.eligible+=1;
        let payload:Option<String>=r.get(0).map_err(err)?;let rejection:Option<String>=r.get(1).map_err(err)?;
        match payload {
            Some(p)=>{let stats:Stats=toml::from_str(&p).map_err(err)?;out.stats.merge(&stats);out.analyzed+=1;},
            None if rejection.is_some()=>out.rejected+=1,
            None=>out.pending+=1,
        }
    }
    Ok(out)
}
#[derive(Debug)]struct Pending{id:i64,chart_id:String,rate:f64,played_at:i64,accuracy:f64,expected:Expected}
fn pending(conn:&Connection,timing:bool)->Result<Vec<Pending>,String>{
    let (table,join,version)=if timing{("score_timing",super::timing::MATCH,super::timing::VERSION)}else{("score_patterns",MATCH,METRICS_VERSION)};
    let sql=format!("SELECT s.id,s.chart_id,s.rate,s.played_at,s.accuracy,s.total_heads,s.w1,s.w2,s.w3,s.w4,s.w5,s.miss,s.held,s.dropped,s.mines_hit,s.mines_avoided,s.points FROM scores s LEFT JOIN {table} p ON {join} WHERE {ELIGIBLE} AND p.score_id IS NULL ORDER BY s.chart_id,s.id DESC");
    let mut q=conn.prepare(&sql).map_err(err)?;let rows=q.query_map(params![DETECTOR_VERSION,version,ENGINE_VERSION],|r|Ok(Pending{id:r.get(0)?,chart_id:r.get(1)?,rate:r.get(2)?,played_at:r.get(3)?,accuracy:r.get(4)?,expected:Expected{total:r.get(5)?,counts:[r.get(6)?,r.get(7)?,r.get(8)?,r.get(9)?,r.get(10)?,r.get(11)?],held:r.get(12)?,dropped:r.get(13)?,mines_hit:r.get(14)?,mines_avoided:r.get(15)?,points:r.get(16)?}})).map_err(err)?;
    rows.collect::<Result<Vec<_>,_>>().map_err(err)
}
fn geometry(conn:&Connection,id:&str,charts:&HashMap<&str,Vec<&ChartEntry>>)->Result<Option<Geometry>,String>{
    let raw:Option<String>=conn.query_row("SELECT geometry FROM chart_patterns WHERE chart_id=?1 AND detector_version=?2 AND metrics_version=?3",params![id,DETECTOR_VERSION,METRICS_VERSION],|r|r.get(0)).optional().map_err(err)?;
    if let Some(raw)=raw {match Geometry::decode(&raw){Ok(g)=>return Ok(Some(g)),Err(e)=>eprintln!("Pattern geometry {id}: {e}; rebuilding")}}
    let Some(chart)=charts.get(id).and_then(|cs|cs.iter().find_map(|c|c.load().ok())) else{return Ok(None);};
    let g=Geometry::build(&chart.chart)?;
    conn.execute("INSERT OR REPLACE INTO chart_patterns VALUES(?1,?2,?3,?4)",params![id,DETECTOR_VERSION,METRICS_VERSION,g.encode()]).map_err(err)?;
    Ok(Some(g))
}
fn cache(conn:&Connection,p:&Pending,result:Result<Stats,String>)->Result<(),String>{
    let (payload,rejection)=match result {Ok(s)=>(Some(toml::to_string(&s).map_err(err)?),None),Err(e)=>(None,Some(e))};
    conn.execute("INSERT OR REPLACE INTO score_patterns(score_id,chart_id,rate,played_at,engine_version,accuracy,total_heads,detector_version,metrics_version,payload,rejection) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",params![p.id,p.chart_id,p.rate,p.played_at,ENGINE_VERSION,p.accuracy,p.expected.total,DETECTOR_VERSION,METRICS_VERSION,payload,rejection]).map_err(err)?;Ok(())
}
/// Only one score's raw judgments and one chart geometry are held at a time.
/// Missing charts remain pending; malformed scores are recorded as rejected.
/// The same cancellation flag as SSR prevents simultaneous background jobs.
pub(super) fn calculate(score_db:&Path,library_db:&Path,stop:&AtomicBool)->Result<usize,String>{calculate_for(score_db,library_db,stop,false)}
pub(super) fn calculate_timing(score_db:&Path,library_db:&Path,stop:&AtomicBool)->Result<usize,String>{calculate_for(score_db,library_db,stop,true)}
fn calculate_for(score_db:&Path,library_db:&Path,stop:&AtomicBool,timing:bool)->Result<usize,String>{
    let conn=Connection::open_with_flags(score_db,OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(err)?;
    conn.busy_timeout(Duration::from_millis(500)).map_err(err)?;
    let jobs=pending(&conn,timing)?;if jobs.is_empty()||stop.load(Ordering::Relaxed){return Ok(0);}
    let charts=match Library::open_reader(library_db).and_then(|l|l.charts()){Ok(c)=>c,Err(e)=>{eprintln!("Analytics library unavailable: {e}; using cached geometry only");vec![]}};
    if stop.load(Ordering::Relaxed){return Ok(0);}
    let mut by_id=HashMap::<&str,Vec<&ChartEntry>>::new();for c in &charts{if c.root_available{by_id.entry(&c.chart_id).or_default().push(c);}}
    let mut previous=None;let mut loaded=None;let mut count=0;
    for p in jobs {
        if stop.load(Ordering::Relaxed){break;}
        if previous.as_deref()!=Some(p.chart_id.as_str()) {
            loaded=match geometry(&conn,&p.chart_id,&by_id){Ok(g)=>g,Err(e)=>{eprintln!("Analytics chart {}: {e}",p.chart_id);None}};
            previous=Some(p.chart_id.clone());
        }
        let Some(g)=loaded.as_ref() else{continue;};
        if stop.load(Ordering::Relaxed){break;}
        let raw:Option<String>=conn.query_row("SELECT judgments_tsv FROM scores WHERE id=?1 AND chart_id=?2 AND rate=?3 AND played_at=?4 AND accuracy=?5 AND engine_version=?6 AND total_heads=?7",params![p.id,p.chart_id,p.rate,p.played_at,p.accuracy,ENGINE_VERSION,p.expected.total],|r|r.get(0)).optional().map_err(err)?;
        let Some(raw)=raw else{continue;};
        if timing {
            let result=metrics::analyze_timing(g,&raw,p.rate,&p.expected);
            if stop.load(Ordering::Relaxed){break;}
            if let Err(e)=&result{eprintln!("Timing score {}: {e}",p.id);}else{count+=1;}
            let (payload,rejection)=match result {Ok(s)=>(Some(toml::to_string(&s).map_err(err)?),None),Err(e)=>(None,Some(e))};
            conn.execute("INSERT OR REPLACE INTO score_timing(score_id,chart_id,rate,played_at,engine_version,accuracy,total_heads,detector_version,timing_version,payload,rejection) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",params![p.id,p.chart_id,p.rate,p.played_at,ENGINE_VERSION,p.accuracy,p.expected.total,DETECTOR_VERSION,super::timing::VERSION,payload,rejection]).map_err(err)?;
        }else{
            let result=metrics::analyze(g,&raw,p.rate,&p.expected);
            if stop.load(Ordering::Relaxed){break;}
            if let Err(e)=&result{eprintln!("Pattern score {}: {e}",p.id);}else{count+=1;}
            cache(&conn,&p,result)?;
        }
    }
    Ok(count)
}
/// Headless diagnostics. --pattern-summary only reads derived data after Store
/// initialization; --pattern-backfill first runs the same worker synchronously.
pub fn cli(library_db:Option<PathBuf>,backfill:bool)->Result<(),String>{
    let path=crate::scores::path()?;let store=crate::scores::Store::open(&path)?;
    if backfill {let library=library_db.map(Ok).unwrap_or_else(quatrill_content::library::default_db_path)?;let n=calculate(&path,&library,&AtomicBool::new(false))?;eprintln!("Newly analyzed scores: {n}");}
    let s=store.pattern_summary(Range::All)?;
    println!("eligible\tanalyzed\trejected\tpending\n{}\t{}\t{}\t{}",s.eligible,s.analyzed,s.rejected,s.pending);
    fn fmt(v:Option<f64>)->String{v.map(|v|format!("{v:.3}")).unwrap_or_else(||"NA".into())}
    println!("pattern\tbucket_rps\tnotes\taccuracy\tmarvelous_pct\tmiss_pct\tmean_offset_ms\tdeviation_ms\tmean_rps\tmean_nps\tmarvelous\tperfect\tgreat\tgood\tbad\tmiss");
    for (p,data) in Pattern::ALL.into_iter().zip(&s.stats.patterns){
        let print=|bucket:&str,m:&Metrics|println!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",p.name(),bucket,m.notes(),fmt(m.accuracy()),fmt(m.marvelous_pct()),fmt(m.miss_pct()),fmt(m.mean_offset_ms()),fmt(m.deviation_ms()),fmt(m.mean_rps()),fmt(m.mean_nps()),m.counts[0],m.counts[1],m.counts[2],m.counts[3],m.counts[4],m.counts[5]);
        print("All",&data.total);for b in &data.buckets{let label=if b.lower_rps==MAX_BUCKET{format!("{}+",MAX_BUCKET)}else{format!("{}-{}",b.lower_rps,b.lower_rps+1)};print(&label,&b.metrics);}
    }
    println!("special\tsuccess\tfailure");for (name,m) in ["Hold","Roll","Mine","Lift"].into_iter().zip(&s.stats.special){println!("{name}\t{}\t{}",m.success,m.failure);}
    Ok(())
}

#[cfg(test)]mod tests;
