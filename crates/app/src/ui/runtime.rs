//! R06-R1-D: one top-level driver for all interactive activities.
//! Each activity still controls the order of its own input, clock and draw
//! operations. The runtime owns the event queue, present and frame pacer.
use super::{activity::{Activity, ActivityStack, Kind}, library::{BrowseFrame, BrowseStep, Launch, BrowseState}, qds::toast::Toasts};
use crate::{Args, pacing::Pacer, replay, scores, session::{Session, SessionExit, Step}, ui_canvas::EguiCanvas};
use egui_sdl3::sdl3::{self, event::{Event, WindowEvent}};
use std::{collections::VecDeque, time::{Duration, Instant}};

fn is_quit(e: &Event) -> bool {
    matches!(e, Event::Quit { .. } | Event::Window { win_event: WindowEvent::CloseRequested, .. })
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
        Self { events, queued: VecDeque::new(), pacer: Pacer::default(), focused: true, closing: false }
    }
    fn observe(&mut self, event: &Event) {
        match event {
            Event::Window { win_event: WindowEvent::FocusLost | WindowEvent::Minimized, .. } => self.focused = false,
            Event::Window { win_event: WindowEvent::FocusGained, .. } => self.focused = true,
            _ => {},
        }
        self.closing |= is_quit(event);
    }
    pub(crate) fn collect_events(&mut self) { self.queued.extend(self.events.poll_iter()); }
    pub(crate) fn next_queued(&mut self) -> Option<Event> {
        let event = self.queued.pop_front()?;
        self.observe(&event);
        Some(event)
    }
    pub(crate) fn poll_event(&mut self) -> Option<Event> {
        if let Some(event) = self.next_queued() { return Some(event); }
        let event = self.events.poll_iter().next()?;
        self.observe(&event);
        Some(event)
    }
    pub(crate) fn wait_event(&mut self, timeout: Duration) -> Option<Event> {
        if let Some(event) = self.next_queued() { return Some(event); }
        let event = self.events.wait_event_timeout(timeout)?;
        self.observe(&event);
        Some(event)
    }
    pub(crate) fn wait_browse(&mut self, wait: Duration) {
        if self.queued.is_empty() && !wait.is_zero() {
            // Do not observe the event until it is dispatched on the next step.
            self.queued.extend(self.events.wait_event_timeout(wait.max(Duration::from_millis(1))));
        }
    }
    pub(crate) fn reset_pacer(&mut self) { self.pacer.reset(); }
    pub(crate) fn pace(&mut self, start: Instant, fps: u32) { self.pacer.wait(start, fps); }
    pub(crate) fn sleep(&self, duration: Duration) { std::thread::sleep(duration); }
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
    pub(super) fn focused(&self) -> bool { self.focused }
    pub(super) fn closing(&self) -> bool { self.closing || self.queued.iter().any(is_quit) }
}

/// There is one stack at runtime. A direct CLI session has no Library root,
/// no catalog, no preference store and no personal score database.
enum Root {
    Browse { screen: Box<BrowseState>, frame: BrowseFrame },
    Direct { activities: ActivityStack<()>, toasts: Toasts },
}

#[derive(Clone, Copy)]
struct Presentation { vsync: Option<bool>, fps: Option<u32> }
impl Presentation {
    fn restore(self, g: &mut EguiCanvas) { let _ = crate::set_vsync(g, self.vsync.unwrap_or(true)); }
}

enum SessionProgress { Active, Ended(Result<SessionExit, String>) }

