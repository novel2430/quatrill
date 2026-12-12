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
pub enum Mode { #[default] Audio, Visual }
impl Mode {
    pub fn duration(self) -> f64 {
        // A negative global + visual correction may delay crossings by up to 1s.
        DURATION + if self == Self::Visual { 1.0 } else { 0.0 }
    }
    pub fn name(self) -> &'static str { match self { Self::Audio => "Audio", Self::Visual => "Visual" } }
}
/// One tap per beat, cycling across all four lanes. The same sequence is used
/// by the chart and lane-aware sampler, including the warm-up.
pub fn lane(beat: usize) -> usize { [0, 2, 1, 3][beat % 4] }
pub fn visual_chart() -> quatrill_content::LoadedChart {
    let notes = (0..WARMUP+SAMPLES).map(|i| {
        let time = FIRST_BEAT + i as f64 * PERIOD;
        quatrill_core::chart::Note { row: (time / PERIOD * 48.0).round() as i32,
            lane: lane(i) as u8, kind: quatrill_core::chart::NoteKind::Tap,
            hit_us: (time * 1e6).round() as i64, tail_row: None, end_us: None,
            judgable: true, keysound_index: None }
    }).collect();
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
            let s = (0.60 * attack * fade * (-t * 110.0).exp()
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
        Self { mode: Mode::Audio, global_ms, current_ms: global_ms, raw_ms: [None; SAMPLES] }
    }
    pub fn visual(global_ms: f64, visual_ms: f64) -> Self {
        Self { mode: Mode::Visual, global_ms: crate::timing::normalize_ms(global_ms),
            current_ms: crate::timing::normalize_ms(visual_ms), raw_ms: [None; SAMPLES] }
    }
    /// At most one non-repeat key press per beat (first wins). Warm-up and
    /// out-of-window events are ignored. Never wait for a missing tap.
    pub fn tap(&mut self, raw_seconds: f64) -> bool { self.tap_lane(raw_seconds, None) }
    pub fn tap_lane(&mut self, raw_seconds: f64, pressed_lane: Option<usize>) -> bool {
        if !raw_seconds.is_finite() { return false; }
        // Match the note the player actually sees, even with a large existing
        // offset. Audio intentionally keeps its original raw matching rule.
        let shift = if self.mode == Mode::Visual { (self.global_ms + self.current_ms) / 1000.0 } else { 0.0 };
        let beat = ((raw_seconds + shift - FIRST_BEAT) / PERIOD).round();
        if beat < WARMUP as f64 || beat >= (WARMUP + SAMPLES) as f64 { return false; }
        let error = (raw_seconds - (FIRST_BEAT + beat * PERIOD)) * 1000.0;
        if (error + shift * 1000.0).abs() > MATCH_WINDOW_MS + 1e-9 { return false; }
        if self.mode == Mode::Visual && pressed_lane != Some(lane(beat as usize)) { return false; }
        let slot = &mut self.raw_ms[beat as usize - WARMUP];
        if slot.is_some() { return false; }
        *slot = Some(error);
        true
    }
    pub fn result(&self) -> Report {
        let mut raw: Vec<f64> = self.raw_ms.iter().flatten().copied().collect();
        raw.sort_by(f64::total_cmp);
        let n = raw.len();
        let errors_ms: Vec<f64> = raw.iter().map(|x| x + self.global_ms).collect();
        let stats = if n == 0 { None } else {
            let median = (raw[(n - 1) / 2] + raw[n / 2]) / 2.0;
            let mean = raw.iter().sum::<f64>() / n as f64;
            let std = (raw.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64).sqrt();
            Some(Stats { median_ms: median + self.global_ms, mean_ms: mean + self.global_ms, std_ms: std })
        };
        let suggestion_ms = stats.filter(|s| n >= MIN_VALID && s.std_ms <= MAX_STD_MS)
            .map(|s| crate::timing::normalize_ms(((self.current_ms + if self.mode == Mode::Audio { -s.median_ms } else { s.median_ms }) * 10.0).round() / 10.0));
        Report { mode: self.mode, current_ms: self.current_ms, errors_ms, stats, suggestion_ms }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Stats { pub median_ms: f64, pub mean_ms: f64, pub std_ms: f64 }
pub struct Report {
    pub mode: Mode,
    pub current_ms: f64,
    pub errors_ms: Vec<f64>,
    pub stats: Option<Stats>,
    pub suggestion_ms: Option<f64>,
}
impl Report {
    pub fn warning(&self) -> Option<&'static str> {
        if self.errors_ms.len() < MIN_VALID { Some("Too few valid taps. Follow each beat and retry.") }
        else if self.suggestion_ms.is_none() { Some(if self.mode == Mode::Audio { "Timing is too variable. Try again at a comfortable volume." } else { "Timing is too variable. Follow the moving notes and retry." }) }
        else { None }
    }
    /// Odd number of symmetric bins, with zero at the center. Adaptive extent
    /// includes every accepted sample even when the old offset is very wrong.
    pub fn histogram(&self) -> ([usize; 21], f64) {
        let max = self.errors_ms.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
        let step = ((max / 10.0 / 10.0).ceil() * 10.0).max(10.0);
        let mut bins = [0; 21];
        for x in &self.errors_ms { bins[((x / step).round() as i32 + 10).clamp(0, 20) as usize] += 1; }
        (bins, step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn time(i: usize, ms: f64) -> f64 { FIRST_BEAT + (WARMUP + i) as f64 * PERIOD + ms / 1000.0 }
    fn near(a: f64, b: f64) { assert!((a-b).abs() < 1e-8, "{a} != {b}"); }
    #[test]
    fn pcm_is_finite_bounded_and_sample_aligned() {
        let data = pcm();
        assert_eq!(data.len(), (DURATION * PCM_RATE as f64) as usize);
        assert!(data.iter().all(|s| s[0].is_finite() && s[0].abs() <= 0.60 && s[0] == s[1]));
        assert!(data[..PCM_RATE].iter().all(|s| *s == [0.0; 2]));
        for beat in 0..WARMUP+SAMPLES {
            let start = ((FIRST_BEAT + beat as f64 * PERIOD) * PCM_RATE as f64) as usize;
            assert!(data[start..start+100].iter().any(|s| s[0].abs() > 0.1));
            assert_eq!(data[start-1], [0.0; 2]);
        }
        assert_eq!(data.last(), Some(&[0.0; 2]));
    }
    #[test]
    fn suggestion_sign_and_existing_offset() {
        for old in [-500.0, -20.0, 0.0, 12.5, 500.0] {
            for raw in [-15.0, 0.0, 20.0, 85.3] {
                let mut s = Sampler::new(old);
                for i in 0..SAMPLES { assert!(s.tap(time(i, raw))); }
                let r = s.result();
                near(r.stats.unwrap().median_ms, raw+old);
                near(r.suggestion_ms.unwrap(), -raw);
                near(r.stats.unwrap().std_ms, 0.0);
                assert_eq!(r.histogram().0.iter().sum::<usize>(), SAMPLES);
            }
        }
    }
    #[test]
    fn visual_suggestion_sign_and_matching() {
        for g in [-500.0, -18.0, 0.0, 35.0, 500.0] {
            for v in [-500.0, -20.0, 0.0, 25.0, 500.0] {
                for delay in [-15.0, 0.0, 25.0, 85.0] {
                    let mut s = Sampler::visual(g, v);
                    for i in 0..SAMPLES {
                        let t = time(i, delay - g - v);
                        let l = lane(WARMUP+i);
                        assert!(!s.tap_lane(t, Some((l+1)%4)));
                        assert!(s.tap_lane(t, Some(l)));
                        assert!(!s.tap_lane(t, Some(l)));
                    }
                    let r = s.result();
                    near(r.stats.unwrap().median_ms, delay-v);
                    near(r.suggestion_ms.unwrap(), delay);
                    assert_eq!(r.histogram().0.iter().sum::<usize>(), SAMPLES);
                }
            }
        }
        // Missing / wrong lane / out-of-window samples use the same quality gate.
        let mut noisy = Sampler::visual(-18.0, 10.0);
        for i in 0..SAMPLES {
            let l = lane(WARMUP+i);
            let t = time(i, 8.0 + if i%2 == 0 { -100.0 } else { 100.0 });
            assert!(noisy.tap_lane(t, Some(l)));
        }
        assert!(noisy.result().suggestion_ms.is_none());
        let mut s = Sampler::visual(-500.0,-500.0);
        let t = time(SAMPLES-1, 1200.0);
        assert!(t < Mode::Visual.duration());
        assert!(s.tap_lane(t, Some(lane(WARMUP+SAMPLES-1))));
        assert!(s.result().suggestion_ms.is_none());
    }
    #[test]
    fn visual_chart_and_silence_share_schedule() {
        let c = visual_chart();
        assert_eq!(c.chart.notes().len(), WARMUP+SAMPLES);
        for (i,n) in c.chart.notes().iter().enumerate() {
            assert_eq!(n.lane as usize, lane(i));
            let t = FIRST_BEAT + i as f64 * PERIOD;
            near(n.hit_us as f64 / 1e6,t);
            near(c.beat_at(t),n.row as f64/48.0);
            near(c.displayed_beat(c.beat_at(t)),n.row as f64/48.0);
            near(c.scroll_speed(c.beat_at(t),t),1.0);
        }
        let data=silent_pcm();
        assert_eq!(data.len(), (Mode::Visual.duration()*PCM_RATE as f64).round() as usize);
        assert!(data.iter().all(|x| *x == [0.0;2]));
    }
    #[test]
    fn applying_and_retesting_is_idempotent_for_stable_player_timing() {
        for audio_delay in [-35.2, 0.0, 18.4, 85.0] {
            for visual_delay in [-15.0, 0.0, 12.5, 50.0] {
                let mut global=120.0;
                let mut visual=-100.0;
                for _ in 0..3 {
                    let mut a=Sampler::new(global);
                    for i in 0..SAMPLES { assert!(a.tap(time(i,audio_delay))); }
                    global=a.result().suggestion_ms.unwrap();near(global,-audio_delay);
                    let mut v=Sampler::visual(global,visual);
                    for i in 0..SAMPLES { assert!(v.tap_lane(time(i,visual_delay-global-visual),Some(lane(WARMUP+i)))); }
                    visual=v.result().suggestion_ms.unwrap();near(visual,visual_delay);
                }
            }
        }
    }
    #[test]
    fn warmup_duplicates_missing_and_boundaries() {
        let mut s = Sampler::new(0.0);
        assert!(!s.tap(f64::NAN)); assert!(!s.tap(FIRST_BEAT));
        assert!(!s.tap(time(0, -201.0))); assert!(!s.tap(time(0, 201.0)));
        assert!(s.tap(time(0, 200.0))); assert!(!s.tap(time(0, 0.0)));
        assert!(s.tap(time(SAMPLES-1, -200.0))); assert!(!s.tap(time(SAMPLES, 0.0)));
        let r = s.result(); assert_eq!(r.errors_ms.len(), 2); assert!(r.suggestion_ms.is_none());
    }
    #[test]
    fn jitter_robustness_and_quality_gate() {
        let mut s = Sampler::new(-5.0);
        for i in 0..SAMPLES { assert!(s.tap(time(i, 20.0 + if i%2==0 {-7.0} else {7.0}))); }
        let r = s.result(); near(r.suggestion_ms.unwrap(), -20.0); near(r.stats.unwrap().mean_ms, 15.0);
        near(r.stats.unwrap().std_ms, 7.0); assert!(r.warning().is_none());
        let mut s = Sampler::new(0.0);
        for i in 0..SAMPLES { s.tap(time(i, if i%2==0 {-100.0} else {100.0})); }
        assert!(s.result().suggestion_ms.is_none());
        let mut s = Sampler::new(0.0);
        for i in 0..MIN_VALID-1 { s.tap(time(i, 0.0)); }
        assert!(s.result().suggestion_ms.is_none());
        s.tap(time(MIN_VALID-1, 0.0)); assert!(s.result().suggestion_ms.is_some());
        assert!(Sampler::new(0.0).result().stats.is_none());
    }
}
