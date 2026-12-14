//! Local player analytics. Raw attempts are durable; derived ratings come later.
mod activity;
mod session;
mod storage;
pub mod judgment;
pub(crate) mod attempt;
pub mod profile;
pub mod rating;
pub mod patterns;
pub mod timing;
pub mod progression;
pub use activity::{Activity, summary};
pub(crate) use activity::query as activity_query;
pub use session::{Outcome, Tracker};
pub(crate) use storage::{SCHEMA, recover, write};
pub(crate) use session::Attempt;

#[cfg(test)]
pub(crate) use session::{Metadata,Counts};

/// CLI data output uses NA rather than the UI's em dash, with caller-selected precision.
fn optional_decimal(v:Option<f64>,precision:usize)->String{
    v.map(|v|format!("{v:.precision$}")).unwrap_or_else(||"NA".into())
}
