//! Navigation preferences remain independent of gameplay and apply immediately.
use super::super::qds::layout;
use super::super::{
    navigation::{controller::NavFrame, preferences::Preferences},
    qds::icons::Icon,
    qds::theme::Theme,
    qds::widgets as qw,
    settings_nav::{self as n, SettingsNav},
};
use egui_sdl3::egui;
pub fn draw(
    ui: &mut egui::Ui,
    t: &Theme,
    prefs: &mut Preferences,
    nav: &mut SettingsNav,
    frame: &NavFrame,
) {
    layout::described_section(ui, t, "KEYBOARD NAVIGATION", "");
    nav.row(n::NAVIGATION);
    layout::row(
        ui,
        t,
        "Vim keymap",
        "Enable hjkl, gg/G and other Vim shortcuts. Standard navigation remains available.",
        |ui| {
            let mut v = prefs.vim;
            let r = ui.checkbox(&mut v, "Enabled");
            if nav.button(frame, ui, t, n::NAVIGATION, n::id("vim-keymap"), r) {
                prefs.vim = !prefs.vim;
            }
        },
    );
    nav.row(n::NAVIGATION);
    layout::row(
        ui,
        t,
        "Mode indicator",
        "Show the active input mode in the bottom line.",
        |ui| {
            let mut v = prefs.indicator;
            let r = ui.checkbox(&mut v, "Enabled");
            if nav.button(frame, ui, t, n::NAVIGATION, n::id("mode-indicator"), r) {
                prefs.indicator = !prefs.indicator;
            }
        },
    );
    ui.separator();
    ui.add_space(layout::ROW_GAP);
    layout::described_section(ui, t, "REFERENCE", "");
    nav.row(n::NAVIGATION);
    layout::row(
        ui,
        t,
        "Keybindings",
        "View standard, Vim and session shortcuts.",
        |ui| {
            let r = qw::action_button(ui, t, Icon::Help, "View keybindings", true);
            if nav.button(frame, ui, t, n::NAVIGATION, n::id("keybindings"), r) {
                nav.help = true;
            }
        },
    );
}
