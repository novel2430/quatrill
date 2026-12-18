//! Compact shared headings. Page-specific layout stays with its owner.
use super::theme::Theme;
use egui_sdl3::egui::{self, Align, RichText, Ui, Vec2};
pub const ROW_GAP: f32 = 12.0;
const STACK_AT: f32 = 480.0;
pub fn section(ui: &mut Ui, t: &Theme, label: &str) {
    ui.label(RichText::new(label).size(11.0).strong().color(t.muted));
}

/// Section heading with an optional explanation. No extra card/frame.
pub fn described_section(ui: &mut Ui, t: &Theme, title: &str, description: &str) {
    ui.label(RichText::new(title).size(13.0).strong().color(t.muted));
    if !description.is_empty() {
        ui.label(RichText::new(description).size(13.0).color(t.muted));
    }
    ui.add_space(6.0);
}

pub fn row_label(ui: &mut Ui, t: &Theme, label: &str, description: &str) {
    ui.label(RichText::new(label).size(16.0).strong().color(t.text));
    if !description.is_empty() {
        ui.label(RichText::new(description).size(13.0).color(t.muted));
    }
}

/// Label and controls share a row on wide panels; narrow panels stack them.
/// The caller owns registration so a multi-control row stays one logical row.
pub fn row<R>(
    ui: &mut Ui,
    t: &Theme,
    label: &str,
    description: &str,
    draw: impl FnOnce(&mut Ui) -> R,
) -> R {
    let width = ui.available_width().max(0.0);
    let result = if width >= STACK_AT {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = ROW_GAP;
            let label_width = (width * 0.40).min(300.0);
            ui.allocate_ui_with_layout(
                Vec2::new(label_width, 0.0),
                egui::Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(label_width);
                    row_label(ui, t, label, description);
                },
            );
            let controls_width = (width - label_width - ROW_GAP).max(0.0);
            ui.allocate_ui_with_layout(
                Vec2::new(controls_width, 0.0),
                egui::Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(controls_width);
                    draw(ui)
                },
            )
            .inner
        })
        .inner
    } else {
        row_label(ui, t, label, description);
        draw(ui)
    };
    ui.add_space(ROW_GAP);
    result
}

pub fn centered(ui: &mut Ui, width: f32, draw: impl FnOnce(&mut Ui)) {
    let offset = ((ui.available_width() - width) * 0.5).max(0.0);
    ui.horizontal_top(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(offset);
        ui.allocate_ui_with_layout(
            Vec2::new(width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.x = spacing;
                ui.set_width(width);
                draw(ui);
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wide_setting_rows_share_control_column() {
        let t = super::super::theme::builtins().remove(0);
        egui::__run_test_ui(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(640.0, 0.0),
                egui::Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(640.0);
                    let a = row(ui, &t, "Volume", "", |ui| ui.button("Edit"));
                    let b = row(
                        ui,
                        &t,
                        "Background brightness",
                        "Zero disables background media.",
                        |ui| ui.button("Edit"),
                    );
                    assert!((a.rect.left() - b.rect.left()).abs() <= 1.0);
                },
            );
        });
    }
}
