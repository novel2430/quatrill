//! One background pass over the union of pending Pattern and Timing attempts.
//! Cache versions, failure reporting and headless single-stage requests stay independent.
mod validated;
use super::{patterns, timing};
use crate::scores::ENGINE_VERSION;
use quatrill_content::library::{ChartEntry, Library};
use quatrill_core::patterns::DETECTOR_VERSION;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::Serialize;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use validated::{Expected, Geometry};
pub(super) use validated::{Hit, ValidatedAttempt};

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub(super) const ELIGIBLE: &str = "s.engine_version=?3 AND s.rate BETWEEN 0.5 AND 2.0 AND s.total_heads>0 AND s.judged_heads=s.total_heads AND s.grade!='N/A'";
#[derive(Debug, Default)]
pub struct Summary<T> {
    pub eligible: usize,
    pub analyzed: usize,
    pub rejected: usize,
    pub pending: usize,
    pub stats: T,
}
/// Shared completion-day cache coverage. Only derived data is read; callers
/// supply the analyzer-specific merge and validation policy.
pub(super) fn query<T: serde::de::DeserializeOwned + Default>(
    conn: &Connection,
    range: super::profile::Range,
    stage: Stage,
    mut merge: impl FnMut(&mut T, T) -> Result<(), String>,
) -> Result<Summary<T>, String> {
    let today: i64 = conn
        .query_row(
            "SELECT CAST(julianday(date('now','localtime'))-2440587.5 AS INTEGER)",
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    let (table, join, version) = (stage.table(), stage.match_clause(), stage.version());
    let sql = format!(
        "SELECT p.payload,p.rejection FROM scores s LEFT JOIN {table} p ON {join} WHERE {ELIGIBLE} AND CAST(julianday(date(s.played_at,'unixepoch','localtime'))-2440587.5 AS INTEGER) BETWEEN ?4 AND ?5"
    );
    let mut q = conn.prepare(&sql).map_err(err)?;
    let mut rows = q
        .query(params![
            DETECTOR_VERSION,
            version,
            ENGINE_VERSION,
            range.first(today),
            today
        ])
        .map_err(err)?;
    let mut out = Summary::default();
    while let Some(r) = rows.next().map_err(err)? {
        out.eligible += 1;
        let payload: Option<String> = r.get(0).map_err(err)?;
        let rejection: Option<String> = r.get(1).map_err(err)?;
        match payload {
            Some(p) => {
                merge(&mut out.stats, toml::from_str(&p).map_err(err)?)?;
                out.analyzed += 1;
            }
            None if rejection.is_some() => out.rejected += 1,
            None => out.pending += 1,
        }
    }
    Ok(out)
}
#[derive(Clone, Copy, Debug)]
pub(super) enum Selection {
    Patterns,
    Timing,
    Both,
}
impl Selection {
    fn includes(self, stage: Stage) -> bool {
        matches!(
            (self, stage),
            (Self::Both, _) | (Self::Patterns, Stage::Patterns) | (Self::Timing, Stage::Timing)
        )
    }
}
#[derive(Clone, Copy, Debug)]
pub(super) enum Stage {
    Patterns,
    Timing,
}
impl Stage {
    const ALL: [Self; 2] = [Self::Patterns, Self::Timing];
    fn table(self) -> &'static str {
        match self {
            Self::Patterns => "score_patterns",
            Self::Timing => "score_timing",
        }
    }
    fn version_column(self) -> &'static str {
        match self {
            Self::Patterns => "metrics_version",
            Self::Timing => "timing_version",
        }
    }
    fn version(self) -> u32 {
        match self {
            Self::Patterns => patterns::METRICS_VERSION,
            Self::Timing => timing::VERSION,
        }
    }
    fn match_clause(self) -> &'static str {
        match self {
            Self::Patterns => patterns::MATCH,
            Self::Timing => timing::MATCH,
        }
    }
}
#[derive(Debug)]
struct Pending {
    id: i64,
    chart_id: String,
    rate: f64,
    played_at: i64,
    accuracy: f64,
    expected: Expected,
}
fn pending(conn: &Connection, stage: Stage) -> Result<Vec<Pending>, String> {
    let (table, join, version) = (stage.table(), stage.match_clause(), stage.version());
    let sql = format!(
        "SELECT s.id,s.chart_id,s.rate,s.played_at,s.accuracy,s.total_heads,s.w1,s.w2,s.w3,s.w4,s.w5,s.miss,s.held,s.dropped,s.mines_hit,s.mines_avoided,s.points FROM scores s LEFT JOIN {table} p ON {join} WHERE {ELIGIBLE} AND p.score_id IS NULL ORDER BY s.chart_id,s.id DESC"
    );
    let mut q = conn.prepare(&sql).map_err(err)?;
    let rows = q
        .query_map(params![DETECTOR_VERSION, version, ENGINE_VERSION], |r| {
            Ok(Pending {
                id: r.get(0)?,
                chart_id: r.get(1)?,
                rate: r.get(2)?,
                played_at: r.get(3)?,
                accuracy: r.get(4)?,
                expected: Expected {
                    total: r.get(5)?,
                    counts: [
                        r.get(6)?,
                        r.get(7)?,
                        r.get(8)?,
                        r.get(9)?,
                        r.get(10)?,
                        r.get(11)?,
                    ],
                    held: r.get(12)?,
                    dropped: r.get(13)?,
                    mines_hit: r.get(14)?,
                    mines_avoided: r.get(15)?,
                    points: r.get(16)?,
                },
            })
        })
        .map_err(err)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(err)
}
#[derive(Debug)]
struct Job {
    pending: Pending,
    patterns: bool,
    timing: bool,
}
impl Job {
    fn needs(&self, stage: Stage) -> bool {
        match stage {
            Stage::Patterns => self.patterns,
            Stage::Timing => self.timing,
        }
    }
    fn request(&mut self, stage: Stage) {
        match stage {
            Stage::Patterns => self.patterns = true,
            Stage::Timing => self.timing = true,
        }
    }
}
#[derive(Debug)]
pub(super) struct AnalysisResults {
    pub patterns: Result<usize, String>,
    pub timing: Result<usize, String>,
}
impl Default for AnalysisResults {
    fn default() -> Self {
        Self {
            patterns: Ok(0),
            timing: Ok(0),
        }
    }
}
impl AnalysisResults {
    fn stage(&mut self, stage: Stage) -> &mut Result<usize, String> {
        match stage {
            Stage::Patterns => &mut self.patterns,
            Stage::Timing => &mut self.timing,
        }
    }
    fn active(&self, stage: Stage) -> bool {
        match stage {
            Stage::Patterns => self.patterns.is_ok(),
            Stage::Timing => self.timing.is_ok(),
        }
    }
    fn record(&mut self, stage: Stage, result: Result<bool, String>) {
        match result {
            Ok(true) => {
                if let Ok(n) = self.stage(stage) {
                    *n += 1;
                }
            }
            Ok(false) => {}
            Err(e) => *self.stage(stage) = Err(e),
        }
    }
}
/// Independent pending selections share a read snapshot, then merge by chart/id.
/// No judgment payload is selected here. One failed cache query must not prevent
/// the other analyzer from processing its own pending attempts.
fn jobs(
    conn: &Connection,
    selection: Selection,
    results: &mut AnalysisResults,
) -> Result<Vec<Job>, String> {
    let tx = conn.unchecked_transaction().map_err(err)?;
    let mut jobs = BTreeMap::new();
    for stage in Stage::ALL {
        if !selection.includes(stage) {
            continue;
        }
        match pending(&tx, stage) {
            Ok(rows) => {
                for p in rows {
                    let key = (p.chart_id.clone(), Reverse(p.id));
                    jobs.entry(key)
                        .or_insert_with(|| Job {
                            pending: p,
                            patterns: false,
                            timing: false,
                        })
                        .request(stage);
                }
            }
            Err(e) => *results.stage(stage) = Err(e),
        }
    }
    tx.commit().map_err(err)?;
    Ok(jobs.into_values().collect())
}
fn geometry(
    conn: &Connection,
    id: &str,
    charts: &HashMap<&str, Vec<&ChartEntry>>,
) -> Result<Option<Geometry>, String> {
    let raw:Option<String>=conn.query_row("SELECT geometry FROM chart_patterns WHERE chart_id=?1 AND detector_version=?2 AND metrics_version=?3",params![id,DETECTOR_VERSION,patterns::METRICS_VERSION],|r|r.get(0)).optional().map_err(err)?;
    if let Some(raw) = raw {
        match Geometry::decode(&raw) {
            Ok(g) => return Ok(Some(g)),
            Err(e) => eprintln!("Pattern geometry {id}: {e}; rebuilding"),
        }
    }
    let Some(chart) = charts
        .get(id)
        .and_then(|cs| cs.iter().find_map(|c| c.load().ok()))
    else {
        return Ok(None);
    };
    let g = Geometry::build(&chart.chart)?;
    conn.execute(
        "INSERT OR REPLACE INTO chart_patterns VALUES(?1,?2,?3,?4)",
        params![id, DETECTOR_VERSION, patterns::METRICS_VERSION, g.encode()],
    )
    .map_err(err)?;
    Ok(Some(g))
}
fn cache<T: Serialize>(
    conn: &Connection,
    p: &Pending,
    stage: Stage,
    result: Result<T, String>,
) -> Result<bool, String> {
    let analyzed = result.is_ok();
    let (payload, rejection) = match result {
        Ok(s) => (Some(toml::to_string(&s).map_err(err)?), None),
        Err(e) => {
            eprintln!("{stage:?} score {}: {e}", p.id);
            (None, Some(e))
        }
    };
    let (table, column) = (stage.table(), stage.version_column());
    let sql = format!(
        "INSERT OR REPLACE INTO {table}(score_id,chart_id,rate,played_at,engine_version,accuracy,total_heads,detector_version,{column},payload,rejection) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)"
    );
    conn.execute(
        &sql,
        params![
            p.id,
            p.chart_id,
            p.rate,
            p.played_at,
            ENGINE_VERSION,
            p.accuracy,
            p.expected.total,
            DETECTOR_VERSION,
            stage.version(),
            payload,
            rejection
        ],
    )
    .map_err(err)?;
    Ok(analyzed)
}
/// One immutable geometry and one raw judgment payload at a time. A missing
/// chart stays pending. Invalid judgments reject all requested, stale analyzers.
/// Each cache write is independent, so cancellation/failure leaves durable work
/// intact and the next run requests only what is still missing.
pub(super) fn calculate(
    score_db: &Path,
    library_db: &Path,
    stop: &AtomicBool,
    selection: Selection,
) -> AnalysisResults {
    let mut results = AnalysisResults::default();
    if let Err(e) = run(score_db, library_db, stop, selection, &mut results) {
        for stage in Stage::ALL {
            if selection.includes(stage) && results.active(stage) {
                *results.stage(stage) = Err(e.clone());
            }
        }
    }
    results
}
fn run(
    score_db: &Path,
    library_db: &Path,
    stop: &AtomicBool,
    selection: Selection,
    results: &mut AnalysisResults,
) -> Result<(), String> {
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let conn =
        Connection::open_with_flags(score_db, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(err)?;
    conn.busy_timeout(Duration::from_millis(500)).map_err(err)?;
    let jobs = jobs(&conn, selection, results)?;
    if jobs.is_empty() || stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let charts = match Library::open_reader(library_db).and_then(|l| l.charts()) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Analytics library unavailable: {e}; using cached geometry only");
            vec![]
        }
    };
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let mut by_id = HashMap::<&str, Vec<&ChartEntry>>::new();
    for c in &charts {
        if c.root_available {
            by_id.entry(&c.chart_id).or_default().push(c);
        }
    }
    let mut previous = None;
    let mut loaded = None;
    for job in jobs {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let patterns_needed = job.needs(Stage::Patterns) && results.active(Stage::Patterns);
        let timing_needed = job.needs(Stage::Timing) && results.active(Stage::Timing);
        if !patterns_needed && !timing_needed {
            continue;
        }
        let p = job.pending;
        if previous.as_deref() != Some(p.chart_id.as_str()) {
            loaded = match geometry(&conn, &p.chart_id, &by_id) {
                Ok(g) => g,
                Err(e) => {
                    eprintln!("Analytics chart {}: {e}", p.chart_id);
                    None
                }
            };
            previous = Some(p.chart_id.clone());
        }
        let Some(g) = loaded.as_ref() else {
            continue;
        };
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let raw=conn.query_row("SELECT judgments_tsv FROM scores WHERE id=?1 AND chart_id=?2 AND rate=?3 AND played_at=?4 AND accuracy=?5 AND engine_version=?6 AND total_heads=?7",params![p.id,p.chart_id,p.rate,p.played_at,p.accuracy,ENGINE_VERSION,p.expected.total],|r|r.get::<_,String>(0)).optional();
        let raw = match raw {
            Ok(Some(raw)) => raw,
            Ok(None) => continue,
            Err(e) => {
                // This input is shared only by the analyzers that requested it.
                if patterns_needed {
                    results.record(Stage::Patterns, Err(err(&e)));
                }
                if timing_needed {
                    results.record(Stage::Timing, Err(err(&e)));
                }
                continue;
            }
        };
        let prepared = ValidatedAttempt::new(g, &raw, p.rate, &p.expected);
        if stop.load(Ordering::Relaxed) {
            break;
        }
        if patterns_needed {
            let result = match &prepared {
                Ok(a) => patterns::analyze(a),
                Err(e) => Err(e.clone()),
            };
            if stop.load(Ordering::Relaxed) {
                break;
            }
            results.record(Stage::Patterns, cache(&conn, &p, Stage::Patterns, result));
        }
        if timing_needed {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let result = match &prepared {
                Ok(a) => timing::analyze(a),
                Err(e) => Err(e.clone()),
            };
            if stop.load(Ordering::Relaxed) {
                break;
            }
            results.record(Stage::Timing, cache(&conn, &p, Stage::Timing, result));
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests;
