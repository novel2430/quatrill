//! Profile analytics and the configured avatar are read-only.
mod avatar;
mod overview;
mod patterns;
mod progression;
mod skills;
mod timing;
use super::qds::charts::{self, Bar, bars, heading, legend, note, rating_value};
use super::qds::toast::Toasts;
use super::{
    navigation::{
        controller::*,
        menu::{self as nm, Menu},
    },
    qds::header,
    qds::icons::Icon,
    qds::theme::Theme,
    qds::widgets as qw,
};
use crate::analytics::patterns::Summary as PatternSummary;
use crate::analytics::rating::Summary as Ratings;
use crate::analytics::timing::Summary as TimingSummary;
use crate::{
    analytics::profile::{self as data, Count, Period, Profile, Range, Totals},
    scores::Store,
};
use egui_sdl3::egui::{self, Align2, FontId, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2};
use quatrill_content::difficulty::SKILLSETS;
use quatrill_content::library::ChartEntry;
fn rating_coverage(r: Option<&Ratings>, running: bool, all: bool) -> String {
    let scope = if all {
        "All-time Player Rating (Etterna-style aggregation)"
    } else {
        "Peak SSR in selected date range"
    };
    if let Some(r) = r {
        let (done, total) = if all {
            (r.all_rated, r.all_eligible)
        } else {
            (r.rated, r.eligible)
        };
        format!(
            "{scope}\n{done}/{total} eligible scores rated\n{}\nMinaCalc v527 · Quatrill J4 Wife3",
            if running {
                "Calculating missing ratings"
            } else if done == total {
                "Rating cache up to date"
            } else {
                "Some ratings unavailable; original chart or calculation missing"
            }
        )
    } else {
        format!("{scope}\n—")
    }
}

