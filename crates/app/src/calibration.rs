//! Fixed-duration calibration protocol, independent of UI, audio devices and scores.
//! Audio matches raw time; visual matches around the displayed crossing time.
//! Reported errors use the current judgment convention (late +).
const PCM_RATE: usize = quatrill_media::PCM_RATE as usize;
pub const BPM: u32 = 120;
pub const WARMUP: usize = 8;
pub const SAMPLES: usize = 32;
pub const PERIOD: f64 = 60.0 / BPM as f64;
pub const FIRST_BEAT: f64 = 1.0;
pub const DURATION: f64 = FIRST_BEAT + (WARMUP + SAMPLES) as f64 * PERIOD + 0.25;
const MATCH_WINDOW_MS: f64 = 200.0; // strictly less than half a beat
const MIN_VALID: usize = 24;
const MAX_STD_MS: f64 = 45.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Audio,
    Visual,
}
impl Mode {
    pub fn duration(self) -> f64 {
        // A negative global + visual correction may delay crossings by up to 1s.
        DURATION + if self == Self::Visual { 1.0 } else { 0.0 }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Audio => "Audio",
            Self::Visual => "Visual",
        }
    }
}
/// One tap per beat, cycling across all four lanes. The same sequence is used
/// by the chart and lane-aware sampler, including the warm-up.
pub fn lane(beat: usize) -> usize {
    [0, 2, 1, 3][beat % 4]
}
pub fn visual_chart() -> quatrill_content::LoadedChart {
    let notes = (0..WARMUP + SAMPLES)
        .map(|i| {
            let time = FIRST_BEAT + i as f64 * PERIOD;
            quatrill_core::chart::Note {
                row: (time / PERIOD * 48.0).round() as i32,
                lane: lane(i) as u8,
                kind: quatrill_core::chart::NoteKind::Tap,
                hit_us: (time * 1e6).round() as i64,
                tail_row: None,
                end_us: None,
                judgable: true,
                keysound_index: None,
            }
        })
        .collect();
    quatrill_content::transient_constant_bpm_chart(BPM as f32, notes)
}

/// Finite, sample-aligned metronome with a quiet lead-in and tail. No file or
/// decoder needed; the exact same mixer/CPAL path as gameplay plays this PCM.
pub fn pcm() -> Vec<[f32; 2]> {
    let mut data = vec![[0.0; 2]; (DURATION * PCM_RATE as f64).round() as usize];
    for beat in 0..WARMUP + SAMPLES {
        let start = ((FIRST_BEAT + beat as f64 * PERIOD) * PCM_RATE as f64).round() as usize;
        for i in 0..(PCM_RATE * 45 / 1000) {
            let t = i as f64 / PCM_RATE as f64;
            let attack = (t / 0.0005).min(1.0);
            let fade = ((0.045 - t) / 0.004).clamp(0.0, 1.0);
            let s = (0.60
                * attack
                * fade
                * (-t * 110.0).exp()
                * (t * 1000.0 * std::f64::consts::TAU).sin()) as f32;
            data[start + i] = [s; 2];
        }
    }
    data
}

pub fn silent_pcm() -> Vec<[f32; 2]> {
    vec![[0.0; 2]; (Mode::Visual.duration() * PCM_RATE as f64).round() as usize]
}

