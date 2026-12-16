//! Read-only score progression, using the same filtered summaries as the table.
use crate::scores::HistoryRecord;
use crate::ui::qds::{charts, theme::Theme};
use egui_sdl3::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2};
use std::collections::BTreeMap;

const MIN_HEIGHT: f32 = 168.0;
const MIN_WIDTH: f32 = 300.0;
const MIN_LIST_HEIGHT: f32 = 108.0;
const GAP: f32 = 12.0;
const TARGET_FRACTION: f32 = 0.40;
const MAX_FRACTION: f32 = 0.45;

/// Reserve 40% of the space below the table header, including the gap.
/// In a very small window, prioritize a usable table over a clipped chart.
pub(super) fn reserved_height(width: f32, height: f32, count: usize) -> f32 {
    if count < 2
        || width < MIN_WIDTH
        || height < MIN_HEIGHT + GAP + MIN_LIST_HEIGHT
        || height * MAX_FRACTION < MIN_HEIGHT + GAP
    {
        return 0.0;
    }
    (height * TARGET_FRACTION)
        .max(MIN_HEIGHT + GAP)
        .min(height - MIN_LIST_HEIGHT)
}

struct Point<'a> {
    attempt: usize,
    record: &'a HistoryRecord,
}
type Series<'a> = BTreeMap<(i64, &'a str), Vec<Point<'a>>>;

fn series<'a>(records: &[&'a HistoryRecord]) -> Series<'a> {
    let mut ordered: Vec<_> = records.iter().copied().collect();
    ordered.sort_by_key(|r| (r.played_at, r.id));
    let mut groups = BTreeMap::new();
    for (i, record) in ordered.into_iter().enumerate() {
        if record.accuracy.is_finite() {
            groups
                .entry((record.rate_key, record.engine_version.as_str()))
                .or_insert_with(Vec::new)
                .push(Point {
                    attempt: i + 1,
                    record,
                });
        }
    }
    groups
}

#[derive(Debug)]
struct Axis {
    low: f64,
    high: f64,
    step: f64,
}
fn axis(values: impl Iterator<Item = f64>) -> Option<Axis> {
    let (low, high) = values
        .filter(|v| v.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
            (lo.min(v), hi.max(v))
        });
    if !low.is_finite() || !high.is_finite() || !(high - low).is_finite() {
        return None;
    }
    // At least five percentage points, even for identical or near-perfect scores.
    let pad = ((high - low) * 0.08).max((5.0 - (high - low)) * 0.5);
    let mut lo = low - pad;
    let mut hi = high + pad;
    if high <= 100.0 && hi > 100.0 {
        lo -= hi - 100.0;
        hi = 100.0;
    }
    let step = charts::nice_step((hi - lo) / 4.0, &[1., 2., 2.5, 5., 10.]);
    Some(Axis {
        low: (lo / step).floor() * step,
        high: (hi / step).ceil() * step,
        step,
    })
}

fn color(t: &Theme, index: usize) -> Color32 {
    [t.accent, t.warning, t.focus, t.success, t.danger, t.text][index % 6]
}