const FILTER_HEIGHT: f32 = 32.0;
const SIDEBAR: GroupId = GroupId("profile.sidebar");
const CALENDAR: GroupId = GroupId("profile.calendar");
const PATTERNS: GroupId = GroupId("profile.patterns");
const PATTERN_DETAIL: GroupId = GroupId("profile.pattern-detail");
const TIMING_DISTRIBUTION: GroupId = GroupId("profile.timing-distribution");
const TIMING_PHASE: GroupId = GroupId("profile.timing-phase");
const PROGRESSION_PERFORMANCE: GroupId = GroupId("profile.progression-performance");
const PROGRESSION_SKILLS: GroupId = GroupId("profile.progression-skills");
const PROGRESSION_EVOLUTION: GroupId = GroupId("profile.progression-evolution");
const PROGRESSION_PATTERN: GroupId = GroupId("profile.progression-pattern");
const PATTERN_COMPARE: GroupId = GroupId("profile.pattern-compare");
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Overview,
    Activity,
    Skills,
    Patterns,
    Timing,
    Progression,
}
impl Tab {
    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Activity => "Activity",
            Self::Skills => "Skills",
            Self::Patterns => "Patterns",
            Self::Timing => "Timing",
            Self::Progression => "Progression",
        }
    }
}
#[derive(Clone, Copy)]
enum Action {
    Back,
    Reload,
    Tab(Tab),
    Range(Range),
    Period(Period),
    Day(i64),
    Skill(usize),
    Pattern(usize),
    PatternMetric(bool, patterns::Metric),
    PatternCompare(usize),
    TimingLane(timing::Lane),
    TimingMetric(timing::Metric),
    Progression(progression::Control),
    Recorded(i64),
}
impl Action {
    fn id(self) -> NavId {
        match self {
            Self::Back => NavId::fixed("profile.back"),
            Self::Reload => NavId::fixed("profile.reload"),
            Self::Tab(v) => NavId::dynamic("profile.tab", [v.label().into()]),
            Self::Range(v) => NavId::dynamic("profile.range", [v.label().into()]),
            Self::Period(v) => NavId::dynamic("profile.period", [v.label().into()]),
            Self::Day(d) => NavId::dynamic("profile.day", [d.to_string().into()]),
            Self::Skill(k) => NavId::dynamic("profile.skill", [k.to_string().into()]),
            Self::Pattern(k) => NavId::dynamic("profile.pattern", [k.to_string().into()]),
            Self::PatternMetric(compare, m) => NavId::dynamic(
                "profile.pattern-metric",
                [compare.to_string().into(), m.label().into()],
            ),
            Self::PatternCompare(k) => {
                NavId::dynamic("profile.pattern-compare", [k.to_string().into()])
            }
            Self::TimingLane(v) => NavId::dynamic("profile.timing-lane", [v.label().into()]),
            Self::TimingMetric(v) => NavId::dynamic("profile.timing-metric", [v.label().into()]),
            Self::Progression(v) => {
                NavId::dynamic("profile.progression", [format!("{v:?}").into()])
            }
            Self::Recorded(id) => NavId::dynamic("profile.rated-score", [id.to_string().into()]),
        }
    }
}
#[derive(Default)]
pub(super) struct Memory {
    tab: Tab,
    range: Range,
    period: Period,
    selected_day: Option<i64>,
    snapshot: Option<Result<Profile, String>>,
    scroll: [f32; 6],
    ratings: Option<Result<Ratings, String>>,
    skill: usize,
    pattern_summary: Option<Result<PatternSummary, String>>,
    patterns: patterns::State,
    timing_summary: Option<Result<timing::View, String>>,
    timing: timing::State,
    progression_view: Option<Result<progression::View, String>>,
    progression: progression::State,
    avatar: avatar::State,
    stale: [bool; 5],
}
#[derive(Default)]
pub struct Screen {
    pub(super) memory: Memory,
    menu: Menu<Action>,
    explicit_reload: bool,
}
pub enum Outcome {
    Back,
    Recorded(i64),
    Reload,
}
// Only refresh the visible slot. Keep the last successful value for the same
// range, never a value belonging to a different range. Failed queries are
// attempted once per invalidation, not once per frame.
fn refresh_slot<T>(
    slot: &mut Option<Result<T, String>>,
    stale: &mut bool,
    load: impl FnOnce() -> Result<T, String>,
    name: &str,
) -> bool {
    if slot.is_some() && !*stale {
        return false;
    }
    *stale = false;
    match load() {
        Ok(value) => {
            *slot = Some(Ok(value));
            false
        }
        Err(e) => {
            eprintln!("Profile {name}: {e}");
            if !matches!(slot, Some(Ok(_))) {
                *slot = Some(Err(e));
            }
            true
        }
    }
}
impl Memory {
    pub(super) fn invalidate(&mut self) {
        self.stale = [true; 5];
    }
    pub(super) fn invalidate_ratings(&mut self) {
        self.stale[1..].fill(true);
    }
    pub(super) fn avatar_feedback(
        &mut self,
        ctx: &egui::Context,
        toasts: &mut Toasts,
        visible: bool,
        configured: Option<&std::path::Path>,
        reaper: &super::media_job::Reaper,
    ) {
        if let Err(e) = self.avatar.poll(
            ctx,
            configured,
            reaper,
            visible && self.tab == Tab::Overview,
        ) {
            toasts.warn_detail("Could not load profile avatar.", &e);
        }
    }
    pub(super) fn leave(&mut self) {
        self.avatar.suspend();
    }
}
impl Screen {
    pub fn invalidate(&mut self) {
        self.memory.invalidate();
    }
    #[cfg(test)]
    pub fn invalidate_ratings(&mut self) {
        self.memory.invalidate_ratings();
    }
    fn change_range(&mut self, range: Range) {
        self.memory.range = range;
        self.memory.selected_day = None;
        self.memory.snapshot = None;
        self.memory.ratings = None;
        self.memory.pattern_summary = None;
        self.memory.timing_summary = None;
        self.memory.stale[..4].fill(true);
    }
    pub fn enter(&mut self) {
        self.explicit_reload = false;
        self.invalidate();
        self.menu.reset();
    }
    pub fn begin(&mut self) {
        self.menu.begin();
    }
    pub fn command(&mut self, c: NavCommand) {
        self.menu.commands.push_back(c);
    }
    pub fn cancel(&mut self) {
        self.menu.commands.clear();
    }
    pub fn header(&mut self, ui: &mut Ui, t: &Theme, frame: &NavFrame) {
        self.menu.row(nm::TOOLBAR);
        let r = header::back(ui, t, true, false);
        track(&mut self.menu, frame, ui, t, nm::TOOLBAR, Action::Back, &r);
        header::title(ui, t, "Profile");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = qw::icon_button(ui, t, Icon::Refresh, "Reload profile", true);
            track(
                &mut self.menu,
                frame,
                ui,
                t,
                nm::TOOLBAR,
                Action::Reload,
                &r,
            );
        });
    }
    /// ActivityStack retains the originating Profile frame when opening a score.
    pub(super) fn draw(
        &mut self,
        root: &mut Ui,
        t: &Theme,
        store: Option<&Store>,
        library: &[ChartEntry],
        frame: &mut NavFrame,
        rating_running: bool,
        analytics_running: bool,
        toasts: &mut Toasts,
    ) -> Option<Outcome> {
        let range = self.memory.range;
        let db = || store.ok_or_else(|| "Score database unavailable".to_string());
        let mut failed = false;
        // Skills also uses the activity snapshot for the shared date/empty-range note.
        if matches!(self.memory.tab, Tab::Overview | Tab::Activity | Tab::Skills) {
            failed |= refresh_slot(
                &mut self.memory.snapshot,
                &mut self.memory.stale[0],
                || db()?.profile(library, range),
                "activity",
            );
        }
        if matches!(self.memory.tab, Tab::Overview | Tab::Skills) {
            failed |= refresh_slot(
                &mut self.memory.ratings,
                &mut self.memory.stale[1],
                || db()?.ratings(range),
                "ratings",
            );
        }
        if self.memory.tab == Tab::Patterns {
            failed |= refresh_slot(
                &mut self.memory.pattern_summary,
                &mut self.memory.stale[2],
                || db()?.pattern_summary(range),
                "patterns",
            );
        }
        if self.memory.tab == Tab::Timing {
            failed |= refresh_slot(
                &mut self.memory.timing_summary,
                &mut self.memory.stale[3],
                || db()?.timing_summary(range).map(timing::View::new),
                "timing",
            );
        }
        if self.memory.tab == Tab::Progression {
            failed |= refresh_slot(
                &mut self.memory.progression_view,
                &mut self.memory.stale[4],
                || db()?.progression().map(progression::View::new),
                "progression",
            );
        }
        if std::mem::take(&mut self.explicit_reload) {
            if failed {
                toasts.push("Could not reload profile data.");
            } else {
                toasts.success("Profile refreshed.");
            }
        }
        let mut opened_score = None;
        let width = root.available_rect_before_wrap().width();
        if width >= 540.0 {
            let sidebar = (width * 0.22).clamp(132.0, 190.0);
            egui::Panel::left("profile-sidebar")
                .resizable(false)
                .default_size(sidebar)
                .size_range(sidebar..=sidebar)
                .show_separator_line(true)
                .frame(
                    egui::Frame::NONE
                        .fill(t.surface)
                        .inner_margin(egui::Margin::same(12)),
                )
                .show_inside(root, |ui| {
                    self.tabs(ui, t, frame, true);
                });
        }
        let tab = self.memory.tab;
        let scroll_index = match tab {
            Tab::Overview => 0,
            Tab::Activity => 1,
            Tab::Skills => 2,
            Tab::Patterns => 3,
            Tab::Timing => 4,
            Tab::Progression => 5,
        };
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(t.background).inner_margin(egui::Margin::same(20))).show_inside(root,|ui|{
            if width<540.0{ui.horizontal_wrapped(|ui|{self.tabs(ui,t,frame,false);});}
            header::title(ui,t,tab.label());self.menu.row(nm::FILTERS);
            ui.horizontal_wrapped(|ui|{
                for range in Range::ALL{let r=ui.add_sized([56.0,FILTER_HEIGHT],egui::Button::new(range.label()).selected(self.memory.range==range).corner_radius(0));track(&mut self.menu,frame,ui,t,nm::FILTERS,Action::Range(range),&r);}
            });
            ui.add_space(8.0);ui.separator();ui.add_space(6.0);
            self.menu.scroll.offset=self.memory.scroll[scroll_index];let requested=self.menu.result_scroll().requested(ui.available_height().max(1.0));
            let mut area=egui::ScrollArea::vertical().id_salt(("profile-scroll",scroll_index)).auto_shrink([false,false]);if let Some(offset)=requested{area=area.vertical_scroll_offset(offset);}
            // Capture the finite viewport before entering the unbounded scroll content.
            let viewport_height=ui.available_height().max(0.0);
            let out=area.show(ui,|ui|{
                let content_top=ui.available_rect_before_wrap().top();
                if tab==Tab::Patterns{
                    patterns::draw(ui,t,self.memory.pattern_summary.as_ref(),&mut self.memory.patterns,analytics_running,&mut self.menu,frame);
                }else if tab==Tab::Timing{
                    timing::draw(ui,t,self.memory.timing_summary.as_ref(),&self.memory.timing,analytics_running,&mut self.menu,frame);
                }else if tab==Tab::Progression{
                    opened_score=progression::draw(ui,t,self.memory.progression_view.as_mut(),self.memory.range,&mut self.memory.progression,analytics_running,&mut self.menu,frame);
                }else{
                    let snapshot=self.memory.snapshot.as_ref().and_then(|r|r.as_ref().ok());
                    if let Some(p)=snapshot{
                        note(ui,t,format!("{} – {} · Local dates",data::date_label(p.first),data::date_label(p.today)));if p.total.attempts()==0{note(ui,t,"No plays in this range. Completed scores and new manual attempts will appear here.");}
                    }
                    match (tab,snapshot){
                        (Tab::Overview,Some(p))=>{let height=(viewport_height-(ui.available_rect_before_wrap().top()-content_top)).max(0.0);overview::draw(ui,t,p,self.memory.ratings.as_ref().and_then(|r|r.as_ref().ok()),rating_running,&self.memory.avatar,height);},
                        (Tab::Activity,Some(p))=>activity(ui,t,p,self.memory.period,self.memory.selected_day,&mut self.menu,frame),
                        // Ratings are independent of the activity query; keep Skills usable if that query fails.
                        (Tab::Skills,_)=>skills::draw(ui,t,self.memory.ratings.as_ref(),self.memory.skill,rating_running,&mut self.menu,frame),
                        _=>{ui.label("—");},
                    }
                }
            });self.memory.scroll[scroll_index]=out.state.offset.y;
        });
        match self.menu.finish_ordered(
            frame,
            SIDEBAR,
            None,
            None,
            &[
                nm::TOOLBAR,
                SIDEBAR,
                nm::FILTERS,
                CALENDAR,
                PATTERNS,
                PATTERN_DETAIL,
                PATTERN_COMPARE,
                TIMING_DISTRIBUTION,
                TIMING_PHASE,
                PROGRESSION_PERFORMANCE,
                PROGRESSION_SKILLS,
                PROGRESSION_EVOLUTION,
                PROGRESSION_PATTERN,
                nm::ACTIONS,
                nm::LIST,
            ],
        ) {
            Intent::Back | Intent::Activate(Action::Back) => {
                return Some(Outcome::Back);
            }
            Intent::Activate(Action::Reload) => {
                self.invalidate();
                self.explicit_reload = true;
                root.ctx().request_repaint();
                return Some(Outcome::Reload);
            }
            Intent::Activate(Action::Tab(v)) => {
                self.memory.tab = v;
            }
            Intent::Activate(Action::Range(v)) => {
                if v != self.memory.range {
                    self.change_range(v);
                }
            }
            Intent::Activate(Action::Period(v)) => self.memory.period = v,
            Intent::Activate(Action::Day(v)) => self.memory.selected_day = Some(v),
            Intent::Activate(Action::Skill(k)) => self.memory.skill = k,
            Intent::Activate(Action::Pattern(k)) => self.memory.patterns.selected = k,
            Intent::Activate(Action::PatternMetric(compare, m)) => {
                if compare {
                    self.memory.patterns.compare_metric = m;
                } else {
                    self.memory.patterns.metric = m;
                }
            }
            Intent::Activate(Action::PatternCompare(k)) => {
                self.memory.patterns.compare[k] = !self.memory.patterns.compare[k]
            }
            Intent::Activate(Action::TimingLane(v)) => self.memory.timing.lane = v,
            Intent::Activate(Action::TimingMetric(v)) => self.memory.timing.metric = v,
            Intent::Activate(Action::Progression(v)) => self.memory.progression.apply(v),
            Intent::Activate(Action::Recorded(id)) => return Some(Outcome::Recorded(id)),
            _ => {}
        }
        opened_score.map(Outcome::Recorded)
    }
    fn tabs(&mut self, ui: &mut Ui, t: &Theme, frame: &NavFrame, vertical: bool) {
        if !vertical {
            self.menu.row(SIDEBAR);
        }
        for tab in [
            Tab::Overview,
            Tab::Activity,
            Tab::Skills,
            Tab::Patterns,
            Tab::Timing,
            Tab::Progression,
        ] {
            if vertical {
                self.menu.row(SIDEBAR);
            }
            let r = if vertical {
                super::qds::controls::sidebar_item(
                    ui,
                    t,
                    match tab {
                        Tab::Overview => Icon::Activity,
                        Tab::Activity => Icon::Timer,
                        Tab::Skills => Icon::Target,
                        Tab::Patterns => Icon::Layers,
                        Tab::Timing => Icon::Keyboard,
                        Tab::Progression => Icon::History,
                    },
                    tab.label(),
                    self.memory.tab == tab,
                )
            } else {
                ui.add_sized(
                    [100.0, 32.0],
                    egui::Button::new(tab.label())
                        .selected(self.memory.tab == tab)
                        .corner_radius(0),
                )
            };
            track(&mut self.menu, frame, ui, t, SIDEBAR, Action::Tab(tab), &r);
        }
    }
}
fn track(
    menu: &mut Menu<Action>,
    frame: &NavFrame,
    ui: &Ui,
    t: &Theme,
    g: GroupId,
    a: Action,
    r: &egui::Response,
) {
    let id = a.id();
    if menu.reveal
        && frame.is_active(&id)
        && matches!(
            g,
            nm::ACTIONS
                | CALENDAR
                | nm::LIST
                | PATTERNS
                | PATTERN_DETAIL
                | PATTERN_COMPARE
                | TIMING_DISTRIBUTION
                | TIMING_PHASE
                | PROGRESSION_PERFORMANCE
                | PROGRESSION_SKILLS
                | PROGRESSION_EVOLUTION
                | PROGRESSION_PATTERN
        )
    {
        r.scroll_to_me(None);
    }
    menu.track(frame, ui, t, g, id, TargetKind::Button, a, r, false);
}
fn duration(ms: u64) -> String {
    let s = ms / 1000;
    if s >= 3600 {
        format!("{}h {:02}m", s / 3600, s % 3600 / 60)
    } else if s >= 60 {
        format!("{}m {:02}s", s / 60, s % 60)
    } else {
        format!("{s}s")
    }
}
const OUTCOME_NAMES: [&str; 6] = [
    "Completed (tracked)",
    "Retried",
    "Abandoned",
    "Interrupted",
    "In progress",
    "Legacy completed",
];
const ACTIVITY_OUTCOME_INNER_GAP: f32 = 16.0;
fn outcomes_width(ui: &Ui, t: &Theme, p: &Profile) -> f32 {
    // Keep the accepted Activity donut and legend geometry.
    let font = egui::TextStyle::Body.resolve(ui.style());
    let gap = ACTIVITY_OUTCOME_INNER_GAP;
    let measure =
        |text: String, font: FontId| ui.painter().layout_no_wrap(text, font, t.text).size().x;
    let rows = OUTCOME_NAMES
        .iter()
        .zip(p.total.outcomes)
        .map(|(name, count)| measure(format!("{name}: {count}"), font.clone()) + 10.0 + gap)
        .fold(0.0, f32::max);
    let title = measure("Attempt Outcomes".into(), FontId::proportional(18.0));
    (160.0 + gap + rows + 16.0).max(title + 16.0)
}
fn time_chart(ui: &mut Ui, t: &Theme, p: &Profile, period: Period) {
    time_chart_sized(ui, t, p, period, None);
}
fn time_chart_sized(ui: &mut Ui, t: &Theme, p: &Profile, period: Period, height: Option<f32>) {
    let (b, cut) = data::buckets(p, period);
    let cutoff = if cut {
        format!(
            "Showing latest {} {} buckets; totals above cover the selected range.",
            b.len(),
            period.label().to_lowercase()
        )
    } else {
        String::new()
    };
    if cut && height.is_none() {
        note(ui, t, &cutoff);
    }
    let values = b
        .iter()
        .map(|(day, a)| Bar {
            label: if period == Period::Monthly {
                let (y, m, _) = data::date(*day);
                format!("{y:04}-{m:02}")
            } else {
                data::short_date(*day)
            },
            values: [a.recorded as f64 / 60000.0, a.estimated as f64 / 60000.0],
            tip: format!(
                "{} · {}\n{} recorded\n{} estimated\n{} unknown duration · {} attempts{}",
                period.label(),
                data::date_label(*day),
                duration(a.recorded),
                duration(a.estimated),
                a.unknown,
                a.attempts(),
                if cut && height.is_some() {
                    format!("\n{cutoff}")
                } else {
                    String::new()
                }
            ),
        })
        .collect::<Vec<_>>();
    let format = |v: f64| {
        if v >= 60.0 {
            format!("{:.1}h", v / 60.0)
        } else {
            format!("{v:.1}m")
        }
    };
    let items = [("Recorded", t.accent), ("Estimated", t.muted)];
    if let Some(height) = height {
        // Match the measured left-hand body, including the right-hand legend.
        let legend_height = charts::inline_legend_height(ui, t, &items);
        let plot_height = overview_plot_height(height, legend_height, ui.spacing().item_spacing.y);
        charts::bars_with_height(ui, t, &values, [t.accent, t.muted], plot_height, format);
        charts::inline_legend(ui, t, &items, legend_height);
    } else {
        bars(ui, t, &values, [t.accent, t.muted], format);
        legend(ui, t, &items);
    }
}
fn overview_plot_height(body: f32, legend: f32, gap: f32) -> f32 {
    (body - legend - gap).max(48.0)
}
fn outcome_colors(t: &Theme) -> [egui::Color32; 6] {
    [t.success, t.warning, t.muted, t.danger, t.focus, t.border]
}
fn outcomes(ui: &mut Ui, t: &Theme, p: &Profile) -> f32 {
    let colors = outcome_colors(t);
    let a = &p.total;
    ui.horizontal_wrapped(|ui| {
        charts::donut(ui, t, &a.outcomes, &colors, a.attempts());
        ui.vertical(|ui| {
            for (i, &name) in OUTCOME_NAMES.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                    ui.painter().rect_filled(r, 0, colors[i]);
                    ui.label(format!("{name}: {}", a.outcomes[i]));
                });
            }
        });
    })
    .response
    .rect
    .height()
}
fn day_tip(d: i64, a: &Totals) -> String {
    format!(
        "{}\n{} recorded · {} estimated\n{} attempts · {} completed\n{} judged notes · {} unknown duration",
        data::date_label(d),
        duration(a.recorded),
        duration(a.estimated),
        a.attempts(),
        a.completed(),
        a.heads,
        a.unknown
    )
}
// The calendar uses a fixed pitch, independent of selected range, window
// width and outcome height.
const ACTIVITY_CALENDAR_CELL: f32 = 22.5;
const ACTIVITY_CALENDAR_CELL_GAP: f32 = 4.5;
const ACTIVITY_CALENDAR_PITCH: f32 = ACTIVITY_CALENDAR_CELL + ACTIVITY_CALENDAR_CELL_GAP;
const ACTIVITY_CALENDAR_GUTTER: f32 = 32.0;
const ACTIVITY_CALENDAR_MIN: f32 = 200.0;
const ACTIVITY_CALENDAR_MAX_WEEKS: i64 = 26;
const ACTIVITY_CHART_GAP: f32 = 72.0;
fn calendar_weeks(first: i64, today: i64) -> i64 {
    ((data::monday(today) - data::monday(first)) / 7 + 1).clamp(1, ACTIVITY_CALENDAR_MAX_WEEKS)
}
fn calendar_grid_height(body: Option<f32>) -> f32 {
    let grid = 25.0 + 7.0 * ACTIVITY_CALENDAR_PITCH;
    body.map_or(grid, |h| grid.max(h))
}
fn calendar(
    ui: &mut Ui,
    t: &Theme,
    p: &Profile,
    selected: Option<i64>,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
    body: Option<f32>,
) {
    let width = ui.available_width().max(1.0);
    let last = data::monday(p.today);
    let weeks = calendar_weeks(p.first, p.today);
    let start = last - (weeks - 1) * 7;
    let selected = selected
        .filter(|d| *d >= p.first && *d >= start && *d <= p.today)
        .unwrap_or(p.today);
    let cell = ACTIVITY_CALENDAR_PITCH;
    let height = calendar_grid_height(body);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter_at(rect);
    for w in 0..weeks {
        let day = start + w * 7;
        if w == 0 || data::date(day).1 != data::date(day - 7).1 {
            painter.text(
                rect.min + egui::vec2(29.0 + w as f32 * cell, 5.0),
                Align2::LEFT_TOP,
                data::short_date(day),
                FontId::proportional(10.0),
                t.muted,
            );
        }
    }
    for d in 0..7 {
        menu.row(CALENDAR);
        if d % 2 == 0 {
            painter.text(
                rect.min + egui::vec2(0.0, 25.0 + (d as f32 + 0.5) * cell),
                Align2::LEFT_CENTER,
                ["M", "T", "W", "T", "F", "S", "S"][d as usize],
                FontId::proportional(10.0),
                t.muted,
            );
        }
        for w in 0..weeks {
            let day = start + w * 7 + d;
            if day < p.first || day > p.today {
                continue;
            }
            let a = p.days.get(&day).copied().unwrap_or_default();
            let min = rect.min + egui::vec2(29.0 + w as f32 * cell, 25.0 + d as f32 * cell);
            let r = Rect::from_min_size(min, Vec2::splat(ACTIVITY_CALENDAR_CELL));
            let response = ui.interact(r, ui.id().with(("profile-day", day)), Sense::click());
            let level = if a.time() == 0 {
                0
            } else if a.time() < 30 * 60_000 {
                1
            } else if a.time() < 60 * 60_000 {
                2
            } else if a.time() < 120 * 60_000 {
                3
            } else {
                4
            };
            charts::heat_cell(
                &painter,
                r,
                t.surface,
                t.accent,
                level as f32 / 4.0,
                (a.unknown > 0 || a.attempts() > 0 && a.time() == 0).then_some(t.warning),
                (selected == day || response.hovered()).then_some(t.focus),
            );
            track(menu, frame, ui, t, CALENDAR, Action::Day(day), &response);
            let mut tip = day_tip(day, &a);
            if selected == day {
                tip.push_str(&format!(
                    "\n{} active days · {} current streak · {} longest streak (selected range)",
                    p.days.len(),
                    p.current_streak,
                    p.longest_streak
                ));
            }
            response.on_hover_text(tip);
        }
    }
}
// Keep the accepted 7D column width as a base for the heading.
// Each extra displayed week beyond the 7D reference adds one fixed pitch,
// so the outcome chart moves right even before the grid exceeds 200pt.
fn activity_calendar_preferred_width(weeks: i64, reference_weeks: i64, min_width: f32) -> f32 {
    let weeks = weeks.clamp(1, ACTIVITY_CALENDAR_MAX_WEEKS);
    let extra = (weeks - reference_weeks.clamp(1, 2)).max(0) as f32 * ACTIVITY_CALENDAR_PITCH;
    (min_width + extra).max(ACTIVITY_CALENDAR_GUTTER + weeks as f32 * ACTIVITY_CALENDAR_PITCH)
}
// The calendar/outcomes row and the two distributions use the exact same
// column rectangles. Prefer equal widths; give a long calendar more room
// only when the outcome column can still fit its content.
const ACTIVITY_GRID_MIN: f32 = 1050.0;
const ACTIVITY_COLUMN_MIN: f32 = 320.0;
#[derive(Clone, Copy, Debug)]
struct ActivityGrid {
    left: f32,
    right: f32,
}
impl ActivityGrid {
    fn width(self) -> f32 {
        self.left + ACTIVITY_CHART_GAP + self.right
    }
}
fn activity_grid(width: f32, calendar_width: f32, outcome_width: f32) -> Option<ActivityGrid> {
    if width < ACTIVITY_GRID_MIN {
        return None;
    }
    let right_min = outcome_width.max(ACTIVITY_COLUMN_MIN);
    let max_left = width - ACTIVITY_CHART_GAP - right_min;
    if max_left < ACTIVITY_COLUMN_MIN {
        return None;
    }
    let left = ((width - ACTIVITY_CHART_GAP) * 0.5)
        .max(calendar_width)
        .min(max_left);
    Some(ActivityGrid {
        left,
        right: width - ACTIVITY_CHART_GAP - left,
    })
}
// Allocate the right column first as before, so the calendar can inherit its
// body height. Use this same helper for the lower distribution row as well.
fn activity_pair<R>(
    ui: &mut Ui,
    g: ActivityGrid,
    right: impl FnOnce(&mut Ui) -> R,
    left: impl FnOnce(&mut Ui, R),
) {
    let spacing = ui.spacing().item_spacing.x;
    ui.allocate_ui_with_layout(
        Vec2::new(g.width(), 0.0),
        egui::Layout::right_to_left(egui::Align::Min),
        |ui| {
            ui.set_width(g.width());
            ui.spacing_mut().item_spacing.x = ACTIVITY_CHART_GAP;
            let value = ui
                .allocate_ui_with_layout(
                    Vec2::new(g.right, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(g.right);
                        ui.spacing_mut().item_spacing.x = spacing;
                        right(ui)
                    },
                )
                .inner;
            ui.allocate_ui_with_layout(
                Vec2::new(g.left, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width(g.left);
                    ui.spacing_mut().item_spacing.x = spacing;
                    left(ui, value)
                },
            );
        },
    );
}
fn activity_calendar_column(
    ui: &mut Ui,
    t: &Theme,
    p: &Profile,
    selected: Option<i64>,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
    required: f32,
    body: Option<f32>,
) {
    if ui.available_width() >= required {
        calendar(ui, t, p, selected, menu, frame, body);
    } else {
        // Keep the fixed cell size and all displayed weeks. Only the calendar
        // scrolls horizontally when the shared column cannot hold them.
        egui::ScrollArea::horizontal()
            .id_salt("profile-calendar-horizontal")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(required);
                calendar(ui, t, p, selected, menu, frame, body);
            });
    }
}
fn activity_top(
    ui: &mut Ui,
    t: &Theme,
    p: &Profile,
    selected: Option<i64>,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
    grid: Option<ActivityGrid>,
    required: f32,
) {
    if let Some(g) = grid {
        activity_pair(
            ui,
            g,
            |ui| {
                ui.spacing_mut().item_spacing.x = ACTIVITY_OUTCOME_INNER_GAP;
                heading(ui, t, "Attempt Outcomes");
                outcomes(ui, t, p)
            },
            |ui, height| {
                heading(ui, t, "Activity Calendar");
                activity_calendar_column(ui, t, p, selected, menu, frame, required, Some(height));
            },
        );
    } else {
        heading(ui, t, "Activity Calendar");
        activity_calendar_column(ui, t, p, selected, menu, frame, required, None);
        heading(ui, t, "Attempt Outcomes");
        outcomes(ui, t, p);
    }
}
fn distribution(ui: &mut Ui, t: &Theme, labels: &[&str], values: &[Count], stack: bool) {
    let b = labels
        .iter()
        .zip(values)
        .map(|(label, c)| Bar {
            label: (*label).into(),
            values: if stack {
                [c.completed as f64, c.unfinished as f64]
            } else {
                [c.total() as f64, 0.0]
            },
            tip: format!(
                "{label}\n{} attempts · {} completed · {} not completed",
                c.total(),
                c.completed,
                c.unfinished
            ),
        })
        .collect::<Vec<_>>();
    bars(ui, t, &b, [t.accent, t.warning], |v| format!("{v:.1}"));
    if stack {
        legend(
            ui,
            t,
            &[("Completed", t.accent), ("Not completed", t.warning)],
        );
    }
}
fn activity(
    ui: &mut Ui,
    t: &Theme,
    p: &Profile,
    period: Period,
    selected: Option<i64>,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
) {
    let weeks = calendar_weeks(p.first, p.today);
    let reference_weeks = calendar_weeks(p.today - 6, p.today);
    let title = ui
        .painter()
        .layout_no_wrap(
            "Activity Calendar".into(),
            FontId::proportional(18.0),
            t.text,
        )
        .size()
        .x;
    let required = activity_calendar_preferred_width(
        weeks,
        reference_weeks,
        ACTIVITY_CALENDAR_MIN.max(title + 8.0),
    );
    let grid = activity_grid(ui.available_width(), required, outcomes_width(ui, t, p));
    activity_top(ui, t, p, selected, menu, frame, grid, required);
    heading(ui, t, "Play Time");
    menu.row(nm::ACTIONS);
    ui.horizontal_wrapped(|ui| {
        for v in Period::ALL {
            let r = ui.add_sized(
                [86.0, 32.0],
                egui::Button::new(v.label())
                    .selected(period == v)
                    .corner_radius(0),
            );
            track(menu, frame, ui, t, nm::ACTIONS, Action::Period(v), &r);
        }
    });
    time_chart(ui, t, p, period);
    if let Some(g) = grid {
        activity_pair(
            ui,
            g,
            |ui| {
                heading(ui, t, "Rate Distribution");
                distribution(ui, t, &data::RATE_LABELS, &p.rates, false);
            },
            |ui, ()| {
                heading(ui, t, "Difficulty Distribution");
                distribution(ui, t, &data::DIFFICULTY_LABELS, &p.difficulty, true);
            },
        );
    } else {
        heading(ui, t, "Difficulty Distribution");
        distribution(ui, t, &data::DIFFICULTY_LABELS, &p.difficulty, true);
        heading(ui, t, "Rate Distribution");
        distribution(ui, t, &data::RATE_LABELS, &p.rates, false);
    }
    heading(ui, t, "Most Played Packs");
    let max = p.packs.first().map_or(1, |v| v.1).max(1);
    for (pack, count) in p.packs.iter().take(8) {
        ui.horizontal_wrapped(|ui| {
            ui.label(pack);
            ui.label(RichText::new(format!("{count} plays")).color(t.muted));
        });
        let (r, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width().max(1.0), 8.0),
            Sense::hover(),
        );
        charts::bar(
            &ui.painter_at(r),
            r,
            (*count as f64 / max as f64) as f32,
            t.surface,
            t.accent,
        );
        ui.add_space(5.0);
    }
    if p.packs.len() > 8 {
        note(
            ui,
            t,
            format!(
                "{} other packs · {} plays",
                p.packs.len() - 8,
                p.packs.iter().skip(8).map(|v| v.1).sum::<u64>()
            ),
        );
    }
    if p.packs.is_empty() {
        note(ui, t, "No pack data.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn activity_reopen_preserves_profile_data_without_live_menu() {
        use super::super::activity::{Activity, ActivityStack};
        let mut stack = ActivityStack::default();
        assert!(stack.push(Activity::Profile(Box::default())));
        let (p, _) = stack.profile();
        p.memory.tab = Tab::Patterns;
        p.memory.range = Range::Days30;
        p.memory.patterns.selected = 7;
        p.memory.scroll[3] = 120.0;
        p.memory.pattern_summary = Some(Ok(PatternSummary::default()));
        p.menu.commands.push_back(NavCommand::Help);
        p.explicit_reload = true;
        assert!(stack.pop());
        assert!(stack.push(Activity::Profile(Box::default())));
        let (p, _) = stack.profile();
        assert!(p.memory.tab == Tab::Patterns && p.memory.range == Range::Days30);
        assert_eq!(p.memory.patterns.selected, 7);
        assert_eq!(p.memory.scroll[3], 120.0);
        assert!(p.memory.pattern_summary.as_ref().is_some_and(Result::is_ok));
        assert!(p.memory.stale.iter().all(|v| *v));
        assert!(p.menu.commands.is_empty() && !p.explicit_reload);
    }
    #[test]
    fn overview_body_includes_legend_and_gap() {
        for body in [160.0, 180.0, 232.0, 280.0] {
            for legend in [16.0, 20.0, 32.0] {
                for gap in [4.0, 8.0, 12.0] {
                    let plot = overview_plot_height(body, legend, gap);
                    assert_eq!(plot + legend + gap, body);
                }
            }
        }
        assert_eq!(overview_plot_height(40.0, 20.0, 8.0), 48.0);
    }
    #[test]
    fn activity_shared_columns_fit_calendar_and_outcomes() {
        for reference in [1, 2] {
            let mut previous = 0.0;
            for weeks in reference..=ACTIVITY_CALENDAR_MAX_WEEKS {
                let required =
                    activity_calendar_preferred_width(weeks, reference, ACTIVITY_CALENDAR_MIN);
                if previous > 0.0 {
                    assert_eq!(required - previous, ACTIVITY_CALENDAR_PITCH);
                }
                assert!(
                    required >= ACTIVITY_CALENDAR_GUTTER + weeks as f32 * ACTIVITY_CALENDAR_PITCH
                );
                for width in [1049.0, 1050.0, 1200.0, 1600.0, 2400.0] {
                    let grid = activity_grid(width, required, 360.0);
                    if width < ACTIVITY_GRID_MIN {
                        assert!(grid.is_none());
                        continue;
                    }
                    let g = grid.unwrap();
                    assert!((g.width() - width).abs() < 0.001);
                    assert!(g.left >= ACTIVITY_COLUMN_MIN && g.right >= 360.0);
                    let max_left = width - ACTIVITY_CHART_GAP - 360.0;
                    assert!(g.left >= required.min(max_left) - 0.001);
                    if required <= (width - ACTIVITY_CHART_GAP) * 0.5 {
                        assert!((g.left - g.right).abs() < 0.001);
                    }
                }
                previous = required;
            }
            assert_eq!(
                activity_calendar_preferred_width(100, reference, ACTIVITY_CALENDAR_MIN),
                previous
            );
        }
        assert!(activity_grid(1050.0, 200.0, 900.0).is_none());
    }
    #[test]
    fn calendar_fixed_cells_preserve_alignment_and_minimum_height() {
        let grid = 25.0 + 7.0 * ACTIVITY_CALENDAR_PITCH;
        assert_eq!(ACTIVITY_CALENDAR_CELL, 22.5);
        assert_eq!(ACTIVITY_CALENDAR_CELL_GAP, 4.5);
        assert_eq!(ACTIVITY_CALENDAR_PITCH, 27.0);
        assert_eq!(calendar_grid_height(None), grid);
        for body in [0.0, 160.0, 180.0, 213.0, 214.0, 215.0, 220.0] {
            assert_eq!(calendar_grid_height(Some(body)), body.max(grid));
        }
        for today in 0..14 {
            for days in [7, 30, 90, 300] {
                let weeks = calendar_weeks(today - days + 1, today);
                assert!((1..=ACTIVITY_CALENDAR_MAX_WEEKS).contains(&weeks));
                assert_eq!(
                    weeks,
                    ((data::monday(today) - data::monday(today - days + 1)) / 7 + 1).min(26)
                );
            }
        }
    }
    #[test]
    fn stable_distinct_controls() {
        let ids = [
            Action::Back,
            Action::Reload,
            Action::Tab(Tab::Overview),
            Action::Tab(Tab::Activity),
            Action::Tab(Tab::Skills),
            Action::Skill(0),
            Action::Skill(1),
            Action::Tab(Tab::Patterns),
            Action::Pattern(0),
            Action::Pattern(1),
            Action::PatternMetric(false, patterns::Metric::Accuracy),
            Action::PatternMetric(true, patterns::Metric::Accuracy),
            Action::PatternCompare(0),
            Action::Tab(Tab::Timing),
            Action::TimingLane(timing::Lane::All),
            Action::TimingLane(timing::Lane::One),
            Action::TimingMetric(timing::Metric::Accuracy),
            Action::TimingMetric(timing::Metric::Deviation),
            Action::Tab(Tab::Progression),
            Action::Progression(progression::Control::Window(0)),
            Action::Progression(progression::Control::Window(1)),
            Action::Progression(progression::Control::Skill(0)),
            Action::Progression(progression::Control::PatternStep(false)),
            Action::Progression(progression::Control::SpeedStep(false)),
            Action::Recorded(1),
            Action::Recorded(2),
            Action::Range(Range::Days7),
            Action::Range(Range::Days30),
            Action::Period(Period::Daily),
            Action::Period(Period::Weekly),
            Action::Day(0),
            Action::Day(1),
        ]
        .map(Action::id);
        for (i, id) in ids.iter().enumerate() {
            assert!(!ids[..i].contains(id));
        }
    }
    #[test]
    fn pattern_refresh_preserves_selection_and_scroll() {
        let mut s = Screen::default();
        s.memory.tab = Tab::Patterns;
        s.memory.range = Range::Days30;
        s.memory.patterns.selected = 7;
        s.memory.patterns.metric = patterns::Metric::Deviation;
        s.memory.patterns.compare[0] = false;
        s.memory.scroll[3] = 120.0;
        s.memory.pattern_summary = Some(Ok(PatternSummary::default()));
        s.invalidate_ratings();
        assert!(s.memory.pattern_summary.as_ref().is_some_and(Result::is_ok) && s.memory.stale[2]);
        assert_eq!(s.memory.patterns.selected, 7);
        assert_eq!(s.memory.patterns.metric, patterns::Metric::Deviation);
        assert!(!s.memory.patterns.compare[0]);
        assert_eq!(s.memory.scroll[3], 120.0);
        assert!(s.memory.tab == Tab::Patterns && s.memory.range == Range::Days30);
    }
    #[test]
    fn timing_refresh_preserves_controls() {
        let mut s = Screen::default();
        s.memory.tab = Tab::Timing;
        s.memory.range = Range::Days30;
        s.memory.timing.lane = timing::Lane::Left;
        s.memory.timing.metric = timing::Metric::Mean;
        s.memory.scroll[4] = 90.0;
        s.memory.timing_summary = Some(Ok(timing::View::new(TimingSummary::default())));
        s.invalidate_ratings();
        assert!(s.memory.timing_summary.as_ref().is_some_and(Result::is_ok) && s.memory.stale[3]);
        assert_eq!(s.memory.timing.lane, timing::Lane::Left);
        assert_eq!(s.memory.timing.metric, timing::Metric::Mean);
        assert_eq!(s.memory.scroll[4], 90.0);
        assert!(s.memory.tab == Tab::Timing && s.memory.range == Range::Days30);
    }
    #[test]
    fn failed_refresh_preserves_valid_data_and_does_not_retry_each_frame() {
        let mut slot = Some(Ok(42));
        let mut stale = true;
        assert!(refresh_slot(
            &mut slot,
            &mut stale,
            || Err("fixture".into()),
            "test"
        ));
        assert_eq!(slot, Some(Ok(42)));
        assert!(!stale);
        assert!(!refresh_slot(
            &mut slot,
            &mut stale,
            || panic!("unexpected retry"),
            "test"
        ));
        stale = true;
        assert!(!refresh_slot(&mut slot, &mut stale, || Ok(43), "test"));
        assert_eq!(slot, Some(Ok(43)));
        let mut empty: Option<Result<i32, String>> = None;
        assert!(refresh_slot(
            &mut empty,
            &mut stale,
            || Err("fixture".into()),
            "test"
        ));
        assert!(matches!(empty, Some(Err(_))));
    }
    // Render the real Profile screen without SDL, audio or a user's database.
    fn draw_test_frame(s: &mut Screen, store: Option<&Store>) {
        let ctx = egui::Context::default();
        let t = super::super::qds::theme::builtins().remove(0);
        let mut frame = NavFrame::default();
        let mut toasts = Toasts::default();
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                pos2(0.0, 0.0),
                Vec2::new(1200.0, 760.0),
            )),
            ..Default::default()
        });
        {
            let mut root = egui::Ui::new(
                ctx.clone(),
                egui::Id::new("profile-test-root"),
                egui::UiBuilder::new()
                    .layer_id(egui::LayerId::background())
                    .max_rect(ctx.content_rect()),
            );
            s.begin();
            assert!(
                s.draw(
                    &mut root,
                    &t,
                    store,
                    &[],
                    &mut frame,
                    false,
                    false,
                    &mut toasts
                )
                .is_none()
            );
        }
        let _ = ctx.end_pass();
    }
    #[test]
    fn skills_draw_loads_snapshot_on_cold_entry_and_after_range_change() {
        let store =
            Store::open(std::path::Path::new(":memory:")).expect("in-memory score database");
        let mut s = Screen::default();
        s.memory.tab = Tab::Skills;
        s.enter();
        assert!(s.memory.snapshot.is_none());
        draw_test_frame(&mut s, Some(&store));
        assert!(s.memory.snapshot.as_ref().is_some_and(Result::is_ok));
        assert!(s.memory.ratings.as_ref().is_some_and(Result::is_ok));
        for range in [Range::Days7, Range::Days90, Range::All, Range::Days30] {
            s.change_range(range);
            assert!(s.memory.snapshot.is_none());
            draw_test_frame(&mut s, Some(&store));
            let p = s.memory.snapshot.as_ref().unwrap().as_ref().unwrap();
            if range != Range::All {
                assert_eq!(p.first, range.first(p.today));
            }
            assert!(s.memory.ratings.as_ref().is_some_and(Result::is_ok));
            assert!(!s.memory.stale[0] && !s.memory.stale[1]);
        }
    }
    #[test]
    fn skills_draw_survives_unavailable_activity_data() {
        let mut s = Screen::default();
        s.memory.tab = Tab::Skills;
        s.enter();
        // Preserve a valid cached rating even when activity loading fails.
        s.memory.ratings = Some(Ok(Ratings::default()));
        s.memory.stale[1] = false;
        draw_test_frame(&mut s, None);
        assert!(matches!(s.memory.snapshot, Some(Err(_))));
        assert!(s.memory.ratings.as_ref().is_some_and(Result::is_ok));
        s.change_range(Range::Days7);
        draw_test_frame(&mut s, None);
        assert!(matches!(s.memory.snapshot, Some(Err(_))));
        assert!(matches!(s.memory.ratings, Some(Err(_))));
    }
    #[test]
    fn changing_range_discards_range_specific_cache() {
        let mut s = Screen::default();
        s.memory.pattern_summary = Some(Ok(PatternSummary::default()));
        s.memory.ratings = Some(Ok(Ratings::default()));
        s.change_range(Range::Days7);
        assert!(s.memory.pattern_summary.is_none() && s.memory.ratings.is_none());
        assert!(s.memory.stale[..4].iter().all(|v| *v));
    }
    #[test]
    fn reload_keeps_tab_range_and_scroll() {
        let mut s = Screen::default();
        s.memory.tab = Tab::Activity;
        s.memory.range = Range::Days90;
        s.memory.scroll = [15.0, 70.0, 0.0, 0.0, 0.0, 0.0];
        s.memory.selected_day = Some(42);
        s.memory.snapshot = Some(Err("fixture".into()));
        s.enter();
        assert!(s.memory.stale[0]);
        assert!(s.memory.tab == Tab::Activity && s.memory.range == Range::Days90);
        assert_eq!(s.memory.scroll, [15.0, 70.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(s.memory.selected_day, Some(42));
    }
}

fn coverage<T>(s: &crate::analytics::attempt::Summary<T>) -> String {
    format!(
        "{} / {} eligible scores analyzed\n{} pending · {} rejected",
        s.analyzed, s.eligible, s.pending, s.rejected
    )
}
