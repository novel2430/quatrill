//! Settings shell: only the selected category is drawn and registered.
use super::{
    navigation::controller::{GroupId, NavFrame, NavId},
    qds::theme::Theme,
    settings_nav::SettingsNav,
};
use egui_sdl3::egui;

use super::qds::controls as components;
pub mod appearance;
pub mod audio_display;
pub mod controls;
pub mod feedback;
pub mod library;
pub mod navigation;
pub mod notefield;
mod preview;
pub mod timing;

pub const SIDEBAR: GroupId = GroupId("settings.sidebar");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    Appearance,
    Library,
    NoteField,
    Controls,
    HitFeedback,
    AudioDisplay,
    Timing,
    Navigation,
}
impl Category {
    pub const ALL: [Self; 8] = [
        Self::Appearance,
        Self::Library,
        Self::NoteField,
        Self::Controls,
        Self::HitFeedback,
        Self::AudioDisplay,
        Self::Timing,
        Self::Navigation,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Library => "Library",
            Self::NoteField => "NoteField",
            Self::Controls => "Controls",
            Self::HitFeedback => "Hit Feedback",
            Self::AudioDisplay => "Audio & Display",
            Self::Timing => "Timing & Calibration",
            Self::Navigation => "Navigation",
        }
    }
    pub fn icon(self) -> super::qds::icons::Icon {
        use super::qds::icons::Icon;
        match self {
            Self::Appearance => Icon::Palette,
            Self::Library => Icon::Folder,
            Self::NoteField => Icon::Layers,
            Self::Controls => Icon::Keyboard,
            Self::HitFeedback => Icon::Activity,
            Self::AudioDisplay => Icon::Monitor,
            Self::Timing => Icon::Timer,
            Self::Navigation => Icon::Compass,
        }
    }
    pub const fn group(self) -> GroupId {
        GroupId(match self {
            Self::Appearance => "settings.appearance",
            Self::Library => "settings.library",
            Self::NoteField => "settings.notefield",
            Self::Controls => "settings.controls",
            Self::HitFeedback => "settings.hit_feedback",
            Self::AudioDisplay => "settings.audio_display",
            Self::Timing => "settings.timing",
            Self::Navigation => "settings.navigation",
        })
    }
    pub fn sidebar_id(self) -> NavId {
        NavId::dynamic("settings.category", [self.group().0.into()])
    }
    pub fn from_sidebar(id: &NavId) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.sidebar_id() == *id)
    }
}

/// Fixed-width sidebar on normal windows, proportionally narrower on small
/// windows. Its scroll area is independent of the category content.
fn sidebar_width(available: f32) -> f32 {
    (available * 0.30)
        .clamp(96.0, 220.0)
        .min(available.max(0.0) * 0.45)
}

pub fn sidebar(root: &mut egui::Ui, t: &Theme, nav: &mut SettingsNav, frame: &NavFrame) {
    let width = sidebar_width(root.available_rect_before_wrap().width());
    egui::Panel::left("settings-sidebar")
        .resizable(false)
        .default_size(width)
        .size_range(width..=width)
        .show_separator_line(true)
        .frame(
            egui::Frame::NONE
                .fill(t.surface)
                .inner_margin(egui::Margin::same(12)),
        )
        .show_inside(root, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::vertical()
                .id_salt("settings-sidebar-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    crate::ui::qds::layout::section(ui, t, "SETTINGS");
                    ui.add_space(8.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for category in Category::ALL {
                        nav.row(SIDEBAR);
                        let selected = nav.category() == category;
                        let r = components::sidebar_item(
                            ui,
                            t,
                            category.icon(),
                            category.title(),
                            selected,
                        );
                        // The navigation bridge handles both mouse selection and
                        // keyboard activation after this frame's registry is built.
                        nav.button(frame, ui, t, SIDEBAR, category.sidebar_id(), r);
                    }
                });
        });
}

/// Stable per-category ScrollArea IDs retain each category's viewport offset.
pub fn content(
    root: &mut egui::Ui,
    t: &Theme,
    category: Category,
    draw: impl FnOnce(&mut egui::Ui),
) {
    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(t.background)
                .inner_margin(egui::Margin::same(24)),
        )
        .show_inside(root, |ui| {
            super::qds::header::title(ui, t, category.title());
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(12.0);
            egui::ScrollArea::vertical()
                .id_salt(("settings-content-scroll", category.group().0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.push_id(category.group().0, draw);
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn categories_have_unique_stable_ids() {
        for (i, c) in Category::ALL.into_iter().enumerate() {
            assert_eq!(Category::from_sidebar(&c.sidebar_id()), Some(c));
            assert!(
                !Category::ALL[..i]
                    .iter()
                    .any(|other| other.group() == c.group())
            );
        }
        assert_eq!(Category::from_sidebar(&NavId::fixed("unknown")), None);
    }
    #[test]
    fn sidebar_width_leaves_room_for_content() {
        for w in [160.0, 320.0, 640.0, 1280.0] {
            assert!(sidebar_width(w) > 0.0 && sidebar_width(w) <= w * 0.45);
        }
        assert_eq!(sidebar_width(1280.0), 220.0);
    }
}
