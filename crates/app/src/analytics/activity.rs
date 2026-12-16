//! Lightweight queries, never read score replay/judgment blobs.
use quatrill_content::library::ChartEntry;
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, HashMap, HashSet};
#[derive(Debug, Default, serde::Serialize)]
pub struct Day {
    pub utc_day: i64,
    pub recorded_ms: u64,
    pub estimated_ms: u64,
    pub attempts: u64,
}
#[derive(Debug, Default, serde::Serialize)]
pub struct Activity {
    pub recorded_ms: u64,
    pub estimated_ms: u64,
    pub paused_ms: u64,
    pub attempts: u64,
    pub tracked_attempts: u64,
    pub completed: u64,
    pub tracked_completed: u64,
    pub retried: u64,
    pub abandoned: u64,
    pub interrupted: u64,
    pub in_progress: u64,
    pub legacy_completed: u64,
    pub legacy_time_unknown: u64,
    pub unique_charts: usize,
    pub judged_heads: u64,
    pub max_combo: u64,
    pub days: Vec<Day>,
}
pub(super) fn estimate(duration_us: i64, rate: f64) -> Option<u64> {
    if duration_us <= 0 || !rate.is_finite() || rate <= 0.0 {
        return None;
    }
    let ms = duration_us as f64 / rate / 1000.0;
    (ms.is_finite() && ms <= i64::MAX as f64).then(|| ms.round() as u64)
}
/// UTC milliseconds, half-open range. Assign an entire tracked attempt to its
/// start date; a legacy completion is assigned to its recorded completion date.
/// This is an activity-by-attempt view, not a minute-by-minute calendar ledger.
pub(crate) fn query(
    conn: &Connection,
    charts: &[ChartEntry],
    from_ms: i64,
    to_ms: i64,
) -> Result<Activity, String> {
    let durations = charts
        .iter()
        .map(|c| (c.chart_id.as_str(), c.duration_us))
        .collect::<HashMap<_, _>>();
    query_durations(conn, &durations, from_ms, to_ms)
}
fn query_durations(
    conn: &Connection,
    durations: &HashMap<&str, i64>,
    from_ms: i64,
    to_ms: i64,
) -> Result<Activity, String> {
    let mut out = Activity::default();
    let mut days = BTreeMap::<i64, Day>::new();
    let mut unique = HashSet::new();
    // Single SQLite read snapshot. NOT EXISTS applies before the time filter,
    // so a linked score cannot reappear as legacy in a different date range.
    let mut q=conn.prepare("SELECT chart_id,started_at_ms,rate,outcome,active_play_ms,paused_ms,judged_heads,max_combo FROM play_sessions p WHERE started_at_ms>=?1 AND started_at_ms<?2 AND (p.score_id IS NOT NULL OR NOT EXISTS(SELECT 1 FROM scores s WHERE s.attempt_key=p.attempt_key)) UNION ALL SELECT s.chart_id,s.played_at*1000,s.rate,'legacy',NULL,NULL,s.judged_heads,s.max_combo FROM scores s WHERE s.played_at*1000>=?1 AND s.played_at*1000<?2 AND NOT EXISTS(SELECT 1 FROM play_sessions p WHERE p.score_id=s.id)").map_err(|e|e.to_string())?;
    let mut rows = q
        .query(params![from_ms, to_ms])
        .map_err(|e| e.to_string())?;
    while let Some(r) = rows.next().map_err(|e| e.to_string())? {
        let get_err = |e: rusqlite::Error| e.to_string();
        let chart: String = r.get(0).map_err(get_err)?;
        let timestamp: i64 = r.get(1).map_err(get_err)?;
        let rate: f64 = r.get(2).map_err(get_err)?;
        let outcome: String = r.get(3).map_err(get_err)?;
        let active: Option<u64> = r.get(4).map_err(get_err)?;
        let paused: Option<u64> = r.get(5).map_err(get_err)?;
        let heads: u64 = r.get(6).map_err(get_err)?;
        let combo: u64 = r.get(7).map_err(get_err)?;
        let day = timestamp.div_euclid(86_400_000);
        let d = days.entry(day).or_insert_with(|| Day {
            utc_day: day,
            ..Default::default()
        });
        d.attempts += 1;
        out.attempts += 1;
        out.judged_heads = out.judged_heads.saturating_add(heads);
        out.max_combo = out.max_combo.max(combo);
        if outcome == "legacy" {
            out.legacy_completed += 1;
            out.completed += 1;
            if let Some(ms) = durations
                .get(chart.as_str())
                .and_then(|&duration| estimate(duration, rate))
            {
                out.estimated_ms = out.estimated_ms.saturating_add(ms);
                d.estimated_ms = d.estimated_ms.saturating_add(ms);
            } else {
                out.legacy_time_unknown += 1;
            }
        } else {
            out.tracked_attempts += 1;
            let ms = active.unwrap_or_default();
            out.recorded_ms = out.recorded_ms.saturating_add(ms);
            d.recorded_ms = d.recorded_ms.saturating_add(ms);
            out.paused_ms = out.paused_ms.saturating_add(paused.unwrap_or_default());
            match outcome.as_str() {
                "completed" => {
                    out.completed += 1;
                    out.tracked_completed += 1;
                }
                "retried" => out.retried += 1,
                "abandoned" => out.abandoned += 1,
                "interrupted" => out.interrupted += 1,
                "in_progress" => out.in_progress += 1,
                _ => return Err(format!("Invalid session outcome: {outcome}")),
            }
        }
        unique.insert(chart);
    }
    out.unique_charts = unique.len();
    out.days = days.into_values().collect();
    Ok(out)
}
/// Headless inspection command. The Profile UI will use the same Store API.
pub fn summary(db: Option<std::path::PathBuf>) -> Result<(), String> {
    let path = crate::scores::path()?;
    let store = crate::scores::Store::open(&path)?;
    let db = db
        .map(Ok)
        .unwrap_or_else(quatrill_content::library::default_db_path)?;
    let charts = match quatrill_content::library::Library::open_reader(&db).and_then(|l| l.charts())
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Legacy duration estimates unavailable: {e}");
            vec![]
        }
    };
    let a = store.activity(&charts, i64::MIN, i64::MAX)?;
    println!("{}", toml::to_string_pretty(&a).map_err(|e| e.to_string())?);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn estimate_is_rate_adjusted_and_missing_is_not_zero() {
        assert_eq!(estimate(120_000_000, 1.5), Some(80_000));
        assert_eq!(estimate(0, 1.0), None);
        assert_eq!(estimate(100, 0.0), None);
        assert_eq!(estimate(100, f64::NAN), None);
    }
    #[test]
    fn legacy_dedup_across_ranges_and_missing_duration() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE scores(id INTEGER PRIMARY KEY,chart_id TEXT,played_at INTEGER,rate REAL,judged_heads INTEGER,max_combo INTEGER,attempt_key TEXT);").unwrap();
        c.execute_batch(super::super::SCHEMA).unwrap();
        c.execute_batch("INSERT INTO scores VALUES(1,'a',20,1.0,100,90,'k'),(2,'a',30,1.5,100,80,NULL),(3,'missing',40,1.0,50,40,NULL); INSERT INTO play_sessions(attempt_key,owner,chart_id,score_id,started_at_ms,updated_at_ms,ended_at_ms,active_play_ms,paused_ms,elapsed_ms,rate,outcome,title,artist,difficulty,pack,engine_version,chart_duration_ms,judged_heads,total_heads,max_combo,w1,w2,w3,w4,w5,miss) VALUES('k','o','a',1,10000,20000,20000,9000,1000,10000,1.0,'completed','','','','','v',120000,100,100,90,100,0,0,0,0,0);").unwrap();
        let durations = HashMap::from([("a", 120_000_000)]);
        let a = query_durations(&c, &durations, 0, 50_000).unwrap();
        assert_eq!(
            (
                a.attempts,
                a.tracked_completed,
                a.legacy_completed,
                a.legacy_time_unknown
            ),
            (3, 1, 2, 1)
        );
        assert_eq!(
            (a.recorded_ms, a.estimated_ms, a.paused_ms),
            (9000, 80000, 1000)
        );
        assert_eq!(a.unique_charts, 2);
        assert_eq!(a.days[0].attempts, 3);
        let a = query_durations(&c, &durations, 20_000, 30_000).unwrap();
        assert_eq!(a.attempts, 0);
    }
}
