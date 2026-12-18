//! SDL adapter for menu navigation only. Gameplay keeps original scancodes.
use super::keymap::{Key, Modifiers, Stroke};
use sdl3::keyboard::{Mod, Scancode};

pub fn stroke(k: Scancode, m: Mod, repeat: bool) -> Stroke {
    let shift = m.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD);
    let key = match k {
        Scancode::Up => Key::Up,
        Scancode::Down => Key::Down,
        Scancode::Left => Key::Left,
        Scancode::Right => Key::Right,
        Scancode::Home => Key::Home,
        Scancode::End => Key::End,
        Scancode::PageUp => Key::PageUp,
        Scancode::PageDown => Key::PageDown,
        Scancode::Tab => Key::Tab,
        Scancode::Return => Key::Enter,
        Scancode::Escape => Key::Escape,
        Scancode::F1 => Key::F1,
        Scancode::H => Key::Char('h'),
        Scancode::J => Key::Char('j'),
        Scancode::K => Key::Char('k'),
        Scancode::L => Key::Char('l'),
        Scancode::G => Key::Char('g'),
        Scancode::U => Key::Char('u'),
        Scancode::D => Key::Char('d'),
        Scancode::F => Key::Char('f'),
        Scancode::R => Key::Char('r'),
        Scancode::Slash => Key::Char('/'),
        Scancode::Equals if shift => Key::Char('+'),
        Scancode::Minus => Key::Char('-'),
        _ => Key::Other,
    };
    Stroke {
        key,
        mods: Modifiers {
            shift,
            ctrl: m.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD),
            alt: m.intersects(Mod::LALTMOD | Mod::RALTMOD),
            super_key: m.intersects(Mod::LGUIMOD | Mod::RGUIMOD),
        },
        repeat,
    }
}
