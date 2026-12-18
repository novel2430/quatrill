//! R07: QDS results page, with centred player/song columns.
use super::qds::{charts, icons::Icon, widgets as qw};
use super::{gameplay::Actions, preview::ResultArt, qds::theme::Theme};
use crate::{
    game::Game,
    scores::{Ranked, RecordedScore, SaveStatus},
};
use egui_sdl3::egui::{self, RichText, Vec2};
use quatrill_content::{LoadedChart, library::ChartEntry};

pub fn timing_bins(j: &Game) -> [usize; 19] {
    // 20 ms bins centred on zero, outer bins include all outliers.
    let mut bins = [0; 19];
    for e in &j.engine.events {
        if let Some(us) = e.offset_us {
            if e.kind.is_hit() {
                let i = ((us as f64 / 20_000.0).round() as i64 + 9).clamp(0, 18) as usize;
                bins[i] += 1;
            }
        }
    }
    bins
}
// Results-only typography: do not change the shared QDS theme or gameplay HUD.
const FONT_SCALE: f32 = 1.2;
fn section(ui: &mut egui::Ui, t: &Theme, label: &str) {
    ui.label(
        RichText::new(label)
            .size(11.0 * FONT_SCALE)
            .strong()
            .color(t.muted),
    );
}
const COLUMN_MAX: f32 = 480.0;
const COLUMN_GAP: f32 = 112.0;
fn columns(width: f32) -> (f32, f32, bool) {
    if width >= 760.0 {
        let gap = COLUMN_GAP.min(width * 0.16);
        (((width - gap) * 0.5).min(COLUMN_MAX), gap, true)
    } else {
        (width.min(COLUMN_MAX).max(1.0), 0.0, false)
    }
}
fn column(ui: &mut egui::Ui, width: f32, draw: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        Vec2::new(width, 0.0),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 14.0);
            draw(ui);
        },
    );
}

