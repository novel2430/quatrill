use super::*;
use crate::chart::Note;

fn note(row: i32, hit_us: i64, lane: u8, kind: NoteKind, judgable: bool) -> Note {
    Note {
        row,
        hit_us,
        lane,
        kind,
        judgable,
        tail_row: None,
        end_us: None,
        keysound_index: None,
    }
}
fn chart(masks: &[u8], times: &[i64]) -> CompiledChart {
    assert_eq!(masks.len(), times.len());
    let notes = masks
        .iter()
        .zip(times)
        .enumerate()
        .flat_map(|(i, (&mask, &time))| {
            (0..4u8)
                .filter(move |&lane| mask & (1 << lane) != 0)
                .map(move |lane| note(i as i32 * 12, time, lane, NoteKind::Tap, true))
        })
        .collect();
    CompiledChart::new(notes)
}
fn regular_chart(masks: &[u8]) -> CompiledChart {
    chart(
        masks,
        &(0..masks.len())
            .map(|i| i as i64 * 125_000)
            .collect::<Vec<_>>(),
    )
}
fn counts(a: &PatternAnalysis) -> [usize; 10] {
    Pattern::ALL.map(|p| a.matching_notes(p).count())
}

#[test]
fn ten_positive_fixtures_and_expected_overlap() {
    // Explicit expected note counts for all ten labels, not just the target.
    let cases: &[(&[u8], [usize; 10])] = &[
        (&[1, 4, 2, 8, 2, 1, 4], [7, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        (&[2, 2, 2, 2, 2, 2], [0, 6, 0, 0, 0, 0, 0, 0, 0, 0]),
        (&[2, 4, 2, 4, 2, 4, 2], [7, 0, 7, 0, 0, 0, 0, 0, 0, 0]),
        (&[1, 2, 4, 8, 1, 2, 4], [7, 0, 0, 7, 0, 0, 0, 0, 0, 0]),
        (&[2, 1, 2, 8, 2, 4, 2], [7, 0, 0, 0, 7, 0, 0, 0, 0, 0]),
        (&[5, 2, 8, 10, 1, 4, 9], [0, 0, 0, 0, 0, 10, 0, 0, 0, 0]),
        (&[11, 4, 5, 2, 13, 2, 8], [0, 0, 0, 0, 0, 0, 12, 0, 0, 0]),
        (&[5, 5, 9, 9, 10, 10, 6], [0, 0, 0, 0, 0, 0, 0, 14, 0, 0]),
        (&[3, 12, 3, 12, 3, 12, 3], [0, 0, 0, 0, 0, 0, 0, 0, 14, 0]),
        (&[1, 4, 2, 8, 1, 4, 2], [7, 0, 0, 0, 0, 0, 0, 0, 0, 7]),
    ];
    for (masks, expected) in cases {
        let a = analyze(&regular_chart(masks)).unwrap();
        assert_eq!(counts(&a), *expected, "masks={masks:?}");
    }
}
#[test]
fn minimum_lengths_and_near_misses() {
    for (masks, p) in [
        (&[1, 1][..], Pattern::Jack),
        (&[1, 2, 1][..], Pattern::Trill),
        (&[1, 2, 4][..], Pattern::Staircase),
        (&[1, 2, 1, 2, 1][..], Pattern::Anchor),
        (&[1, 4, 2, 8, 1][..], Pattern::SplitTrill),
        (&[3, 12, 3][..], Pattern::Jumptrill),
        (&[3, 12, 3, 12][..], Pattern::Chordjack),
        (&[3, 1, 3, 1, 3][..], Pattern::Jumpstream),
        (&[7, 1, 2, 4, 8, 1][..], Pattern::Handstream),
        (&[1, 1, 1, 1][..], Pattern::Stream),
    ] {
        assert_eq!(
            analyze(&regular_chart(masks))
                .unwrap()
                .matching_notes(p)
                .count(),
            0,
            "{p:?} {masks:?}"
        );
    }
}
#[test]
fn reverse_and_wrapped_staircase() {
    for masks in [[8, 4, 2, 1, 8], [4, 8, 1, 2, 4]] {
        assert_eq!(
            analyze(&regular_chart(&masks))
                .unwrap()
                .matching_notes(Pattern::Staircase)
                .count(),
            5
        );
    }
}
#[test]
fn anchor_extends_offbeats_but_not_across_rest() {
    let masks = [4, 1, 2, 1, 8, 1, 4];
    let a = analyze(&regular_chart(&masks)).unwrap();
    assert_eq!(a.matching_notes(Pattern::Anchor).count(), 7);
    let a = analyze(&chart(
        &masks,
        &[
            0, 900_000, 1_025_000, 1_150_000, 1_275_000, 1_400_000, 2_000_000,
        ],
    ))
    .unwrap();
    assert_eq!(a.matching_notes(Pattern::Anchor).count(), 5);
}
#[test]
fn gaps_and_local_rhythm_breaks() {
    for times in [
        [0, 125_000, 250_000, 900_000, 1_025_000, 1_150_000],
        [0, 125_000, 250_000, 500_000, 625_000, 750_000],
    ] {
        let a = analyze(&chart(&[1, 2, 1, 2, 1, 2], &times)).unwrap();
        assert_eq!(a.matching_notes(Pattern::Trill).count(), 0);
    }
    assert_eq!(
        analyze(&chart(&[1, 1, 1], &[0, 250_000, 625_000]))
            .unwrap()
            .matching_notes(Pattern::Jack)
            .count(),
        3
    );
    assert_eq!(
        analyze(&chart(&[1, 1, 1], &[0, 249_999, 624_999]))
            .unwrap()
            .matching_notes(Pattern::Jack)
            .count(),
        0
    );
    assert_eq!(
        analyze(&chart(&[1, 1, 1], &[0, 400_000, 800_000]))
            .unwrap()
            .matching_notes(Pattern::Jack)
            .count(),
        0
    );
}
#[test]
fn coincident_and_nonmonotonic_rows_do_not_join() {
    for times in [
        [0, 125_000, 125_000, 250_000],
        [0, 250_000, 125_000, 375_000],
    ] {
        let a = analyze(&chart(&[1, 2, 1, 2], &times)).unwrap();
        assert_eq!(a.rows().len(), 4);
        assert_eq!(a.matching_notes(Pattern::Trill).count(), 0);
    }
}
#[test]
fn special_notes_and_exact_sorted_indices() {
    let c = CompiledChart::new(vec![
        note(36, 375_000, 0, NoteKind::Tap, true),
        note(0, 0, 0, NoteKind::Tap, true),
        note(12, 125_000, 0, NoteKind::Hold, true),
        note(24, 250_000, 0, NoteKind::Roll, true),
        note(12, 125_000, 1, NoteKind::Mine, true),
        note(18, 187_500, 2, NoteKind::Lift, true),
        note(24, 250_000, 3, NoteKind::Fake, true),
        note(36, 375_000, 2, NoteKind::Tap, false),
        note(48, 500_000, 0, NoteKind::Mine, false),
    ]);
    let a = analyze(&c).unwrap();
    assert_eq!(a.rows().len(), 4);
    let indices: Vec<_> = a.matching_notes(Pattern::Jack).collect();
    assert_eq!(indices, vec![0, 1, 4, 6]);
    assert_eq!(
        a.special(),
        &SpecialNotes {
            holds: vec![1],
            rolls: vec![4],
            mines: vec![2],
            lifts: vec![3]
        }
    );
    for i in indices {
        assert_eq!(c.notes()[i].lane, 0);
    }
}
#[test]
fn duplicate_heads_and_invalid_lane_rejected() {
    let n = note(0, 0, 0, NoteKind::Tap, true);
    assert!(analyze(&CompiledChart::new(vec![n, n])).is_err());
    assert!(
        analyze(&CompiledChart::new(vec![note(
            0,
            0,
            4,
            NoteKind::Tap,
            true
        )]))
        .is_err()
    );
}
#[test]
fn speed_is_local_rate_scaled_and_chord_aware() {
    let a = analyze(&chart(
        &[3, 12, 3, 12, 1],
        &[0, 100_000, 200_000, 300_000, 900_000],
    ))
    .unwrap();
    for i in 0..4 {
        assert_eq!(
            a.speed_at(i, Pattern::Jumptrill, 1.0),
            Some(LocalSpeed {
                rps: 10.0,
                nps: 20.0
            })
        );
        assert_eq!(
            a.speed_at(i, Pattern::Jumptrill, 1.5),
            Some(LocalSpeed {
                rps: 15.0,
                nps: 30.0
            })
        );
    }
    for rate in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(a.speed_at(0, Pattern::Jumptrill, rate).is_none());
    }
    assert!(a.speed_at(4, Pattern::Jumptrill, 1.0).is_none());
    assert!(a.speed_at(usize::MAX, Pattern::Jumptrill, 1.0).is_none());
    let b = analyze(&chart(&[1, 1, 1], &[0, 100_000, 250_000])).unwrap();
    let s = b.speed_at(1, Pattern::Jack, 1.0).unwrap();
    assert!((s.rps - 8.0).abs() < 1e-9 && (s.nps - 8.0).abs() < 1e-9);
}
#[test]
fn mixed_chord_speed_uses_endpoint_density() {
    let a = analyze(&regular_chart(&[3, 1, 12, 2, 3, 4])).unwrap();
    assert_eq!(
        a.speed_at(0, Pattern::Jumpstream, 1.0),
        Some(LocalSpeed {
            rps: 8.0,
            nps: 12.0
        })
    );
}
#[test]
fn overlap_union_and_long_sequence() {
    let masks: Vec<_> = (0..50_000)
        .map(|i| if i % 2 == 0 { 1 } else { 4 })
        .collect();
    let c = regular_chart(&masks);
    let a = analyze(&c).unwrap();
    assert_eq!(a.matching_notes(Pattern::Stream).count(), masks.len());
    assert_eq!(
        a.matching_notes(Pattern::Trill).collect::<Vec<_>>(),
        (0..masks.len()).collect::<Vec<_>>()
    );
    assert_eq!(a.matching_notes(Pattern::Anchor).count(), 0);
    assert_eq!(a, analyze(&c).unwrap());
}
#[test]
fn empty_and_special_only_charts() {
    for c in [
        CompiledChart::new(vec![]),
        CompiledChart::new(vec![note(0, 0, 0, NoteKind::Mine, true)]),
    ] {
        let a = analyze(&c).unwrap();
        assert_eq!(counts(&a), [0; 10]);
        assert!(a.rows().is_empty());
        assert!(a.speed_at(0, Pattern::Jack, 1.0).is_none());
    }
}
#[test]
fn deterministic_random_membership_invariants() {
    let mut state = 1234567u32;
    for _ in 0..200 {
        let masks: Vec<_> = (0..100)
            .map(|_| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                ((state >> 16) % 15 + 1) as u8
            })
            .collect();
        let c = regular_chart(&masks);
        let a = analyze(&c).unwrap();
        for p in Pattern::ALL {
            let ns: Vec<_> = a.matching_notes(p).collect();
            assert!(ns.windows(2).all(|pair| pair[0] < pair[1]));
            assert!(ns.iter().all(|&i| i < c.notes().len()));
            for (i, r) in a.matching_rows(p) {
                let speed = a.speed_at(i, p, 1.0).unwrap();
                assert!(speed.rps > 0.0 && speed.nps >= speed.rps);
                assert_eq!(r.note_count() as usize, r.note_indices().count());
            }
        }
    }
}
