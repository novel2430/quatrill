//! Launch data, independent of the command line and the application driver.
use crate::{replay, ui::gameplay::Options};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Presentation {
    pub vsync: Option<bool>,
    pub fps: Option<u32>,
}
impl Presentation {
    pub fn resolve(self, options: &Options) -> (bool, u32) {
        (
            self.vsync.unwrap_or(options.vsync),
            self.fps.unwrap_or(if self.vsync == Some(true) {
                0
            } else {
                options.fps_limit
            }),
        )
    }
}

#[derive(Debug)]
pub(crate) enum SessionSource {
    Chart {
        path: PathBuf,
        index: usize,
        diagnostic: bool,
    },
    Synthetic {
        idle: bool,
        audio: bool,
    },
}
#[derive(Debug, Default)]
pub(crate) enum PlayMode {
    #[default]
    Manual,
    Autoplay,
    Replay(replay::Record),
}
#[derive(Debug, Default)]
pub(crate) struct CapturePolicy {
    pub output: Option<PathBuf>,
    pub options: Option<PathBuf>,
    pub seconds: Option<f64>,
    pub exit_on_complete: bool,
    pub unattended: bool,
}
#[derive(Debug)]
pub(crate) struct SessionRequest {
    pub source: SessionSource,
    pub mode: PlayMode,
    pub rate: f64,
    pub offset_ms: f64,
    pub song_offset_ms: f64,
    pub music: Option<PathBuf>,
    pub buffer: Option<u32>,
    pub xmod: Option<f32>,
    pub presentation: Presentation,
    pub capture: CapturePolicy,
}
impl SessionRequest {
    fn new(source: SessionSource) -> Self {
        Self {
            source,
            mode: PlayMode::Manual,
            rate: 1.0,
            offset_ms: 0.0,
            song_offset_ms: 0.0,
            music: None,
            buffer: None,
            xmod: None,
            presentation: Presentation::default(),
            capture: CapturePolicy::default(),
        }
    }
    pub fn chart(path: PathBuf, index: usize) -> Self {
        Self::new(SessionSource::Chart {
            path,
            index,
            diagnostic: false,
        })
    }
    pub fn synthetic() -> Self {
        Self::new(SessionSource::Synthetic {
            idle: false,
            audio: false,
        })
    }
    pub fn chart_path(&self) -> Option<&Path> {
        match &self.source {
            SessionSource::Chart { path, .. } => Some(path),
            _ => None,
        }
    }
    pub fn chart_index(&self) -> usize {
        match &self.source {
            SessionSource::Chart { index, .. } => *index,
            _ => 0,
        }
    }
    pub fn production(&self) -> bool {
        matches!(
            &self.source,
            SessionSource::Chart {
                diagnostic: false,
                ..
            }
        )
    }
    pub fn idle(&self) -> bool {
        matches!(&self.source, SessionSource::Synthetic { idle: true, .. })
    }
    pub fn audio_enabled(&self) -> bool {
        matches!(
            &self.source,
            SessionSource::Chart { .. } | SessionSource::Synthetic { audio: true, .. }
        )
    }
    pub fn effective_rate(&self) -> f64 {
        match &self.mode {
            PlayMode::Replay(r) => r.rate,
            _ => self.rate,
        }
    }
    pub fn effective_offset(&self) -> f64 {
        match &self.mode {
            PlayMode::Replay(r) => r.offset_ms,
            _ => self.offset_ms,
        }
    }
}

/// The only launch data retained after initialization. No paths to the source
/// chart, CLI options, or copy of the original request remain in the session.
pub(super) struct RunPolicy {
    pub capture: Option<PathBuf>,
    pub seconds: Option<f64>,
    pub exit_on_complete: bool,
    pub chart: usize,
    pub offset_ms: f64,
    pub autoplay: bool,
}
