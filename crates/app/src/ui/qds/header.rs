//! Fixed, theme-aware page chrome. Callers own navigation and all actions.
use super::{icons::Icon, theme::Theme, widgets};
use egui_sdl3::egui::{self, RichText, Vec2};

pub const HEIGHT: f32 = 68.0;
pub const INSET: i8 = 20;
pub const GAP: f32 = 10.0;
const VERTICAL_INSET: i8 = ((HEIGHT - widgets::TOOLBAR_HEIGHT) / 2.0) as i8;

/// Ordinary pages share one fixed top panel. The callback registers the actual
/// responses in the caller's navigation frame; the header has no page state.
pub fn bar(root: &mut egui::Ui, t: &Theme, id: &'static str, draw: impl FnOnce(&mut egui::Ui)) {
    egui::Panel::top(id)
        .resizable(false)
        .show_separator_line(true)
        .frame(
            egui::Frame::NONE
                .fill(t.background)
                .inner_margin(egui::Margin::symmetric(INSET, VERTICAL_INSET)),
        )
        .show_inside(root, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                ui.set_min_height(widgets::TOOLBAR_HEIGHT);
                draw(ui);
            });
        });
}

pub fn title(ui: &mut egui::Ui, t: &Theme, text: &str) {
    ui.label(RichText::new(text).size(24.0).strong().color(t.text));
}

pub(crate) const WORDMARK: &str = "quatrill.";

pub fn brand(ui: &mut egui::Ui, t: &Theme) {
    ui.label(RichText::new(WORDMARK).size(30.0).strong().color(t.text));
    // Reserve room for the four Library tools on narrow windows.
    if ui.available_width() >= 360.0 {
        ui.add_space(6.0);
        ui.label(
            RichText::new("FOUR KEYS. ONE FLOW.")
                .size(11.0)
                .color(t.muted),
        );
    }
}

/// Session Back retains its explicit shortcut. CLI sessions still say Quit
/// in the tooltip and use Exit rather than promising a Library destination.
pub fn back(ui: &mut egui::Ui, t: &Theme, library: bool, shortcut: bool) -> egui::Response {
    let (icon, tip) = if library {
        (Icon::Back, "Back (Esc)")
    } else {
        (Icon::Exit, "Quit (Esc)")
    };
    if shortcut {
        widgets::toolbar_button(ui, t, icon, "(Esc)", tip, true)
    } else {
        widgets::icon_button(ui, t, icon, tip, true)
    }
}

/// Replay is an overlay, not an opaque strip across the NoteField. Keep its
/// back action at the same leading corner even when the HUD is minimal.
pub fn replay_back(
    ctx: &egui::Context,
    t: &Theme,
    pos: egui::Pos2,
    library: bool,
    track: impl FnOnce(&egui::Ui, &egui::Response),
) -> egui::Rect {
    egui::Area::new(egui::Id::new("replay-header-back"))
        .order(egui::Order::Middle)
        .fixed_pos(pos)
        .movable(false)
        .show(ctx, |ui| {
            ui.spacing_mut().interact_size = Vec2::splat(widgets::TOOLBAR_HEIGHT);
            let response = back(ui, t, library, true);
            track(ui, &response);
            response.rect
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_metrics_and_back_size() {
        assert_eq!(
            widgets::TOOLBAR_HEIGHT + 2.0 * f32::from(VERTICAL_INSET),
            HEIGHT
        );
        let t = super::super::theme::builtins().remove(0);
        egui::__run_test_ui(|ui| {
            ui.horizontal(|ui| {
                let back = back(ui, &t, true, false);
                assert!((back.rect.width() - widgets::TOOLBAR_HEIGHT).abs() <= 1.0);
                assert!((back.rect.height() - widgets::TOOLBAR_HEIGHT).abs() <= 1.0);
                let title = ui.label(RichText::new("Scores").size(24.0));
                assert!(back.rect.right() <= title.rect.left());
            });
        });
    }
}
