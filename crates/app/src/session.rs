//! R06-R1-C: owned gameplay / lab session, advanced one iteration at a time.
//! The application runtime owns the loop and frame driver. No service borrows
//! are stored here; the score store and canvas are supplied for each call.
use crate::terminal::{self, Style as TermStyle};
pub(crate) mod request;
use crate::{
    analytics, background, feedback, game, metrics, performance, render, scores, scroll, set_vsync,
    ticks_ns, timing, ui,
    ui_canvas::{EguiCanvas, OwnedTexture},
};
use egui_sdl3::{egui, sdl3};
use metrics::{Frame, Metrics};
use quatrill_content::{
    LoadedChart, Simfile,
    difficulty::{Calculator, SKILLSETS},
    library::ChartEntry,
};
use quatrill_core::{LaneState, pulse};
use quatrill_media::{Audio, Command, Snapshot, Source};
use render::{Settings, Style};
use request::{PlayMode, RunPolicy, SessionRequest};
use sdl3::{
    event::{Event, WindowEvent},
    keyboard::Scancode,
    render::FRect,
};
use std::time::{Duration, Instant};
use ui::gameplay::{Options, Transport};
use ui::runtime::FrameDriver;

/// The caller can leave for the source activity or close the application.
/// A history request is handled only after finish releases session resources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SessionExit {
    Quit,
    Back { history: Option<i64> },
}

struct Input {
    performance: bool,
    lanes: LaneState,
    ui_mode: bool,
    last_age_ms: Option<f64>,
    exit: Option<SessionExit>,
    library_session: bool,
    restarted: bool,
    toggle_pause: bool,
    production: bool,
    focused: bool,
    unattended: bool,
    keys: [Scancode; 4],
    transport: Transport,
    nav: ui::session_nav::SessionNav,
}
impl Default for Input {
    fn default() -> Self {
        Self {
            performance: false,
            lanes: LaneState::default(),
            ui_mode: false,
            last_age_ms: None,
            exit: None,
            library_session: false,
            restarted: false,
            toggle_pause: false,
            production: false,
            focused: true,
            unattended: false,
            keys: [Scancode::D, Scancode::F, Scancode::J, Scancode::K],
            transport: Transport::Running,
            nav: Default::default(),
        }
    }
}
impl Input {
    fn leave(&mut self) {
        self.exit = Some(if self.library_session {
            SessionExit::Back { history: None }
        } else {
            SessionExit::Quit
        });
    }
    fn event(
        &mut self,
        e: Event,
        g: &mut EguiCanvas,
        m: &mut Metrics,
        capture: bool,
        audio: Option<&Audio>,
        mut game: Option<&mut game::Game>,
    ) {
        let received = ticks_ns();
        self.nav
            .sync(self.production, game.as_deref(), self.transport);
        match &e {
            Event::Quit { .. }
            | Event::Window {
                win_event: WindowEvent::CloseRequested,
                ..
            } => {
                self.exit = Some(SessionExit::Quit);
                return;
            }
            Event::Window {
                win_event: WindowEvent::FocusLost | WindowEvent::Minimized,
                timestamp,
                ..
            } => {
                self.nav.cancel_input();
                self.focused = false;
                self.lanes.clear();
                if let (Some(a), Some(j)) = (audio, game.as_deref_mut()) {
                    if self.production {
                        if !self.unattended {
                            self.transport.pause(a, j, received);
                        }
                    } else {
                        j.clear(a, *timestamp);
                    }
                }
            }
            Event::Window {
                win_event: WindowEvent::FocusGained,
                ..
            } => {
                self.focused = true;
            }
            Event::KeyDown { .. } if self.production && !self.focused => return,
            Event::KeyDown {
                scancode: Some(Scancode::F2 | Scancode::F3),
                ..
            } if self.production && self.nav.blocks_transport_shortcuts() => return,
            Event::KeyDown {
                scancode: Some(k),
                keymod,
                repeat,
                ..
            } if self.production && self.nav.help_open() => {
                self.nav
                    .route(ui::navigation::sdl::stroke(*k, *keymod, *repeat));
                return;
            }
            Event::KeyDown {
                scancode: Some(Scancode::F1),
                repeat: false,
                keymod,
                ..
            } => {
                if self.production {
                    if self.nav.menu_active() && !self.nav.native_popup() {
                        self.nav
                            .route(ui::navigation::sdl::stroke(Scancode::F1, *keymod, false));
                    }
                    return;
                }
                self.ui_mode = !self.ui_mode;
                self.lanes.clear();
                if let (Some(a), Some(j)) = (audio, game.as_deref_mut()) {
                    j.clear(a, received);
                }
                return;
            }
            Event::KeyDown {
                scancode: Some(Scancode::F2),
                repeat: false,
                ..
            } if game.is_some() => {
                if let (Some(a), Some(j)) = (audio, game.as_deref_mut()) {
                    self.lanes.clear();
                    if self.production {
                        self.nav.cancel_input();
                        self.transport.retry(a, j, received);
                    } else {
                        j.restart();
                        self.restarted = true;
                        a.send(Command::Restart);
                    }
                }
                return;
            }
            Event::KeyDown {
                scancode: Some(Scancode::F3),
                repeat: false,
                ..
            } if audio.is_some() => {
                if self.production {
                    if let (Some(a), Some(j)) = (audio, game.as_deref_mut()) {
                        self.nav.cancel_input();
                        self.transport.toggle(a, j, received);
                        self.lanes.clear();
                    }
                } else {
                    self.toggle_pause = true;
                }
                return;
            }
            Event::KeyDown {
                scancode: Some(k),
                repeat,
                ..
            } if *k == performance::shortcut(&self.keys) => {
                if !*repeat {
                    self.performance = !self.performance;
                    m.clear_recent();
                }
                return;
            }
            Event::KeyDown { .. } if self.production && self.nav.native_popup() => {
                let _ = g.on_event(&e);
                return;
            }
            Event::KeyDown {
                scancode: Some(k),
                keymod,
                repeat,
                ..
            } if self.production
                && self.focused
                && self
                    .nav
                    .route(ui::navigation::sdl::stroke(*k, *keymod, *repeat)) =>
            {
                return;
            }
            Event::KeyDown {
                scancode: Some(Scancode::Escape),
                repeat: false,
                ..
            } if self.library_session || !self.ui_mode => {
                self.leave();
                return;
            }
            Event::KeyDown {
                scancode: Some(Scancode::Space),
                ..
            } if self.production && self.nav.menu_active() && self.nav.editing() => return,
            Event::KeyDown {
                scancode: Some(k),
                repeat,
                ..
            } if self.production
                && game
                    .as_deref()
                    .is_some_and(|j| j.replaying() && !j.complete)
                && *k == Scancode::Space =>
            {
                if *repeat || !self.focused {
                    return;
                }
                if let (Some(a), Some(j)) = (audio, game.as_deref_mut()) {
                    self.nav.cancel_input();
                    self.transport.toggle(a, j, received);
                    self.lanes.clear();
                }
                return;
            }
            Event::KeyDown {
                scancode: Some(Scancode::Space),
                ..
            } if self.production && self.nav.menu_active() => return,
            Event::KeyDown {
                scancode: Some(k),
                timestamp,
                repeat,
                ..
            } if !self.ui_mode => {
                if let Some(lane) = self.keys.iter().position(|v| v == k) {
                    if self.production
                        && (!self.focused
                            || !self.transport.accepts_input()
                            || game.as_deref().is_some_and(|j| j.complete)
                            || audio.is_some_and(|a| {
                                !a.position_at(*timestamp).is_some_and(|(_, _, p)| p)
                            }))
                    {
                        return;
                    }
                    if game.as_deref().is_some_and(|j| j.assisted()) {
                        return;
                    }
                    if !*repeat && self.lanes.press(lane, *timestamp) {
                        self.last_age_ms =
                            received.checked_sub(*timestamp).map(|ns| ns as f64 / 1e6);
                        m.input(*timestamp, received, lane, true, capture);
                        if let Some(a) = audio {
                            if let Some(j) = game.as_deref_mut() {
                                j.input(a, *timestamp, lane, true);
                            } else {
                                a.send(Command::Hit {
                                    event_ns: *timestamp,
                                    lane,
                                });
                            }
                        }
                    }
                    return; // DFJK never reaches egui in gameplay input mode.
                }
            }
            Event::KeyUp {
                scancode: Some(k),
                timestamp,
                ..
            } if !self.ui_mode => {
                if let Some(lane) = self.keys.iter().position(|v| v == k) {
                    if self.production && !self.transport.accepts_input() {
                        return;
                    }
                    if game.as_deref().is_some_and(|j| j.assisted()) {
                        return;
                    }
                    if self.lanes.0[lane].down {
                        self.lanes.release(lane);
                        m.input(*timestamp, received, lane, false, capture);
                        if let (Some(a), Some(j)) = (audio, game.as_deref_mut()) {
                            j.input(a, *timestamp, lane, false);
                        }
                    }
                    return;
                }
            }
            Event::TextInput { .. } | Event::TextEditing { .. } if !self.ui_mode => return,
            _ => {}
        }
        // All text/focus/clipboard handling stays in the adapter in UI mode.
        let _ = g.on_event(&e);
    }
}

