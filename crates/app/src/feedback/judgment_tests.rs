use super::*;
#[test]
fn quality_peaks_and_shared_timing() {
    for (j, peak) in [
        (Judgment::W1, 1.15_f32),
        (Judgment::W2, 1.12),
        (Judgment::W3, 1.08),
        (Judgment::W4, 1.04),
        (Judgment::W5, 1.0),
        (Judgment::Miss, 1.0),
        (Judgment::Held, 1.08),
        (Judgment::Dropped, 1.0),
        (Judgment::MineHit, 1.0),
    ] {
        let sample = |ms: u64| JudgmentVisual::sample(1 + ms * 1_000_000, Some(1), Some(j));
        assert!((sample(0).scale - peak).abs() < 1e-6);
        assert!((sample(50).scale - (1.0 + (peak - 1.0) * 0.125)).abs() < 1e-6);
        assert_eq!(sample(100), JudgmentVisual::STATIC);
        assert_eq!(sample(220), JudgmentVisual::STATIC);
        let v = sample(300);
        assert_eq!(v.scale, 1.0);
        assert_eq!(v.alpha, 0.5);
        assert_eq!(v.rise, 3.5);
        assert_eq!(sample(380), JudgmentVisual::HIDDEN);
        let mut prev = sample(0);
        for ms in 1..380 {
            let v = sample(ms);
            assert!(v.scale <= prev.scale && v.alpha <= prev.alpha && v.rise >= prev.rise);
            prev = v;
        }
    }
}
#[test]
fn missing_future_and_unjudged_are_silent() {
    for (at, j) in [
        (None, Some(Judgment::W1)),
        (Some(0), None),
        (Some(2), Some(Judgment::W1)),
        (Some(0), Some(Judgment::MineAvoided)),
    ] {
        assert_eq!(JudgmentVisual::sample(1, at, j), JudgmentVisual::HIDDEN);
    }
    assert_eq!(
        JudgmentVisual::sample(u64::MAX, Some(0), Some(Judgment::W1)),
        JudgmentVisual::HIDDEN
    );
}
#[test]
fn retrigger_replaces_and_clear_hides() {
    let mut f = Feedback::new(Mode::H3);
    f.judgment_at = Some(0);
    assert!(JudgmentVisual::sample(300_000_000, f.judgment_at, Some(Judgment::W1)).alpha < 1.0);
    f.judgment_at = Some(300_000_000);
    assert_eq!(
        JudgmentVisual::sample(300_000_000, f.judgment_at, Some(Judgment::Miss)),
        JudgmentVisual::STATIC
    );
    f.clear();
    assert_eq!(
        JudgmentVisual::sample(300_000_001, f.judgment_at, Some(Judgment::Miss)),
        JudgmentVisual::HIDDEN
    );
}
