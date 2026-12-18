//! R06-R1-D: one top-level driver for all interactive activities.
//! Each activity still controls the order of its own input, clock and draw
//! operations. The runtime owns the event queue, present and frame pacer.
use super::{
    activity::{Activity, ActivityStack, Kind},
    library::{BrowseFrame, BrowseState, BrowseStep, Launch},
    qds::toast::Toasts,
};
use crate::terminal::{self, Style as TermStyle};
use crate::{
    pacing::Pacer,
    replay, scores,
    session::{
        Session, SessionExit, Step,
        request::{PlayMode, Presentation, SessionRequest},
    },
    ui_canvas::EguiCanvas,
};
use egui_sdl3::sdl3::{
    self,
    event::{Event, WindowEvent},
};
use std::{
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant},
};

fn is_quit(e: &Event) -> bool {
    matches!(
        e,
        Event::Quit { .. }
            | Event::Window {
                win_event: WindowEvent::CloseRequested,
                ..
            }
    )
}

// Input already assigned to the outgoing activity must not become a hit or a
// command on the next activity. OS/window events still belong to the app.
fn retain_window_events(queue: &mut VecDeque<Event>) {
    queue.retain(|e| matches!(e, Event::Quit { .. } | Event::Window { .. }));
}

pub(crate) struct FrameDriver<'a> {
    events: &'a mut sdl3::EventPump,
    queued: VecDeque<Event>,
    pacer: Pacer,
    focused: bool,
    closing: bool,
}
impl<'a> FrameDriver<'a> {
    fn new(events: &'a mut sdl3::EventPump) -> Self {
        Self {
            events,
            queued: VecDeque::new(),
            pacer: Pacer::default(),
            focused: true,
            closing: false,
        }
    }
    fn observe(&mut self, event: &Event) {
        match event {
            Event::Window {
                win_event: WindowEvent::FocusLost | WindowEvent::Minimized,
                ..
            } => self.focused = false,
            Event::Window {
                win_event: WindowEvent::FocusGained,
                ..
            } => self.focused = true,
            _ => {}
        }
        self.closing |= is_quit(event);
    }
    pub(crate) fn collect_events(&mut self) {
        self.queued.extend(self.events.poll_iter());
    }
    pub(crate) fn next_queued(&mut self) -> Option<Event> {
        let event = self.queued.pop_front()?;
        self.observe(&event);
        Some(event)
    }
    pub(crate) fn poll_event(&mut self) -> Option<Event> {
        if let Some(event) = self.next_queued() {
            return Some(event);
        }
        let event = self.events.poll_iter().next()?;
        self.observe(&event);
        Some(event)
    }
    pub(crate) fn wait_event(&mut self, timeout: Duration) -> Option<Event> {
        if let Some(event) = self.next_queued() {
            return Some(event);
        }
        let event = self.events.wait_event_timeout(timeout)?;
        self.observe(&event);
        Some(event)
    }
    pub(crate) fn wait_browse(&mut self, wait: Duration) {
        if self.queued.is_empty() && !wait.is_zero() {
            // Do not observe the event until it is dispatched on the next step.
            self.queued.extend(
                self.events
                    .wait_event_timeout(wait.max(Duration::from_millis(1))),
            );
        }
    }
    pub(crate) fn reset_pacer(&mut self) {
        self.pacer.reset();
    }
    pub(crate) fn pace(&mut self, start: Instant, fps: u32) {
        self.pacer.wait(start, fps);
    }
    pub(crate) fn sleep(&self, duration: Duration) {
        std::thread::sleep(duration);
    }
    pub(crate) fn present(&self, g: &mut EguiCanvas) -> (Instant, Instant) {
        g.paint();
        let start = Instant::now();
        g.present();
        (start, Instant::now())
    }
    fn transition(&mut self) {
        retain_window_events(&mut self.queued);
        self.reset_pacer();
    }
    pub(super) fn focused(&self) -> bool {
        self.focused
    }
    pub(super) fn closing(&self) -> bool {
        self.closing || self.queued.iter().any(is_quit)
    }
}

/// There is one stack at runtime. A direct CLI session has no Library root,
/// no catalog, no preference store and no personal score database.
enum Root {
    Browse {
        screen: Box<BrowseState>,
        frame: BrowseFrame,
    },
    Direct {
        activities: ActivityStack<()>,
        toasts: Toasts,
    },
}

impl Presentation {
    fn restore(self, g: &mut EguiCanvas) {
        let _ = crate::set_vsync(g, self.vsync.unwrap_or(true));
    }
}