/// A completed attempt is persisted at most once for its current audio epoch.
/// Retry/seek still wait for Game's existing epoch acknowledgement.
struct AttemptResults {
    status: Option<scores::SaveStatus>,
    epoch: Option<u64>,
    bins: [usize; 19],
    history: Option<Result<Vec<scores::Ranked>, String>>,
}
impl AttemptResults {
    fn needs_record(&self, epoch: Option<u64>) -> bool {
        self.status.is_none() || self.epoch != epoch
    }
}

pub(super) enum Step {
    Continue,
    Finished,
}

/// Owns one song (or a synthetic lab run). `attempt` holds the judgment engine,
/// journal, feedback and replay cursor; Retry resets it on the audio epoch,
/// without recreating the audio stream, background or compiled chart.
/// `finish` must run before the renderer is destroyed, even after a step error.
#[must_use = "finish a started session before destroying its renderer"]
pub(super) struct Session {
    policy: RunPolicy,
    entry: Option<(ChartEntry, ui::qds::theme::Theme)>,
    driver: String,
    renderer: String,
    loaded: Option<LoadedChart>,
    scroll_index: Option<scroll::ScrollIndex>,
    msd: Option<Result<[f32; 8], String>>,
    settings: Settings,
    options: Options,
    feedback_mode: feedback::Mode,
    vsync_status: String,
    input: Input,
    overlay_key: Scancode,
    display: performance::DisplayInfo,
    overlay_stats: metrics::OverlayStats,
    text_input_active: bool,
    metrics: Metrics,
    attempt: Option<game::Game>,
    background: Option<background::Background>,
    audio: Option<Audio>,
    native_texture: Option<OwnedTexture>,
    audio_snapshot: Snapshot,
    audio_rate: f64,
    music_volume: f32,
    hit_volume: f32,
    playing: bool,
    started: Instant,
    last_frame: Option<Instant>,
    sim_seconds: f64,
    sim_clock: Instant,
    text: String,
    redraw: bool,
    next_repaint: Instant,
    stats: (f64, f64, f64, f64),
    last_stats: Instant,
    audio_failed: bool,
    theme_pending: bool,
    replay_controls: ui::gameplay::ReplayControls,
    was_results: bool,
    tracker: Option<analytics::Tracker>,
    fallback_theme: ui::qds::theme::Theme,
    result_art: Option<ui::preview::ResultArt>,
    results: AttemptResults,
}

