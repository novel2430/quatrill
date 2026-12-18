//! Pure keymap. Platform code owns physical gameplay keys and SDL text/IME.
use super::controller::{Direction, EditKind, InputMode, NavCommand};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Tab,
    Enter,
    Escape,
    F1,
    Char(char),
    Other,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub super_key: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stroke {
    pub key: Key,
    pub mods: Modifiers,
    pub repeat: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Native,
    Exclusive,
    Consume,
    Command(NavCommand),
    Adjust(i8),
    CommitEdit,
    CancelEdit,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keymap {
    pub vim: bool,
}
impl Default for Keymap {
    fn default() -> Self {
        Self { vim: true }
    }
}
#[derive(Default)]
pub struct InputRouter {
    pending_g: Option<Instant>,
}
impl InputRouter {
    pub fn reset(&mut self) {
        self.pending_g = None;
    }
    pub fn route(
        &mut self,
        keymap: Keymap,
        mode: InputMode,
        stroke: Stroke,
        now: Instant,
    ) -> Route {
        use Key::*;
        use NavCommand::*;
        let Stroke {
            key,
            mods: m,
            repeat,
        } = stroke;
        if matches!(mode, InputMode::Exclusive(_)) {
            self.reset();
            return Route::Exclusive;
        }
        if let InputMode::Edit(kind) = mode {
            self.reset();
            // Native text and popups handle Enter/Escape first. The screen
            // reports completion/cancellation after its widget has processed it.
            if kind != EditKind::Adjustment || m.ctrl || m.alt || m.super_key {
                return Route::Native;
            }
            return match key {
                Left | Down => Route::Adjust(-1),
                Right | Up => Route::Adjust(1),
                Char('h') if keymap.vim && !m.shift => Route::Adjust(-1),
                Char('l') if keymap.vim && !m.shift => Route::Adjust(1),
                Enter if !repeat => Route::CommitEdit,
                Escape if !repeat => Route::CancelEdit,
                Enter | Escape | Tab => Route::Consume,
                _ => Route::Native,
            };
        }
        if m.alt || m.super_key {
            self.reset();
            return Route::Native;
        }
        if m.ctrl {
            self.reset();
            if m.shift {
                return Route::Native;
            }
            return match key {
                Char('f') if !repeat => Route::Command(Search),
                Char('f') => Route::Consume,
                Char('u') if keymap.vim => Route::Command(HalfPage(-1)),
                Char('d') if keymap.vim => Route::Command(HalfPage(1)),
                _ => Route::Native,
            };
        }
        if keymap.vim && key == Char('g') && !m.shift {
            if repeat {
                return Route::Consume;
            }
            let second = self
                .pending_g
                .take()
                .is_some_and(|t| now.saturating_duration_since(t) <= Duration::from_millis(700));
            if second {
                return Route::Command(First);
            }
            self.pending_g = Some(now);
            return Route::Consume;
        }
        self.reset();
        let cmd = match key {
            Key::Up => Move(Direction::Up),
            Key::Down => Move(Direction::Down),
            Key::Left => Move(Direction::Left),
            Key::Right => Move(Direction::Right),
            Home => First,
            End => Last,
            PageUp => HalfPage(-1),
            PageDown => HalfPage(1),
            Tab => CycleGroup(if m.shift { -1 } else { 1 }),
            Enter => Activate,
            Escape => Back,
            F1 => Help,
            Char(c) if keymap.vim => match (c, m.shift) {
                ('h', false) => Move(Direction::Left),
                ('j', false) => Move(Direction::Down),
                ('k', false) => Move(Direction::Up),
                ('l', false) => Move(Direction::Right),
                ('g', true) | ('G', _) => Last,
                ('/', false) => Search,
                ('?', _) | ('/', true) => Help,
                ('f', false) => Favorite,
                ('r', false) => Random,
                ('+', _) => RateStep(1),
                ('-', false) => RateStep(-1),
                _ => return Route::Native,
            },
            _ => return Route::Native,
        };
        if repeat && !matches!(cmd, Move(_) | HalfPage(_) | RateStep(_)) {
            Route::Consume
        } else {
            Route::Command(cmd)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::controller::ExclusiveKind;
    use super::*;
    fn press(key: Key) -> Stroke {
        Stroke {
            key,
            mods: Modifiers::default(),
            repeat: false,
        }
    }
    #[test]
    fn vim_and_standard_are_same_commands() {
        let mut r = InputRouter::default();
        let t = Instant::now();
        let m = Keymap::default();
        for (a, b) in [
            (Key::Char('j'), Key::Down),
            (Key::Char('k'), Key::Up),
            (Key::Char('h'), Key::Left),
            (Key::Char('l'), Key::Right),
        ] {
            assert_eq!(
                r.route(m, InputMode::Normal, press(a), t),
                r.route(m, InputMode::Normal, press(b), t)
            );
        }
        assert_eq!(
            r.route(
                Keymap { vim: false },
                InputMode::Normal,
                press(Key::Char('j')),
                t
            ),
            Route::Native
        );
        assert_eq!(
            r.route(
                Keymap { vim: false },
                InputMode::Normal,
                press(Key::Down),
                t
            ),
            Route::Command(NavCommand::Move(Direction::Down))
        );
    }
    #[test]
    fn sequence_timeout_repeat_and_reset() {
        let mut r = InputRouter::default();
        let t = Instant::now();
        let m = Keymap::default();
        let g = press(Key::Char('g'));
        assert_eq!(r.route(m, InputMode::Normal, g, t), Route::Consume);
        assert_eq!(
            r.route(m, InputMode::Normal, Stroke { repeat: true, ..g }, t),
            Route::Consume
        );
        assert_eq!(
            r.route(m, InputMode::Normal, g, t + Duration::from_millis(100)),
            Route::Command(NavCommand::First)
        );
        r.route(m, InputMode::Normal, g, t);
        assert_eq!(
            r.route(m, InputMode::Normal, g, t + Duration::from_secs(1)),
            Route::Consume
        );
        r.reset();
        assert_eq!(r.route(m, InputMode::Normal, g, t), Route::Consume);
        let shift = Stroke {
            mods: Modifiers {
                shift: true,
                ..Default::default()
            },
            ..g
        };
        assert_eq!(
            r.route(m, InputMode::Normal, shift, t),
            Route::Command(NavCommand::Last)
        );
        assert_eq!(r.route(m, InputMode::Normal, g, t), Route::Consume);
    }
    #[test]
    fn edit_and_exclusive_priority() {
        let mut r = InputRouter::default();
        let m = Keymap::default();
        let t = Instant::now();
        for kind in [
            EditKind::Search,
            EditKind::Text,
            EditKind::Number,
            EditKind::Popup,
        ] {
            for key in [
                Key::Char('j'),
                Key::Char('/'),
                Key::Tab,
                Key::Enter,
                Key::Escape,
            ] {
                assert_eq!(
                    r.route(m, InputMode::Edit(kind), press(key), t),
                    Route::Native
                );
            }
        }
        assert_eq!(
            r.route(
                m,
                InputMode::Edit(EditKind::Adjustment),
                press(Key::Char('h')),
                t
            ),
            Route::Adjust(-1)
        );
        assert_eq!(
            r.route(
                m,
                InputMode::Edit(EditKind::Adjustment),
                press(Key::Escape),
                t
            ),
            Route::CancelEdit
        );
        for kind in [ExclusiveKind::Gameplay, ExclusiveKind::Calibration] {
            assert_eq!(
                r.route(m, InputMode::Exclusive(kind), press(Key::Char('j')), t),
                Route::Exclusive
            );
        }
    }
    #[test]
    fn one_shots_and_modifiers() {
        let mut r = InputRouter::default();
        let t = Instant::now();
        let m = Keymap::default();
        let n = InputMode::Normal;
        assert_eq!(
            r.route(
                m,
                n,
                Stroke {
                    repeat: true,
                    ..press(Key::Enter)
                },
                t
            ),
            Route::Consume
        );
        assert_eq!(
            r.route(
                m,
                n,
                Stroke {
                    repeat: true,
                    ..press(Key::Down)
                },
                t
            ),
            Route::Command(NavCommand::Move(Direction::Down))
        );
        assert_eq!(
            r.route(
                m,
                n,
                Stroke {
                    mods: Modifiers {
                        shift: true,
                        ..Default::default()
                    },
                    ..press(Key::Tab)
                },
                t
            ),
            Route::Command(NavCommand::CycleGroup(-1))
        );
        assert_eq!(
            r.route(
                m,
                n,
                Stroke {
                    mods: Modifiers {
                        ctrl: true,
                        ..Default::default()
                    },
                    ..press(Key::Char('f'))
                },
                t
            ),
            Route::Command(NavCommand::Search)
        );
        assert_eq!(
            r.route(
                m,
                n,
                Stroke {
                    mods: Modifiers {
                        ctrl: true,
                        ..Default::default()
                    },
                    ..press(Key::Char('d'))
                },
                t
            ),
            Route::Command(NavCommand::HalfPage(1))
        );
    }
}
