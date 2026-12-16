//! R4-B: derived pattern statistics, independent of the Profile painter.
mod metrics;
use super::attempt::{self, Selection};
use super::profile::Range;
pub(super) use metrics::analyze;
pub use metrics::{MAX_BUCKET, Metrics, Stats};
use quatrill_core::patterns::Pattern;
use rusqlite::Connection;
use std::{path::PathBuf, sync::atomic::AtomicBool};

pub const METRICS_VERSION: u32 = 1;
pub(crate) const SCHEMA: &str = r#"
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
pub(super) const MATCH: &str = "p.score_id=s.id AND p.chart_id=s.chart_id AND p.rate=s.rate AND p.played_at=s.played_at AND p.engine_version=s.engine_version AND p.accuracy=s.accuracy AND p.total_heads=s.total_heads AND p.detector_version=?1 AND p.metrics_version=?2";
pub type Summary = attempt::Summary<Stats>;
pub(crate) fn query(conn: &Connection, range: Range) -> Result<Summary, String> {
    attempt::query::<Stats>(conn, range, attempt::Stage::Patterns, |out, s| {
        out.merge(&s);
        Ok(())
    })
}
/// Headless diagnostics. analytics summary patterns only reads derived data after Store
/// initialization; analytics backfill patterns first runs the same worker synchronously.
pub fn cli(library_db: Option<PathBuf>, backfill: bool) -> Result<(), String> {
    let path = crate::scores::path()?;
    let store = crate::scores::Store::open(&path)?;
    if backfill {
        let library = library_db
            .map(Ok)
            .unwrap_or_else(quatrill_content::library::default_db_path)?;
        let n = attempt::calculate(
            &path,
            &library,
            &AtomicBool::new(false),
            Selection::Patterns,
        )
        .patterns?;
        eprintln!("Newly analyzed scores: {n}");
    }
    let s = store.pattern_summary(Range::All)?;
    println!(
        "eligible\tanalyzed\trejected\tpending\n{}\t{}\t{}\t{}",
        s.eligible, s.analyzed, s.rejected, s.pending
    );
    fn fmt(v: Option<f64>) -> String {
        super::optional_decimal(v, 3)
    }
    println!(
        "pattern\tbucket_rps\tnotes\taccuracy\tmarvelous_pct\tmiss_pct\tmean_offset_ms\tdeviation_ms\tmean_rps\tmean_nps\tmarvelous\tperfect\tgreat\tgood\tbad\tmiss"
    );
    for (p, data) in Pattern::ALL.into_iter().zip(&s.stats.patterns) {
        let print = |bucket: &str, m: &Metrics| {
            println!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                p.name(),
                bucket,
                m.heads.notes(),
                fmt(m.heads.accuracy()),
                fmt(m.heads.marvelous_pct()),
                fmt(m.heads.miss_pct()),
                fmt(m.heads.mean_offset_ms()),
                fmt(m.heads.deviation_ms()),
                fmt(m.mean_rps()),
                fmt(m.mean_nps()),
                m.heads.counts[0],
                m.heads.counts[1],
                m.heads.counts[2],
                m.heads.counts[3],
                m.heads.counts[4],
                m.heads.counts[5]
            )
        };
        print("All", &data.total);
        for b in &data.buckets {
            let label = if b.lower_rps == MAX_BUCKET {
                format!("{}+", MAX_BUCKET)
            } else {
                format!("{}-{}", b.lower_rps, b.lower_rps + 1)
            };
            print(&label, &b.metrics);
        }
    }
    println!("special\tsuccess\tfailure");
    for (name, m) in ["Hold", "Roll", "Mine", "Lift"]
        .into_iter()
        .zip(&s.stats.special)
    {
        println!("{name}\t{}\t{}", m.success, m.failure);
    }
    Ok(())
}