pub struct Sampler {
    mode: Mode,
    global_ms: f64,
    current_ms: f64,
    raw_ms: [Option<f64>; SAMPLES],
}
impl Sampler {
    pub fn new(current_ms: f64) -> Self {
        let global_ms = crate::timing::normalize_ms(current_ms);
        Self {
            mode: Mode::Audio,
            global_ms,
            current_ms: global_ms,
            raw_ms: [None; SAMPLES],
        }
    }
    pub fn visual(global_ms: f64, visual_ms: f64) -> Self {
        Self {
            mode: Mode::Visual,
            global_ms: crate::timing::normalize_ms(global_ms),
            current_ms: crate::timing::normalize_ms(visual_ms),
            raw_ms: [None; SAMPLES],
        }
    }
    /// At most one non-repeat key press per beat (first wins). Warm-up and
    /// out-of-window events are ignored. Never wait for a missing tap.
    pub fn tap(&mut self, raw_seconds: f64) -> bool {
        self.tap_lane(raw_seconds, None)
    }
    pub fn tap_lane(&mut self, raw_seconds: f64, pressed_lane: Option<usize>) -> bool {
        if !raw_seconds.is_finite() {
            return false;
        }
        // Match the note the player actually sees, even with a large existing
        // offset. Audio intentionally keeps its original raw matching rule.
        let shift = if self.mode == Mode::Visual {
            (self.global_ms + self.current_ms) / 1000.0
        } else {
            0.0
        };
        let beat = ((raw_seconds + shift - FIRST_BEAT) / PERIOD).round();
        if beat < WARMUP as f64 || beat >= (WARMUP + SAMPLES) as f64 {
            return false;
        }
        let error = (raw_seconds - (FIRST_BEAT + beat * PERIOD)) * 1000.0;
        if (error + shift * 1000.0).abs() > MATCH_WINDOW_MS + 1e-9 {
            return false;
        }
        if self.mode == Mode::Visual && pressed_lane != Some(lane(beat as usize)) {
            return false;
        }
        let slot = &mut self.raw_ms[beat as usize - WARMUP];
        if slot.is_some() {
            return false;
        }
        *slot = Some(error);
        true
    }
    pub fn result(&self) -> Report {
        let mut raw: Vec<f64> = self.raw_ms.iter().flatten().copied().collect();
        raw.sort_by(f64::total_cmp);
        let n = raw.len();
        let errors_ms: Vec<f64> = raw.iter().map(|x| x + self.global_ms).collect();
        let stats = if n == 0 {
            None
        } else {
            let median = (raw[(n - 1) / 2] + raw[n / 2]) / 2.0;
            let mean = raw.iter().sum::<f64>() / n as f64;
            let std = (raw.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64).sqrt();
            Some(Stats {
                median_ms: median + self.global_ms,
                mean_ms: mean + self.global_ms,
                std_ms: std,
            })
        };
        let suggestion_ms = stats
            .filter(|s| n >= MIN_VALID && s.std_ms <= MAX_STD_MS)
            .map(|s| {
                crate::timing::normalize_ms(
                    ((self.current_ms
                        + if self.mode == Mode::Audio {
                            -s.median_ms
                        } else {
                            s.median_ms
                        })
                        * 10.0)
                        .round()
                        / 10.0,
                )
            });
        Report {
            mode: self.mode,
            current_ms: self.current_ms,
            errors_ms,
            stats,
            suggestion_ms,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub median_ms: f64,
    pub mean_ms: f64,
    pub std_ms: f64,
}
pub struct Report {
    pub mode: Mode,
    pub current_ms: f64,
    pub errors_ms: Vec<f64>,
    pub stats: Option<Stats>,
    pub suggestion_ms: Option<f64>,
}
impl Report {
    pub fn warning(&self) -> Option<&'static str> {
        if self.errors_ms.len() < MIN_VALID {
            Some("Too few valid taps. Follow each beat and retry.")
        } else if self.suggestion_ms.is_none() {
            Some(if self.mode == Mode::Audio {
                "Timing is too variable. Try again at a comfortable volume."
            } else {
                "Timing is too variable. Follow the moving notes and retry."
            })
        } else {
            None
        }
    }
    /// Odd number of symmetric bins, with zero at the center. Adaptive extent
    /// includes every accepted sample even when the old offset is very wrong.
    pub fn histogram(&self) -> ([usize; 21], f64) {
        let max = self.errors_ms.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        let step = ((max / 10.0 / 10.0).ceil() * 10.0).max(10.0);
        let mut bins = [0; 21];
        for x in &self.errors_ms {
            bins[((x / step).round() as i32 + 10).clamp(0, 20) as usize] += 1;
        }
        (bins, step)
    }
}

#[cfg(test)]
mod tests;
