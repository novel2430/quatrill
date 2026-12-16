//! Theme-aware chart components and coordinate primitives. Data and interaction policy stay with the caller.
use crate::ui::qds::theme::Theme;
use egui_sdl3::egui::{
    self, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2,
};
mod plot;
pub mod radar;
pub use plot::*;
pub fn rating_value(v: Option<f32>) -> String {
    v.map_or("—".into(), |v| format!("{v:.2}"))
}

pub fn heading(ui: &mut Ui, t: &Theme, label: &str) {
    ui.add_space(12.0);
    ui.label(RichText::new(label).size(18.0).strong().color(t.text));
    ui.add_space(5.0);
}
pub fn note(ui: &mut Ui, t: &Theme, label: impl Into<String>) {
    ui.label(RichText::new(label.into()).size(12.0).color(t.muted));
}
pub fn legend(ui: &mut Ui, t: &Theme, items: &[(&str, Color32)]) {
    ui.horizontal_wrapped(|ui| {
        for &(label, color) in items {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().rect_filled(r, 0, color);
            note(ui, t, label);
            ui.add_space(10.0);
        }
    });
}

// A single non-wrapping legend row for the Overview's measured chart body.
pub fn inline_legend_height(ui: &Ui, t: &Theme, items: &[(&str, Color32)]) -> f32 {
    items
        .iter()
        .map(|(label, _)| {
            ui.painter()
                .layout_no_wrap((*label).into(), FontId::proportional(12.0), t.muted)
                .size()
                .y
        })
        .fold(10.0, f32::max)
}
pub fn inline_legend(ui: &mut Ui, t: &Theme, items: &[(&str, Color32)], height: f32) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width().max(1.0), height),
        Sense::hover(),
    );
    let p = ui.painter_at(rect);
    let mut x = rect.left();
    let y = rect.center().y;
    for &(label, color) in items {
        p.rect_filled(
            Rect::from_center_size(pos2(x + 5.0, y), Vec2::splat(10.0)),
            0,
            color,
        );
        x += 16.0;
        let galley = p.layout_no_wrap(label.into(), FontId::proportional(12.0), t.muted);
        let size = galley.size();
        p.galley(pos2(x, y - size.y * 0.5), galley, t.muted);
        x += size.x + 18.0;
    }
}

pub struct Bar {
    pub label: String,
    pub values: [f64; 2],
    pub tip: String,
}
fn axis_top(max: f64) -> f64 {
    if !max.is_finite() || max <= 0.0 {
        return 1.0;
    }
    4.0 * nice_step(max / 4.0, &[1.0, 2.0, 5.0, 10.0])
}
pub fn bars(
    ui: &mut Ui,
    t: &Theme,
    data: &[Bar],
    colors: [Color32; 2],
    format: impl Fn(f64) -> String,
) {
    if data.is_empty() {
        note(ui, t, "No data for this range.");
        return;
    }
    bars_with_height(ui, t, data, colors, 190.0, format);
}
pub fn bars_with_height(
    ui: &mut Ui,
    t: &Theme,
    data: &[Bar],
    colors: [Color32; 2],
    height: f32,
    format: impl Fn(f64) -> String,
) {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width().max(1.0), height),
        Sense::hover(),
    );
    if data.is_empty() {
        ui.painter_at(rect).text(
            rect.center(),
            Align2::CENTER_CENTER,
            "No data for this range.",
            FontId::proportional(12.0),
            t.muted,
        );
        return;
    }
    if rect.width() < 100.0 {
        return;
    }
    let p = ui.painter_at(rect);
    let plot = Rect::from_min_max(
        rect.min + egui::vec2(53.0, 7.0),
        rect.max - egui::vec2(5.0, 32.0),
    );
    let top = axis_top(
        data.iter()
            .map(|b| b.values.iter().sum::<f64>())
            .fold(0.0, f64::max),
    );
    grid_y(&p, t, plot, (0.0, top), top / 4.0, 5.0, 10.0, false, format);
    let dx = plot.width() / data.len() as f32;
    let bw = (dx * 0.68).min(44.0);
    let label_stride = (45.0 / dx).ceil().max(1.0) as usize;
    let mut hovered = None;
    for (i, b) in data.iter().enumerate() {
        let x = plot.left() + dx * (i as f32 + 0.5);
        let mut y = plot.bottom();
        for (j, &v) in b.values.iter().enumerate() {
            let h = (v / top).clamp(0.0, 1.0) as f32 * plot.height();
            if h > 0.0 {
                p.rect_filled(
                    Rect::from_min_max(pos2(x - bw / 2.0, y - h), pos2(x + bw / 2.0, y)),
                    0,
                    colors[j],
                );
            }
            y -= h;
        }
        if i % label_stride == 0 {
            p.text(
                pos2(x, plot.bottom() + 7.0),
                Align2::CENTER_TOP,
                &b.label,
                FontId::proportional(10.0),
                t.muted,
            );
        }
        if response
            .hover_pos()
            .is_some_and(|v| plot.contains(v) && (v.x - x).abs() <= dx / 2.0)
        {
            hovered = Some(&b.tip);
            p.line_segment(
                [pos2(x, plot.top()), pos2(x, plot.bottom())],
                Stroke::new(1.0_f32, t.focus),
            );
        }
    }
    if let Some(s) = hovered {
        response.on_hover_text(s);
    }
}
pub fn donut(ui: &mut Ui, t: &Theme, values: &[u64], colors: &[Color32], total: u64) {
    let size = ui.available_width().clamp(1.0, 160.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter_at(rect);
    let center = rect.center();
    let outer = size * 0.43;
    let inner = outer * 0.72;
    if total == 0 {
        p.circle_stroke(
            center,
            (outer + inner) * 0.5,
            Stroke::new(outer - inner, t.border),
        );
    } else {
        let mut start = -std::f32::consts::FRAC_PI_2;
        let mut tip = None;
        for (i, &v) in values.iter().enumerate() {
            if v == 0 {
                continue;
            }
            let angle = std::f32::consts::TAU * (v as f64 / total as f64) as f32;
            let n = (angle * outer / 3.0).ceil().max(1.0) as usize;
            for j in 0..n {
                let a = start + angle * j as f32 / n as f32;
                let b = start + angle * (j + 1) as f32 / n as f32;
                let unit = |x: f32| egui::vec2(x.cos(), x.sin());
                p.add(egui::Shape::convex_polygon(
                    vec![
                        center + unit(a) * inner,
                        center + unit(a) * outer,
                        center + unit(b) * outer,
                        center + unit(b) * inner,
                    ],
                    colors[i],
                    Stroke::NONE,
                ));
            }
            if let Some(pos) = response.hover_pos() {
                let d = pos - center;
                let a = (d.y.atan2(d.x) - start).rem_euclid(std::f32::consts::TAU);
                if d.length() >= inner && d.length() <= outer && a < angle {
                    tip = Some(format!(
                        "{v} attempts · {:.1}%",
                        v as f64 / total as f64 * 100.0
                    ));
                }
            }
            start += angle;
        }
        if let Some(tip) = tip {
            response.on_hover_text(tip);
        }
    }
    p.text(
        center,
        Align2::CENTER_CENTER,
        total.to_string(),
        FontId::proportional(22.0),
        t.text,
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn axis_contains_data() {
        for v in [0.0, 0.1, 1.0, 5.0, 10.0, 99.0, 10000.0] {
            assert!(axis_top(v) >= v && axis_top(v) > 0.0);
        }
    }
}
