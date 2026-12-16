//! NoteField settings; the static preview is a read-only view of Options.
use super::super::qds::{controls as c, layout};
use super::super::{
    gameplay::{Coloring, Hud, Options},
    navigation::controller::NavFrame,
    qds::theme::Theme,
    settings_nav::{self as n, SettingsNav},
};
use super::preview;
use crate::render::Style;
use egui_sdl3::egui;

const APPEARANCE_SPLIT_AT: f32 = 720.0;
const PREVIEW_GAP: f32 = 24.0;
const SKIN_GAP: f32 = 12.0;
// Reserve the full QDS horizontal padding plus the frame on both sides.
const SKIN_BORDER: f32 = 1.0;
const SKIN_GROUPS: [&[Style]; 3] = [
    &[Style::BlockFlat, Style::BlockLayered, Style::BlockOutline],
    &[
        Style::CircleFlat,
        Style::CircleLayered,
        Style::CircleOutline,
        Style::CircleOrbit,
    ],
    &[
        Style::Classic,
        Style::Arrow,
        Style::ArrowLayered,
        Style::ArrowOutline,
    ],
];

// Presentation order is independent of the existing option IDs.
fn skin_choice(style: Style) -> (usize, &'static str) {
    Style::CHOICES
        .iter()
        .enumerate()
        .find_map(|(i, &(v, label))| (v == style).then_some((i, label)))
        .expect("every displayed skin must be a Style::CHOICES entry")
}
// Measure and paint the same unwrapped galley. Native button truncation can
// otherwise use a different internal text budget from our measured grid.
fn skin_label(ui: &egui::Ui, label: &str) -> std::sync::Arc<egui::epaint::Galley> {
    ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::TextStyle::Button.resolve(ui.style()),
        ui.visuals().text_color(),
    )
}
fn skin_inset(ui: &egui::Ui) -> f32 {
    ui.spacing().button_padding.x + SKIN_BORDER
}
fn skin_min_width(ui: &egui::Ui) -> f32 {
    let text_width = Style::CHOICES
        .iter()
        .map(|(_, label)| skin_label(ui, label).size().x)
        .fold(0.0_f32, f32::max);
    (text_width + 2.0 * skin_inset(ui))
        .ceil()
        .max(ui.spacing().interact_size.x)
}
fn skin_grid_width(min_button: f32) -> f32 {
    3.0 * min_button + 2.0 * SKIN_GAP
}
fn appearance_widths(available: f32, min_button: f32) -> Option<(f32, f32)> {
    if available < APPEARANCE_SPLIT_AT {
        return None;
    }
    let usable = available - PREVIEW_GAP;
    let preview_width = (usable * 0.45).min(480.0);
    let left = usable - preview_width;
    (left >= skin_grid_width(min_button)).then_some((left, preview_width))
}
fn skin_rows(three_columns: bool) -> impl Iterator<Item = [Option<Style>; 3]> {
    let grid = (0..4).map(|row| SKIN_GROUPS.map(|group| group.get(row).copied()));
    let stack = SKIN_GROUPS
        .into_iter()
        .flatten()
        .map(|&style| [Some(style), None, None]);
    grid.take(if three_columns { 4 } else { 0 })
        .chain(stack.take(if three_columns {
            0
        } else {
            Style::CHOICES.len()
        }))
}
fn skin_button(ui: &mut egui::Ui, label: &str, selected: bool, width: f32) -> egui::Response {
    let galley = skin_label(ui, label);
    // Keep the native frame, click response and keyboard semantics. Paint
    // the measured text ourselves, as QDS action buttons already do.
    let r = ui.add_sized(
        [width, super::super::qds::widgets::TOOLBAR_HEIGHT],
        egui::Button::new("")
            .selected(selected)
            .corner_radius(0)
            .min_size(egui::vec2(
                width,
                super::super::qds::widgets::TOOLBAR_HEIGHT,
            )),
    );
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, r.enabled(), label));
    let pos = r.rect.center() - galley.size() * 0.5;
    ui.painter_at(r.rect)
        .galley(pos, galley, ui.visuals().text_color());
    r.on_hover_text(label)
}
fn skin_grid(
    ui: &mut egui::Ui,
    min_button: f32,
    mut draw_row: impl FnMut(&mut egui::Ui, &[Option<Style>], f32),
) {
    let available = ui.available_width().max(0.0);
    let three_columns = available >= skin_grid_width(min_button);
    let cols = if three_columns { 3 } else { 1 };
    // Switch to stacked groups before reducing the label budget. Even a
    // very narrow viewport must not force ellipses into the buttons.
    let width = min_button;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(SKIN_GAP, 4.0);
        for (i, row) in skin_rows(three_columns).enumerate() {
            if !three_columns
                && (i == SKIN_GROUPS[0].len() || i == SKIN_GROUPS[0].len() + SKIN_GROUPS[1].len())
            {
                ui.add_space(SKIN_GAP - 4.0);
            }
            ui.horizontal(|ui| draw_row(ui, &row[..cols], width));
        }
    });
}
fn appearance(
    ui: &mut egui::Ui,
    t: &Theme,
    o: &mut Options,
    nav: &mut SettingsNav,
    frame: &NavFrame,
    min_button: f32,
) {
    layout::described_section(ui, t, "APPEARANCE", "");
    // NoteSkin occupies the entire Appearance width, not a Setting Row's
    // control column. Register in visual row-major order, with no empty target.
    layout::row_label(ui, t, "NoteSkin", "");
    skin_grid(ui, min_button, |ui, row, width| {
        nav.row(n::FIELD);
        for cell in row {
            if let Some(v) = *cell {
                let (i, label) = skin_choice(v);
                let r = skin_button(ui, label, o.style == v, width);
                if nav.button(frame, ui, t, n::FIELD, n::indexed("style", i), r) {
                    o.style = v;
                }
            } else {
                ui.allocate_space(egui::vec2(
                    width,
                    super::super::qds::widgets::TOOLBAR_HEIGHT,
                ));
            }
        }
    });
    ui.add_space(layout::ROW_GAP);
    nav.row(n::FIELD);
    layout::row(ui, t, "Coloring", "", |ui| {
        c::segmented(ui, |ui| {
            for (i, (v, label)) in [(Coloring::Lane, "Lane"), (Coloring::Beat, "Beat")]
                .into_iter()
                .enumerate()
            {
                let r = c::segment(ui, label, o.coloring == v);
                if nav.button(frame, ui, t, n::FIELD, n::indexed("coloring", i), r) {
                    o.coloring = v;
                }
            }
        })
    });
    nav.row(n::FIELD);
    layout::row(ui, t, "Colors", "", |ui| {
        ui.horizontal_wrapped(|ui| {
            let (key, labels, colors): (&'static str, &[&str], &mut [[u8; 3]]) = match o.coloring {
                Coloring::Lane => ("lane-color", &["1", "2", "3", "4"], &mut o.lane_colors),
                Coloring::Beat => (
                    "beat-color",
                    &["4th", "8th", "12th", "16th", "Other"],
                    &mut o.beat_colors,
                ),
            };
            for (i, (label, color)) in labels.iter().zip(colors.iter_mut()).enumerate() {
                // Keep each swatch and its label together on wrapped rows.
                ui.push_id((key, i), |ui| {
                    ui.horizontal(|ui| {
                        ui.small(*label);
                        let name = if key == "lane-color" {
                            format!("Lane {label} color")
                        } else {
                            format!("{label} color")
                        };
                        nav.color(frame, ui, t, n::indexed(key, i), &name, color);
                    })
                });
            }
        });
    });
    nav.row(n::FIELD);
    layout::row(ui, t, "HUD", "", |ui| {
        c::segmented(ui, |ui| {
            for (i, (v, label)) in [(Hud::Standard, "Standard"), (Hud::Minimal, "Minimal")]
                .into_iter()
                .enumerate()
            {
                let r = c::segment(ui, label, o.hud == v);
                if nav.button(frame, ui, t, n::FIELD, n::indexed("hud", i), r) {
                    o.hud = v;
                }
            }
        })
    });
}

