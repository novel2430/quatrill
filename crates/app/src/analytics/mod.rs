//! Local player analytics. Raw attempts are durable; derived ratings come later.
mod activity;
mod session;
mod storage;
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
