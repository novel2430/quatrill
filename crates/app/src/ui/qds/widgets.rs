//! QDS action buttons. The native egui response is the single input target;
//! the Navigation Controller remains the owner of logical focus and actions.
use super::{
    icons::{self, Icon},
    theme::Theme,
};
use egui_sdl3::egui::{self, Color32, FontId, Rect, Response, Ui, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Normal,
    Primary,
    Toggle(bool),
}

/// Common outer height for compact toolbars (search, transport, dropdowns).
pub use super::tokens::TOOLBAR_HEIGHT;

fn foreground(t: &Theme, kind: Kind, enabled: bool) -> Color32 {
    if !enabled {
        t.disabled
    } else {
        match kind {
            Kind::Primary => t.on_accent,
            Kind::Toggle(true) => t.accent,
            _ => t.text,
        }
    }
}

// Shared measurement for drawing and centered rows (Calibration).
fn button_size(text: Vec2, has_label: bool, padding: f32, minimum: Vec2) -> Vec2 {
    let icon = if has_label { 18.0_f32 } else { 20.0_f32 };
    let gap = if has_label { 7.0_f32 } else { 0.0_f32 };
    Vec2::new(
        minimum.x.max(icon + gap + text.x + 2.0 * padding),
        minimum.y.max(icon.max(text.y) + 8.0),
    )
}
pub fn action_width(ui: &Ui, t: &Theme, label: &str) -> f32 {
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(15.0), t.text)
        .size();
    button_size(
        text,
        true,
        ui.spacing().button_padding.x,
        Vec2::new(0.0, super::tokens::CONTROL_HEIGHT),
    )
    .x
    .max(ui.spacing().interact_size.x)
}

// One native button with explicitly allocated content. Paint in its real rect,
// not with an overlapping interactive icon/label or a separate navigation item.
fn button(
    ui: &mut Ui,
    t: &Theme,
    icon: Icon,
    label: &str,
    tooltip: &str,
    kind: Kind,
    enabled: bool,
    minimum: Vec2,
    font_size: f32,
) -> Response {
    let fg = foreground(t, kind, enabled && ui.is_enabled());
    let galley = (!label.is_empty()).then(|| {
        ui.painter()
            .layout_no_wrap(label.to_owned(), FontId::proportional(font_size), fg)
    });
    let icon_size = if label.is_empty() { 20.0_f32 } else { 18.0_f32 };
    let gap = if galley.is_some() { 7.0_f32 } else { 0.0_f32 };
    let text_width = galley.as_ref().map_or(0.0, |g| g.size().x);
    let content_width = icon_size + gap + text_width;
    let padding = if label.is_empty() {
        6.0_f32
    } else {
        ui.spacing().button_padding.x
    };
    let size = button_size(
        galley.as_ref().map_or(Vec2::ZERO, |g| g.size()),
        galley.is_some(),
        padding,
        minimum,
    );
    let mut native = egui::Button::new("")
        .corner_radius(0)
        .min_size(size)
        .selected(matches!(kind, Kind::Toggle(true)));
    if kind == Kind::Primary && enabled && ui.is_enabled() {
        native = native.fill(t.accent);
    }
    let response = ui.add_enabled(enabled, native);
    // Expose the full action even when the visible label is only a shortcut.
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            response.enabled(),
            if tooltip.is_empty() { label } else { tooltip },
        )
    });
    let p = ui.painter_at(response.rect);
    let left = response.rect.center().x - content_width * 0.5;
    icons::paint(
        &p,
        Rect::from_min_size(
            egui::pos2(left, response.rect.center().y - icon_size * 0.5),
            Vec2::splat(icon_size),
        ),
        icon,
        fg,
    );
    if let Some(g) = galley {
        let pos = egui::pos2(
            left + icon_size + gap,
            response.rect.center().y - g.size().y * 0.5,
        );
        p.galley(pos, g, fg);
    }
    if tooltip.is_empty() {
        response
    } else {
        response
            .on_hover_text(tooltip)
            .on_disabled_hover_text(tooltip)
    }
}

