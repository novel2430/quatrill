//! Browse activities and shared browse services. The application runtime drives
//! one iteration at a time; LibraryActivity owns the actual root view state.
use super::activity::{Activity, ActivityStack, Destination, History, Kind, Recorded, Transition};
use super::library_nav::{self as ln, Action as A, Edit};
use super::navigation::menu as nm;
use super::runtime::FrameDriver;
use super::scores::Action as HA;
use super::{
    model::{self, Filter, Preferences, SongRow, Sort},
    navigation::{
        controller::{
            ActionOutcome, Direction, EditKind, FocusTransition, InputMode, Intent, NavCommand,
            NavFrame, NavId, Registry, TargetKind,
        },
        keymap::{InputRouter, Route},
        sdl as nav_sdl,
    },
    preview::Preview,
    qds::theme::{self, Theme},
};
use super::{qds::icons::Icon, qds::widgets as qw};
use crate::terminal::{self, Style as TermStyle};
use crate::ui_canvas::EguiCanvas;
use egui_sdl3::{
    egui::{self, RichText, Vec2},
    sdl3,
};
use quatrill_content::library::{self, ChartEntry, Library, RefreshJob, ScanEvent};
use sdl3::{
    event::{Event, WindowEvent},
    keyboard::{Mod, Scancode},
};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::mpsc::TryRecvError,
    time::{Duration, Instant},
};

// Register the exact response used by mouse input, not a duplicate invisible widget.
macro_rules! track {
    ($s:expr,$ui:expr,$t:expr,$group:expr,$action:expr,$kind:expr,$response:expr) => {{
        let response = $response;
        let action = $action;
        $s.activities.library.nav_ui.track(
            &mut $s.activities.library.nav,
            $ui,
            $t,
            $group,
            action.fixed(),
            action,
            $kind,
            &response,
        );
        response
    }};
}
macro_rules! button {
    ($s:expr,$ui:expr,$t:expr,$group:expr,$action:expr,$response:expr) => {{
        let action = $action;
        let response = track!(
            $s,
            $ui,
            $t,
            $group,
            action.clone(),
            TargetKind::Button,
            $response
        );
        if response.clicked() {
            $s.activities.library.nav_actions.push(action);
        }
        response
    }};
}
// Shared column inset for the fixed header and virtualized song rows.
const SONG_COLUMN_INSET: f32 = 12.0;
const SONG_ROW_HEIGHT: f32 = 58.0;
const SONG_MIN_VIEWPORT: f32 = 64.0;

/// Keep a fully visible selection stationary; otherwise reveal the nearest edge.
/// Match egui 0.34.3 show_rows: row spacing is included except after the last row.
/// Clamp BEFORE show_rows paints, not just when ScrollArea commits its state.
fn song_scroll_target(
    previous: Option<f32>,
    cursor: usize,
    count: usize,
    spacing: f32,
    viewport: f32,
) -> Option<f32> {
    list_scroll_target(
        previous,
        cursor,
        count,
        SONG_ROW_HEIGHT,
        spacing,
        viewport.max(SONG_MIN_VIEWPORT),
    )
}
fn list_scroll_target(
    previous: Option<f32>,
    cursor: usize,
    count: usize,
    row_height: f32,
    spacing: f32,
    viewport: f32,
) -> Option<f32> {
    let stride = row_height + spacing;
    let content = (count as f32 * stride - spacing).max(0.0);
    let max_offset = (content - viewport).max(0.0);
    let raw = previous.unwrap_or(0.0);
    let offset = raw.clamp(0.0, max_offset);
    let mut target = offset;
    if count > 0 {
        let top = cursor.min(count - 1) as f32 * stride;
        let bottom = top + row_height;
        if top < offset {
            target = top;
        } else if bottom > offset + viewport {
            target = bottom - viewport;
        }
    }
    target = target.clamp(0.0, max_offset);
    // Avoid forcing an offset when egui's committed viewport already fits.
    // A sub-point difference can arise from egui's device-pixel rounding.
    if previous.is_none() || (target - raw).abs() > 0.5 {
        Some(target)
    } else {
        None
    }
}
fn song_columns(rect: egui::Rect) -> (f32, f32) {
    let inset = SONG_COLUMN_INSET.min(rect.width().max(0.0) * 0.5);
    (rect.left() + inset, rect.right() - inset)
}
fn song_header(ui: &egui::Ui, t: &Theme, header: egui::Rect, columns: (f32, f32)) {
    let (left, right) = columns;
    let p = ui.painter_at(header);
    let font = egui::FontId::proportional(11.0);
    let y = header.center().y;
    // Keep a separate clip for the title so it cannot overlap MSD in a narrow panel.
    let clip = egui::Rect::from_min_max(
        egui::pos2(left, header.top()),
        egui::pos2((right - 42.0).max(left), header.bottom()),
    );
    p.with_clip_rect(clip).text(
        egui::pos2(left, y),
        egui::Align2::LEFT_CENTER,
        "TRACK / ARTIST",
        font.clone(),
        t.muted,
    );
    p.text(
        egui::pos2(right, y),
        egui::Align2::RIGHT_CENTER,
        "MSD",
        font,
        t.muted,
    );
}

