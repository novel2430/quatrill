//! R07: durable local attempts, separate from rebuildable library/media caches.
use crate::{game::Game,ui::gameplay::Options};
use quatrill_core::chart::CompiledChart;
use rusqlite::{Connection,OptionalExtension,TransactionBehavior,params};
use std::{path::{Path,PathBuf},time::{Duration,SystemTime,UNIX_EPOCH}};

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
/// Lightweight historical summary: intentionally excludes all replay payloads.
#[derive(Clone,Debug)]
pub struct HistoryRecord {
    pub id:i64, pub chart_id:String, pub rate_key:i64, pub rate:f64,
    pub played_at:i64, pub date:String, pub engine_version:String,
    pub title:String, pub artist:String, pub difficulty:String,
    pub accuracy:f64, pub grade:String, pub combo:i64, pub msd:Option<f64>,
}
#[derive(Clone,Debug)]
pub struct ChartSummary {pub latest:usize,pub best:usize,pub attempts:usize}
#[derive(Default,Debug)]
pub struct HistorySnapshot {pub records:Vec<HistoryRecord>,pub songs:Vec<ChartSummary>}
impl HistorySnapshot {
    fn from_records(mut records:Vec<HistoryRecord>)->Self {
        use std::collections::HashMap;
        records.sort_by(|a,b|b.played_at.cmp(&a.played_at).then_with(||b.id.cmp(&a.id)));
        let mut songs:Vec<ChartSummary>=Vec::new();
        let mut groups=HashMap::<&str,usize>::new();
        let mut bests=HashMap::<(&str,i64,&str),usize>::new();
        for (i,r) in records.iter().enumerate(){
            let group=*groups.entry(&r.chart_id).or_insert_with(||{
                let n=songs.len();songs.push(ChartSummary{latest:i,best:i,attempts:0});n
            });
            songs[group].attempts+=1;
            let best=bests.entry((&r.chart_id,r.rate_key,&r.engine_version)).or_insert(i);
            let b=&records[*best];
            if r.accuracy>b.accuracy || (r.accuracy==b.accuracy && (r.combo>b.combo || (r.combo==b.combo && r.id<b.id))){*best=i;}
        }
        for song in &mut songs{
            let r=&records[song.latest];
            song.best=bests[&(r.chart_id.as_str(),r.rate_key,r.engine_version.as_str())];
        }
        drop(bests);drop(groups);
        Self{records,songs}
    }
}
#[derive(Debug)]
pub struct RecordedScore {
    pub record:HistoryRecord, pub mean_offset:Option<f64>, pub counts:[u64;6],
    pub heads:u64, pub total:u64, pub bins:Option<[usize;19]>,
    pub held:u64,pub dropped:u64,pub mines_hit:u64,pub mines_avoided:u64,
}
// Historical results use stored statistics, never recompute using today's engine.
fn recorded_bins(raw:&str)->Option<[usize;19]>{
    let mut lines=raw.lines();
    if lines.next()? != "note\trow\tlane\tjudgment\treal_us\toffset_real_us" {return None;}
    let mut bins=[0;19];
    for line in lines {
        let mut p=line.split('\t');
        let _=p.next()?;let _=p.next()?;let _=p.next()?;
        let kind=p.next()?;let _=p.next()?;let offset=p.next()?;
        if matches!(kind,"W1"|"W2"|"W3"|"W4"|"W5") && !offset.is_empty(){
            let us=offset.parse::<i64>().ok()?;
            bins[((us as f64/20_000.0).round() as i64+9).clamp(0,18) as usize]+=1;
        }
    }
    Some(bins)
}
fn history_record(r:&rusqlite::Row<'_>)->rusqlite::Result<HistoryRecord>{
    Ok(HistoryRecord{id:r.get(0)?,chart_id:r.get(1)?,rate_key:r.get(2)?,rate:r.get(3)?,played_at:r.get(4)?,date:r.get(5)?,engine_version:r.get(6)?,title:r.get(7)?,artist:r.get(8)?,difficulty:r.get(9)?,accuracy:r.get(10)?,grade:r.get(11)?,combo:r.get(12)?,msd:r.get(13)?})
}
const HISTORY_SQL:&str="SELECT id,chart_id,rate_key,rate,played_at,COALESCE(strftime('%Y-%m-%d %H:%M:%S',played_at,'unixepoch','localtime'),CAST(played_at AS TEXT)),engine_version,title,artist,difficulty,accuracy,grade,max_combo,msd FROM scores";
// Keep the previous-best snapshot available to future consumers even though
// R05-R3 no longer displays it in Results.
#[derive(Clone,Debug)]
pub enum SaveStatus {Replay{ id:i64, legacy:bool, verified:bool },Autoplay,Preview,Unranked,Saved{id:i64,new_best:bool,#[allow(dead_code)] previous:Option<Best>},Failed(String)}
pub struct Store{conn:Connection}
impl Store {
    pub fn open(path:&Path)->Result<Self,String>{
        if let Some(parent)=path.parent().filter(|p|!p.as_os_str().is_empty()){std::fs::create_dir_all(parent).map_err(err)?;}
        let store=Self::init(Connection::open(path).map_err(err)?)?;
        if let Err(e)=crate::analytics::recover(&store.conn){eprintln!("Analytics recovery: {e}");}
        Ok(store)
    }
    fn init(mut conn:Connection)->Result<Self,String>{
        conn.busy_timeout(Duration::from_millis(500)).map_err(err)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;").map_err(err)?;
        let tx=conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
        let version:i64=tx.query_row("PRAGMA user_version",[],|r|r.get(0)).map_err(err)?;
        if version>6{return Err(format!("Unsupported score database schema {version}"));}
        tx.execute_batch(SCHEMA).map_err(err)?;
        if version<2 {tx.execute_batch("ALTER TABLE scores ADD COLUMN replay_tsv TEXT; PRAGMA user_version=2;").map_err(err)?;}
        if version<3 {tx.execute_batch(crate::analytics::SCHEMA).map_err(err)?;tx.execute_batch("ALTER TABLE scores ADD COLUMN attempt_key TEXT; CREATE UNIQUE INDEX scores_attempt_key ON scores(attempt_key); PRAGMA user_version=3;").map_err(err)?;}
        if version<4 {tx.execute_batch(crate::analytics::rating::SCHEMA).map_err(err)?;}
        if version<5 {tx.execute_batch(crate::analytics::patterns::SCHEMA).map_err(err)?;}
        if version<6 {tx.execute_batch(crate::analytics::timing::SCHEMA).map_err(err)?;}
        tx.commit().map_err(err)?;Ok(Self{conn})
    }
    pub(crate) fn persist_attempt(&self,a:&crate::analytics::Attempt){if let Err(e)=crate::analytics::write(&self.conn,a,None){eprintln!("Analytics attempt save: {e}");}}
    pub fn activity(&self,charts:&[quatrill_content::library::ChartEntry],from_ms:i64,to_ms:i64)->Result<crate::analytics::Activity,String>{crate::analytics::activity_query(&self.conn,charts,from_ms,to_ms)}
    pub fn profile(&self,charts:&[quatrill_content::library::ChartEntry],range:crate::analytics::profile::Range)->Result<crate::analytics::profile::Profile,String>{crate::analytics::profile::query(&self.conn,charts,range)}
    pub fn progression(&self)->Result<crate::analytics::progression::History,String>{crate::analytics::progression::query(&self.conn)}
    pub fn timing_summary(&self,range:crate::analytics::profile::Range)->Result<crate::analytics::timing::Summary,String>{crate::analytics::timing::query(&self.conn,range)}
    pub fn pattern_summary(&self,range:crate::analytics::profile::Range)->Result<crate::analytics::patterns::Summary,String>{crate::analytics::patterns::query(&self.conn,range)}
    pub fn ratings(&self,range:crate::analytics::profile::Range)->Result<crate::analytics::rating::Summary,String>{crate::analytics::rating::query(&self.conn,range)}
    pub fn best(&self,id:&str,rate:f64)->Result<Option<Best>,String>{best(&self.conn,id,rate)}
    pub fn top_five(&self,id:&str,rate:f64)->Result<Vec<Ranked>,String>{
        self.top_five_version(id,rate,ENGINE_VERSION)
    }
    pub fn top_five_version(&self,id:&str,rate:f64,version:&str)->Result<Vec<Ranked>,String>{
        let mut q=self.conn.prepare("SELECT id,accuracy,grade,max_combo FROM scores WHERE chart_id=?1 AND rate_key=?2 AND engine_version=?3 ORDER BY accuracy DESC,max_combo DESC,id ASC LIMIT 5").map_err(err)?;
        let rows=q.query_map(params![id,rate_key(rate),version],|r|Ok(Ranked{id:r.get(0)?,score:Best{accuracy:r.get(1)?,grade:r.get(2)?,combo:r.get(3)?}})).map_err(err)?;
        rows.collect::<Result<Vec<_>,_>>().map_err(err)
    }
    pub fn replay(&self,id:i64,chart_id:&str)->Result<crate::replay::Record,String>{
        self.conn.query_row("SELECT id,rate,offset_ms,engine_version,replay_tsv,inputs_tsv,clears_tsv,judgments_tsv,accuracy,points,max_combo,late_edges FROM scores WHERE id=?1 AND chart_id=?2",params![id,chart_id],|r|Ok(crate::replay::Record{id:r.get(0)?,rate:r.get(1)?,offset_ms:r.get(2)?,engine_version:r.get(3)?,journal:r.get(4)?,inputs:r.get(5)?,clears:r.get(6)?,judgments:r.get(7)?,accuracy:r.get(8)?,points:r.get(9)?,combo:r.get(10)?,late_edges:r.get(11)?})).optional().map_err(err)?.ok_or("Replay score not found for this chart".into())
    }
    pub fn chart_count(&self,id:&str)->Result<usize,String>{
        self.conn.query_row("SELECT COUNT(*) FROM scores WHERE chart_id=?1",[id],|r|r.get::<_,i64>(0)).map(|n|n as usize).map_err(err)
    }
    pub fn chart_history(&self,id:&str)->Result<Vec<HistoryRecord>,String>{
        let mut q=self.conn.prepare(&format!("{HISTORY_SQL} WHERE chart_id=?1 ORDER BY played_at DESC,id DESC")).map_err(err)?;
        let rows=q.query_map([id],history_record).map_err(err)?;
        rows.collect::<Result<Vec<_>,_>>().map_err(err)
    }
    pub fn recorded(&self,id:i64)->Result<RecordedScore,String>{
        // Only the selected record's judgments are loaded, never its journal.
        let sql=HISTORY_SQL.replace(" FROM scores",",mean_offset_ms,w1,w2,w3,w4,w5,miss,judged_heads,total_heads,judgments_tsv,held,dropped,mines_hit,mines_avoided FROM scores WHERE id=?1");
        self.conn.query_row(&sql,[id],|r|{
            let raw:String=r.get(23)?;
            Ok(RecordedScore{record:history_record(r)?,mean_offset:r.get(14)?,counts:[r.get(15)?,r.get(16)?,r.get(17)?,r.get(18)?,r.get(19)?,r.get(20)?],heads:r.get(21)?,total:r.get(22)?,bins:recorded_bins(&raw),held:r.get(24)?,dropped:r.get(25)?,mines_hit:r.get(26)?,mines_avoided:r.get(27)?})
        }).optional().map_err(err)?.ok_or_else(||"Recorded score not found".into())
    }
    pub fn history(&self)->Result<HistorySnapshot,String>{
        let mut q=self.conn.prepare(HISTORY_SQL).map_err(err)?;
        let rows=q.query_map([],|r|Ok(HistoryRecord{
            id:r.get(0)?,chart_id:r.get(1)?,rate_key:r.get(2)?,rate:r.get(3)?,
            played_at:r.get(4)?,date:r.get(5)?,engine_version:r.get(6)?,title:r.get(7)?,
            artist:r.get(8)?,difficulty:r.get(9)?,accuracy:r.get(10)?,grade:r.get(11)?,
            combo:r.get(12)?,msd:r.get(13)?,
        })).map_err(err)?;
        Ok(HistorySnapshot::from_records(rows.collect::<Result<Vec<_>,_>>().map_err(err)?))
    }
    pub fn recent(&self)->Result<Vec<String>,String>{
        let mut q=self.conn.prepare("SELECT chart_id FROM scores GROUP BY chart_id ORDER BY MAX(id) DESC LIMIT 100").map_err(err)?;
        let rows=q.query_map([],|r|r.get::<_,String>(0)).map_err(err)?;
        rows.collect::<Result<Vec<_>,_>>().map_err(err)
    }
    // Only completed manual attempts from the Library are eligible. One atomic
    // row contains both the summary and raw replay inputs; no orphan files.
    #[cfg(test)]
    pub fn save(&mut self,id:&str,title:&str,artist:&str,difficulty:&str,chart:&CompiledChart,j:&Game<'_>,rate:f64,msd:Option<f32>,options:&Options)->Result<SaveStatus,String>{
        self.save_with_attempt(id,title,artist,difficulty,chart,j,rate,msd,options,None)
    }
    pub(crate) fn save_with_attempt(&mut self,id:&str,title:&str,artist:&str,difficulty:&str,chart:&CompiledChart,j:&Game<'_>,rate:f64,msd:Option<f32>,options:&Options,attempt:Option<&crate::analytics::Attempt>)->Result<SaveStatus,String>{
        if let Some(status)=j.replay_status(){return Ok(status);}
        if j.autoplay(){return Ok(SaveStatus::Autoplay);}
        if !j.complete||j.restart_pending||j.engine.score.total_heads==0{return Ok(SaveStatus::Unranked);}
        let started=std::time::Instant::now();
        let s=&j.engine.score;
        let offset_ms=j.timing.effective_ms();
        let mut snapshot=toml::Value::try_from(options).map_err(err)?;
        let table=snapshot.as_table_mut().ok_or("Invalid settings snapshot")?;
        table.insert("offset_ms".into(),toml::Value::Float(j.timing.global_ms));
        table.insert("song_offset_ms".into(),toml::Value::Float(j.timing.song_ms));
        table.insert("visual_offset_ms".into(),toml::Value::Float(j.timing.visual_ms));
        table.insert("effective_offset_ms".into(),toml::Value::Float(offset_ms));
        let settings=toml::to_string(&snapshot).map_err(err)?;
        let judgments=crate::replay::judgments(chart,&j.engine);
        let journal=j.engine.operations().map(crate::replay::encode);
        let inputs=crate::replay::inputs(&j.engine);
        let clears=crate::replay::clears(&j.engine);
        let timestamp=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
        let tx=self.conn.transaction_with_behavior(TransactionBehavior::Immediate).map_err(err)?;
        let previous=best(&tx,id,rate)?;
        let accuracy=s.final_accuracy();
        let new_best=previous.as_ref().is_none_or(|b|accuracy>b.accuracy||(accuracy==b.accuracy&&s.max_combo as i64>b.combo));
        tx.execute("INSERT INTO scores(chart_id,rate_key,rate,played_at,engine_version,app_version,offset_ms,title,artist,difficulty,accuracy,grade,max_combo,msd,mean_offset_ms,w1,w2,w3,w4,w5,miss,held,dropped,mines_hit,mines_avoided,points,judged_heads,total_heads,late_edges,clock_rejected,settings_toml,judgments_tsv,inputs_tsv,clears_tsv,replay_tsv,attempt_key) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?33,?34,?35,?36)",params![id,rate_key(rate),rate,timestamp,ENGINE_VERSION,env!("CARGO_PKG_VERSION"),offset_ms,title,artist,difficulty,accuracy,s.grade(),s.max_combo as i64,msd.map(f64::from),s.mean_offset_ms(),s.counts[0] as i64,s.counts[1] as i64,s.counts[2] as i64,s.counts[3] as i64,s.counts[4] as i64,s.counts[5] as i64,s.held as i64,s.dropped as i64,s.mines_hit as i64,s.mines_avoided as i64,s.points,s.judged_heads as i64,s.total_heads as i64,j.engine.late_edges as i64,j.clock_rejected as i64,settings,judgments,inputs,clears,journal,attempt.map(|a|a.key.as_str())]).map_err(err)?;
        let id=tx.last_insert_rowid();
        if let Some(a)=attempt {
            // A failed analytics statement must not discard an otherwise valid score.
            if let Err(e)=crate::analytics::write(&tx,a,Some(id)){eprintln!("Analytics score link: {e}");}
        }
        tx.commit().map_err(err)?;
        if std::env::var_os("QUATRILL_REPLAY_DIAGNOSTICS").as_deref()==Some(std::ffi::OsStr::new("1")){
            eprintln!("Replay save: id={id} ops={} journal_bytes={} elapsed_ms={:.3}",j.engine.operations().map_or(0,|ops|ops.len()),journal.as_ref().map_or(0,String::len),started.elapsed().as_secs_f64()*1000.0);
        }
        Ok(SaveStatus::Saved{id,new_best,previous})
    }
}
fn best(conn:&Connection,id:&str,rate:f64)->Result<Option<Best>,String>{
    conn.query_row("SELECT accuracy,grade,max_combo FROM scores WHERE chart_id=?1 AND rate_key=?2 AND engine_version=?3 ORDER BY accuracy DESC,max_combo DESC,id ASC LIMIT 1",params![id,rate_key(rate),ENGINE_VERSION],|r|Ok(Best{accuracy:r.get(0)?,grade:r.get(1)?,combo:r.get(2)?})).optional().map_err(err)
}

#[cfg(test)]mod tests{
    use super::*;
    use crate::feedback::Mode;
    use quatrill_core::{chart::{Note,NoteKind},judgment::Edge};
    #[test]fn analytics_v2_migration_link_and_late_checkpoint(){
        use crate::analytics::{Attempt,Counts,Metadata,Outcome};
        let chart=CompiledChart::new(vec![Note{row:0,lane:0,kind:NoteKind::Tap,hit_us:0,tail_row:None,end_us:None,judgable:true,keysound_index:None}]);
        let mut db=Store::init(Connection::open_in_memory().unwrap()).unwrap();
        let mut game=Game::new(&chart,1.0,false,0.0,Mode::H0,false);
        game.engine.input(Edge{source_us:0,lane:0,down:true});game.engine.advance(500_000);game.complete=true;
        let SaveStatus::Saved{id:old,..}=db.save("a","Song","Artist","Hard",&chart,&game,1.0,None,&Options::default()).unwrap() else{panic!("not saved")};
        db.conn.execute_batch("DROP INDEX scores_attempt_key; ALTER TABLE scores DROP COLUMN attempt_key; DROP TABLE play_sessions; DROP TABLE score_ratings; DROP TABLE score_patterns; DROP TABLE chart_patterns; DROP TABLE score_timing; PRAGMA user_version=2;").unwrap();
        let mut db=Store::init(db.conn).unwrap();assert_eq!(db.recorded(old).unwrap().record.accuracy,100.0);assert!(db.replay(old,"a").unwrap().journal.is_some());
        let mut a=Attempt{key:"unique".into(),owner:"test".into(),meta:Metadata{chart_id:"a".into(),title:"Song".into(),artist:"Artist".into(),difficulty:"Hard".into(),pack:"Pack".into(),rate:1.0,msd:None,chart_duration_ms:1000},started_at_ms:1000,updated_at_ms:2000,active_ns:1_000_000_000,paused_ns:0,elapsed_ns:1_000_000_000,counts:Counts::from(&game.engine.score),outcome:Outcome::InProgress};
        crate::analytics::write(&db.conn,&a,None).unwrap();let checkpoint=a.clone();
        a.outcome=Outcome::Completed;a.active_ns=2_000_000_000;a.elapsed_ns=a.active_ns;a.updated_at_ms=3000;
        let SaveStatus::Saved{id,..}=db.save_with_attempt("a","Song","Artist","Hard",&chart,&game,1.0,None,&Options::default(),Some(&a)).unwrap() else{panic!("not saved")};
        crate::analytics::write(&db.conn,&checkpoint,None).unwrap();
        let row:(i64,String,i64)=db.conn.query_row("SELECT score_id,outcome,active_play_ms FROM play_sessions",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();assert_eq!(row,(id,"completed".into(),2000));
        let activity=db.activity(&[],i64::MIN,i64::MAX).unwrap();assert_eq!((activity.attempts,activity.recorded_ms,activity.legacy_completed,activity.legacy_time_unknown),(2,2000,1,1));
        // Analytics failure must not discard the score or double-count the stale checkpoint.
        a.key="failure".into();a.outcome=Outcome::InProgress;crate::analytics::write(&db.conn,&a,None).unwrap();a.outcome=Outcome::Completed;
        db.conn.execute_batch("CREATE TRIGGER block_session_update BEFORE UPDATE ON play_sessions WHEN NEW.outcome='completed' BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
        assert!(matches!(db.save_with_attempt("a","Song","Artist","Hard",&chart,&game,1.0,None,&Options::default(),Some(&a)).unwrap(),SaveStatus::Saved{..}));
        let activity=db.activity(&[],i64::MIN,i64::MAX).unwrap();assert_eq!((activity.attempts,activity.completed,activity.legacy_completed,activity.in_progress),(3,3,2,0));
    }
    #[test]fn pattern_v4_migration_preserves_scores_and_ratings(){
        let chart=CompiledChart::new(vec![Note{row:0,lane:0,kind:NoteKind::Tap,hit_us:0,tail_row:None,end_us:None,judgable:true,keysound_index:None}]);
        let mut db=Store::init(Connection::open_in_memory().unwrap()).unwrap();
        let mut game=Game::new(&chart,1.0,false,0.0,Mode::H0,false);
        game.engine.input(Edge{source_us:0,lane:0,down:true});game.engine.advance(500_000);game.complete=true;
        let SaveStatus::Saved{id,..}=db.save("a","Song","Artist","Hard",&chart,&game,1.0,None,&Options::default()).unwrap() else{panic!("not saved")};
        db.conn.execute("INSERT INTO score_ratings VALUES(?1,'a',1.0,100.0,?2,527,1,1,0,8,8,8,8,8,8,8,8)",params![id,ENGINE_VERSION]).unwrap();
        let before=db.replay(id,"a").unwrap().judgments;
        db.conn.execute_batch("DROP TABLE score_patterns; DROP TABLE chart_patterns; DROP TABLE score_timing; PRAGMA user_version=4;").unwrap();
        let db=Store::init(db.conn).unwrap();
        assert_eq!(db.replay(id,"a").unwrap().judgments,before);
        assert_eq!(db.conn.query_row("SELECT overall FROM score_ratings WHERE score_id=?1",[id],|r|r.get::<_,f64>(0)).unwrap(),8.0);
        let summary=db.pattern_summary(crate::analytics::profile::Range::All).unwrap();assert_eq!((summary.eligible,summary.analyzed,summary.pending),(1,0,1));
        assert_eq!(db.conn.query_row("PRAGMA user_version",[],|r|r.get::<_,i64>(0)).unwrap(),6);
    }
    #[test]fn timing_v5_migration_preserves_existing_caches(){
        let db=Store::init(Connection::open_in_memory().unwrap()).unwrap();
        db.conn.execute("INSERT INTO chart_patterns VALUES('chart',1,1,'geometry')",[]).unwrap();
        db.conn.execute("INSERT INTO score_patterns VALUES(42,'chart',1.0,0,?1,95.0,10,1,1,'payload',NULL)",[ENGINE_VERSION]).unwrap();
        db.conn.execute_batch("DROP TABLE score_timing; PRAGMA user_version=5;").unwrap();
        let db=Store::init(db.conn).unwrap();
        assert_eq!(db.conn.query_row("PRAGMA user_version",[],|r|r.get::<_,i64>(0)).unwrap(),6);
        assert_eq!(db.conn.query_row("SELECT payload FROM score_patterns WHERE score_id=42",[],|r|r.get::<_,String>(0)).unwrap(),"payload");
        assert_eq!(db.conn.query_row("SELECT geometry FROM chart_patterns WHERE chart_id='chart'",[],|r|r.get::<_,String>(0)).unwrap(),"geometry");
        assert_eq!(db.timing_summary(crate::analytics::profile::Range::All).unwrap().eligible,0);
    }
    #[test]fn historical_timing_bins_match_live_and_ignore_non_hits(){
        let raw="note\trow\tlane\tjudgment\treal_us\toffset_real_us\n0\t0\t0\tW1\t0\t0\n1\t1\t1\tW2\t0\t-20000\n2\t2\t2\tMiss\t0\t\n3\t3\t3\tW3\t0\t200000\n";
        let bins=recorded_bins(raw).unwrap();assert_eq!((bins[8],bins[9],bins[18]),(1,1,1));assert_eq!(bins.iter().sum::<usize>(),3);
        assert!(recorded_bins("bad header").is_none());
    }
    #[test]fn combined_offset_roundtrip_preserves_original_replay(){
        use crate::timing::TimingContext;
        let chart=CompiledChart::new(vec![Note{row:0,lane:0,kind:NoteKind::Tap,hit_us:0,tail_row:None,end_us:None,judgable:true,keysound_index:None}]);
        let mut db=Store::init(Connection::open_in_memory().unwrap()).unwrap();
        let rate=0.5;
        let timing=TimingContext::live(300.0,450.0,-20.0,rate);
        let mut game=Game::with_timing(&chart,rate,false,timing,Mode::H0,false);
        game.engine.input(Edge{source_us:0,lane:0,down:true});game.engine.advance(500_000);game.complete=true;
        let SaveStatus::Saved{id,..}=db.save("a","Song","Artist","Hard",&chart,&game,rate,None,&Options::default()).unwrap() else{panic!("not saved")};
        let record=db.replay(id,"a").unwrap();assert_eq!(record.offset_ms,1200.0);
        let raw:String=db.conn.query_row("SELECT settings_toml FROM scores WHERE id=?1",[id],|r|r.get(0)).unwrap();
        let snapshot:toml::Value=toml::from_str(&raw).unwrap();
        for (key,value) in [("offset_ms",300.0),("song_offset_ms",450.0),("visual_offset_ms",-20.0),("effective_offset_ms",1200.0)]{assert_eq!(snapshot.get(key).and_then(toml::Value::as_float),Some(value));}
        let current=TimingContext::live(-100.0,-50.0,35.0,rate);
        let recovered=TimingContext::recorded(record.offset_ms,current.visual_ms);
        let mut playback=Game::with_timing(&chart,rate,false,recovered,Mode::H0,false);
        assert_eq!(game.chart_seconds(0.0).to_bits(),playback.chart_seconds(0.0).to_bits());
        playback.set_replay(record.prepare(&chart).unwrap()).unwrap();
        assert_eq!(playback.timing.visual_ms,35.0);
    }
    #[test]fn migration_and_replay_roundtrip(){
        let chart=CompiledChart::new(vec![Note{row:0,lane:0,kind:NoteKind::Tap,hit_us:0,tail_row:None,end_us:None,judgable:true,keysound_index:None}]);
        let mut db=Store::init(Connection::open_in_memory().unwrap()).unwrap();
        let mut game=Game::new(&chart,1.0,false,0.0,Mode::H0,false);
        game.engine.input(Edge{source_us:0,lane:0,down:true});game.engine.advance(500_000);game.complete=true;
        let saved=db.save("a","Song","Artist","Hard",&chart,&game,1.0,None,&Options::default()).unwrap();
        let SaveStatus::Saved{id,..}=saved else{panic!("not saved")};
        let recorded=db.recorded(id).unwrap();
        assert_eq!(recorded.record.id,id);assert_eq!(recorded.record.accuracy,100.0);
        assert_eq!(recorded.counts,[1,0,0,0,0,0]);assert_eq!(recorded.bins.unwrap()[9],1);
        assert_eq!(db.chart_count("a").unwrap(),1);assert_eq!(db.chart_history("a").unwrap()[0].id,id);
        assert!(db.chart_history("unknown").unwrap().is_empty());assert!(db.recorded(-1).is_err());
        assert!(db.replay(id,"other").is_err());
        let replay=db.replay(id,"a").unwrap().prepare(&chart).unwrap();
        assert!(!replay.legacy);
        game.set_replay(replay).unwrap();
        assert!(matches!(db.save("a","Song","Artist","Hard",&chart,&game,1.0,None,&Options::default()).unwrap(),SaveStatus::Replay{..}));
        assert_eq!(db.top_five("a",1.0).unwrap().len(),1);
        // Recreate the P2 schema by dropping only the additive column.
        db.conn.execute_batch("DROP INDEX scores_attempt_key; ALTER TABLE scores DROP COLUMN attempt_key; ALTER TABLE scores DROP COLUMN replay_tsv; DROP TABLE play_sessions; DROP TABLE score_ratings; DROP TABLE score_patterns; DROP TABLE chart_patterns; DROP TABLE score_timing; PRAGMA user_version=1;").unwrap();
        let db=Store::init(db.conn).unwrap();
        let r=db.replay(id,"a").unwrap();assert!(r.journal.is_none());assert!(r.prepare(&chart).unwrap().legacy);
        let db=Store::init(db.conn).unwrap();assert_eq!(db.top_five("a",1.0).unwrap().len(),1);
        assert_eq!(db.conn.query_row("PRAGMA user_version",[],|r|r.get::<_,i64>(0)).unwrap(),6);
    }
    #[test]fn history_order_groups_and_best_scope(){
        let chart=CompiledChart::new(vec![Note{row:0,lane:0,kind:NoteKind::Tap,hit_us:0,tail_row:None,end_us:None,judgable:true,keysound_index:None}]);
        let mut db=Store::init(Connection::open_in_memory().unwrap()).unwrap();
        assert!(db.history().unwrap().records.is_empty());
        let mut game=Game::new(&chart,1.0,false,0.0,Mode::H0,false);
        game.engine.input(Edge{source_us:0,lane:0,down:true});game.engine.advance(500_000);game.complete=true;
        // Same title, distinct chart IDs; multiple rates and scoring versions.
        for (chart_id,rate,time,accuracy,combo,version) in [
            ("a",1.0,100,97.0,70,ENGINE_VERSION),
            ("a",1.0,200,97.0,80,ENGINE_VERSION),
            ("a",1.1,300,99.0,100,ENGINE_VERSION),
            ("a",1.0,400,100.0,110,"older"),
            ("b",1.0,500,92.0,60,ENGINE_VERSION),
            ("a",1.0,500,90.0,50,ENGINE_VERSION),
            ("a",1.0,250,97.0,80,ENGINE_VERSION),
        ]{
            let SaveStatus::Saved{id,..}=db.save(chart_id,"Same title","Artist","Hard",&chart,&game,rate,None,&Options::default()).unwrap() else{panic!("not saved")};
            db.conn.execute("UPDATE scores SET played_at=?1,accuracy=?2,max_combo=?3,engine_version=?4 WHERE id=?5",params![time,accuracy,combo,version,id]).unwrap();
        }
        let h=db.history().unwrap();
        assert_eq!(h.records.iter().map(|r|r.id).collect::<Vec<_>>(),vec![6,5,4,3,7,2,1]);
        assert_eq!(h.songs.len(),2);
        let a=&h.songs[0];let b=&h.songs[1];
        assert_eq!((h.records[a.latest].id,h.records[a.best].id,a.attempts),(6,2,6));
        assert_eq!((h.records[b.latest].id,h.records[b.best].id,b.attempts),(5,5,1));
    }
    #[test]fn score_roundtrip_pb_rate_and_assisted(){
        let chart=CompiledChart::new(vec![Note{row:0,lane:0,kind:NoteKind::Tap,hit_us:0,tail_row:None,end_us:None,judgable:true,keysound_index:None}]);
        let mut db=Store::init(Connection::open_in_memory().unwrap()).unwrap();let options=Options::default();
        let mut game=Game::new(&chart,1.0,false,0.0,Mode::H0,false);
        let save=|db:&mut Store,j:&Game<'_>,id:&str,rate:f64|db.save(id,"Song","Artist","Hard",&chart,j,rate,None,&options).unwrap();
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