enum SessionProgress {
    Active,
    Ended(Result<SessionExit, String>),
}

// Identical step/finish path for direct CLI and library-launched gameplay.
fn drive_session<R>(
    stack: &mut ActivityStack<R>,
    g: &mut EguiCanvas,
    driver: &mut FrameDriver<'_>,
    mut store: Option<&mut scores::Store>,
    toasts: &mut Toasts,
) -> SessionProgress {
    let outcome = match stack.session_mut().expect("active session").step(
        g,
        driver,
        store.as_deref_mut(),
        toasts,
    ) {
        Ok(Step::Continue) if !driver.closing() => return SessionProgress::Active,
        Ok(_) => Ok(()),
        Err(e) => Err(e),
    };
    let session = stack.take_session().expect("active session");
    // Consume it before touching a parent or tearing down the renderer. This
    // is also the error path; an ordinary stack pop cannot discard a session.
    let result = (*session).finish(g, store, outcome);
    driver.transition();
    SessionProgress::Ended(result)
}

fn start_gameplay(
    screen: &mut BrowseState,
    launch: Launch,
    g: &mut EguiCanvas,
    video_driver: &str,
    presentation: Presentation,
    focused: bool,
) -> Result<Option<Session>, String> {
    let chart = launch.chart;
    let record: Option<replay::Record> = if let Some(id) = launch.replay_id {
        match screen
            .scores
            .as_ref()
            .ok_or("Score database unavailable".to_string())
            .and_then(|db| db.replay(id, &chart.chart_id))
        {
            Ok(record) => Some(record),
            Err(e) => {
                screen.error("Unable to open replay.", e);
                return Ok(None);
            }
        }
    } else {
        None
    };
    let mut request = SessionRequest::chart(chart.simfile.clone(), chart.chart_index);
    request.offset_ms = launch.options.offset_ms;
    request.song_offset_ms = launch.song_offset_ms;
    request.rate = launch.rate;
    request.music = chart.music.clone();
    request.presentation = presentation;
    request.mode = match record {
        Some(record) => PlayMode::Replay(record),
        None if launch.autoplay => PlayMode::Autoplay,
        None => PlayMode::Manual,
    };
    let theme = screen.theme().clone();
    let mut session = Session::start(
        request,
        g,
        video_driver,
        Some((&chart, &launch.options, &theme)),
        screen.scores.as_mut(),
        Some(launch.artwork),
        launch.navigation,
        &mut screen.toasts,
    )?;
    if let Some(session) = session.as_mut() {
        session.set_initial_focus(focused);
    }
    Ok(session)
}

fn should_quit_browse(closing: bool, result: &Result<SessionExit, String>) -> bool {
    closing || matches!(result, Ok(SessionExit::Quit))
}

fn resume_browse(
    screen: &mut BrowseState,
    g: &mut EguiCanvas,
    driver: &mut FrameDriver<'_>,
    presentation: Presentation,
) -> BrowseFrame {
    driver.transition();
    presentation.restore(g);
    screen.resume();
    screen.enter_browse(g)
}

