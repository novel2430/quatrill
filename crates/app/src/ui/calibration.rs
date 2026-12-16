//! P3-R03-R3: a single page owns its transient audio session. It has no score
//! store, chart, replay, or library writes; only explicit Apply updates prefs.
use super::{
    gameplay::Options,
    navigation::{
        controller::*,
        menu::{self as nm, Menu},
    },
    qds::theme::Theme,
};
use super::{qds::icons::Icon, qds::widgets as qw};
use crate::calibration::{self as protocol, Mode, Report, Sampler};
use egui_sdl3::{
    egui::{self, RichText},
    sdl3::{
        event::{Event, WindowEvent},
        keyboard::Scancode,
    },
};
use quatrill_media::{Audio, Command, Snapshot, Source};
use std::time::{Duration, Instant};

struct VisualScene {
    chart: quatrill_content::LoadedChart,
    scroll: crate::scroll::ScrollIndex,
    settings: crate::render::Settings,
    timing: crate::timing::TimingContext,
    lanes: quatrill_core::LaneState,
}
impl VisualScene {
    fn new(options: &Options) -> Self {
        let chart = protocol::visual_chart();
        let scroll = crate::scroll::ScrollIndex::new(&chart);
        let mut settings = crate::render::Settings::default();
        options.apply(&mut settings);
        settings.production = true;
        let timing = crate::timing::TimingContext::live(
            options.offset_ms,
            0.0,
            options.visual_offset_ms,
            1.0,
        );
        Self {
            chart,
            scroll,
            settings,
            timing,
            lanes: Default::default(),
        }
    }
}
struct Run {
    audio: Audio,
    mode: Mode,
    visual: Option<VisualScene>,
    sampler: Sampler,
    keys: [Scancode; 4],
    down: [bool; 4],
    started: Instant,
    last_progress: Instant,
    seconds: f64,
}
impl Run {
    fn new(options: &Options, mode: Mode) -> Result<Self, String> {
        if mode == Mode::Audio && options.music_volume <= 0.0 {
            return Err("Music volume is zero. Set it above zero in Settings first.".into());
        }
        let keys = options.bindings()?;
        let pcm = match mode {
            Mode::Audio => protocol::pcm(),
            Mode::Visual => protocol::silent_pcm(),
        };
        let audio = Audio::open(
            Source::Pcm(pcm.into()),
            Some(128),
            1.0,
            crate::ticks_ns,
            None,
        )?;
        // Same default buffer request/fallback as a normal Library play. The
        // lead-in is silent so these commands settle before the first click.
        if !audio.try_send(Command::MusicVolume(if mode == Mode::Audio {
            options.music_volume
        } else {
            0.0
        })) || !audio.try_send(Command::HitVolume(0.0))
        {
            return Err("Could not configure calibration audio".into());
        }
        let now = Instant::now();
        let sampler = match mode {
            Mode::Audio => Sampler::new(options.offset_ms),
            Mode::Visual => Sampler::visual(options.offset_ms, options.visual_offset_ms),
        };
        let visual = (mode == Mode::Visual).then(|| VisualScene::new(options));
        Ok(Self {
            audio,
            mode,
            visual,
            sampler,
            keys,
            down: [false; 4],
            started: now,
            last_progress: now,
            seconds: 0.0,
        })
    }
    fn poll(&mut self, now: u64) -> Result<Snapshot, String> {
        let s = self.audio.poll(now)?;
        if s.stream_errors != 0 || s.clock_drops != 0 || s.command_drops != 0 {
            return Err("Calibration audio clock or stream failed. Retry the test.".into());
        }
        Ok(s)
    }
    fn tap(&mut self, key: Scancode, timestamp: u64, repeat: bool) -> Result<(), String> {
        let Some(lane) = self.keys.iter().position(|k| *k == key) else {
            return Ok(());
        };
        if repeat || self.down[lane] {
            return Ok(());
        }
        self.down[lane] = true;
        let now = crate::ticks_ns();
        self.poll(now)?; // drain anchors before mapping the SDL event timestamp
        if timestamp != 0 && timestamp <= now {
            if let Some((seconds, 0)) = self.audio.covered_position_at(timestamp) {
                match self.mode {
                    Mode::Audio => {
                        self.sampler.tap(seconds);
                    }
                    Mode::Visual => {
                        self.sampler.tap_lane(seconds, Some(lane));
                    }
                }
            }
        }
        Ok(())
    }
    fn tick(&mut self) -> Result<bool, String> {
        let s = self.poll(crate::ticks_ns())?;
        if let Some(seconds) = s.song_seconds {
            if seconds > self.seconds + 1e-6 {
                self.seconds = seconds;
                self.last_progress = Instant::now();
            }
        }
        if self.seconds >= self.mode.duration() - 1e-6 {
            return Ok(true);
        }
        if self.last_progress.elapsed() > Duration::from_secs(5)
            || self.started.elapsed() > Duration::from_secs(35)
        {
            return Err("Calibration audio stopped progressing. Retry the test.".into());
        }
        Ok(false)
    }
}