pub struct Launch {
    pub navigation: super::navigation::preferences::Preferences,
    pub chart: ChartEntry,
    pub rate: f64,
    pub song_offset_ms: f64,
    pub options: super::gameplay::Options,
    pub autoplay: bool,
    pub artwork: super::preview::ResultArt,
    pub replay_id: Option<i64>,
}
/// The non-poppable root owns its selection and transient UI state.
#[derive(Default)]
pub(super) struct LibraryActivity {
    pub(super) nav: NavFrame,
    pb_key: Option<(String, i64)>,
    pb_label: String,
    pb_count: usize,
    pb_replays: Vec<crate::scores::Ranked>,
    rows: Vec<SongRow>,
    filter: Filter,
    selected: Option<usize>,
    cursor: usize,
    scroll_to: bool,
    song_scroll_offset: Option<f32>,
    correction_key: Option<(usize, Result<String, String>)>,
    offset_focus: bool,
    search_focus: bool,
    search_request: bool,
    dirty: bool,
    nav_ui: ln::UiState,
    nav_actions: Vec<A>,
    autoplay: bool,
}
impl LibraryActivity {
    pub(super) fn new() -> Self {
        Self {
            scroll_to: true,
            dirty: true,
            ..Default::default()
        }
    }
}
pub(super) enum BrowseStep {
    Continue,
    Launch(Launch),
}
/// Per-activation presentation/input bookkeeping, not a second activity stack.
#[derive(Default)]
pub(super) struct BrowseFrame {
    visual_paced: bool,
    text: bool,
    dpi_logged: bool,
    pub(super) presented: Option<Instant>,
}
pub(super) struct BrowseState {
    pub scores: Option<crate::scores::Store>,
    replay_id: Option<i64>,
    db: PathBuf,
    preferences_store: model::persistence::Store,
    prefs: Preferences,
    roots: Vec<PathBuf>,
    root_input: String,
    charts: Vec<ChartEntry>,
    hay: Vec<String>,
    packs: Vec<(PathBuf, String)>,
    themes: Vec<Theme>,
    theme_idx: usize,
    theme_dirty: bool,
    theme_dir: PathBuf,
    refresh: Option<RefreshJob>,
    status: String,
    refresh_manual: bool,
    refresh_partial: bool,
    refresh_saved: bool,
    pub(crate) toasts: super::qds::toast::Toasts,
    preview: Preview,
    fonts_installed: bool,
    pub(super) activities: ActivityStack,
    nav_router: InputRouter,
    ime_active: bool,
    suppress_text: Option<String>,
    help: bool,
    rating_worker: crate::analytics::rating::Worker,
    available: HashSet<String>,
    history_launch: Option<(String, f64, Option<i64>)>,
    key_draft: [String; 4],
    launch: bool,
}
impl BrowseState {
    pub fn new(db: PathBuf, explicit: Vec<PathBuf>) -> Result<Self, String> {
        let dir = model::config_dir()?;
        let (preferences_store, prefs, notices) = model::persistence::Store::open(&dir);
        let key_draft = prefs.gameplay.keys.clone();
        let theme_dir = dir.join("themes");
        let (themes, errors) = theme::registry(&theme_dir);
        let theme_idx = themes.iter().position(|t| t.id == prefs.theme).unwrap_or(0);
        let media_db = db.with_extension("media.db");
        let score_result = crate::scores::path().and_then(|p| crate::scores::Store::open(&p));
        let (scores, score_notice) = match score_result {
            Ok(db) => (Some(db), String::new()),
            Err(e) => (None, format!("Scores: {e}")),
        };
        let mut s = Self {
            scores,
            replay_id: None,
            db,
            preferences_store,
            prefs,
            roots: vec![],
            root_input: String::new(),
            charts: vec![],
            hay: vec![],
            packs: vec![],
            themes,
            theme_idx,
            theme_dirty: true,
            theme_dir,
            refresh: None,
            status: String::new(),
            refresh_manual: false,
            refresh_partial: false,
            refresh_saved: false,
            toasts: Default::default(),
            preview: Preview::new(media_db),
            fonts_installed: false,
            activities: ActivityStack::default(),
            nav_router: InputRouter::default(),
            ime_active: false,
            suppress_text: None,
            help: false,
            rating_worker: Default::default(),
            available: HashSet::new(),
            history_launch: None,
            key_draft,
            launch: false,
        };
        for notice in notices {
            s.toasts
                .error("Unable to load or initialize preferences.", &notice);
        }
        if !errors.is_empty() {
            s.toasts
                .warn_detail("Some themes could not be loaded.", &errors.join("; "));
        }
        if !score_notice.is_empty() {
            s.toasts
                .error("Unable to open local scores.", &score_notice);
        }
        if s.db.exists() {
            if let Err(e) = s.reload() {
                s.toasts.error("Unable to load library.", &e);
            }
        }
        if !explicit.is_empty() {
            s.roots = explicit;
        } else if let Some(roots) = s.prefs.songs_dirs.clone() {
            s.roots = roots;
        } else if s.roots.is_empty() {
            #[cfg(not(windows))]
            if let Some(h) = std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
            {
                s.roots = [
                    h.join(".local/share/etterna/Songs"),
                    h.join("Games/etterna/Songs"),
                ]
                .into_iter()
                .filter(|p| p.is_dir())
                .collect();
            }
            #[cfg(windows)]
            {
                let mut candidates = Vec::new();
                for var in ["APPDATA", "LOCALAPPDATA"] {
                    if let Some(dir) = std::env::var_os(var)
                        .map(PathBuf::from)
                        .filter(|p| p.is_absolute())
                    {
                        candidates.push(dir.join("Etterna").join("Songs"));
                    }
                }
                if let Some(home) = std::env::var_os("USERPROFILE")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                {
                    candidates.push(home.join("Games").join("Etterna").join("Songs"));
                }
                candidates.push(PathBuf::from(r"C:\Games\Etterna\Songs"));
                s.roots = candidates.into_iter().filter(|p| p.is_dir()).collect();
            }
        }
        s.refresh_recent();
        if !s.roots.is_empty() {
            s.start_refresh(false, false);
        } else {
            // An explicitly empty songs_dirs must not show old cached charts.
            // Leave the on-disk library intact until a nonempty root list is applied.
            s.charts.clear();
            s.hay.clear();
            s.packs.clear();
            s.available.clear();
            s.transition(Transition::Push(Destination::Settings));
            s.status = "Add a Songs directory to begin".into();
        }
        Ok(s)
    }
    // Developer scenario only. Use the production query, selection, launch and
    // transition paths rather than fabricating a session or mouse coordinates.
    pub(super) fn benchmark_prepare(&mut self) {
        self.prefs.preview = false;
    }
    pub(super) fn benchmark_visible(&self) -> bool {
        self.activities.current() == Kind::Library
            && self.activities.library.selected.is_some()
            && self.scores.is_some()
    }
    pub(super) fn benchmark_settled(&self) -> bool {
        self.benchmark_visible()
            && self.refresh.is_none()
            && !self.rating_worker.analytics_running()
    }
    pub(super) fn benchmark_catalog_count(&self) -> usize {
        self.charts.len()
    }
    pub(super) fn benchmark_launch(&mut self) -> Result<(), String> {
        self.activities.library.filter.text = "Scenario".into();
        self.activities.library.dirty = true;
        self.rebuild();
        let i = self
            .activities
            .library
            .selected
            .ok_or("Scenario search returned no chart")?;
        if !Self::can_play(&self.charts[i]) {
            return Err("Scenario chart unavailable".into());
        }
        self.activities.library.autoplay = true;
        self.launch = true;
        Ok(())
    }
    pub(super) fn benchmark_profile(&mut self, open: bool) {
        self.transition(if open {
            Transition::Push(Destination::Profile)
        } else {
            Transition::Pop
        });
    }
    pub fn theme(&self) -> &Theme {
        &self.themes[self.theme_idx]
    }
    pub fn resume(&mut self) {
        self.nav_router.reset();
        if let Some(menu) = self.activities.active_history_menu() {
            menu.reset();
            menu.reveal = true;
        }
        self.activities.library.nav_ui.edit = None;
        self.suppress_text = None;
        self.ime_active = false;
        self.activities.nav().reset_input();
        self.activities.library.correction_key = None;
        self.activities.library.offset_focus = false;
        self.activities.scores_memory().invalidate();
        self.activities.profile_memory().invalidate();
        for activity in self.activities.activities_mut() {
            match activity {
                Activity::ChartHistory(p) => {
                    p.model.reload(self.scores.as_ref());
                    if let Some(e) = p.model.error() {
                        self.toasts.error("Unable to load chart history.", e);
                    }
                }
                Activity::RecordedResults(p) => {
                    if let Some(db) = &self.scores {
                        let p = &mut p.model;
                        let r = &p.score.record;
                        match db.top_five_version(&r.chart_id, r.rate, &r.engine_version) {
                            Ok(history) => p.history = Ok(history),
                            Err(e) => {
                                self.toasts.error("Unable to load score history.", &e);
                                if p.history.is_err() {
                                    p.history = Err(e);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        self.activities.library.pb_key = None;
        self.refresh_recent();
        self.theme_dirty = true;
        self.activities.library.search_focus = false;
        self.activities.library.search_request = false;
        self.preview.stop();
    }
    pub fn error(&mut self, message: &'static str, e: String) {
        self.toasts.session_error(message, &e);
    }
    fn refresh_recent(&mut self) {
        if let Some(db) = &self.scores {
            match db.recent() {
                Ok(ids) => {
                    self.prefs.recent = ids;
                    self.activities.library.dirty = true;
                }
                Err(e) => eprintln!(
                    "{} {e}",
                    terminal::stderr().paint(TermStyle::Warning, "Recent scores:")
                ),
            }
        }
    }
    fn save_config(&mut self) -> bool {
        match self.preferences_store.save_config(&self.prefs) {
            Ok(()) => true,
            Err(e) => {
                self.toasts.error("Unable to save configuration.", &e);
                false
            }
        }
    }
    fn save_state(&mut self) -> bool {
        match self.preferences_store.save_state(&self.prefs) {
            Ok(()) => true,
            Err(e) => {
                self.toasts.error("Unable to save application state.", &e);
                false
            }
        }
    }
    fn reload(&mut self) -> Result<(), String> {
        let db = Library::open_reader(&self.db)?;
        self.roots = db.roots()?;
        self.charts = db.charts()?;
        self.activities.profile_memory().invalidate();
        self.rating_worker.request();
        self.available = self
            .charts
            .iter()
            .filter(|c| Self::can_play(c))
            .map(|c| c.chart_id.clone())
            .collect();
        self.hay = model::haystacks(&self.charts);
        self.packs = self
            .charts
            .iter()
            .map(|c| (c.root.clone(), c.pack.clone()))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        self.activities.library.selected = None;
        self.activities.library.correction_key = None;
        self.activities.library.offset_focus = false;
        self.activities.library.dirty = true;
        Ok(())
    }
    fn start_refresh(&mut self, manual: bool, apply_directories: bool) {
        if self.refresh.is_some() {
            return;
        }
        if self.roots.is_empty() {
            self.toasts.warning("Add a Songs directory first.");
            return;
        }
        match library::refresh_background(self.db.clone(), self.roots.clone()) {
            Ok(rx) => {
                self.refresh_saved = if apply_directories {
                    self.prefs.songs_dirs = Some(self.roots.clone());
                    self.save_config()
                } else {
                    true
                };
                self.refresh = Some(rx);
                self.refresh_manual = manual;
                self.refresh_partial = false;
                self.status = "Scanning library…".into();
            }
            Err(e) => self.toasts.error("Unable to refresh library.", &e),
        }
    }
    fn poll_refresh(&mut self) {
        let mut finished = false;
        let mut reload = false;
        if let Some(rx) = &self.refresh {
            loop {
                match rx.try_recv() {
                    Ok(ScanEvent::RootStarted(p)) => {
                        eprintln!(
                            "{} {}",
                            terminal::stderr().paint(TermStyle::Heading, "Scanning"),
                            p.display()
                        );
                        self.status = "Scanning library…".into();
                    }
                    Ok(ScanEvent::File { done, total, .. }) => {
                        self.status = format!("Scanning {done}/{total}")
                    }
                    Ok(ScanEvent::RootFailed { path, message }) => {
                        eprintln!("Songs root {}: {message}", path.display());
                        if !self.refresh_partial {
                            self.toasts
                                .warning("Some Songs directories are unavailable.");
                        }
                        self.refresh_partial = true;
                    }
                    Ok(ScanEvent::Finished(r)) => {
                        finished = true;
                        match r {
                            Ok(r) => {
                                reload = true;
                                eprintln!(
                                    "{} {} files · {} compiled · {} reused · {} diagnostics",
                                    terminal::stderr().paint(TermStyle::Success, "Scan:"),
                                    r.files_seen,
                                    r.charts_compiled,
                                    r.files_reused,
                                    r.diagnostics_new
                                );
                            }
                            Err(e) => self.toasts.error("Unable to refresh library.", &e),
                        }
                        break;
                    }
                    Err(TryRecvError::Disconnected) => {
                        finished = true;
                        self.toasts
                            .error("Unable to refresh library.", "Scan worker disconnected");
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                }
            }
        }
        if finished {
            self.refresh = None;
            self.status.clear();
        }
        if reload {
            self.preview.stop();
            match self.reload() {
                Ok(()) => {
                    if self.refresh_manual && !self.refresh_partial && self.refresh_saved {
                        self.toasts.success("Library refreshed.");
                    }
                }
                Err(e) => self.toasts.error("Unable to load refreshed library.", &e),
            }
        }
    }
    fn rebuild(&mut self) {
        if !self.activities.library.dirty {
            return;
        }
        self.activities.library.dirty = false;
        let old = self.activities.library.selected;
        let old_id = self.prefs.selected.clone();
        self.activities.library.rows = model::query(
            &self.charts,
            &self.hay,
            &self.activities.library.filter,
            &self.prefs,
        );
        let found = self
            .activities
            .library
            .rows
            .iter()
            .enumerate()
            .find_map(|(r, row)| {
                row.charts
                    .iter()
                    .copied()
                    .find(|i| Some(*i) == old)
                    .map(|i| (r, i))
            })
            .or_else(|| {
                self.activities
                    .library
                    .rows
                    .iter()
                    .enumerate()
                    .find_map(|(r, row)| {
                        row.charts
                            .iter()
                            .copied()
                            .find(|i| old_id.as_ref() == Some(&self.charts[*i].chart_id))
                            .map(|i| (r, i))
                    })
            });
        let (cursor, selected) = found.map(|(r, i)| (r, Some(i))).unwrap_or_else(|| {
            (
                0,
                self.activities
                    .library
                    .rows
                    .first()
                    .and_then(|r| r.charts.first().copied()),
            )
        });
        self.activities.library.cursor = cursor;
        self.activities.library.selected = selected;
        self.activities.library.scroll_to = true;
    }
    fn select_chart(&mut self, i: usize) {
        self.activities.library.selected = Some(i);
        self.prefs.selected = Some(self.charts[i].chart_id.clone());
    }
    fn select_row(&mut self, r: usize, scroll: bool) {
        if let Some(row) = self.activities.library.rows.get(r) {
            let i = row.charts[0];
            self.activities.library.cursor = r;
            self.select_chart(i);
            self.activities.library.scroll_to = scroll;
        }
    }
    fn move_chart(&mut self, delta: isize) {
        if let Some(row) = self
            .activities
            .library
            .rows
            .get(self.activities.library.cursor)
        {
            let pos = row
                .charts
                .iter()
                .position(|i| Some(*i) == self.activities.library.selected)
                .unwrap_or(0);
            let i = row.charts[pos.saturating_add_signed(delta).min(row.charts.len() - 1)];
            self.select_chart(i);
        }
    }
    fn scope(&mut self, scope: &str, pack: String, root: Option<PathBuf>) {
        self.prefs.scope = scope.into();
        self.prefs.pack = pack;
        self.prefs.root = root;
        if scope == "recent" {
            self.activities.library.filter.sort = Sort::Recent;
        } else if self.activities.library.filter.sort == Sort::Recent {
            self.activities.library.filter.sort = Sort::Relevance;
        }
        self.activities.library.dirty = true;
        self.save_state();
    }
    fn favorite(&mut self) {
        if let Some(i) = self.activities.library.selected {
            let id = self.charts[i].chart_id.clone();
            if !self.prefs.favorites.remove(&id) {
                self.prefs.favorites.insert(id);
            }
            self.activities.library.dirty = true;
            self.save_state();
        }
    }
    fn random(&mut self) {
        if !self.activities.library.rows.is_empty() {
            let r = (crate::ticks_ns() as usize) % self.activities.library.rows.len();
            self.select_row(r, true);
        }
    }
    // Browse-local transitions commit at the existing event/UI boundary.
    // Cross-session transitions are owned by the application runtime.
    fn transition(&mut self, transition: Transition) {
        match transition {
            Transition::Push(destination) => {
                let kind = destination.kind();
                if !self.activities.can_push(kind) {
                    return;
                }
                // Prepare database-dependent activities before changing source
                // focus or preview. Failure leaves the source intact.
                let activity = match destination {
                    Destination::Scores => Activity::Scores(History::new(Default::default())),
                    Destination::Profile => Activity::Profile(Box::default()),
                    Destination::Settings => Activity::Settings(Default::default()),
                    Destination::Calibration => Activity::Calibration(Box::default()),
                    Destination::ChartHistory(id, rate) => {
                        let art = self
                            .charts
                            .iter()
                            .find(|c| c.chart_id == id && c.root_available)
                            .map(|c| self.preview.result_art(c));
                        let p =
                            super::chart_history::Screen::new(id, rate, self.scores.as_ref(), art);
                        if let Some(e) = p.error() {
                            self.toasts.error("Unable to load chart history.", e);
                            return;
                        }
                        Activity::ChartHistory(History::new(p))
                    }
                    Destination::RecordedResults(id) => {
                        let result = self
                            .scores
                            .as_ref()
                            .ok_or_else(|| "Score database unavailable".to_string())
                            .and_then(|db| db.recorded(id));
                        let score = match result {
                            Ok(score) => score,
                            Err(e) => {
                                self.toasts.error("Unable to open recorded results.", &e);
                                return;
                            }
                        };
                        let r = &score.record;
                        let history = self
                            .scores
                            .as_ref()
                            .expect("record loaded")
                            .top_five_version(&r.chart_id, r.rate, &r.engine_version);
                        if let Err(e) = &history {
                            self.toasts.error("Unable to load score history.", e);
                        }
                        let art = self
                            .charts
                            .iter()
                            .find(|c| c.chart_id == r.chart_id && c.root_available)
                            .map(|c| self.preview.result_art(c));
                        Activity::RecordedResults(History::new(Box::new(Recorded {
                            score,
                            history,
                            art,
                        })))
                    }
                };
                let show = self.activities.nav().visible();
                self.clear_transition_input();
                if let Some(id) = self.activities.library.nav_ui.native_focus.take() {
                    self.activities.library.nav_ui.release_focus = Some(id);
                }
                self.activities.library.nav_ui.edit = None;
                self.activities.library.offset_focus = false;
                self.launch = false;
                self.replay_id = None;
                self.history_launch = None;
                self.preview.stop();
                if kind == Kind::Calibration {
                    self.rating_worker.suspend();
                }
                let pushed = self.activities.push(activity);
                debug_assert!(pushed);
                if show {
                    self.activities.nav().show();
                }
            }
            Transition::Pop => {
                if !self.activities.pop() {
                    return;
                }
                self.clear_transition_input();
                self.preview.stop();
                if self.activities.current() == Kind::Library {
                    self.activities.library.nav_ui.reveal = true;
                    self.activities.library.scroll_to = self
                        .activities
                        .library
                        .nav
                        .active()
                        .is_some_and(|f| f.group == ln::SONGS);
                }
            }
            Transition::ResetToRoot => {
                self.activities.reset();
                self.clear_transition_input();
                self.preview.stop();
            }
        }
    }
    fn clear_transition_input(&mut self) {
        self.nav_router.reset();
        self.help = false;
        self.ime_active = false;
        self.suppress_text = None;
        self.activities.library.search_focus = false;
        self.activities.library.search_request = false;
    }
    fn can_play(c: &ChartEntry) -> bool {
        c.root_available && c.simfile.is_file() && c.music.as_ref().is_some_and(|p| p.is_file())
    }
    // Session has released audio/video; represent the live saved result as its
    // historical equivalent on the stack before opening full history.
    pub fn completed_history(&mut self, id: i64) {
        let result = self
            .scores
            .as_ref()
            .ok_or_else(|| "Score database unavailable".to_string())
            .and_then(|db| db.recorded(id));
        match result {
            Ok(s) => {
                if self.activities.current() != Kind::RecordedResults
                    && self.activities.current() != Kind::ChartHistory
                {
                    self.transition(Transition::Push(Destination::RecordedResults(id)));
                }
                if self.activities.current() != Kind::ChartHistory {
                    self.transition(Transition::Push(Destination::ChartHistory(
                        s.record.chart_id,
                        s.record.rate,
                    )));
                } else if let Some((Activity::ChartHistory(page), _)) =
                    self.activities.active_parts()
                {
                    page.model.reload(self.scores.as_ref());
                    if let Some(e) = page.model.error() {
                        self.toasts.error("Unable to load chart history.", e);
                    }
                }
            }
            Err(e) => self.toasts.error("Unable to open recorded results.", &e),
        }
    }
    fn score_action(&mut self, action: super::scores::Action) {
        use super::scores::Action;
        match action {
            Action::Back => self.transition(Transition::Pop),
            Action::Settings => self.transition(Transition::Push(Destination::Settings)),
            Action::Reload | Action::Tab(_) | Action::Search | Action::Clear | Action::Rate(_) => {}
            Action::Chart(id, rate) => {
                self.transition(Transition::Push(Destination::ChartHistory(id, rate)))
            }
            Action::Details(id) => {
                self.transition(Transition::Push(Destination::RecordedResults(id)))
            }
            Action::Replay(id, chart, rate) => {
                self.history_launch = Some((chart, rate, Some(id)));
            }
            Action::Play(chart, rate) => {
                self.history_launch = Some((chart, rate, None));
            }
            Action::GoToSong(chart, rate) => {
                if let Some(i) = self.charts.iter().position(|c| c.chart_id == chart) {
                    self.transition(Transition::ResetToRoot);
                    self.activities.library.filter = Filter {
                        rate: (rate as f32).clamp(0.7, 2.0),
                        ..Filter::default()
                    };
                    self.scope("", String::new(), None);
                    self.select_chart(i);
                    self.rebuild();
                    if let Some(r) = self
                        .activities
                        .library
                        .rows
                        .get(self.activities.library.cursor)
                    {
                        let id = ln::song_id(r);
                        self.focus_item(id);
                        self.activities.library.nav_ui.reveal = true;
                    }
                    self.save_state();
                } else {
                    self.toasts.warning("Chart is no longer available.");
                }
            }
        }
    }
    // Registry borrows only the existing logical rows. Ordinary targets are a
    // small snapshot from the last rendered frame. No egui widgets per hidden row.
    fn with_nav<R>(&mut self, f: impl FnOnce(&mut NavFrame, &Registry<'_, A>) -> R) -> R {
        let packs = ln::Packs {
            rows: &self.packs,
            viewport: self.activities.library.nav_ui.pack_viewport,
        };
        let songs = ln::Songs {
            rows: &self.activities.library.rows,
            viewport: self.activities.library.nav_ui.song_viewport,
        };
        let r = self.activities.library.nav_ui.registry(
            &packs,
            &songs,
            &self.prefs,
            self.activities.library.cursor,
        );
        f(&mut self.activities.library.nav, &r)
    }
    fn focus_item(&mut self, id: NavId) {
        self.with_nav(|f, r| {
            f.apply(r, FocusTransition::Item(id));
        });
    }
    fn follow_focus(&mut self) {
        let Some(f) = self.activities.library.nav.active().cloned() else {
            return;
        };
        if f.group == ln::PACKS {
            self.choose_pack(f.slot.row);
        }
        if f.group == ln::SONGS {
            if f.slot.row != self.activities.library.cursor {
                self.select_row(f.slot.row, true);
            } else {
                self.activities.library.scroll_to = true;
            }
        }
    }
    fn choose_pack(&mut self, row: usize) {
        if row == ln::selected_pack(&self.packs, &self.prefs) {
            return;
        }
        if let Some((scope, _)) = ln::SCOPES.get(row) {
            self.scope(scope, String::new(), None);
        } else if let Some((root, pack)) = self
            .packs
            .get(row.saturating_sub(ln::SCOPES.len()))
            .cloned()
        {
            self.scope("", pack, Some(root));
        }
        self.rebuild();
    }
    fn slider_value(&self, a: &A) -> Option<(f32, f32)> {
        match a {
            A::Min => Some((
                self.activities.library.filter.min,
                self.activities.library.filter.max,
            )),
            A::Max => Some((
                self.activities.library.filter.max,
                self.activities.library.filter.min,
            )),
            A::Rate => Some((self.activities.library.filter.rate, 0.0)),
            A::Speed => Some((
                if self.prefs.gameplay.xmod {
                    self.prefs.gameplay.x_multiplier
                } else {
                    self.prefs.gameplay.speed
                },
                0.0,
            )),
            _ => None,
        }
    }
    fn set_slider(&mut self, a: &A, value: f32, restore: Option<f32>) {
        match a {
            A::Min => {
                self.activities.library.filter.min = value.clamp(0.0, 50.0);
                self.activities.library.filter.max = restore.unwrap_or(
                    self.activities
                        .library
                        .filter
                        .max
                        .max(self.activities.library.filter.min),
                );
                self.activities.library.dirty = true;
            }
            A::Max => {
                self.activities.library.filter.max = value.clamp(0.0, 50.0);
                self.activities.library.filter.min = restore.unwrap_or(
                    self.activities
                        .library
                        .filter
                        .min
                        .min(self.activities.library.filter.max),
                );
                self.activities.library.dirty = true;
            }
            A::Rate => {
                self.activities.library.filter.rate = if restore.is_some() {
                    value
                } else {
                    (value * 10.0).round() / 10.0
                }
                .clamp(0.7, 2.0);
                self.activities.library.dirty = true;
            }
            A::Speed => {
                if self.prefs.gameplay.xmod {
                    self.prefs.gameplay.x_multiplier = value.clamp(0.25, 10.0);
                } else {
                    self.prefs.gameplay.speed = value.clamp(150.0, 1200.0);
                }
            }
            _ => {}
        }
        self.rebuild();
    }
    fn begin_edit(&mut self, kind: EditKind, a: A) {
        if self.activities.library.nav_ui.edit.is_some() {
            self.finish_edit(true, false);
        }
        let draft = match &a {
            A::Search => Edit::Search,
            A::Sort => Edit::Sort {
                old: self.activities.library.filter.sort,
                draft: self.activities.library.filter.sort,
            },
            A::Offset => {
                let Some((idx, Ok(key))) = &self.activities.library.correction_key else {
                    return;
                };
                if Some(*idx) != self.activities.library.selected {
                    return;
                }
                let old = self.prefs.song_correction(key);
                Edit::Number {
                    key: key.clone(),
                    old,
                    draft: format!("{old:.1}"),
                    request: true,
                }
            }
            _ => {
                let Some((old, other)) = self.slider_value(&a) else {
                    return;
                };
                Edit::Slider {
                    action: a.clone(),
                    old,
                    other,
                }
            }
        };
        self.activities.library.nav.begin_edit(kind);
        self.focus_item(a.fixed());
        self.nav_router.reset();
        self.activities.library.nav_ui.edit = Some(draft);
        if a == A::Search {
            self.activities.library.search_request = true;
            self.activities.library.search_focus = true;
        }
        if a == A::Offset {
            self.activities.library.offset_focus = true;
        }
        self.activities.library.nav_ui.reveal = true;
    }
    fn adjust_edit(&mut self, d: i8) {
        if let Some(Edit::Sort { draft, .. }) = &mut self.activities.library.nav_ui.edit {
            *draft = ln::next_sort(*draft, d);
            return;
        }
        if let Some(Edit::Slider { action, .. }) = &self.activities.library.nav_ui.edit {
            let a = action.clone();
            if let Some((value, _)) = self.slider_value(&a) {
                let step = match a {
                    A::Rate => 0.1,
                    A::Speed if self.prefs.gameplay.xmod => 0.05,
                    A::Speed => 10.0,
                    _ => 0.5,
                };
                self.set_slider(&a, value + step * f32::from(d), None);
            }
        }
    }
    fn finish_edit(&mut self, commit: bool, explicit: bool) {
        let Some(edit) = self.activities.library.nav_ui.edit.take() else {
            return;
        };
        let search = matches!(&edit, Edit::Search);
        let mut transition = if !commit && explicit {
            FocusTransition::Restore
        } else {
            FocusTransition::Stay
        };
        match edit {
            Edit::Search => {
                self.activities.library.search_focus = false;
                self.activities.library.search_request = false;
                self.rebuild();
                if commit && explicit {
                    if self.activities.library.rows.is_empty() {
                        transition = FocusTransition::Item(A::Search.fixed());
                    } else {
                        self.select_row(0, true);
                        transition =
                            FocusTransition::Item(ln::song_id(&self.activities.library.rows[0]));
                    }
                }
            }
            Edit::Slider { action, old, other } => {
                if !commit {
                    self.set_slider(&action, old, Some(other));
                } else if action == A::Speed {
                    self.save_config();
                }
            }
            Edit::Sort { old, draft } => {
                self.activities.library.filter.sort = if commit { draft } else { old };
                self.activities.library.dirty = true;
                self.rebuild();
            }
            Edit::Number {
                key,
                old,
                draft,
                request,
            } => {
                let _ = request;
                self.activities.library.offset_focus = false;
                if commit {
                    match draft.trim().parse::<f64>().ok().filter(|n| n.is_finite()) {
                        Some(n) => {
                            self.prefs.set_song_correction(key, n);
                            self.save_state();
                        }
                        None => {
                            self.toasts.warning("Enter a valid offset value.");
                        }
                    }
                } else {
                    self.prefs.set_song_correction(key, old);
                }
            }
        }
        if let Some(id) = self.activities.library.nav_ui.native_focus.take() {
            self.activities.library.nav_ui.release_focus = Some(id);
        }
        self.ime_active = false;
        self.nav_router.reset();
        self.with_nav(|f, r| {
            if search
                && !commit
                && explicit
                && !f.edit_origin().is_some_and(|o| r.has_item(&o.item))
            {
                transition = FocusTransition::Item(A::Search.fixed());
            }
            f.finish_edit(r, transition);
        });
        self.activities.library.nav_ui.reveal = explicit;
        if explicit {
            self.follow_focus();
        }
    }
    fn current_pb(&self) -> bool {
        self.activities.library.selected.is_some_and(|i| {
            self.activities
                .library
                .pb_key
                .as_ref()
                .is_some_and(|(id, rate)| {
                    id == &self.charts[i].chart_id
                        && *rate
                            == crate::scores::rate_key(f64::from(
                                self.activities.library.filter.rate,
                            ))
                })
        })
    }
    fn activate(&mut self, a: A) -> ActionOutcome<Option<Destination>> {
        let mut focus = FocusTransition::Stay;
        let mut page = None;
        match a {
            A::Settings => page = Some(Destination::Settings),
            A::Scores => page = Some(Destination::Scores),
            A::Profile => page = Some(Destination::Profile),
            A::Refresh => self.start_refresh(true, false),
            A::Search => self.begin_edit(EditKind::Search, A::Search),
            A::Clear => {
                self.activities.library.filter.text.clear();
                self.activities.library.dirty = true;
            }
            A::Sort => self.begin_edit(EditKind::Popup, A::Sort),
            A::Limit => {
                self.activities.library.filter.limit = !self.activities.library.filter.limit;
                self.activities.library.dirty = true;
            }
            A::Random => {
                self.random();
                if let Some(r) = self
                    .activities
                    .library
                    .rows
                    .get(self.activities.library.cursor)
                {
                    focus = FocusTransition::Item(ln::song_id(r));
                }
            }
            A::Pack(row) => {
                self.choose_pack(row);
                if let Some(r) = self
                    .activities
                    .library
                    .rows
                    .get(self.activities.library.cursor)
                {
                    focus = FocusTransition::Item(ln::song_id(r));
                }
            }
            A::Song(row) => {
                if row != self.activities.library.cursor {
                    self.select_row(row, true);
                }
                if self.activities.library.selected.is_some() {
                    focus = if self
                        .activities
                        .library
                        .selected
                        .is_some_and(|i| Self::can_play(&self.charts[i]))
                    {
                        FocusTransition::Item(A::Play.fixed())
                    } else {
                        FocusTransition::Group(ln::DETAILS)
                    };
                }
            }
            A::Play => {
                if self
                    .activities
                    .library
                    .selected
                    .is_some_and(|i| Self::can_play(&self.charts[i]))
                {
                    self.launch = true;
                } else {
                    self.toasts.push("Song audio unavailable.");
                }
            }
            A::History => {
                if self.current_pb() && self.activities.library.pb_count > 0 {
                    if let Some(i) = self.activities.library.selected {
                        self.transition(Transition::Push(Destination::ChartHistory(
                            self.charts[i].chart_id.clone(),
                            f64::from(self.activities.library.filter.rate),
                        )));
                    }
                }
            }
            A::Replay => {
                if self.current_pb()
                    && self
                        .activities
                        .library
                        .selected
                        .is_some_and(|i| Self::can_play(&self.charts[i]))
                {
                    if let Some(row) = self.activities.library.pb_replays.first() {
                        self.replay_id = Some(row.id);
                        self.launch = true;
                    }
                }
            }
            A::Chart(id) => {
                // A refresh may replace/reorder chart indices between draw and key dispatch.
                let i = self
                    .activities
                    .library
                    .rows
                    .get(self.activities.library.cursor)
                    .and_then(|r| {
                        r.charts
                            .iter()
                            .copied()
                            .find(|&i| self.charts.get(i).is_some_and(|c| c.chart_id == id))
                    });
                if let Some(i) = i {
                    self.select_chart(i);
                }
            }
            A::Cmod => self.prefs.gameplay.xmod = false,
            A::Xmod => self.prefs.gameplay.xmod = true,
            A::ResetOffset => {
                if let Some((idx, Ok(key))) = &self.activities.library.correction_key {
                    if Some(*idx) == self.activities.library.selected {
                        self.prefs.set_song_correction(key.clone(), 0.0);
                        self.save_state();
                    }
                }
            }
            A::Autoplay => self.activities.library.autoplay = !self.activities.library.autoplay,
            A::Favorite => self.favorite(),
            A::Preview => {
                self.prefs.preview = !self.prefs.preview;
                self.save_config();
            }
            A::Min | A::Max | A::Rate | A::Speed => self.begin_edit(EditKind::Adjustment, a),
            A::Offset => self.begin_edit(EditKind::Number, A::Offset),
        }
        self.rebuild();
        ActionOutcome { page, focus }
    }
    fn dispatch(&mut self, a: A, keyboard: bool) {
        let result = self.activate(a);
        if let Some(destination) = result.page {
            self.transition(Transition::Push(destination));
            return;
        }
        if self.activities.current() != Kind::Library {
            return;
        }
        self.with_nav(|f, r| {
            f.apply(r, result.focus);
        });
        if keyboard {
            self.activities.library.nav.show();
            self.activities.library.nav_ui.reveal = true;
            self.follow_focus();
        }
    }
    fn key(&mut self, k: Scancode, mods: Mod, repeat: bool) -> bool {
        let page = self.activities.current();
        let stroke = nav_sdl::stroke(k, mods, repeat);
        let keymap = self.prefs.navigation.keymap();
        if self.help {
            if matches!(k, Scancode::Escape | Scancode::Return) && !repeat {
                self.help = false;
            }
            return true;
        }
        if page == Kind::Settings {
            let ime = self.ime_active;
            let (settings, nav) = self.activities.settings();
            if k == Scancode::Space && !settings.wants_text() {
                return true;
            }
            return settings.route(nav, &mut self.nav_router, keymap, stroke, ime);
        }
        if page == Kind::Calibration {
            if self.activities.calibration_running() || k == Scancode::Space {
                return true;
            }
            return match self
                .nav_router
                .route(keymap, InputMode::Normal, stroke, Instant::now())
            {
                Route::Command(NavCommand::Help) => {
                    self.help = true;
                    true
                }
                Route::Command(c) => {
                    self.activities.calibration().0.command(c);
                    true
                }
                Route::Consume => true,
                _ => false,
            };
        }
        if page == Kind::Profile {
            if k == Scancode::Space {
                return true;
            }
            return match self
                .nav_router
                .route(keymap, InputMode::Normal, stroke, Instant::now())
            {
                Route::Command(NavCommand::Help) => {
                    self.help = true;
                    true
                }
                Route::Command(c) => {
                    self.activities.profile().0.command(c);
                    true
                }
                Route::Consume => true,
                _ => false,
            };
        }
        if matches!(
            page,
            Kind::Scores | Kind::ChartHistory | Kind::RecordedResults
        ) {
            if page == Kind::Scores
                && self
                    .activities
                    .active_scores()
                    .is_some_and(|p| p.search_focus)
            {
                if !self.ime_active
                    && !stroke.mods.ctrl
                    && !stroke.mods.alt
                    && !stroke.mods.super_key
                {
                    if matches!(k, Scancode::Return | Scancode::Escape | Scancode::Tab) {
                        if !repeat && k != Scancode::Tab {
                            self.activities
                                .active_scores()
                                .expect("Scores active")
                                .search_finish = Some(k == Scancode::Return);
                        }
                        return true;
                    }
                }
                return false;
            }
            if k == Scancode::Space {
                return true;
            }
            return match self
                .nav_router
                .route(keymap, InputMode::Normal, stroke, Instant::now())
            {
                Route::Command(NavCommand::Help) => {
                    self.help = true;
                    true
                }
                Route::Command(cmd) => {
                    self.activities.history_nav().0.commands.push_back(cmd);
                    true
                }
                Route::Consume => true,
                _ => false,
            };
        }
        if self.activities.library.nav_ui.edit.is_some() {
            if self.ime_active
                && matches!(
                    self.activities.library.nav_ui.edit,
                    Some(Edit::Search | Edit::Number { .. })
                )
                && matches!(k, Scancode::Return | Scancode::Escape)
            {
                return false;
            }
            // Text/IME stays native; only explicit commit/cancel and Tab are owned here.
            if !stroke.mods.ctrl && !stroke.mods.alt && !stroke.mods.super_key {
                match k {
                    Scancode::Tab => return true,
                    Scancode::Return | Scancode::Escape => {
                        if !repeat {
                            self.finish_edit(k == Scancode::Return, true);
                        }
                        return true;
                    }
                    _ => {}
                }
            }
            if matches!(self.activities.library.nav_ui.edit, Some(Edit::Sort { .. })) {
                if stroke.mods.ctrl || stroke.mods.alt || stroke.mods.super_key {
                    return true;
                }
                match k {
                    Scancode::Up | Scancode::Left => self.adjust_edit(-1),
                    Scancode::Down | Scancode::Right => self.adjust_edit(1),
                    Scancode::K | Scancode::H if keymap.vim => self.adjust_edit(-1),
                    Scancode::J | Scancode::L if keymap.vim => self.adjust_edit(1),
                    _ => {}
                }
                return true;
            }
        }
        let mode = self.activities.library.nav.mode();
        if mode == InputMode::Normal && k == Scancode::Space {
            return true;
        }
        let route = self.nav_router.route(keymap, mode, stroke, Instant::now());
        match route {
            Route::Adjust(d) => {
                self.adjust_edit(d);
                return true;
            }
            Route::CommitEdit => {
                self.finish_edit(true, true);
                return true;
            }
            Route::CancelEdit => {
                self.finish_edit(false, true);
                return true;
            }
            Route::Consume => return true,
            Route::Command(cmd) => {
                if self
                    .activities
                    .library
                    .nav
                    .active()
                    .is_some_and(|f| f.group == ln::SONGS)
                    && matches!(cmd, NavCommand::Move(Direction::Left | Direction::Right))
                {
                    self.activities.library.nav.show();
                    self.move_chart(if cmd == NavCommand::Move(Direction::Left) {
                        -1
                    } else {
                        1
                    });
                    self.activities.library.scroll_to = true;
                    return true;
                }
                let intent = self.with_nav(|f, r| f.command(r, cmd));
                self.activities.library.nav_ui.reveal = true;
                match intent {
                    Intent::FocusChanged(_) => self.follow_focus(),
                    Intent::Activate(a) => self.dispatch(a, true),
                    Intent::BeginEdit(kind, a) => self.begin_edit(kind, a),
                    Intent::Search => self.begin_edit(EditKind::Search, A::Search),
                    Intent::Favorite => self.dispatch(A::Favorite, true),
                    Intent::Random => self.dispatch(A::Random, true),
                    Intent::RateStep(d) => self.set_slider(
                        &A::Rate,
                        self.activities.library.filter.rate + 0.1 * f32::from(d),
                        None,
                    ),
                    Intent::Help => self.help = true,
                    Intent::Back | Intent::None => {}
                }
                if self
                    .activities
                    .library
                    .nav
                    .active()
                    .is_some_and(|f| f.group == ln::SONGS)
                {
                    self.activities.library.scroll_to = true;
                }
                return true;
            }
            _ => {}
        }
        false
    }
    fn top(&mut self, root: &mut egui::Ui, t: &Theme) {
        use super::qds::header;
        header::bar(root, t, "library-top", |ui| {
            match self.activities.current() {
                Kind::Library => {
                    header::brand(ui, t);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.activities.library.nav_ui.start_row(ln::TOOLBAR);
                        // Library's RTL registration prepends each target.
                        button!(
                            self,
                            ui,
                            t,
                            ln::TOOLBAR,
                            A::Settings,
                            qw::icon_button(ui, t, Icon::Settings, "Settings", true)
                        );
                        button!(
                            self,
                            ui,
                            t,
                            ln::TOOLBAR,
                            A::Profile,
                            qw::icon_button(ui, t, Icon::Profile, "Profile", true)
                        );
                        button!(
                            self,
                            ui,
                            t,
                            ln::TOOLBAR,
                            A::Scores,
                            qw::icon_button(ui, t, Icon::Scores, "Scores", true)
                        );
                        button!(
                            self,
                            ui,
                            t,
                            ln::TOOLBAR,
                            A::Refresh,
                            qw::icon_button(
                                ui,
                                t,
                                Icon::Refresh,
                                "Refresh library",
                                self.refresh.is_none()
                            )
                        );
                    });
                }
                Kind::Profile => {
                    let (p, nav) = self.activities.profile();
                    p.header(ui, t, nav);
                }
                Kind::Scores => {
                    let (menu, nav) = self.activities.history_nav();
                    menu.row(nm::TOOLBAR);
                    let response = header::back(ui, t, true, false);
                    menu.track(
                        nav,
                        ui,
                        t,
                        nm::TOOLBAR,
                        NavId::fixed("history.back"),
                        TargetKind::Button,
                        HA::Back,
                        &response,
                        false,
                    );
                    header::title(ui, t, "Scores");
                    let (settings, reload) = ui
                        .with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            (
                                qw::icon_button(ui, t, Icon::Settings, "Settings", true),
                                qw::icon_button(ui, t, Icon::Refresh, "Reload scores", true),
                            )
                        })
                        .inner;
                    // Append in visual order, irrespective of RTL paint order.
                    for (id, a, response) in [
                        ("scores.reload", HA::Reload, reload),
                        ("history.settings", HA::Settings, settings),
                    ] {
                        menu.track(
                            nav,
                            ui,
                            t,
                            nm::TOOLBAR,
                            NavId::fixed(id),
                            TargetKind::Button,
                            a,
                            &response,
                            false,
                        );
                    }
                }
                Kind::ChartHistory | Kind::RecordedResults => {
                    let kind = self.activities.current();
                    let (menu, nav) = self.activities.history_nav();
                    let response = header::back(ui, t, true, false);
                    menu.track(
                        nav,
                        ui,
                        t,
                        nm::TOOLBAR,
                        NavId::fixed("history.back"),
                        TargetKind::Button,
                        HA::Back,
                        &response,
                        false,
                    );
                    header::title(
                        ui,
                        t,
                        if kind == Kind::ChartHistory {
                            "Chart History"
                        } else {
                            "Results"
                        },
                    );
                }
                Kind::Settings => {
                    let r = header::back(ui, t, true, false);
                    let (settings, nav) = self.activities.settings();
                    if settings.button(
                        nav,
                        ui,
                        t,
                        nm::TOOLBAR,
                        super::settings_nav::id("settings-back"),
                        r,
                    ) {
                        settings.back = true;
                    }
                    header::title(ui, t, "Settings");
                }
                Kind::Gameplay => unreachable!("browse header during session"),
                Kind::Calibration => {
                    let r = header::back(ui, t, true, false);
                    header::title(ui, t, "Calibration");
                    let (p, nav) = self.activities.calibration();
                    if p.toolbar(nav, ui, t, &r) {
                        self.transition(Transition::Pop);
                    }
                }
            }
        });
        if self.activities.current() != Kind::Library {
            return;
        }
        egui::Panel::top("library-filters")
            .frame(
                egui::Frame::NONE
                    .fill(t.background)
                    .inner_margin(egui::Margin::symmetric(header::INSET, 8)),
            )
            .show_inside(root, |ui| {
                let mut sort_anchor = None;
                self.activities.library.nav_ui.start_row(ln::FILTERS);
                ui.horizontal_wrapped(|ui| {
                    qw::glyph(ui, t, Icon::Search);
                    let search_width = ui.available_width().mul_add(0.54, 0.0).max(130.0);
                    let edit = track!(
                        self,
                        ui,
                        t,
                        ln::FILTERS,
                        A::Search,
                        TargetKind::Search,
                        qw::toolbar_text_edit(
                            ui,
                            search_width,
                            egui::TextEdit::singleline(&mut self.activities.library.filter.text)
                                .hint_text("Search songs, artists, packs, charters  /")
                        )
                    );
                    let requested = self.activities.library.search_request;
                    if requested {
                        edit.request_focus();
                        self.activities.library.search_request = false;
                    }
                    if edit.changed() {
                        self.activities.library.dirty = true;
                    }
                    self.activities.library.search_focus = requested || edit.has_focus();
                    if self.activities.library.search_focus {
                        if !matches!(self.activities.library.nav_ui.edit, Some(Edit::Search)) {
                            self.begin_edit(EditKind::Search, A::Search);
                            self.activities.library.search_request = false;
                            self.activities.library.nav.hide();
                        }
                        self.activities.library.nav_ui.native_focus = Some(edit.id);
                    } else if matches!(self.activities.library.nav_ui.edit, Some(Edit::Search)) {
                        self.finish_edit(true, false);
                    }
                    button!(
                        self,
                        ui,
                        t,
                        ln::FILTERS,
                        A::Clear,
                        qw::icon_button(ui, t, Icon::Close, "Clear search", true)
                    );
                    let sort = match &self.activities.library.nav_ui.edit {
                        Some(Edit::Sort { draft, .. }) => *draft,
                        _ => self.activities.library.filter.sort,
                    };
                    let response = track!(
                        self,
                        ui,
                        t,
                        ln::FILTERS,
                        A::Sort,
                        TargetKind::Popup,
                        qw::toolbar_button(
                            ui,
                            t,
                            Icon::ChevronDown,
                            &format!("{sort:?}"),
                            "Sort search results",
                            true
                        )
                    );
                    sort_anchor = Some(response.rect);
                    if response.clicked() {
                        if matches!(self.activities.library.nav_ui.edit, Some(Edit::Sort { .. })) {
                            self.finish_edit(true, false);
                        } else {
                            self.activities.library.nav_actions.push(A::Sort);
                        }
                    }
                });
                if let (Some(Edit::Sort { draft, .. }), Some(anchor)) =
                    (&self.activities.library.nav_ui.edit, sort_anchor)
                {
                    let draft = *draft;
                    let mut choose = None;
                    let popup = egui::Area::new(egui::Id::new("library-sort-menu"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(anchor.left_bottom())
                        .show(ui.ctx(), |ui| {
                            egui::Frame::popup(ui.style()).show(ui, |ui| {
                                ui.set_min_width(anchor.width());
                                for sort in [Sort::Relevance, Sort::Title, Sort::Msd, Sort::Recent]
                                {
                                    if ui
                                        .selectable_label(draft == sort, format!("{sort:?}"))
                                        .clicked()
                                    {
                                        choose = Some(sort);
                                    }
                                }
                            });
                        });
                    if let Some(sort) = choose {
                        if let Some(Edit::Sort { draft, .. }) =
                            &mut self.activities.library.nav_ui.edit
                        {
                            *draft = sort;
                        }
                        self.finish_edit(true, false);
                    } else if ui.input(|i| {
                        i.pointer.any_click()
                            && i.pointer.interact_pos().is_some_and(|p| {
                                !anchor.contains(p) && !popup.response.rect.contains(p)
                            })
                    }) {
                        self.finish_edit(false, false);
                    }
                }
                let old = self.activities.library.filter.clone();
                self.activities.library.nav_ui.start_row(ln::FILTERS);
                ui.horizontal_wrapped(|ui| {
                    track!(
                        self,
                        ui,
                        t,
                        ln::FILTERS,
                        A::Limit,
                        TargetKind::Toggle,
                        ui.checkbox(&mut self.activities.library.filter.limit, "MSD range")
                    );
                    track!(
                        self,
                        ui,
                        t,
                        ln::FILTERS,
                        A::Min,
                        TargetKind::Slider,
                        crate::ui::qds::controls::slider(
                            ui,
                            t,
                            self.activities.library.filter.limit,
                            &mut self.activities.library.filter.min,
                            0.0..=50.0,
                            0.5,
                            100.0
                        )
                    );
                    ui.small(format!("{:.1}", self.activities.library.filter.min));
                    ui.label("–");
                    track!(
                        self,
                        ui,
                        t,
                        ln::FILTERS,
                        A::Max,
                        TargetKind::Slider,
                        crate::ui::qds::controls::slider(
                            ui,
                            t,
                            self.activities.library.filter.limit,
                            &mut self.activities.library.filter.max,
                            0.0..=50.0,
                            0.5,
                            100.0
                        )
                    );
                    ui.small(format!("{:.1}", self.activities.library.filter.max));
                    ui.label("Rate");
                    track!(
                        self,
                        ui,
                        t,
                        ln::FILTERS,
                        A::Rate,
                        TargetKind::Slider,
                        crate::ui::qds::controls::slider(
                            ui,
                            t,
                            true,
                            &mut self.activities.library.filter.rate,
                            0.7..=2.0,
                            0.1,
                            100.0
                        )
                    );
                    ui.small(format!("{:.1}x", self.activities.library.filter.rate));
                    button!(
                        self,
                        ui,
                        t,
                        ln::FILTERS,
                        A::Random,
                        qw::icon_button(ui, t, Icon::Random, "Random song (r)", true)
                    );
                });
                if self.activities.library.filter != old {
                    if self.activities.library.filter.min > self.activities.library.filter.max {
                        if self.activities.library.filter.min != old.min {
                            self.activities.library.filter.max = self.activities.library.filter.min;
                        } else {
                            self.activities.library.filter.min = self.activities.library.filter.max;
                        }
                    }
                    self.activities.library.dirty = true;
                }
            });
    }
    fn settings(&mut self, root: &mut egui::Ui, t: &Theme) {
        use super::settings::{self, Category};
        let mut calibrate = false;
        let mut save = false;
        let mut feedback = None;
        let mut themes_reloaded = false;
        let (nav_state, nav) = self.activities.settings();
        let category = nav_state.category();
        settings::sidebar(root, t, nav_state, nav);
        let old = self.prefs.gameplay.clone();
        settings::content(root, t, category, |ui| match category {
            Category::Appearance => {
                let (nav_state, nav) = self.activities.settings();
                let (chosen, reload) = settings::appearance::draw(
                    ui,
                    t,
                    &self.themes,
                    self.theme_idx,
                    &self.theme_dir,
                    nav_state,
                    nav,
                );
                if let Some(i) = chosen {
                    self.theme_idx = i;
                    self.theme_dirty = true;
                    if self.prefs.theme != self.themes[i].id {
                        self.prefs.theme = self.themes[i].id.clone();
                        save = true;
                    }
                }
                if reload {
                    let (themes, errors) = theme::registry(&self.theme_dir);
                    self.themes = themes;
                    self.theme_idx = self
                        .themes
                        .iter()
                        .position(|t| t.id == self.prefs.theme)
                        .unwrap_or(0);
                    self.theme_dirty = true;
                    if errors.is_empty() {
                        themes_reloaded = true;
                    } else {
                        self.toasts
                            .warn_detail("Some themes could not be loaded.", &errors.join("; "));
                    }
                }
            }
            Category::Library => {
                let (nav_state, nav) = self.activities.settings();
                let outcome = settings::library::draw(
                    ui,
                    t,
                    &mut self.roots,
                    &mut self.root_input,
                    &mut self.prefs.preview,
                    self.refresh.is_none(),
                    nav_state,
                    nav,
                );
                save |= outcome.preview_changed;
                if outcome.invalid_path {
                    self.toasts.warning("Invalid or duplicate Songs directory.");
                }
                if outcome.refresh {
                    self.start_refresh(true, true);
                }
            }
            Category::NoteField => {
                let (nav_state, nav) = self.activities.settings();
                settings::notefield::draw(ui, t, &mut self.prefs.gameplay, nav_state, nav)
            }
            Category::HitFeedback => {
                let (nav_state, nav) = self.activities.settings();
                settings::feedback::draw(ui, t, &mut self.prefs.gameplay, nav_state, nav)
            }
            Category::Controls => {
                let (nav_state, nav) = self.activities.settings();
                settings::controls::draw(
                    ui,
                    t,
                    &mut self.prefs.gameplay,
                    &mut self.key_draft,
                    &mut feedback,
                    nav_state,
                    nav,
                )
            }
            Category::AudioDisplay => {
                let (nav_state, nav) = self.activities.settings();
                settings::audio_display::draw(ui, t, &mut self.prefs.gameplay, nav_state, nav)
            }
            Category::Timing => {
                let (nav_state, nav) = self.activities.settings();
                calibrate = settings::timing::draw(ui, t, &mut self.prefs.gameplay, nav_state, nav);
            }
            Category::Navigation => {
                let old = self.prefs.navigation;
                let (nav_state, nav) = self.activities.settings();
                settings::navigation::draw(ui, t, &mut self.prefs.navigation, nav_state, nav);
                if old.vim != self.prefs.navigation.vim {
                    self.nav_router.reset();
                }
                save |= old != self.prefs.navigation;
            }
        });
        save |= self.prefs.gameplay != old;
        use super::settings::controls::Feedback;
        match feedback {
            Some(Feedback::Keys) => {
                if self.save_config() {
                    self.toasts.success("Lane keys updated.");
                }
            }
            Some(Feedback::Reset) => {
                if self.save_config() {
                    self.toasts.success("Gameplay defaults restored.");
                }
            }
            Some(Feedback::Invalid(e)) => {
                let msg = if e.starts_with("Reserved control:") {
                    "This key is reserved."
                } else if e == "Each lane needs a different key" {
                    "Each lane needs a different key."
                } else {
                    "Invalid key name."
                };
                self.toasts.warn_detail(msg, &e);
                if save {
                    self.save_config();
                }
            }
            None => {
                let saved = !save || self.save_config();
                if themes_reloaded && saved {
                    self.toasts.success("Themes reloaded.");
                }
            }
        }
        let (nav_state, nav) = self.activities.settings();
        nav_state.finish(root.ctx(), nav, self.prefs.navigation);
        if nav_state.back {
            self.transition(Transition::Pop);
        } else if calibrate {
            self.transition(Transition::Push(Destination::Calibration));
        }
    }
    fn draw(&mut self, ctx: &egui::Context) {
        if !self.fonts_installed {
            theme::install_fonts(ctx);
            self.fonts_installed = true;
        }
        self.preview.upload(ctx);
        if self.theme_dirty {
            theme::apply(ctx, self.theme());
            self.theme_dirty = false;
        }
        // egui-sdl3 supplies a Context rather than a root Ui. Build one shared
        // background Ui for all panels, after applying the current theme.
        let mut root_ui = egui::Ui::new(
            ctx.clone(),
            egui::Id::new("quatrill-library-root"),
            egui::UiBuilder::new()
                .layer_id(egui::LayerId::background())
                .max_rect(ctx.content_rect()),
        );
        let root = &mut root_ui;
        let t = self.theme().clone();
        if let Some(id) = self.activities.library.nav_ui.release_focus.take() {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        if self.activities.current() == Kind::Library {
            self.activities.library.nav_ui.begin_draw();
        }
        if self.activities.current() == Kind::Settings {
            let (p, _) = self.activities.settings();
            p.release_native_focus(ctx);
            p.begin();
        }
        if self.activities.current() == Kind::Calibration {
            let (p, nav) = self.activities.calibration();
            p.begin_nav(nav);
        }
        if self.activities.current() == Kind::Profile {
            self.activities.profile().0.begin();
        }
        if let Some(menu) = self.activities.active_history_menu() {
            menu.begin();
        }
        self.top(root, &t);
        if self.activities.current() == Kind::Profile {
            super::qds::bottom_line::bar(
                root,
                &t,
                "profile-bottom-line",
                super::navigation::preferences::status(
                    self.activities.nav(),
                    self.prefs.navigation,
                ),
                None,
            );
            let (p, nav) = self.activities.profile();
            match p.draw(
                root,
                &t,
                self.scores.as_ref(),
                &self.charts,
                nav,
                self.rating_worker.running(),
                self.rating_worker.analytics_running(),
                &mut self.toasts,
            ) {
                Some(super::profile::Outcome::Back) => self.transition(Transition::Pop),
                Some(super::profile::Outcome::Recorded(id)) => {
                    self.transition(Transition::Push(Destination::RecordedResults(id)))
                }
                Some(super::profile::Outcome::Reload) => self.rating_worker.request_user(),
                None => {}
            }
            return;
        }
        if self.activities.current() == Kind::Calibration {
            if !self.activities.calibration_running() {
                super::qds::bottom_line::bar(
                    root,
                    &t,
                    "calibration-bottom-line",
                    super::navigation::preferences::status(
                        self.activities.nav(),
                        self.prefs.navigation,
                    ),
                    None,
                );
            }
            let (p, nav) = self.activities.calibration();
            match p.draw(root, &t, &self.prefs.gameplay, nav) {
                super::calibration::Outcome::Apply(mode, offset) => {
                    self.prefs.gameplay.apply_calibration(mode, offset);
                    if self.save_config() {
                        self.toasts.success(match mode {
                            crate::calibration::Mode::Audio => "Audio calibration applied.",
                            crate::calibration::Mode::Visual => "Visual calibration applied.",
                        });
                    }
                }
                super::calibration::Outcome::Back => self.transition(Transition::Pop),
                super::calibration::Outcome::None => {}
            }
            return;
        }
        if matches!(
            self.activities.current(),
            Kind::Scores | Kind::ChartHistory | Kind::RecordedResults
        ) {
            super::qds::bottom_line::bar(
                root,
                &t,
                "history-bottom-line",
                super::navigation::preferences::status(
                    self.activities.nav(),
                    self.prefs.navigation,
                ),
                None,
            );
            let action = match self.activities.active_parts() {
                Some((Activity::Scores(p), nav)) => p.model.draw(
                    root,
                    &t,
                    self.scores.as_ref(),
                    &self.available,
                    &mut p.menu,
                    nav,
                    &mut self.toasts,
                ),
                Some((Activity::ChartHistory(p), nav)) => {
                    p.model.draw(root, &t, &self.available, &mut p.menu, nav)
                }
                Some((Activity::RecordedResults(p), nav)) => {
                    let menu = &mut p.menu;
                    let p = &mut p.model;
                    if let Some(art) = p.art.as_mut() {
                        art.poll(ctx);
                    }
                    let r = &p.score.record;
                    let entry = self.charts.iter().find(|c| c.chart_id == r.chart_id);
                    let can_play =
                        self.available.contains(&r.chart_id) && (0.5..=2.0).contains(&r.rate);
                    super::results::draw_recorded(
                        root,
                        &t,
                        &p.score,
                        entry,
                        p.art.as_ref(),
                        &p.history,
                        can_play,
                        super::scores::playable(r, &self.available),
                        menu,
                        nav,
                    )
                }
                _ => None,
            };
            if let Some(a) = action {
                self.score_action(a);
            }
            return;
        }
        self.rebuild();
        let nav =
            super::navigation::preferences::status(self.activities.nav(), self.prefs.navigation);
        if self.activities.current() == Kind::Settings {
            let library =
                self.activities.settings().0.category() == super::settings::Category::Library;
            let context = (library && !self.status.is_empty()).then_some(self.status.as_str());
            super::qds::bottom_line::bar(root, &t, "settings-bottom-line", nav, context);
            self.settings(root, &t);
            return;
        }
        let counts = model::visible_counts(&self.activities.library.rows);
        let context = if !self.status.is_empty() {
            self.status.clone()
        } else {
            format!("{} songs · {} charts", counts.0, counts.1)
        };
        super::qds::bottom_line::bar(root, &t, "library-bottom-line", nav, Some(&context));
        // Two native egui splitters; the center fills the remaining space.
        let w = root.available_rect_before_wrap().width();
        let widths = model::panel_widths(
            w,
            self.prefs.pack_panel_width,
            self.prefs.detail_panel_width,
        );
        let pack_panel = egui::Panel::left("collections")
            .resizable(true)
            .show_separator_line(true)
            .default_size(widths.pack)
            .size_range(widths.pack_min..=widths.pack_max)
            .frame(
                egui::Frame::NONE
                    .fill(t.background)
                    .inner_margin(egui::Margin::same(16)),
            )
            .show_inside(root, |ui| {
                ui.set_min_width(ui.available_width());
                crate::ui::qds::layout::section(ui, &t, "COLLECTION");
                ui.add_space(6.0);
                let selected_pack = ln::selected_pack(&self.packs, &self.prefs);
                for (row, (_, label)) in ln::SCOPES.into_iter().enumerate() {
                    let response = ui.selectable_label(
                        self.prefs.pack.is_empty() && selected_pack == row,
                        label,
                    );
                    self.activities.library.nav_ui.row(
                        &mut self.activities.library.nav,
                        ui,
                        &t,
                        &ln::pack_id(&self.packs, row).unwrap(),
                        &response,
                    );
                    if response.clicked() {
                        self.choose_pack(row);
                    }
                }
                ui.add_space(16.0);
                ui.separator();
                crate::ui::qds::layout::section(ui, &t, "PACKS");
                let mut chosen = None;
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("pack-scroll")
                    .auto_shrink([false, false]);
                let stride = 32.0 + ui.spacing().item_spacing.y;
                self.activities.library.nav_ui.pack_viewport =
                    (ui.available_height().max(0.0) / stride).floor().max(1.0) as usize;
                if self.activities.library.nav_ui.reveal {
                    if let Some(f) = self.activities.library.nav.active() {
                        if f.group == ln::PACKS && f.slot.row >= ln::SCOPES.len() {
                            if let Some(target) = list_scroll_target(
                                self.activities.library.nav_ui.pack_scroll,
                                f.slot.row - ln::SCOPES.len(),
                                self.packs.len(),
                                32.0,
                                ui.spacing().item_spacing.y,
                                ui.available_height().max(1.0),
                            ) {
                                scroll = scroll.vertical_scroll_offset(target);
                            }
                        }
                    }
                }
                let output = scroll.show_rows(ui, 32.0, self.packs.len(), |ui, range| {
                    for i in range {
                        let (root, pack) = &self.packs[i];
                        let selected =
                            self.prefs.pack == *pack && self.prefs.root.as_ref() == Some(root);
                        let response = ui
                            .add_sized(
                                [ui.available_width(), 32.0],
                                egui::Button::new(pack).selected(selected).truncate(),
                            )
                            .on_hover_text(format!("{} / {}", root.display(), pack));
                        self.activities.library.nav_ui.row(
                            &mut self.activities.library.nav,
                            ui,
                            &t,
                            &ln::pack_id(&self.packs, i + ln::SCOPES.len()).unwrap(),
                            &response,
                        );
                        if response.clicked() {
                            chosen = Some(i + ln::SCOPES.len());
                        }
                    }
                });
                self.activities.library.nav_ui.pack_scroll = Some(output.state.offset.y);
                if let Some(row) = chosen {
                    self.choose_pack(row);
                }
            });
        self.rebuild();
        self.preview.select(
            self.activities.library.selected.map(|i| &self.charts[i]),
            self.prefs.preview,
        );
        let detail_max = (root.available_rect_before_wrap().width() - widths.center_min).max(0.0);
        let detail_min = widths.detail_min.min(detail_max);
        self.activities.library.offset_focus = false;
        let detail_panel=egui::Panel::right("chart-details").resizable(true).show_separator_line(true)
            .default_size(widths.detail.clamp(detail_min,detail_max)).size_range(detail_min..=detail_max)
            .frame(egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(18))).show_inside(root,|ui|{
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::vertical().id_salt("detail-scroll").auto_shrink([false,false]).show(ui,|ui|{
            let Some(i)=self.activities.library.selected else{ui.heading("Select a song");ui.label("No matching charts.");return;};let c=&self.charts[i];
            // Artwork fills the available column width at its own aspect ratio.
            // No reserved box or placeholder when the song has no artwork.
            if let Some(tex)=&self.preview.texture{
                super::preview::show_artwork(ui,tex);
                ui.add_space(8.0);
            }
            ui.label(RichText::new(model::title(c)).size(23.0).strong());
            ui.label(RichText::new(&c.artist).color(t.muted));
            ui.small(&c.pack);
            ui.small(format!("Charter: {}",if c.credit.is_empty(){&c.description}else{&c.credit}));
            ui.add_space(8.0);
            let can_play=c.root_available&&c.music.as_ref().is_some_and(|p|p.is_file());
            self.activities.library.nav_ui.start_row(ln::DETAILS);
            let play_size=Vec2::new(ui.available_width().max(1.0),42.0);
            button!(self,ui,&t,ln::DETAILS,A::Play,qw::primary_button(ui,&t,Icon::Play,"Play",can_play,play_size));
            let key=(c.chart_id.clone(),crate::scores::rate_key(f64::from(self.activities.library.filter.rate)));
            if self.activities.library.pb_key.as_ref()!=Some(&key){
                self.activities.library.pb_label=match &self.scores{Some(db)=>match db.best(&key.0,f64::from(self.activities.library.filter.rate)){Ok(Some(b))=>format!("Personal best · {} · {:.2}% · {} combo",b.grade,b.accuracy,b.combo),Ok(None)=>"Personal best —".into(),Err(e)=>{eprintln!("{} {e}",terminal::stderr().paint(TermStyle::Warning,"Personal best:"));"Personal best —".into()}},None=>"Personal best unavailable".into()};self.activities.library.pb_replays=self.scores.as_ref().and_then(|db|db.top_five(&key.0,f64::from(self.activities.library.filter.rate)).ok()).unwrap_or_default();self.activities.library.pb_count=self.scores.as_ref().and_then(|db|db.chart_count(&key.0).ok()).unwrap_or(0);self.activities.library.pb_key=Some(key);
            }
            ui.label(RichText::new(&self.activities.library.pb_label).size(12.0).color(t.muted));
            self.activities.library.nav_ui.start_row(ln::DETAILS);
            ui.horizontal_wrapped(|ui|{
                button!(self,ui,&t,ln::DETAILS,A::History,qw::action_button(ui,&t,Icon::History,&format!("View history ({})",self.activities.library.pb_count),self.activities.library.pb_count>0));
                button!(self,ui,&t,ln::DETAILS,A::Replay,qw::action_button(ui,&t,Icon::Play,"Replay PB",can_play&&!self.activities.library.pb_replays.is_empty()));
            });
            if !c.root_available{ui.colored_label(t.warning,"Songs root unavailable");}
            if c.root_available&&!can_play{ui.colored_label(t.warning,"Song audio unavailable");}
            ui.add_space(10.0);
            // Responsive equal-width statistics. Chart extent follows playback rate;
            // BPM remains the original simfile BPM, as in R02.
            let bpm=match(c.bpm_min,c.bpm_max){
                (Some(a),Some(b)) if (a-b).abs()>0.01=>format!("{a:.0}–{b:.0}"),
                (Some(a),_)=>format!("{a:.0}"),_=>"—".into()};
            let stats=[
                ("MSD",model::rating(c,self.activities.library.filter.rate).map(|x|format!("{x:.2}")).unwrap_or_else(||"—".into()),"Overall MinaCalc rating at selected rate"),
                ("NOTES",c.note_count.to_string(),"Compiled chart note count"),
                ("DURATION",model::duration_label(c.duration_us,self.activities.library.filter.rate),"Chart extent at selected rate (last note or hold end; not audio file length)"),
                ("BPM",bpm,"Original simfile BPM or BPM range (1.0x)"),
            ];
            let available=ui.available_width().max(1.0);
            let gap=ui.spacing().item_spacing.x;
            let columns=model::stat_columns(available,gap);
            let cell=(available-gap*(columns-1) as f32)/columns as f32;
            for row in stats.chunks(columns){
                ui.horizontal(|ui|{for (label,value,help) in row{crate::ui::qds::metric::fixed(ui,&t,cell,label,value,help,crate::ui::qds::metric::FixedStyle::Library{value_size:if *label=="MSD"{26.0}else{22.0}});}});
            }
            ui.add_space(4.0);ui.separator();
            crate::ui::qds::layout::section(ui,&t,"DIFFICULTY");
            // Keep each chart identity (including multiple charts with the same difficulty).
            // h/l uses the same MSD-sorted order as these row-major tiles.
            let mut choose=None;
            if let Some(row)=self.activities.library.rows.get(self.activities.library.cursor){
                // Measure again at the difficulty section, leaving a device
                // pixel of slack and rounding widths down instead of overflowing
                // the scroll viewport at fractional split positions.
                let scale=ui.ctx().pixels_per_point();
                let available=(ui.available_width()-1.0/scale).max(1.0);
                let columns=model::detail_columns(available,gap,112.0,4);
                let cell=(((available-gap*(columns-1) as f32)/columns as f32)*scale).floor()/scale;
                let cell=cell.max(1.0/scale);
                for group in row.charts.chunks(columns){
                    self.activities.library.nav_ui.start_row(ln::DETAILS);
                    ui.horizontal(|ui|{for &idx in group{
                        let c=&self.charts[idx];
                        let label=format!("{} / Lv. {}",c.difficulty,c.meter);
                        let rating=model::rating(c,self.activities.library.filter.rate).map(|v|format!("{v:.2}")).unwrap_or_else(||"—".into());
                        let help=format!("{} / {}",c.description,c.credit);
                        let response=crate::ui::qds::controls::difficulty_tile(ui,&t,cell,idx==i,&label,&rating,&help);
                        self.activities.library.nav_ui.track(&mut self.activities.library.nav,ui,&t,ln::DETAILS,ln::chart_id(&c.chart_id),A::Chart(c.chart_id.clone()),TargetKind::Select,&response);
                        if response.clicked(){choose=Some(idx);}
                    }});
                }
            }
            if let Some(idx)=choose{self.select_chart(idx);ui.ctx().request_repaint();}
            // Use the new selection for secondary actions even during the click frame.
            // The header refreshes on repaint; launch is revalidated in run().
            let c=&self.charts[self.activities.library.selected.unwrap_or(i)];
            let favorite=self.prefs.favorites.contains(&c.chart_id);
            ui.add_space(10.0);self.activities.library.nav_ui.start_row(ln::DETAILS);ui.horizontal(|ui|{
                track!(self,ui,&t,ln::DETAILS,A::Cmod,TargetKind::Select,ui.selectable_value(&mut self.prefs.gameplay.xmod,false,"C-Mod"));
                track!(self,ui,&t,ln::DETAILS,A::Xmod,TargetKind::Select,ui.selectable_value(&mut self.prefs.gameplay.xmod,true,"X-Mod"));
            });let width=ui.available_width().max(40.0);
            self.activities.library.nav_ui.start_row(ln::DETAILS);
            if self.prefs.gameplay.xmod{ui.label(format!("X-Mod {:.2}x",self.prefs.gameplay.x_multiplier));track!(self,ui,&t,ln::DETAILS,A::Speed,TargetKind::Slider,crate::ui::qds::controls::slider(ui,&t,true,&mut self.prefs.gameplay.x_multiplier,0.25..=10.0,0.05,width));}
            else{ui.label(format!("C-Mod {:.0}",self.prefs.gameplay.speed));track!(self,ui,&t,ln::DETAILS,A::Speed,TargetKind::Slider,crate::ui::qds::controls::slider(ui,&t,true,&mut self.prefs.gameplay.speed,150.0..=1200.0,10.0,width));}
            ui.add_space(6.0);
            let selected=self.activities.library.selected.unwrap_or(i);
            if self.activities.library.correction_key.as_ref().is_none_or(|(index,_)|*index!=selected){
                self.activities.library.correction_key=Some((selected,quatrill_content::Simfile::open(&c.simfile).and_then(|f|f.song_offset_key(c.chart_index))));
            }
            self.activities.library.nav_ui.start_row(ln::DETAILS);
            if let Some((_,Ok(key)))=&self.activities.library.correction_key{
                let key=key.clone();let mut value=self.prefs.song_correction(&key);let previous=value;
                let editing=matches!(&self.activities.library.nav_ui.edit,Some(Edit::Number{key:k,..}) if k==&key);
                let help="Source-audio ms; shared by charts with the same audio and timing.";
                let wide=ui.available_width()>=300.0;
                if !wide{ui.label("Song Offset").on_hover_text(help);}
                let mut mouse_edit=false;
                ui.push_id(&key,|ui|ui.horizontal_wrapped(|ui|{
                    if wide{ui.allocate_ui_with_layout(egui::vec2(120.0,0.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{ui.label("Song Offset").on_hover_text(help);});}
                    let size=[100.0,ui.spacing().interact_size.y];
                    let response=if editing{
                        let Some(Edit::Number{draft,request,..})=&mut self.activities.library.nav_ui.edit else{unreachable!()};
                        let response=ui.add_sized(size,egui::TextEdit::singleline(draft)).on_hover_text(help);
                        let requested=*request;if requested{response.request_focus();*request=false;}self.activities.library.nav_ui.native_focus=Some(response.id);self.activities.library.offset_focus=requested||response.has_focus();response
                    }else{
                        let response=ui.add_sized(size,egui::DragValue::new(&mut value).range(-500.0..=500.0).speed(0.1).fixed_decimals(1).suffix(" ms")).on_hover_text(help);
                        self.activities.library.offset_focus=response.has_focus();if response.clicked()||self.activities.library.offset_focus&&!response.dragged(){mouse_edit=true;self.activities.library.nav_ui.release_focus=Some(response.id);}response
                    };
                    self.activities.library.nav_ui.track(&mut self.activities.library.nav,ui,&t,ln::DETAILS,A::Offset.fixed(),A::Offset,TargetKind::Number,&response);
                    button!(self,ui,&t,ln::DETAILS,A::ResetOffset,qw::action_button(ui,&t,Icon::Retry,"Reset",true));
                }));
                if !editing&&value!=previous{self.prefs.set_song_correction(key,value);self.save_state();}
                if mouse_edit{self.begin_edit(EditKind::Number,A::Offset);self.activities.library.nav.hide();ui.ctx().request_repaint();}
            }else{ui.small("Song Offset unavailable");}
            self.activities.library.nav_ui.start_row(ln::DETAILS);
            track!(self,ui,&t,ln::DETAILS,A::Autoplay,TargetKind::Toggle,ui.checkbox(&mut self.activities.library.autoplay,"Autoplay (unranked)"));
            self.activities.library.nav_ui.start_row(ln::DETAILS);
            ui.horizontal(|ui|{
                button!(self,ui,&t,ln::DETAILS,A::Favorite,qw::toggle_button(ui,&t,if favorite{Icon::StarFilled}else{Icon::Star},if favorite{"Remove from favorites"}else{"Add to favorites"},favorite,true));
                let preview=self.prefs.preview;
                let r=track!(self,ui,&t,ln::DETAILS,A::Preview,TargetKind::Toggle,qw::toggle_button(ui,&t,if preview{Icon::Volume}else{Icon::Muted},if preview{"Disable song preview"}else{"Enable song preview"},preview,true));
                if r.clicked(){self.activities.library.nav_actions.push(A::Preview);}
            });
            if self.preview.status=="Loading preview"{ui.label(RichText::new(&self.preview.status).size(12.0).color(t.muted));}
        });});
        // Keep current widths in memory; existing preference saves on launch/exit
        // persist them without writing TOML on every drag frame.
        if w >= 800.0 {
            self.prefs.pack_panel_width = Some(pack_panel.response.rect.width());
            self.prefs.detail_panel_width = Some(detail_panel.response.rect.width());
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(t.background).inner_margin(egui::Margin::same(18))).show_inside(root,|ui|{
            let search=model::SearchScope::of(&self.activities.library.filter,&self.prefs);
            if let Some(scope)=search{
                ui.label(RichText::new("Search results").size(25.0));
                ui.label(RichText::new(format!("{} · Clear to browse {}",scope.label(),model::browse_label(&self.prefs))).size(12.0).color(t.muted));
            }else{ui.label(RichText::new(model::browse_label(&self.prefs)).size(25.0));}
            ui.add_space(12.0);let (header,_)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0),18.0),egui::Sense::hover());ui.separator();
            if self.activities.library.rows.is_empty(){self.activities.library.song_scroll_offset=None;song_header(ui,&t,header,song_columns(header));ui.add_space(30.0);ui.label(if search.is_some(){"No matching songs. Try another search or adjust the filters."}else{"No songs to display. Adjust the filters or add a Songs directory in Settings."});return;}
            let row_h=SONG_ROW_HEIGHT;self.activities.library.nav_ui.song_viewport=(ui.available_height().max(0.0)/(row_h+ui.spacing().item_spacing.y)).floor().max(1.0) as usize;
            // Explicitly match the geometry used by song_scroll_target. Vertical
            // scrolling has no horizontal scrollbar to subtract from the height.
            let mut scroll=egui::ScrollArea::vertical().id_salt("songs").auto_shrink([false,false])
                .content_margin(egui::Margin::ZERO).min_scrolled_height(SONG_MIN_VIEWPORT);
            if self.activities.library.scroll_to || self.activities.library.song_scroll_offset.is_none(){
                if let Some(target)=song_scroll_target(self.activities.library.song_scroll_offset,self.activities.library.cursor,self.activities.library.rows.len(),ui.spacing().item_spacing.y,ui.available_height()){
                    scroll=scroll.vertical_scroll_offset(target);
                }
                self.activities.library.scroll_to=false;
            }
            let mut clicked=None;let mut play=false;let mut columns=None;
            let output=scroll.show_rows(ui,row_h,self.activities.library.rows.len(),|ui,range|{for r in range{let row=&self.activities.library.rows[r];let c=&self.charts[row.charts[0]];let selected=r==self.activities.library.cursor;let (rect,response)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0),row_h),egui::Sense::click());let p=ui.painter_at(rect);p.rect_filled(rect,0,if selected{t.selected}else if response.hovered(){t.hover}else{t.background});if selected{p.rect_filled(egui::Rect::from_min_size(rect.min,Vec2::new(3.0,rect.height())),0,t.focus);}let (left,right)=song_columns(rect);columns.get_or_insert((left,right));
                let clip=egui::Rect::from_min_max(egui::pos2(left,rect.top()),egui::pos2((right-70.0).max(left),rect.bottom()));let text=p.with_clip_rect(clip);
                let (title_y,artist_y)=if search.is_some(){(4.0,25.0)}else{(11.0,33.0)};
                text.text(egui::pos2(left,rect.top()+title_y),egui::Align2::LEFT_TOP,model::title(c),egui::FontId::proportional(16.0),t.text);text.text(egui::pos2(left,rect.top()+artist_y),egui::Align2::LEFT_TOP,&c.artist,egui::FontId::proportional(12.0),t.muted);
                // Keep the existing row height/stride for keyboard reveal and half-page motion.
                // A separate Pack line cannot be pushed offscreen by a long artist name.
                let response=if search.is_some(){
                    text.text(egui::pos2(left,rect.top()+40.0),egui::Align2::LEFT_TOP,&c.pack,egui::FontId::proportional(11.0),t.muted);
                    response.on_hover_text(format!("{}\n{}\n{} / {}",model::title(c),c.artist,c.root.display(),c.pack))
                }else{response};
                p.text(egui::pos2(right,rect.top()+11.0),egui::Align2::RIGHT_TOP,model::rating(c,self.activities.library.filter.rate).map(|v|format!("{v:.2}")).unwrap_or_else(||"—".into()),egui::FontId::proportional(16.0),t.text);p.text(egui::pos2(right,rect.top()+34.0),egui::Align2::RIGHT_TOP,format!("{} charts",row.charts.len()),egui::FontId::proportional(11.0),t.muted);p.line_segment([rect.left_bottom(),rect.right_bottom()],egui::Stroke::new(1.0_f32,t.border));
                self.activities.library.nav_ui.row(&mut self.activities.library.nav,ui,&t,&ln::song_id(row),&response);
                if response.clicked() {
                    clicked = Some(r);
                }
                if response.double_clicked() {
                    clicked = Some(r);
                    play = true;
                }
            }});
            self.activities.library.song_scroll_offset=Some(output.state.offset.y);
            // Draw after show_rows so the header uses the actual row anchors,
            // including any scrollbar reservation made during this frame.
            song_header(ui,&t,header,columns.unwrap_or_else(||song_columns(output.inner_rect)));
            if let Some(r) = clicked {
                if r != self.activities.library.cursor {
                    self.select_row(r, false);
                }
                self.activities.library.search_focus = false;
            }
            if play {
                self.activities.library.nav_actions.push(A::Play);
            }
        });
        self.rebuild();
        // Resolve mouse focus and queued actions against the completed registry.
        if let Some(id) = self.activities.library.nav_ui.take_mouse() {
            if self.activities.library.nav_ui.edit.is_some()
                && !matches!(self.activities.library.nav_ui.edit, Some(Edit::Search))
                && self
                    .activities
                    .library
                    .nav
                    .active()
                    .is_some_and(|f| f.item != id)
            {
                let commit =
                    !matches!(self.activities.library.nav_ui.edit, Some(Edit::Sort { .. }));
                self.finish_edit(commit, false);
            }
            self.with_nav(|f, r| {
                f.mouse_focus(r, &id);
            });
        }
        if matches!(
            self.activities.library.nav_ui.edit,
            Some(Edit::Number { .. })
        ) && !self.activities.library.offset_focus
        {
            self.finish_edit(true, false);
        }
        let initial = self.activities.library.nav.active().is_none();
        self.with_nav(|f, r| {
            f.reconcile(r);
            if initial {
                f.show();
            }
        });
        if self
            .activities
            .library
            .nav
            .active()
            .is_some_and(|f| f.group == ln::SONGS && f.slot.row != self.activities.library.cursor)
        {
            self.follow_focus();
            ctx.request_repaint();
        }
        self.activities.library.nav_ui.reveal = false;
        let actions = std::mem::take(&mut self.activities.library.nav_actions);
        if !actions.is_empty() {
            ctx.request_repaint();
        }
        for a in actions {
            if self.activities.current() != Kind::Library || self.launch {
                break;
            }
            self.dispatch(a, false);
        }
        if initial
            || self
                .activities
                .library
                .nav_ui
                .edit
                .as_ref()
                .is_some_and(|e| {
                    matches!(e, Edit::Search) && self.activities.library.search_request
                        || matches!(e, Edit::Number { request: true, .. })
                })
            || self.activities.library.nav_ui.reveal
        {
            ctx.request_repaint();
        }
    }
    fn launch_song_correction(&mut self, c: &ChartEntry, replay_id: Option<i64>) -> f64 {
        if replay_id.is_some() || self.prefs.song_offsets.is_empty() {
            return 0.0;
        }
        match quatrill_content::Simfile::open(&c.simfile)
            .and_then(|f| f.song_offset_key(c.chart_index))
        {
            Ok(key) => self.prefs.song_correction(&key),
            Err(e) => {
                eprintln!(
                    "{} {e}",
                    terminal::stderr().paint(TermStyle::Warning, "Song offset unavailable:")
                );
                0.0
            }
        }
    }
    /// Activate browse presentation without constructing another runtime.
    pub(super) fn enter_browse(&mut self, g: &mut EguiCanvas) -> BrowseFrame {
        let (ww, wh) = g.painter.canvas.window().size();
        eprintln!(
            "{} window={ww}x{wh}, renderer output={:?}",
            terminal::stderr().paint(TermStyle::Heading, "Quatrill UI:"),
            g.painter.canvas.output_size()
        );
        self.launch = false;
        self.replay_id = None;
        self.history_launch = None;
        self.theme_dirty = true;
        self.rating_worker.request();
        BrowseFrame::default()
    }
    pub(super) fn step(
        &mut self,
        g: &mut EguiCanvas,
        driver: &mut FrameDriver<'_>,
        frame: &mut BrowseFrame,
        vsync_override: Option<bool>,
        fps_override: Option<u32>,
    ) -> BrowseStep {
        debug_assert!(self.activities.current() != Kind::Gameplay);
        let start = Instant::now();
        self.preview.reap();
        self.poll_refresh();
        if self.rating_worker.poll(
            &self.db,
            self.scores.is_some()
                && self.refresh.is_none()
                && self.activities.current() != Kind::Calibration,
        ) {
            self.activities.profile_memory().invalidate_ratings();
        }
        for stage in self.rating_worker.take_notifications() {
            self.toasts.push(stage.message());
        }
        self.rebuild();
        driver.collect_events();
        if driver.closing() {
            return BrowseStep::Continue;
        }
        while let Some(e) = driver.next_queued() {
            if self.activities.current() == Kind::Calibration
                && self.activities.calibration().0.event(&e)
            {
                continue;
            }
            let library = self.activities.current() == Kind::Library;
            // Commit egui focus/text changes before routing the next interactive
            // event. Keep mouse motion and noninteractive events batched.
            let history = matches!(
                self.activities.current(),
                Kind::Scores | Kind::ChartHistory | Kind::RecordedResults
            );
            let settings = self.activities.current() == Kind::Settings;
            let calibration = self.activities.current() == Kind::Calibration;
            let profile = self.activities.current() == Kind::Profile;
            let boundary = (library || history || settings || calibration || profile)
                && matches!(
                    &e,
                    Event::KeyDown { .. }
                        | Event::MouseButtonDown { .. }
                        | Event::MouseButtonUp { .. }
                        | Event::TextInput { .. }
                        | Event::TextEditing { .. }
                );
            let mut consumed = false;
            match &e {
                Event::Window {
                    win_event: WindowEvent::FocusLost | WindowEvent::Minimized,
                    ..
                } => {
                    self.nav_router.reset();
                    self.ime_active = false;
                    self.suppress_text = None;
                    if library {
                        self.finish_edit(false, true);
                        self.activities.library.nav_actions.clear();
                    } else if history {
                        self.activities.history_nav().0.commands.clear();
                        if let Some(p) = self.activities.active_scores() {
                            if p.search_focus {
                                p.search_finish = Some(false);
                            }
                        }
                    } else if settings {
                        let (p, nav) = self.activities.settings();
                        p.cancel_input(nav);
                    } else if calibration {
                        self.activities.calibration().0.cancel_navigation_input();
                    } else if profile {
                        self.activities.profile().0.cancel();
                    }
                    self.help = false;
                }
                Event::KeyDown { .. } | Event::TextInput { .. } | Event::TextEditing { .. }
                    if !driver.focused() =>
                {
                    consumed = true;
                }
                Event::MouseButtonDown { .. } => {
                    self.nav_router.reset();
                    self.suppress_text = None;
                }
                Event::KeyDown {
                    scancode: Some(k),
                    repeat,
                    keymod,
                    ..
                } => {
                    self.suppress_text = None;
                    consumed = self.key(*k, *keymod, *repeat);
                    if consumed && (library || history || settings || calibration || profile) {
                        let s = nav_sdl::stroke(*k, *keymod, *repeat);
                        if let super::navigation::keymap::Key::Char(c) = s.key {
                            if !s.mods.ctrl && !s.mods.alt && !s.mods.super_key {
                                self.suppress_text = Some(if s.mods.shift && c == '/' {
                                    "?".into()
                                } else if s.mods.shift {
                                    c.to_ascii_uppercase().to_string()
                                } else {
                                    c.to_string()
                                });
                            }
                        }
                    }
                }
                Event::TextEditing {
                    text: composition, ..
                } if library || history || settings || calibration || profile => {
                    self.ime_active = !composition.is_empty();
                    consumed = !frame.text;
                }
                Event::TextInput { text: input, .. }
                    if library || history || settings || calibration || profile =>
                {
                    self.ime_active = false;
                    let suppressed = self.suppress_text.take().as_deref() == Some(input.as_str());
                    consumed = !frame.text || suppressed;
                }
                _ => {}
            }
            if !consumed {
                let _ = g.on_event(&e);
            }
            if boundary {
                break;
            }
        }
        if self.activities.current() == Kind::Calibration {
            self.activities.calibration().0.tick();
        }
        self.preview.select(
            if self.activities.current() != Kind::Library {
                None
            } else {
                self.activities.library.selected.map(|i| &self.charts[i])
            },
            self.prefs.preview,
        );
        self.preview.tick();
        g.run(|ctx| {
            if !frame.dpi_logged {
                eprintln!(
                    "{} egui pixels_per_point={}",
                    terminal::stderr().paint(TermStyle::Heading, "Quatrill UI:"),
                    ctx.pixels_per_point()
                );
                frame.dpi_logged = true;
            }
            let profile = self.activities.current() == Kind::Profile;
            self.activities.profile_memory().avatar_feedback(
                ctx,
                &mut self.toasts,
                profile,
                self.prefs.avatar.as_deref(),
                self.preview.reaper(),
            );
            self.draw(ctx);
            super::navigation::preferences::help(ctx, &mut self.help, self.prefs.navigation);
            let profile = self.activities.current() == Kind::Profile;
            self.activities.profile_memory().avatar_feedback(
                ctx,
                &mut self.toasts,
                profile,
                self.prefs.avatar.as_deref(),
                self.preview.reaper(),
            );
            if let Some(p) = self.activities.active_calibration() {
                p.feedback(&mut self.toasts);
            }
            if !self.activities.calibration_running() {
                let t = self.theme().clone();
                self.toasts.draw(ctx, &t);
            }
        });
        let want_text = driver.focused()
            && match self.activities.current() {
                Kind::Library => {
                    self.activities.library.search_focus || self.activities.library.offset_focus
                }
                Kind::Scores => self
                    .activities
                    .active_scores()
                    .is_some_and(|p| p.search_focus),
                Kind::Settings => self.activities.settings().0.wants_text(),
                Kind::ChartHistory | Kind::RecordedResults | Kind::Calibration | Kind::Profile => {
                    false
                }
                Kind::Gameplay => unreachable!("browse step during session"),
            };
        if frame.text != want_text {
            unsafe {
                if want_text {
                    sdl3::sys::keyboard::SDL_StartTextInput(g.painter.canvas.window().raw());
                } else {
                    sdl3::sys::keyboard::SDL_StopTextInput(g.painter.canvas.window().raw());
                }
            }
            frame.text = want_text;
        }
        // The visual test shares the gameplay frame pacing, not the idle
        // Library's 30 Hz polling. Restore Library VSync on every exit.
        let visual =
            self.activities.current() == Kind::Calibration && self.activities.visual_running();
        if visual != frame.visual_paced {
            driver.reset_pacer();
            let vsync = vsync_override.unwrap_or(if visual {
                self.prefs.gameplay.vsync
            } else {
                true
            });
            match crate::set_vsync(g, vsync) {
                Ok(()) => frame.visual_paced = visual,
                Err(e) if visual => {
                    self.activities.calibration().0.fail(format!(
                        "Cannot use gameplay VSync for visual calibration: {e}"
                    ));
                    let _ = crate::set_vsync(g, vsync_override.unwrap_or(true));
                    frame.visual_paced = false;
                }
                Err(e) => {
                    eprintln!(
                        "{} {e}",
                        terminal::stderr().paint(TermStyle::Warning, "Restore Library VSync:")
                    );
                    frame.visual_paced = false;
                }
            }
        }
        if frame.visual_paced {
            g.clear([23, 29, 40, 255]);
            self.activities.calibration().0.paint_visual(g);
        } else {
            let bg = self.theme().background;
            g.clear([bg.r(), bg.g(), bg.b(), 255]);
        }
        driver.present(g);
        frame.presented = Some(Instant::now());
        if let Some((id, rate, replay_id)) = self.history_launch.take() {
            if let Some(c) = self
                .charts
                .iter()
                .find(|c| c.chart_id == id && Self::can_play(c))
                .cloned()
            {
                let artwork = self.preview.result_art(&c);
                let song_offset_ms = self.launch_song_correction(&c, replay_id);
                return BrowseStep::Launch(Launch {
                    navigation: self.prefs.navigation,
                    chart: c,
                    rate,
                    song_offset_ms,
                    options: self.prefs.gameplay.clone(),
                    autoplay: false,
                    artwork,
                    replay_id,
                });
            } else {
                self.toasts.warning("Chart or song audio unavailable.");
            }
        }
        if self.launch && self.activities.current() == Kind::Library {
            self.launch = false;
            let replay_id = self.replay_id.take();
            if let Some(i) = self.activities.library.selected {
                let c = self.charts[i].clone();
                if !c.root_available || !c.music.as_ref().is_some_and(|p| p.is_file()) {
                    self.toasts.push("Song audio unavailable.");
                } else {
                    let artwork = self.preview.result_art(&c);
                    self.prefs.selected = Some(c.chart_id.clone());
                    self.save_config();
                    self.save_state();
                    let song_offset_ms = self.launch_song_correction(&c, replay_id);
                    return BrowseStep::Launch(Launch {
                        navigation: self.prefs.navigation,
                        chart: c,
                        rate: f64::from(self.activities.library.filter.rate),
                        song_offset_ms,
                        options: self.prefs.gameplay.clone(),
                        autoplay: self.activities.library.autoplay,
                        artwork,
                        replay_id,
                    });
                }
            }
        }
        if frame.visual_paced {
            driver.pace(
                start,
                fps_override.unwrap_or(if vsync_override == Some(true) {
                    0
                } else {
                    self.prefs.gameplay.fps_limit
                }),
            );
            return BrowseStep::Continue;
        }
        // Event-driven wakeup, with bounded polling for worker results and audio.
        let poll = if self.activities.calibration_running()
            || self.refresh.is_some()
            || self.preview.active()
        {
            Duration::from_millis(33)
        } else {
            Duration::from_millis(250)
        };
        let wait = g
            .repaint_delay()
            .min(poll)
            .max(Duration::from_millis(16))
            .saturating_sub(start.elapsed());
        driver.wait_browse(wait);
        BrowseStep::Continue
    }
    pub(super) fn reap_media(&self) {
        self.preview.reap();
    }
    /// The runtime calls this once, before any session acquires audio.
    pub(super) fn suspend_for_session(&mut self, g: &mut EguiCanvas) {
        self.preview.stop();
        if let Some((activity, _)) = self.activities.active_parts() {
            activity.suspend_media();
        }
        unsafe {
            sdl3::sys::keyboard::SDL_StopTextInput(g.painter.canvas.window().raw());
        }
        self.rating_worker.suspend();
    }
    pub(super) fn shutdown(&mut self, g: &mut EguiCanvas, vsync_override: Option<bool>) {
        let _ = crate::set_vsync(g, vsync_override.unwrap_or(true));
        unsafe {
            sdl3::sys::keyboard::SDL_StopTextInput(g.painter.canvas.window().raw());
        }
        self.preview.stop();
        self.rating_worker.suspend();
        if let Some(scan) = &self.refresh {
            scan.cancel();
        }
        // Drop activities first, releasing calibration audio and retiring art jobs.
        self.activities.reset();
        self.preview.shutdown();
        self.rating_worker.shutdown();
        if let Some(scan) = self.refresh.take() {
            scan.shutdown();
        }
        if let Some(i) = self.activities.library.selected {
            if let Some(c) = self.charts.get(i) {
                self.prefs.selected = Some(c.chart_id.clone());
            }
        }
        self.save_config();
        self.save_state();
    }
}

#[cfg(test)]
mod activity_transition_tests {
    use super::*;
    #[test]
    fn failed_database_destination_does_not_suspend_or_pop_source() {
        // No store, catalog, media or filesystem access in this fixture.
        let prefs = Preferences::default();
        let key_draft = prefs.gameplay.keys.clone();
        let mut screen = BrowseState {
            scores: None,
            replay_id: None,
            db: PathBuf::new(),
            preferences_store: model::persistence::Store::disabled(),
            prefs,
            roots: vec![],
            root_input: String::new(),
            charts: vec![],
            hay: vec![],
            packs: vec![],
            themes: vec![],
            theme_idx: 0,
            theme_dirty: true,
            theme_dir: PathBuf::new(),
            refresh: None,
            status: String::new(),
            refresh_manual: false,
            refresh_partial: false,
            refresh_saved: false,
            toasts: Default::default(),
            preview: Preview::new(PathBuf::new()),
            fonts_installed: false,
            activities: ActivityStack::default(),
            nav_router: InputRouter::default(),
            ime_active: false,
            suppress_text: None,
            help: false,
            rating_worker: Default::default(),
            available: HashSet::new(),
            history_launch: None,
            key_draft,
            launch: false,
        };
        screen.transition(Transition::Push(Destination::Scores));
        screen.activities.nav().begin_edit(EditKind::Search);
        screen.activities.active_scores().unwrap().search_focus = true;
        screen.transition(Transition::Push(Destination::ChartHistory(
            "missing".into(),
            1.0,
        )));
        screen.transition(Transition::Push(Destination::RecordedResults(999)));
        assert_eq!(screen.activities.current(), Kind::Scores);
        assert_eq!(
            screen.activities.nav().mode(),
            InputMode::Edit(EditKind::Search)
        );
        assert!(screen.activities.active_scores().unwrap().search_focus);
        screen.transition(Transition::Pop);
        assert_eq!(screen.activities.current(), Kind::Library);
    }
}

#[cfg(test)]
mod song_scroll_tests {
    use super::{list_scroll_target, song_scroll_target};
    #[test]
    fn pack_list_reveals_offscreen_rows() {
        assert_eq!(
            list_scroll_target(Some(0.0), 50, 100, 32.0, 8.0, 200.0),
            Some(1832.0)
        );
        assert_eq!(
            list_scroll_target(Some(3792.0), 99, 100, 32.0, 8.0, 200.0),
            None
        );
    }
    const GAP: f32 = 8.0;
    const VIEW: f32 = 500.0;
    const COUNT: usize = 100;
    const END: f32 = COUNT as f32 * 66.0 - GAP - VIEW;

    #[test]
    fn bottom_navigation_keeps_viewport_still() {
        for row in (93..100).rev() {
            assert_eq!(song_scroll_target(Some(END), row, COUNT, GAP, VIEW), None);
        }
    }
    #[test]
    fn moves_only_enough_to_reveal_selection() {
        assert_eq!(
            song_scroll_target(Some(END), 92, COUNT, GAP, VIEW),
            Some(92.0 * 66.0)
        );
        assert_eq!(song_scroll_target(Some(0.0), 0, COUNT, GAP, VIEW), None);
        assert_eq!(song_scroll_target(Some(0.0), 6, COUNT, GAP, VIEW), None);
        assert_eq!(
            song_scroll_target(Some(0.0), 7, COUNT, GAP, VIEW),
            Some(20.0)
        );
        assert_eq!(
            song_scroll_target(Some(1000.0), 15, COUNT, GAP, VIEW),
            Some(990.0)
        );
    }
    #[test]
    fn clamps_end_and_shortened_filter_results() {
        assert_eq!(
            song_scroll_target(Some(0.0), 99, COUNT, GAP, VIEW),
            Some(END)
        );
        assert_eq!(song_scroll_target(Some(END), 1, 2, GAP, VIEW), Some(0.0));
        assert_eq!(song_scroll_target(None, 0, 2, GAP, VIEW), Some(0.0));
        assert_eq!(song_scroll_target(None, 99, COUNT, GAP, VIEW), Some(END));
    }
    #[test]
    fn fractional_viewport_and_resize() {
        let view = 500.25;
        let end = COUNT as f32 * 66.0 - GAP - view;
        assert_eq!(song_scroll_target(Some(end), 99, COUNT, GAP, view), None);
        assert_eq!(
            song_scroll_target(Some(end), 99, COUNT, GAP, view + 100.0),
            Some(end - 100.0)
        );
        assert_eq!(
            song_scroll_target(Some(end), 99, COUNT, GAP, view - 100.0),
            Some(end + 100.0)
        );
    }
}
