//! Derived ratings only. No replay payloads, no writes to scores or attempts.
use super::profile::Range;
use crate::scores::ENGINE_VERSION;
use quatrill_content::{
    difficulty::{CALC_VERSION, Calculator, SERIALIZATION_VERSION},
    library::{ChartEntry, Library},
};
use rusqlite::{Connection, OpenFlags, params};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

// Keep scores from different calc, serializer or normalization rules separate.
// A score is immutable in normal use; matching its input identity additionally
// prevents stale cache hits if a database was edited or an ID was reused.
pub const RATING_VERSION: i32 = 1;
pub(crate) const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS score_ratings(
 score_id INTEGER PRIMARY KEY, chart_id TEXT NOT NULL, rate REAL NOT NULL,
 accuracy REAL NOT NULL, engine_version TEXT NOT NULL,
 calc_version INTEGER NOT NULL, serialization_version INTEGER NOT NULL, rating_version INTEGER NOT NULL,
 calculated_at INTEGER NOT NULL,
 overall REAL NOT NULL, stream REAL NOT NULL, jumpstream REAL NOT NULL, handstream REAL NOT NULL,
 stamina REAL NOT NULL, jackspeed REAL NOT NULL, chordjack REAL NOT NULL, technical REAL NOT NULL
);
PRAGMA user_version=4;
"#;
pub(super) const MATCH: &str = "r.score_id=s.id AND r.chart_id=s.chart_id AND r.rate=s.rate AND r.accuracy=s.accuracy AND r.engine_version=s.engine_version AND r.calc_version=?1 AND r.serialization_version=?2 AND r.rating_version=?3";
pub(super) const ELIGIBLE: &str = "s.engine_version=?4 AND s.accuracy>0 AND s.accuracy<=100 AND s.rate>0 AND s.total_heads>0 AND s.judged_heads=s.total_heads AND s.grade!='N/A'";
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
#[derive(Clone, Debug)]
pub struct Rated {
    pub id: i64,
    pub chart_id: String,
    pub rate_key: i64,
    pub rate: f64,
    pub accuracy: f64,
    pub combo: i64,
    pub title: String,
    pub artist: String,
    pub msd: Option<f64>,
    pub values: [f32; 8],
}
#[derive(Debug, Default)]
pub struct Summary {
    pub player: Option<[f32; 8]>,
    pub peak: Option<f32>,
    pub charts: usize,
    pub eligible: usize,
    pub rated: usize,
    pub all_eligible: usize,
    pub all_rated: usize,
    pub top: [Vec<Rated>; 8],
}
pub(super) fn valid(values: &[f32; 8]) -> bool {
    values
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0 && *v <= 100.0)
}

