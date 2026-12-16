use super::*;
use crate::ui::gameplay::Options;
#[test]
fn full_window_geometry_matches_previous_renderer() {
    for (w, h) in [(1200.0, 760.0), (1920.0, 1080.0), (640.0, 480.0)] {
        for production in [true, false] {
            for reverse in [true, false] {
                let s = Settings {
                    production,
                    reverse,
                    width: 0.42,
                    ..Settings::default()
                };
                let g = FieldGeometry::new(
                    FieldBounds {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                    },
                    &s,
                );
                let field = (w * s.width).min(w * 0.55);
                let lane = field / 4.0;
                assert_eq!(
                    g.left,
                    w * (if production { 0.50 } else { 0.70 }) - field / 2.0
                );
                assert_eq!(g.lane_w, lane);
                assert_eq!(g.top, h * if production { 0.12 } else { 0.045 });
                assert_eq!(g.bottom, h * if production { 0.88 } else { 0.955 });
                assert_eq!(
                    g.receptor,
                    if reverse {
                        h * if production { 0.78 } else { 0.82 }
                    } else {
                        h * if production { 0.22 } else { 0.18 }
                    }
                );
                assert_eq!(
                    g.size,
                    if production {
                        (lane * 0.68).min(h * 0.15)
                    } else {
                        lane * 0.68
                    }
                );
                assert_eq!(g.px_scale, h / 720.0);
            }
        }
    }
}
#[test]
fn production_width_and_reverse_geometry() {
    let b = FieldBounds {
        x: 11.0,
        y: 23.0,
        w: 480.0,
        h: 270.0,
    };
    for w in [0.25, 0.30, 0.55] {
        let mut o = Options {
            width: w,
            ..Default::default()
        };
        let a = FieldGeometry::new(b, &PreviewPaint::new(&o).settings);
        assert!((a.lane_w * 4.0 - b.w * w).abs() < 0.001);
        assert!((a.left + a.lane_w * 2.0 - b.x - b.w * 0.5).abs() < 0.001);
        o.reverse = true;
        let rev = FieldGeometry::new(b, &PreviewPaint::new(&o).settings);
        assert!((a.receptor + rev.receptor - 2.0 * b.y - b.h).abs() < 0.001);
        assert_eq!(
            (a.left, a.top, a.bottom, a.size),
            (rev.left, rev.top, rev.bottom, rev.size)
        );
        for n in preview_sample().0.chart.notes() {
            let until = n.hit_us as f64 / 1e6 - PREVIEW_SECONDS;
            let y = note_y(a.receptor, until, PREVIEW_SPEED * a.px_scale, false);
            let ry = note_y(rev.receptor, until, PREVIEW_SPEED * rev.px_scale, true);
            assert!(y >= a.top + a.size * 0.5 && y <= a.bottom - a.size * 0.5);
            assert!(ry >= rev.top + rev.size * 0.5 && ry <= rev.bottom - rev.size * 0.5);
            assert!((y + ry - 2.0 * b.y - b.h).abs() < 0.001);
        }
    }
}
#[test]
fn palettes_use_real_lane_and_beat_indices() {
    let notes = preview_sample().0.chart.notes();
    for i in 0..5 {
        assert!(
            notes
                .iter()
                .any(|n| matches!(n.kind, NoteKind::Tap | NoteKind::Hold)
                    && beat_color_index(n.row) == i)
        );
    }
    for lane in 0..4 {
        assert!(notes.iter().any(|n| n.lane == lane));
    }
    for kind in [
        NoteKind::Tap,
        NoteKind::Hold,
        NoteKind::Roll,
        NoteKind::Mine,
        NoteKind::Lift,
    ] {
        assert!(notes.iter().any(|n| n.kind == kind));
    }
    for n in notes {
        assert_eq!(
            n.end_us.is_some(),
            matches!(n.kind, NoteKind::Hold | NoteKind::Roll)
        );
    }
}
#[test]
fn preview_payload_preserves_appearance_and_fixes_sample_transport() {
    let mut o = Options {
        xmod: true,
        speed: 900.0,
        reverse: true,
        lane_colors: [[1, 2, 3]; 4],
        beat_colors: [[4, 5, 6]; 5],
        coloring: Coloring::Beat,
        ..Default::default()
    };
    for (style, _) in Style::CHOICES {
        o.style = style;
        let p = PreviewPaint::new(&o);
        assert_eq!(p.settings.style, style);
        assert_eq!(p.settings.coloring, o.coloring);
        assert_eq!(p.settings.lane_colors, o.lane_colors);
        assert_eq!(p.settings.beat_colors, o.beat_colors);
        assert!(p.settings.production && p.settings.reverse && !p.settings.xmod);
        assert_eq!(p.settings.speed, PREVIEW_SPEED);
    }
}