/// Decorative glyph: deliberately no click sense or navigation registration.
pub fn glyph(ui: &mut Ui, t: &Theme, icon: Icon) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::hover());
    icons::paint(&ui.painter_at(rect), rect, icon, t.muted);
}

pub fn icon_button(ui: &mut Ui, t: &Theme, icon: Icon, tooltip: &str, enabled: bool) -> Response {
    button(
        ui,
        t,
        icon,
        "",
        tooltip,
        Kind::Normal,
        enabled,
        Vec2::splat(TOOLBAR_HEIGHT),
        15.0,
    )
}
/// Compact action with a separate full description (e.g. a shortcut-only label).
pub fn toolbar_button(
    ui: &mut Ui,
    t: &Theme,
    icon: Icon,
    label: &str,
    tooltip: &str,
    enabled: bool,
) -> Response {
    let min_width = if label.is_empty() {
        TOOLBAR_HEIGHT
    } else {
        0.0
    };
    button(
        ui,
        t,
        icon,
        label,
        tooltip,
        Kind::Normal,
        enabled,
        Vec2::new(min_width, TOOLBAR_HEIGHT),
        15.0,
    )
}

/// Keep the native single-line editor and its response, including IME/focus.
/// TextEdit has its own frame margins, independent of native button padding.
pub fn toolbar_text_edit(ui: &mut Ui, width: f32, edit: egui::TextEdit<'_>) -> Response {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let row_height = ui.fonts_mut(|f| f.row_height(&font));
    let margin_y = ((TOOLBAR_HEIGHT - row_height) * 0.5).max(0.0).floor() as i8;
    ui.add_sized(
        [width, TOOLBAR_HEIGHT],
        edit.font(font)
            .margin(egui::Margin::symmetric(4, margin_y))
            .vertical_align(egui::Align::Center),
    )
}

pub fn action_button(ui: &mut Ui, t: &Theme, icon: Icon, label: &str, enabled: bool) -> Response {
    action_sized(ui, t, icon, label, enabled, 15.0)
}
pub fn action_sized(
    ui: &mut Ui,
    t: &Theme,
    icon: Icon,
    label: &str,
    enabled: bool,
    font_size: f32,
) -> Response {
    action_sized_tip(ui, t, icon, label, enabled, font_size, label)
}
pub fn action_sized_tip(
    ui: &mut Ui,
    t: &Theme,
    icon: Icon,
    label: &str,
    enabled: bool,
    font_size: f32,
    tooltip: &str,
) -> Response {
    button(
        ui,
        t,
        icon,
        label,
        tooltip,
        Kind::Normal,
        enabled,
        Vec2::new(0.0, super::tokens::CONTROL_HEIGHT),
        font_size,
    )
}
pub fn primary_button(
    ui: &mut Ui,
    t: &Theme,
    icon: Icon,
    label: &str,
    enabled: bool,
    size: Vec2,
) -> Response {
    button(
        ui,
        t,
        icon,
        label,
        label,
        Kind::Primary,
        enabled,
        size,
        15.0,
    )
}
pub fn toggle_button(
    ui: &mut Ui,
    t: &Theme,
    icon: Icon,
    tooltip: &str,
    selected: bool,
    enabled: bool,
) -> Response {
    button(
        ui,
        t,
        icon,
        "",
        tooltip,
        Kind::Toggle(selected),
        enabled,
        Vec2::splat(TOOLBAR_HEIGHT),
        15.0,
    )
}

