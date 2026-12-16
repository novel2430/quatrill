//! Session menus share the controller without involving the gameplay event journal.
use super::{
    gameplay::{Actions, Transport, viewing_rate},
    navigation::{
        controller::*,
        keymap::{InputRouter, Key, Route, Stroke},
        menu::{ACTIONS, Menu, TOOLBAR},
        preferences::{self, Preferences},
    },
    qds::theme::Theme,
};
use crate::game::Game;
use egui_sdl3::egui;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Exit,
    Retry,
    Toggle,
    Watch,
    History,
    Back5,
    Forward5,
    Timeline,
    Speed,
}
impl Action {
    fn id(self) -> NavId {
        NavId::fixed(match self {
            Self::Exit => "session.exit",
            Self::Retry => "session.retry",
            Self::Toggle => "session.toggle",
            Self::Watch => "session.watch",
            Self::History => "session.history",
            Self::Back5 => "session.back5",
            Self::Forward5 => "session.forward5",
            Self::Timeline => "session.timeline",
            Self::Speed => "session.speed",
        })
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Surface {
    #[default]
    Game,
    Pause,
    Countdown,
    Transition,
    Replay,
    Results,
}
#[derive(Clone, Copy, Debug)]
enum Draft {
    Timeline(f64),
    Speed(f64),
}
#[derive(Clone, Copy, Debug)]
enum EditCommand {
    Adjust(i8),
    Commit,
    Cancel,
}
#[derive(Default)]
pub struct SessionNav {
    surface: Surface,
    frame: NavFrame,
    menu: Menu<Action>,
    router: InputRouter,
    draft: Option<Draft>,
    edit_commands: Vec<EditCommand>,
    native_popup: bool,
    prefs: Preferences,
    help: bool,
}
impl SessionNav {
    pub fn sync(&mut self, production: bool, j: Option<&Game>, transport: Transport) {
        let next = if !production {
            Surface::Game
        } else if let Some(j) = j {
            if j.complete && !j.restart_pending {
                Surface::Results
            } else if j.replaying() {
                Surface::Replay
            } else {
                match transport {
                    Transport::Running => Surface::Game,
                    Transport::Paused => Surface::Pause,
                    Transport::Countdown { .. } => Surface::Countdown,
                    _ => Surface::Transition,
                }
            }
        } else {
            Surface::Game
        };
        if next != self.surface {
            self.surface = next;
            self.frame = NavFrame::default();
            self.menu.reset();
            self.router.reset();
            self.draft = None;
            self.edit_commands.clear();
            self.native_popup = false;
            self.help = false;
            if next != Surface::Game {
                self.frame.show();
            }
        }
        if next == Surface::Game
            && self.frame.mode() != InputMode::Exclusive(ExclusiveKind::Gameplay)
        {
            self.frame.enter_exclusive(ExclusiveKind::Gameplay);
        }
    }
    pub fn configure(&mut self, prefs: Preferences) {
        self.prefs = prefs;
    }
    pub fn help_open(&self) -> bool {
        self.help
    }
    pub fn status(&self) -> super::qds::bottom_line::Navigation {
        if self.menu_active() {
            preferences::status(&self.frame, self.prefs)
        } else {
            Default::default()
        }
    }
    pub fn native_popup(&self) -> bool {
        self.native_popup
    }
    /// A draft or modal owns Enter/Escape and cannot trigger a transport shortcut.
    pub fn blocks_transport_shortcuts(&self) -> bool {
        self.help || self.native_popup || self.draft.is_some()
    }
    pub fn set_native_popup(&mut self, open: bool) {
        self.native_popup = open;
    }
    pub fn menu_active(&self) -> bool {
        self.surface != Surface::Game
    }
    pub fn editing(&self) -> bool {
        self.draft.is_some()
    }
    pub fn cancel_input(&mut self) {
        self.native_popup = false;
        self.help = false;
        self.router.reset();
        self.menu.commands.clear();
        self.edit_commands.clear();
        self.draft = None;
        self.frame.reset_input();
    }
    pub fn route(&mut self, s: Stroke) -> bool {
        if self.surface == Surface::Game {
            return false;
        }
        if self.help {
            if matches!(s.key, Key::Escape | Key::Enter) && !s.repeat {
                self.help = false;
            }
            return true;
        }
        if self.native_popup {
            return false;
        }
        if self.draft.is_some() {
            let r = self.router.route(
                self.prefs.keymap(),
                InputMode::Edit(EditKind::Adjustment),
                s,
                Instant::now(),
            );
            match r {
                Route::Adjust(d) => self.edit_commands.push(EditCommand::Adjust(d)),
                Route::CommitEdit => self.edit_commands.push(EditCommand::Commit),
                Route::CancelEdit => self.edit_commands.push(EditCommand::Cancel),
                Route::Consume => {}
                _ => {}
            };
            return true;
        }
        match self
            .router
            .route(self.prefs.keymap(), InputMode::Normal, s, Instant::now())
        {
            Route::Command(NavCommand::Help) => {
                self.help = true;
                true
            }
            Route::Command(cmd) => {
                self.menu.commands.push_back(cmd);
                true
            }
            Route::Consume => true,
            _ => false,
        }
    }
    pub fn begin(&mut self) {
        self.menu.begin();
    }
    pub fn result_scroll(&mut self) -> &mut super::navigation::menu::ScrollState {
        self.menu.result_scroll()
    }
    pub fn row(&mut self) {
        self.menu.row(ACTIONS);
    }
    pub fn track(
        &mut self,
        ui: &egui::Ui,
        t: &Theme,
        a: Action,
        kind: TargetKind,
        response: &egui::Response,
    ) {
        self.menu.track(
            &self.frame,
            ui,
            t,
            ACTIONS,
            a.id(),
            kind,
            a,
            response,
            false,
        );
    }
    pub fn track_toolbar(
        &mut self,
        ui: &egui::Ui,
        t: &Theme,
        a: Action,
        response: &egui::Response,
    ) {
        self.menu.track(
            &self.frame,
            ui,
            t,
            TOOLBAR,
            a.id(),
            TargetKind::Button,
            a,
            response,
            false,
        );
    }
    pub fn timeline(&self) -> Option<f64> {
        match self.draft {
            Some(Draft::Timeline(v)) => Some(v),
            _ => None,
        }
    }
    pub fn speed(&self) -> Option<f64> {
        match self.draft {
            Some(Draft::Speed(v)) => Some(v),
            _ => None,
        }
    }
    pub fn finish(
        &mut self,
        ctx: &egui::Context,
        actions: &mut Actions,
        source: f64,
        start: f64,
        end: f64,
        rate: f64,
        speed: f64,
        enabled: bool,
    ) {
        if self.surface == Surface::Game {
            return;
        }
        if self.help {
            *actions = Actions::default();
            self.menu.commands.clear();
            preferences::help(ctx, &mut self.help, self.prefs);
            return;
        }
        if !enabled && self.draft.is_some() {
            self.draft = None;
            self.edit_commands.clear();
            self.frame.reset_input();
        }
        let default = match self.surface {
            Surface::Results => Action::Retry,
            Surface::Pause | Surface::Countdown | Surface::Replay => Action::Toggle,
            _ => Action::Retry,
        };
        // Commit/cancel only affects the draft, never the score engine.
        let editing = self.draft.is_some();
        if editing {
            for cmd in self.edit_commands.drain(..) {
                match cmd {
                    EditCommand::Adjust(d) => match self.draft.as_mut() {
                        Some(Draft::Timeline(v)) => {
                            *v = (*v + f64::from(d) * 1.0).clamp(start, end)
                        }
                        Some(Draft::Speed(v)) => {
                            let choices = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
                            let choices: Vec<_> = choices
                                .into_iter()
                                .filter(|s| viewing_rate(rate, *s).is_some())
                                .collect();
                            if let Some(i) = choices.iter().position(|s| *s == *v) {
                                *v = choices[(i as isize + isize::from(d))
                                    .clamp(0, choices.len() as isize - 1)
                                    as usize];
                            }
                        }
                        _ => {}
                    },
                    EditCommand::Commit => {
                        match self.draft.take() {
                            Some(Draft::Timeline(v)) => actions.seek = Some(v),
                            Some(Draft::Speed(v)) => actions.replay_speed = Some(v),
                            None => {}
                        }
                        self.frame.reset_input();
                        break;
                    }
                    EditCommand::Cancel => {
                        self.draft = None;
                        self.frame.reset_input();
                        break;
                    }
                }
            }
            ctx.request_repaint();
        }
        let intent = self
            .menu
            .finish(&mut self.frame, ACTIONS, Some(default.id()), None);
        match intent {
            Intent::Activate(a) | Intent::BeginEdit(_, a) => {
                // Clicking a different control cancels any keyboard draft.
                self.draft = None;
                self.frame.reset_input();
                match a {
                    Action::Exit => actions.exit = true,
                    Action::Retry => actions.retry = true,
                    Action::Toggle => actions.toggle = true,
                    Action::Watch => actions.watch_replay = true,
                    Action::History => actions.view_history = true,
                    Action::Back5 => actions.seek = Some(source - 5.0),
                    Action::Forward5 => actions.seek = Some(source + 5.0),
                    Action::Timeline if enabled && self.frame.visible() => {
                        self.draft = Some(Draft::Timeline(source.clamp(start, end)));
                        self.frame.begin_edit(EditKind::Adjustment);
                    }
                    Action::Speed if enabled && self.frame.visible() => {
                        self.draft = Some(Draft::Speed(speed));
                        self.frame.begin_edit(EditKind::Adjustment);
                    }
                    _ => {}
                }
                ctx.request_repaint();
            }
            Intent::Back => actions.exit = true,
            _ => {}
        }
        if self.menu.reveal {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::navigation::keymap::{Key, Modifiers};
    use super::*;
    fn press(key: Key) -> Stroke {
        Stroke {
            key,
            mods: Modifiers::default(),
            repeat: false,
        }
    }
    #[test]
    fn game_keys_never_route_to_menu() {
        let mut n = SessionNav::default();
        for k in [
            Key::Char('j'),
            Key::Char('k'),
            Key::Tab,
            Key::Enter,
            Key::Escape,
            Key::Left,
        ] {
            assert!(!n.route(press(k)));
        }
        assert!(n.menu.commands.is_empty());
    }
    #[test]
    fn disabled_vim_keeps_standard_and_help() {
        let mut n = SessionNav {
            surface: Surface::Replay,
            ..Default::default()
        };
        n.configure(Preferences {
            vim: false,
            indicator: false,
        });
        assert!(!n.route(press(Key::Char('j'))));
        assert!(n.route(press(Key::Down)));
        assert_eq!(
            n.menu.commands.pop_front(),
            Some(NavCommand::Move(Direction::Down))
        );
        assert!(n.route(press(Key::F1)));
        assert!(n.help_open());
        assert!(n.route(press(Key::Escape)));
        assert!(!n.help_open());
    }
    #[test]
    fn replay_routes_arrows_and_esc_cancels_draft() {
        let mut n = SessionNav {
            surface: Surface::Replay,
            ..Default::default()
        };
        assert!(n.route(press(Key::Left)));
        assert_eq!(
            n.menu.commands.pop_front(),
            Some(NavCommand::Move(Direction::Left))
        );
        n.draft = Some(Draft::Timeline(2.0));
        assert!(n.route(press(Key::Escape)));
        assert!(matches!(n.edit_commands.as_slice(), [EditCommand::Cancel]));
        assert!(n.menu.commands.is_empty());
    }
    #[test]
    fn session_header_is_separate_and_actions_keep_default() {
        use super::super::{qds::header, qds::icons::Icon, qds::widgets};
        let t = super::super::qds::theme::builtins().remove(0);
        for (surface, default) in [
            (Surface::Replay, Action::Toggle),
            (Surface::Results, Action::Retry),
        ] {
            egui::__run_test_ui(|ui| {
                let mut n = SessionNav {
                    surface,
                    ..Default::default()
                };
                let mut actions = Actions::default();
                n.begin();
                let back = header::back(ui, &t, true, false);
                n.track_toolbar(ui, &t, Action::Exit, &back);
                n.row();
                let button = widgets::icon_button(ui, &t, Icon::Play, "Action", true);
                n.track(ui, &t, default, TargetKind::Button, &button);
                n.finish(ui.ctx(), &mut actions, 0.0, 0.0, 10.0, 1.0, 1.0, true);
                assert_eq!(n.frame.active().unwrap().group, ACTIONS);
                assert_eq!(n.frame.active().unwrap().item, default.id());
                n.menu.commands.push_back(NavCommand::CycleGroup(1));
                n.finish(ui.ctx(), &mut actions, 0.0, 0.0, 10.0, 1.0, 1.0, true);
                assert_eq!(n.frame.active().unwrap().group, TOOLBAR);
                assert_eq!(n.frame.active().unwrap().item, Action::Exit.id());
                n.menu.commands.push_back(NavCommand::Activate);
                n.finish(ui.ctx(), &mut actions, 0.0, 0.0, 10.0, 1.0, 1.0, true);
                assert!(actions.exit);
            });
        }
    }
    #[test]
    fn preview_results_falls_back_to_header() {
        let t = super::super::qds::theme::builtins().remove(0);
        egui::__run_test_ui(|ui| {
            let mut n = SessionNav {
                surface: Surface::Results,
                ..Default::default()
            };
            let mut actions = Actions::default();
            n.begin();
            let back = super::super::qds::header::back(ui, &t, true, false);
            n.track_toolbar(ui, &t, Action::Exit, &back);
            n.row();
            n.finish(ui.ctx(), &mut actions, 0.0, 0.0, 0.0, 1.0, 1.0, false);
            assert_eq!(n.frame.active().unwrap().group, TOOLBAR);
            assert_eq!(n.frame.active().unwrap().item, Action::Exit.id());
        });
    }
    #[test]
    fn modal_and_native_popup_own_input_until_closed() {
        let mut n = SessionNav {
            surface: Surface::Replay,
            ..Default::default()
        };
        assert!(!n.blocks_transport_shortcuts());
        n.set_native_popup(true);
        assert!(n.blocks_transport_shortcuts());
        assert!(!n.route(press(Key::Left)));
        assert!(n.menu.commands.is_empty());
        n.set_native_popup(false);
        n.draft = Some(Draft::Timeline(2.0));
        assert!(n.blocks_transport_shortcuts());
        assert!(n.route(press(Key::Char('j'))));
        assert!(n.menu.commands.is_empty());
        assert!(n.edit_commands.is_empty());
        n.cancel_input();
        assert!(!n.blocks_transport_shortcuts());
        assert!(n.route(press(Key::F1)));
        assert!(n.blocks_transport_shortcuts());
        assert!(n.route(press(Key::Enter)));
        assert!(!n.blocks_transport_shortcuts());
    }
}
