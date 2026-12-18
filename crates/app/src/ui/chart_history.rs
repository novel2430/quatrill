//! One chart, all historical attempts; no replay payloads are loaded here.
use crate::ui::qds::table::{MetricColumns, metric_clip};
use egui_sdl3::egui::{self, RichText, Vec2};
use std::collections::{BTreeSet, HashSet};
mod progression;
use super::{
    history_nav as hn,
    navigation::{controller::*, menu as nm},
    preview::ResultArt,
    qds::theme::Theme,
    scores::{Action, playable, replay_button},
};
use crate::scores::{HistoryRecord, Store, rate_key};

// Match the history header to actual virtualized row geometry (including scrollbar).
#[derive(Clone, Copy)]
struct Columns {
    title_end: f32,
    grade: f32,
    wife3: f32,
    combo: f32,
    cell_width: f32,
}
fn columns(rect: egui::Rect) -> Columns {
    // Reserve the replay hit target and use equal-width metric cells.
    // Both the header and the row use the same center anchors.
    let right = (rect.right() - 38.0).max(rect.left() + 1.0);
    let width = (right - rect.left()).max(1.0);
    let metric_right = right - (width * 0.04).min(10.0);
    let cell_width = (width * 0.24).min(104.0);
    let mut metrics = MetricColumns::new(metric_right, cell_width);
    let combo = metrics.take();
    let wife3 = metrics.take();
    let grade = metrics.take();
    let title_end = (grade - cell_width * 0.5 - 8.0).max(rect.left() + 10.0);
    Columns {
        title_end,
        grade,
        wife3,
        combo,
        cell_width,
    }
}

fn history_header(ui: &egui::Ui, t: &Theme, rect: egui::Rect, c: Columns) {
    let p = ui.painter_at(rect);
    let y = rect.center().y;
    let font = egui::FontId::proportional(12.0);
    let left = rect.left() + 10.0;
    p.with_clip_rect(egui::Rect::from_min_max(
        egui::pos2(left, rect.top()),
        egui::pos2(c.title_end, rect.bottom()),
    ))
    .text(
        egui::pos2(left, y),
        egui::Align2::LEFT_CENTER,
        "PLAYED AT / RATE",
        font.clone(),
        t.muted,
    );
    for (x, label) in [(c.grade, "GRADE"), (c.wife3, "WIFE3"), (c.combo, "COMBO")] {
        p.with_clip_rect(metric_clip(rect, c.cell_width, x)).text(
            egui::pos2(x, y),
            egui::Align2::CENTER_CENTER,
            label,
            font.clone(),
            t.muted,
        );
    }
}

