//! Presentation-only bottom chrome. No activity, focus or input ownership.
use super::{header, theme::Theme};
use egui_sdl3::egui::{self, Color32, FontId, Pos2, Rect, Stroke, Ui};

pub const HEIGHT: f32 = 32.0;
pub const TOAST_CLEARANCE: f32 = HEIGHT + 12.0;
const FONT: f32 = 12.0;
const GAP: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Normal,
    Edit,
}
impl Mode {
    fn label(self) -> &'static str {
        match self {
            Self::Normal => "[NORMAL]",
            Self::Edit => "[EDIT]",
        }
    }
    fn color(self, t: &Theme) -> Color32 {
        match self {
            Self::Normal => t.accent,
            Self::Edit => t.warning,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Navigation {
    pub mode: Option<Mode>,
    pub help: Option<&'static str>,
}
impl Navigation {
    fn empty(self) -> bool {
        self.mode.is_none() && self.help.is_none()
    }
}

/// Priority: mode and help, then context. At extremely small widths help
/// wins over mode. Never wrap or paint overlapping text.
fn visible(width: f32, mode: Option<f32>, context: Option<f32>, help: Option<f32>) -> [bool; 3] {
    let mut remaining = width.max(0.0);
    let mut out = [false; 3];
    for (i, w) in [(2, help), (0, mode), (1, context)] {
        if let Some(w) = w {
            let gap = if out.iter().any(|v| *v) {
                if i == 1 && out[2] {
                    2.0 * GAP + 1.0
                } else {
                    GAP
                }
            } else {
                0.0
            };
            if w + gap <= remaining {
                out[i] = true;
                remaining -= w + gap;
            }
        }
    }
    out
}
/// Paint measured, single-line text. The caller supplies the allocated rect.
pub fn paint(
    ui: &Ui,
    t: &Theme,
    rect: Rect,
    leading: Option<(&str, Color32)>,
    context: Option<&str>,
    help: Option<&str>,
) {
    let p = ui.painter_at(rect);
    let make = |s: &str, c| p.layout_no_wrap(s.to_owned(), FontId::proportional(FONT), c);
    let a = leading.map(|(s, c)| make(s, c));
    let b = context.filter(|s| !s.is_empty()).map(|s| make(s, t.muted));
    let c = help.map(|s| make(s, t.muted));
    let widths = [&a, &b, &c].map(|g| g.as_ref().map(|g| g.size().x));
    let [show_a, show_b, show_c] = visible(rect.width(), widths[0], widths[1], widths[2]);
    let mut right = rect.right();
    let y = rect.center().y;
    if let Some(g) = c.filter(|_| show_c) {
        right -= g.size().x;
        p.galley(Pos2::new(right, y - g.size().y * 0.5), g, t.muted);
    }
    if let Some(g) = b.filter(|_| show_b) {
        if show_c {
            right -= GAP;
            p.line_segment(
                [Pos2::new(right, y - 6.0), Pos2::new(right, y + 6.0)],
                Stroke::new(1.0_f32, t.border),
            );
            right -= GAP + 1.0;
        }
        right -= g.size().x;
        p.galley(Pos2::new(right, y - g.size().y * 0.5), g, t.muted);
    }
    if let Some(g) = a.filter(|_| show_a) {
        p.galley(
            Pos2::new(rect.left(), y - g.size().y * 0.5),
            g,
            leading.map_or(t.muted, |(_, c)| c),
        );
    }
}
fn draw(
    ui: &mut Ui,
    t: &Theme,
    nav: Navigation,
    context: Option<&str>,
    width: f32,
    inset: f32,
) -> Rect {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(width.max(0.0), HEIGHT), egui::Sense::hover());
    let pad = inset.min(rect.width() * 0.5);
    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + pad, rect.top()),
        Pos2::new(rect.right() - pad, rect.bottom()),
    );
    paint(
        ui,
        t,
        inner,
        nav.mode.map(|m| (m.label(), m.color(t))),
        context,
        nav.help,
    );
    rect
}
/// Fixed-height ordinary page footer; an empty status does not reserve space.
pub fn bar(root: &mut Ui, t: &Theme, id: &'static str, nav: Navigation, context: Option<&str>) {
    if nav.empty() && context.is_none_or(str::is_empty) {
        return;
    }
    egui::Panel::bottom(id)
        .resizable(false)
        .default_size(HEIGHT)
        .size_range(HEIGHT..=HEIGHT)
        .show_separator_line(false)
        .frame(egui::Frame::NONE.fill(t.surface))
        .show_inside(root, |ui| {
            let width = ui.available_width();
            let rect = draw(ui, t, nav, context, width, f32::from(header::INSET));
            let y = rect.top() + 0.5;
            ui.painter_at(rect).line_segment(
                [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                Stroke::new(1.0_f32, t.border),
            );
        });
}
/// A compact control row keeps its controls first. Use only remaining width
/// for the trailing shortcut; never create a second row just for this hint.
pub fn trailing_help(ui: &mut Ui, t: &Theme, help: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(help.to_owned(), FontId::proportional(FONT), t.muted);
    let width = ui.available_width();
    if !width.is_finite() || width < galley.size().x {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(width, super::tokens::TOOLBAR_HEIGHT),
        egui::Sense::hover(),
    );
    let pos = Pos2::new(
        rect.right() - galley.size().x,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter_at(rect).galley(pos, galley, t.muted);
}
/// Pause is a window, not a page. Reuse the same text layout without a panel.
pub fn inline(ui: &mut Ui, t: &Theme, nav: Navigation) {
    if !nav.empty() {
        let width = ui.min_rect().width().max(1.0);
        draw(ui, t, nav, None, width, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn narrow_status_drops_context_before_mode_or_help() {
        let widths = (Some(65.0), Some(150.0), Some(45.0));
        assert_eq!(
            visible(300.0, widths.0, widths.1, widths.2),
            [true, true, true]
        );
        assert_eq!(
            visible(160.0, widths.0, widths.1, widths.2),
            [true, false, true]
        );
        assert_eq!(
            visible(100.0, widths.0, widths.1, widths.2),
            [false, false, true]
        );
        assert_eq!(
            visible(30.0, widths.0, widths.1, widths.2),
            [false, false, false]
        );
    }
    #[test]
    fn empty_and_context_only_states() {
        assert!(Navigation::default().empty());
        assert!(
            !Navigation {
                mode: None,
                help: Some("? Help")
            }
            .empty()
        );
        assert_eq!(
            visible(150.0, None, Some(150.0), None),
            [false, true, false]
        );
        assert_eq!(
            visible(100.0, None, Some(50.0), Some(29.0)),
            [false, true, true]
        );
    }
    #[test]
    fn inline_row_is_fixed_height() {
        let t = super::super::theme::builtins().remove(0);
        egui::__run_test_ui(|ui| {
            for width in [80.0, 200.0, 600.0] {
                let rect = draw(
                    ui,
                    &t,
                    Navigation {
                        mode: Some(Mode::Normal),
                        help: Some("? Help"),
                    },
                    Some("535 songs · 1500 charts"),
                    width,
                    20.0,
                );
                assert!((rect.height() - HEIGHT).abs() < 1.0);
            }
        });
    }
}
