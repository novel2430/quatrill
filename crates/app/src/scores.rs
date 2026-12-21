//! R07: durable local attempts, separate from rebuildable library/media caches.
use crate::terminal::{self, Style as TermStyle};
use crate::{game::Game, ui::gameplay::Options};
use quatrill_core::chart::CompiledChart;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

// Bump this whenever judgment/replay semantics change, not for UI-only changes.
pub const ENGINE_VERSION: &str = "quatrill-j4-wife3-v1";
const SCHEMA: &str = r#"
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
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub fn path() -> Result<PathBuf, String> {
    if let Some(base) = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Ok(base.join("quatrill/scores.db"));
    }
    #[cfg(windows)]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join("AppData").join("Local"))
            })
            .ok_or("Absolute LOCALAPPDATA, USERPROFILE, or XDG_DATA_HOME required")?;
        return Ok(base.join("quatrill").join("data").join("scores.db"));
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join(".local/share/quatrill/scores.db"))
            .ok_or("Absolute HOME or XDG_DATA_HOME required".into())
    }
}
// Library rate controls use tenths; milli-rate keys avoid floating point lookup drift.
pub fn rate_key(rate: f64) -> i64 {
    (rate * 1000.0).round() as i64
}
#[derive(Clone, Debug)]
pub struct Best {
    pub accuracy: f64,
    pub grade: String,
    pub combo: i64,
}
#[derive(Clone, Debug)]
pub struct Ranked {
    pub id: i64,
    pub score: Best,
}
/// Lightweight historical summary: intentionally excludes all replay payloads.
#[derive(Clone, Debug)]
pub struct HistoryRecord {
    pub id: i64,
    pub chart_id: String,
    pub rate_key: i64,
    pub rate: f64,
    pub played_at: i64,
    pub date: String,
    pub engine_version: String,
    pub title: String,
    pub artist: String,
    pub difficulty: String,
    pub accuracy: f64,
    pub grade: String,
    pub combo: i64,
    pub msd: Option<f64>,
}
#[derive(Clone, Debug)]
pub struct ChartSummary {
    pub latest: usize,
    pub best: usize,
    pub attempts: usize,
}
#[derive(Default, Debug)]
pub struct HistorySnapshot {
    pub records: Vec<HistoryRecord>,
    pub songs: Vec<ChartSummary>,
}
impl HistorySnapshot {
    fn from_records(mut records: Vec<HistoryRecord>) -> Self {
        use std::collections::HashMap;
        records.sort_by(|a, b| b.played_at.cmp(&a.played_at).then_with(|| b.id.cmp(&a.id)));
        let mut songs: Vec<ChartSummary> = Vec::new();
        let mut groups = HashMap::<&str, usize>::new();
        for (i, r) in records.iter().enumerate() {
            let group = *groups.entry(&r.chart_id).or_insert_with(|| {
                let n = songs.len();
                songs.push(ChartSummary {
                    latest: i,
                    best: i,
                    attempts: 0,
                });
                n
            });
            let song = &mut songs[group];
            song.attempts += 1;
            // Records are newest first: the first record fixes the scope of
            // the Songs tab's best. Other rates/versions still count as plays.
            let latest = &records[song.latest];
            if r.rate_key != latest.rate_key || r.engine_version != latest.engine_version {
                continue;
            }
            let b = &records[song.best];
            if r.accuracy > b.accuracy
                || (r.accuracy == b.accuracy
                    && (r.combo > b.combo || (r.combo == b.combo && r.id < b.id)))
            {
                song.best = i;
            }
        }
        drop(groups);
        Self { records, songs }
    }
}
#[derive(Debug)]
pub struct RecordedScore {
    pub record: HistoryRecord,
    pub mean_offset: Option<f64>,
    pub counts: [u64; 6],
    pub heads: u64,
    pub total: u64,
    pub bins: Option<[usize; 19]>,
    pub held: u64,
    pub dropped: u64,
    pub mines_hit: u64,
    pub mines_avoided: u64,
}
// Historical results use stored statistics, never recompute using today's engine.
fn recorded_bins(raw: &str) -> Option<[usize; 19]> {
    let mut lines = raw.lines();
    if lines.next()? != "note\trow\tlane\tjudgment\treal_us\toffset_real_us" {
        return None;
    }
    let mut bins = [0; 19];
    for line in lines {
        let mut p = line.split('\t');
        let _ = p.next()?;
        let _ = p.next()?;
        let _ = p.next()?;
        let kind = p.next()?;
        let _ = p.next()?;
        let offset = p.next()?;
        if matches!(kind, "W1" | "W2" | "W3" | "W4" | "W5") && !offset.is_empty() {
            let us = offset.parse::<i64>().ok()?;
            bins[((us as f64 / 20_000.0).round() as i64 + 9).clamp(0, 18) as usize] += 1;
        }
    }
    Some(bins)
}
fn history_record(r: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryRecord> {
    Ok(HistoryRecord {
        id: r.get(0)?,
        chart_id: r.get(1)?,
        rate_key: r.get(2)?,
        rate: r.get(3)?,
        played_at: r.get(4)?,
        date: r.get(5)?,
        engine_version: r.get(6)?,
        title: r.get(7)?,
        artist: r.get(8)?,
        difficulty: r.get(9)?,
        accuracy: r.get(10)?,
        grade: r.get(11)?,
        combo: r.get(12)?,
        msd: r.get(13)?,
    })
}
const HISTORY_SQL: &str = "SELECT id,chart_id,rate_key,rate,played_at,COALESCE(strftime('%Y-%m-%d %H:%M:%S',played_at,'unixepoch','localtime'),CAST(played_at AS TEXT)),engine_version,title,artist,difficulty,accuracy,grade,max_combo,msd FROM scores";
// Keep the previous-best snapshot available to future consumers even though
// R05-R3 no longer displays it in Results.
#[derive(Clone, Debug)]
pub enum SaveStatus {
    Replay {
        id: i64,
        legacy: bool,
        verified: bool,
    },
    Autoplay,
    Preview,
    Unranked,
    Saved {
        id: i64,
        new_best: bool,
        #[allow(dead_code)]
        previous: Option<Best>,
    },
    Failed(String),
}
pub struct Store {
    conn: Connection,
}
impl Store {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(err)?;
        }
        let store = Self::init(Connection::open(path).map_err(err)?)?;
        if let Err(e) = crate::analytics::recover(&store.conn) {
            eprintln!(
                "{} {e}",
                terminal::stderr().paint(TermStyle::Warning, "Analytics recovery:")
            );
        }
        Ok(store)
    }
    fn init(mut conn: Connection) -> Result<Self, String> {
        conn.busy_timeout(Duration::from_millis(500)).map_err(err)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")
            .map_err(err)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let version: i64 = tx
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(err)?;
        if version > 6 {
            return Err(format!("Unsupported score database schema {version}"));
        }
        tx.execute_batch(SCHEMA).map_err(err)?;
        if version < 2 {
            tx.execute_batch(
                "ALTER TABLE scores ADD COLUMN replay_tsv TEXT; PRAGMA user_version=2;",
            )
            .map_err(err)?;
        }
        if version < 3 {
            tx.execute_batch(crate::analytics::SCHEMA).map_err(err)?;
            tx.execute_batch("ALTER TABLE scores ADD COLUMN attempt_key TEXT; CREATE UNIQUE INDEX scores_attempt_key ON scores(attempt_key); PRAGMA user_version=3;").map_err(err)?;
        }
        if version < 4 {
            tx.execute_batch(crate::analytics::rating::SCHEMA)
                .map_err(err)?;
        }
        if version < 5 {
            tx.execute_batch(crate::analytics::patterns::SCHEMA)
                .map_err(err)?;
        }
        if version < 6 {
            tx.execute_batch(crate::analytics::timing::SCHEMA)
                .map_err(err)?;
        }
        tx.commit().map_err(err)?;
        Ok(Self { conn })
    }
    pub(crate) fn persist_attempt(&self, a: &crate::analytics::Attempt) {
        if let Err(e) = crate::analytics::write(&self.conn, a, None) {
            eprintln!(
                "{} {e}",
                terminal::stderr().paint(TermStyle::Warning, "Analytics attempt save:")
            );
        }
    }
    pub fn activity(
        &self,
        charts: &[quatrill_content::library::ChartEntry],
        from_ms: i64,
        to_ms: i64,
    ) -> Result<crate::analytics::Activity, String> {
        crate::analytics::activity_query(&self.conn, charts, from_ms, to_ms)
    }
    pub fn profile(
        &self,
        charts: &[quatrill_content::library::ChartEntry],
        range: crate::analytics::profile::Range,
    ) -> Result<crate::analytics::profile::Profile, String> {
        crate::analytics::profile::query(&self.conn, charts, range)
    }
    pub fn progression(&self) -> Result<crate::analytics::progression::History, String> {
        crate::analytics::progression::query(&self.conn)
    }
    pub fn timing_summary(
        &self,
        range: crate::analytics::profile::Range,
    ) -> Result<crate::analytics::timing::Summary, String> {
        crate::analytics::timing::query(&self.conn, range)
    }
    pub fn pattern_summary(
        &self,
        range: crate::analytics::profile::Range,
    ) -> Result<crate::analytics::patterns::Summary, String> {
        crate::analytics::patterns::query(&self.conn, range)
    }
    pub fn ratings(
        &self,
        range: crate::analytics::profile::Range,
    ) -> Result<crate::analytics::rating::Summary, String> {
        crate::analytics::rating::query(&self.conn, range)
    }
    pub fn best(&self, id: &str, rate: f64) -> Result<Option<Best>, String> {
        best(&self.conn, id, rate)
    }
    pub fn top_five(&self, id: &str, rate: f64) -> Result<Vec<Ranked>, String> {
        self.top_five_version(id, rate, ENGINE_VERSION)
    }
    pub fn top_five_version(
        &self,
        id: &str,
        rate: f64,
        version: &str,
    ) -> Result<Vec<Ranked>, String> {
        let mut q=self.conn.prepare("SELECT id,accuracy,grade,max_combo FROM scores WHERE chart_id=?1 AND rate_key=?2 AND engine_version=?3 ORDER BY accuracy DESC,max_combo DESC,id ASC LIMIT 5").map_err(err)?;
        let rows = q
            .query_map(params![id, rate_key(rate), version], |r| {
                Ok(Ranked {
                    id: r.get(0)?,
                    score: Best {
                        accuracy: r.get(1)?,
                        grade: r.get(2)?,
                        combo: r.get(3)?,
                    },
                })
            })
            .map_err(err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(err)
    }
    pub fn replay(&self, id: i64, chart_id: &str) -> Result<crate::replay::Record, String> {
        self.conn.query_row("SELECT id,rate,offset_ms,engine_version,replay_tsv,inputs_tsv,clears_tsv,judgments_tsv,accuracy,points,max_combo,late_edges FROM scores WHERE id=?1 AND chart_id=?2",params![id,chart_id],|r|Ok(crate::replay::Record{id:r.get(0)?,rate:r.get(1)?,offset_ms:r.get(2)?,engine_version:r.get(3)?,journal:r.get(4)?,inputs:r.get(5)?,clears:r.get(6)?,judgments:r.get(7)?,accuracy:r.get(8)?,points:r.get(9)?,combo:r.get(10)?,late_edges:r.get(11)?})).optional().map_err(err)?.ok_or("Replay score not found for this chart".into())
    }
    pub fn chart_count(&self, id: &str) -> Result<usize, String> {
        self.conn
            .query_row("SELECT COUNT(*) FROM scores WHERE chart_id=?1", [id], |r| {
                r.get::<_, i64>(0)
            })
            .map(|n| n as usize)
            .map_err(err)
    }
    pub fn chart_history(&self, id: &str) -> Result<Vec<HistoryRecord>, String> {
        let mut q = self
            .conn
            .prepare(&format!(
                "{HISTORY_SQL} WHERE chart_id=?1 ORDER BY played_at DESC,id DESC"
            ))
            .map_err(err)?;
        let rows = q.query_map([id], history_record).map_err(err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(err)
    }
    pub fn recorded(&self, id: i64) -> Result<RecordedScore, String> {
        // Only the selected record's judgments are loaded, never its journal.
        let sql=HISTORY_SQL.replace(" FROM scores",",mean_offset_ms,w1,w2,w3,w4,w5,miss,judged_heads,total_heads,judgments_tsv,held,dropped,mines_hit,mines_avoided FROM scores WHERE id=?1");
        self.conn
            .query_row(&sql, [id], |r| {
                let raw: String = r.get(23)?;
                Ok(RecordedScore {
                    record: history_record(r)?,
                    mean_offset: r.get(14)?,
                    counts: [
                        r.get(15)?,
                        r.get(16)?,
                        r.get(17)?,
                        r.get(18)?,
                        r.get(19)?,
                        r.get(20)?,
                    ],
                    heads: r.get(21)?,
                    total: r.get(22)?,
                    bins: recorded_bins(&raw),
                    held: r.get(24)?,
                    dropped: r.get(25)?,
                    mines_hit: r.get(26)?,
                    mines_avoided: r.get(27)?,
                })
            })
            .optional()
            .map_err(err)?
            .ok_or_else(|| "Recorded score not found".into())
    }
    pub fn history(&self) -> Result<HistorySnapshot, String> {
        let mut q = self.conn.prepare(HISTORY_SQL).map_err(err)?;
        let rows = q
            .query_map([], |r| {
                Ok(HistoryRecord {
                    id: r.get(0)?,
                    chart_id: r.get(1)?,
                    rate_key: r.get(2)?,
                    rate: r.get(3)?,
                    played_at: r.get(4)?,
                    date: r.get(5)?,
                    engine_version: r.get(6)?,
                    title: r.get(7)?,
                    artist: r.get(8)?,
                    difficulty: r.get(9)?,
                    accuracy: r.get(10)?,
                    grade: r.get(11)?,
                    combo: r.get(12)?,
                    msd: r.get(13)?,
                })
            })
            .map_err(err)?;
        Ok(HistorySnapshot::from_records(
            rows.collect::<Result<Vec<_>, _>>().map_err(err)?,
        ))
    }
    pub fn recent(&self) -> Result<Vec<String>, String> {
        let mut q = self
            .conn
            .prepare(
                "SELECT chart_id FROM scores GROUP BY chart_id ORDER BY MAX(id) DESC LIMIT 100",
            )
            .map_err(err)?;
        let rows = q.query_map([], |r| r.get::<_, String>(0)).map_err(err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(err)
    }
    // Only completed manual attempts from the Library are eligible. One atomic
    // row contains both the summary and raw replay inputs; no orphan files.
    #[cfg(test)]
    pub fn save(
        &mut self,
        id: &str,
        title: &str,
        artist: &str,
        difficulty: &str,
        chart: &CompiledChart,
        j: &Game,
        rate: f64,
        msd: Option<f32>,
        options: &Options,
    ) -> Result<SaveStatus, String> {
        self.save_with_attempt(
            id, title, artist, difficulty, chart, j, rate, msd, options, None,
        )
    }
    pub(crate) fn save_with_attempt(
        &mut self,
        id: &str,
        title: &str,
        artist: &str,
        difficulty: &str,
        chart: &CompiledChart,
        j: &Game,
        rate: f64,
        msd: Option<f32>,
        options: &Options,
        attempt: Option<&crate::analytics::Attempt>,
    ) -> Result<SaveStatus, String> {
        if let Some(status) = j.replay_status() {
            return Ok(status);
        }
        if j.autoplay() {
            return Ok(SaveStatus::Autoplay);
        }
        if !j.complete || j.restart_pending || j.engine.score.total_heads == 0 {
            return Ok(SaveStatus::Unranked);
        }
        let started = std::time::Instant::now();
        let s = &j.engine.score;
        let offset_ms = j.timing.effective_ms();
        let mut snapshot = toml::Value::try_from(options).map_err(err)?;
        let table = snapshot.as_table_mut().ok_or("Invalid settings snapshot")?;
        table.insert("offset_ms".into(), toml::Value::Float(j.timing.global_ms));
        table.insert(
            "song_offset_ms".into(),
            toml::Value::Float(j.timing.song_ms),
        );
        table.insert(
            "visual_offset_ms".into(),
            toml::Value::Float(j.timing.visual_ms),
        );
        table.insert("effective_offset_ms".into(), toml::Value::Float(offset_ms));
        let settings = toml::to_string(&snapshot).map_err(err)?;
        let judgments = crate::replay::judgments(chart, &j.engine);
        let journal = j.engine.operations().map(crate::replay::encode);
        let inputs = crate::replay::inputs(&j.engine);
        let clears = crate::replay::clears(&j.engine);
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let previous = best(&tx, id, rate)?;
        let accuracy = s.final_accuracy();
        let new_best = previous.as_ref().is_none_or(|b| {
            accuracy > b.accuracy || (accuracy == b.accuracy && s.max_combo as i64 > b.combo)
        });
        tx.execute("INSERT INTO scores(chart_id,rate_key,rate,played_at,engine_version,app_version,offset_ms,title,artist,difficulty,accuracy,grade,max_combo,msd,mean_offset_ms,w1,w2,w3,w4,w5,miss,held,dropped,mines_hit,mines_avoided,points,judged_heads,total_heads,late_edges,clock_rejected,settings_toml,judgments_tsv,inputs_tsv,clears_tsv,replay_tsv,attempt_key) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?33,?34,?35,?36)",params![id,rate_key(rate),rate,timestamp,ENGINE_VERSION,env!("CARGO_PKG_VERSION"),offset_ms,title,artist,difficulty,accuracy,s.grade(),s.max_combo as i64,msd.map(f64::from),s.mean_offset_ms(),s.counts[0] as i64,s.counts[1] as i64,s.counts[2] as i64,s.counts[3] as i64,s.counts[4] as i64,s.counts[5] as i64,s.held as i64,s.dropped as i64,s.mines_hit as i64,s.mines_avoided as i64,s.points,s.judged_heads as i64,s.total_heads as i64,j.engine.late_edges as i64,j.clock_rejected as i64,settings,judgments,inputs,clears,journal,attempt.map(|a|a.key.as_str())]).map_err(err)?;
        let id = tx.last_insert_rowid();
        if let Some(a) = attempt {
            // A failed analytics statement must not discard an otherwise valid score.
            if let Err(e) = crate::analytics::write(&tx, a, Some(id)) {
                eprintln!(
                    "{} {e}",
                    terminal::stderr().paint(TermStyle::Warning, "Analytics score link:")
                );
            }
        }
        tx.commit().map_err(err)?;
        if std::env::var_os("QUATRILL_REPLAY_DIAGNOSTICS").as_deref()
            == Some(std::ffi::OsStr::new("1"))
        {
            eprintln!(
                "Replay save: id={id} ops={} journal_bytes={} elapsed_ms={:.3}",
                j.engine.operations().map_or(0, |ops| ops.len()),
                journal.as_ref().map_or(0, String::len),
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        Ok(SaveStatus::Saved {
            id,
            new_best,
            previous,
        })
    }
}
fn best(conn: &Connection, id: &str, rate: f64) -> Result<Option<Best>, String> {
    conn.query_row("SELECT accuracy,grade,max_combo FROM scores WHERE chart_id=?1 AND rate_key=?2 AND engine_version=?3 ORDER BY accuracy DESC,max_combo DESC,id ASC LIMIT 1",params![id,rate_key(rate),ENGINE_VERSION],|r|Ok(Best{accuracy:r.get(0)?,grade:r.get(1)?,combo:r.get(2)?})).optional().map_err(err)
}

#[cfg(test)]
mod tests;

/// A new, private on-disk database, initialized by the production migrations.
/// Synthetic historical scores are linked to consistent completed attempts;
/// there are intentionally no Replay payloads, ratings or backfill caches.
pub(crate) fn benchmark_scale(
    path: &Path,
    charts: &[quatrill_content::library::ChartEntry],
) -> Result<(), String> {
    use crate::analytics::profile::Range;
    use std::time::Instant;
    // Refuse to overwrite an existing database, including any personal data.
    if path.exists() || path.is_symlink() {
        return Err("scale benchmark requires a new database".into());
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(err)?;
    let mut store = Store::open(path)?;
    let started = Instant::now();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(err)?
        .as_secs() as i64;
    let tx = store.conn.transaction().map_err(err)?;
    {
        let mut insert=tx.prepare("INSERT INTO scores(chart_id,rate_key,rate,played_at,engine_version,app_version,offset_ms,title,artist,difficulty,accuracy,grade,max_combo,msd,mean_offset_ms,w1,w2,w3,w4,w5,miss,held,dropped,mines_hit,mines_avoided,points,judged_heads,total_heads,late_edges,clock_rejected,settings_toml,judgments_tsv,inputs_tsv,clears_tsv,attempt_key) VALUES (?1,1000,1.0,?2,?3,?4,0,?5,?6,'Hard',100.0,'AAAAA',100,8.0,0,100,0,0,0,0,0,0,0,0,0,200,100,100,0,0,'','','','',?7)").map_err(err)?;
        for (i, c) in charts.iter().enumerate() {
            insert
                .execute(params![
                    c.chart_id,
                    now - (i as i64 % 90) * 86400,
                    ENGINE_VERSION,
                    env!("CARGO_PKG_VERSION"),
                    c.title,
                    c.artist,
                    format!("synthetic-{i}")
                ])
                .map_err(err)?;
        }
    }
    tx.execute("INSERT INTO play_sessions(attempt_key,owner,chart_id,score_id,started_at_ms,updated_at_ms,ended_at_ms,active_play_ms,paused_ms,elapsed_ms,rate,outcome,title,artist,difficulty,pack,engine_version,msd,chart_duration_ms,judged_heads,total_heads,max_combo,w1,w2,w3,w4,w5,miss) SELECT attempt_key,'benchmark',chart_id,id,played_at*1000-60000,played_at*1000,played_at*1000,60000,0,60000,rate,'completed',title,artist,difficulty,'Synthetic',engine_version,msd,60000,100,100,100,100,0,0,0,0,0 FROM scores",[]).map_err(err)?;
    tx.commit().map_err(err)?;
    println!(
        "BENCH\tseed_ms\t{:.6}",
        started.elapsed().as_secs_f64() * 1000.0
    );
    // Reopen after the seed transaction; first query is SQLite-connection cold,
    // not a claimed OS page-cache cold measurement. Later queries are warm.
    drop(store);
    let store = Store::open(path)?;
    for rep in 0..5 {
        let t = Instant::now();
        let profile = store.profile(charts, Range::All)?;
        let elapsed = t.elapsed().as_secs_f64() * 1000.0;
        if profile.total.completed() != charts.len() as u64 || profile.charts != charts.len() {
            return Err("scale Profile count mismatch".into());
        }
        println!("BENCH\tprofile_{rep}_ms\t{elapsed:.6}");
        let t = Instant::now();
        let history = store.history()?;
        let elapsed = t.elapsed().as_secs_f64() * 1000.0;
        if history.records.len() != charts.len() || history.songs.len() != charts.len() {
            return Err("scale history count mismatch".into());
        }
        println!("BENCH\thistory_{rep}_ms\t{elapsed:.6}");
        let t = Instant::now();
        let top = store.top_five(&charts[rep].chart_id, 1.0)?;
        let elapsed = t.elapsed().as_secs_f64() * 1000.0;
        if top.len() != 1 {
            return Err("scale top_five count mismatch".into());
        }
        println!("BENCH\ttop_five_{rep}_ms\t{elapsed:.6}");
    }
    println!("BENCH\tscore_count\t{}", charts.len());
    Ok(())
}
