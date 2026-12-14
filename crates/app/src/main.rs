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

use egui_sdl3::sdl3;
use ui_canvas::EguiCanvas;
use quatrill_content::Simfile;
use ui::gameplay::Options;
use std::path::PathBuf;

#[derive(Debug, Default)]
struct Args { analytics_summary:bool, progression_summary:bool, pattern_summary:bool, pattern_backfill:bool, timing_summary:bool, timing_backfill:bool, capture: Option<PathBuf>, capture_options: Option<PathBuf>, seconds: Option<f64>, fps: Option<u32>, vsync_off: bool, vsync_on: bool, idle: bool, audio: bool, music: Option<PathBuf>, buffer: Option<u32>, rate: Option<f64>, simfile: Option<PathBuf>, chart: usize, list_charts: bool, autoplay:bool, offset_ms:f64, song_offset_ms:f64, xmod:Option<f32>, exit_on_complete:bool, songs:Vec<PathBuf>, library_db:Option<PathBuf>, lab:bool }
fn parse_args() -> Result<Option<Args>, String> {
    let mut a=Args::default(); let mut it=std::env::args().skip(1);
    while let Some(arg)=it.next() {
        match arg.as_str() {
            "--help" | "-h" => { println!("quatrill [--analytics-summary | --pattern-summary | --pattern-backfill | --timing-summary | --timing-backfill | --progression-summary] [--songs DIR (repeatable)] [--library-db FILE] [--lab] [--capture DIR] [--capture-options FILE (direct autoplay capture only)] [--seconds N] [--fps N] [--vsync | --no-vsync] [--idle] [--audio | --music FILE] [--buffer FRAMES] [--rate N] [--simfile FILE --chart N | --simfile FILE --list-charts] [--autoplay] [--offset-ms N] [--xmod N] [--exit-on-complete]\nDefault: Library. j/k browse, h/l charts, / search, Enter play. Gameplay: configured lane keys (default DFJK), F2 retry, F3 pause/resume, F4 performance (first unused F4–F8), Esc back (direct CLI: quit). --lab retains debug controls; --capture writes timing/score logs."); return Ok(None); }
            "--analytics-summary" => a.analytics_summary=true,
            "--progression-summary" => a.progression_summary=true,
            "--pattern-summary" => a.pattern_summary=true,
            "--pattern-backfill" => a.pattern_backfill=true,
            "--timing-summary" => a.timing_summary=true,
            "--timing-backfill" => a.timing_backfill=true,
            "--songs" => a.songs.push(it.next().ok_or("missing Songs directory")?.into()),
            "--library-db" => a.library_db=Some(it.next().ok_or("missing library database")?.into()),
            "--lab" => a.lab=true,
            "--capture" => a.capture=Some(it.next().ok_or("missing capture directory")?.into()),
            "--capture-options" => a.capture_options=Some(it.next().ok_or("missing capture options file")?.into()),
            "--seconds" => { let v=it.next().ok_or("missing seconds")?.parse::<f64>().map_err(|_|"invalid seconds")?; if !v.is_finite() || v<=0.0 || v>3600.0 {return Err("seconds must be in (0, 3600]".into());} a.seconds=Some(v); }
            "--fps" => { let v=it.next().ok_or("missing fps")?.parse::<u32>().map_err(|_|"invalid fps")?; if v>1000 {return Err("fps must be 0 (unlimited) or 1–1000".into());} a.fps=Some(v); }
            "--no-vsync" => a.vsync_off=true,
            "--vsync" => a.vsync_on=true,
            "--idle" => a.idle=true,
            "--simfile" => a.simfile=Some(it.next().ok_or("missing simfile path")?.into()),
            "--chart" => a.chart=it.next().ok_or("missing chart index")?.parse().map_err(|_|"invalid chart index")?,
            "--list-charts" => a.list_charts=true,
            "--autoplay" => a.autoplay=true,
            "--exit-on-complete" => a.exit_on_complete=true,
            "--offset-ms" => {let v=it.next().ok_or("missing offset ms")?.parse::<f64>().map_err(|_|"invalid offset")?;if !v.is_finite()||v.abs()>500.0{return Err("offset must be -500..500 ms".into());}a.offset_ms=v;}
            "--xmod" => {let v=it.next().ok_or("missing X multiplier")?.parse::<f32>().map_err(|_|"invalid X multiplier")?;if !v.is_finite()||!(0.25..=10.0).contains(&v){return Err("X multiplier must be 0.25..10".into());}a.xmod=Some(v);}

            "--audio" => a.audio=true,
            "--music" => { a.music=Some(it.next().ok_or("missing music path")?.into()); a.audio=true; }
            "--buffer" => { let n=it.next().ok_or("missing buffer size")?.parse::<u32>().map_err(|_|"invalid buffer")?; if !(32..=8192).contains(&n) { return Err("buffer must be 32..8192".into()); } a.buffer=Some(n); a.audio=true; }
            "--rate" => { let r=it.next().ok_or("missing rate")?.parse::<f64>().map_err(|_|"invalid rate")?; if !r.is_finite() || !(0.5..=2.0).contains(&r) {return Err("rate must be 0.5..2.0".into());} a.rate=Some(r); a.audio=true; }
            _ => return Err(format!("unknown argument: {arg}")),
        }
    }
    if a.vsync_on&&a.vsync_off{return Err("--vsync and --no-vsync are mutually exclusive".into());}
    if a.capture_options.is_some()&&(a.capture.is_none()||a.simfile.is_none()||!a.autoplay||a.lab||a.list_charts){
        return Err("--capture-options requires --capture, --simfile and --autoplay (not --lab or --list-charts)".into());
    }
    Ok(Some(a))
}

