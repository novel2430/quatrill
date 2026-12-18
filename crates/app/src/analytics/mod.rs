//! Local player analytics. Raw attempts are durable; derived ratings come later.
mod activity;
pub(crate) mod attempt;
pub mod judgment;
pub mod patterns;
pub mod profile;
pub mod progression;
pub mod rating;
mod session;
mod storage;
pub mod timing;
pub(crate) use activity::query as activity_query;
pub use activity::{Activity, summary};
pub(crate) use session::Attempt;
pub use session::{Outcome, Tracker};
pub(crate) use storage::{SCHEMA, recover, write};

#[cfg(test)]
pub(crate) use session::{Counts, Metadata};

/// CLI data output uses NA rather than the UI's em dash, with caller-selected precision.
fn optional_decimal(v: Option<f64>, precision: usize) -> String {
    v.map(|v| format!("{v:.precision$}"))
        .unwrap_or_else(|| "NA".into())
}

/// Combined headless backfill with an independent status row for each cache.
pub(crate) fn backfill_all(library_db: Option<std::path::PathBuf>) -> Result<(), String> {
    let path = crate::scores::path()?;
    let _store = crate::scores::Store::open(&path)?;
    let library = library_db
        .map(Ok)
        .unwrap_or_else(quatrill_content::library::default_db_path)?;
    let result = attempt::calculate(
        &path,
        &library,
        &std::sync::atomic::AtomicBool::new(false),
        attempt::Selection::Both,
    );
    println!("stage\tstatus\tnewly_analyzed");
    let mut errors = Vec::new();
    for (stage, outcome) in [("patterns", result.patterns), ("timing", result.timing)] {
        match outcome {
            Ok(n) => println!("{stage}\tok\t{n}"),
            Err(e) => {
                println!("{stage}\terror\tNA");
                errors.push(format!("{stage}: {e}"));
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
