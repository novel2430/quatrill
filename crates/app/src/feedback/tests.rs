use super::*;
#[test]
fn visual_reference_and_headroom() {
    assert_eq!(visual_gain(0.0), 0.0);
    assert_eq!(visual_gain(VISUAL_REFERENCE), 1.0);
    assert!((visual_gain(1.0) - 1.0 / 0.65).abs() < 1e-6);
    assert_eq!(visual_gain(2.0), visual_gain(1.0));
    assert_eq!(visual_gain(f32::NAN), 1.0);
}
#[test]
fn retrigger_is_bounded() {
    let mut f = Feedback::new(Mode::H3);
    for n in 0..10_000 {
        f.trigger(n % 4, n as i32, n as u64 * 1_000_000, Judgment::W1, false);
    }
    assert_eq!(f.bursts.iter().flatten().count(), 4);
    assert!(
        f.bursts
            .iter()
            .flatten()
            .all(|b| b.envelope(20_000_000_000) == 0.0)
    );
    f.clear();
    assert!(f.bursts.iter().all(Option::is_none));
}
#[test]
fn modes_and_chords() {
    let mut f = Feedback::new(Mode::H3);
    assert_eq!(f.trigger(0, 0, 0, Judgment::W1, false), 1.0);
    assert!(f.trigger(1, 0, 1_000_000, Judgment::W1, false) > 1.0);
    f.trigger(0, 1, 20_000_000, Judgment::W3, false);
    assert_eq!(f.bursts[0].unwrap().duration_ms, 95.0);
    assert!(!Mode::H0.visual());
    assert!(!Mode::H1.audio());
    assert!(Mode::H2.audio());
    assert!(!Mode::H2.dynamic());
}
#[test]
fn alternating_stream_shortens_tail() {
    let mut f = Feedback::new(Mode::H3);
    f.trigger(0, 0, 0, Judgment::W1, false);
    f.trigger(1, 12, 50_000_000, Judgment::W1, false);
    assert!(f.bursts[1].unwrap().duration_ms > 95.0 && f.bursts[1].unwrap().duration_ms < 185.0);
    f.trigger(2, 12, 51_000_000, Judgment::W1, false);
    assert_eq!(
        f.bursts[2].unwrap().duration_ms,
        f.bursts[1].unwrap().duration_ms
    );
    f.trigger(3, 48, 250_000_000, Judgment::W1, false);
    assert_eq!(f.bursts[3].unwrap().duration_ms, 185.0);
}
#[test]
fn chord_visual_equalizes_without_retrigger() {
    let mut f = Feedback::new(Mode::H3);
    assert_eq!(f.trigger(0, 0, 100, Judgment::W1, false), 1.0);
    for lane in 1..4 {
        f.trigger(lane, 0, 100 + lane as u64 * 1_000_000, Judgment::W1, false);
    }
    assert_eq!(f.bursts[0].unwrap().at, 100);
    for b in f.bursts.iter().flatten() {
        assert!((b.weight - 1.30).abs() < 1e-5);
    }
}
#[test]
fn envelope_and_density_are_bounded() {
    let b = Burst {
        at: 0,
        weight: 1.0,
        duration_ms: 185.0,
        mine: false,
        roll: false,
    };
    let mut prev = 1.0;
    for ms in 0..=200 {
        let v = b.envelope(ms * 1_000_000);
        assert!((0.0..=1.0).contains(&v) && v <= prev + 1e-6);
        prev = v;
    }
    assert_eq!(prev, 0.0);
    assert_eq!(density(45_000_000, 45.0, 115.0), 1.0);
    assert_eq!(density(115_000_000, 45.0, 115.0), 0.0);
    assert_eq!(density(80_000_000, 45.0, 115.0), 0.5);
}
#[test]
fn dense_hits_keep_peak_but_not_tail_or_audio_gain() {
    let mut f = Feedback::new(Mode::H3);
    assert_eq!(f.trigger(0, 0, 0, Judgment::W1, false), 1.0);
    let sparse = f.bursts[0].unwrap();
    let gain = f.trigger(1, 12, 40_000_000, Judgment::W1, false);
    let dense = f.bursts[1].unwrap();
    assert_eq!(dense.duration_ms, 95.0);
    assert!((dense.weight - 0.95).abs() < 1e-6);
    assert!((gain - 0.88).abs() < 1e-6); // original audio density multiplier
    assert_eq!(dense.envelope(dense.at + 24_000_000), 1.0);
    assert_eq!(dense.envelope(dense.at + 95_000_000), 0.0);
    assert!(sparse.envelope(95_000_000) > 0.0);
    assert_eq!(dense.receptor_envelope(dense.at + 95_000_000), 0.0);
    let mut fixed = Feedback::new(Mode::H2);
    fixed.trigger(0, 0, 0, Judgment::W1, false);
    fixed.trigger(0, 1, 40_000_000, Judgment::W1, false);
    let b = fixed.bursts[0].unwrap();
    assert_eq!(b.duration_ms, 185.0);
    assert_eq!(b.weight, 1.0);
}
#[test]
fn receptor_input_and_hit_are_independent_and_bounded() {
    assert_eq!(receptor_input(0, None), 0.0);
    assert_eq!(receptor_input(0, Some(1)), 0.0);
    assert_eq!(receptor_input(0, Some(0)), 1.0);
    assert_eq!(receptor_input(35_000_000, Some(0)), 0.25);
    assert_eq!(receptor_input(70_000_000, Some(0)), 0.0);
    for (p, h, want) in [
        (0.0, 0.0, 0.90),
        (1.0, 0.0, 1.00),
        (0.0, 1.0, 1.16),
        (1.0, 1.0, 1.16),
    ] {
        assert!((receptor_scale(p, h, 1.0) - want).abs() < 1e-6);
    }
    let b = Burst {
        at: 1,
        weight: 1.0,
        duration_ms: 185.0,
        mine: false,
        roll: false,
    };
    assert_eq!(b.receptor_envelope(0), 0.0);
    assert_eq!(b.receptor_envelope(24_000_001), 1.0);
    assert!((b.receptor_envelope(77_000_001) - 0.25).abs() < 1e-6);
    assert_eq!(b.receptor_envelope(130_000_001), 0.0);
    assert!(b.envelope(130_000_001) > 0.0);
    let roll = Burst {
        roll: true,
        weight: 0.80,
        duration_ms: 120.0,
        ..b
    };
    assert_eq!(roll.receptor_envelope(16_000_001), 1.0);
    assert_eq!(roll.receptor_envelope(80_000_001), 0.0);
    let mine = Burst {
        mine: true,
        duration_ms: 220.0,
        ..b
    };
    assert_eq!(mine.receptor_envelope(1), 0.0);
    assert_eq!(mine.envelope(1), 1.0);
    let gain = visual_gain(1.0);
    assert!(receptor_scale(1.0, 1.30 * gain, gain) <= 1.301);
}
#[test]
fn ordinary_and_special_envelopes_decay_monotonically() {
    for (duration, mine, roll) in [
        (95.0, false, false),
        (130.0, false, false),
        (185.0, false, false),
        (120.0, false, true),
        (220.0, true, false),
    ] {
        let b = Burst {
            at: 1,
            weight: 1.0,
            duration_ms: duration,
            mine,
            roll,
        };
        assert_eq!(b.envelope(0), 0.0);
        let mut previous = [1.0, 1.0];
        for ms in 0..=221 {
            let now = 1 + ms * 1_000_000;
            for (i, v) in [b.envelope(now), b.receptor_envelope(now)]
                .into_iter()
                .enumerate()
            {
                assert!((0.0..=1.0).contains(&v) && v <= previous[i] + 1e-6);
                previous[i] = v;
            }
        }
        assert_eq!(previous, [0.0, 0.0]);
    }
}
#[test]
fn mine_and_roll_distinct() {
    let mut f = Feedback::new(Mode::H2);
    f.trigger(0, 0, 0, Judgment::MineHit, false);
    assert!(f.bursts[0].unwrap().mine);
    assert_eq!(f.trigger(0, 0, 1, Judgment::W1, true), 0.6);
    assert!(f.bursts[0].unwrap().roll);
}
