//! QDS responsive controls and layout. Each interactive element returns its one native
//! egui Response; callers declare logical rows and register stable NavIds.
use super::{
    icons::{self, Icon},
    theme::Theme,
};
use egui_sdl3::egui::{self, Align2, Color32, FontId, Rect, Response, Stroke, Ui, Vec2};

pub const CARD_GAP: f32 = 12.0;
const CARD_MIN: f32 = 160.0;
const CARD_MAX: f32 = 250.0;
const CARD_HEIGHT: f32 = 132.0;

/// One native selectable per option, with tight spacing and no rounded edges.
/// Use the callback to preserve navigation registration and application actions.
pub fn segmented(ui: &mut Ui, draw: impl FnOnce(&mut Ui)) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(2.0, 4.0);
        draw(ui);
    });
}
pub fn segment(ui: &mut Ui, label: &str, selected: bool) -> Response {
    ui.add(
        egui::Button::new(label)
            .selected(selected)
            .corner_radius(0)
            .min_size(Vec2::new(64.0, 32.0)),
    )
}

/// Preserve the native click target for the existing RGB editor.
pub fn color_swatch(ui: &mut Ui, t: &Theme, color: Color32, label: &str) -> Response {
    ui.add(
        egui::Button::new(" ")
            .fill(color)
            .stroke(Stroke::new(1.0_f32, t.border))
            .corner_radius(0)
            .min_size(Vec2::new(36.0, 20.0)),
    )
    .on_hover_text(format!(
        "{label} · #{:02X}{:02X}{:02X}",
        color.r(),
        color.g(),
        color.b()
    ))
}

/// Native full-width sidebar target; the label remains visible on narrow panels.
pub fn sidebar_item(ui: &mut Ui, t: &Theme, icon: Icon, label: &str, selected: bool) -> Response {
    let width = ui.available_width().max(0.0);
    let r = ui.add_sized(
        [width, 36.0],
        egui::Button::new("").selected(selected).corner_radius(0),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, r.enabled(), label));
    let p = ui.painter_at(r.rect);
    let show_icon = r.rect.width() >= 140.0;
    let left = r.rect.left() + 10.0;
    if show_icon {
        icons::paint(
            &p,
            Rect::from_center_size(egui::pos2(left + 9.0, r.rect.center().y), Vec2::splat(18.0)),
            icon,
            if selected { t.accent } else { t.muted },
        );
    }
    let x = left + if show_icon { 26.0 } else { 0.0 };
    let text_rect = Rect::from_min_max(
        egui::pos2(x, r.rect.top()),
        egui::pos2((r.rect.right() - 6.0).max(x), r.rect.bottom()),
    );
    p.with_clip_rect(text_rect).text(
        egui::pos2(x, r.rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(15.0),
        if selected { t.text } else { t.muted },
    );
    r.on_hover_text(label)
}

/// Explicit grid plan: each visual row can be registered as one NavRow.
pub fn card_grid(width: f32) -> (usize, f32) {
    let width = width.max(0.0);
    let cols = (((width + CARD_GAP) / (CARD_MIN + CARD_GAP)).floor() as usize).clamp(1, 3);
    (
        cols,
        ((width - CARD_GAP * (cols - 1) as f32) / cols as f32).clamp(0.0, CARD_MAX),
    )
}

/// A single native selection target. The miniature is painted inside its
/// bounds; candidate colors never change the current egui style or context.
/// The same card can later host a NoteSkin miniature via the callback.
pub fn selection_card(
    ui: &mut Ui,
    t: &Theme,
    width: f32,
    label: &str,
    selected: bool,
    preview: impl FnOnce(&egui::Painter, Rect),
) -> Response {
    let r = ui.add_sized(
        [width, CARD_HEIGHT],
        egui::Button::new("").selected(selected).corner_radius(0),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, r.enabled(), label));
    let p = ui.painter_at(r.rect);
    let bounds = r.rect.shrink(8.0);
    if bounds.width() > 0.0 && bounds.height() > 32.0 {
        let miniature = Rect::from_min_max(
            bounds.min,
            egui::pos2(bounds.right(), bounds.bottom() - 30.0),
        );
        preview(&p.with_clip_rect(miniature), miniature);
        let y = bounds.bottom() - 12.0;
        let right = bounds.right() - if selected { 22.0 } else { 0.0 };
        let label_rect = Rect::from_min_max(
            egui::pos2(bounds.left(), miniature.bottom()),
            egui::pos2(right.max(bounds.left()), bounds.bottom()),
        );
        p.with_clip_rect(label_rect).text(
            egui::pos2(bounds.left(), y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(15.0),
            t.text,
        );
        if selected {
            icons::paint(
                &p,
                Rect::from_center_size(egui::pos2(bounds.right() - 9.0, y), Vec2::splat(18.0)),
                Icon::Check,
                t.accent,
            );
        }
    }
    if selected {
        p.rect_stroke(
            r.rect,
            0,
            Stroke::new(1.0_f32, t.accent),
            egui::StrokeKind::Inside,
        );
    }
    r.on_hover_text(label)
}

