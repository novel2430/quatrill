mod metrics;
mod pacing;
mod performance;
mod render;
mod game;
mod session;
mod scroll;
mod ui;
mod ui_canvas;
mod feedback;
mod background;
mod scores;
mod replay;
mod timing;
mod calibration;
mod analytics;
#[cfg(test)]
mod test_support;

mod cli;

use egui_sdl3::sdl3;
use ui_canvas::EguiCanvas;

fn ticks_ns() -> u64 {
    // SDL's monotonic nanosecond clock is the same domain as SDL event timestamps.
    unsafe { sdl3::sys::timer::SDL_GetTicksNS() }
}
fn set_vsync(g:&mut EguiCanvas,on:bool) -> Result<(),String> {
    // SDL 0.18.x does not expose Canvas::set_vsync. Use SDL3's typed FFI.
    let ok=unsafe { sdl3::sys::render::SDL_SetRenderVSync(g.painter.canvas.raw(), if on { 1 } else { 0 }) };
    if ok { Ok(()) } else { Err(sdl3::get_error().to_string()) }
}

struct StderrLogger;
impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool { metadata.level() <= log::Level::Warn }
    fn log(&self, record: &log::Record<'_>) { if self.enabled(record.metadata()) { eprintln!("{} {}: {}",record.level(),record.target(),record.args()); } }
    fn flush(&self) {}
}
static LOGGER: StderrLogger=StderrLogger;
fn main() {
    let _=log::set_logger(&LOGGER); log::set_max_level(log::LevelFilter::Warn);
    let command=match cli::parse(std::env::args_os().skip(1)) {
        Ok(command)=>command,
        Err(e)=>{eprintln!("quatrill: {e}");std::process::exit(2);}
    };
    if let Err(e)=cli::run(command){eprintln!("quatrill: {e}");std::process::exit(1);}
}