impl Session {
    /// None means a Library replay was rejected and its error already toasted.
    pub(super) fn start(
        mut request: SessionRequest,
        g: &mut EguiCanvas,
        driver: &str,
        entry: Option<(&ChartEntry, &Options, &ui::qds::theme::Theme)>,
        score_store: Option<&mut scores::Store>,
        result_art: Option<ui::preview::ResultArt>,
        navigation: ui::navigation::preferences::Preferences,
        toasts: &mut ui::qds::toast::Toasts,
    ) -> Result<Option<Self>, String> {
        let chart_index = request.chart_index();
        let audio_rate = request.effective_rate();
        let offset_ms = request.effective_offset();
        let autoplay = matches!(&request.mode, PlayMode::Autoplay);
        let replaying = matches!(&request.mode, PlayMode::Replay(_));
        let loaded = if let Some((c, _, _)) = entry {
            Some(c.load()?)
        } else {
            request
                .chart_path()
                .map(Simfile::open)
                .transpose()?
                .as_ref()
                .map(|f| f.compile(chart_index))
                .transpose()?
        };
        let scroll_index = loaded.as_ref().map(scroll::ScrollIndex::new);
        if let Some(c) = loaded.as_ref() {
            if request.music.is_none() {
                request.music = c.music.clone();
            }
            if request.music.is_none() {
                return Err("chart has no MUSIC tag; specify --music FILE".into());
            }
            if request.buffer.is_none() {
                request.buffer = Some(128);
            }
            println!(
                "{} {} / {} | {} | {} | {} notes",
                terminal::stdout().paint(TermStyle::Heading, "Chart:"),
                c.title,
                c.artist,
                c.info.index,
                c.info.difficulty,
                c.chart.notes().len()
            );
        }
        // Compute once before audio/SDL starts, never in an audio callback or frame loop.
        let msd = if let Some((c, _, _)) = entry {
            c.msd.as_ref().map(|table| table.at_rate(audio_rate as f32))
        } else {
            loaded.as_ref().map(|c| {
                Calculator::new()
                    .and_then(|calc| calc.calculate(c))
                    .and_then(|table| table.at_rate(audio_rate as f32))
            })
        };
        match &msd {
            Some(Ok(scores)) => {
                let p = terminal::stdout();
                println!(
                    "{} | {} | {}",
                    p.paint(TermStyle::Heading, "MinaCalc v527"),
                    p.paint(TermStyle::Numeric, format_args!("{audio_rate:.2}x")),
                    SKILLSETS
                        .iter()
                        .zip(scores)
                        .map(|(k, v)| format!(
                            "{k}={}",
                            p.paint(TermStyle::Numeric, format_args!("{v:.2}"))
                        ))
                        .collect::<Vec<_>>()
                        .join(" | ")
                );
            }
            Some(Err(e)) => eprintln!(
                "{} {e}",
                terminal::stderr()
                    .paint(TermStyle::Warning, "MSD unavailable (gameplay continues):")
            ),
            None => {}
        }
        let mut settings = Settings::default();
        let production = request.production();
        // Opt-in UI preview only; do not interfere with capture or automated tests.
        let preview_results = !replaying
            && production
            && request.capture.output.is_none()
            && !request.capture.exit_on_complete
            && std::env::var_os("QUATRILL_DEBUG_RESULTS").as_deref()
                == Some(std::ffi::OsStr::new("1"));
        let mut options = entry.map(|(_, o, _)| o.clone()).unwrap_or_default();
        if let Some(path) = request.capture.options.as_ref() {
            let text =
                std::fs::read_to_string(path).map_err(|e| format!("Capture options: {e}"))?;
            options =
                toml::from_str::<Options>(&text).map_err(|e| format!("Capture options: {e}"))?;
            options.normalize();
        }
        let timing = if replaying {
            timing::TimingContext::recorded(offset_ms, options.visual_offset_ms)
        } else {
            timing::TimingContext::live(
                offset_ms,
                request.song_offset_ms,
                options.visual_offset_ms,
                audio_rate,
            )
        };
        let offset_ms = timing.effective_ms();
        if let Some(x) = request.xmod {
            options.xmod = true;
            options.x_multiplier = x;
        }
        let feedback_mode = match std::env::var("QUATRILL_FEEDBACK_MODE") {
            Ok(v) => feedback::Mode::parse(&v)
                .ok_or("QUATRILL_FEEDBACK_MODE must be H0, H1, H2 or H3")?,
            Err(std::env::VarError::NotPresent) => options.feedback_mode(),
            Err(e) => return Err(e.to_string()),
        };
        options.apply(&mut settings);
        settings.production = production;
        (settings.vsync, settings.fps_limit) = request.presentation.resolve(&options);
        settings.animate = !request.idle();
        let vsync_status = match set_vsync(g, settings.vsync) {
            Ok(()) => format!("requested {}: accepted", settings.vsync),
            Err(e) => format!("request failed: {e}"),
        };
        let renderer = g.painter.canvas.renderer_name.to_string();
        println!(
            "{} {} | feedback={feedback_mode:?} | video={driver} renderer={renderer} | {vsync_status}",
            terminal::stdout().paint(TermStyle::Heading, "Quatrill"),
            env!("CARGO_PKG_VERSION")
        );
        let mut input = Input {
            library_session: entry.is_some(),
            production,
            unattended: request.capture.unattended
                && production
                && autoplay
                && request.capture.output.is_some()
                && request.capture.seconds.is_some(),
            keys: options.bindings()?,
            ..Default::default()
        };
        input.nav.configure(navigation);
        let overlay_key = performance::shortcut(&input.keys);
        println!(
            "{} {overlay_key:?} (off by default)",
            terminal::stdout().paint(TermStyle::Muted, "Performance overlay:")
        );
        let display = performance::DisplayInfo::query(g);
        let overlay_stats = metrics::OverlayStats::default();
        let text_input_active = false;
        let metrics = Metrics::default();
        let capture = request.capture.output.is_some();
        let mut game = loaded.as_ref().map(|c| {
            game::Game::with_timing(
                &c.chart,
                audio_rate,
                autoplay || preview_results,
                timing,
                feedback_mode,
                options.hit_sound.enabled(),
            )
        });
        if let PlayMode::Replay(record) = std::mem::take(&mut request.mode) {
            let chart = &loaded.as_ref().ok_or("Replay requires a chart")?.chart;
            let prepared = record.prepare(chart).and_then(|r| {
                game.as_mut()
                    .ok_or_else(|| "Replay requires a game".to_string())?
                    .set_replay(r)
            });
            if let Err(e) = prepared {
                if entry.is_some() {
                    toasts.session_error("Unable to open replay.", &e);
                    return Ok(None);
                }
                return Err(e);
            }
        }
        if preview_results {
            if let Some(j) = game.as_mut() {
                j.preview_results()?;
            }
        }
        // Resolve the song-level background only when entering real gameplay. Start
        // image decoding before audio initialization; neither decoder touches CPAL.
        let background = if production && !preview_results {
            let path = entry
                .map(|(c, _, _)| c.simfile.as_path())
                .or(request.chart_path());
            let plan = if options.background_brightness > 0.0 {
                path.and_then(
                    |p| match Simfile::open(p).and_then(|s| s.background_plan()) {
                        Ok(plan) => Some(plan),
                        Err(e) => {
                            eprintln!(
                                "{} {e}",
                                terminal::stderr()
                                    .paint(TermStyle::Warning, "Quatrill background:")
                            );
                            None
                        }
                    },
                )
                .unwrap_or_default()
            } else {
                Default::default()
            };
            Some(background::Background::new(
                plan,
                options.background_brightness,
                options.background_video,
            ))
        } else {
            None
        };
        let audio = if request.audio_enabled() && !preview_results {
            let source = match &request.music {
                Some(path) => Source::decode(path)?,
                None => Source::Metronome,
            };
            if let Some(j) = game.as_mut() {
                if let Some(d) = source.duration() {
                    j.end = j.end.max(d);
                }
            }
            let a = if let Some(j) = game.as_ref() {
                Audio::open_range(
                    source,
                    request.buffer,
                    audio_rate,
                    ticks_ns,
                    request.capture.output.as_deref(),
                    j.start,
                    Some(j.end),
                )?
            } else {
                Audio::open(
                    source,
                    request.buffer,
                    audio_rate,
                    ticks_ns,
                    request.capture.output.as_deref(),
                )?
            };
            println!(
                "{} {} | duration={:?}",
                terminal::stdout().paint(TermStyle::Heading, "Audio:"),
                a.description,
                a.duration
            );
            let volume =
                if options.hit_sound.enabled() && (loaded.is_none() || feedback_mode.audio()) {
                    options.hit_volume
                } else {
                    0.0
                };
            a.send(Command::HitVolume(volume));
            a.send(Command::MusicVolume(options.music_volume));
            Some(a)
        } else {
            None
        };
        // Texture test: build once on exactly the same SDL renderer used by egui.
        let creator = g.painter.canvas.texture_creator();
        let native_texture = if production {
            None
        } else {
            let mut native_texture = OwnedTexture::new(
                creator
                    .create_texture_streaming(sdl3::pixels::PixelFormat::RGBA32, 64, 64)
                    .map_err(|e| e.to_string())?,
            );
            let mut checker = vec![0u8; 64 * 64 * 4];
            for y in 0..64 {
                for x in 0..64 {
                    let color = if (x / 16 + y / 16) % 2 == 0 {
                        [79, 124, 158, 255]
                    } else {
                        [26, 47, 67, 255]
                    };
                    let i = (y * 64 + x) * 4;
                    checker[i..i + 4].copy_from_slice(&color);
                }
            }
            native_texture
                .get_mut()
                .update(None, &checker, 64 * 4)
                .map_err(|e| e.to_string())?;
            Some(native_texture)
        };
        drop(creator);
        let audio_snapshot = Snapshot::default();
        let music_volume = options.music_volume;
        let hit_volume =
            if options.hit_sound.enabled() && (loaded.is_none() || feedback_mode.audio()) {
                options.hit_volume
            } else {
                0.0
            };
        let playing = true;
        let started = Instant::now();
        let last_frame: Option<Instant> = None;
        let sim_seconds = 0.0_f64;
        let sim_clock = Instant::now();
        let text = String::new();
        let redraw = true;
        let next_repaint = Instant::now();
        let stats = (0.0, 0.0, 0.0, 0.0);
        let last_stats = Instant::now();
        let audio_failed = false;
        let theme_pending = production;
        let mut saved_result: Option<scores::SaveStatus> = None;
        toasts.hide_active();
        let replay_controls = ui::gameplay::ReplayControls::new();
        let was_results = false;
        let result_epoch = None;
        let mut result_bins = [0; 19];
        let mut result_history: Option<Result<Vec<scores::Ranked>, String>> = None;
        if preview_results {
            // No score write, audio device, music decode, or video decoder.
            saved_result = Some(scores::SaveStatus::Preview);
            if let Some(j) = game.as_ref() {
                result_bins = ui::results::timing_bins(j);
            }
            result_history = entry.map(|(c, _, _)| {
                score_store
                    .as_deref()
                    .ok_or_else(|| "Score database unavailable".to_string())
                    .and_then(|store| store.top_five(&c.chart_id, audio_rate))
            });
        }
        // Only real manual Library attempts, never capture, replay or debug runs.
        let tracker = if production
            && !preview_results
            && !capture
            && score_store.is_some()
            && game.as_ref().is_some_and(|j| !j.assisted())
        {
            entry.and_then(|(c, _, _)| {
                scores::path().ok().map(|path| {
                    analytics::Tracker::new(
                        c,
                        audio_rate,
                        msd.as_ref().and_then(|r| r.as_ref().ok()).map(|v| v[0]),
                        path,
                    )
                })
            })
        } else {
            None
        };
        let fallback_theme = ui::qds::theme::builtins()
            .into_iter()
            .find(|t| t.id == "graphite")
            .expect("built-in Graphite");
        let entry = entry.map(|(c, _, t)| (c.clone(), t.clone()));
        Ok(Some(Self {
            policy: RunPolicy {
                capture: request.capture.output,
                seconds: request.capture.seconds,
                exit_on_complete: request.capture.exit_on_complete,
                chart: chart_index,
                offset_ms,
                autoplay,
            },
            entry,
            driver: driver.to_owned(),
            renderer,
            loaded,
            scroll_index,
            msd,
            settings,
            options,
            feedback_mode,
            vsync_status,
            input,
            overlay_key,
            display,
            overlay_stats,
            text_input_active,
            metrics,
            attempt: game,
            background,
            audio,
            native_texture,
            audio_snapshot,
            audio_rate,
            music_volume,
            hit_volume,
            playing,
            started,
            last_frame,
            sim_seconds,
            sim_clock,
            text,
            redraw,
            next_repaint,
            stats,
            last_stats,
            audio_failed,
            theme_pending,
            replay_controls,
            was_results,
            tracker,
            fallback_theme,
            result_art,
            results: AttemptResults {
                status: saved_result,
                epoch: result_epoch,
                bins: result_bins,
                history: result_history,
            },
        }))
    }