pub struct Screen {
    id: String,
    rows: Vec<HistoryRecord>,
    rate: Option<i64>,
    rates: Vec<i64>,
    error: Option<String>,
    art: Option<ResultArt>,
    scroll: f32,
    viewport: usize,
}
impl Screen {
    pub fn new(id: String, rate: f64, db: Option<&Store>, art: Option<ResultArt>) -> Self {
        let result = db
            .ok_or_else(|| "Score database unavailable".to_string())
            .and_then(|db| db.chart_history(&id));
        let (rows, error) = match result {
            Ok(r) => (r, None),
            Err(e) => (vec![], Some(e)),
        };
        let rates = rows
            .iter()
            .map(|r| r.rate_key)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        Self {
            id,
            rows,
            rate: Some(rate_key(rate)),
            rates,
            error,
            art,
            scroll: 0.0,
            viewport: 1,
        }
    }
    pub fn suspend(&mut self) {
        if let Some(art) = self.art.as_mut() {
            art.suspend();
        }
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn reload(&mut self, db: Option<&Store>) {
        let rate = self.rate;
        let art = self.art.take();
        let mut fresh = Self::new(self.id.clone(), 1.0, db, art);
        if fresh.error.is_some() {
            self.error = fresh.error;
            self.art = fresh.art;
            return;
        }
        fresh.rate = rate;
        fresh.scroll = self.scroll;
        fresh.viewport = self.viewport;
        *self = fresh;
    }
    pub fn draw(
        &mut self,
        root: &mut egui::Ui,
        t: &Theme,
        available: &HashSet<String>,
        nav: &mut hn::HistoryMenu,
        frame: &mut NavFrame,
    ) -> Option<Action> {
        let mut action = None;
        if let Some(art) = self.art.as_mut() {
            art.poll(root.ctx());
            if art.loading() {
                root.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(33));
            }
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(t.background)
                    .inner_margin(egui::Margin::same(20)),
            )
            .show_inside(root, |ui| {
                // Snapshot the filter for this frame, so the header and list always agree.
                let rate = self.rate;
                let visible: Vec<_> = self
                    .rows
                    .iter()
                    .filter(|r| rate.is_none_or(|key| r.rate_key == key))
                    .collect();
                // PB only within one rate AND scoring version. Mixed groups have no single PB.
                let comparable = rate.is_some()
                    && visible.first().is_some_and(|first| {
                        visible
                            .iter()
                            .all(|r| r.engine_version == first.engine_version)
                    });
                let best = if comparable {
                    visible.iter().copied().max_by(|a, b| {
                        a.accuracy
                            .total_cmp(&b.accuracy)
                            .then(a.combo.cmp(&b.combo))
                            .then(b.id.cmp(&a.id))
                    })
                } else {
                    None
                };
                // Keep the same compact metric components as Scores, but give
                // each metric more breathing room and reserve a right-aligned art slot.
                let header = |ui: &mut egui::Ui| {
                    let title_width = (ui.available_width() - 320.0).clamp(120.0, 360.0);
                    ui.vertical(|ui| {
                        ui.set_max_width(title_width);
                        if let Some(r) = self.rows.first() {
                            ui.heading(&r.title);
                            ui.label(
                                RichText::new(format!("{} · {}", r.artist, r.difficulty))
                                    .color(t.muted),
                            );
                        } else {
                            ui.heading("No recorded attempts");
                        }
                    });
                    ui.add_space(20.0);
                    super::qds::metric::inline(ui, t, "ATTEMPTS", visible.len());
                    ui.add_space(24.0);
                    super::qds::metric::inline(
                        ui,
                        t,
                        "PERSONAL BEST",
                        best.map(|b| format!("{:.2}%", b.accuracy))
                            .unwrap_or_else(|| "—".into()),
                    );
                    ui.add_space(24.0);
                    super::qds::metric::inline(
                        ui,
                        t,
                        "BEST COMBO",
                        if comparable {
                            visible
                                .iter()
                                .map(|r| r.combo)
                                .max()
                                .map(|n| n.to_string())
                                .unwrap_or_else(|| "—".into())
                        } else {
                            "—".into()
                        },
                    );
                };
                let texture = self.art.as_ref().and_then(|a| a.texture.as_ref());
                let loading = self.art.as_ref().is_some_and(ResultArt::loading);
                let width = ui.available_width();
                let art_width = (width * 0.25).min(240.0);
                let draw_art = |ui: &mut egui::Ui| {
                    if let Some(tex) = texture {
                        let size = tex.size();
                        let scale =
                            (art_width / size[0].max(1) as f32).min(70.0 / size[1].max(1) as f32);
                        ui.add(egui::Image::new((
                            tex.id(),
                            Vec2::new(size[0] as f32 * scale, size[1] as f32 * scale),
                        )));
                    } else if loading {
                        ui.label(RichText::new("Loading artwork…").size(11.0).color(t.muted));
                    }
                };
                if (texture.is_some() || loading) && width >= 640.0 {
                    ui.horizontal(|ui| {
                        let left =
                            (width - art_width - 24.0 - ui.spacing().item_spacing.x).max(1.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(left, 0.0),
                            egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true),
                            |ui| {
                                ui.set_max_width(left);
                                header(ui);
                            },
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), draw_art);
                    });
                } else {
                    ui.horizontal_wrapped(header);
                    if texture.is_some() || loading {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), draw_art);
                    }
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    nav.row(nm::FILTERS);
                    let response = ui.selectable_label(self.rate.is_none(), "All rates");
                    nav.track(
                        frame,
                        ui,
                        t,
                        nm::FILTERS,
                        hn::rate_id(None),
                        TargetKind::Button,
                        Action::Rate(None),
                        &response,
                        false,
                    );
                    for &key in &self.rates {
                        let response = ui.selectable_label(
                            self.rate == Some(key),
                            format!("{:.2}x", key as f64 / 1000.0),
                        );
                        nav.track(
                            frame,
                            ui,
                            t,
                            nm::FILTERS,
                            hn::rate_id(Some(key)),
                            TargetKind::Button,
                            Action::Rate(Some(key)),
                            &response,
                            false,
                        );
                    }
                    if let Some(key) = self.rate.filter(|key| !self.rates.contains(key)) {
                        ui.label(format!("{:.2}x (no records)", key as f64 / 1000.0));
                    }
                });
                if visible.is_empty() {
                    ui.label("No records for this rate.");
                    return;
                }
                ui.add_space(8.0);
                let (header_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width().max(1.0), 26.0),
                    egui::Sense::hover(),
                );
                let mut anchors = None;
                let old = ui.spacing().item_spacing.y;
                ui.spacing_mut().item_spacing.y = 0.0;
                let reserved = progression::reserved_height(
                    ui.available_width(),
                    ui.available_height(),
                    visible.iter().filter(|r| r.accuracy.is_finite()).count(),
                );
                let viewport = (ui.available_height() - reserved).max(1.0);
                self.viewport = (viewport / 54.0).floor().max(1.0) as usize;
                let mut area = egui::ScrollArea::vertical()
                    .id_salt(("chart-history", &self.id, rate))
                    .auto_shrink([false, false])
                    .max_height(viewport)
                    .content_margin(egui::Margin::ZERO);
                if nav.reveal {
                    if let Some(f) = frame.active().filter(|f| f.group == nm::LIST) {
                        area = area.vertical_scroll_offset(nm::reveal_offset(
                            self.scroll,
                            f.slot.row,
                            visible.len(),
                            54.0,
                            viewport,
                        ));
                    }
                }
                let output = area.show_rows(ui, 54.0, visible.len(), |ui, range| {
                    for pos in range {
                        let r = visible[pos];
                        let (rect, alloc) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width().max(1.0), 54.0),
                            egui::Sense::hover(),
                        );
                        let right = (rect.right() - 38.0).max(rect.left() + 1.0);
                        let body =
                            egui::Rect::from_min_max(rect.min, egui::pos2(right, rect.bottom()));
                        let resp =
                            ui.interact(body, alloc.id.with("details"), egui::Sense::click());
                        let p = ui.painter_at(rect);
                        // Keep the replay column inside the visual row, but not the details hit target.
                        if ui.rect_contains_pointer(rect) {
                            p.rect_filled(rect, 0, t.hover);
                        }
                        let c = columns(rect);
                        anchors.get_or_insert(c);
                        let left = rect.left() + 10.0;
                        let y = rect.center().y;
                        let text = p.with_clip_rect(egui::Rect::from_min_max(
                            egui::pos2(left, rect.top()),
                            egui::pos2(c.title_end, rect.bottom()),
                        ));
                        text.text(
                            egui::pos2(left, rect.top() + 9.0),
                            egui::Align2::LEFT_TOP,
                            &r.date,
                            egui::FontId::proportional(14.0),
                            t.text,
                        );
                        text.text(
                            egui::pos2(left, rect.top() + 29.0),
                            egui::Align2::LEFT_TOP,
                            format!(
                                "{:.2}x{}",
                                r.rate,
                                if best.is_some_and(|b| b.id == r.id) {
                                    " · Personal best"
                                } else {
                                    ""
                                }
                            ),
                            egui::FontId::proportional(12.0),
                            t.muted,
                        );
                        p.with_clip_rect(metric_clip(rect, c.cell_width, c.grade))
                            .text(
                                egui::pos2(c.grade, y),
                                egui::Align2::CENTER_CENTER,
                                &r.grade,
                                egui::FontId::proportional(14.0),
                                t.muted,
                            );
                        p.with_clip_rect(metric_clip(rect, c.cell_width, c.wife3))
                            .text(
                                egui::pos2(c.wife3, y),
                                egui::Align2::CENTER_CENTER,
                                format!("{:.2}%", r.accuracy),
                                egui::FontId::proportional(14.0),
                                if best.is_some_and(|b| b.id == r.id) {
                                    t.accent
                                } else {
                                    t.text
                                },
                            );
                        p.with_clip_rect(metric_clip(rect, c.cell_width, c.combo))
                            .text(
                                egui::pos2(c.combo, y),
                                egui::Align2::CENTER_CENTER,
                                r.combo.to_string(),
                                egui::FontId::proportional(14.0),
                                t.text,
                            );
                        if pos > 0 {
                            let y = rect.top() + 0.5;
                            p.line_segment(
                                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                                egui::Stroke::new(1.0_f32, t.border),
                            );
                        }
                        let replay_rect = egui::Rect::from_min_size(
                            egui::pos2(right + 2.0, y - 17.0),
                            Vec2::new(34.0, 34.0),
                        );
                        if replay_button(
                            ui,
                            t,
                            replay_rect,
                            alloc.id.with("replay"),
                            playable(r, available),
                        ) {
                            nav.click(
                                hn::replay_id(r),
                                Action::Replay(r.id, r.chart_id.clone(), r.rate),
                            );
                        } else if resp.clicked() {
                            nav.click(hn::body_id(r, false), Action::Details(r.id));
                        }
                        hn::paint_row(ui, t, frame, r, false, body, Some(replay_rect));
                    }
                });
                self.scroll = output.state.offset.y;
                history_header(
                    ui,
                    t,
                    header_rect,
                    anchors.unwrap_or_else(|| columns(output.inner_rect)),
                );
                if let Some(r) = progression::draw(ui, t, &visible, best, reserved) {
                    nav.click(hn::body_id(r, false), Action::Details(r.id));
                }
                ui.spacing_mut().item_spacing.y = old;
            });
        let visible: Vec<_> = self
            .rows
            .iter()
            .filter(|r| self.rate.is_none_or(|k| r.rate_key == k))
            .collect();
        let rows = hn::Rows {
            records: &visible,
            songs: false,
            available,
            viewport: self.viewport,
        };
        match hn::action(nav.finish(frame, nm::LIST, None, Some(&rows))) {
            Some(Action::Rate(rate)) => {
                self.rate = rate;
                self.scroll = 0.0;
                root.ctx().request_repaint();
                if let Some(r) = self
                    .rows
                    .iter()
                    .find(|r| rate.is_none_or(|k| r.rate_key == k))
                {
                    nav.outcome(ActionOutcome {
                        page: (),
                        focus: FocusTransition::Item(hn::body_id(r, false)),
                    });
                }
            }
            other => action = other,
        }
        if nav.reveal || nav.transition.is_some() {
            root.ctx().request_repaint();
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_columns_keep_separate_metrics() {
        for width in [240.0, 400.0, 640.0, 1200.0] {
            let rect = egui::Rect::from_min_size(egui::pos2(10.0, 0.0), Vec2::new(width, 54.0));
            let c = columns(rect);
            assert!(c.title_end > rect.left() + 10.0);
            assert!(c.title_end < c.grade && c.grade < c.wife3 && c.wife3 < c.combo);
            assert!(c.combo + c.cell_width * 0.5 < rect.right() - 38.0);
            assert!(((c.wife3 - c.grade) - c.cell_width).abs() < 0.001);
            assert!(((c.combo - c.wife3) - c.cell_width).abs() < 0.001);
            assert!(c.title_end < metric_clip(rect, c.cell_width, c.grade).left());
            assert!(
                metric_clip(rect, c.cell_width, c.grade).right()
                    < metric_clip(rect, c.cell_width, c.wife3).left()
            );
            assert!(
                metric_clip(rect, c.cell_width, c.wife3).right()
                    < metric_clip(rect, c.cell_width, c.combo).left()
            );
        }
    }
}