impl Args {
    fn vsync_override(&self)->Option<bool>{if self.vsync_on{Some(true)}else if self.vsync_off{Some(false)}else{None}}
    fn presentation(&self,options:&Options)->(bool,u32){
        let vsync=self.vsync_override().unwrap_or(options.vsync);
        let fps=self.fps.unwrap_or(if self.vsync_on{0}else{options.fps_limit});
        (vsync,fps)
    }
}

fn ticks_ns() -> u64 {
    // SDL's monotonic nanosecond clock is the same domain as SDL event timestamps.
    unsafe { sdl3::sys::timer::SDL_GetTicksNS() }
}
fn set_vsync(g:&mut EguiCanvas,on:bool) -> Result<(),String> {
    // SDL 0.18.x does not expose Canvas::set_vsync. Use SDL3's typed FFI.
    let ok=unsafe { sdl3::sys::render::SDL_SetRenderVSync(g.painter.canvas.raw(), if on { 1 } else { 0 }) };
    if ok { Ok(()) } else { Err(sdl3::get_error().to_string()) }
}

fn run(args: Args) -> Result<(),String> {
    if args.progression_summary{return analytics::progression::cli();}
    if args.timing_summary||args.timing_backfill{return analytics::timing::cli(args.library_db,args.timing_backfill);}
    if args.pattern_summary||args.pattern_backfill{return analytics::patterns::cli(args.library_db,args.pattern_backfill);}
    if args.analytics_summary{return analytics::summary(args.library_db);}
    if args.list_charts {
        let f=Simfile::open(args.simfile.as_deref().ok_or("--list-charts requires --simfile")?)?;
        for c in f.charts()? { println!("{} | {} | {} | {}",c.index,c.difficulty,c.meter,c.description); }
        return Ok(());
    }
    let library_mode=args.simfile.is_none() && !args.lab && !args.idle && !args.audio && args.capture.is_none() && args.seconds.is_none() && !args.autoplay && args.offset_ms==0.0 && args.xmod.is_none() && !args.exit_on_complete;
    if !library_mode && (!args.songs.is_empty() || args.library_db.is_some()){return Err("--songs and --library-db are Library options".into());}
    let sdl=sdl3::init().map_err(|e|e.to_string())?;
    let video=sdl.video().map_err(|e|e.to_string())?;
    let window=video.window("Quatrill",1200,760).position_centered().resizable().high_pixel_density().build().map_err(|e|e.to_string())?;
    let mut g=EguiCanvas::new(window);
    let mut events=sdl.event_pump().map_err(|e|e.to_string())?;
    let driver=video.current_video_driver().to_string();
    // Runtime owns and drops all activity resources before the canvas.
    ui::runtime::run(args,library_mode,&mut g,&mut events,&driver)
}

#[cfg(test)]
mod presentation_tests{
    use super::*;
    #[test]fn default_and_cli_overrides(){
        let o=Options::default();
        assert_eq!(Args::default().presentation(&o),(false,120));
        assert_eq!(Args{vsync_on:true,..Args::default()}.presentation(&o),(true,0));
        assert_eq!(Args{vsync_on:true,fps:Some(144),..Args::default()}.presentation(&o),(true,144));
        assert_eq!(Args{vsync_off:true,fps:Some(0),..Args::default()}.presentation(&o),(false,0));
        let saved=Options{vsync:true,fps_limit:0,..Options::default()};
        assert_eq!(Args::default().presentation(&saved),(true,0));
        assert_eq!(Args{vsync_off:true,..Args::default()}.presentation(&saved),(false,0));
    }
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
    let result=parse_args().and_then(|a|match a {Some(a)=>run(a),None=>Ok(())});
    if let Err(e)=result {eprintln!("quatrill: {e}");std::process::exit(1);}
}