/// Explicit root selection, shared by any launch frontend.
#[derive(Debug)]
pub(crate) struct ScenarioRequest {
    pub workspace: PathBuf,
    pub cycles: usize,
    pub idle: u64,
}
impl ScenarioRequest {
    // Never fall back to personal XDG directories or implicit Songs discovery.
    pub(crate) fn validate_before_sdl(&self) -> Result<(), String> {
        self.paths(true).map(|_| ())
    }
    fn paths(&self, require_fresh: bool) -> Result<(PathBuf, PathBuf), String> {
        let root = self.workspace.canonicalize().map_err(|e| e.to_string())?;
        for name in ["config", "data", "cache", "state"] {
            let path = root.join(name);
            let env = std::env::var_os(format!("XDG_{}_HOME", name.to_ascii_uppercase()))
                .map(PathBuf::from);
            if env.as_ref() != Some(&path)
                || path.canonicalize().ok().as_ref() != Some(&path)
                || !path.is_dir()
            {
                return Err("scenario requires isolated XDG homes inside workspace".into());
            }
            if require_fresh
                && std::fs::read_dir(&path)
                    .map_err(|e| e.to_string())?
                    .next()
                    .is_some()
            {
                return Err(format!(
                    "scenario requires fresh XDG home: {}",
                    path.display()
                ));
            }
        }
        let songs = root.join("Songs");
        let db = root.join("library.db");
        if !songs.is_dir()
            || songs.canonicalize().ok().as_ref() != Some(&songs)
            || [
                "library.db",
                "library.db-wal",
                "library.db-shm",
                "library.media.db",
                "scenario-environment.txt",
            ]
            .iter()
            .any(|name| root.join(name).is_symlink())
        {
            return Err("invalid scenario workspace".into());
        }
        Ok((songs, db))
    }
}
struct Scenario {
    workspace: PathBuf,
    cycles: usize,
    idle: Duration,
    started: Instant,
    first: bool,
    idle_start: Option<Instant>,
    idle_done: bool,
    completed: usize,
    stage: u8,
    session_start: Option<Instant>,
    profile_start: Option<Instant>,
    profile_done: bool,
}
impl Scenario {
    fn new(r: &ScenarioRequest, started: Instant) -> Self {
        Self {
            workspace: r.workspace.clone(),
            cycles: r.cycles,
            idle: Duration::from_secs(r.idle),
            started,
            first: false,
            idle_start: None,
            idle_done: false,
            completed: 0,
            stage: 0,
            session_start: None,
            profile_start: None,
            profile_done: false,
        }
    }
    fn metric(&self, key: &str, value: f64) {
        println!("BENCH\t{key}\t{value:.6}");
    }
    fn mark(&self, key: &str) {
        self.metric(key, self.started.elapsed().as_secs_f64() * 1000.0);
    }
}
#[derive(Debug, Default)]
pub(crate) struct LibraryRequest {
    pub scenario: Option<ScenarioRequest>,
    pub songs: Vec<PathBuf>,
    pub library_db: Option<PathBuf>,
    pub presentation: Presentation,
}
#[derive(Debug)]
pub(crate) enum LaunchRequest {
    Library(LibraryRequest),
    Direct(SessionRequest),
}

