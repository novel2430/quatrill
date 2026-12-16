//! Shared numeric scales, ticks and Painter primitives. No analytics dependencies.
use super::super::theme::Theme;
use egui_sdl3::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, pos2};

pub fn nice_step(raw: f64, multiples: &[f64]) -> f64 {
    if !raw.is_finite() || raw <= 0.0 {
        return 1.0;
    }
    let base = 10_f64.powf(raw.log10().floor());
    if base <= 0.0 || !base.is_finite() {
        return raw;
    }
    multiples
        .iter()
        .map(|v| v * base)
        .find(|v| *v >= raw)
        .unwrap_or(base * 10.0)
}
pub fn padded_axis(seed: (f64, f64), values: impl Iterator<Item = f64>) -> (f64, f64, f64) {
    let (mut lo, mut hi) = seed;
    for v in values.filter(|v| v.is_finite()) {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let step = nice_step((hi - lo) / 4.0, &[1.0, 2.0, 2.5, 5.0, 10.0]).max(0.1);
    ((lo / step).floor() * step, (hi / step).ceil() * step, step)
}
pub fn x_at(a: Rect, range: (f64, f64), v: f64) -> f32 {
    if range.0 == range.1 {
        a.center().x
    } else {
        a.left() + a.width() * ((v - range.0) / (range.1 - range.0)) as f32
    }
}
pub fn x_from(a: Rect, range: (f64, f64), x: f32) -> f64 {
    if range.0 == range.1 || a.width() <= 0.0 {
        range.0
    } else {
        range.0 + ((x - a.left()) / a.width()).clamp(0., 1.) as f64 * (range.1 - range.0)
    }
}
pub fn y_at(a: Rect, range: (f64, f64), v: f64) -> f32 {
    if range.0 == range.1 {
        a.center().y
    } else {
        a.bottom() - a.height() * ((v - range.0) / (range.1 - range.0)) as f32
    }
}
pub fn grid_y(
    p: &Painter,
    t: &Theme,
    a: Rect,
    range: (f64, f64),
    step: f64,
    padding: f32,
    font: f32,
    zero: bool,
    format: impl Fn(f64) -> String,
) {
    if !step.is_finite() || step <= 0.0 {
        return;
    }
    let n = ((range.1 - range.0) / step).round().clamp(0., 1024.) as usize;
    for i in 0..=n {
        let v = range.0 + i as f64 * step;
        let y = y_at(a, range, v);
        let marked = zero && v.abs() < 1e-8;
        p.line_segment(
            [pos2(a.left(), y), pos2(a.right(), y)],
            Stroke::new(
                if marked { 1.5_f32 } else { 1.0_f32 },
                if marked { t.text } else { t.border },
            ),
        );
        p.text(
            pos2(a.left() - padding, y),
            Align2::RIGHT_CENTER,
            format(v),
            FontId::proportional(font),
            t.muted,
        );
    }
}
pub fn alpha(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}
pub fn dashed(p: &Painter, a: Pos2, b: Pos2, stroke: Stroke, dash: f32, gap: f32) {
    let len = a.distance(b);
    if !len.is_finite() || len <= 0.0 || dash <= 0.0 || gap < 0.0 {
        return;
    }
    let d = (b - a) / len;
    let mut x = 0.0;
    while x < len {
        p.line_segment([a + d * x, a + d * (x + dash).min(len)], stroke);
        x += dash + gap;
    }
}
pub fn marker(p: &Painter, at: Pos2, radius: f32, c: Color32, hollow: Option<(Color32, f32)>) {
    if let Some((background, width)) = hollow {
        p.circle_filled(at, radius, background);
        p.circle_stroke(at, radius, Stroke::new(width, c));
    } else {
        p.circle_filled(at, radius, c);
    }
}
pub fn bar(p: &Painter, rect: Rect, fraction: f32, background: Color32, fill: Color32) {
    p.rect_filled(rect, 0, background);
    let width = rect.width() * fraction.clamp(0., 1.);
    if width > 0.0 {
        p.rect_filled(
            Rect::from_min_size(rect.min, egui_sdl3::egui::vec2(width, rect.height())),
            0,
            fill,
        );
    }
}
fn histogram_rect(
    area: Rect,
    index: usize,
    count: usize,
    value: u64,
    top: f64,
    gaps: (f32, f32),
) -> Option<Rect> {
    if count == 0
        || index >= count
        || value == 0
        || !top.is_finite()
        || top <= 0.0
        || area.width() <= 0.0
        || area.height() <= 0.0
    {
        return None;
    }
    let width = area.width() / count as f32;
    let left = gaps.0.clamp(0., width);
    let right = gaps.1.clamp(0., width - left);
    let x = area.left() + index as f32 * width;
    Some(Rect::from_min_max(
        pos2(x + left, y_at(area, (0., top), (value as f64).min(top))),
        pos2((x + width - right).max(x + left), area.bottom()),
    ))
}
pub fn histogram_bars(
    p: &Painter,
    area: Rect,
    bins: impl IntoIterator<Item = u64>,
    count: usize,
    top: f64,
    gaps: (f32, f32),
    color: impl Fn(usize) -> Color32,
) {
    for (i, n) in bins.into_iter().take(count).enumerate() {
        if let Some(rect) = histogram_rect(area, i, count, n, top, gaps) {
            p.rect_filled(rect, 0, color(i));
        }
    }
}
/// Connect a pair only when the caller marks the samples contiguous.
/// Step and dashed step deliberately share the same corner geometry.
#[derive(Clone, Copy)]
pub enum Connection {
    Straight,
    Step,
    DashedStep,
}
fn segments(a: Pos2, b: Pos2, style: Connection) -> ([Pos2; 2], Option<[Pos2; 2]>) {
    match style {
        Connection::Straight => ([a, b], None),
        Connection::Step | Connection::DashedStep => {
            let corner = pos2(b.x, a.y);
            ([a, corner], Some([corner, b]))
        }
    }
}
pub fn connect(p: &Painter, a: Pos2, b: Pos2, stroke: Stroke, style: Connection) {
    let (first, second) = segments(a, b, style);
    for [a, b] in std::iter::once(first).chain(second) {
        if matches!(style, Connection::DashedStep) {
            dashed(p, a, b, stroke, 5., 4.);
        } else {
            p.line_segment([a, b], stroke);
        }
    }
}
pub fn nearest<T>(
    items: impl Iterator<Item = T>,
    mouse: Pos2,
    radius: f32,
    position: impl Fn(&T) -> Pos2,
) -> Option<T> {
    items
        .min_by(|a, b| {
            position(a)
                .distance(mouse)
                .total_cmp(&position(b).distance(mouse))
        })
        .filter(|a| position(a).distance(mouse) <= radius)
}
/// Stacked horizontal distribution, using cumulative integer counts as before.
pub fn distribution(
    p: &Painter,
    rect: Rect,
    counts: &[u64],
    colors: &[Color32],
    total: u64,
    background: Color32,
) {
    p.rect_filled(rect, 0, background);
    if total == 0 {
        return;
    }
    let mut sum = 0_u64;
    for (&count, &color) in counts.iter().zip(colors) {
        let a = x_at(rect, (0., total as f64), sum as f64);
        sum = sum.saturating_add(count);
        if count > 0 {
            let b = x_at(rect, (0., total as f64), sum as f64);
            p.rect_filled(
                Rect::from_min_max(pos2(a, rect.top()), pos2(b, rect.bottom())),
                0,
                color,
            );
        }
    }
}
pub fn heat_cell(
    p: &Painter,
    rect: Rect,
    base: Color32,
    accent: Color32,
    level: f32,
    warning: Option<Color32>,
    outline: Option<Color32>,
) {
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * level.clamp(0., 1.)).round() as u8;
    let color = if level == 0.0 {
        base
    } else {
        Color32::from_rgb(
            mix(base.r(), accent.r()),
            mix(base.g(), accent.g()),
            mix(base.b(), accent.b()),
        )
    };
    p.rect_filled(rect, 0, color);
    if let Some(c) = warning {
        p.line_segment(
            [rect.left_bottom(), rect.right_top()],
            Stroke::new(1.0_f32, c),
        );
    }
    if let Some(c) = outline {
        p.rect_stroke(
            rect,
            0,
            Stroke::new(1.0_f32, c),
            egui_sdl3::egui::StrokeKind::Inside,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coordinates_round_trip_and_singleton() {
        let a = Rect::from_min_max(pos2(20., 30.), pos2(220., 130.));
        for v in [-20., 0., 25., 100.] {
            assert!((x_from(a, (-20., 100.), x_at(a, (-20., 100.), v)) - v).abs() < 0.0001);
        }
        assert_eq!(x_at(a, (4., 4.), 4.), 120.);
        assert_eq!(x_from(a, (4., 4.), 220.), 4.);
        assert_eq!(y_at(a, (-1., 1.), 0.), 80.);
    }
    #[test]
    fn connections_keep_step_corner_and_nearest_radius() {
        let a = pos2(1., 2.);
        let b = pos2(4., 8.);
        let corner = pos2(4., 2.);
        assert_eq!(segments(a, b, Connection::Straight), ([a, b], None));
        assert_eq!(
            segments(a, b, Connection::Step),
            ([a, corner], Some([corner, b]))
        );
        assert_eq!(
            segments(a, b, Connection::DashedStep),
            segments(a, b, Connection::Step)
        );
        assert_eq!(
            nearest([a, b].into_iter(), pos2(4., 7.), 2., |p| *p),
            Some(b)
        );
        assert_eq!(
            nearest([a, b].into_iter(), pos2(50., 50.), 2., |p| *p),
            None
        );
    }
    #[test]
    fn histogram_preserves_gap_and_empty_bins() {
        let a = Rect::from_min_max(pos2(10., 20.), pos2(200., 120.));
        let r = histogram_rect(a, 9, 19, 5, 10., (0., 1.)).unwrap();
        assert_eq!(r, Rect::from_min_max(pos2(100., 70.), pos2(109., 120.)));
        assert!(histogram_rect(a, 0, 19, 0, 10., (0., 1.)).is_none());
        let narrow = Rect::from_min_max(pos2(0., 0.), pos2(2., 10.));
        let r = histogram_rect(narrow, 1, 19, 1, 1., (0., 1.)).unwrap();
        assert!(r.width() >= 0. && r.right() <= narrow.right());
    }
    #[test]
    fn ticks_keep_negative_and_ignore_missing() {
        let (l, h, s) = padded_axis((90., 100.), [-275., 99., f64::NAN].into_iter());
        assert!(l <= -275. && h >= 100. && s > 0.);
        assert_eq!(nice_step(2.1, &[1., 2., 2.5, 5., 10.]), 2.5);
        assert_eq!(nice_step(2.1, &[1., 2., 5., 10.]), 5.);
    }
}