#[derive(Clone, Copy)]
struct PlayerStats<'a> {
    grade: &'a str,
    accuracy: f64,
    combo: u64,
    mean_offset: Option<f64>,
    heads: u64,
    total: u64,
    counts: [u64; 6],
}
fn player(
    ui: &mut egui::Ui,
    t: &Theme,
    s: PlayerStats<'_>,
    status: Option<&SaveStatus>,
    recorded: Option<&str>,
    bins: Option<&[usize; 19]>,
) {
    section(
        ui,
        t,
        if recorded.is_some() || matches!(status, Some(SaveStatus::Replay { .. })) {
            "RECORDED SCORE"
        } else {
            "YOUR SCORE"
        },
    );
    ui.label(
        RichText::new(format!("{}   {:.2}%", s.grade, s.accuracy))
            .size(46.0 * FONT_SCALE)
            .color(t.accent),
    );
    ui.label(
        RichText::new(format!("MAX COMBO   {}", s.combo))
            .size(16.0 * FONT_SCALE)
            .color(t.text),
    );
    if let Some(date) = recorded {
        ui.label(RichText::new(format!("Recorded · {date}")).color(t.muted));
    }
    if let Some(status) = status {
        match status {
            SaveStatus::Replay {
                id,
                legacy,
                verified,
            } => {
                ui.label(
                    RichText::new(if *verified {
                        if *legacy {
                            "LEGACY REPLAY · JUDGMENTS MATCH"
                        } else {
                            "REPLAY · VERIFIED"
                        }
                    } else {
                        "REPLAY · VERIFICATION FAILED"
                    })
                    .color(if *verified { t.muted } else { t.danger }),
                );
                ui.small(format!("Attempt #{id} · Not saved"));
            }
            SaveStatus::Preview => {
                ui.label(RichText::new("DEBUG PREVIEW · NOT SAVED").color(t.warning));
            }
            SaveStatus::Autoplay => {
                ui.label(RichText::new("AUTOPLAY · UNRANKED").color(t.warning));
            }
            SaveStatus::Unranked => {
                ui.label(RichText::new("Unranked · not saved").color(t.muted));
            }
            SaveStatus::Failed(_) => {
                ui.label(RichText::new("Not saved").color(t.danger));
            }
            SaveStatus::Saved { new_best, .. } => {
                ui.label(
                    RichText::new(if *new_best {
                        "NEW PERSONAL BEST"
                    } else {
                        "Score saved"
                    })
                    .color(if *new_best { t.success } else { t.muted }),
                );
            }
        }
    }
    let offset = s
        .mean_offset
        .map(|v| format!("{v:+.2} ms"))
        .unwrap_or_else(|| "—".into());
    ui.small(format!(
        "Mean offset: {offset} · Heads: {} / {}",
        s.heads, s.total
    ));
    ui.add_space(22.0);
    section(ui, t, "JUDGMENTS");
    for ((name, count), color) in super::qds::judgment::HEAD_LABELS
        .into_iter()
        .zip(s.counts)
        .zip(super::qds::judgment::results_colors(t))
    {
        // Keep the bars aligned within the centred score column.
        let width = ui.available_width();
        ui.horizontal(|ui| {
            let gap = ui.spacing().item_spacing.x;
            let label = (width * 0.30).min(100.0 * FONT_SCALE);
            let number = (width * 0.18).min(54.0 * FONT_SCALE);
            ui.add_sized([label, 20.0 * FONT_SCALE], egui::Label::new(name));
            let fraction = count as f32 / s.total.max(1) as f32;
            // ProgressBar uses rounded caps and a minimum fill width. Draw
            // square bars directly so even very small counts remain proportional.
            let bar_width = (width - label - number - 2.0 * gap - 2.0).max(1.0);
            let bar_height = ui.spacing().interact_size.y;
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(bar_width, bar_height), egui::Sense::hover());
            charts::bar(&ui.painter_at(rect), rect, fraction, t.surface, color);
            ui.add_sized(
                [number, 20.0 * FONT_SCALE],
                egui::Label::new(count.to_string()),
            );
        });
    }
    ui.add_space(24.0);
    section(ui, t, "TIMING DISTRIBUTION");
    let Some(bins) = bins else {
        ui.label("Timing data unavailable.");
        return;
    };
    let peak = bins.iter().copied().max().unwrap_or(0);
    if peak == 0 {
        ui.label("No timed hits.");
    } else {
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width().max(1.0), 76.0),
            egui::Sense::hover(),
        );
        // Keep the original left-aligned bin and trailing one-pixel gap.
        charts::histogram_bars(
            &ui.painter_at(rect),
            rect,
            bins.iter().map(|&n| n as u64),
            bins.len(),
            peak as f64,
            (0.0, 1.0),
            |i| if i == 9 { t.accent } else { t.muted },
        );
        ui.small("−180 ms (early)   ·   0   ·   +180 ms (late)");
    }
}
// Open grid: internal rules only, with no enclosing frame or row gaps.
const HISTORY_EDGES: [f32; 5] = [0.0, 0.18, 0.40, 0.74, 1.0];
const HISTORY_HEADER: f32 = 30.0 * FONT_SCALE;
const HISTORY_ROW: f32 = 38.0 * FONT_SCALE;
fn history_row(
    p: &egui::Painter,
    rect: egui::Rect,
    cells: [&str; 4],
    font_size: f32,
    color: egui::Color32,
) {
    for (i, text) in cells.into_iter().enumerate() {
        let cell = super::qds::table::cell_bounds(rect, &HISTORY_EDGES, i, 0.0);
        p.with_clip_rect(cell).text(
            cell.center(),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(font_size * FONT_SCALE),
            color,
        );
    }
}
fn history_table(ui: &mut egui::Ui, t: &Theme, rows: &[Ranked], current: Option<i64>) {
    let height = HISTORY_HEADER + HISTORY_ROW * rows.len() as f32;
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width().max(1.0), height),
        egui::Sense::hover(),
    );
    let p = ui.painter_at(rect);
    let stroke = egui::Stroke::new(1.0_f32, t.border);
    for edge in &HISTORY_EDGES[1..4] {
        let x = rect.left() + *edge * rect.width();
        p.line_segment(
            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
            stroke,
        );
    }
    let row_rect = |top: f32, height: f32| {
        egui::Rect::from_min_size(
            egui::pos2(rect.left(), rect.top() + top),
            Vec2::new(rect.width(), height),
        )
    };
    history_row(
        &p,
        row_rect(0.0, HISTORY_HEADER),
        ["RANK", "GRADE", "WIFE3", "COMBO"],
        11.0,
        t.muted,
    );
    for (i, row) in rows.iter().enumerate() {
        let top = HISTORY_HEADER + i as f32 * HISTORY_ROW;
        let y = rect.top() + top;
        // A rule before each score separates it from the preceding row,
        // including the header. No rule is drawn after the final score.
        p.line_segment(
            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
            stroke,
        );
        let rank = format!("{:02}", i + 1);
        let accuracy = format!("{:.2}%", row.score.accuracy);
        let combo = row.score.combo.to_string();
        history_row(
            &p,
            row_rect(top, HISTORY_ROW),
            [&rank, &row.score.grade, &accuracy, &combo],
            16.0,
            if Some(row.id) == current {
                t.accent
            } else {
                t.text
            },
        );
    }
}
fn song(
    ui: &mut egui::Ui,
    t: &Theme,
    title: &str,
    artist: &str,
    difficulty: &str,
    rate: f64,
    msd: Option<f64>,
    entry: Option<&ChartEntry>,
    art: Option<&ResultArt>,
    history: Option<&Result<Vec<Ranked>, String>>,
    current: Option<i64>,
    highlight: &str,
) {
    section(ui, t, "SONG / CHART");
    if let Some(tex) = art.and_then(|a| a.texture.as_ref()) {
        // Preserve the original proportions, including background fallback.
        let size = tex.size();
        let scale =
            (ui.available_width() / size[0].max(1) as f32).min(180.0 / size[1].max(1) as f32);
        ui.add(egui::Image::new((
            tex.id(),
            Vec2::new(size[0] as f32 * scale, size[1] as f32 * scale),
        )));
    } else if art.is_some_and(ResultArt::loading) {
        ui.small("Loading artwork…");
    }
    ui.add_space(8.0);
    ui.label(RichText::new(title).size(26.0 * FONT_SCALE).color(t.text));
    if let Some(e) = entry {
        if !e.subtitle.is_empty() {
            ui.label(&e.subtitle);
        }
    }
    ui.label(RichText::new(artist).color(t.muted));
    ui.add_space(6.0);
    ui.label(format!(
        "{} · {:.2}x · MSD {}",
        difficulty,
        rate,
        msd.map(|v| format!("{v:.2}")).unwrap_or_else(|| "—".into())
    ));
    ui.add_space(28.0);
    section(ui, t, "TOP 5 LOCAL SCORES");
    ui.small(format!("This chart · {:.2}x", rate));
    ui.add_space(6.0);
    match history {
        Some(Ok(rows)) if rows.is_empty() => {
            ui.label(RichText::new("No saved scores yet.").color(t.muted));
        }
        Some(Ok(rows)) => {
            history_table(ui, t, rows, current);
            if rows.iter().any(|row| Some(row.id) == current) {
                ui.small(RichText::new(highlight).color(t.accent));
            }
        }
        Some(Err(_)) => {
            ui.label("—");
        }
        None => {
            ui.label(RichText::new("Local scores unavailable for this session.").color(t.muted));
        }
    }
}
/// Borrowed presentation data: neither score storage nor Session ownership leaks into the renderer.
struct ResultsView<'a> {
    player: PlayerStats<'a>,
    status: Option<&'a SaveStatus>,
    recorded: Option<&'a str>,
    bins: Option<&'a [usize; 19]>,
    sustain: Option<[u64; 4]>,
    title: &'a str,
    artist: &'a str,
    difficulty: &'a str,
    rate: f64,
    msd: Option<f64>,
    entry: Option<&'a ChartEntry>,
    art: Option<&'a ResultArt>,
    history: Option<&'a Result<Vec<Ranked>, String>>,
    current: Option<i64>,
    highlight: &'static str,
}
impl<'a> ResultsView<'a> {
    fn live(
        c: &'a LoadedChart,
        j: &'a Game,
        rate: f64,
        msd: Option<f32>,
        status: &'a SaveStatus,
        bins: &'a [usize; 19],
        entry: Option<&'a ChartEntry>,
        art: Option<&'a ResultArt>,
        history: Option<&'a Result<Vec<Ranked>, String>>,
    ) -> Self {
        let score = &j.engine.score;
        Self {
            player: PlayerStats {
                grade: score.grade(),
                accuracy: score.final_accuracy(),
                combo: score.max_combo,
                mean_offset: score.mean_offset_ms(),
                heads: score.judged_heads,
                total: score.total_heads,
                counts: score.counts,
            },
            status: Some(status),
            recorded: None,
            bins: Some(bins),
            sustain: None,
            title: entry.map(super::model::title).unwrap_or(&c.title),
            artist: &c.artist,
            difficulty: &c.info.difficulty,
            rate,
            msd: msd.map(f64::from),
            entry,
            art,
            history,
            current: match status {
                SaveStatus::Saved { id, .. } | SaveStatus::Replay { id, .. } => Some(*id),
                _ => None,
            },
            highlight: if matches!(status, SaveStatus::Replay { .. }) {
                "Highlighted: replay source"
            } else {
                "Highlighted: this run"
            },
        }
    }
    fn recorded(
        s: &'a RecordedScore,
        entry: Option<&'a ChartEntry>,
        art: Option<&'a ResultArt>,
        history: &'a Result<Vec<Ranked>, String>,
    ) -> Self {
        let r = &s.record;
        Self {
            player: PlayerStats {
                grade: &r.grade,
                accuracy: r.accuracy,
                combo: r.combo.max(0) as u64,
                mean_offset: s.mean_offset,
                heads: s.heads,
                total: s.total,
                counts: s.counts,
            },
            status: None,
            recorded: Some(&r.date),
            bins: s.bins.as_ref(),
            sustain: Some([s.held, s.dropped, s.mines_hit, s.mines_avoided]),
            title: &r.title,
            artist: &r.artist,
            difficulty: &r.difficulty,
            rate: r.rate,
            msd: r.msd,
            entry,
            art,
            history: Some(history),
            current: Some(r.id),
            highlight: "Highlighted: recorded attempt",
        }
    }
    fn draw(
        &self,
        root: &mut egui::Ui,
        t: &Theme,
        id: impl std::hash::Hash,
        scroll: &mut super::navigation::menu::ScrollState,
    ) {
        body(
            root,
            t,
            id,
            scroll,
            |ui| {
                player(ui, t, self.player, self.status, self.recorded, self.bins);
                if let Some([held, dropped, hit, avoided]) = self.sustain {
                    ui.small(format!(
                        "Held {held} · Dropped {dropped} · Mines hit {hit} · Avoided {avoided}"
                    ));
                }
            },
            |ui| {
                song(
                    ui,
                    t,
                    self.title,
                    self.artist,
                    self.difficulty,
                    self.rate,
                    self.msd,
                    self.entry,
                    self.art,
                    self.history,
                    self.current,
                    self.highlight,
                )
            },
        );
    }
}
fn scale_fonts(root: &mut egui::Ui) {
    for (style, font) in root.style_mut().text_styles.iter_mut() {
        if *style != egui::TextStyle::Button {
            font.size *= FONT_SCALE;
        }
    }
}
fn footer(root: &mut egui::Ui, t: &Theme, id: &'static str, draw: impl FnOnce(&mut egui::Ui)) {
    egui::Panel::bottom(id)
        .resizable(false)
        .show_separator_line(true)
        .frame(
            egui::Frame::NONE
                .fill(t.surface)
                .inner_margin(egui::Margin::symmetric(super::qds::header::INSET, 8)),
        )
        .show_inside(root, draw);
}
struct FooterAction<A> {
    visible: bool,
    enabled: bool,
    icon: Icon,
    label: &'static str,
    disabled_tip: Option<&'static str>,
    action: A,
}
fn footer_actions<A>(
    ui: &mut egui::Ui,
    t: &Theme,
    items: impl IntoIterator<Item = FooterAction<A>>,
    mut track: impl FnMut(&egui::Ui, A, &egui::Response),
) {
    for item in items {
        if !item.visible {
            continue;
        }
        let response = qw::action_sized_tip(
            ui,
            t,
            item.icon,
            item.label,
            item.enabled,
            13.0,
            item.disabled_tip.unwrap_or(item.label),
        );
        track(ui, item.action, &response);
    }
}
fn live_footer(
    status: &SaveStatus,
    library: bool,
) -> [FooterAction<super::session_nav::Action>; 3] {
    use super::session_nav::Action as SA;
    let saved = matches!(status, SaveStatus::Saved { .. });
    [
        FooterAction {
            visible: !matches!(status, SaveStatus::Preview),
            enabled: true,
            icon: Icon::Retry,
            label: if matches!(status, SaveStatus::Replay { .. }) {
                "Replay again (F2)"
            } else {
                "Retry (F2)"
            },
            disabled_tip: None,
            action: SA::Retry,
        },
        FooterAction {
            visible: saved,
            enabled: true,
            icon: Icon::Play,
            label: "Watch replay",
            disabled_tip: None,
            action: SA::Watch,
        },
        FooterAction {
            visible: library && saved,
            enabled: true,
            icon: Icon::History,
            label: "View full history",
            disabled_tip: None,
            action: SA::History,
        },
    ]
}
pub fn draw(
    ctx: &egui::Context,
    t: &Theme,
    c: &LoadedChart,
    j: &Game,
    rate: f64,
    msd: Option<f32>,
    status: &SaveStatus,
    bins: &[usize; 19],
    library: bool,
    entry: Option<&ChartEntry>,
    art: Option<&ResultArt>,
    history: Option<&Result<Vec<Ranked>, String>>,
    nav: &mut super::session_nav::SessionNav,
) -> Actions {
    use super::{navigation::controller::TargetKind, session_nav::Action as SA};
    let mut actions = Actions::default();
    nav.begin();
    let mut root = egui::Ui::new(
        ctx.clone(),
        egui::Id::new("quatrill-results-root"),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.content_rect()),
    );
    // Child panels inherit this local style. Keep footer buttons at the
    // original QDS size; explicit RichText/painter sizes scale separately.
    scale_fonts(&mut root);
    super::qds::header::bar(&mut root, t, "results-top", |ui| {
        let response = super::qds::header::back(ui, t, library, false);
        nav.track_toolbar(ui, t, SA::Exit, &response);
        super::qds::header::title(ui, t, "Results");
    });
    super::qds::bottom_line::bar(&mut root, t, "results-bottom-line", nav.status(), None);
    let items = live_footer(status, library);
    if items.iter().any(|a| a.visible) {
        footer(&mut root, t, "results-footer", |ui| {
            ui.horizontal_wrapped(|ui| {
                nav.row();
                footer_actions(ui, t, items, |ui, action, response| {
                    nav.track(ui, t, action, TargetKind::Button, response)
                });
            });
        });
    }
    ResultsView::live(c, j, rate, msd, status, bins, entry, art, history).draw(
        &mut root,
        t,
        "live-results",
        nav.result_scroll(),
    );
    nav.finish(ctx, &mut actions, 0.0, 0.0, 0.0, rate, 1.0, false);
    actions
}
// Both historical and live results share the exact same player/song columns.
fn body(
    root: &mut egui::Ui,
    t: &Theme,
    scroll_id: impl std::hash::Hash,
    scroll: &mut super::navigation::menu::ScrollState,
    mut left: impl FnMut(&mut egui::Ui),
    mut right: impl FnMut(&mut egui::Ui),
) {
    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(t.background)
                .inner_margin(egui::Margin::same(24)),
        )
        .show_inside(root, |ui| {
            let mut area = egui::ScrollArea::vertical()
                .id_salt(scroll_id)
                .auto_shrink([false, false]);
            if let Some(offset) = scroll.requested(ui.available_height().max(1.0)) {
                area = area.vertical_scroll_offset(offset);
            }
            let output = area.show(ui, |ui| {
                let available = ui.available_width().max(1.0);
                let (width, gap, two) = columns(available);
                ui.add_space(20.0);
                if two {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(((available - 2.0 * width - gap) * 0.5).max(0.0));
                        column(ui, width, &mut left);
                        ui.add_space(gap);
                        column(ui, width, &mut right);
                    });
                } else {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(((available - width) * 0.5).max(0.0));
                        column(ui, width, &mut left);
                    });
                    ui.add_space(44.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(((available - width) * 0.5).max(0.0));
                        column(ui, width, &mut right);
                    });
                }
            });
            scroll.offset = output.state.offset.y;
        });
}
pub fn draw_recorded(
    root: &mut egui::Ui,
    t: &Theme,
    s: &RecordedScore,
    entry: Option<&ChartEntry>,
    art: Option<&ResultArt>,
    history: &Result<Vec<Ranked>, String>,
    can_play: bool,
    can_replay: bool,
    nav: &mut super::history_nav::HistoryMenu,
    frame: &mut super::navigation::controller::NavFrame,
) -> Option<super::scores::Action> {
    use super::{
        history_nav as hn,
        navigation::{controller::*, menu as nm},
        scores::Action,
    };
    let r = &s.record;
    footer(root, t, "recorded-footer", |ui| {
        ui.horizontal_wrapped(|ui| {
            nav.row(nm::ACTIONS);
            let items = [
                (
                    can_replay,
                    Icon::Play,
                    "Watch replay",
                    "recorded.replay",
                    Action::Replay(r.id, r.chart_id.clone(), r.rate),
                ),
                (
                    can_play,
                    Icon::Retry,
                    "Play again",
                    "recorded.play",
                    Action::Play(r.chart_id.clone(), r.rate),
                ),
                (
                    entry.is_some(),
                    Icon::Target,
                    "Go to song",
                    "recorded.song",
                    Action::GoToSong(r.chart_id.clone(), r.rate),
                ),
            ]
            .map(|(enabled, icon, label, id, action)| FooterAction {
                visible: true,
                enabled,
                icon,
                label,
                disabled_tip: (!enabled && id == "recorded.replay")
                    .then_some("Replay unavailable (chart/audio or scoring version)"),
                action: (id, action),
            });
            footer_actions(ui, t, items, |ui, (id, action), response| {
                nav.track(
                    frame,
                    ui,
                    t,
                    nm::ACTIONS,
                    NavId::fixed(id),
                    TargetKind::Button,
                    action,
                    response,
                    false,
                )
            });
        });
    });
    scale_fonts(root);
    ResultsView::recorded(s, entry, art, history).draw(
        root,
        t,
        ("recorded-results", r.id),
        nav.result_scroll(),
    );
    let action = hn::action(nav.finish(frame, nm::ACTIONS, None, None));
    if nav.reveal {
        root.ctx().request_repaint();
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_actions_keep_preview_replay_and_saved_rules() {
        assert_eq!(
            live_footer(&SaveStatus::Preview, true).map(|a| a.visible),
            [false, false, false]
        );
        let replay = SaveStatus::Replay {
            id: 9,
            legacy: false,
            verified: true,
        };
        let items = live_footer(&replay, true);
        assert_eq!(items[0].label, "Replay again (F2)");
        assert_eq!(items.map(|a| a.visible), [true, false, false]);
        let saved = SaveStatus::Saved {
            id: 9,
            new_best: false,
            previous: None,
        };
        assert_eq!(
            live_footer(&saved, true).map(|a| a.visible),
            [true, true, true]
        );
        assert_eq!(
            live_footer(&saved, false).map(|a| a.visible),
            [true, true, false]
        );
    }
    #[test]
    fn live_model_uses_engine_score_and_replay_source() {
        use quatrill_core::{
            chart::{Note, NoteKind},
            judgment::Edge,
        };
        let c = quatrill_content::transient_constant_bpm_chart(
            120.0,
            vec![Note {
                row: 0,
                lane: 0,
                kind: NoteKind::Tap,
                hit_us: 0,
                tail_row: None,
                end_us: None,
                judgable: true,
                keysound_index: None,
            }],
        );
        let mut game = Game::new(&c.chart, 1.0, false, 0.0, crate::feedback::Mode::H0, false);
        game.engine.input(Edge {
            source_us: 0,
            lane: 0,
            down: true,
        });
        let bins = timing_bins(&game);
        let status = SaveStatus::Replay {
            id: 19,
            legacy: false,
            verified: true,
        };
        let view = ResultsView::live(&c, &game, 1.0, Some(5.), &status, &bins, None, None, None);
        assert_eq!(view.player.counts, game.engine.score.counts);
        assert_eq!(view.player.accuracy, game.engine.score.final_accuracy());
        assert_eq!(view.bins, Some(&bins));
        assert_eq!(view.current, Some(19));
        assert_eq!(view.highlight, "Highlighted: replay source");
        assert_eq!(view.msd, Some(5.));
        assert!(view.recorded.is_none());
    }
    #[test]
    fn recorded_model_preserves_stored_score_and_optional_timing() {
        let score = RecordedScore {
            record: crate::scores::HistoryRecord {
                id: 42,
                chart_id: "fixture".into(),
                rate_key: 1000,
                rate: 1.0,
                played_at: 0,
                date: "fixture".into(),
                engine_version: "legacy".into(),
                title: "Title".into(),
                artist: "Artist".into(),
                difficulty: "Hard".into(),
                accuracy: -20.,
                grade: "F".into(),
                combo: 12,
                msd: None,
            },
            mean_offset: None,
            counts: [0, 0, 0, 0, 0, 3],
            heads: 3,
            total: 3,
            bins: None,
            held: 2,
            dropped: 1,
            mines_hit: 4,
            mines_avoided: 5,
        };
        let history = Ok(Vec::new());
        let view = ResultsView::recorded(&score, None, None, &history);
        assert_eq!(view.player.accuracy, -20.);
        assert_eq!(view.player.grade, "F");
        assert_eq!(view.current, Some(42));
        assert_eq!(view.sustain, Some([2, 1, 4, 5]));
        assert!(view.bins.is_none() && view.status.is_none());
        assert_eq!(view.recorded, Some("fixture"));
    }
    #[test]
    fn centred_columns_fit() {
        for available in [
            240.0, 480.0, 719.0, 720.0, 759.0, 760.0, 960.0, 1152.0, 2000.0,
        ] {
            let (w, g, two) = columns(available);
            assert!(w > 0.0 && w <= COLUMN_MAX);
            assert!(if two {
                2.0 * w + g <= available
            } else {
                w <= available
            });
            assert_eq!(two, available >= 760.0);
        }
    }
}