    // Only the isolated developer scenario calls these. Ordinary autoplay
    // and real player focus/transport semantics remain unchanged.
    pub(super) fn benchmark_enable(&mut self) {
        self.input.unattended = true;
    }
    pub(super) fn benchmark_tick(&mut self, stage: &mut u8) -> Result<(), String> {
        if self.input.exit.is_some() {
            return Err("scenario session interrupted".into());
        }
        let (Some(a), Some(j)) = (self.audio.as_ref(), self.attempt.as_mut()) else {
            return Err("scenario needs audio and chart".into());
        };
        if !j.autoplay() {
            return Err("scenario must be unranked autoplay".into());
        }
        if self.audio_snapshot.stream_errors != 0
            || self.audio_snapshot.clock_drops != 0
            || self.audio_snapshot.command_drops != 0
            || self.audio_snapshot.hit_drops != 0
        {
            return Err("scenario audio errors or drops".into());
        }
        let now = ticks_ns();
        if j.complete && !j.restart_pending {
            if *stage != 4 {
                return Err("scenario completed before transport exercise".into());
            }
            if self.results.status.is_some() {
                if !matches!(&self.results.status, Some(scores::SaveStatus::Autoplay))
                    || j.engine.score.judged_heads == 0
                {
                    return Err("scenario did not complete an unranked attempt".into());
                }
                *stage = 5;
                self.input.leave();
            }
            return Ok(());
        }
        match *stage {
            0 if self.started.elapsed().as_secs_f64() >= 1.5
                && self.input.transport == Transport::Running =>
            {
                self.input.transport.pause(a, j, now);
                if self.input.transport == Transport::Pausing {
                    *stage = 1;
                }
            }
            1 if self.input.transport == Transport::Paused => {
                self.input.transport.toggle(a, j, now);
                if matches!(self.input.transport, Transport::Countdown { .. }) {
                    *stage = 2;
                }
            }
            2 if self.input.transport == Transport::Running => {
                self.input.transport.retry(a, j, now);
                if matches!(self.input.transport, Transport::Restarting { .. }) {
                    *stage = 3;
                }
            }
            3 if self.input.transport == Transport::Running && !j.restart_pending => *stage = 4,
            _ => {}
        }
        Ok(())
    }
    pub(super) fn set_initial_focus(&mut self, focused: bool) {
        self.input.focused = focused;
    }

    fn track(&mut self, score_store: Option<&mut scores::Store>) {
        if let (Some(t), Some(j), Some(a), Some(store)) = (
            self.tracker.as_mut(),
            self.attempt.as_ref(),
            self.audio.as_ref(),
            score_store,
        ) {
            t.poll(
                j,
                a,
                self.input.transport,
                self.input.focused && self.input.exit.is_none(),
                ticks_ns(),
                store,
            );
        }
    }

