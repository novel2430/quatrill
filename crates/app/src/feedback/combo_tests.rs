use super::*;
#[test]
fn ordinary_is_time_based_and_finite() {
    let mut a = ComboAnimation::default();
    assert_eq!(a.sample(0), ComboVisual::REST);
    a.observe(Judgment::W1, 1_000_000);
    assert!((a.sample(1_000_000).scale - 1.18).abs() < 1e-6);
    assert!((a.sample(56_000_000).scale - 1.0225).abs() < 1e-6);
    assert_eq!(a.sample(111_000_000), ComboVisual::REST);
    assert_eq!(a.sample(0), ComboVisual::REST);
}
#[test]
fn hundred_crossing_survives_retrigger_without_stacking() {
    let mut a = ComboAnimation::default();
    a.reset(98);
    for j in [Judgment::W1, Judgment::W2, Judgment::W3] {
        a.observe(j, 1);
    }
    assert_eq!(a.count, 101);
    assert_eq!(a.sample(1).scale, ComboAnimation::PEAK_SCALE);
    a.observe(Judgment::W1, 80_000_001);
    let v = a.sample(80_000_001);
    assert!(v.milestone_tint > 0.0 && v.milestone_outline > 0.0);
    assert!(v.scale <= ComboAnimation::PEAK_SCALE);
    assert_eq!(a.sample(420_000_001), ComboVisual::REST);
    for n in [199, 299, 999] {
        a.reset(n);
        a.observe(Judgment::W1, 0);
        assert_eq!(a.sample(0).scale, ComboAnimation::PEAK_SCALE);
    }
}
#[test]
fn milestone_plateaus_and_independent_tails() {
    let mut a = ComboAnimation::default();
    a.reset(99);
    a.observe(Judgment::W1, 1);
    let sample = |ms: u64| a.sample(1 + ms * 1_000_000);
    assert_eq!(a.sample(0), ComboVisual::REST);
    for ms in [0, 16, 33, 70] {
        let v = sample(ms);
        assert_eq!(v.scale, ComboAnimation::PEAK_SCALE);
        assert_eq!(v.milestone_tint, 1.0);
        assert_eq!(v.milestone_outline, 1.0);
    }
    assert!((sample(160).scale - 1.20).abs() < 1e-6);
    assert_eq!(sample(140).milestone_tint, 1.0);
    let v = sample(250);
    assert_eq!(v.scale, 1.0);
    assert!(v.milestone_tint > 0.0 && v.milestone_outline > 0.0);
    let v = sample(350);
    assert_eq!(v.milestone_outline, 0.0);
    assert!((v.milestone_tint - 0.25).abs() < 1e-6);
    assert_eq!(sample(420), ComboVisual::REST);
    let mut previous = sample(0);
    for ms in 1..=420 {
        let v = sample(ms);
        assert!(v.scale <= previous.scale + 1e-6);
        assert!(v.milestone_tint <= previous.milestone_tint);
        assert!(v.milestone_outline <= previous.milestone_outline);
        previous = v;
    }
}
#[test]
fn breaks_cancel_both_envelopes_even_with_new_hit_in_batch() {
    for j in [
        Judgment::W4,
        Judgment::W5,
        Judgment::Miss,
        Judgment::Dropped,
        Judgment::MineHit,
    ] {
        let mut a = ComboAnimation::default();
        a.reset(99);
        a.observe(Judgment::W1, 0);
        a.observe(j, 1);
        assert_eq!(a.sample(1), ComboVisual::REST);
        assert_eq!(a.count, 0);
        a.observe(Judgment::W3, 1);
        assert_eq!(a.sample(1).milestone_tint, 0.0);
        assert_eq!(a.count, 1);
    }
}
#[test]
fn held_and_avoided_never_retrigger_and_resync_is_silent() {
    let mut a = ComboAnimation::default();
    a.reset(99);
    for j in [Judgment::Held, Judgment::MineAvoided] {
        a.observe(j, 0);
    }
    assert_eq!(a.count, 99);
    assert_eq!(a.sample(0), ComboVisual::REST);
    a.observe(Judgment::W1, 0);
    a.observe(Judgment::Held, 420_000_000);
    assert_eq!(a.sample(420_000_000), ComboVisual::REST);
    a.reconcile(199);
    assert_eq!(a.sample(0), ComboVisual::REST);
    a.observe(Judgment::W1, 1);
    assert_eq!(a.sample(1).milestone_tint, 1.0);
    a.reset(200);
    assert_eq!(a.sample(1), ComboVisual::REST);
}
