//! P1-R02: audio source, real-time mixer, timestamped CPAL output and clock mapping.
pub mod ffmpeg;
pub mod frame;
mod mixer;
mod output;
pub mod process;
mod source;
#[cfg(test)]
#[path = "../../../tests/support/temp_dir.rs"]
mod test_temp_dir;
pub mod video;
pub use mixer::{Command, DEFAULT_HIT_VOLUME};
pub use output::{Audio, Snapshot};
pub use source::{PCM_RATE, Source};
