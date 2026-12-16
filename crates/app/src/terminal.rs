//! Human-readable terminal presentation only. Structured output bypasses this module.
use std::{fmt, io::IsTerminal, sync::OnceLock};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ColorMode {
    #[default]
    Auto,
    Always,
    Never,
}
#[derive(Clone, Copy)]
pub(crate) enum Style {
    Heading,
    Command,
    Option,
    Success,
    Warning,
    Error,
    Numeric,
    Muted,
}
impl Style {
    fn sgr(self) -> &'static str {
        // Standard terminal palette: respect the user's light/dark theme.
        match self {
            Self::Heading => "1;36",
            Self::Command | Self::Success => "32",
            Self::Option | Self::Warning => "33",
            Self::Error => "1;31",
            Self::Numeric => "35",
            Self::Muted => "2",
        }
    }
}
#[derive(Clone, Copy, Default)]
pub(crate) struct Palette {
    enabled: bool,
}
impl Palette {
    fn resolve(mode: ColorMode, tty: bool, ansi: bool, no_color: bool, dumb: bool) -> Self {
        Self {
            enabled: match mode {
                ColorMode::Always => true,
                ColorMode::Never => false,
                ColorMode::Auto => tty && ansi && !no_color && !dumb,
            },
        }
    }
    pub(crate) fn paint<T: fmt::Display>(self, style: Style, value: T) -> Painted<T> {
        Painted {
            enabled: self.enabled,
            style,
            value,
        }
    }
}
pub(crate) struct Painted<T> {
    enabled: bool,
    style: Style,
    value: T,
}
impl<T: fmt::Display> fmt::Display for Painted<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.enabled {
            write!(f, "\x1b[{}m{}\x1b[0m", self.style.sgr(), self.value)
        } else {
            self.value.fmt(f)
        }
    }
}
static PALETTES: OnceLock<(Palette, Palette)> = OnceLock::new();
pub(crate) fn init(mode: ColorMode) {
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    let dumb = std::env::var_os("TERM").is_some_and(|v| v == "dumb");
    let out = std::io::stdout();
    let err = std::io::stderr();
    let _ = PALETTES.set((
        Palette::resolve(mode, out.is_terminal(), ansi_stdout(), no_color, dumb),
        Palette::resolve(mode, err.is_terminal(), ansi_stderr(), no_color, dumb),
    ));
}
pub(crate) fn stdout() -> Palette {
    PALETTES.get().map_or(Palette::default(), |p| p.0)
}
pub(crate) fn stderr() -> Palette {
    PALETTES.get().map_or(Palette::default(), |p| p.1)
}

// On Windows only use automatic ANSI when virtual-terminal processing is already
// enabled. Do not mutate the shared console mode or emit escapes into legacy consoles.
#[cfg(windows)]
fn windows_ansi(handle: std::os::windows::io::RawHandle) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetConsoleMode(handle: std::os::windows::io::RawHandle, mode: *mut u32) -> i32;
    }
    let mut mode = 0;
    // SAFETY: the handle belongs to a live standard stream; mode is writable.
    unsafe { GetConsoleMode(handle, &mut mode) != 0 && mode & 0x0004 != 0 }
}
#[cfg(windows)]
fn ansi_stdout() -> bool {
    use std::os::windows::io::AsRawHandle;
    windows_ansi(std::io::stdout().as_raw_handle())
}
#[cfg(windows)]
fn ansi_stderr() -> bool {
    use std::os::windows::io::AsRawHandle;
    windows_ansi(std::io::stderr().as_raw_handle())
}
#[cfg(not(windows))]
fn ansi_stdout() -> bool {
    true
}
#[cfg(not(windows))]
fn ansi_stderr() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn automatic_color_requires_capable_terminal() {
        for (tty, ansi, no_color, dumb, expected) in [
            (true, true, false, false, true),
            (false, true, false, false, false),
            (true, false, false, false, false),
            (true, true, true, false, false),
            (true, true, false, true, false),
        ] {
            assert_eq!(
                Palette::resolve(ColorMode::Auto, tty, ansi, no_color, dumb).enabled,
                expected
            );
            assert!(Palette::resolve(ColorMode::Always, tty, ansi, no_color, dumb).enabled);
            assert!(!Palette::resolve(ColorMode::Never, tty, ansi, no_color, dumb).enabled);
        }
    }
    #[test]
    fn painting_is_lossless_and_resets_each_span() {
        let plain = Palette { enabled: false };
        let color = Palette { enabled: true };
        assert_eq!(
            plain.paint(Style::Heading, "Quatrill").to_string(),
            "Quatrill"
        );
        assert_eq!(
            color.paint(Style::Heading, "Quatrill").to_string(),
            "\x1b[1;36mQuatrill\x1b[0m"
        );
        assert_eq!(
            format!(
                "{} {}",
                color.paint(Style::Numeric, format_args!("{:.2}", 1.2)),
                "plain"
            ),
            "\x1b[35m1.20\x1b[0m plain"
        );
    }
}