// Identical step/finish path for direct CLI and library-launched gameplay.
fn drive_session<R>(stack: &mut ActivityStack<R>, g: &mut EguiCanvas, driver: &mut FrameDriver<'_>, mut store: Option<&mut scores::Store>, toasts: &mut Toasts) -> SessionProgress {
    let outcome = match stack.session_mut().expect("active session").step(g, driver, store.as_deref_mut(), toasts) {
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

fn start_gameplay(screen: &mut BrowseState, launch: Launch, g: &mut EguiCanvas, video_driver: &str, presentation: Presentation, focused: bool) -> Result<Option<Session>, String> {
    let chart = launch.chart;
    let record: Option<replay::Record> = if let Some(id) = launch.replay_id {
        match screen.scores.as_ref().ok_or("Score database unavailable".to_string()).and_then(|db| db.replay(id, &chart.chart_id)) {
            Ok(record) => Some(record),
            Err(e) => { screen.error("Unable to open replay.", e); return Ok(None); }
        }
    } else { None };
    let args = Args {
        offset_ms: record.as_ref().map_or(launch.options.offset_ms, |r| r.offset_ms),
        song_offset_ms: launch.song_offset_ms,
        rate: Some(record.as_ref().map_or(launch.rate, |r| r.rate)),
        music: chart.music.clone(), simfile: Some(chart.simfile.clone()), chart: chart.chart_index,
        autoplay: launch.autoplay && record.is_none(), fps: presentation.fps,
        vsync_off: presentation.vsync == Some(false), vsync_on: presentation.vsync == Some(true),
        ..Args::default()
    };
    let theme = screen.theme().clone();
    let mut session = Session::start(args, g, video_driver, Some((&chart, &launch.options, &theme)), screen.scores.as_mut(), Some(launch.artwork), record, launch.navigation, &mut screen.toasts)?;
    if let Some(session) = session.as_mut() { session.set_initial_focus(focused); }
    Ok(session)
}

fn should_quit_browse(closing: bool, result: &Result<SessionExit, String>) -> bool {
    closing || matches!(result, Ok(SessionExit::Quit))
}

fn resume_browse(screen: &mut BrowseState, g: &mut EguiCanvas, driver: &mut FrameDriver<'_>, presentation: Presentation) -> BrowseFrame {
    driver.transition();
    presentation.restore(g);
    screen.resume();
    screen.enter_browse(g)
}

pub(crate) fn run(args: Args, library_mode: bool, g: &mut EguiCanvas, events: &mut sdl3::EventPump, video_driver: &str) -> Result<(), String> {
    let presentation = Presentation { vsync: args.vsync_override(), fps: args.fps };
    let mut driver = FrameDriver::new(events);
    let mut root = if library_mode {
        let db = args.library_db.clone().map(Ok).unwrap_or_else(quatrill_content::library::default_db_path)?;
        let mut screen = Box::new(BrowseState::new(db, args.songs.clone())?);
        presentation.restore(g);
        let frame = screen.enter_browse(g);
        Root::Browse { screen, frame }
    } else {
        let mut toasts = Toasts::default();
        let Some(session) = Session::start(args, g, video_driver, None, None, None, None, Default::default(), &mut toasts)? else { return Ok(()); };
        Root::Direct { activities: ActivityStack::direct(session), toasts }
    };
    // The only application loop. Neither BrowseState nor Session drives itself.
    let result=loop {
        match &mut root {
            Root::Direct { activities, toasts } => {
                match drive_session(activities, g, &mut driver, None, toasts) {
                    SessionProgress::Active => {},
                    SessionProgress::Ended(result) => break result.map(|_| ()),
                }
            },
            Root::Browse { screen, frame } => {
                let screen = screen.as_mut();
                if screen.activities.current() == Kind::Gameplay {
                    screen.reap_media();
                    match drive_session(&mut screen.activities, g, &mut driver, screen.scores.as_mut(), &mut screen.toasts) {
                        SessionProgress::Active => {},
                        SessionProgress::Ended(result) => {
                            if should_quit_browse(driver.closing(), &result) {
                                if let Err(e) = result { eprintln!("Session shutdown: {e}"); }
                                break Ok(());
                            }
                            match result {
                                Ok(SessionExit::Back { history }) => { if let Some(id) = history { screen.completed_history(id); } },
                                Ok(SessionExit::Quit) => unreachable!("handled above"),
                                Err(e) => screen.error("Playback failed. Check the song and audio device, then retry.", e),
                            }
                            *frame = resume_browse(screen, g, &mut driver, presentation);
                        },
                    }
                } else {
                    let step = screen.step(g, &mut driver, frame, presentation.vsync, presentation.fps);
                    // A close already queued behind an IME boundary outranks a
                    // launch. No new audio stream should be started in that case.
                    if driver.closing() {
                        break Ok(());
                    }
                    if let BrowseStep::Launch(launch) = step {
                        driver.transition();
                        // Stop browse-only resources before acquiring audio.
                        // Commit only after fallible preparation.
                        screen.suspend_for_session(g);
                        debug_assert!(screen.activities.can_push(Kind::Gameplay));
                        match start_gameplay(screen, launch, g, video_driver, presentation, driver.focused) {
                            Ok(Some(session)) => {
                                // The source cannot change during synchronous start.
                                assert!(screen.activities.push(Activity::Gameplay(Box::new(session))));
                            },
                            Ok(None) => *frame = resume_browse(screen, g, &mut driver, presentation),
                            Err(e) => {
                                screen.error("Playback failed. Check the song and audio device, then retry.", e);
                                *frame = resume_browse(screen, g, &mut driver, presentation);
                            },
                        }
                    }
                }
            },
        }
    };
    // Session has already been consumed by drive_session. All normal/error
    // browse exits now use one teardown path before the renderer is dropped.
    if let Root::Browse { screen, .. } = &mut root { screen.shutdown(g,presentation.vsync); }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transition_keeps_window_and_quit_in_order() {
        let mut queue = VecDeque::from([
            Event::TextInput { timestamp: 1, window_id: 1, text: "old".into() },
            Event::Window { timestamp: 2, window_id: 1, win_event: WindowEvent::FocusLost },
            Event::TextInput { timestamp: 3, window_id: 1, text: "old2".into() },
            Event::Window { timestamp: 4, window_id: 1, win_event: WindowEvent::FocusGained },
            Event::Quit { timestamp: 5 },
        ]);
        retain_window_events(&mut queue);
        assert_eq!(queue.len(), 3);
        assert!(matches!(queue.pop_front(), Some(Event::Window { win_event: WindowEvent::FocusLost, .. })));
        assert!(matches!(queue.pop_front(), Some(Event::Window { win_event: WindowEvent::FocusGained, .. })));
        assert!(queue.front().is_some_and(is_quit));
    }
    #[test]
    fn shutdown_wins_over_history_request_or_cleanup_error() {
        assert!(should_quit_browse(true, &Ok(SessionExit::Back { history: Some(42) })));
        assert!(should_quit_browse(true, &Err("capture write failed".into())));
        assert!(should_quit_browse(false, &Ok(SessionExit::Quit)));
        assert!(!should_quit_browse(false, &Ok(SessionExit::Back { history: Some(42) })));
        assert!(!should_quit_browse(false, &Err("audio device lost".into())));
    }
    #[test]
    fn close_requested_is_global_but_focus_lost_is_not_quit() {
        assert!(is_quit(&Event::Window { timestamp: 0, window_id: 1, win_event: WindowEvent::CloseRequested }));
        assert!(!is_quit(&Event::Window { timestamp: 0, window_id: 1, win_event: WindowEvent::FocusLost }));
    }
}