    /// Exactly one iteration of the existing session loop, including its
    /// current wait/present policy, executed through the application frame driver.
    pub(super) fn step(
        &mut self,
        g: &mut EguiCanvas,
        driver: &mut FrameDriver<'_>,
        mut score_store: Option<&mut scores::Store>,
        toasts: &mut ui::qds::toast::Toasts,
    ) -> Result<Step, String> {
        let production = self.input.production;
        let capture = self.policy.capture.is_some();
        if self.input.exit.is_some()
            || self
                .policy
                .seconds
                .is_some_and(|s| self.started.elapsed().as_secs_f64() >= s)
        {
            return Ok(Step::Finished);
        }
        let frame_start = Instant::now();
        if let Some(a) = self.audio.as_mut() {
            let polled = a.poll(ticks_ns());
            match polled {
                Ok(s) => self.audio_snapshot = s,
                Err(e) => {
                    self.audio_failed = true;
                    return Err(e);
                }
            }
            // Results already saved are not invalidated by a later device loss.
            // Retry/seek returns to the active-session check on the next frame.
            if self
                .attempt
                .as_ref()
                .is_some_and(|j| !j.complete || j.restart_pending)
            {
                if let Err(e) = a.check_health(ticks_ns()) {
                    self.audio_failed = true;
                    return Err(format!(
                        "{e} Play interrupted; check the audio device and retry."
                    ));
                }
            }
        }
        self.track(score_store.as_deref_mut());
        if production {
            if let (Some(a), Some(j)) = (self.audio.as_ref(), self.attempt.as_mut()) {
                let now = ticks_ns();
                if !self.input.focused && !self.input.unattended {
                    self.input.transport.pause(a, j, now);
                }
                if let Some(cmd) = self.input.transport.observe(a.position_at(now), now) {
                    a.send(cmd);
                }
                if !self.input.focused && !self.input.unattended {
                    self.input.transport.pause(a, j, now);
                }
            }
        }
        self.track(score_store.as_deref_mut());
        // When idle, block waiting for OS events or egui's scheduled repaint.
        let pulse_active = self
            .input
            .lanes
            .0
            .iter()
            .any(|l| pulse(ticks_ns(), l.last_press_ns, 125.0) > 0.0);
        if !self.settings.animate
            && !pulse_active
            && !self.redraw
            && Instant::now() < self.next_repaint
        {
            let timeout = self
                .next_repaint
                .saturating_duration_since(Instant::now())
                .min(Duration::from_millis(200));
            if let Some(e) = driver.wait_event(timeout) {
                self.input.event(
                    e,
                    g,
                    &mut self.metrics,
                    capture,
                    self.audio.as_ref(),
                    self.attempt.as_mut(),
                );
                self.redraw = true;
            }
            self.last_frame = None;
            driver.reset_pacer();
            self.metrics.clear_recent();
            self.overlay_stats = Default::default();
            return Ok(Step::Continue);
        }
        let overlay_before = self.input.performance;
        while let Some(e) = driver.poll_event() {
            self.input.event(
                e,
                g,
                &mut self.metrics,
                capture,
                self.audio.as_ref(),
                self.attempt.as_mut(),
            );
            self.track(score_store.as_deref_mut());
            if self.input.exit.is_some() {
                break;
            }
        }
        if self.input.exit.is_some() {
            return Ok(Step::Finished);
        }
        if overlay_before != self.input.performance {
            self.overlay_stats = Default::default();
            self.last_stats = Instant::now();
            if self.input.performance {
                self.display = performance::DisplayInfo::query(g);
            }
        }
        if self.input.restarted {
            self.playing = true;
            self.input.restarted = false;
        }
        if self.input.toggle_pause {
            self.input.toggle_pause = false;
            if let Some(a) = self.audio.as_ref() {
                self.playing = !self.playing;
                if let Some(j) = self.attempt.as_mut() {
                    j.clear(a, ticks_ns());
                    self.input.lanes.clear();
                }
                a.send(Command::Playing(self.playing));
            }
        }
        if self.advance_attempt(score_store.as_deref_mut(), toasts)? {
            return Ok(Step::Finished);
        }
        let showing_results = production
            && self
                .attempt
                .as_ref()
                .is_some_and(|j| j.complete && !j.restart_pending);
        if showing_results != self.was_results {
            driver.reset_pacer();
            self.metrics.clear_recent();
            self.overlay_stats = Default::default();
            if !showing_results {
                toasts.hide_active();
            }
            self.last_stats = Instant::now();
            self.was_results = showing_results;
        }
        let interval = self
            .last_frame
            .map(|t| frame_start.duration_since(t).as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        self.last_frame = Some(frame_start);
        let delta = frame_start.duration_since(self.sim_clock).as_secs_f64();
        self.sim_clock = frame_start;
        if self.settings.animate {
            if self.audio.is_some() {
                self.sim_seconds = self
                    .audio_snapshot
                    .song_seconds
                    .map(|s| {
                        self.attempt
                            .as_ref()
                            .map(|j| j.chart_seconds(s))
                            .unwrap_or(s)
                    })
                    .unwrap_or_else(|| {
                        self.attempt
                            .as_ref()
                            .map(|j| j.chart_seconds(j.start))
                            .unwrap_or(0.0)
                    });
            } else {
                self.sim_seconds += delta;
            }
        }
        let (ww, wh) = g.painter.canvas.window().size();
        let (pw, ph) = match g.painter.canvas.output_size() {
            Ok(v) => v,
            Err(e) => {
                return Err(e.to_string());
            }
        };
        if pw == 0 || ph == 0 {
            driver.sleep(Duration::from_millis(50));
            self.last_frame = None;
            driver.reset_pacer();
            self.metrics.clear_recent();
            self.overlay_stats = Default::default();
            return Ok(Step::Continue);
        }
        if ((self.input.performance && !showing_results) || !production)
            && self.last_stats.elapsed() >= Duration::from_millis(250)
        {
            if !production {
                self.stats = self.metrics.summary();
            }
            if self.input.performance {
                let new_display = performance::DisplayInfo::query(g);
                if new_display.target_ms(self.settings.fps_limit)
                    != self.display.target_ms(self.settings.fps_limit)
                {
                    self.metrics.clear_recent();
                }
                self.display = new_display;
                self.overlay_stats = self
                    .metrics
                    .overlay(self.display.target_ms(self.settings.fps_limit));
            }
            self.last_stats = Instant::now();
        }
        let old_vsync = self.settings.vsync;
        let old_fps = self.settings.fps_limit;
        let old_mode = self.input.ui_mode;
        g.run(|ctx| {
            self.draw_ui(
                ctx,
                score_store.as_deref_mut(),
                toasts,
                showing_results,
                (ww, wh),
                (pw, ph),
            )
        });
        if old_mode != self.input.ui_mode {
            self.input.lanes.clear();
            if let (Some(a), Some(j)) = (self.audio.as_ref(), self.attempt.as_mut()) {
                j.clear(a, ticks_ns());
            }
        }
        if self.text_input_active != self.input.ui_mode {
            // Start/stop SDL text events explicitly for the debug input mode.
            let raw = g.painter.canvas.window().raw();
            unsafe {
                if self.input.ui_mode {
                    sdl3::sys::keyboard::SDL_StartTextInput(raw);
                } else {
                    sdl3::sys::keyboard::SDL_StopTextInput(raw);
                }
            }
            self.text_input_active = self.input.ui_mode;
        }
        self.track(score_store.as_deref_mut());
        if old_vsync != self.settings.vsync {
            self.vsync_status = match set_vsync(g, self.settings.vsync) {
                Ok(()) => format!("requested {}: accepted", self.settings.vsync),
                Err(e) => format!("request failed: {e}"),
            };
            self.display = performance::DisplayInfo::query(g);
        }
        if old_vsync != self.settings.vsync || old_fps != self.settings.fps_limit {
            driver.reset_pacer();
            self.metrics.clear_recent();
            self.overlay_stats = Default::default();
        }
        // One clear, SDL game pass, SDL texture, egui pass, ONE present.
        g.clear([23, 29, 40, 255]);
        let mut note_render_ms = None;
        if !(production
            && self
                .attempt
                .as_ref()
                .is_some_and(|j| j.complete && !j.restart_pending))
        {
            if let Some(bg) = self.background.as_mut() {
                // Raw audio source time (not chart offset or wall time); epoch resets video on retry.
                let clock = self.audio.as_ref().and_then(|a| a.song_at(ticks_ns()));
                if let Err(e) = bg.draw(&mut g.painter.canvas, clock, pw, ph) {
                    eprintln!(
                        "{} {e}",
                        terminal::stderr()
                            .paint(TermStyle::Warning, "Quatrill background disabled:")
                    );
                    bg.disable();
                }
            }
            // Sample the already-polled audio clock immediately before drawing notes.
            // No additional audio poll, engine update, offset change or extrapolation.
            let render_ns = ticks_ns();
            let render_seconds = if production && self.input.transport.accepts_input() {
                self.audio
                    .as_ref()
                    .and_then(|a| a.position_at(render_ns))
                    .filter(|(_, epoch, playing)| *playing && *epoch == self.audio_snapshot.epoch)
                    .map(|(s, _, _)| {
                        self.attempt
                            .as_ref()
                            .map(|j| j.chart_seconds(s))
                            .unwrap_or(s)
                    })
                    .unwrap_or(self.sim_seconds)
            } else {
                self.sim_seconds
            };
            // Only note rendering sees visual correction; HUD, replay seek and MV retain the original clocks.
            let viewing_rate = if self.attempt.as_ref().is_some_and(|j| j.replaying()) {
                self.audio_rate * self.replay_controls.speed
            } else {
                self.audio_rate
            };
            let render_seconds = self.attempt.as_ref().map_or(render_seconds, |j| {
                j.timing.render_seconds(render_seconds, viewing_rate)
            });
            let note_render_start = capture.then(Instant::now);
            if let Err(e) = render::draw(
                &mut g.painter.canvas,
                &self.settings,
                &self.input.lanes,
                render_seconds,
                render_ns,
                self.loaded.as_ref().zip(self.scroll_index.as_ref()),
                self.audio_rate,
                self.attempt.as_ref().map(|j| (&j.engine, &j.feedback)),
                !production || self.input.transport.accepts_input(),
            ) {
                return Err(e);
            }
            note_render_ms = note_render_start.map(|start| start.elapsed().as_secs_f64() * 1000.0);
        }
        if let Some(texture) = self.native_texture.as_ref() {
            if let Err(e) = g.painter.canvas.copy(
                texture.get(),
                None::<FRect>,
                FRect::new(pw as f32 - 52.0, 8.0, 44.0, 44.0),
            ) {
                return Err(e.to_string());
            }
        }
        let (present_start, end) = driver.present(g);
        if capture || (self.input.performance && !showing_results) || !production {
            self.metrics.push(
                Frame {
                    elapsed_ms: self.started.elapsed().as_secs_f64() * 1000.0,
                    interval_ms: interval,
                    work_ms: present_start.duration_since(frame_start).as_secs_f64() * 1000.0,
                    present_ms: end.duration_since(present_start).as_secs_f64() * 1000.0,
                    note_render_ms,
                },
                capture,
            );
        }
        self.redraw =
            old_mode != self.input.ui_mode || old_vsync != self.settings.vsync || pulse_active;
        self.next_repaint = end
            + g.repaint_delay().min(if self.audio.is_some() {
                Duration::from_millis(100)
            } else {
                Duration::from_secs(3600)
            });
        if production
            && self
                .attempt
                .as_ref()
                .is_some_and(|j| j.complete && !j.restart_pending)
        {
            driver.reset_pacer();
            if let Some(wait) = Duration::from_millis(16).checked_sub(frame_start.elapsed()) {
                driver.sleep(wait);
            }
        } else if self.settings.animate || pulse_active {
            driver.pace(frame_start, self.settings.fps_limit);
        } else {
            driver.reset_pacer();
        }
        Ok(Step::Continue)
    }

    /// Advance judgment from the audio clock, then persist a newly completed
    /// attempt. This boundary still checks health both before and after update.
    fn advance_attempt(
        &mut self,
        mut score_store: Option<&mut scores::Store>,
        toasts: &mut ui::qds::toast::Toasts,
    ) -> Result<bool, String> {
        let production = self.input.production;
        let entry = self.entry.as_ref().map(|(c, t)| (c, t));
        if let (Some(a), Some(j)) = (self.audio.as_ref(), self.attempt.as_mut()) {
            let active = !j.complete || j.restart_pending;
            // A backend failure may arrive during event dispatch. Check again
            // before engine advancement and before accepting a new result.
            if active {
                if let Err(e) = a.check_health(ticks_ns()) {
                    self.audio_failed = true;
                    return Err(format!(
                        "{e} Play interrupted; check the audio device and retry."
                    ));
                }
            }
            let feedback_active = !production || self.input.transport.accepts_input();
            j.update(a, ticks_ns(), feedback_active);
            if active && j.complete {
                if let Err(e) = a.check_health(ticks_ns()) {
                    j.complete = false;
                    self.audio_failed = true;
                    return Err(format!(
                        "{e} Play interrupted; check the audio device and retry."
                    ));
                }
            }
            if let (Some(t), Some(store)) = (self.tracker.as_mut(), score_store.as_deref_mut()) {
                t.poll(
                    j,
                    a,
                    self.input.transport,
                    self.input.focused && self.input.exit.is_none(),
                    ticks_ns(),
                    store,
                );
            }
            // Also clear while the clock is unavailable or awaiting a new epoch.
            if !feedback_active {
                j.clear_feedback();
            }
            if j.assisted() {
                for lane in 0..4 {
                    self.input.lanes.0[lane].down = (!production
                        || self.input.transport.accepts_input())
                        && j.engine.key_down(lane);
                }
            }
            if !j.complete {
                self.results.status = None;
            }
            if j.complete && !j.restart_pending {
                self.playing = false;
                if production && self.results.needs_record(j.attempt_epoch()) {
                    let status = if let Some(status) = j.replay_status() {
                        status
                    } else if j.autoplay() {
                        scores::SaveStatus::Autoplay
                    } else if let (Some((c, _)), Some(store), Some(loaded)) =
                        (entry, score_store.as_deref_mut(), self.loaded.as_ref())
                    {
                        let attempt = self
                            .tracker
                            .as_mut()
                            .and_then(analytics::Tracker::completed);
                        let status = store
                            .save_with_attempt(
                                &c.chart_id,
                                &c.title,
                                &c.artist,
                                &c.difficulty,
                                &loaded.chart,
                                j,
                                self.audio_rate,
                                self.msd
                                    .as_ref()
                                    .and_then(|v| v.as_ref().ok())
                                    .map(|v| v[0]),
                                &self.options,
                                attempt.as_ref(),
                            )
                            .unwrap_or_else(scores::SaveStatus::Failed);
                        if !matches!(&status, scores::SaveStatus::Saved { .. }) {
                            if let Some(a) = attempt.as_ref() {
                                store.persist_attempt(a);
                            }
                        }
                        status
                    } else if entry.is_some() {
                        scores::SaveStatus::Failed("Score database unavailable".into())
                    } else {
                        scores::SaveStatus::Unranked
                    };
                    self.results.bins = ui::results::timing_bins(j);
                    self.results.history = entry.map(|(c, _)| {
                        score_store
                            .as_deref()
                            .ok_or_else(|| "Score database unavailable".to_string())
                            .and_then(|store| store.top_five(&c.chart_id, self.audio_rate))
                    });
                    if let Some(Err(e)) = &self.results.history {
                        toasts.error("Unable to load score history.", e);
                    }
                    match &status {
                        scores::SaveStatus::Failed(e) => {
                            toasts.session_error("Score could not be saved.", e)
                        }
                        scores::SaveStatus::Replay {
                            verified: false, ..
                        } => toasts.session_error(
                            "Replay verification failed.",
                            "Recorded result does not match playback",
                        ),
                        _ => {}
                    }
                    self.results.epoch = j.attempt_epoch();
                    self.results.status = Some(status);
                }
                if self.policy.exit_on_complete {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Production HUD/results and the existing CLI lab controls share the
    /// same owned session. This is a UI pass, not another event loop.
    fn draw_ui(
        &mut self,
        ctx: &egui::Context,
        score_store: Option<&mut scores::Store>,
        toasts: &mut ui::qds::toast::Toasts,
        showing_results: bool,
        (ww, wh): (u32, u32),
        (pw, ph): (u32, u32),
    ) {
        let production = self.input.production;
        let overlay_key = self.overlay_key;
        let entry = self.entry.as_ref().map(|(c, t)| (c, t));
        let driver = &self.driver;
        let renderer = &self.renderer;
        let vsync_status = &self.vsync_status;
        if production {
            if self.theme_pending {
                if entry.is_none() {
                    ui::qds::theme::install_fonts(ctx);
                }
                ui::qds::theme::apply(ctx, entry.map(|(_, t)| t).unwrap_or(&self.fallback_theme));
                self.theme_pending = false;
            }
            if let (Some(c), Some(j)) = (self.loaded.as_ref(), self.attempt.as_ref()) {
                let rating = self
                    .msd
                    .as_ref()
                    .and_then(|v| v.as_ref().ok())
                    .map(|v| v[0]);
                if !self.input.focused {
                    self.replay_controls.clear_draft();
                }
                self.input.nav.sync(true, Some(j), self.input.transport);
                let actions = if j.complete && !j.restart_pending {
                    if let Some(art) = self.result_art.as_mut() {
                        art.poll(ctx);
                    }
                    ui::results::draw(
                        ctx,
                        entry.map(|(_, t)| t).unwrap_or(&self.fallback_theme),
                        c,
                        j,
                        self.audio_rate,
                        rating,
                        self.results
                            .status
                            .as_ref()
                            .unwrap_or(&scores::SaveStatus::Unranked),
                        &self.results.bins,
                        self.input.library_session,
                        entry.map(|(c, _)| c),
                        self.result_art.as_ref(),
                        self.results.history.as_ref(),
                        &mut self.input.nav,
                    )
                } else {
                    if let Some(art) = self.result_art.as_mut() {
                        art.suspend();
                    }
                    ui::gameplay::draw(
                        ctx,
                        c,
                        j,
                        &self.options,
                        self.audio_rate,
                        rating,
                        self.sim_seconds,
                        self.input.transport,
                        self.input.library_session,
                        entry.map(|(_, t)| t).unwrap_or(&self.fallback_theme),
                        &mut self.replay_controls,
                        &mut self.input.nav,
                    )
                };
                if actions.exit {
                    self.input.leave();
                }
                if actions.view_history {
                    if let Some(scores::SaveStatus::Saved { id, .. }) = self.results.status.as_ref()
                    {
                        self.input.exit = Some(SessionExit::Back { history: Some(*id) });
                    }
                }
                if let (Some(a), Some(j)) = (self.audio.as_ref(), self.attempt.as_mut()) {
                    if actions.watch_replay {
                        let prepared = (|| {
                            if a.position_at(ticks_ns()).is_none() {
                                return Err("Audio clock unavailable; try again".to_string());
                            }
                            let id = match self.results.status.as_ref() {
                                Some(scores::SaveStatus::Saved { id, .. }) => *id,
                                _ => return Err("No saved attempt".to_string()),
                            };
                            let chart_id =
                                &entry.ok_or("Replay requires a library chart")?.0.chart_id;
                            let record = score_store
                                .as_deref()
                                .ok_or("Score database unavailable")?
                                .replay(id, chart_id)?;
                            record.prepare(&c.chart).and_then(|r| j.set_replay(r))
                        })();
                        match prepared {
                            Ok(()) => {
                                self.input.transport.retry(a, j, ticks_ns());
                                self.input.lanes.clear();
                            }
                            Err(e) => toasts.session_error("Unable to open replay.", &e),
                        }
                    }
                    if actions.retry {
                        self.replay_controls.clear_draft();
                        self.input.transport.retry(a, j, ticks_ns());
                        self.input.lanes.clear();
                    }
                    if actions.toggle {
                        self.input.transport.toggle(a, j, ticks_ns());
                        self.input.lanes.clear();
                    }
                    if let Some(target) = actions.seek.filter(|_| self.input.focused) {
                        self.input.transport.seek(a, j, ticks_ns(), target);
                        self.input.lanes.clear();
                    }
                    if let Some(speed) = actions.replay_speed {
                        if j.replaying() && self.input.focused && self.input.transport.can_seek() {
                            if let Some(effective) =
                                ui::gameplay::viewing_rate(self.audio_rate, speed)
                            {
                                if a.try_send(Command::Rate(effective)) {
                                    self.replay_controls.speed = speed;
                                }
                            }
                        }
                    }
                }
            }
            if showing_results
                && self
                    .attempt
                    .as_ref()
                    .is_some_and(|j| j.complete && !j.restart_pending)
            {
                toasts.draw(ctx, entry.map(|(_, t)| t).unwrap_or(&self.fallback_theme));
            }
            if self.input.performance
                && !self
                    .attempt
                    .as_ref()
                    .is_some_and(|j| j.complete && !j.restart_pending)
            {
                performance::draw(
                    ctx,
                    entry.map(|(_, t)| t).unwrap_or(&self.fallback_theme),
                    &self.overlay_stats,
                    self.display,
                    self.settings.vsync,
                    self.settings.fps_limit,
                    renderer.as_str(),
                    overlay_key,
                    self.settings.width,
                );
            }
            return;
        }
        if self.input.performance {
            performance::draw(
                ctx,
                &self.fallback_theme,
                &self.overlay_stats,
                self.display,
                self.settings.vsync,
                self.settings.fps_limit,
                renderer.as_str(),
                overlay_key,
                self.settings.width,
            );
        }
        egui::Window::new("P1-R01 / Render Lab")
            .default_pos([12.0, 12.0])
            .default_width(290.0)
            .show(ctx, |ui| {
                ui.heading("Rendering foundation");
                if let Some(c) = self.loaded.as_ref() {
                    ui.label(&c.title);
                    ui.label(format!(
                        "{} | {} | {} notes",
                        c.artist,
                        c.info.difficulty,
                        c.chart.notes().len()
                    ));
                    if let Some(Ok(scores)) = &self.msd {
                        ui.label(format!("MSD {:.2} @ {:.2}x", scores[0], self.audio_rate));
                        ui.collapsing("MinaCalc skillsets", |ui| {
                            for (name, value) in SKILLSETS.iter().zip(scores) {
                                ui.label(format!("{name}: {value:.2}"));
                            }
                        });
                    } else if let Some(Err(e)) = &self.msd {
                        ui.small(format!("MSD unavailable: {e}"));
                    }
                    ui.monospace(format!(
                        "Beat {:.3} | Song {:.3}s",
                        c.beat_at(self.sim_seconds),
                        self.sim_seconds
                    ));
                    ui.small(format!(
                        "{}-style scroll; J4; offset {:+.1} ms",
                        if self.settings.xmod { "X" } else { "C" },
                        self.policy.offset_ms
                    ));
                    if self.policy.autoplay {
                        ui.heading("AUTOPLAY — UNRANKED");
                    }
                }
                ui.label(format!("Video: {driver} / renderer: {renderer}"));
                ui.label(format!("Window {ww}×{wh} | Output {pw}×{ph}"));
                ui.label(format!("DPI scale: {:.2}", ctx.pixels_per_point()));
                ui.monospace(format!(
                    "FPS {:.1} | p50 {:.2} ms\np95 {:.2} | p99 {:.2} ms",
                    self.stats.0, self.stats.1, self.stats.2, self.stats.3
                ));
                ui.small(vsync_status.as_str());
                ui.separator();
                ui.checkbox(&mut self.input.ui_mode, "UI input mode (F1)");
                ui.label(if self.input.ui_mode {
                    "UI mode: type or paste below"
                } else {
                    "GAME mode: press D F J K"
                });
                ui.add_enabled_ui(self.input.ui_mode, |ui| {
                    ui.text_edit_singleline(&mut self.text);
                });
                ui.small("Test text, IME, Ctrl+C / Ctrl+V; no lane events in UI mode.");
                ui.horizontal(|ui| {
                    for (i, k) in ["D", "F", "J", "K"].iter().enumerate() {
                        let l = self.input.lanes.0[i];
                        ui.label(format!(
                            "{k}:{} {}",
                            l.presses,
                            if l.down { "↓" } else { "·" }
                        ));
                    }
                });
                ui.label(format!(
                    "SDL event queue age: {}",
                    self.input
                        .last_age_ms
                        .map(|x| format!("{x:.3} ms"))
                        .unwrap_or_else(|| "—".into())
                ));
                ui.small("Not hardware input-to-display latency.");
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    for (style, label) in Style::CHOICES {
                        ui.selectable_value(&mut self.settings.style, style, label);
                    }
                });
                if self.loaded.is_some() {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut self.settings.xmod, false, "C-Mod");
                        ui.selectable_value(&mut self.settings.xmod, true, "X-Mod");
                    });
                }
                if self.settings.xmod {
                    ui.add(
                        egui::Slider::new(&mut self.settings.x_multiplier, 0.25..=10.0)
                            .text("X multiplier"),
                    );
                } else {
                    ui.add(
                        egui::Slider::new(&mut self.settings.speed, 150.0..=1200.0)
                            .text("Scroll px/s @720p"),
                    );
                }
                if self.loaded.is_none() {
                    ui.add(
                        egui::Slider::new(&mut self.settings.density, 2.0..=32.0).text("Rows/s"),
                    );
                }
                ui.add(
                    egui::Slider::new(&mut self.settings.width, 0.25..=0.55).text("Field width"),
                );
                ui.add(
                    egui::Slider::new(&mut self.settings.opacity, 0.0..=1.0).text("Field opacity"),
                );
                ui.add(
                    egui::Slider::new(&mut self.settings.intensity, 0.0..=1.0).text("Input pulse"),
                );
                ui.checkbox(&mut self.settings.reverse, "Reverse");
                if self.loaded.is_none() {
                    ui.checkbox(&mut self.settings.animate, "Animate synthetic chart");
                }
                ui.checkbox(&mut self.settings.vsync, "Request VSync");
                ui.add(
                    egui::Slider::new(&mut self.settings.fps_limit, 0..=360)
                        .text("FPS cap (0 = off)"),
                );
                if ui.button("Reset frame statistics").clicked() {
                    self.metrics.clear_recent();
                    self.stats = (0.0, 0.0, 0.0, 0.0);
                }
                if ui
                    .button(if entry.is_some() {
                        "Back to library"
                    } else {
                        "Quit"
                    })
                    .clicked()
                {
                    self.input.leave();
                }
                ui.small(if self.attempt.is_some() {
                    "DFJK: judged hit sounds; F1: UI mode; F2: retry; F3: pause"
                } else {
                    "DFJK triggers input sound, not judged hits."
                });
            });
        if let Some(a) = self.audio.as_ref() {
            egui::Window::new("P1-R02 / Audio Lab")
                .default_pos([850.0, 12.0])
                .default_width(300.0)
                .show(ctx, |ui| {
                    ui.small(&a.description);
                    ui.monospace(format!(
                        "Song time: {} | epoch {}",
                        self.audio_snapshot
                            .song_seconds
                            .map(|x| format!("{x:.3}s"))
                            .unwrap_or_else(|| "warming up".into()),
                        self.audio_snapshot.epoch
                    ));
                    ui.label(format!(
                        "Buffer: {} frames | lead {:.2} ms",
                        self.audio_snapshot.buffer_frames, self.audio_snapshot.playback_lead_ms
                    ));
                    ui.label(format!(
                        "Mapping residual: {:?} ms",
                        self.audio_snapshot.mapping_residual_ms
                    ));
                    ui.label(format!(
                        "Playback continuity residual: {:?} ms",
                        self.audio_snapshot.continuity_ms
                    ));
                    ui.label(format!(
                        "Last input-to-predicted-buffer: {:?} ms",
                        self.audio_snapshot.last_hit_ms
                    ));
                    ui.small("Estimates only; not measured DAC or acoustic latency.");
                    ui.label(format!(
                        "Callbacks {} | stream errors {}",
                        self.audio_snapshot.callbacks, self.audio_snapshot.stream_errors
                    ));
                    ui.label(format!(
                        "Queue drops: cmd {} / clock {} / hit {}",
                        self.audio_snapshot.command_drops,
                        self.audio_snapshot.clock_drops,
                        self.audio_snapshot.hit_drops
                    ));
                    ui.label(format!(
                        "Voice steals {} | clamped samples {}",
                        self.audio_snapshot.voice_steals, self.audio_snapshot.clipped_samples
                    ));
                    ui.horizontal(|ui| {
                        if ui
                            .button(if self.playing {
                                "Pause music"
                            } else {
                                "Resume music"
                            })
                            .clicked()
                        {
                            self.playing = !self.playing;
                            if let Some(j) = self.attempt.as_mut() {
                                j.clear(a, ticks_ns());
                                self.input.lanes.clear();
                            }
                            a.send(Command::Playing(self.playing));
                        }
                        if ui.button("Restart").clicked() {
                            self.playing = true;
                            if let Some(j) = self.attempt.as_mut() {
                                j.restart();
                                self.input.lanes.clear();
                            }
                            a.send(Command::Restart);
                        }
                    });
                    if self.attempt.is_none() {
                        if ui
                            .add(
                                egui::Slider::new(&mut self.audio_rate, 0.5..=2.0)
                                    .text("Music rate"),
                            )
                            .changed()
                        {
                            a.send(Command::Rate(self.audio_rate));
                        }
                    } else {
                        ui.label(format!(
                            "Rate: {:.2}x (fixed per attempt; --rate)",
                            self.audio_rate
                        ));
                    }
                    if ui
                        .add(
                            egui::Slider::new(&mut self.music_volume, 0.0..=1.0)
                                .text("Music volume"),
                        )
                        .changed()
                    {
                        a.send(Command::MusicVolume(self.music_volume));
                    }
                    if ui
                        .add(egui::Slider::new(&mut self.hit_volume, 0.0..=1.0).text("Hit volume"))
                        .changed()
                    {
                        a.send(Command::HitVolume(self.hit_volume));
                    }
                    ui.label("Hit sound: Percussive");
                });
        }
        if let Some(j) = self.attempt.as_ref() {
            let s = &j.engine.score;
            egui::Window::new(if j.complete {
                "Results"
            } else {
                "P1-R04 / Judgment"
            })
            .default_pos([12.0, 440.0])
            .default_width(275.0)
            .show(ctx, |ui| {
                if j.autoplay() {
                    ui.label("AUTOPLAY / UNRANKED");
                }
                ui.heading(format!(
                    "Wife3 {:.2}%",
                    if j.complete {
                        s.final_accuracy()
                    } else {
                        s.accuracy()
                    }
                ));
                ui.label(format!("Combo {} | Max {}", s.combo, s.max_combo));
                ui.label(format!("{} / {} heads", s.judged_heads, s.total_heads));
                if let Some(k) = j.last {
                    ui.heading(format!("{k:?}"));
                }
                for (name, n) in ["W1", "W2", "W3", "W4", "W5", "Miss"].iter().zip(s.counts) {
                    ui.label(format!("{name}: {n}"));
                }
                ui.label(format!("Held {} | Dropped {}", s.held, s.dropped));
                ui.label(format!(
                    "Mines hit {} | Avoided {}",
                    s.mines_hit, s.mines_avoided
                ));
                ui.small(format!(
                    "Late inputs {} | Clock rejects {}",
                    j.engine.late_edges, j.clock_rejected
                ));
                if j.complete {
                    if let Some(Ok(scores)) = &self.msd {
                        ui.label(format!(
                            "Chart MSD: {:.2} @ {:.2}x",
                            scores[0], self.audio_rate
                        ));
                    }
                    ui.label(format!(
                        "Grade: {} | Mean offset: {:?} ms",
                        s.grade(),
                        s.mean_offset_ms()
                    ));
                    ui.label("Chart complete. F2 restart or Esc quit.");
                }
            });
        }
    }

