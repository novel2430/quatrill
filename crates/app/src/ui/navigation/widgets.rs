//! Shared egui bridge. Register geometry in logical points; the page owns actions.
use super::controller::{NavFrame, NavId, NavRect, NavTarget, TargetKind};
use egui_sdl3::egui;

pub fn response_target<A>(
    id: NavId,
    kind: TargetKind,
    action: A,
    response: &egui::Response,
    enabled: bool,
) -> NavTarget<A> {
    let rect = response.rect;
    NavTarget {
        id,
        kind,
        action,
        enabled,
        rect: Some(NavRect {
            min: [rect.min.x, rect.min.y],
            max: [rect.max.x, rect.max.y],
        }),
    }
}

/// Square outline only, no layout or selection-state mutation. Paint with the
/// same clipped Ui painter as the target; offscreen targets are revealed by page.
pub fn paint_cursor(
    ui: &egui::Ui,
    frame: &NavFrame,
    id: &NavId,
    rect: egui::Rect,
    theme: &super::super::qds::theme::Theme,
) {
    if frame.is_active(id) {
        ui.painter().rect_stroke(
            rect,
            0,
            egui::Stroke::new(2.0_f32, theme.focus),
            egui::StrokeKind::Inside,
        );
    }
}