pub fn draw(
    ui: &mut egui::Ui,
    t: &Theme,
    o: &mut Options,
    nav: &mut SettingsNav,
    frame: &NavFrame,
) {
    // Only Appearance shares a row with the preview; the remaining sections
    // use the full content width. Keep preview paint deferred until all edits.
    let min_button = skin_min_width(ui);
    let preview = if let Some((left, right)) = appearance_widths(ui.available_width(), min_button) {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = PREVIEW_GAP;
            ui.allocate_ui_with_layout(
                egui::vec2(left, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(left);
                    appearance(ui, t, o, nav, frame, min_button);
                },
            );
            ui.allocate_ui_with_layout(
                egui::vec2(right, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(right);
                    preview::reserve(ui)
                },
            )
            .inner
        })
        .inner
    } else {
        let sample = preview::reserve(ui);
        ui.add_space(layout::ROW_GAP);
        appearance(ui, t, o, nav, frame, min_button);
        sample
    };
    ui.separator();
    ui.add_space(layout::ROW_GAP);
    layout::described_section(ui, t, "FIELD LAYOUT", "");
    nav.row(n::FIELD);
    layout::row(ui, t, "Width", "", |ui| {
        nav.row_slider(
            frame,
            ui,
            t,
            n::FIELD,
            n::id("width"),
            "NoteField width",
            &mut o.width,
            0.25,
            0.55,
            0.01,
            true,
        )
    });
    nav.row(n::FIELD);
    layout::row(ui, t, "Opacity", "", |ui| {
        nav.row_slider(
            frame,
            ui,
            t,
            n::FIELD,
            n::id("opacity"),
            "NoteField opacity",
            &mut o.opacity,
            0.,
            1.,
            0.01,
            true,
        )
    });
    nav.row(n::FIELD);
    layout::row(ui, t, "Reverse", "", |ui| {
        let mut v = o.reverse;
        let r = ui.checkbox(&mut v, "Downscroll");
        if nav.button(frame, ui, t, n::FIELD, n::id("reverse"), r) {
            o.reverse = !o.reverse;
        }
    });
    ui.separator();
    ui.add_space(layout::ROW_GAP);
    layout::described_section(ui, t, "SCROLLING", "");
    nav.row(n::FIELD);
    layout::row(ui, t, "Scroll mode", "", |ui| {
        c::segmented(ui, |ui| {
            let r = c::segment(ui, "C-Mod", !o.xmod);
            if nav.button(frame, ui, t, n::FIELD, n::id("cmod"), r) {
                o.xmod = false;
            }
            let r = c::segment(ui, "X-Mod", o.xmod);
            if nav.button(frame, ui, t, n::FIELD, n::id("xmod"), r) {
                o.xmod = true;
            }
        })
    });
    nav.row(n::FIELD);
    if o.xmod {
        layout::row(ui, t, "Multiplier", "", |ui| {
            nav.row_slider(
                frame,
                ui,
                t,
                n::FIELD,
                n::id("x-speed"),
                "X multiplier",
                &mut o.x_multiplier,
                0.25,
                10.,
                0.05,
                true,
            )
        });
    } else {
        layout::row(ui, t, "Scroll speed", "", |ui| {
            nav.row_slider(
                frame,
                ui,
                t,
                n::FIELD,
                n::id("c-speed"),
                "C-Mod",
                &mut o.speed,
                150.,
                1200.,
                10.,
                true,
            )
        });
    }
    preview.paint(o);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn appearance_preview_columns_fit_content() {
        for width in [0.0, 320.0, 719.0, 720.0] {
            assert!(appearance_widths(width, 140.0).is_none());
        }
        for width in [850.0, 1024.0, 1920.0] {
            let (left, right) = appearance_widths(width, 140.0).unwrap();
            assert!(left >= skin_grid_width(140.0) && right >= 300.0 && right <= 480.0);
            assert!((left + PREVIEW_GAP + right - width).abs() < 0.01);
        }
        assert!(appearance_widths(720.0, 110.0).is_some());
    }
    #[test]
    fn skin_rows_keep_all_stable_ids_and_classic_first_in_arrow() {
        let rows: Vec<_> = skin_rows(true).collect();
        assert_eq!(
            rows,
            vec![
                [
                    Some(Style::BlockFlat),
                    Some(Style::CircleFlat),
                    Some(Style::Classic)
                ],
                [
                    Some(Style::BlockLayered),
                    Some(Style::CircleLayered),
                    Some(Style::Arrow)
                ],
                [
                    Some(Style::BlockOutline),
                    Some(Style::CircleOutline),
                    Some(Style::ArrowLayered)
                ],
                [None, Some(Style::CircleOrbit), Some(Style::ArrowOutline)],
            ]
        );
        for wide in [true, false] {
            let mut indices: Vec<_> = skin_rows(wide)
                .flatten()
                .flatten()
                .map(|v| skin_choice(v).0)
                .collect();
            indices.sort_unstable();
            assert_eq!(indices, (0..Style::CHOICES.len()).collect::<Vec<_>>());
        }
        let narrow: Vec<_> = skin_rows(false).flatten().flatten().collect();
        assert_eq!(
            narrow,
            SKIN_GROUPS
                .into_iter()
                .flatten()
                .copied()
                .collect::<Vec<_>>()
        );
        assert_eq!(skin_choice(Style::Classic), (10, "Classic"));
    }
    #[test]
    fn skin_width_accounts_for_actual_font_and_padding() {
        egui::__run_test_ui(|ui| {
            for font_size in [13.0, 15.0, 20.0] {
                ui.style_mut().text_styles.insert(
                    egui::TextStyle::Button,
                    egui::FontId::proportional(font_size),
                );
                for padding in [8.0, 12.0, 16.0] {
                    ui.spacing_mut().button_padding.x = padding;
                    let min = skin_min_width(ui);
                    let max_text = Style::CHOICES
                        .iter()
                        .map(|(_, label)| skin_label(ui, label).size().x)
                        .fold(0.0_f32, f32::max);
                    assert_eq!(
                        min,
                        (max_text + 2.0 * (padding + SKIN_BORDER))
                            .ceil()
                            .max(ui.spacing().interact_size.x)
                    );
                    for (_, label) in Style::CHOICES {
                        assert!(
                            min >= skin_label(ui, label).size().x + 2.0 * (padding + SKIN_BORDER)
                        );
                    }
                }
            }
        });
    }
    #[test]
    fn stacked_skin_buttons_keep_full_label_width() {
        egui::__run_test_ui(|ui| {
            let min = skin_min_width(ui);
            ui.allocate_ui_with_layout(
                egui::vec2(min * 0.75, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(min * 0.75);
                    let mut count = 0;
                    skin_grid(ui, min, |ui, row, width| {
                        assert_eq!(row.len(), 1);
                        assert_eq!(width, min);
                        let label = skin_choice(row[0].unwrap()).1;
                        let r = skin_button(ui, label, false, width);
                        assert!(
                            r.rect.width() + 0.01
                                >= skin_label(ui, label).size().x + 2.0 * skin_inset(ui)
                        );
                        count += 1;
                    });
                    assert_eq!(count, Style::CHOICES.len());
                },
            );
        });
    }
    #[test]
    fn native_skin_buttons_align_and_fit() {
        egui::__run_test_ui(|ui| {
            ui.spacing_mut().interact_size.y = 32.0;
            ui.spacing_mut().button_padding = egui::vec2(12.0, 7.0);
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(15.0));
            let min = skin_min_width(ui);
            let mut rects = Vec::new();
            ui.allocate_ui_with_layout(
                egui::vec2(skin_grid_width(min) + 30.0, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(skin_grid_width(min) + 30.0);
                    skin_grid(ui, min, |ui, row, width| {
                        let mut rect_row = Vec::new();
                        for cell in row {
                            if let Some(v) = *cell {
                                let label = skin_choice(v).1;
                                let r = skin_button(ui, label, false, width);
                                assert!(
                                    r.rect.width() + 0.01
                                        >= skin_label(ui, label).size().x + 2.0 * skin_inset(ui)
                                );
                                rect_row.push(Some(r.rect));
                            } else {
                                ui.allocate_space(egui::vec2(
                                    width,
                                    super::super::super::qds::widgets::TOOLBAR_HEIGHT,
                                ));
                                rect_row.push(None);
                            }
                        }
                        rects.push(rect_row);
                    });
                },
            );
            assert_eq!(rects.len(), 4);
            assert!(rects[3][0].is_none());
            let first = rects[0][0].unwrap();
            assert!((first.width() - min).abs() <= 1.0);
            for row in &rects {
                let y = row.iter().flatten().next().unwrap().top();
                for (col, r) in row.iter().enumerate() {
                    if let Some(r) = r {
                        assert!((r.height() - 36.0).abs() <= 1.0);
                        assert!((r.width() - first.width()).abs() <= 1.0);
                        assert!((r.top() - y).abs() <= 1.0);
                        assert!(
                            (r.left() - first.left() - col as f32 * (first.width() + SKIN_GAP))
                                .abs()
                                <= 1.0
                        );
                    }
                }
            }
        });
    }
}
