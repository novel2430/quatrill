//! Theme selection content; persistence and theme registry reload stay with
//! the owning Screen. Candidate previews use their own semantic colors.
use super::super::qds::{controls as c, layout};
use super::super::{
    navigation::controller::{NavFrame, NavId},
    qds::icons::Icon,
    qds::theme::Theme,
    qds::widgets,
    settings_nav::{self as n, SettingsNav},
};
use egui_sdl3::egui;
use std::path::Path;

/// Returns (selected theme index, reload request). Stable IDs remain theme IDs,
/// not row/column positions, even when the grid changes on resize.
pub fn draw(
    ui: &mut egui::Ui,
    t: &Theme,
    themes: &[Theme],
    selected: usize,
    dir: &Path,
    nav: &mut SettingsNav,
    frame: &NavFrame,
) -> (Option<usize>, bool) {
    layout::described_section(
        ui,
        t,
        "THEME",
        "Choose a color scheme. Changes apply immediately.",
    );
    let (cols, width) = c::card_grid(ui.available_width());
    let mut chosen = None;
    for (row, chunk) in themes.chunks(cols).enumerate() {
        nav.row(n::APPEARANCE);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = c::CARD_GAP;
            for (col, th) in chunk.iter().enumerate() {
                let i = row * cols + col;
                let r = ui
                    .push_id(&th.id, |ui| {
                        c::selection_card(ui, t, width, &th.name, selected == i, |p, r| {
                            c::theme_preview(p, r, th)
                        })
                    })
                    .inner;
                if nav.button(
                    frame,
                    ui,
                    t,
                    n::APPEARANCE,
                    NavId::dynamic("theme", [th.id.clone().into()]),
                    r,
                ) {
                    chosen = Some(i);
                }
            }
        });
        ui.add_space(4.0);
    }
    ui.add_space(12.0);
    ui.separator();
    ui.add_space(12.0);
    layout::described_section(ui, t, "CUSTOM THEMES", "");
    nav.row(n::APPEARANCE);
    let reload = layout::row(
        ui,
        t,
        "Reload themes",
        "Read theme files from the custom themes directory.",
        |ui| {
            let r = widgets::action_button(ui, t, Icon::Refresh, "Reload themes", true);
            nav.button(frame, ui, t, n::APPEARANCE, n::id("reload-themes"), r)
        },
    );
    ui.label(
        egui::RichText::new(dir.display().to_string())
            .size(13.0)
            .color(t.muted),
    );
    (chosen, reload)
}
