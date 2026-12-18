use super::*;
fn time(i: usize, ms: f64) -> f64 {
    FIRST_BEAT + (WARMUP + i) as f64 * PERIOD + ms / 1000.0
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "{a} != {b}");
}
#[test]
fn pcm_is_finite_bounded_and_sample_aligned() {
    let data = pcm();
    assert_eq!(data.len(), (DURATION * PCM_RATE as f64) as usize);
    assert!(
        data.iter()
            .all(|s| s[0].is_finite() && s[0].abs() <= 0.60 && s[0] == s[1])
    );
    assert!(data[..PCM_RATE].iter().all(|s| *s == [0.0; 2]));
    for beat in 0..WARMUP + SAMPLES {
        let start = ((FIRST_BEAT + beat as f64 * PERIOD) * PCM_RATE as f64) as usize;
        assert!(data[start..start + 100].iter().any(|s| s[0].abs() > 0.1));
        assert_eq!(data[start - 1], [0.0; 2]);
    }
    assert_eq!(data.last(), Some(&[0.0; 2]));
}
#[test]
fn suggestion_sign_and_existing_offset() {
    for old in [-500.0, -20.0, 0.0, 12.5, 500.0] {
        for raw in [-15.0, 0.0, 20.0, 85.3] {
            let mut s = Sampler::new(old);
            for i in 0..SAMPLES {
                assert!(s.tap(time(i, raw)));
            }
            let r = s.result();
            near(r.stats.unwrap().median_ms, raw + old);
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
                    let l = lane(WARMUP + i);
                    assert!(!s.tap_lane(t, Some((l + 1) % 4)));
                    assert!(s.tap_lane(t, Some(l)));
                    assert!(!s.tap_lane(t, Some(l)));
                }
                let r = s.result();
                near(r.stats.unwrap().median_ms, delay - v);
                near(r.suggestion_ms.unwrap(), delay);
                assert_eq!(r.histogram().0.iter().sum::<usize>(), SAMPLES);
            }
        }
    }
    // Missing / wrong lane / out-of-window samples use the same quality gate.
    let mut noisy = Sampler::visual(-18.0, 10.0);
    for i in 0..SAMPLES {
        let l = lane(WARMUP + i);
        let t = time(i, 8.0 + if i % 2 == 0 { -100.0 } else { 100.0 });
        assert!(noisy.tap_lane(t, Some(l)));
    }
    assert!(noisy.result().suggestion_ms.is_none());
    let mut s = Sampler::visual(-500.0, -500.0);
    let t = time(SAMPLES - 1, 1200.0);
    assert!(t < Mode::Visual.duration());
    assert!(s.tap_lane(t, Some(lane(WARMUP + SAMPLES - 1))));
    assert!(s.result().suggestion_ms.is_none());
}
#[test]
fn visual_chart_and_silence_share_schedule() {
    let c = visual_chart();
    assert_eq!(c.chart.notes().len(), WARMUP + SAMPLES);
    for (i, n) in c.chart.notes().iter().enumerate() {
        assert_eq!(n.lane as usize, lane(i));
        let t = FIRST_BEAT + i as f64 * PERIOD;
        near(n.hit_us as f64 / 1e6, t);
        near(c.beat_at(t), n.row as f64 / 48.0);
        near(c.displayed_beat(c.beat_at(t)), n.row as f64 / 48.0);
        near(c.scroll_speed(c.beat_at(t), t), 1.0);
    }
    let data = silent_pcm();
    assert_eq!(
        data.len(),
        (Mode::Visual.duration() * PCM_RATE as f64).round() as usize
    );
    assert!(data.iter().all(|x| *x == [0.0; 2]));
}
#[test]
fn applying_and_retesting_is_idempotent_for_stable_player_timing() {
    for audio_delay in [-35.2, 0.0, 18.4, 85.0] {
        for visual_delay in [-15.0, 0.0, 12.5, 50.0] {
            let mut global = 120.0;
            let mut visual = -100.0;
            for _ in 0..3 {
                let mut a = Sampler::new(global);
                for i in 0..SAMPLES {
                    assert!(a.tap(time(i, audio_delay)));
                }
                global = a.result().suggestion_ms.unwrap();
                near(global, -audio_delay);
                let mut v = Sampler::visual(global, visual);
                for i in 0..SAMPLES {
                    assert!(v.tap_lane(
                        time(i, visual_delay - global - visual),
                        Some(lane(WARMUP + i))
                    ));
                }
                visual = v.result().suggestion_ms.unwrap();
                near(visual, visual_delay);
            }
        }
    }
}
#[test]
fn warmup_duplicates_missing_and_boundaries() {
    let mut s = Sampler::new(0.0);
    assert!(!s.tap(f64::NAN));
    assert!(!s.tap(FIRST_BEAT));
    assert!(!s.tap(time(0, -201.0)));
    assert!(!s.tap(time(0, 201.0)));
    assert!(s.tap(time(0, 200.0)));
    assert!(!s.tap(time(0, 0.0)));
    assert!(s.tap(time(SAMPLES - 1, -200.0)));
    assert!(!s.tap(time(SAMPLES, 0.0)));
    let r = s.result();
    assert_eq!(r.errors_ms.len(), 2);
    assert!(r.suggestion_ms.is_none());
}
#[test]
fn jitter_robustness_and_quality_gate() {
    let mut s = Sampler::new(-5.0);
    for i in 0..SAMPLES {
        assert!(s.tap(time(i, 20.0 + if i % 2 == 0 { -7.0 } else { 7.0 })));
    }
    let r = s.result();
    near(r.suggestion_ms.unwrap(), -20.0);
    near(r.stats.unwrap().mean_ms, 15.0);
    near(r.stats.unwrap().std_ms, 7.0);
    assert!(r.warning().is_none());
    let mut s = Sampler::new(0.0);
    for i in 0..SAMPLES {
        s.tap(time(i, if i % 2 == 0 { -100.0 } else { 100.0 }));
    }
    assert!(s.result().suggestion_ms.is_none());
    let mut s = Sampler::new(0.0);
    for i in 0..MIN_VALID - 1 {
        s.tap(time(i, 0.0));
    }
    assert!(s.result().suggestion_ms.is_none());
    s.tap(time(MIN_VALID - 1, 0.0));
    assert!(s.result().suggestion_ms.is_some());
    assert!(Sampler::new(0.0).result().stats.is_none());
}
