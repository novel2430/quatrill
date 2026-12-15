//! Command-line boundary: parse first, then dispatch. No runtime owns CLI data.
mod parse;
mod help;
mod dispatch;
#[cfg(test)]
mod tests;

use crate::ui::runtime::LaunchRequest;
use std::path::PathBuf;
pub(crate) use parse::{parse, color_mode};
pub(crate) use dispatch::run;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Topic { Root, Play, Charts, Analytics, Summary, Backfill, Dev, Lab, Capture, Renderer, Gameplay, Audio, Scenario, Scale }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Summary { Activity, Patterns, Timing, Progression }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Backfill { Patterns, Timing, All }
#[derive(Debug)]
pub(crate) enum AnalyticsCommand {
    Summary(Summary, Option<PathBuf>),
    Backfill(Backfill, Option<PathBuf>),
}
#[derive(Debug)]
pub(crate) enum Command {
    Launch(LaunchRequest),
    Charts(PathBuf),
    Scale(usize, PathBuf),
    Analytics(AnalyticsCommand),
    Help(Topic),
    Version,
}
