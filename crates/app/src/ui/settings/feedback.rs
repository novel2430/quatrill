//! Visual, HUD animation and percussive hit feedback settings.
use super::super::qds::{controls as c, layout};
use super::super::{
    gameplay::Options,
    navigation::controller::NavFrame,
    qds::theme::Theme,
    settings_nav::{self as n, SettingsNav},
};
use crate::feedback::Sound;
use egui_sdl3::egui;

pub fn draw(
    ui: &mut egui::Ui,
    t: &Theme,
    o: &mut Options,
    nav: &mut SettingsNav,
    frame: &NavFrame,
) {
    layout::described_section(ui, t, "VISUAL", "");
    nav.row(n::FEEDBACK);
    layout::row(ui, t, "Visual intensity", "", |ui| {
        nav.row_slider(
            frame,
            ui,
            t,
            n::FEEDBACK,
            n::id("visual-intensity"),
            "Visual intensity",
            &mut o.visual_intensity,
            0.,
            1.,
            0.01,
            true,
        )
    });
    nav.row(n::FEEDBACK);
    layout::row(ui, t, "Dynamic hit feedback", "Experimental", |ui| {
        let mut v = o.dynamic_feedback;
        let r = ui.checkbox(&mut v, "Enabled");
        if nav.button(frame, ui, t, n::FEEDBACK, n::id("dynamic-feedback"), r) {
            o.dynamic_feedback = !o.dynamic_feedback;
        }
    });
    nav.row(n::FEEDBACK);
    layout::row(ui, t, "HUD animation", "", |ui| {
        let mut v = o.hud_animation;
        let r = ui.checkbox(&mut v, "Enabled");
        if nav.button(frame, ui, t, n::FEEDBACK, n::id("hud-animation"), r) {
            o.hud_animation = !o.hud_animation;
        }
    });
    ui.separator();
    ui.add_space(layout::ROW_GAP);
    layout::described_section(ui, t, "SOUND", "");
    nav.row(n::FEEDBACK);
    layout::row(ui, t, "Hit sound", "", |ui| {
        c::segmented(ui, |ui| {
            for (i, (v, label)) in [(Sound::Off, "Off"), (Sound::Percussive, "Percussive")]
                .into_iter()
                .enumerate()
            {
                let r = c::segment(ui, label, o.hit_sound == v);
                if nav.button(frame, ui, t, n::FEEDBACK, n::indexed("hit-sound", i), r) {
                    o.hit_sound = v;
                }
            }
        })
    });
    nav.row(n::FEEDBACK);
    let enabled = o.hit_sound != Sound::Off;
    layout::row(ui, t, "Hit sound volume", "", |ui| {
        nav.row_slider(
            frame,
            ui,
            t,
            n::FEEDBACK,
            n::id("hit-volume"),
            "Hit sound volume",
            &mut o.hit_volume,
            0.,
            1.,
            0.01,
            enabled,
        )
    });
}
