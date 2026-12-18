//! Static example using the native NoteField renderer in egui's paint order.
//! egui owns layout, clipping and the representative text overlay only.
use super::super::gameplay::{Hud, Options};
use crate::render::PreviewPaint;
use egui_sdl3::egui::{self, Align2, Color32, FontId, Painter, Rect, Vec2};
use std::sync::Arc;

const MAX_WIDTH: f32 = 480.0;
pub struct Preview {
    painter: Painter,
    rect: Rect,
}
pub fn reserve(ui: &mut egui::Ui) -> Preview {
    let w = ui.available_width().clamp(0.0, MAX_WIDTH);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, w * 9.0 / 16.0), egui::Sense::hover());
    Preview {
        painter: ui.painter_at(rect),
        rect,
    }
}
impl Preview {
    pub fn paint(self, o: &Options) {
        let rect = self.rect;
        let p = self.painter;
        if rect.width() < 4.0 || rect.height() < 4.0 || !p.clip_rect().intersects(rect) {
            return;
        }
        p.add(egui::Shape::Callback(egui::epaint::PaintCallback {
            rect,
            callback: Arc::new(PreviewPaint::new(o)),
        }));
        // Only a representative HUD; no judgment/animation or song clocks.
        if rect.width() >= 180.0 {
            let fg = Color32::from_rgb(225, 235, 244);
            let muted = Color32::from_rgb(166, 181, 194);
            let text = |x, y, align, value: &str, size, color| {
                p.text(
                    egui::pos2(x, y),
                    align,
                    value,
                    FontId::proportional(size),
                    color,
                );
            };
            let h = rect.height();
            let x = rect.center().x;
            text(
                rect.left() + 6.,
                rect.top() + 5.,
                Align2::LEFT_TOP,
                "PREVIEW",
                (h * 0.042).clamp(9., 12.),
                muted,
            );
            if o.hud == Hud::Standard {
                text(
                    rect.right() - 6.,
                    rect.top() + 5.,
                    Align2::RIGHT_TOP,
                    "98.50%",
                    (h * 0.06).clamp(10., 16.),
                    fg,
                );
            }
            // Reserve a small empty band between receptors and sample notes.
            // Keep the same text order in both scroll directions.
            let first = if o.reverse { 0.64 } else { 0.30 };
            text(
                x,
                rect.top() + h * first,
                Align2::CENTER_CENTER,
                crate::ui::qds::judgment::HEAD_LABELS[0],
                (h * 0.042).clamp(8., 12.),
                Color32::from_rgb(174, 224, 245),
            );
            text(
                x,
                rect.top() + h * (first + 0.05),
                Align2::CENTER_CENTER,
                "128",
                (h * 0.06).clamp(10., 17.),
                fg,
            );
            if o.hud == Hud::Standard {
                text(
                    rect.right() - 6.,
                    rect.bottom() - 5.,
                    Align2::RIGHT_BOTTOM,
                    "On time +0.0 ms",
                    (h * 0.04).clamp(9., 11.),
                    muted,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{Style, arrow_skin};
    #[test]
    fn arrows_point_in_lane_directions() {
        assert_eq!(arrow_skin::rotate([0., -0.5], 0), [-0.5, 0.]);
        assert_eq!(arrow_skin::rotate([0., -0.5], 1), [0., 0.5]);
        assert_eq!(arrow_skin::rotate([0., -0.5], 2), [0., -0.5]);
        assert_eq!(arrow_skin::rotate([0., -0.5], 3), [0.5, 0.]);
    }
    #[test]
    fn static_preview_does_not_modify_options() {
        let mut o = Options::default();
        for (style, _) in Style::CHOICES {
            o.style = style;
            let before = o.clone();
            egui::__run_test_ui(|ui| reserve(ui).paint(&o));
            assert_eq!(o, before);
        }
    }
}
