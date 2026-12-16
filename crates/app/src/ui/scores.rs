//! P3-R02 history browser. Only summaries are cached, with virtualized rows.
use super::qds::theme::Theme;
use super::{
    history_nav as hn,
    navigation::{controller::*, menu as nm},
};
use super::{qds::icons::Icon, qds::widgets as qw};
use crate::scores::{HistoryRecord, HistorySnapshot, Store};
use crate::ui::qds::table::{MetricColumns, metric_clip};
use std::collections::HashSet;
#[derive(Clone, Debug)]
pub enum Action {
    Back,
    Settings,
    Reload,
    Tab(bool),
    Search,
    Clear,
    Rate(Option<i64>),
    Chart(String, f64),
    Details(i64),
    Replay(i64, String, f64),
    Play(String, f64),
    GoToSong(String, f64),
}
pub fn playable(r: &HistoryRecord, available: &HashSet<String>) -> bool {
    available.contains(&r.chart_id)
        && r.engine_version == crate::scores::ENGINE_VERSION
        && (0.5..=2.0).contains(&r.rate)
}
pub fn replay_button(
    ui: &mut egui::Ui,
    t: &Theme,
    rect: egui::Rect,
    id: egui::Id,
    enabled: bool,
) -> bool {
    qw::cell_icon(
        ui,
        t,
        rect,
        id,
        Icon::Play,
        enabled,
        if enabled {
            "Watch replay"
        } else {
            "Replay unavailable: missing chart/audio or incompatible scoring version"
        },
    )
    .clicked()
        && enabled
}

use super::search::FuzzyQuery;
use egui_sdl3::egui::{self, RichText, Vec2};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Records,
    Songs,
}
#[derive(Default)]
struct View {
    query: String,
    visible: Vec<usize>,
    selected: Option<i64>,
    reset_scroll: bool,
    scroll: f32,
    viewport: usize,
    active: Option<NavId>,
}
#[derive(Default)]
pub(super) struct Memory {
    snapshot: HistorySnapshot,
    records: View,
    songs: View,
    tab: Tab,
    loaded: bool,
    has_snapshot: bool,
    error: Option<String>,
}
#[derive(Default)]
pub struct Screen {
    pub(super) memory: Memory,
    pub search_focus: bool,
    pub search_request: bool,
    pub search_finish: Option<bool>,
}

fn filter(snapshot: &HistorySnapshot, tab: Tab, query: &str) -> Vec<usize> {
    let count = match tab {
        Tab::Records => snapshot.records.len(),
        Tab::Songs => snapshot.songs.len(),
    };
    if query.trim().is_empty() {
        return (0..count).collect();
    }
    let mut query = FuzzyQuery::new(query);
    (0..count)
        .filter(|&i| {
            let r = match tab {
                Tab::Records => &snapshot.records[i],
                Tab::Songs => &snapshot.records[snapshot.songs[i].latest],
            };
            query.matches(&format!("{} {} {}", r.title, r.artist, r.difficulty))
        })
        .collect()
}

// Equal-width metric cells, with the same center anchors for headers and rows.
// Retain the existing responsive visibility rules and reserve space for song metadata.
#[derive(Clone, Copy)]
struct Columns {
    title_right: f32,
    cell_width: f32,
    difficulty: f32,
    rate: Option<f32>,
    msd: Option<f32>,
    combo: Option<f32>,
    plays: Option<f32>,
    grade: f32,
    latest: f32,
    best: Option<f32>,
}
fn columns(rect: egui::Rect, tab: Tab) -> Columns {
    let w = rect.width().max(0.0);
    let show_best = tab == Tab::Songs && w >= 400.0;
    let show_combo = tab == Tab::Records && w >= 640.0;
    let show_plays = tab == Tab::Songs && w >= 560.0;
    let show_msd = w >= 740.0;
    let show_rate = w >= 510.0;
    let count = 3 + [show_best, show_combo, show_plays, show_msd, show_rate]
        .into_iter()
        .filter(|&show| show)
        .count();
    let cell_width = (w * 0.70 / count as f32).min(104.0);
    let mut metrics = MetricColumns::new(rect.right() - (w * 0.04).min(12.0), cell_width);
    let mut take = || metrics.take();
    let best = show_best.then(&mut take);
    let latest = take();
    let grade = take();
    let combo = show_combo.then(&mut take);
    let plays = show_plays.then(&mut take);
    let msd = show_msd.then(&mut take);
    let rate = show_rate.then(&mut take);
    let difficulty = take();
    let title_right = (metrics.remaining_right() - 8.0).max(rect.left());
    Columns {
        title_right,
        cell_width,
        difficulty,
        rate,
        msd,
        combo,
        plays,
        grade,
        latest,
        best,
    }
}

