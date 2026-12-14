//! P1-R02: audio source, real-time mixer, timestamped CPAL output and clock mapping.
#[cfg(test)]
#[path = "../../../tests/support/temp_dir.rs"]
mod test_temp_dir;
mod source;
pub mod process;
pub mod video;
pub mod frame;
mod mixer;
mod output;
pub use source::{Source, PCM_RATE};
pub use mixer::{Command, DEFAULT_HIT_VOLUME};
pub use output::{Audio, Snapshot};
