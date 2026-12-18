//! Read-only metrics with explicit density; fixed metrics keep bounded allocations.
use super::theme::Theme;
use egui_sdl3::egui::{self, RichText, Ui, Vec2};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardDensity {
    Regular,
    Compact,
}
pub fn card(ui: &mut Ui, t: &Theme, label: &str, value: &str, tip: &str, density: CardDensity) {
    let (padding, size) = match density {
        CardDensity::Regular => (12, 25.0),
        CardDensity::Compact => (10, 23.0),
    };
    egui::Frame::NONE
        .fill(t.surface)
        .inner_margin(egui::Margin::same(padding))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width().max(0.0));
            ui.label(RichText::new(label).size(12.0).color(t.muted));
            ui.label(RichText::new(value).size(size).strong().color(t.text));
        })
        .response
        .on_hover_text(tip);
}
pub fn inline(ui: &mut egui::Ui, t: &Theme, label: &str, n: impl std::fmt::Display) {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).size(11.0).color(t.muted));
        ui.label(RichText::new(n.to_string()).size(23.0));
    });
}

/// Fixed painter metrics deliberately bypass native label layout to preserve panel bounds.
#[derive(Clone, Copy)]
pub enum FixedStyle {
    Library { value_size: f32 },
    Centered { color: egui::Color32 },
}
pub fn fixed(
    ui: &mut Ui,
    t: &Theme,
    width: f32,
    label: &str,
    value: &str,
    help: &str,
    style: FixedStyle,
) {
    let (height, label_size, value_size, label_y, value_y, align, color) = match style {
        FixedStyle::Library { value_size } => (
            52.0,
            12.0,
            value_size,
            3.0,
            20.0,
            egui::Align2::LEFT_TOP,
            t.text,
        ),
        FixedStyle::Centered { color } => {
            (66.0, 14.0, 27.0, 4.0, 25.0, egui::Align2::CENTER_TOP, color)
        }
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    let p = ui.painter_at(rect);
    let x = match style {
        FixedStyle::Library { .. } => rect.left() + 2.0,
        FixedStyle::Centered { .. } => rect.center().x,
    };
    p.text(
        egui::pos2(x, rect.top() + label_y),
        align,
        label,
        egui::FontId::proportional(label_size),
        t.muted,
    );
    p.text(
        egui::pos2(x, rect.top() + value_y),
        align,
        value,
        egui::FontId::proportional(value_size),
        color,
    );
    response.on_hover_text(format!("{label}: {value}\n{help}"));
}
/// Overview's explicitly placed cards share their painter, not the page's grid policy.
pub fn placed_card(
    ui: &mut Ui,
    t: &Theme,
    r: egui::Rect,
    id: egui::Id,
    label: &str,
    value: &str,
    tip: &str,
) {
    let res = ui.interact(r, id, egui::Sense::hover());
    let painter = ui.painter_at(r);
    painter.rect_filled(r, 0, t.surface);
    let x = r.left() + 12.0;
    let center = r.center().y;
    let label_font = 14.0;
    let value_font = 28.0;
    painter.text(
        egui::pos2(x, center - value_font * 0.65),
        egui::Align2::LEFT_BOTTOM,
        label,
        egui::FontId::proportional(label_font),
        t.muted,
    );
    let g = painter.layout_no_wrap(
        value.to_owned(),
        egui::FontId::proportional(value_font),
        t.text,
    );
    let fit = ((r.width() - 24.0).max(1.0) / g.size().x.max(1.0)).min(1.0);
    painter.text(
        egui::pos2(x, center + 4.0),
        egui::Align2::LEFT_CENTER,
        value,
        egui::FontId::proportional(value_font * fit),
        t.text,
    );
    res.on_hover_text(tip);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_metrics_keep_existing_width_and_height() {
        let t = super::super::theme::builtins().remove(0);
        egui::__run_test_ui(|ui| {
            let a = ui
                .scope(|ui| {
                    fixed(
                        ui,
                        &t,
                        110.,
                        "MSD",
                        "12345678901234567890",
                        "test",
                        FixedStyle::Library { value_size: 26. },
                    )
                })
                .response
                .rect;
            let b = ui
                .scope(|ui| {
                    fixed(
                        ui,
                        &t,
                        110.,
                        "Offset",
                        "12345678901234567890",
                        "test",
                        FixedStyle::Centered { color: t.accent },
                    )
                })
                .response
                .rect;
            assert!((a.width() - 110.).abs() <= 1.);
            assert!((b.width() - 110.).abs() <= 1.);
            assert!((a.height() - 52.).abs() <= 1.);
            assert!((b.height() - 66.).abs() <= 1.);
        });
    }
}
