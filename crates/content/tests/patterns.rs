use quatrill_content::Simfile;
use quatrill_core::patterns::{LocalSpeed, Pattern, analyze};
use std::path::Path;

#[test]
fn compiled_sm_preserves_pattern_indices_and_rate() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/patterns-v1.sm");
    let c = Simfile::open(&file).unwrap().compile(0).unwrap();
    let a = analyze(&c.chart).unwrap();
    assert_eq!(a.rows().len(), 12);
    assert_eq!(
        a.matching_notes(Pattern::Jack).collect::<Vec<_>>(),
        (0..6).collect::<Vec<_>>()
    );
    assert_eq!(
        a.matching_notes(Pattern::Jumptrill).collect::<Vec<_>>(),
        (6..18).collect::<Vec<_>>()
    );
    assert_eq!(a.matching_notes(Pattern::Chordjack).count(), 0);
    assert_eq!(
        a.speed_at(6, Pattern::Jumptrill, 1.5),
        Some(LocalSpeed {
            rps: 12.0,
            nps: 24.0
        })
    );
    for (i, r) in a.matching_rows(Pattern::Jumptrill) {
        assert_eq!(r.note_count(), 2);
        for id in r.note_indices() {
            let n = c.chart.notes()[id];
            assert_eq!(n.row, r.row);
            assert_eq!(n.hit_us, r.hit_us);
        }
        assert_eq!(
            a.speed_at(i, Pattern::Jumptrill, 1.0),
            Some(LocalSpeed {
                rps: 8.0,
                nps: 16.0
            })
        );
    }
}