    /// Consume the session on every normal or error exit. The supplied canvas
    /// is the same live renderer used by start/step.
    pub(super) fn finish(
        mut self,
        g: &mut EguiCanvas,
        mut score_store: Option<&mut scores::Store>,
        mut result: Result<(), String>,
    ) -> Result<SessionExit, String> {
        // Do not advance accounting against a stale audio anchor after failure.
        // An open manual attempt is finalized as Interrupted below.
        if !self.audio_failed {
            self.track(score_store.as_deref_mut());
        }
        if let Some(art) = self.result_art.as_mut() {
            art.suspend();
        }
        let Self {
            mut tracker,
            attempt: game,
            input,
            mut audio,
            native_texture,
            mut background,
            policy,
            text_input_active,
            metrics,
            driver,
            renderer,
            vsync_status,
            settings,
            feedback_mode,
            audio_rate,
            hit_volume,
            options,
            ..
        } = self;
        let terminal = if result.is_err() {
            analytics::Outcome::Interrupted
        } else {
            analytics::Outcome::Abandoned
        };
        // Stop real-time media and input before waiting for background work or
        // attempting any fallible report writes. Capture failure cannot skip cleanup.
        if text_input_active {
            unsafe {
                sdl3::sys::keyboard::SDL_StopTextInput(g.painter.canvas.window().raw());
            }
        }
        if let Some(a) = audio.take() {
            if let Err(e) = a.finish(ticks_ns(), policy.capture.as_deref()) {
                if result.is_ok() {
                    result = Err(e);
                }
            }
        }
        drop(native_texture);
        let background_report = background
            .as_ref()
            .filter(|_| policy.capture.is_some())
            .map(|bg| bg.report());
        drop(background.take());
        if let (Some(t), Some(store)) = (tracker.as_mut(), score_store.as_deref_mut()) {
            t.end(terminal, store);
        }
        // Closing the checkpoint queue drains already accepted writes. The
        // terminal row is protected from late checkpoints by the storage UPSERT.
        drop(tracker.take());
        if let (Some(dir), Some(report)) = (policy.capture.as_ref(), background_report) {
            std::fs::write(dir.join("background-summary.txt"), report)
                .map_err(|e| e.to_string())?;
        }
        if let Some(dir) = policy.capture {
            metrics.write(&dir).map_err(|e| e.to_string())?;
            if let Some(j) = game.as_ref() {
                j.write(&dir)?;
            }
            let display = performance::DisplayInfo::query(g);
            std::fs::write(dir.join("environment.txt"),format!("actual_vsync={:?}\ndisplay_refresh_hz={:?}\nframe_pacer=absolute_deadline\nwork_ms_scope=full_loop_before_present\nnote_render_ms_scope=cpu_wall_time_render_draw_only\nvideo_driver={driver}\nrenderer={renderer}\nrequested_vsync={}\nvsync_status={vsync_status}\nfps_cap={}\nanimate={}\nunattended={}\nwindow_session={}\n",display.vsync,display.refresh_hz,settings.vsync,settings.fps_limit,settings.animate,input.unattended,std::env::var("XDG_SESSION_TYPE").unwrap_or_default())).map_err(|e|e.to_string())?;
            std::fs::write(dir.join("feedback-settings.txt"),format!("mode={feedback_mode:?}\nrate={audio_rate}\nchart_index={}\noffset_ms={}\nautoplay={}\nvisual_intensity={}\nhit_volume={}\nhit_sound={:?}\nscroll_speed={}\nxmod={}\nx_multiplier={}\nfield_width={}\nreverse={}\nstyle={:?}\nhud_animation={}\ndynamic_feedback={}\nbackground_video={}\nbackground_brightness={}\n",policy.chart,policy.offset_ms,policy.autoplay,settings.intensity,hit_volume,options.hit_sound,settings.speed,settings.xmod,settings.x_multiplier,settings.width,settings.reverse,settings.style,options.hud_animation,feedback_mode.dynamic(),options.background_video,options.background_brightness)).map_err(|e|e.to_string())?;
            println!(
                "{} {} ({} frames, {} lane events)",
                terminal::stdout().paint(TermStyle::Success, "Capture:"),
                dir.display(),
                metrics.captured.len(),
                metrics.input_events.len()
            );
        }
        result.map(|_| input.exit.unwrap_or(SessionExit::Quit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn completed_epoch_is_recorded_once_even_if_save_failed() {
        let mut results = AttemptResults {
            status: None,
            epoch: None,
            bins: [0; 19],
            history: None,
        };
        assert!(results.needs_record(Some(1)));
        results.epoch = Some(1);
        results.status = Some(scores::SaveStatus::Failed("test failure".into()));
        assert!(!results.needs_record(Some(1)));
        assert!(results.needs_record(Some(2)));
        results.status = None;
        assert!(results.needs_record(Some(1)));
    }
    #[test]
    fn exit_destination_depends_on_session_origin() {
        let mut input = Input::default();
        input.leave();
        assert_eq!(input.exit, Some(SessionExit::Quit));
        input.library_session = true;
        input.leave();
        assert_eq!(input.exit, Some(SessionExit::Back { history: None }));
    }
    #[test]
    fn session_owns_its_state_without_borrowing_the_source() {
        fn assert_owned<T: 'static>() {}
        assert_owned::<Session>();
    }
}