/// Theme miniature in normalized coordinates, generated from actual semantic
/// colors (including user themes). No textures, assets, or extra widgets.
pub fn theme_preview(p: &egui::Painter, rect: Rect, t: &Theme) {
    let at = |x: f32, y: f32| {
        egui::pos2(
            rect.left() + x * rect.width(),
            rect.top() + y * rect.height(),
        )
    };
    let block = |x: f32, y: f32, w: f32, h: f32, c: Color32| {
        p.rect_filled(Rect::from_min_max(at(x, y), at(x + w, y + h)), 0, c);
    };
    block(0., 0., 1., 1., t.background);
    block(0.04, 0.08, 0.31, 0.09, t.text);
    block(0.82, 0.06, 0.12, 0.15, t.surface);
    icons::paint(
        p,
        Rect::from_min_max(at(0.85, 0.075), at(0.91, 0.195)),
        Icon::Settings,
        t.text,
    );
    block(0.04, 0.25, 0.23, 0.66, t.surface);
    block(0.06, 0.31, 0.19, 0.15, t.selected);
    for (y, c) in [(0.36, t.text), (0.55, t.muted), (0.72, t.muted)] {
        block(0.08, y, 0.13, 0.04, c);
    }
    for (y, w) in [(0.25, 0.46), (0.43, 0.36), (0.61, 0.42)] {
        block(0.31, y, 0.65, 0.15, t.surface);
        block(0.34, y + 0.035, w, 0.035, t.text);
        block(0.34, y + 0.09, w * 0.63, 0.025, t.muted);
    }
    block(0.31, 0.81, 0.65, 0.10, t.accent);
    block(0.55, 0.845, 0.17, 0.03, t.on_accent);
    p.rect_stroke(
        rect,
        0,
        Stroke::new(1.0_f32, t.border),
        egui::StrokeKind::Inside,
    );
}