fn body_rect(mut rect: egui::Rect, tab: Tab) -> egui::Rect {
    if tab == Tab::Records {
        rect.max.x = (rect.right() - 38.0).max(rect.left() + 1.0);
    }
    rect
}
fn header(ui: &egui::Ui, t: &Theme, rect: egui::Rect, c: Columns, tab: Tab) {
    let p = ui.painter_at(rect);
    let y = rect.center().y;
    let font = egui::FontId::proportional(12.0);
    let left = (rect.left() + 12.0).min(c.title_right);
    p.with_clip_rect(egui::Rect::from_min_max(
        egui::pos2(left, rect.top()),
        egui::pos2(c.title_right, rect.bottom()),
    ))
    .text(
        egui::pos2(left, y),
        egui::Align2::LEFT_CENTER,
        if tab == Tab::Records {
            "SONG / PLAYED AT"
        } else {
            "SONG / LAST PLAYED"
        },
        font.clone(),
        t.muted,
    );
    for (x, label) in [
        (Some(c.difficulty), "DIFFICULTY"),
        (c.rate, "RATE"),
        (c.msd, "MSD"),
        (c.combo, "COMBO"),
        (c.plays, "PLAYS"),
        (Some(c.grade), "GRADE"),
        (
            Some(c.latest),
            if tab == Tab::Records {
                "WIFE3"
            } else {
                "LATEST"
            },
        ),
        (c.best, "BEST"),
    ] {
        if let Some(x) = x {
            p.with_clip_rect(metric_clip(rect, c.cell_width, x)).text(
                egui::pos2(x, y),
                egui::Align2::CENTER_CENTER,
                label,
                font.clone(),
                t.muted,
            );
        }
    }
}
fn row(
    ui: &mut egui::Ui,
    t: &Theme,
    r: &HistoryRecord,
    best: Option<&HistoryRecord>,
    attempts: Option<usize>,
    tab: Tab,
    selected: bool,
    separator_above: bool,
    can_replay: bool,
) -> (egui::Response, Columns, bool) {
    let (full, allocation) = ui.allocate_exact_size(
        Vec2::new(ui.available_width().max(1.0), 58.0),
        egui::Sense::hover(),
    );
    let rect = body_rect(full, tab);
    let response = ui.interact(rect, allocation.id.with("body"), egui::Sense::click());
    let p = ui.painter_at(full);
    let c = columns(rect, tab);
    // Paint the full row, including the independent replay button column.
    p.rect_filled(
        full,
        0,
        if selected {
            t.selected
        } else if ui.rect_contains_pointer(full) {
            t.hover
        } else {
            t.background
        },
    );
    if selected {
        p.rect_filled(
            egui::Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height())),
            0,
            t.focus,
        );
    }
    let left = (rect.left() + 12.0).min(c.title_right);
    let clip = egui::Rect::from_min_max(
        egui::pos2(left, rect.top()),
        egui::pos2((c.title_right - 10.0).max(left), rect.bottom()),
    );
    let text = p.with_clip_rect(clip);
    text.text(
        egui::pos2(left, rect.top() + 5.0),
        egui::Align2::LEFT_TOP,
        if r.title.is_empty() {
            "Untitled"
        } else {
            &r.title
        },
        egui::FontId::proportional(16.0),
        t.text,
    );
    text.text(
        egui::pos2(left, rect.top() + 25.0),
        egui::Align2::LEFT_TOP,
        &r.artist,
        egui::FontId::proportional(12.0),
        t.muted,
    );
    text.text(
        egui::pos2(left, rect.top() + 41.0),
        egui::Align2::LEFT_TOP,
        format!("{} · {:.2}x", r.date, r.rate),
        egui::FontId::proportional(11.0),
        t.muted,
    );
    let metric = |x: Option<f32>, value: &str, color| {
        if let Some(x) = x {
            p.with_clip_rect(metric_clip(rect, c.cell_width, x)).text(
                egui::pos2(x, rect.center().y),
                egui::Align2::CENTER_CENTER,
                value,
                egui::FontId::proportional(14.0),
                color,
            );
        }
    };
    metric(Some(c.difficulty), &r.difficulty, t.text);
    metric(c.rate, &format!("{:.2}x", r.rate), t.muted);
    metric(
        c.msd,
        &r.msd
            .map(|m| format!("{m:.2}"))
            .unwrap_or_else(|| "—".into()),
        t.muted,
    );
    metric(c.combo, &r.combo.to_string(), t.text);
    metric(
        c.plays,
        &attempts.map(|n| n.to_string()).unwrap_or_default(),
        t.muted,
    );
    metric(Some(c.grade), &r.grade, t.muted);
    metric(Some(c.latest), &format!("{:.2}%", r.accuracy), t.text);
    if let Some(b) = best {
        metric(c.best, &format!("{:.2}%", b.accuracy), t.accent);
    }
    // Keep the entire stroke inside the row clip. Only draw between entries,
    // including when the previous row is outside the virtualized viewport.
    if separator_above {
        let y = rect.top() + 0.5;
        p.line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(full.right(), y)],
            egui::Stroke::new(1.0_f32, t.border),
        );
    }
    let tip = format!(
        "{}\n{} · {} · {:.2}x\n{}\n{} · {:.2}% · {} combo{}",
        r.title,
        r.artist,
        r.difficulty,
        r.rate,
        r.date,
        r.grade,
        r.accuracy,
        r.combo,
        best.map(|b| format!(
            "\nBest at latest rate/scoring version: {:.2}% · {} plays",
            b.accuracy,
            attempts.unwrap_or(0)
        ))
        .unwrap_or_default()
    );
    let replay = tab == Tab::Records
        && replay_button(
            ui,
            t,
            egui::Rect::from_min_size(
                egui::pos2(rect.right() + 2.0, full.center().y - 17.0),
                Vec2::new(34.0, 34.0),
            ),
            allocation.id.with("replay"),
            can_replay,
        );
    (response.on_hover_text(tip), c, replay)
}
impl Memory {
    pub(super) fn invalidate(&mut self) {
        self.loaded = false;
    }
}
impl Screen {
    pub fn invalidate(&mut self) {
        self.memory.invalidate();
    }
    pub(super) fn reset_input(&mut self) {
        self.search_focus = false;
        self.search_request = false;
        self.search_finish = None;
    }
    fn reload(&mut self, db: Option<&Store>, toasts: &mut super::qds::toast::Toasts) {
        self.memory.loaded = true;
        match db
            .ok_or_else(|| "Score database unavailable".to_string())
            .and_then(Store::history)
        {
            Ok(snapshot) => {
                self.memory.snapshot = snapshot;
                self.memory.has_snapshot = true;
                self.memory.error = None;
            }
            Err(e) => {
                toasts.error("Unable to load scores.", &e);
                self.memory.error = Some(e);
            }
        }
        self.memory.records.visible = filter(
            &self.memory.snapshot,
            Tab::Records,
            &self.memory.records.query,
        );
        self.memory.songs.visible =
            filter(&self.memory.snapshot, Tab::Songs, &self.memory.songs.query);
    }
    pub fn draw(
        &mut self,
        root: &mut egui::Ui,
        t: &Theme,
        db: Option<&Store>,
        available: &HashSet<String>,
        nav: &mut hn::HistoryMenu,
        frame: &mut NavFrame,
        toasts: &mut super::qds::toast::Toasts,
    ) -> Option<Action> {
        let mut action = None;
        if !self.memory.loaded {
            self.reload(db, toasts);
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(t.background)
                    .inner_margin(egui::Margin::same(20)),
            )
            .show_inside(root, |ui| {
                ui.horizontal_wrapped(|ui| {
                    super::qds::metric::inline(
                        ui,
                        t,
                        "TOTAL RECORDS",
                        if self.memory.has_snapshot {
                            self.memory.snapshot.records.len().to_string()
                        } else {
                            "—".into()
                        },
                    );
                    super::qds::metric::inline(
                        ui,
                        t,
                        "CHARTS PLAYED",
                        if self.memory.has_snapshot {
                            self.memory.snapshot.songs.len().to_string()
                        } else {
                            "—".into()
                        },
                    );
                });
                ui.add_space(6.0);
                let tab = self.memory.tab;
                let view = match tab {
                    Tab::Records => &mut self.memory.records,
                    Tab::Songs => &mut self.memory.songs,
                };
                ui.horizontal(|ui| {
                    qw::glyph(ui, t, Icon::Search);
                    let hint = if tab == Tab::Records {
                        "Search records..."
                    } else {
                        "Search songs..."
                    };
                    let search_width = ui.available_width().mul_add(0.65, 0.0).max(1.0);
                    let edit = qw::toolbar_text_edit(
                        ui,
                        search_width,
                        egui::TextEdit::singleline(&mut view.query)
                            .id(egui::Id::new(("scores-search", tab == Tab::Songs)))
                            .hint_text(hint),
                    );
                    let changed = edit.changed();
                    nav.row(nm::FILTERS);
                    nav.track(
                        frame,
                        ui,
                        t,
                        nm::FILTERS,
                        NavId::fixed("scores.search"),
                        TargetKind::Search,
                        Action::Search,
                        &edit,
                        false,
                    );
                    if self.search_finish.is_some() {
                        edit.surrender_focus();
                        self.search_focus = false;
                        self.search_request = false;
                    } else if self.search_request {
                        edit.request_focus();
                        self.search_request = false;
                        self.search_focus = true;
                    } else {
                        self.search_focus = edit.has_focus();
                    }
                    let clear = qw::icon_button(ui, t, Icon::Close, "Clear search", true);
                    nav.track(
                        frame,
                        ui,
                        t,
                        nm::FILTERS,
                        NavId::fixed("scores.clear"),
                        TargetKind::Button,
                        Action::Clear,
                        &clear,
                        false,
                    );
                    if changed {
                        view.visible = filter(&self.memory.snapshot, tab, &view.query);
                        view.reset_scroll = true;
                    }
                    ui.label(
                        RichText::new(if self.memory.has_snapshot {
                            format!("{} shown", view.visible.len())
                        } else {
                            "—".into()
                        })
                        .color(t.muted)
                        .size(12.0),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    nav.row(nm::FILTERS);
                    for (choice, label, id) in [
                        (Tab::Records, "Records", "scores.records"),
                        (Tab::Songs, "Songs", "scores.songs"),
                    ] {
                        let response = ui.selectable_label(tab == choice, label);
                        nav.track(
                            frame,
                            ui,
                            t,
                            nm::FILTERS,
                            NavId::fixed(id),
                            TargetKind::Button,
                            Action::Tab(choice == Tab::Songs),
                            &response,
                            false,
                        );
                    }
                    ui.label(
                        RichText::new(if tab == Tab::Records {
                            "Newest first"
                        } else {
                            "Last played"
                        })
                        .color(t.muted)
                        .size(12.0),
                    );
                });
                let (header_rect, _) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width().max(1.0), 26.0),
                    egui::Sense::hover(),
                );
                if view.visible.is_empty() {
                    header(
                        ui,
                        t,
                        header_rect,
                        columns(body_rect(header_rect, tab), tab),
                        tab,
                    );
                    ui.add_space(18.0);
                    ui.label(if self.memory.error.is_some() {
                        "—"
                    } else if view.query.trim().is_empty() {
                        "No saved scores yet."
                    } else {
                        "No matching scores."
                    });
                    return;
                }
                let mut area = egui::ScrollArea::vertical()
                    .id_salt(("scores-rows", tab == Tab::Songs))
                    .auto_shrink([false, false])
                    .content_margin(egui::Margin::ZERO);
                let viewport = ui.available_height().max(1.0);
                view.viewport = (viewport / 58.0).floor().max(1.0) as usize;
                if view.reset_scroll {
                    area = area.vertical_scroll_offset(0.0);
                    view.reset_scroll = false;
                }
                if nav.reveal {
                    if let Some(f) = frame.active().filter(|f| f.group == nm::LIST) {
                        area = area.vertical_scroll_offset(nm::reveal_offset(
                            view.scroll,
                            f.slot.row,
                            view.visible.len(),
                            58.0,
                            viewport,
                        ));
                    }
                }
                let mut anchors = None;
                // Contiguous rows share one internal divider; leave global QDS spacing alone.
                let old_spacing_y = ui.spacing().item_spacing.y;
                ui.spacing_mut().item_spacing.y = 0.0;
                let output = area.show_rows(ui, 58.0, view.visible.len(), |ui, range| {
                    for pos in range {
                        let i = view.visible[pos];
                        let (r, best, count) = match tab {
                            Tab::Records => (&self.memory.snapshot.records[i], None, None),
                            Tab::Songs => {
                                let s = &self.memory.snapshot.songs[i];
                                (
                                    &self.memory.snapshot.records[s.latest],
                                    Some(&self.memory.snapshot.records[s.best]),
                                    Some(s.attempts),
                                )
                            }
                        };
                        let (response, c, replay) = row(
                            ui,
                            t,
                            r,
                            best,
                            count,
                            tab,
                            view.selected == Some(r.id),
                            pos > 0,
                            playable(r, available),
                        );
                        anchors.get_or_insert(c);
                        let replay_rect = (tab == Tab::Records).then(|| {
                            egui::Rect::from_min_size(
                                egui::pos2(
                                    response.rect.right() + 2.0,
                                    response.rect.center().y - 17.0,
                                ),
                                Vec2::new(34.0, 34.0),
                            )
                        });
                        hn::paint_row(
                            ui,
                            t,
                            frame,
                            r,
                            tab == Tab::Songs,
                            response.rect,
                            replay_rect,
                        );
                        if replay {
                            view.selected = Some(r.id);
                            nav.click(
                                hn::replay_id(r),
                                Action::Replay(r.id, r.chart_id.clone(), r.rate),
                            );
                        } else if response.clicked() {
                            view.selected = Some(r.id);
                            self.search_focus = false;
                            nav.click(
                                hn::body_id(r, tab == Tab::Songs),
                                match tab {
                                    Tab::Records => Action::Details(r.id),
                                    Tab::Songs => Action::Chart(r.chart_id.clone(), r.rate),
                                },
                            );
                        }
                    }
                });
                view.scroll = output.state.offset.y;
                ui.spacing_mut().item_spacing.y = old_spacing_y;
                header(
                    ui,
                    t,
                    header_rect,
                    anchors.unwrap_or_else(|| columns(body_rect(output.inner_rect, tab), tab)),
                    tab,
                );
            });
        let tab = self.memory.tab;
        let view = if tab == Tab::Records {
            &mut self.memory.records
        } else {
            &mut self.memory.songs
        };
        let records: Vec<_> = view
            .visible
            .iter()
            .map(|&i| match tab {
                Tab::Records => &self.memory.snapshot.records[i],
                Tab::Songs => &self.memory.snapshot.records[self.memory.snapshot.songs[i].latest],
            })
            .collect();
        let rows = hn::Rows {
            records: &records,
            songs: tab == Tab::Songs,
            available,
            viewport: view.viewport,
        };
        if self.search_focus && frame.mode() == InputMode::Normal {
            frame.begin_edit(EditKind::Search);
            nav.transition = Some(FocusTransition::Item(NavId::fixed("scores.search")));
        }
        if let Some(commit) = self.search_finish.take() {
            frame.show();
            nav.end_edit = Some(if commit {
                records
                    .first()
                    .map(|r| FocusTransition::Item(hn::body_id(r, tab == Tab::Songs)))
                    .unwrap_or(FocusTransition::Item(NavId::fixed("scores.search")))
            } else {
                FocusTransition::Restore
            });
        } else if !self.search_focus
            && matches!(frame.mode(), InputMode::Edit(EditKind::Search))
            && !self.search_request
        {
            nav.end_edit = Some(FocusTransition::Stay);
        }
        let intent = nav.finish(frame, nm::LIST, view.active.clone(), Some(&rows));
        if let Some(f) = frame.active().filter(|f| f.group == nm::LIST) {
            view.active = Some(f.item.clone());
        }
        let selected = hn::action(intent);
        drop(records);
        let changed = selected.is_some();
        match selected {
            Some(Action::Reload) => self.reload(db, toasts),
            Some(Action::Tab(songs)) => {
                self.memory.tab = if songs { Tab::Songs } else { Tab::Records };
                let v = if songs {
                    &self.memory.songs
                } else {
                    &self.memory.records
                };
                let fallback = v.visible.first().map(|&i| {
                    if songs {
                        hn::body_id(
                            &self.memory.snapshot.records[self.memory.snapshot.songs[i].latest],
                            true,
                        )
                    } else {
                        hn::body_id(&self.memory.snapshot.records[i], false)
                    }
                });
                let target = v
                    .active
                    .clone()
                    .filter(|id| {
                        v.visible.iter().any(|&i| {
                            let r = if songs {
                                &self.memory.snapshot.records[self.memory.snapshot.songs[i].latest]
                            } else {
                                &self.memory.snapshot.records[i]
                            };
                            hn::body_id(r, songs) == *id
                                || (!songs && playable(r, available) && hn::replay_id(r) == *id)
                        })
                    })
                    .or(fallback);
                nav.outcome(ActionOutcome {
                    page: (),
                    focus: target
                        .map(FocusTransition::Item)
                        .unwrap_or(FocusTransition::Item(NavId::fixed(if songs {
                            "scores.songs"
                        } else {
                            "scores.records"
                        }))),
                });
                self.search_focus = false;
            }
            Some(Action::Search) => {
                frame.begin_edit(EditKind::Search);
                nav.outcome(ActionOutcome {
                    page: (),
                    focus: FocusTransition::Item(NavId::fixed("scores.search")),
                });
                self.search_request = true;
                self.search_focus = true;
                root.ctx().memory_mut(|m| {
                    m.request_focus(egui::Id::new(("scores-search", tab == Tab::Songs)))
                });
            }
            Some(Action::Clear) => {
                root.ctx().memory_mut(|m| {
                    m.surrender_focus(egui::Id::new(("scores-search", tab == Tab::Songs)))
                });
                view.query.clear();
                view.visible = filter(&self.memory.snapshot, tab, &view.query);
                view.reset_scroll = true;
                self.search_focus = false;
            }
            other => action = other,
        }
        if changed || nav.reveal || nav.transition.is_some() || self.search_request {
            root.ctx().request_repaint();
        }
        action
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::scores::ChartSummary;
    fn record(id: i64, title: &str, artist: &str) -> HistoryRecord {
        HistoryRecord {
            id,
            chart_id: id.to_string(),
            rate_key: 1000,
            rate: 1.0,
            played_at: id,
            date: "test".into(),
            engine_version: "test".into(),
            title: title.into(),
            artist: artist.into(),
            difficulty: "Hard".into(),
            accuracy: 90.0,
            grade: "A".into(),
            combo: 20,
            msd: None,
        }
    }
    #[test]
    fn activity_reopen_preserves_queries_scroll_and_snapshot_but_not_editor() {
        use super::super::activity::{Activity, ActivityStack, History};
        let mut stack = ActivityStack::default();
        assert!(stack.push(Activity::Scores(History::new(Screen::default()))));
        let p = stack.active_scores().unwrap();
        p.memory.tab = Tab::Songs;
        p.memory.records.query = "morning".into();
        p.memory.songs.query = "night".into();
        p.memory.songs.scroll = 90.0;
        p.memory.snapshot.records.push(record(7, "Night", "Artist"));
        p.memory.has_snapshot = true;
        p.search_focus = true;
        p.search_request = true;
        p.search_finish = Some(false);
        assert!(stack.pop());
        assert!(stack.push(Activity::Scores(History::new(Screen::default()))));
        let p = stack.active_scores().unwrap();
        assert_eq!(p.memory.tab, Tab::Songs);
        assert_eq!(p.memory.records.query, "morning");
        assert_eq!(p.memory.songs.query, "night");
        assert_eq!(p.memory.songs.scroll, 90.0);
        assert_eq!(p.memory.snapshot.records[0].id, 7);
        assert!(p.memory.has_snapshot && !p.memory.loaded);
        assert!(!p.search_focus && !p.search_request && p.search_finish.is_none());
    }
    #[test]
    fn fuzzy_filter_keeps_chronological_order() {
        let snapshot = HistorySnapshot {
            records: vec![
                record(3, "Morning Light", "Other"),
                record(2, "Night Sky", "Example"),
                record(1, "Morning Light", "Example"),
            ],
            songs: vec![
                ChartSummary {
                    latest: 0,
                    best: 0,
                    attempts: 1,
                },
                ChartSummary {
                    latest: 1,
                    best: 1,
                    attempts: 1,
                },
                ChartSummary {
                    latest: 2,
                    best: 2,
                    attempts: 1,
                },
            ],
        };
        assert_eq!(filter(&snapshot, Tab::Records, "mrng"), vec![0, 2]);
        assert_eq!(filter(&snapshot, Tab::Songs, "example hard"), vec![1, 2]);
        assert_eq!(filter(&snapshot, Tab::Records, ""), vec![0, 1, 2]);
        assert!(filter(&snapshot, Tab::Songs, "zzzzz").is_empty());
    }
    #[test]
    fn replay_hit_target_is_separate() {
        let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::new(500.0, 58.0));
        assert_eq!(body_rect(rect, Tab::Records).right(), 462.0);
        assert_eq!(body_rect(rect, Tab::Songs), rect);
        let mut r = record(1, "Song", "Artist");
        let available = HashSet::from([r.chart_id.clone()]);
        assert!(!playable(&r, &available));
        r.engine_version = crate::scores::ENGINE_VERSION.into();
        assert!(playable(&r, &available));
        assert!(!playable(&r, &HashSet::new()));
    }
    #[test]
    fn column_layout_retains_title_space() {
        for width in [240.0, 400.0, 510.0, 560.0, 640.0, 740.0, 1200.0] {
            let rect = egui::Rect::from_min_size(egui::pos2(10.0, 0.0), Vec2::new(width, 58.0));
            for tab in [Tab::Records, Tab::Songs] {
                let c = columns(rect, tab);
                assert!(c.title_right > rect.left() + 12.0);
                assert_eq!(c.best.is_some(), tab == Tab::Songs && width >= 400.0);
                let cells = [
                    Some(c.difficulty),
                    c.rate,
                    c.msd,
                    c.combo,
                    c.plays,
                    Some(c.grade),
                    Some(c.latest),
                    c.best,
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>();
                assert!(c.title_right < metric_clip(rect, c.cell_width, cells[0]).left());
                assert!(
                    metric_clip(rect, c.cell_width, *cells.last().unwrap()).right() < rect.right()
                );
                assert!(((c.latest - c.grade) - c.cell_width).abs() < 0.001);
                for pair in cells.windows(2) {
                    assert!(((pair[1] - pair[0]) - c.cell_width).abs() < 0.001);
                    assert!(
                        metric_clip(rect, c.cell_width, pair[0]).right()
                            < metric_clip(rect, c.cell_width, pair[1]).left()
                    );
                }
            }
        }
    }
}