// Etterna MinaCalcHelpers.h::aggregate_skill (MIT, see licenses/Etterna-MIT.txt).
// Use the same f32 search grid and f64 accumulation; erfc is provided by libm
// on Unix and by the C runtime on Windows. No new Cargo dependency.
#[cfg_attr(not(windows), link(name = "m"))]
unsafe extern "C" {
    fn erfc(x: f64) -> f64;
}
fn aggregate(values: impl Iterator<Item = f32> + Clone) -> f32 {
    let mut rating = 0.0_f32;
    let mut resolution = 10.24_f32;
    for _ in 0..11 {
        loop {
            rating += resolution;
            let sum: f64 = values
                .clone()
                .filter(|&v| v > rating)
                .map(|v| 2.0 / unsafe { erfc(0.1 * f64::from(v - rating)) } - 2.0)
                .sum();
            if 2.0_f64.powf(f64::from(rating) * 0.1) >= sum {
                break;
            }
        }
        rating -= resolution;
        resolution /= 2.0;
    }
    ((rating + resolution * 2.0) * 1.05).clamp(0.0, 100.0)
}
// Highest accuracy PB per chart/rate. Then top two rate PBs per chart by
// Overall SSR, with stable tie-breaks. Do not reward repeated attempts.
pub(super) fn better_pb(r: &Rated, best: &Rated) -> bool {
    r.accuracy > best.accuracy
        || (r.accuracy == best.accuracy
            && (r.combo > best.combo || (r.combo == best.combo && r.id < best.id)))
}
pub(super) fn order_by_chart_ssr(a: &Rated, b: &Rated) -> std::cmp::Ordering {
    a.chart_id
        .cmp(&b.chart_id)
        .then_with(|| b.values[0].total_cmp(&a.values[0]))
        .then_with(|| a.id.cmp(&b.id))
}
fn select(rows: &[Rated]) -> Vec<&Rated> {
    let mut pbs = HashMap::<(&str, i64), &Rated>::new();
    for r in rows {
        let best = pbs.entry((&r.chart_id, r.rate_key)).or_insert(r);
        if better_pb(r, best) {
            *best = r;
        }
    }
    let mut ordered: Vec<_> = pbs.into_values().collect();
    ordered.sort_by(|a, b| order_by_chart_ssr(a, b));
    let mut prev = None;
    let mut count = 0;
    ordered.retain(|r| {
        let r = *r;
        if prev != Some(r.chart_id.as_str()) {
            prev = Some(r.chart_id.as_str());
            count = 0;
        }
        count += 1;
        count <= 2
    });
    ordered
}
pub(super) fn player(rows: &[Rated]) -> Option<[f32; 8]> {
    player_selected(&select(rows))
}
pub(super) fn player_selected(top: &[&Rated]) -> Option<[f32; 8]> {
    if top.is_empty() {
        return None;
    }
    let mut out = [0.0; 8];
    for k in 1..8 {
        out[k] = aggregate(top.iter().map(|r| r.values[k]));
    }
    out[0] = out[1..].iter().sum::<f32>() / 7.0;
    Some(out)
}
pub(crate) fn query(conn: &Connection, range: Range) -> Result<Summary, String> {
    let today: i64 = conn
        .query_row(
            "SELECT CAST(julianday(date('now','localtime'))-2440587.5 AS INTEGER)",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    let first = range.first(today);
    let sql = format!(
        "SELECT s.id,s.chart_id,s.rate_key,s.rate,s.accuracy,s.max_combo,s.title,s.artist,s.msd,CAST(julianday(date(s.played_at,'unixepoch','localtime'))-2440587.5 AS INTEGER),r.overall,r.stream,r.jumpstream,r.handstream,r.stamina,r.jackspeed,r.chordjack,r.technical FROM scores s LEFT JOIN score_ratings r ON {MATCH} WHERE {ELIGIBLE}"
    );
    let mut stmt = conn.prepare(&sql).map_err(err)?;
    let mut cursor = stmt
        .query(params![
            CALC_VERSION,
            SERIALIZATION_VERSION,
            RATING_VERSION,
            ENGINE_VERSION
        ])
        .map_err(err)?;
    let mut out = Summary::default();
    let mut all = Vec::new();
    let mut selected = Vec::new();
    while let Some(row) = cursor.next().map_err(err)? {
        let day: Option<i64> = row.get(9).map_err(err)?;
        let in_range = day.is_some_and(|d| d >= first && d <= today);
        out.all_eligible += 1;
        if in_range {
            out.eligible += 1;
        }
        if row.get::<_, Option<f64>>(10).map_err(err)?.is_none() {
            continue;
        }
        let mut values = [0.0; 8];
        for (k, v) in values.iter_mut().enumerate() {
            *v = row.get::<_, f64>(k + 10).map_err(err)? as f32;
        }
        if !valid(&values) {
            continue;
        }
        let r = Rated {
            id: row.get(0).map_err(err)?,
            chart_id: row.get(1).map_err(err)?,
            rate_key: row.get(2).map_err(err)?,
            rate: row.get(3).map_err(err)?,
            accuracy: row.get(4).map_err(err)?,
            combo: row.get(5).map_err(err)?,
            title: row.get(6).map_err(err)?,
            artist: row.get(7).map_err(err)?,
            msd: row.get(8).map_err(err)?,
            values,
        };
        if in_range {
            selected.push(r.clone());
        }
        all.push(r);
    }
    out.all_rated = all.len();
    out.rated = selected.len();
    out.player = player(&all);
    out.peak = selected.iter().map(|r| r.values[0]).reduce(f32::max);
    out.charts = selected
        .iter()
        .map(|r| r.chart_id.as_str())
        .collect::<HashSet<_>>()
        .len();
    let tops = select(&selected);
    for k in 0..8 {
        let mut rows = tops.clone();
        rows.sort_by(|a, b| {
            b.values[k]
                .total_cmp(&a.values[k])
                .then_with(|| a.id.cmp(&b.id))
        });
        out.top[k] = rows.into_iter().take(10).cloned().collect();
    }
    Ok(out)
}
#[derive(Debug)]
struct Pending {
    id: i64,
    chart_id: String,
    rate: f64,
    accuracy: f64,
}
fn pending(conn: &Connection) -> Result<Vec<Pending>, String> {
    let sql = format!(
        "SELECT s.id,s.chart_id,s.rate,s.accuracy FROM scores s LEFT JOIN score_ratings r ON {MATCH} WHERE {ELIGIBLE} AND r.score_id IS NULL ORDER BY s.chart_id,s.id DESC"
    );
    let mut stmt = conn.prepare(&sql).map_err(err)?;
    let rows = stmt
        .query_map(
            params![
                CALC_VERSION,
                SERIALIZATION_VERSION,
                RATING_VERSION,
                ENGINE_VERSION
            ],
            |r| {
                Ok(Pending {
                    id: r.get(0)?,
                    chart_id: r.get(1)?,
                    rate: r.get(2)?,
                    accuracy: r.get(3)?,
                })
            },
        )
        .map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}
fn cache(conn: &Connection, p: &Pending, v: [f32; 8]) -> Result<(), String> {
    if !valid(&v) {
        return Err("Invalid SSR".into());
    }
    conn.execute("INSERT OR REPLACE INTO score_ratings(score_id,chart_id,rate,accuracy,engine_version,calc_version,serialization_version,rating_version,calculated_at,overall,stream,jumpstream,handstream,stamina,jackspeed,chordjack,technical) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,CAST(strftime('%s','now') AS INTEGER),?9,?10,?11,?12,?13,?14,?15,?16)",params![p.id,p.chart_id,p.rate,p.accuracy,ENGINE_VERSION,CALC_VERSION,SERIALIZATION_VERSION,RATING_VERSION,f64::from(v[0]),f64::from(v[1]),f64::from(v[2]),f64::from(v[3]),f64::from(v[4]),f64::from(v[5]),f64::from(v[6]),f64::from(v[7])]).map_err(err)?;
    Ok(())
}
fn calculate(score_db: PathBuf, library_db: PathBuf, stop: &AtomicBool) -> Result<usize, String> {
    let conn =
        Connection::open_with_flags(score_db, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(err)?;
    conn.busy_timeout(Duration::from_millis(500)).map_err(err)?;
    let pending = pending(&conn)?;
    if pending.is_empty() || stop.load(Ordering::Relaxed) {
        return Ok(0);
    }
    let charts = Library::open_reader(&library_db)?.charts()?;
    if stop.load(Ordering::Relaxed) {
        return Ok(0);
    }
    let mut by_id = HashMap::<&str, Vec<&ChartEntry>>::new();
    for c in &charts {
        if c.root_available {
            by_id.entry(&c.chart_id).or_default().push(c);
        }
    }
    let calc = Calculator::new()?;
    let mut previous = String::new();
    let mut loaded = None;
    let mut count = 0;
    for p in pending {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if p.chart_id != previous {
            loaded = by_id
                .get(p.chart_id.as_str())
                .and_then(|cs| cs.iter().find_map(|c| c.load().ok()))
                .and_then(|c| quatrill_content::difficulty::serialize_chart(&c).ok());
            previous = p.chart_id.clone();
        }
        let Some(rows) = loaded.as_ref() else {
            continue;
        };
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let result = calc.calculate_ssr_rows(rows, p.rate as f32, (p.accuracy / 100.0) as f32);
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match result {
            Ok(v) => {
                cache(&conn, &p, v)?;
                count += 1;
            }
            Err(e) => eprintln!("SSR score {}: {e}", p.id),
        }
    }
    Ok(count)
}
// One serial worker. Each stage reports its own result, including failures
// preceding cancellation or a later-stage panic. Per-score rejection remains
// coverage information rather than a global failure notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Rating,
    Patterns,
    Timing,
    Worker,
}
impl Stage {
    fn index(self) -> usize {
        match self {
            Self::Rating => 0,
            Self::Patterns => 1,
            Self::Timing => 2,
            Self::Worker => 3,
        }
    }
    pub fn message(self) -> &'static str {
        match self {
            Self::Rating => "Rating update failed.",
            Self::Patterns => "Pattern analysis failed.",
            Self::Timing => "Timing analysis failed.",
            Self::Worker => "Player analytics could not run.",
        }
    }
}
type StageResult = (Stage, Result<usize, String>);
struct Job {
    stop: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    handle: JoinHandle<()>,
    results: std::sync::mpsc::Receiver<StageResult>,
}
#[derive(Default)]
pub struct Worker {
    dirty: bool,
    job: Option<Job>,
    rating_reported: bool,
    errors: [Option<String>; 4],
    notifications: Vec<Stage>,
}
impl Worker {
    pub fn request(&mut self) {
        self.dirty = true;
    }
    pub fn request_user(&mut self) {
        self.request();
        self.errors = Default::default();
    }
    pub fn analytics_running(&self) -> bool {
        self.job.as_ref().is_some_and(|j| !j.handle.is_finished())
    }
    pub fn running(&self) -> bool {
        self.job
            .as_ref()
            .is_some_and(|j| !j.done.load(Ordering::Acquire))
    }
    pub fn take_notifications(&mut self) -> Vec<Stage> {
        std::mem::take(&mut self.notifications)
    }
    fn record(&mut self, stage: Stage, result: Result<usize, String>) {
        let slot = &mut self.errors[stage.index()];
        match result {
            Ok(_) => *slot = None,
            Err(e) => {
                if slot.as_ref() != Some(&e) {
                    eprintln!("Analytics {stage:?}: {e}");
                }
                if slot.is_none() && !self.notifications.contains(&stage) {
                    self.notifications.push(stage);
                }
                *slot = Some(e);
            }
        }
    }
    fn drain(&mut self) -> bool {
        let events = self
            .job
            .as_ref()
            .map(|j| j.results.try_iter().collect::<Vec<_>>())
            .unwrap_or_default();
        let changed = !events.is_empty();
        for (stage, result) in events {
            self.record(stage, result);
        }
        changed
    }
    pub fn poll(&mut self, library_db: &std::path::Path, enabled: bool) -> bool {
        let mut changed = self.drain();
        if self.job.as_ref().is_some_and(|j| j.handle.is_finished()) {
            let job = self.job.take().unwrap();
            self.finish(job);
            changed = true;
        } else if !self.rating_reported
            && self
                .job
                .as_ref()
                .is_some_and(|j| j.done.load(Ordering::Acquire))
        {
            self.rating_reported = true;
            changed = true;
        }
        if enabled && self.dirty && self.job.is_none() && library_db.is_file() {
            self.dirty = false;
            self.rating_reported = false;
            match crate::scores::path().and_then(|path| {
                let library_db = library_db.to_owned();
                let stop = Arc::new(AtomicBool::new(false));
                let flag = stop.clone();
                let done = Arc::new(AtomicBool::new(false));
                let rating_done = done.clone();
                let (tx, results) = std::sync::mpsc::channel();
                let handle = thread::Builder::new()
                    .name("quatrill-analytics".into())
                    .spawn(move || {
                        let report = |stage, result: Result<usize, String>| {
                            if result.is_err() || !flag.load(Ordering::Relaxed) {
                                let _ = tx.send((stage, result));
                            }
                        };
                        if !flag.load(Ordering::Relaxed) {
                            report(
                                Stage::Rating,
                                calculate(path.clone(), library_db.clone(), &flag),
                            );
                        }
                        rating_done.store(true, Ordering::Release);
                        if !flag.load(Ordering::Relaxed) {
                            let analyzed = super::attempt::calculate(
                                &path,
                                &library_db,
                                &flag,
                                super::attempt::Selection::Both,
                            );
                            report(Stage::Patterns, analyzed.patterns);
                            report(Stage::Timing, analyzed.timing);
                        }
                    })
                    .map_err(err)?;
                Ok(Job {
                    stop,
                    done,
                    handle,
                    results,
                })
            }) {
                Ok(job) => {
                    self.job = Some(job);
                }
                Err(e) => {
                    self.record(Stage::Worker, Err(e));
                    changed = true;
                }
            }
        }
        changed
    }
    fn finish(&mut self, job: Job) {
        let Job {
            handle, results, ..
        } = job;
        let joined = handle.join();
        for (stage, result) in results.try_iter() {
            self.record(stage, result);
        }
        if joined.is_err() {
            self.record(Stage::Worker, Err("Analytics worker panicked".into()));
        } else {
            self.record(Stage::Worker, Ok(0));
        }
    }
    /// Suspend background computation without joining on the UI/gameplay transition.
    /// Keep the handle until poll observes completion; never overlap two writers.
    pub fn suspend(&mut self) {
        if let Some(job) = &self.job {
            job.stop.store(true, Ordering::Relaxed);
            self.dirty = true;
        }
    }
    /// Only application shutdown may wait for an outstanding analytics job.
    pub fn shutdown(&mut self) {
        self.suspend();
        if let Some(job) = self.job.take() {
            self.finish(job);
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_reports_independent_failures_once_until_recovery() {
        let mut w = Worker::default();
        w.record(Stage::Rating, Ok(1));
        w.record(Stage::Patterns, Err("p".into()));
        w.record(Stage::Timing, Err("t".into()));
        assert_eq!(w.take_notifications(), vec![Stage::Patterns, Stage::Timing]);
        w.request();
        w.record(Stage::Patterns, Err("p".into()));
        assert!(w.take_notifications().is_empty());
        w.record(Stage::Patterns, Ok(2));
        w.record(Stage::Patterns, Err("p".into()));
        assert_eq!(w.take_notifications(), vec![Stage::Patterns]);
        w.request_user();
        w.record(Stage::Timing, Err("t".into()));
        assert_eq!(w.take_notifications(), vec![Stage::Timing]);
    }
    #[test]
    fn suspend_retains_running_job_until_reaped() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (release_tx, release) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = thread::spawn(move || {
            release.recv().unwrap();
            assert!(flag.load(Ordering::Relaxed));
            drop(tx);
        });
        let mut w = Worker::default();
        w.job = Some(Job {
            stop: stop.clone(),
            done: Arc::new(AtomicBool::new(false)),
            handle,
            results: rx,
        });
        w.suspend();
        assert!(stop.load(Ordering::Relaxed));
        assert!(w.dirty && w.job.is_some());
        assert!(!w.poll(std::path::Path::new(""), false));
        assert!(w.job.is_some());
        release_tx.send(()).unwrap();
        w.shutdown();
        assert!(w.job.is_none());
    }
    #[test]
    fn join_preserves_stage_failure_before_panic() {
        let (tx, results) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            tx.send((Stage::Patterns, Err("fixture".into()))).unwrap();
            panic!("fixture");
        });
        let mut w = Worker::default();
        w.finish(Job {
            stop: Arc::new(AtomicBool::new(false)),
            done: Arc::new(AtomicBool::new(true)),
            handle,
            results,
        });
        assert_eq!(w.take_notifications(), vec![Stage::Patterns, Stage::Worker]);
    }
    fn record(id: i64, chart: &str, rate_key: i64, accuracy: f64, overall: f32) -> Rated {
        Rated {
            id,
            chart_id: chart.into(),
            rate_key,
            rate: rate_key as f64 / 1000.0,
            accuracy,
            combo: 100,
            title: chart.into(),
            artist: String::new(),
            msd: None,
            values: [overall; 8],
        }
    }
    #[test]
    fn upstream_aggregate_grid() {
        for line in include_str!("../../tests/fixtures/etterna-aggregate-v527.tsv").lines() {
            let mut vals = line.split('\t').map(|v| v.parse::<f32>().unwrap());
            let expected = vals.next().unwrap();
            let vals = vals.collect::<Vec<_>>();
            assert!(
                (aggregate(vals.iter().copied()) - expected).abs() < 0.0002,
                "{expected} {:?}",
                vals
            );
        }
    }
    #[test]
    fn only_two_distinct_rate_pbs_per_chart() {
        let rows = vec![
            record(1, "a", 1000, 96.0, 8.0),
            record(2, "a", 1000, 95.0, 9.0),
            record(3, "a", 1100, 96.0, 10.0),
            record(4, "a", 1200, 94.0, 11.0),
            record(5, "b", 1000, 98.0, 7.0),
        ];
        assert_eq!(
            select(&rows).iter().map(|r| r.id).collect::<Vec<_>>(),
            vec![4, 3, 5]
        );
        let base = player(&rows);
        let mut many = rows.clone();
        for i in 6..100 {
            many.push(record(i, "a", 1000, 80.0, 1.0));
        }
        assert_eq!(base, player(&many));
        assert!(player(&[]).is_none());
        let mut ties = vec![
            record(2, "c", 1000, 95.0, 10.0),
            record(1, "c", 1000, 95.0, 10.0),
        ];
        assert_eq!(select(&ties)[0].id, 1);
        ties[0].combo += 1;
        assert_eq!(select(&ties)[0].id, 2);
    }
    #[test]
    fn versioned_cache_and_range_scope() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE scores(id INTEGER PRIMARY KEY,chart_id TEXT,rate_key INTEGER,rate REAL,accuracy REAL,max_combo INTEGER,title TEXT,artist TEXT,msd REAL,played_at INTEGER,engine_version TEXT,total_heads INTEGER,judged_heads INTEGER,grade TEXT);PRAGMA user_version=3;").unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        assert_eq!(
            conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            4
        );
        for (id, day, acc, engine) in [
            (1, 0, 96.0, ENGINE_VERSION),
            (2, -100, 98.0, ENGINE_VERSION),
            (3, 0, 95.0, ENGINE_VERSION),
            (4, 0, -10.0, ENGINE_VERSION),
            (5, 0, 99.0, "old"),
        ] {
            conn.execute("INSERT INTO scores VALUES(?1,?2,1000,1.0,?3,100,'Title','Artist',8.0,CAST(strftime('%s','now') AS INTEGER)+?4*86400,?5,100,100,'AA')",params![id,format!("c{id}"),acc,day,engine]).unwrap();
        }
        let jobs = pending(&conn).unwrap();
        assert_eq!(jobs.len(), 3);
        for p in &jobs {
            if p.id != 3 {
                cache(&conn, p, [if p.id == 1 { 7.0 } else { 9.0 }; 8]).unwrap();
            }
        }
        let week = query(&conn, Range::Days7).unwrap();
        let all = query(&conn, Range::All).unwrap();
        assert_eq!(week.player, all.player);
        assert_eq!(week.peak, Some(7.0));
        assert_eq!(all.peak, Some(9.0));
        assert_eq!(
            (week.rated, week.eligible, all.rated, all.eligible),
            (1, 2, 2, 3)
        );
        // Cache is independent of the current library, but not its input or version.
        conn.execute(
            "UPDATE score_ratings SET rating_version=0 WHERE score_id=1",
            [],
        )
        .unwrap();
        assert_eq!(pending(&conn).unwrap().len(), 2);
        conn.execute("UPDATE scores SET accuracy=97 WHERE id=2", [])
            .unwrap();
        assert_eq!(pending(&conn).unwrap().len(), 3);
        assert!(query(&conn, Range::All).unwrap().player.is_none());
    }
}