/// Returns the actual record selected with the mouse; keyboard navigation remains
/// in the existing virtual history table (both routes open the same result).
pub(super) fn draw<'a>(
    ui: &mut egui::Ui,
    t: &Theme,
    records: &[&'a HistoryRecord],
    best: Option<&HistoryRecord>,
    reserved: f32,
) -> Option<&'a HistoryRecord> {
    if reserved <= 0.0 {
        return None;
    }
    let groups = series(records);
    let axis = axis(groups.values().flatten().map(|p| p.record.accuracy))?;
    ui.add_space(GAP);
    let (area, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), reserved - GAP),
        egui::Sense::click(),
    );
    let p = ui.painter_at(area);
    let small = FontId::proportional(12.0);
    p.line_segment(
        [area.left_top(), area.right_top()],
        Stroke::new(1.0_f32, t.border),
    );
    p.text(
        area.left_top() + Vec2::new(0.0, 10.0),
        Align2::LEFT_TOP,
        "Score Progression",
        FontId::proportional(16.0),
        t.text,
    );
    if groups.len() == 1 {
        if let Some(points) = groups.values().next().filter(|v| v.len() >= 2) {
            let delta = points.last().unwrap().record.accuracy - points[0].record.accuracy;
            p.text(
                area.right_top() + Vec2::new(0.0, 11.0),
                Align2::RIGHT_TOP,
                format!("{delta:+.2} pp"),
                small.clone(),
                if delta > 0.0 {
                    t.success
                } else if delta < 0.0 {
                    t.danger
                } else {
                    t.muted
                },
            );
        }
    } else {
        p.text(
            area.right_top() + Vec2::new(0.0, 12.0),
            Align2::RIGHT_TOP,
            format!("{} series", groups.len()),
            small.clone(),
            t.muted,
        );
    }
    // Leave room above the top tick and below the attempt numbers; no footer.
    let plot = Rect::from_min_max(
        area.min + Vec2::new(64.0, 44.0),
        area.max - Vec2::new(12.0, 26.0),
    );
    let x_at = |attempt: usize| {
        charts::x_at(
            plot,
            (0., (records.len() - 1).max(1) as f64),
            attempt.saturating_sub(1) as f64,
        )
    };
    let y_at = |v: f64| charts::y_at(plot, (axis.low, axis.high), v);
    // Tick spacing follows the actual range; do not clamp legitimate negative Wife3 scores.
    charts::grid_y(
        &p,
        t,
        plot,
        (axis.low, axis.high),
        axis.step,
        7.,
        12.,
        false,
        |v| {
            if axis.step.fract() == 0.0 {
                format!("{v:.0}%")
            } else {
                format!("{v:.1}%")
            }
        },
    );
    if let Some(b) = best.filter(|b| b.accuracy.is_finite()) {
        let y = y_at(b.accuracy);
        charts::dashed(
            &p,
            egui::pos2(plot.left(), y),
            egui::pos2(plot.right(), y),
            Stroke::new(1.0_f32, t.muted),
            4.,
            4.,
        );
    }
    let mut hovered: Option<(&Point<'_>, Pos2, f32)> = None;
    let pointer = response.hover_pos();
    for (i, points) in groups.values().enumerate() {
        let c = color(t, i);
        let positions: Vec<_> = points
            .iter()
            .map(|v| egui::pos2(x_at(v.attempt), y_at(v.record.accuracy)))
            .collect();
        if positions.len() >= 2 {
            p.add(egui::Shape::line(
                positions.clone(),
                Stroke::new(1.8_f32, c),
            ));
        }
        for (v, pos) in points.iter().zip(positions) {
            p.circle_filled(pos, if v.attempt == records.len() { 3.8 } else { 2.6 }, c);
            if let Some(mouse) = pointer {
                let dist = pos.distance(mouse);
                if dist <= 10.0 && hovered.as_ref().is_none_or(|(_, _, d)| dist < *d) {
                    hovered = Some((v, pos, dist));
                }
            }
        }
    }
    let mut labels = vec![1, records.len()];
    if records.len() >= 5 {
        labels.insert(1, (records.len() + 1) / 2);
    }
    for attempt in labels {
        p.text(
            egui::pos2(x_at(attempt), plot.bottom() + 5.0),
            Align2::CENTER_TOP,
            attempt.to_string(),
            small.clone(),
            t.muted,
        );
    }
    if let Some((v, pos, _)) = hovered {
        p.line_segment(
            [
                egui::pos2(pos.x, plot.top()),
                egui::pos2(pos.x, plot.bottom()),
            ],
            Stroke::new(1.0_f32, t.muted),
        );
        p.circle_filled(pos, 4.5, t.text);
        let clicked = response.clicked();
        response.on_hover_text(format!(
            "Attempt {} · {:.2}x\n{:.2}% · {} · {} combo\n{}\nEngine: {}\nClick to open results",
            v.attempt,
            v.record.rate,
            v.record.accuracy,
            v.record.grade,
            v.record.combo,
            v.record.date,
            v.record.engine_version
        ));
        if clicked {
            return Some(v.record);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record(id: i64, time: i64, rate: i64, engine: &str, accuracy: f64) -> HistoryRecord {
        HistoryRecord {
            id,
            chart_id: "a".into(),
            rate_key: rate,
            rate: rate as f64 / 1000.0,
            played_at: time,
            date: "test".into(),
            engine_version: engine.into(),
            title: "Song".into(),
            artist: "Artist".into(),
            difficulty: "Hard".into(),
            accuracy,
            grade: "A".into(),
            combo: 10,
            msd: None,
        }
    }
    #[test]
    fn layout_reserves_forty_percent_and_hides_single_attempt() {
        assert_eq!(reserved_height(800.0, 600.0, 0), 0.0);
        assert_eq!(reserved_height(800.0, 600.0, 1), 0.0);
        assert_eq!(reserved_height(800.0, 600.0, 2), 240.0);
        assert_eq!(reserved_height(800.0, 400.0, 2), 180.0);
        assert_eq!(reserved_height(800.0, 399.0, 2), 0.0);
        assert_eq!(reserved_height(800.0, 300.0, 2), 0.0);
        assert_eq!(reserved_height(299.0, 600.0, 2), 0.0);
        assert_eq!(reserved_height(800.0, 275.0, 2), 0.0);
    }
    #[test]
    fn range_preserves_negative_scores_and_near_perfect_changes() {
        for values in [
            vec![95.1, 98.2],
            vec![100.0, 100.0],
            vec![-20.0, 95.0],
            vec![-3.5, -3.5],
        ] {
            let a = axis(values.iter().copied()).unwrap();
            assert!(a.high - a.low >= 5.0);
            assert!(values.iter().all(|v| *v >= a.low && *v <= a.high));
            assert!((a.high - a.low) / a.step <= 8.0);
        }
        assert!(axis([f64::NAN].into_iter()).is_none());
    }
    #[test]
    fn rate_and_engine_are_separate_and_attempts_chronological() {
        let a = record(1, 5, 1000, "v1", 90.0);
        let b = record(2, 5, 1000, "v2", 95.0);
        let c = record(3, 6, 1100, "v1", 91.0);
        let d = record(4, 7, 1000, "v1", 92.0);
        let s = series(&[&d, &c, &b, &a]);
        assert_eq!(s.len(), 3);
        assert_eq!(
            s[&(1000, "v1")]
                .iter()
                .map(|p| p.attempt)
                .collect::<Vec<_>>(),
            vec![1, 4]
        );
        assert_eq!(s[&(1000, "v2")][0].attempt, 2);
        assert_eq!(s[&(1100, "v1")][0].attempt, 3);
    }
}
