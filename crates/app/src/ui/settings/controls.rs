//! Lane bindings are explicit drafts; gameplay reset has an inline confirmation.
use super::super::qds::layout;
use super::super::{
    gameplay::Options,
    navigation::controller::NavFrame,
    qds::icons::Icon,
    qds::theme::Theme,
    qds::widgets as qw,
    settings_nav::{self as n, SettingsNav},
};
use egui_sdl3::egui;

const KEY_GAP: f32 = 12.0;
fn key_columns(width: f32) -> usize {
    (((width + KEY_GAP) / 120.0).floor() as usize).clamp(1, 4)
}
fn key_width(available: f32, cols: usize) -> f32 {
    ((available - KEY_GAP * (cols - 1) as f32) / cols as f32).clamp(0.0, 100.0)
}

/// Lay out labels and editors in two top-aligned rows. Every column uses the
/// same width, independent of remaining space or the preceding editor's size.
fn lane_row(
    ui: &mut egui::Ui,
    t: &Theme,
    start: usize,
    chunk: &mut [String],
    width: f32,
    mut editor: impl FnMut(&mut egui::Ui, usize, &mut String, f32),
) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = KEY_GAP;
        for col in 0..chunk.len() {
            ui.add_sized(
                [width, 24.0],
                egui::Label::new(
                    egui::RichText::new(format!("Lane {}", start + col + 1)).color(t.muted),
                ),
            );
        }
    });
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = KEY_GAP;
        for (col, key) in chunk.iter_mut().enumerate() {
            let i = start + col;
            ui.push_id(("lane-key-editor", i), |ui| editor(ui, i, key, width));
        }
    });
}
fn apply_keys(o: &mut Options, draft: &[String; 4]) -> Result<(), String> {
    let mut next = o.clone();
    next.keys = draft.clone();
    next.bindings()?;
    o.keys = next.keys;
    Ok(())
}
pub enum Feedback {
    Keys,
    Reset,
    Invalid(String),
}
pub fn draw(
    ui: &mut egui::Ui,
    t: &Theme,
    o: &mut Options,
    draft: &mut [String; 4],
    feedback: &mut Option<Feedback>,
    nav: &mut SettingsNav,
    frame: &NavFrame,
) {
    layout::described_section(
        ui,
        t,
        "LANE BINDINGS",
        "SDL physical key names, such as D, F, J, K, Left or Space.",
    );
    let available = ui.available_width();
    let cols = key_columns(available);
    let width = key_width(available, cols);
    for (row, chunk) in draft.chunks_mut(cols).enumerate() {
        nav.row(n::KEYS);
        lane_row(ui, t, row * cols, chunk, width, |ui, i, key, width| {
            nav.text(
                frame,
                ui,
                t,
                n::KEYS,
                n::indexed("lane-key", i),
                &format!("Lane {} key", i + 1),
                key,
                width,
            );
        });
        ui.add_space(6.0);
    }
    nav.row(n::KEYS);
    layout::row(
        ui,
        t,
        "Apply bindings",
        "Esc, F1, F2 and F3 are reserved for session controls.",
        |ui| {
            let r = qw::action_button(ui, t, Icon::Check, "Apply keys", true);
            if nav.button(frame, ui, t, n::KEYS, n::id("apply-keys"), r) {
                *feedback = Some(match apply_keys(o, draft) {
                    Ok(()) => Feedback::Keys,
                    Err(e) => Feedback::Invalid(e),
                });
            }
        },
    );
    ui.label(
        egui::RichText::new("Music rate and autoplay are selected before play.")
            .size(13.0)
            .color(t.muted),
    );
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(layout::ROW_GAP);
    layout::described_section(ui, t, "RESTORE DEFAULTS", "");
    nav.row(n::KEYS);
    layout::row(
        ui,
        t,
        "Gameplay defaults",
        "Reset gameplay settings including lane keys, appearance, feedback, audio and display. Timing offsets and other library preferences are preserved.",
        |ui| {
            let r = qw::action_button(ui, t, Icon::Retry, "Reset gameplay defaults", true);
            if nav.button(frame, ui, t, n::KEYS, n::id("reset-gameplay"), r) {
                nav.confirm_gameplay_reset = true;
                ui.ctx().request_repaint();
            }
        },
    );
    if nav.confirm_gameplay_reset {
        nav.row(n::KEYS);
        layout::row(
            ui,
            t,
            "Confirm reset",
            "This replaces your current gameplay settings.",
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let cancel = qw::action_button(ui, t, Icon::Close, "Cancel", true);
                    if nav.button(
                        frame,
                        ui,
                        t,
                        n::KEYS,
                        n::id("cancel-gameplay-reset"),
                        cancel,
                    ) {
                        nav.confirm_gameplay_reset = false;
                        ui.ctx().request_repaint();
                    }
                    let reset = qw::action_button(ui, t, Icon::Retry, "Reset", true);
                    if nav.button(
                        frame,
                        ui,
                        t,
                        n::KEYS,
                        n::id("confirm-gameplay-reset"),
                        reset,
                    ) {
                        o.reset_gameplay();
                        *draft = o.keys.clone();
                        *feedback = Some(Feedback::Reset);
                        nav.confirm_gameplay_reset = false;
                        ui.ctx().request_repaint();
                    }
                });
            },
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn key_columns_follow_available_width() {
        assert_eq!(key_columns(90.0), 1);
        assert_eq!(key_columns(228.0), 2);
        assert_eq!(key_columns(468.0), 4);
    }
    #[test]
    fn lane_editors_share_horizontal_baseline() {
        let t = super::super::super::qds::theme::builtins().remove(0);
        egui::__run_test_ui(|ui| {
            for available in [90.0, 228.0, 348.0, 468.0, 640.0] {
                let cols = key_columns(available);
                let width = key_width(available, cols);
                assert!(width * cols as f32 + KEY_GAP * (cols - 1) as f32 <= available + 0.01);
                let mut keys = ["D", "F", "J", "Space"].map(str::to_owned);
                ui.allocate_ui_with_layout(
                    egui::vec2(available, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(available);
                        for (row, chunk) in keys.chunks_mut(cols).enumerate() {
                            let mut rects = Vec::new();
                            lane_row(ui, &t, row * cols, chunk, width, |ui, _, key, w| {
                                let r = qw::toolbar_text_edit(
                                    ui,
                                    w,
                                    egui::TextEdit::singleline(key).desired_width(w),
                                );
                                rects.push(r.rect);
                            });
                            for rect in &rects {
                                assert!((rect.top() - rects[0].top()).abs() <= 1.0);
                                assert!((rect.height() - qw::TOOLBAR_HEIGHT).abs() <= 1.0);
                                assert!((rect.width() - width).abs() <= 1.0);
                            }
                            for pair in rects.windows(2) {
                                assert!((pair[1].left() - pair[0].right() - KEY_GAP).abs() <= 1.0);
                            }
                        }
                    },
                );
            }
        });
    }
    #[test]
    fn invalid_bindings_leave_saved_keys_untouched() {
        let mut o = Options::default();
        let before = o.keys.clone();
        let draft = ["D", "D", "J", "K"].map(str::to_owned);
        assert!(apply_keys(&mut o, &draft).is_err());
        assert_eq!(o.keys, before);
    }
}
