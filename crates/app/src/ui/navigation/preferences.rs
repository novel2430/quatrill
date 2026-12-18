use super::controller::{InputMode, NavFrame};
use egui_sdl3::egui;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub vim: bool,
    pub indicator: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            vim: true,
            indicator: true,
        }
    }
}
impl Preferences {
    pub fn keymap(self) -> super::keymap::Keymap {
        super::keymap::Keymap { vim: self.vim }
    }
}
/// Project input state into presentation data without exposing GroupId.
pub fn status(frame: &NavFrame, prefs: Preferences) -> super::super::qds::bottom_line::Navigation {
    use super::super::qds::bottom_line::{Mode, Navigation};
    match frame.mode() {
        InputMode::Exclusive(_) => Navigation::default(),
        InputMode::Normal => Navigation {
            mode: prefs.indicator.then_some(Mode::Normal),
            help: Some(if prefs.vim { "? Help" } else { "F1 Help" }),
        },
        InputMode::Edit(_) => Navigation {
            mode: prefs.indicator.then_some(Mode::Edit),
            help: Some("Esc Cancel"),
        },
    }
}
pub fn help(ctx: &egui::Context, open: &mut bool, prefs: Preferences) {
    if !*open {
        return;
    }
    let mut close = false;
    let modal=egui::Modal::new(egui::Id::new("navigation-help")).show(ctx,|ui|{
        ui.heading("Keyboard navigation");
        ui.label("Move inside a group. Tab cycles between groups.");
        egui::Grid::new("navigation-keybindings").striped(true).show(ui,|ui|{
            for (action,standard,vim) in [
                ("Move","Arrow keys","h j k l"),("First / last","Home / End","gg / G"),("Half page","PageUp / PageDown","Ctrl+u / Ctrl+d"),
                ("Next / previous group","Tab / Shift+Tab","Tab / Shift+Tab"),("Activate / commit","Enter","Enter"),("Cancel / back","Escape","Escape"),
                ("Search","Ctrl+f","/"),("Help","F1","?"),("Favorite / random (Library)","—","f / r"),("Music rate (Library)","—","+ / -"),
                ("Pause / resume (session)","F3","F3"),("Retry / restart (session)","F2","F2"),("Play / pause (Replay)","Space","Space")]{
                ui.label(action);ui.label(standard);ui.label(if prefs.vim{vim}else{"—"});ui.end_row();
            }
        });
        ui.small("In Edit, Enter confirms and Escape cancels. Gameplay and running calibration use dedicated inputs.");
        close=ui.button("Close (Enter / Esc)").clicked();
    });
    if close || modal.should_close() {
        *open = false;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_config_defaults_to_enabled() {
        let p: Preferences = toml::from_str("").unwrap();
        assert_eq!(p, Preferences::default());
        let p = Preferences {
            vim: false,
            indicator: false,
        };
        assert_eq!(
            toml::from_str::<Preferences>(&toml::to_string(&p).unwrap()).unwrap(),
            p
        );
    }
}

#[cfg(test)]
mod status_tests {
    use super::super::controller::{EditKind, ExclusiveKind};
    use super::*;
    use crate::ui::qds::bottom_line::{Mode, Navigation};
    #[test]
    fn status_tracks_mode_and_keymap_independently_of_visibility() {
        let mut frame = NavFrame::default();
        let prefs = Preferences::default();
        assert_eq!(
            status(&frame, prefs),
            Navigation {
                mode: Some(Mode::Normal),
                help: Some("? Help")
            }
        );
        let hidden = Preferences {
            vim: false,
            indicator: false,
        };
        assert_eq!(
            status(&frame, hidden),
            Navigation {
                mode: None,
                help: Some("F1 Help")
            }
        );
        frame.begin_edit(EditKind::Search);
        assert_eq!(
            status(&frame, prefs),
            Navigation {
                mode: Some(Mode::Edit),
                help: Some("Esc Cancel")
            }
        );
        assert_eq!(
            status(&frame, hidden),
            Navigation {
                mode: None,
                help: Some("Esc Cancel")
            }
        );
        frame.enter_exclusive(ExclusiveKind::Calibration);
        assert_eq!(status(&frame, prefs), Navigation::default());
    }
}