pub(crate) fn run(
    request: LaunchRequest,
    g: &mut EguiCanvas,
    events: &mut sdl3::EventPump,
    video_driver: &str,
    started: Instant,
) -> Result<(), String> {
    let mut scenario = None;
    let mut driver = FrameDriver::new(events);
    let (mut root, presentation) = match request {
        LaunchRequest::Library(mut request) => {
            if let Some(r) = request.scenario.take() {
                let (songs, db) = r.paths(false)?;
                request.songs = vec![songs];
                request.library_db = Some(db);
                request.presentation = Presentation {
                    vsync: Some(false),
                    fps: Some(120),
                };
                scenario = Some(Scenario::new(&r, started));
            }
            let db = request
                .library_db
                .map(Ok)
                .unwrap_or_else(quatrill_content::library::default_db_path)?;
            let mut screen = Box::new(BrowseState::new(db, request.songs)?);
            if let Err(e) = quatrill_media::ffmpeg::probe() {
                screen.toasts.warn_detail(
                    "FFmpeg unavailable. Install or configure FFmpeg for media playback.",
                    &e,
                );
            }
            if scenario.is_some() {
                screen.benchmark_prepare();
            }
            let presentation = request.presentation;
            presentation.restore(g);
            if let Some(b) = scenario.as_ref() {
                let display = crate::performance::DisplayInfo::query(g);
                let (ww, wh) = g.painter.canvas.window().size();
                let path = b.workspace.join("scenario-environment.txt");
                std::fs::write(path,format!("video_driver={video_driver}\nrenderer={}\nactual_vsync={:?}\ndisplay_refresh_hz={:?}\nwindow_width={ww}\nwindow_height={wh}\n",g.painter.canvas.renderer_name,display.vsync,display.refresh_hz)).map_err(|e|e.to_string())?;
            }
            let frame = screen.enter_browse(g);
            (Root::Browse { screen, frame }, presentation)
        }
        LaunchRequest::Direct(request) => {
            let presentation = request.presentation;
            let mut toasts = Toasts::default();
            let Some(session) = Session::start(
                request,
                g,
                video_driver,
                None,
                None,
                None,
                Default::default(),
                &mut toasts,
            )?
            else {
                return Ok(());
            };
            (
                Root::Direct {
                    activities: ActivityStack::direct(session),
                    toasts,
                },
                presentation,
            )
        }
    };
    // The only application loop. Neither BrowseState nor Session drives itself.
    let result = loop {
        match &mut root {
            Root::Direct { activities, toasts } => {
                match drive_session(activities, g, &mut driver, None, toasts) {
                    SessionProgress::Active => {}
                    SessionProgress::Ended(result) => break result.map(|_| ()),
                }
            }
            Root::Browse { screen, frame } => {
                let screen = screen.as_mut();
                if screen.activities.current() == Kind::Gameplay {
                    screen.reap_media();
                    if let Some(b) = scenario.as_mut() {
                        if let Err(e) = screen
                            .activities
                            .session_mut()
                            .expect("active session")
                            .benchmark_tick(&mut b.stage)
                        {
                            let session = screen.activities.take_session().expect("active session");
                            let _ = (*session).finish(g, screen.scores.as_mut(), Err(e.clone()));
                            break Err(e);
                        }
                    }
                    match drive_session(
                        &mut screen.activities,
                        g,
                        &mut driver,
                        screen.scores.as_mut(),
                        &mut screen.toasts,
                    ) {
                        SessionProgress::Active => {}
                        SessionProgress::Ended(result) => {
                            if let Some(b) = scenario.as_mut() {
                                if b.stage != 5 || !matches!(&result, Ok(SessionExit::Back { .. }))
                                {
                                    break Err(format!("scenario session failed: {result:?}"));
                                }
                                b.completed += 1;
                                let elapsed = b
                                    .session_start
                                    .take()
                                    .expect("scenario session start")
                                    .elapsed()
                                    .as_secs_f64()
                                    * 1000.0;
                                b.metric(&format!("cycle_{}_session_ms", b.completed), elapsed);
                                b.mark(&format!("cycle_{}_released_ms", b.completed));
                                b.idle_start = Some(Instant::now());
                            }
                            if should_quit_browse(driver.closing(), &result) {
                                if let Err(e) = result {
                                    eprintln!(
                                        "{} {e}",
                                        terminal::stderr()
                                            .paint(TermStyle::Error, "Session shutdown:")
                                    );
                                }
                                break Ok(());
                            }
                            match result {
                                Ok(SessionExit::Back { history }) => {
                                    if let Some(id) = history {
                                        screen.completed_history(id);
                                    }
                                }
                                Ok(SessionExit::Quit) => unreachable!("handled above"),
                                Err(e) => screen.error(
                                    "Playback failed. Check the song and audio device, then retry.",
                                    e,
                                ),
                            }
                            *frame = resume_browse(screen, g, &mut driver, presentation);
                        }
                    }
                } else {
                    let step =
                        screen.step(g, &mut driver, frame, presentation.vsync, presentation.fps);
                    if let Some(b) = scenario.as_mut() {
                        if !b.first && screen.benchmark_visible() {
                            if let Some(t) = frame.presented {
                                b.first = true;
                                b.metric(
                                    "first_interactive_ms",
                                    t.duration_since(b.started).as_secs_f64() * 1000.0,
                                );
                            }
                        }
                        if !b.idle_done && screen.benchmark_settled() {
                            let since = match b.idle_start {
                                Some(t) => t,
                                None => {
                                    b.metric(
                                        "catalog_count",
                                        screen.benchmark_catalog_count() as f64,
                                    );
                                    b.mark("idle_start_ms");
                                    let t = Instant::now();
                                    b.idle_start = Some(t);
                                    t
                                }
                            };
                            if since.elapsed() >= b.idle {
                                b.mark("idle_end_ms");
                                b.idle_done = true;
                            }
                        }
                        if b.idle_done
                            && b.completed == b.cycles
                            && b.idle_start
                                .is_some_and(|t| t.elapsed() >= b.idle.min(Duration::from_secs(2)))
                        {
                            if b.cycles == 0 {
                                b.metric("completed_cycles", 0.0);
                                break Ok(());
                            }
                            if !b.profile_done {
                                match b.profile_start {
                                    None => {
                                        screen.benchmark_profile(true);
                                        if screen.activities.current() != Kind::Profile {
                                            break Err("scenario Profile push failed".into());
                                        }
                                        b.profile_start = Some(Instant::now());
                                    }
                                    Some(t) if t.elapsed() >= Duration::from_secs(2) => {
                                        screen.benchmark_profile(false);
                                        if screen.activities.current() != Kind::Library {
                                            break Err("scenario Profile pop failed".into());
                                        }
                                        b.profile_done = true;
                                        b.metric("profile_roundtrip", 1.0);
                                    }
                                    _ => {}
                                }
                            } else {
                                b.metric("completed_cycles", b.completed as f64);
                                break Ok(());
                            }
                        } else if b.idle_done
                            && screen.benchmark_settled()
                            && b.session_start.is_none()
                        {
                            // Let the ordinary next Browse step dispatch the launch.
                            // A brief post-release idle interval also exposes resource retention.
                            let ready = b.completed == 0
                                || b.idle_start
                                    .is_some_and(|t| t.elapsed() >= Duration::from_secs(2));
                            if ready {
                                if let Err(e) = screen.benchmark_launch() {
                                    break Err(e);
                                }
                                b.session_start = Some(Instant::now());
                            }
                        }
                    }
                    // A close already queued behind an IME boundary outranks a
                    // launch. No new audio stream should be started in that case.
                    if driver.closing() {
                        break if scenario.is_some() {
                            Err("scenario window closed".into())
                        } else {
                            Ok(())
                        };
                    }
                    if let BrowseStep::Launch(launch) = step {
                        if scenario.as_ref().is_some_and(|b| {
                            b.session_start.is_none()
                                || !launch.autoplay
                                || launch.replay_id.is_some()
                        }) {
                            break Err("unexpected scenario launch".into());
                        }
                        driver.transition();
                        // Stop browse-only resources before acquiring audio.
                        // Commit only after fallible preparation.
                        screen.suspend_for_session(g);
                        debug_assert!(screen.activities.can_push(Kind::Gameplay));
                        match start_gameplay(
                            screen,
                            launch,
                            g,
                            video_driver,
                            presentation,
                            driver.focused,
                        ) {
                            Ok(Some(mut session)) => {
                                if let Some(b) = scenario.as_mut() {
                                    session.benchmark_enable();
                                    b.stage = 0;
                                }
                                // The source cannot change during synchronous start.
                                assert!(
                                    screen
                                        .activities
                                        .push(Activity::Gameplay(Box::new(session)))
                                );
                            }
                            Ok(None) => {
                                if scenario.is_some() {
                                    break Err("scenario launch rejected".into());
                                }
                                *frame = resume_browse(screen, g, &mut driver, presentation);
                            }
                            Err(e) => {
                                if scenario.is_some() {
                                    break Err(e);
                                }
                                screen.error(
                                    "Playback failed. Check the song and audio device, then retry.",
                                    e,
                                );
                                *frame = resume_browse(screen, g, &mut driver, presentation);
                            }
                        }
                    }
                }
            }
        }
    };
    // Session has already been consumed by drive_session. All normal/error
    // browse exits now use one teardown path before the renderer is dropped.
    if let Root::Browse { screen, .. } = &mut root {
        screen.shutdown(g, presentation.vsync);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transition_keeps_window_and_quit_in_order() {
        let mut queue = VecDeque::from([
            Event::TextInput {
                timestamp: 1,
                window_id: 1,
                text: "old".into(),
            },
            Event::Window {
                timestamp: 2,
                window_id: 1,
                win_event: WindowEvent::FocusLost,
            },
            Event::TextInput {
                timestamp: 3,
                window_id: 1,
                text: "old2".into(),
            },
            Event::Window {
                timestamp: 4,
                window_id: 1,
                win_event: WindowEvent::FocusGained,
            },
            Event::Quit { timestamp: 5 },
        ]);
        retain_window_events(&mut queue);
        assert_eq!(queue.len(), 3);
        assert!(matches!(
            queue.pop_front(),
            Some(Event::Window {
                win_event: WindowEvent::FocusLost,
                ..
            })
        ));
        assert!(matches!(
            queue.pop_front(),
            Some(Event::Window {
                win_event: WindowEvent::FocusGained,
                ..
            })
        ));
        assert!(queue.front().is_some_and(is_quit));
    }
    #[test]
    fn shutdown_wins_over_history_request_or_cleanup_error() {
        assert!(should_quit_browse(
            true,
            &Ok(SessionExit::Back { history: Some(42) })
        ));
        assert!(should_quit_browse(
            true,
            &Err("capture write failed".into())
        ));
        assert!(should_quit_browse(false, &Ok(SessionExit::Quit)));
        assert!(!should_quit_browse(
            false,
            &Ok(SessionExit::Back { history: Some(42) })
        ));
        assert!(!should_quit_browse(false, &Err("audio device lost".into())));
    }
    #[test]
    fn close_requested_is_global_but_focus_lost_is_not_quit() {
        assert!(is_quit(&Event::Window {
            timestamp: 0,
            window_id: 1,
            win_event: WindowEvent::CloseRequested
        }));
        assert!(!is_quit(&Event::Window {
            timestamp: 0,
            window_id: 1,
            win_event: WindowEvent::FocusLost
        }));
    }
}
