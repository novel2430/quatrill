// Cargo features are additive; exactly one SDL linking policy is required.
#[cfg(all(feature = "bundled-sdl", feature = "system-sdl"))]
compile_error!(
    "Choose either bundled-sdl or system-sdl, not both. Use --no-default-features --features system-sdl for the system library."
);
#[cfg(not(any(feature = "bundled-sdl", feature = "system-sdl")))]
compile_error!("An SDL3 linking policy is required: bundled-sdl (default) or system-sdl.");

mod analytics;
mod background;
mod calibration;
mod feedback;
mod game;
mod metrics;
mod pacing;
mod performance;
mod render;
mod replay;
mod scores;
mod scroll;
mod session;
#[cfg(test)]
mod test_support;
mod timing;
mod ui;
mod ui_canvas;

mod cli;
mod terminal;
use terminal::Style;

use egui_sdl3::sdl3;
use ui_canvas::EguiCanvas;

fn ticks_ns() -> u64 {
    // SDL's monotonic nanosecond clock is the same domain as SDL event timestamps.
    unsafe { sdl3::sys::timer::SDL_GetTicksNS() }
}
fn set_vsync(g: &mut EguiCanvas, on: bool) -> Result<(), String> {
    // SDL 0.18.x does not expose Canvas::set_vsync. Use SDL3's typed FFI.
    let ok = unsafe {
        sdl3::sys::render::SDL_SetRenderVSync(g.painter.canvas.raw(), if on { 1 } else { 0 })
    };
    if ok {
        Ok(())
    } else {
        Err(sdl3::get_error().to_string())
    }
}

struct StderrLogger;
impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn
    }
    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            let style = if record.level() == log::Level::Error {
                Style::Error
            } else {
                Style::Warning
            };
            eprintln!(
                "{} {}: {}",
                terminal::stderr().paint(style, record.level()),
                record.target(),
                record.args()
            );
        }
    }
    fn flush(&self) {}
}
static LOGGER: StderrLogger = StderrLogger;
fn fail(code: i32, error: &str) -> ! {
    eprintln!(
        "{} {error}",
        terminal::stderr().paint(Style::Error, "quatrill:")
    );
    std::process::exit(code);
}
fn main() {
    let mut args = std::env::args_os().skip(1).peekable();
    let mode = match cli::color_mode(&mut args) {
        Ok(mode) => mode,
        Err(e) => {
            terminal::init(terminal::ColorMode::Auto);
            fail(2, &e);
        }
    };
    terminal::init(mode);
    let _ = log::set_logger(&LOGGER);
    log::set_max_level(log::LevelFilter::Warn);
    let command = match cli::parse(args) {
        Ok(command) => command,
        Err(e) => fail(2, &e),
    };
    if let Err(e) = cli::run(command) {
        fail(1, &e);
    }
}