/// Use a contrast-safe, square slider without changing the surrounding widget style.
pub fn slider(
    ui: &mut Ui,
    t: &Theme,
    enabled: bool,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f64,
    width: f32,
) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = width;
        let v = ui.visuals_mut();
        v.extreme_bg_color = t.muted;
        v.selection.bg_fill = t.accent;
        v.slider_trailing_fill = true;
        v.widgets.noninteractive.bg_fill = t.muted;
        v.widgets.noninteractive.weak_bg_fill = t.muted;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            w.bg_fill = t.accent;
            w.weak_bg_fill = t.accent;
            w.bg_stroke = Stroke::new(1.0_f32, t.text);
        }
        ui.add_enabled(
            enabled,
            egui::Slider::new(value, range)
                .step_by(step)
                .show_value(false),
        )
    })
    .inner
}
/// Snap inward to device pixels, leaving a two-pixel guard at the widget edge.
/// Work in pixels until both rectangles are computed, so opposite edges have
/// the same integer thickness even at fractional UI scales.
fn tile_outline_rects(rect: egui::Rect, scale: f32) -> Option<(egui::Rect, egui::Rect)> {
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let x0 = (rect.left() * scale).ceil() + 2.0;
    let y0 = (rect.top() * scale).ceil() + 2.0;
    let x1 = (rect.right() * scale).floor() - 2.0;
    let y1 = (rect.bottom() * scale).floor() - 2.0;
    let border = scale.round().max(1.0);
    if x1 - x0 <= 2.0 * border || y1 - y0 <= 2.0 * border {
        return None;
    }
    let make = |l: f32, t: f32, r: f32, b: f32| {
        egui::Rect::from_min_max(
            egui::pos2(l / scale, t / scale),
            egui::pos2(r / scale, b / scale),
        )
    };
    Some((
        make(x0, y0, x1, y1),
        make(x0 + border, y0 + border, x1 - border, y1 - border),
    ))
}
/// Two-line, square selectable tile. The complete label is also available in its tooltip.
pub fn difficulty_tile(
    ui: &mut Ui,
    t: &Theme,
    width: f32,
    selected: bool,
    label: &str,
    rating: &str,
    help: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 58.0), egui::Sense::click());
    let scale = ui.ctx().pixels_per_point();
    if let Some((outer, inner)) = tile_outline_rects(rect, scale) {
        // Opaque mesh quads bypass stroke/filled-shape feathering. Use the
        // parent clip for geometry, not an extra tight per-tile SDL scissor.
        // Keep clipping to the scroll viewport so partially hidden rows stay hidden.
        let mut mesh = egui::epaint::Mesh::default();
        let quad = |l: f32, top: f32, r: f32, b: f32| {
            egui::Rect::from_min_max(egui::pos2(l, top), egui::pos2(r, b))
        };
        mesh.add_colored_rect(
            quad(outer.left(), outer.top(), outer.right(), inner.top()),
            t.border,
        );
        mesh.add_colored_rect(
            quad(outer.left(), inner.bottom(), outer.right(), outer.bottom()),
            t.border,
        );
        mesh.add_colored_rect(
            quad(outer.left(), inner.top(), inner.left(), inner.bottom()),
            t.border,
        );
        mesh.add_colored_rect(
            quad(inner.right(), inner.top(), outer.right(), inner.bottom()),
            t.border,
        );
        let fill = if response.hovered() {
            t.hover
        } else {
            t.surface
        };
        let mark_end = if selected {
            (inner.left() + ((3.0 * scale).round().max(1.0) / scale)).min(inner.right())
        } else {
            inner.left()
        };
        if selected && mark_end > inner.left() {
            mesh.add_colored_rect(
                quad(inner.left(), inner.top(), mark_end, inner.bottom()),
                t.focus,
            );
        }
        if mark_end < inner.right() {
            mesh.add_colored_rect(
                quad(mark_end, inner.top(), inner.right(), inner.bottom()),
                fill,
            );
        }
        ui.painter().add(egui::Shape::mesh(mesh));
    }
    let p = ui.painter_at(rect);
    let left = rect.left() + 10.0;
    let text = p.with_clip_rect(egui::Rect::from_min_max(
        egui::pos2(left, rect.top()),
        egui::pos2((rect.right() - 8.0).max(left), rect.bottom()),
    ));
    text.text(
        egui::pos2(left, rect.top() + 7.0),
        egui::Align2::LEFT_TOP,
        label,
        egui::FontId::proportional(13.0),
        t.muted,
    );
    text.text(
        egui::pos2(left, rect.top() + 25.0),
        egui::Align2::LEFT_TOP,
        rating,
        egui::FontId::proportional(20.0),
        t.text,
    );
    response.on_hover_text(format!("{label}\nMSD {rating}\n{help}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tile_edges_are_pixel_aligned_and_inside_allocation() {
        for scale in [0.75_f32, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            for offset in 0..16 {
                for width in 100..=680 {
                    let x = 13.0 + offset as f32 / 16.0;
                    let rect = egui::Rect::from_min_size(
                        egui::pos2(x, x + 0.37),
                        Vec2::new(width as f32 / 1.7, 58.0),
                    );
                    let (outer, inner) = tile_outline_rects(rect, scale).unwrap();
                    let eps = 0.002;
                    let border = scale.round().max(1.0);
                    for v in [
                        outer.left(),
                        outer.top(),
                        outer.right(),
                        outer.bottom(),
                        inner.left(),
                        inner.top(),
                        inner.right(),
                        inner.bottom(),
                    ] {
                        let px = v * scale;
                        assert!((px - px.round()).abs() < eps);
                    }
                    for d in [
                        outer.left() - rect.left(),
                        outer.top() - rect.top(),
                        rect.right() - outer.right(),
                        rect.bottom() - outer.bottom(),
                    ] {
                        assert!(d * scale >= 2.0 - eps);
                    }
                    for d in [
                        inner.left() - outer.left(),
                        inner.top() - outer.top(),
                        outer.right() - inner.right(),
                        outer.bottom() - inner.bottom(),
                    ] {
                        assert!((d * scale - border).abs() < eps);
                    }
                }
            }
        }
        assert!(
            tile_outline_rects(
                egui::Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::splat(2.0)),
                1.0
            )
            .is_none()
        );
    }

    #[test]
    fn responsive_card_grid() {
        for width in [0., 90., 160., 300., 332., 500., 504., 640., 1280.] {
            let (cols, w) = card_grid(width);
            assert!((1..=3).contains(&cols));
            assert!((0.0..=CARD_MAX).contains(&w));
            assert!(w * cols as f32 + CARD_GAP * (cols - 1) as f32 <= width + 0.01);
        }
        assert_eq!(card_grid(331.).0, 1);
        assert_eq!(card_grid(332.).0, 2);
        assert_eq!(card_grid(504.).0, 3);
    }
    #[test]
    fn selection_cards_have_one_aligned_native_response() {
        let t = super::super::theme::builtins().remove(0);
        egui::__run_test_ui(|ui| {
            ui.horizontal(|ui| {
                let a = selection_card(ui, &t, 160., "Fog", true, |p, r| theme_preview(p, r, &t));
                let b = selection_card(
                    ui,
                    &t,
                    160.,
                    "Custom theme with a long name",
                    false,
                    |p, r| theme_preview(p, r, &t),
                );
                assert_ne!(a.id, b.id);
                assert!(!a.rect.intersects(b.rect));
                assert!((a.rect.height() - CARD_HEIGHT).abs() <= 1.0);
                assert!((a.rect.top() - b.rect.top()).abs() <= 1.0);
            });
        });
    }
    #[test]
    fn reusable_controls_keep_distinct_responses() {
        let t = super::super::theme::builtins().remove(0);
        egui::__run_test_ui(|ui| {
            let side = sidebar_item(ui, &t, Icon::Palette, "Appearance", true);
            assert!(side.enabled());
            segmented(ui, |ui| {
                let a = segment(ui, "C-Mod", true);
                let b = segment(ui, "X-Mod", false);
                assert_ne!(a.id, b.id);
                assert!(!a.rect.intersects(b.rect));
            });
            let swatch = super::super::layout::row(ui, &t, "Color", "Edit RGB", |ui| {
                color_swatch(ui, &t, t.accent, "Color")
            });
            assert!(swatch.enabled());
            assert_ne!(swatch.id, side.id);
        });
    }
}
