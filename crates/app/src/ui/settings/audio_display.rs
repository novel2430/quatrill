//! Audio and presentation controls. Keep the legacy combined-mode state until
//! the user explicitly chooses a different present mode.
use super::super::qds::{controls as c, layout};
use super::super::{
    gameplay::{DEFAULT_FPS_LIMIT, Options},
    navigation::controller::NavFrame,
    qds::theme::Theme,
    settings_nav::{self as n, SettingsNav},
};
use egui_sdl3::{egui, sdl3::keyboard::Scancode};
#[derive(Clone, Copy, PartialEq, Eq)]
enum Present {
    Vsync,
    Fixed,
    Unlimited,
}
fn set_mode(o: &mut Options, mode: Present) {
    match mode {
        Present::Vsync => {
            o.vsync = true;
            o.fps_limit = 0;
        }
        Present::Fixed => {
            o.vsync = false;
            if o.fps_limit == 0 {
                o.fps_limit = DEFAULT_FPS_LIMIT;
            }
        }
        Present::Unlimited => {
            o.vsync = false;
            o.fps_limit = 0;
        }
    }
}
pub fn draw(
    ui: &mut egui::Ui,
    t: &Theme,
    o: &mut Options,
    nav: &mut SettingsNav,
    frame: &NavFrame,
) {
    layout::described_section(ui, t, "AUDIO", "");
    nav.row(n::AUDIO);
    layout::row(
        ui,
        t,
        "Music volume",
        "Playback volume during gameplay.",
        |ui| {
            nav.row_slider(
                frame,
                ui,
                t,
                n::AUDIO,
                n::id("music-volume"),
                "Music volume",
                &mut o.music_volume,
                0.,
                1.,
                0.01,
                true,
            )
        },
    );
    ui.separator();
    ui.add_space(layout::ROW_GAP);
    layout::described_section(ui, t, "BACKGROUND / VIDEO", "");
    nav.row(n::BACKGROUND);
    layout::row(
        ui,
        t,
        "Background brightness",
        "Zero disables background media.",
        |ui| {
            nav.row_slider(
                frame,
                ui,
                t,
                n::BACKGROUND,
                n::id("brightness"),
                "Background brightness",
                &mut o.background_brightness,
                0.,
                1.,
                0.01,
                true,
            )
        },
    );
    nav.row(n::BACKGROUND);
    layout::row(
        ui,
        t,
        "Background video",
        "Show available song videos. Video audio is always muted.",
        |ui| {
            let mut v = o.background_video;
            let r = ui.checkbox(&mut v, "Enabled");
            if nav.button(frame, ui, t, n::BACKGROUND, n::id("background-video"), r) {
                o.background_video = !o.background_video;
            }
        },
    );
    ui.separator();
    ui.add_space(layout::ROW_GAP);
    layout::described_section(ui, t, "DISPLAY", "");
    nav.row(n::AUDIO);
    layout::row(
        ui,
        t,
        "Present mode",
        "Choose display synchronization or a frame rate limit.",
        |ui| {
            c::segmented(ui, |ui| {
                for (mode, key, label, selected) in [
                    (
                        Present::Vsync,
                        "vsync",
                        "VSync",
                        o.vsync && o.fps_limit == 0,
                    ),
                    (
                        Present::Fixed,
                        "fixed-fps",
                        "Fixed FPS",
                        !o.vsync && o.fps_limit > 0,
                    ),
                    (
                        Present::Unlimited,
                        "unlimited",
                        "Unlimited",
                        !o.vsync && o.fps_limit == 0,
                    ),
                ] {
                    let r = c::segment(ui, label, selected);
                    if nav.button(frame, ui, t, n::AUDIO, n::id(key), r) {
                        set_mode(o, mode);
                    }
                }
            })
        },
    );
    if !o.vsync && o.fps_limit > 0 {
        nav.row(n::AUDIO);
        layout::row(
            ui,
            t,
            "FPS cap",
            "Maximum gameplay frames per second.",
            |ui| nav.fps(frame, ui, t, n::id("fps-cap"), &mut o.fps_limit),
        );
        nav.row(n::AUDIO);
        layout::row(ui, t, "Quick presets", "", |ui| {
            c::segmented(ui, |ui| {
                for fps in [60, 120, 144, 240] {
                    let r = c::segment(ui, &fps.to_string(), o.fps_limit == fps);
                    if nav.button(
                        frame,
                        ui,
                        t,
                        n::AUDIO,
                        n::indexed("fps-preset", fps as usize),
                        r,
                    ) {
                        o.fps_limit = fps;
                    }
                }
            })
        });
    } else if o.vsync && o.fps_limit > 0 {
        ui.label(
            egui::RichText::new(format!(
                "Legacy combined mode: VSync + {} FPS cap. Select a mode above to change it.",
                o.fps_limit
            ))
            .color(t.muted),
        );
    }
    let key = crate::performance::shortcut(&o.bindings().unwrap_or([
        Scancode::D,
        Scancode::F,
        Scancode::J,
        Scancode::K,
    ]));
    ui.label(
        egui::RichText::new(format!(
            "{key:?}: toggle performance overlay during play (off by default)."
        ))
        .size(13.0)
        .color(t.muted),
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn present_mode_transitions_preserve_existing_cap_rule() {
        let mut o = Options {
            vsync: true,
            fps_limit: 144,
            ..Default::default()
        };
        set_mode(&mut o, Present::Fixed);
        assert!(!o.vsync);
        assert_eq!(o.fps_limit, 144);
        set_mode(&mut o, Present::Vsync);
        assert!(o.vsync);
        assert_eq!(o.fps_limit, 0);
        set_mode(&mut o, Present::Fixed);
        assert!(!o.vsync);
        assert_eq!(o.fps_limit, 120);
        set_mode(&mut o, Present::Unlimited);
        assert!(!o.vsync);
        assert_eq!(o.fps_limit, 0);
    }
}
