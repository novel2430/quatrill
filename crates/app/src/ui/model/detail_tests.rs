use super::*;
#[test]
fn duration_uses_minutes_and_seconds() {
    for (us, rate, expected) in [
        (0, 1.0, "0:00"),
        (9_000_000, 1.0, "0:09"),
        (59_600_000, 1.0, "1:00"),
        (155_000_000, 1.0, "2:35"),
        (120_000_000, 1.5, "1:20"),
        (3_605_000_000, 1.0, "60:05"),
        (-1, 1.0, "0:00"),
    ] {
        assert_eq!(duration_label(us, rate), expected);
    }
    assert_eq!(duration_label(1, 0.0), "—");
    assert_eq!(duration_label(1, f32::NAN), "—");
}
#[test]
fn responsive_detail_columns() {
    for (width, stats, choices) in [
        (160.0, 1, 1),
        (240.0, 1, 2),
        (272.0, 2, 2),
        (384.0, 2, 3),
        (552.0, 4, 4),
        (800.0, 4, 4),
    ] {
        assert_eq!(stat_columns(width, 8.0), stats);
        assert_eq!(detail_columns(width, 8.0, 112.0, 4), choices);
    }
    for width in 1..=1200 {
        let width = width as f32;
        for n in [
            stat_columns(width, 8.0),
            detail_columns(width, 8.0, 112.0, 4),
        ] {
            let cell = (width - 8.0 * (n - 1) as f32) / n as f32;
            assert!(cell > 0.0);
            assert!((cell * n as f32 + 8.0 * (n - 1) as f32 - width).abs() < 0.01);
        }
    }
}
