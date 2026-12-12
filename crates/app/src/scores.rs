//! R07: durable local attempts, separate from rebuildable library/media caches.
use crate::{game::Game,ui::gameplay::Options};
use quatrill_core::chart::CompiledChart;
use rusqlite::{Connection,OptionalExtension,TransactionBehavior,params};
use std::{fmt::Write as _,path::{Path,PathBuf},time::{Duration,SystemTime,UNIX_EPOCH}};

// Bump this whenever judgment/replay semantics change, not for UI-only changes.
pub const ENGINE_VERSION:&str="quatrill-j4-wife3-v1";
const SCHEMA:&str= r#"
CREATE TABLE IF NOT EXISTS scores (
 id INTEGER PRIMARY KEY, chart_id TEXT NOT NULL, rate_key INTEGER NOT NULL,
 rate REAL NOT NULL, played_at INTEGER NOT NULL, engine_version TEXT NOT NULL,
 app_version TEXT NOT NULL, offset_ms REAL NOT NULL, title TEXT NOT NULL,
 artist TEXT NOT NULL, difficulty TEXT NOT NULL, accuracy REAL NOT NULL,
 grade TEXT NOT NULL, max_combo INTEGER NOT NULL, msd REAL, mean_offset_ms REAL,
 w1 INTEGER NOT NULL, w2 INTEGER NOT NULL, w3 INTEGER NOT NULL, w4 INTEGER NOT NULL,
 w5 INTEGER NOT NULL, miss INTEGER NOT NULL, held INTEGER NOT NULL, dropped INTEGER NOT NULL,
 mines_hit INTEGER NOT NULL, mines_avoided INTEGER NOT NULL, points REAL NOT NULL,
 judged_heads INTEGER NOT NULL, total_heads INTEGER NOT NULL, late_edges INTEGER NOT NULL,
 clock_rejected INTEGER NOT NULL, settings_toml TEXT NOT NULL,
 judgments_tsv TEXT NOT NULL, inputs_tsv TEXT NOT NULL, clears_tsv TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS scores_pb ON scores(chart_id,rate_key,engine_version,accuracy DESC,max_combo DESC,id ASC);
CREATE INDEX IF NOT EXISTS scores_recent ON scores(chart_id,id DESC);
PRAGMA user_version=1;
"#;
fn err(e:impl std::fmt::Display)->String{e.to_string()}
pub fn path()->Result<PathBuf,String>{
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p|p.is_absolute())
        .or_else(||std::env::var_os("HOME").map(PathBuf::from).map(|p|p.join(".local/share")))
        .map(|p|p.join("quatrill/scores.db")).ok_or("HOME or XDG_DATA_HOME required".into())
}
// Library rate controls use tenths; milli-rate keys avoid floating point lookup drift.
pub fn rate_key(rate:f64)->i64{(rate*1000.0).round() as i64}
#[derive(Clone,Debug)]
pub struct Best {pub accuracy:f64,pub grade:String,pub combo:i64}
#[derive(Clone,Debug)]
pub struct Ranked {pub id:i64,pub score:Best}
#[derive(Clone,Debug)]
pub enum SaveStatus {Autoplay,Preview,Unranked,Saved{id:i64,new_best:bool,previous:Option<Best>},Failed(String)}
pub struct Store{conn:Connection}
impl Store {
    pub fn open(path:&Path)->Result<Self,String>{
        if let Some(parent)=path.parent().filter(|p|!p.as_os_str().is_empty()){std::fs::create_dir_all(parent).map_err(err)?;}
        Self::init(Connection::open(path).map_err(err)?)
    }
    fn init(conn:Connection)->Result<Self,String>{
        conn.busy_timeout(Duration::from_millis(500)).map_err(err)?;
        let version:i64=conn.query_row("PRAGMA user_version",[],|r|r.get(0)).map_err(err)?;
        if version>1{return Err(format!("Unsupported score database schema {version}"));}
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;").map_err(err)?;
        conn.execute_batch(SCHEMA).map_err(err)?;Ok(Self{conn})
    }
    pub fn best(&self,id:&str,rate:f64)->Result<Option<Best>,String>{best(&self.conn,id,rate)}
    pub fn top_five(&self,id:&str,rate:f64)->Result<Vec<Ranked>,String>{
        let mut q=self.conn.prepare("SELECT id,accuracy,grade,max_combo FROM scores WHERE chart_id=?1 AND rate_key=?2 AND engine_version=?3 ORDER BY accuracy DESC,max_combo DESC,id ASC LIMIT 5").map_err(err)?;
        let rows=q.query_map(params![id,rate_key(rate),ENGINE_VERSION],|r|Ok(Ranked{id:r.get(0)?,score:Best{accuracy:r.get(1)?,grade:r.get(2)?,combo:r.get(3)?}})).map_err(err)?;
        rows.collect::<Result<Vec<_>,_>>().map_err(err)
    }
    pub fn recent(&self)->Result<Vec<String>,String>{
        let mut q=self.conn.prepare("SELECT chart_id FROM scores GROUP BY chart_id ORDER BY MAX(id) DESC LIMIT 100").map_err(err)?;
        let rows=q.query_map([],|r|r.get::<_,String>(0)).map_err(err)?;
        rows.collect::<Result<Vec<_>,_>>().map_err(err)
    }
    // Only completed manual attempts from the Library are eligible. One atomic
    // row contains both the summary and raw replay inputs; no orphan files.
    pub fn save(&mut self,id:&str,title:&str,artist:&str,difficulty:&str,chart:&CompiledChart,j:&Game<'_>,rate:f64,offset_ms:f64,msd:Option<f32>,options:&Options)->Result<SaveStatus,String>{
        if j.autoplay(){return Ok(SaveStatus::Autoplay);}
        if !j.complete||j.restart_pending||j.engine.score.total_heads==0{return Ok(SaveStatus::Unranked);}
        let s=&j.engine.score;
        let settings=toml::to_string(options).map_err(err)?;
        let mut judgments=String::from("note\trow\tlane\tjudgment\treal_us\toffset_real_us\n");
        for e in &j.engine.events{let n=&chart.notes()[e.note];writeln!(judgments,"{}\t{}\t{}\t{:?}\t{}\t{}",e.note,n.row,n.lane,e.kind,e.at_us,e.offset_us.map(|v|v.to_string()).unwrap_or_default()).map_err(err)?;}
        let mut inputs=String::from("source_us\tlane\tdown\n");
        for e in &j.engine.edges{writeln!(inputs,"{}\t{}\t{}",e.source_us,e.lane,u8::from(e.down)).map_err(err)?;}
        let clears=j.engine.clears.iter().map(|t|format!("{t}\n")).collect::<String>();
        let timestamp=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
        let tx=self.conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
        let previous=best(&tx,id,rate)?;
        let accuracy=s.final_accuracy();
        let new_best=previous.as_ref().is_none_or(|b|accuracy>b.accuracy||(accuracy==b.accuracy&&s.max_combo as i64>b.combo));
        tx.execute("INSERT INTO scores(chart_id,rate_key,rate,played_at,engine_version,app_version,offset_ms,title,artist,difficulty,accuracy,grade,max_combo,msd,mean_offset_ms,w1,w2,w3,w4,w5,miss,held,dropped,mines_hit,mines_avoided,points,judged_heads,total_heads,late_edges,clock_rejected,settings_toml,judgments_tsv,inputs_tsv,clears_tsv) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?33,?34)",params![id,rate_key(rate),rate,timestamp,ENGINE_VERSION,env!("CARGO_PKG_VERSION"),offset_ms,title,artist,difficulty,accuracy,s.grade(),s.max_combo as i64,msd.map(f64::from),s.mean_offset_ms(),s.counts[0] as i64,s.counts[1] as i64,s.counts[2] as i64,s.counts[3] as i64,s.counts[4] as i64,s.counts[5] as i64,s.held as i64,s.dropped as i64,s.mines_hit as i64,s.mines_avoided as i64,s.points,s.judged_heads as i64,s.total_heads as i64,j.engine.late_edges as i64,j.clock_rejected as i64,settings,judgments,inputs,clears]).map_err(err)?;
        let id=tx.last_insert_rowid();tx.commit().map_err(err)?;Ok(SaveStatus::Saved{id,new_best,previous})
    }
}
fn best(conn:&Connection,id:&str,rate:f64)->Result<Option<Best>,String>{
    conn.query_row("SELECT accuracy,grade,max_combo FROM scores WHERE chart_id=?1 AND rate_key=?2 AND engine_version=?3 ORDER BY accuracy DESC,max_combo DESC,id ASC LIMIT 1",params![id,rate_key(rate),ENGINE_VERSION],|r|Ok(Best{accuracy:r.get(0)?,grade:r.get(1)?,combo:r.get(2)?})).optional().map_err(err)
}

