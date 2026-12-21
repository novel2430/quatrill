//! Command-line boundary: parse first, then dispatch. No runtime owns CLI data.
mod dispatch;
mod help;
mod media_check;
mod parse;
#[cfg(test)]
mod tests;

use crate::ui::runtime::LaunchRequest;
pub(crate) use dispatch::run;
pub(crate) use parse::{color_mode, parse};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Topic {
    Root,
    Play,
    Charts,
    Analytics,
    Summary,
    Backfill,
    Dev,
    Lab,
    Capture,
    Renderer,
    Gameplay,
    Audio,
    Scenario,
    Scale,
    MediaCheck,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Summary {
    Activity,
    Patterns,
    Timing,
    Progression,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Backfill {
    Patterns,
    Timing,
    All,
}
#[derive(Debug)]
pub(crate) enum AnalyticsCommand {
    Summary(Summary, Option<PathBuf>),
    Backfill(Backfill, Option<PathBuf>),
}
#[derive(Debug)]
pub(crate) enum Command {
    Launch(LaunchRequest),
    Charts(PathBuf),
    MediaCheck(PathBuf, Option<PathBuf>),
    Scale(usize, PathBuf),
    Analytics(AnalyticsCommand),
    Help(Topic),
    Version,
}
