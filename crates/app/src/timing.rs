//! Attempt-local timing. Global/visual are wall-clock ms; song correction is source ms.
//! The legacy score column remains an effective wall-clock offset at the recorded rate.
pub const OFFSET_LIMIT_MS: f64 = 500.0;
pub const MAX_EFFECTIVE_OFFSET_MS: f64 = 1500.0; // 500 + 500 / 0.5

pub fn normalize_ms(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(-OFFSET_LIMIT_MS, OFFSET_LIMIT_MS)
    } else {
        0.0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TimingContext {
    pub global_ms: f64,
    pub song_ms: f64,
    pub visual_ms: f64,
    effective_ms: f64,
}
impl TimingContext {
    pub fn live(global_ms: f64, song_ms: f64, visual_ms: f64, rate: f64) -> Self {
        let global_ms = normalize_ms(global_ms);
        let song_ms = normalize_ms(song_ms);
        let visual_ms = normalize_ms(visual_ms);
        // Keep the old floating-point expression exactly when song offset is zero.
        let effective_ms = if song_ms == 0.0 {
            global_ms
        } else {
            global_ms + song_ms / rate
        };
        Self {
            global_ms,
            song_ms,
            visual_ms,
            effective_ms,
        }
    }
    /// Never recompose the saved effective value: its exact bits determine the
    /// original chart clock. Replay preflight validates rate and offset first.
    pub fn recorded(effective_ms: f64, visual_ms: f64) -> Self {
        Self {
            global_ms: effective_ms,
            song_ms: 0.0,
            visual_ms: normalize_ms(visual_ms),
            effective_ms,
        }
    }
    pub fn effective_ms(self) -> f64 {
        self.effective_ms
    }
    pub fn judgment_seconds(self, rate: f64) -> f64 {
        self.effective_ms * rate / 1000.0
    }
    pub fn render_seconds(self, judgment_seconds: f64, playback_rate: f64) -> f64 {
        if self.visual_ms == 0.0 {
            judgment_seconds
        } else {
            judgment_seconds + self.visual_ms * playback_rate / 1000.0
        }
    }
}
pub fn valid_recorded_offset(value: f64, rate: f64) -> bool {
    value.is_finite()
        && rate.is_finite()
        && (0.5..=2.0).contains(&rate)
        && value.abs() <= OFFSET_LIMIT_MS + OFFSET_LIMIT_MS / rate
        && value.abs() <= MAX_EFFECTIVE_OFFSET_MS
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_expression_and_combined_offset() {
        for r in [0.5, 0.7, 1.0, 1.1, 1.4, 2.0] {
            for g in [-500.0_f64, -17.3, 0.0, 21.1, 500.0] {
                let old = TimingContext::live(g, 0.0, 0.0, r);
                assert_eq!(
                    old.judgment_seconds(r).to_bits(),
                    (g * r / 1000.0).to_bits()
                );
                let t = TimingContext::live(g, 43.2, 10.0, r);
                assert!((t.judgment_seconds(r) - (g * r + 43.2) / 1000.0).abs() < 1e-12);
                assert_eq!(
                    t.judgment_seconds(r).to_bits(),
                    TimingContext::recorded(t.effective_ms(), -99.0)
                        .judgment_seconds(r)
                        .to_bits()
                );
                assert!((t.render_seconds(3.0, r) - 3.0 - 0.01 * r).abs() < 1e-12);
            }
        }
    }
    #[test]
    fn limits_and_nonfinite() {
        let t = TimingContext::live(f64::NAN, 999.0, f64::INFINITY, 0.5);
        assert_eq!(
            (t.global_ms, t.song_ms, t.visual_ms, t.effective_ms()),
            (0.0, 500.0, 0.0, 1000.0)
        );
        for r in [0.5, 1.0, 2.0] {
            let t = TimingContext::live(500.0, 500.0, 0.0, r);
            assert!(valid_recorded_offset(t.effective_ms(), r));
            assert!(!valid_recorded_offset(t.effective_ms() + 0.01, r));
        }
        assert!(!valid_recorded_offset(f64::NAN, 1.0));
        assert!(!valid_recorded_offset(0.0, 0.0));
    }
}