/// Fixed cell in an already allocated virtualized table. Keep the old stable
/// interaction id and cell bounds; no additional layout/widget allocation.
pub fn cell_icon(
    ui: &mut Ui,
    t: &Theme,
    rect: Rect,
    id: egui::Id,
    icon: Icon,
    enabled: bool,
    tooltip: &str,
) -> Response {
    let enabled = enabled && ui.is_enabled();
    let response = ui.interact(
        rect,
        id,
        if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, tooltip));
    let p = ui.painter_at(rect);
    let face = rect.shrink(3.0);
    let fill = if enabled && response.is_pointer_button_down_on() {
        t.selected
    } else if enabled && response.hovered() {
        t.hover
    } else {
        t.surface
    };
    p.rect_filled(face, 0, fill);
    p.rect_stroke(
        face,
        0,
        egui::Stroke::new(1.0_f32, t.border),
        egui::StrokeKind::Inside,
    );
    icons::paint(
        &p,
        Rect::from_center_size(face.center(), Vec2::splat(18.0)),
        icon,
        if enabled { t.accent } else { t.disabled },
    );
    response
        .on_hover_text(tooltip)
        .on_disabled_hover_text(tooltip)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn content_and_minimum_sizes() {
        assert_eq!(
            button_size(Vec2::ZERO, false, 6.0, Vec2::splat(36.0)),
            Vec2::splat(36.0)
        );
        assert_eq!(
            button_size(
                Vec2::new(50.0, 16.0),
                true,
                12.0,
                Vec2::new(0.0, super::super::tokens::CONTROL_HEIGHT)
            ),
            Vec2::new(99.0, 32.0)
        );
        assert_eq!(
            button_size(Vec2::new(50.0, 16.0), true, 12.0, Vec2::new(300.0, 42.0)),
            Vec2::new(300.0, 42.0)
        );
        assert_eq!(
            button_size(
                Vec2::new(50.0, 40.0),
                true,
                12.0,
                Vec2::new(0.0, super::super::tokens::CONTROL_HEIGHT)
            )
            .y,
            48.0
        );
    }
    #[test]
    fn toolbar_control_heights() {
        let t = super::super::theme::builtins().remove(0);
        egui::__run_test_ui(|ui| {
            ui.spacing_mut().interact_size.y = 32.0;
            ui.spacing_mut().button_padding = Vec2::new(12.0, 7.0);
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Body, FontId::proportional(16.0));
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Button, FontId::proportional(15.0));
            let mut query = String::new();
            ui.horizontal(|ui| {
                let edit = toolbar_text_edit(ui, 160.0, egui::TextEdit::singleline(&mut query));
                let clear = icon_button(ui, &t, Icon::Close, "Clear search", true);
                let sort = toolbar_button(ui, &t, Icon::ChevronDown, "Relevance", "Sort", true);
                for r in [&edit, &clear, &sort] {
                    assert!(
                        (r.rect.height() - TOOLBAR_HEIGHT).abs() <= 1.0,
                        "toolbar height: {}",
                        r.rect.height()
                    );
                }
                assert!((edit.rect.center().y - clear.rect.center().y).abs() <= 1.0);
                assert!((sort.rect.center().y - clear.rect.center().y).abs() <= 1.0);
            });
            ui.horizontal(|ui| {
                let play = toolbar_button(ui, &t, Icon::Play, "(F3)", "Play (F3)", true);
                let seek = toolbar_button(ui, &t, Icon::SkipBack, "", "Seek back 5 seconds", true);
                let speed = ui
                    .scope(|ui| {
                        ui.spacing_mut().interact_size.y = TOOLBAR_HEIGHT;
                        ui.spacing_mut().button_padding.y = 4.0;
                        egui::ComboBox::from_id_salt("test-speed")
                            .width(82.0)
                            .selected_text("View 1.00x")
                            .show_ui(ui, |_| {})
                            .response
                    })
                    .inner;
                for r in [&play, &seek, &speed] {
                    assert!(
                        (r.rect.height() - TOOLBAR_HEIGHT).abs() <= 1.0,
                        "transport height: {}",
                        r.rect.height()
                    );
                }
                assert!((play.rect.center().y - speed.rect.center().y).abs() <= 1.0);
            });
        });
    }
    #[test]
    fn semantic_foregrounds() {
        for t in super::super::theme::builtins() {
            assert_eq!(foreground(&t, Kind::Normal, true), t.text);
            assert_eq!(foreground(&t, Kind::Primary, true), t.on_accent);
            assert_eq!(foreground(&t, Kind::Toggle(true), true), t.accent);
            for kind in [
                Kind::Normal,
                Kind::Primary,
                Kind::Toggle(true),
                Kind::Toggle(false),
            ] {
                assert_eq!(foreground(&t, kind, false), t.disabled);
            }
        }
    }
}