enum State {
    Ready,
    Running(Run),
    Results(Report),
}
pub struct Screen {
    state: State,
    feedback: Option<(&'static str, String, bool)>,
    mode: Mode,
    menu: Menu<Action>,
    stage: u8,
}
impl Default for Screen {
    fn default() -> Self {
        Self {
            state: State::Ready,
            feedback: None,
            mode: Mode::Audio,
            menu: Menu::default(),
            stage: 0,
        }
    }
}
#[derive(Clone, Copy)]
enum Action {
    Start,
    Cancel,
    Retry,
    Discard,
    Apply(f64),
    Select(Mode),
    Back,
}
impl Action {
    fn id(self) -> NavId {
        NavId::fixed(match self {
            Self::Start => "cal.start",
            Self::Cancel => "cal.cancel",
            Self::Retry => "cal.retry",
            Self::Discard => "cal.discard",
            Self::Apply(_) => "cal.apply",
            Self::Select(Mode::Audio) => "cal.audio",
            Self::Select(Mode::Visual) => "cal.visual",
            Self::Back => "cal.back",
        })
    }
}
pub enum Outcome {
    None,
    Apply(Mode, f64),
    Back,
}
const MODE_GROUP: GroupId = GroupId("calibration.mode_selection");

impl Screen {
    pub fn command(&mut self, c: NavCommand) {
        self.menu.commands.push_back(c);
    }
    pub fn cancel_navigation_input(&mut self) {
        self.menu.commands.clear();
    }
    pub fn begin_nav(&mut self, frame: &mut NavFrame) {
        let stage = match &self.state {
            State::Ready => 0,
            State::Running(_) => 1,
            State::Results(_) => 2,
        };
        if stage != self.stage {
            self.stage = stage;
            self.menu.reset();
            if stage == 1 {
                frame.enter_exclusive(ExclusiveKind::Calibration);
            } else {
                frame.leave_exclusive();
                self.menu.transition = Some(FocusTransition::PageDefault);
                frame.show();
            }
        }
        self.menu.begin();
    }
    pub fn toolbar(
        &mut self,
        frame: &NavFrame,
        ui: &egui::Ui,
        t: &Theme,
        r: &egui::Response,
    ) -> bool {
        if self.running() {
            return r.clicked();
        }
        self.menu.track(
            frame,
            ui,
            t,
            nm::TOOLBAR,
            Action::Back.id(),
            TargetKind::Button,
            Action::Back,
            r,
            false,
        );
        false
    }
    pub fn running(&self) -> bool {
        matches!(self.state, State::Running(_))
    }
    fn ready(&mut self) {
        self.state = State::Ready;
    }
    pub fn visual_running(&self) -> bool {
        matches!(&self.state, State::Running(run) if run.mode == Mode::Visual)
    }
    /// Same native render path and late audio-clock sample as real gameplay.
    /// No engine or feedback: notes cross the receptor without score effects.
    pub fn paint_visual(&mut self, g: &mut crate::ui_canvas::EguiCanvas) {
        let result = if let State::Running(run) = &self.state {
            if let Some(scene) = &run.visual {
                let now = crate::ticks_ns();
                let seconds = run
                    .audio
                    .position_at(now)
                    .filter(|(_, epoch, playing)| *epoch == 0 && *playing)
                    .map_or(run.seconds, |(s, _, _)| s);
                let seconds = scene
                    .timing
                    .render_seconds(seconds + scene.timing.judgment_seconds(1.0), 1.0);
                crate::render::draw(
                    &mut g.painter.canvas,
                    &scene.settings,
                    &scene.lanes,
                    seconds,
                    now,
                    Some((&scene.chart, &scene.scroll)),
                    1.0,
                    None,
                    false,
                )
            } else {
                Ok(())
            }
        } else {
            Ok(())
        };
        if let Err(e) = result {
            self.fail(format!("Visual calibration renderer: {e}"));
        }
    }
    pub fn fail(&mut self, message: String) {
        self.state = State::Ready;
        self.feedback = Some(("Calibration interrupted.", message, false));
    }
    pub(super) fn feedback(&mut self, toasts: &mut super::qds::toast::Toasts) {
        if let Some((message, detail, warning)) = self.feedback.take() {
            if warning {
                toasts.warn_detail(message, &detail);
            } else {
                toasts.error(message, &detail);
            }
        }
    }
    fn start(&mut self, options: &Options) {
        self.ready();
        match Run::new(options, self.mode) {
            Ok(run) => self.state = State::Running(run),
            Err(e) => {
                self.fail(e);
                if let Some((message, _, _)) = &mut self.feedback {
                    *message = "Unable to start calibration.";
                }
            }
        }
    }
    pub fn tick(&mut self) {
        if let State::Running(run) = &mut self.state {
            match run.tick() {
                Ok(true) => {
                    let report = run.sampler.result();
                    self.state = State::Results(report);
                }
                Ok(false) => {}
                Err(e) => self.fail(e),
            }
        }
    }
    /// Only calibration owns lane events during the test. Escape cancels; focus
    /// loss invalidates the session rather than measuring across a pause.
    pub fn event(&mut self, event: &Event) -> bool {
        if !self.running() {
            return false;
        }
        match event {
            Event::Window {
                win_event: WindowEvent::FocusLost | WindowEvent::Minimized,
                ..
            } => {
                self.ready();
                self.feedback = Some(("Calibration canceled.", "Window lost focus".into(), true));
                false
            }
            Event::KeyDown {
                scancode: Some(Scancode::Escape),
                repeat: false,
                ..
            } => {
                self.ready();
                true
            }
            Event::KeyDown {
                scancode: Some(k),
                timestamp,
                repeat,
                ..
            } => {
                if let State::Running(run) = &mut self.state {
                    if let Err(e) = run.tap(*k, *timestamp, *repeat) {
                        self.fail(e);
                    }
                }
                true
            }
            Event::KeyUp {
                scancode: Some(k), ..
            } => {
                if let State::Running(run) = &mut self.state {
                    if let Some(lane) = run.keys.iter().position(|key| key == k) {
                        run.down[lane] = false;
                    }
                }
                true
            }
            Event::KeyDown { .. }
            | Event::KeyUp { .. }
            | Event::TextInput { .. }
            | Event::TextEditing { .. } => true,
            _ => false,
        }
    }
    /// Returns an offset only after an explicit Apply. All other transitions
    /// are purely local and can be dropped without touching persisted settings.
    pub fn draw(
        &mut self,
        root: &mut egui::Ui,
        t: &Theme,
        options: &Options,
        frame: &mut NavFrame,
    ) -> Outcome {
        // Native NoteField paints behind this transparent overlay; the normal
        // library toolbar remains above it. Keep controls out of the note path.
        if self.visual_running() {
            let mut cancel = false;
            egui::Panel::bottom("visual-calibration-controls")
                .frame(
                    egui::Frame::NONE
                        .fill(t.background)
                        .inner_margin(egui::Margin::same(8)),
                )
                .show_inside(root, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Tap matching keys at the receptors.").size(18.0));
                        cancel = qw::action_button(ui, t, Icon::Close, "Cancel", true).clicked();
                    });
                });
            if cancel {
                self.ready();
            }
            return Outcome::None;
        }
        let mut action = None;
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(t.background).inner_margin(egui::Margin::same(28))).show_inside(root, |ui| {
            let viewport_height = ui.available_height();
            let (stage, initial_height) = match &self.state {
                State::Ready => ("ready", if self.mode == Mode::Visual { 425.0 } else { 395.0 }),
                State::Running(_) => ("running", 245.0),
                State::Results(_) => ("results", 570.0),
            };
            let height_id = ui.make_persistent_id(("calibration-content-height", stage, self.mode.name()));
            egui::ScrollArea::vertical().id_salt(stage).auto_shrink([false, false]).show(ui, |ui| {
                let width = ui.available_width().clamp(1.0, 900.0);
                let previous = ui.ctx().data_mut(|d| d.get_temp::<(f32, f32)>(height_id));
                let height = previous.filter(|(w, _)| (*w - width).abs() < 1.0).map_or(initial_height, |(_, h)| h);
                // Measure the actual content, including wrapped text and warnings.
                // Bias the content slightly upward, leaving more breathing room below.
                // On small windows start at the top and allow normal scrolling.
                ui.add_space(((viewport_height - height) * 0.35).max(0.0));
                let measured = ui.vertical_centered(|ui| {
                    ui.allocate_ui_with_layout(egui::vec2(width, 0.0), egui::Layout::top_down(egui::Align::Center), |ui| {
                        ui.set_width(width);
                        match &self.state {
                            State::Ready => {
                                // No repeated Calibration/AUDIO heading. Compact mode selector.
                                let tab_width = ((ui.available_width() - GAP) * 0.5).clamp(1.0, 84.0);
                                let mode_width = 2.0 * tab_width + GAP;
                                centered_row(ui, mode_width, |ui| {
                                    for mode in [Mode::Audio, Mode::Visual] {
                                        let r=ui.add_sized([tab_width, 30.0], egui::Button::new(mode.name()).selected(self.mode == mode));let a=Action::Select(mode);if self.menu.reveal&&frame.is_active(&a.id()){r.scroll_to_me(None);}self.menu.track(frame,ui,t,MODE_GROUP,a.id(),TargetKind::Button,a,&r,false);
                                    }
                                });
                                ui.add_space(18.0);
                                ui.label(RichText::new(match self.mode { Mode::Audio => "Audio calibration", Mode::Visual => "Visual calibration" }).size(30.0).strong());
                                ui.add_space(10.0);
                                match self.mode {
                                    Mode::Audio => {
                                        ui.label(RichText::new("Listen to the beat and tap in time.").size(19.0));
                                        ui.label(RichText::new(format!("Use any one of your lane keys: {}", options.keys.join(" / "))).size(18.0).color(t.muted));
                                    }
                                    Mode::Visual => {
                                        ui.label(RichText::new("Tap the matching lane as each note reaches the receptor.").size(19.0));
                                        ui.label(RichText::new(format!("Lane keys: {} · No sound", options.keys.join(" / "))).size(18.0).color(t.muted));
                                        ui.label(RichText::new("Calibrate Audio first; this test uses your current Global Offset.").size(18.0).color(t.muted));
                                    }
                                }
                                ui.label(RichText::new("Keep tapping through the entire test, including the warm-up.").size(18.0).color(t.muted));
                                ui.add_space(26.0);
                                let (name, value) = match self.mode { Mode::Audio => ("Global", options.offset_ms), Mode::Visual => ("Visual", options.visual_offset_ms) };
                                ui.label(RichText::new(format!("Current {name} Offset: {}", signed_ms(value))).size(23.0));
                                ui.label(RichText::new(format!("{} BPM · {} test beats · about {:.0} seconds", protocol::BPM, protocol::SAMPLES, self.mode.duration())).size(18.0).color(t.muted));
                                ui.add_space(22.0);
                                let r=qw::primary_button(ui,t,Icon::Play,"Start",true,egui::vec2(144.0,36.0));if self.menu.reveal&&frame.is_active(&Action::Start.id()){r.scroll_to_me(None);}self.menu.track(frame,ui,t,nm::ACTIONS,Action::Start.id(),TargetKind::Button,Action::Start,&r,false);
                            }
                            State::Running(run) => {
                                ui.label(RichText::new("Listen to the beat.").size(30.0).strong());
                                ui.label(RichText::new("Tap a lane key in time with each sound.").size(19.0).color(t.muted));
                                ui.add_space(32.0);
                                // A continuous, unlabelled progress bar, no per-beat
                                // animation or tap count that could become a cue.
                                let width = ui.available_width().clamp(1.0, 500.0);
                                let (r, _) = ui.allocate_exact_size(egui::vec2(width, 6.0), egui::Sense::hover());
                                ui.painter().rect_filled(r, 0.0, t.surface);
                                let fill = egui::Rect::from_min_size(r.min, egui::vec2(r.width() * (run.seconds/protocol::DURATION).clamp(0.0, 1.0) as f32, r.height()));
                                ui.painter().rect_filled(fill, 0.0, t.accent);
                                ui.add_space(10.0);
                                ui.label(RichText::new("The test ends automatically.").size(18.0).color(t.muted));
                                ui.add_space(28.0);
                                if qw::action_button(ui,t,Icon::Close,"Cancel",true).clicked() { action = Some(Action::Cancel); }
                            }
                            State::Results(report) => {
                                ui.label(RichText::new(match report.mode { Mode::Audio => "Calibration results", Mode::Visual => "Visual calibration results" }).size(30.0).strong());
                                ui.add_space(16.0);
                                let median = report.stats.map(|s| signed_ms(s.median_ms)).unwrap_or_else(|| "—".into());
                                let mean = report.stats.map(|s| signed_ms(s.mean_ms)).unwrap_or_else(|| "—".into());
                                let std = report.stats.map(|s| format!("{:.1} ms", s.std_ms)).unwrap_or_else(|| "—".into());
                                let samples = format!("{} / {}", report.errors_ms.len(), protocol::SAMPLES);
                                let metrics = [
                                    ("VALID SAMPLES", samples.as_str(), "One valid tap per test beat"),
                                    ("MEDIAN ERROR", median.as_str(), "Relative to current Global Offset; positive means late"),
                                    ("MEAN ERROR", mean.as_str(), "Arithmetic mean of accepted timing errors"),
                                    ("STD DEV", std.as_str(), "Population standard deviation of accepted taps"),
                                ];
                                let (cols, cell) = metric_columns(ui.available_width());
                                for group in metrics.chunks(cols) {
                                    centered_row(ui, cell * group.len() as f32 + GAP * (group.len() - 1) as f32, |ui| {
                                        for &(label, value, help) in group { crate::ui::qds::metric::fixed(ui, t, cell, label, value, help,crate::ui::qds::metric::FixedStyle::Centered{color:t.text}); }
                                    });
                                }
                                ui.add_space(20.0);
                                ui.label(RichText::new("TIMING DISTRIBUTION").size(14.0).strong().color(t.muted));
                                histogram(ui, t, report);
                                ui.add_space(18.0);
                                let suggested = report.suggestion_ms.map(signed_ms).unwrap_or_else(|| "—".into());
                                let current = signed_ms(report.current_ms);
                                let (current_label, suggested_label, suggestion_help) = match report.mode {
                                    Mode::Audio => ("CURRENT GLOBAL OFFSET", "SUGGESTED GLOBAL OFFSET", "Current offset minus median timing error"),
                                    Mode::Visual => ("CURRENT VISUAL OFFSET", "SUGGESTED VISUAL OFFSET", "Current visual offset plus median judgment timing error"),
                                };
                                let offset_width = 240.0;
                                if ui.available_width() >= 2.0 * offset_width + 32.0 + 2.0 * GAP {
                                    centered_row(ui, 2.0 * offset_width + 32.0 + 2.0 * GAP, |ui| {
                                        crate::ui::qds::metric::fixed(ui, t, offset_width, current_label, &current, "Used during this test",crate::ui::qds::metric::FixedStyle::Centered{color:t.text});
                                        let (rect, _) = ui.allocate_exact_size(egui::vec2(32.0, 66.0), egui::Sense::hover());
                                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "→", egui::FontId::proportional(23.0), t.muted);
                                        crate::ui::qds::metric::fixed(ui, t, offset_width, suggested_label, &suggested, suggestion_help,crate::ui::qds::metric::FixedStyle::Centered{color:t.accent});
                                    });
                                } else {
                                    let w = ui.available_width().clamp(1.0, offset_width);
                                    crate::ui::qds::metric::fixed(ui, t, w, current_label, &current, "Used during this test",crate::ui::qds::metric::FixedStyle::Centered{color:t.text});
                                    ui.label(RichText::new("↓").size(20.0).color(t.muted));
                                    crate::ui::qds::metric::fixed(ui, t, w, suggested_label, &suggested, suggestion_help,crate::ui::qds::metric::FixedStyle::Centered{color:t.accent});
                                }
                                if let Some(warning) = report.warning() { ui.label(RichText::new(warning).size(18.0).color(t.warning)); }
                                ui.label(RichText::new(match report.mode {
                                    Mode::Audio => "This estimates your combined timing correction, not physical device latency.",
                                    Mode::Visual => "Uses your current Global Offset as the reference. Only note rendering will change.",
                                }).size(18.0).color(t.muted));
                                ui.add_space(18.0);
                                let width = 144.0_f32.max(qw::action_width(ui,t,"Apply offset")) + qw::action_width(ui,t,"Retry") + qw::action_width(ui,t,"Discard") + 2.0 * GAP;
                                let mut buttons = |ui: &mut egui::Ui| {
                                    let r=qw::primary_button(ui,t,Icon::Check,"Apply offset",report.suggestion_ms.is_some(),egui::vec2(144.0,36.0));let a=Action::Apply(report.suggestion_ms.unwrap_or(0.));if self.menu.reveal&&frame.is_active(&a.id()){r.scroll_to_me(None);}self.menu.track(frame,ui,t,nm::ACTIONS,a.id(),TargetKind::Button,a,&r,false);
                                    for (icon,label,a) in [(Icon::Retry,"Retry",Action::Retry),(Icon::Close,"Discard",Action::Discard)]{let r=qw::action_button(ui,t,icon,label,true);if self.menu.reveal&&frame.is_active(&a.id()){r.scroll_to_me(None);}self.menu.track(frame,ui,t,nm::ACTIONS,a.id(),TargetKind::Button,a,&r,false);}
                                };
                                if width <= ui.available_width() { centered_row(ui, width, &mut buttons); }
                                else { buttons(ui); }
                            }
                        }
                    }).response.rect.height()
                }).inner;
                if measured.is_finite() && measured > 0.0 && previous.is_none_or(|(w, h)| (w - width).abs() >= 1.0 || (h - measured).abs() >= 1.0) {
                    ui.ctx().data_mut(|d| d.insert_temp(height_id, (width, measured)));
                    ui.ctx().request_repaint();
                }
            });
        });
        if !self.running() {
            let default = match &self.state {
                State::Results(r) if r.suggestion_ms.is_some() => Action::Apply(0.),
                State::Results(_) => Action::Retry,
                _ => Action::Start,
            };
            let intent = self.menu.finish_ordered(
                frame,
                nm::ACTIONS,
                Some(default.id()),
                None,
                &[nm::TOOLBAR, MODE_GROUP, nm::ACTIONS],
            );
            action = match intent {
                Intent::Activate(a) => Some(a),
                Intent::Back => Some(Action::Back),
                _ => action,
            };
            if self.menu.reveal {
                root.ctx().request_repaint();
            }
        }
        match action {
            Some(Action::Start | Action::Retry) => self.start(options),
            Some(Action::Cancel | Action::Discard) => self.ready(),
            Some(Action::Select(mode)) => {
                self.ready();
                self.mode = mode;
                self.menu.transition = Some(FocusTransition::Item(Action::Start.id()));
            }
            Some(Action::Apply(value)) => {
                let mode = self.mode;
                self.ready();
                return Outcome::Apply(mode, value);
            }
            Some(Action::Back) => return Outcome::Back,
            None => {}
        }
        Outcome::None
    }
}
fn signed_ms(v: f64) -> String {
    format!("{:+.1} ms", if v.abs() < 0.05 { 0.0 } else { v })
}
const GAP: f32 = 8.0;
/// Center a compact row as a group rather than stretching it across the page.
fn centered_row(ui: &mut egui::Ui, width: f32, draw: impl FnOnce(&mut egui::Ui)) {
    let available = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(((available - width) * 0.5).max(0.0));
        ui.allocate_ui_with_layout(
            egui::vec2(width, 0.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                draw(ui);
            },
        );
    });
}
fn metric_columns(available: f32) -> (usize, f32) {
    let cols = if available >= 4.0 * 160.0 + 3.0 * GAP {
        4
    } else if available >= 2.0 * 160.0 + GAP {
        2
    } else {
        1
    };
    let width = ((available - (cols - 1) as f32 * GAP) / cols as f32).clamp(1.0, 190.0);
    (cols, width)
}
fn histogram(ui: &mut egui::Ui, t: &Theme, report: &Report) {
    let (bins, step) = report.histogram();
    let peak = bins.iter().copied().max().unwrap_or(0).max(1) as f32;
    let (area, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().min(860.0).max(1.0), 184.0),
        egui::Sense::hover(),
    );
    let plot = egui::Rect::from_min_max(
        area.min + egui::vec2(8.0, 8.0),
        area.max - egui::vec2(8.0, 40.0),
    );
    if plot.width() < 20.0 {
        return;
    }
    let p = ui.painter_at(area);
    p.rect_filled(plot, 0.0, t.surface);
    for i in 0..=4 {
        let y = plot.bottom() - plot.height() * i as f32 / 4.0;
        p.line_segment(
            [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
            egui::Stroke::new(1.0_f32, t.border),
        );
    }
    let width = plot.width() / bins.len() as f32;
    let x_at = |ms: f64| plot.center().x + (ms / step) as f32 * width;
    for (i, n) in bins.iter().enumerate() {
        if *n == 0 {
            continue;
        }
        let x = plot.left() + i as f32 * width;
        let h = plot.height() * (*n as f32 / peak);
        p.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(x + 0.5, plot.bottom() - h),
                egui::pos2((x + width - 0.5).max(x + 0.5), plot.bottom()),
            ),
            0.0,
            t.accent,
        );
    }
    let zero = x_at(0.0);
    p.line_segment(
        [
            egui::pos2(zero, plot.top()),
            egui::pos2(zero, plot.bottom()),
        ],
        egui::Stroke::new(1.0_f32, t.text),
    );
    if let Some(stats) = report.stats {
        let x = x_at(stats.median_ms);
        p.line_segment(
            [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
            egui::Stroke::new(2.0_f32, t.warning),
        );
    }
    let font = egui::FontId::proportional(13.0);
    for (i, label) in [(-10, ""), (0, "0"), (10, "")] {
        let ms = i as f64 * step;
        let value = if i == 0 {
            label.to_owned()
        } else {
            format!("{ms:+.0}")
        };
        p.text(
            egui::pos2(x_at(ms), plot.bottom() + 5.0),
            egui::Align2::CENTER_TOP,
            value,
            font.clone(),
            t.muted,
        );
    }
    p.text(
        egui::pos2(plot.left(), area.bottom()),
        egui::Align2::LEFT_BOTTOM,
        "EARLY",
        font.clone(),
        t.muted,
    );
    p.text(
        egui::pos2(plot.center().x, area.bottom()),
        egui::Align2::CENTER_BOTTOM,
        "ms",
        font.clone(),
        t.muted,
    );
    p.text(
        egui::pos2(plot.right(), area.bottom()),
        egui::Align2::RIGHT_BOTTOM,
        "LATE",
        font,
        t.muted,
    );
    ui.label(
        RichText::new("Center line: zero · Highlighted line: median error")
            .color(t.muted)
            .size(13.0),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn results_leave_exclusive_and_request_default_focus() {
        let mut screen = Screen::default();
        let mut frame = NavFrame::default();
        frame.enter_exclusive(ExclusiveKind::Calibration);
        screen.stage = 1;
        screen.state = State::Results(Sampler::new(0.).result());
        screen.begin_nav(&mut frame);
        assert_eq!(frame.mode(), InputMode::Normal);
        assert!(frame.visible());
        assert_eq!(screen.menu.transition, Some(FocusTransition::PageDefault));
        assert!(matches!(&screen.state,State::Results(report) if report.suggestion_ms.is_none()));
    }
    #[test]
    fn metric_rows_fit() {
        for available in [
            1.0, 160.0, 240.0, 328.0, 480.0, 663.0, 664.0, 760.0, 900.0, 1600.0,
        ] {
            let (cols, width) = metric_columns(available);
            assert!(matches!(cols, 1 | 2 | 4));
            assert!(width > 0.0 && width <= 190.0);
            assert!(cols as f32 * width + (cols - 1) as f32 * GAP <= available + 0.001);
        }
    }
}