#[cfg(test)]mod tests{
    use super::*;
    use crate::feedback::Mode;
    use quatrill_core::{chart::{Note,NoteKind},judgment::Edge};
    #[test]fn score_roundtrip_pb_rate_and_assisted(){
        let chart=CompiledChart::new(vec![Note{row:0,lane:0,kind:NoteKind::Tap,hit_us:0,tail_row:None,end_us:None,judgable:true,keysound_index:None}]);
        let mut db=Store::init(Connection::open_in_memory().unwrap()).unwrap();let options=Options::default();
        let mut game=Game::new(&chart,1.0,false,0.0,Mode::H0,false);
        let save=|db:&mut Store,j:&Game<'_>,id:&str,rate:f64|db.save(id,"Song","Artist","Hard",&chart,j,rate,0.0,None,&options).unwrap();
        assert!(matches!(save(&mut db,&game,"a",1.0),SaveStatus::Unranked));
        game.engine.input(Edge{source_us:0,lane:0,down:true});game.engine.advance(500_000);game.complete=true;
        assert!(matches!(save(&mut db,&game,"a",1.0),SaveStatus::Saved{new_best:true,..}));
        assert!(matches!(save(&mut db,&game,"a",1.0),SaveStatus::Saved{new_best:false,..}));
        assert!(db.best("a",1.1).unwrap().is_none());assert_eq!(db.best("a",1.0).unwrap().unwrap().accuracy,100.0);
        assert!(matches!(save(&mut db,&game,"b",1.0),SaveStatus::Saved{new_best:true,..}));
        let mut auto=Game::new(&chart,1.0,true,0.0,Mode::H0,false);auto.complete=true;
        assert!(matches!(save(&mut db,&auto,"c",1.0),SaveStatus::Autoplay));assert_eq!(db.recent().unwrap(),vec!["b".to_string(),"a".to_string()]);
        let top=db.top_five("a",1.0).unwrap();assert_eq!(top.len(),2);assert!(top[0].id<top[1].id);
        assert!(db.top_five("a",1.1).unwrap().is_empty());
        // More attempts than display slots; the limit and PB ordering agree.
        for _ in 0..5{save(&mut db,&game,"a",1.0);}
        let top=db.top_five("a",1.0).unwrap();assert_eq!(top.len(),5);
        assert!(top.windows(2).all(|w|w[0].id<w[1].id));
        assert_eq!(top[0].score.accuracy,db.best("a",1.0).unwrap().unwrap().accuracy);
        let raw:String=db.conn.query_row("SELECT inputs_tsv FROM scores WHERE chart_id='a' LIMIT 1",[],|r|r.get(0)).unwrap();assert!(raw.contains("0\t0\t1"));
        assert_eq!(rate_key(f64::from(1.1_f32)),rate_key(1.1));
    }
}
