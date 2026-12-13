mod metrics;
mod pacing;
mod performance;
mod render;
mod game;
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

use egui_sdl3::{egui, sdl3};
use ui_canvas::EguiCanvas;
use sdl3::{event::{Event, WindowEvent}, keyboard::Scancode, render::FRect};
use quatrill_core::{LaneState, pulse};
use quatrill_content::{Simfile, difficulty::{Calculator, SKILLSETS}};
use quatrill_media::{Audio, Command, Snapshot, Source};
use metrics::{Frame, Metrics};
use render::{Settings, Style};
use ui::gameplay::{Options,Transport};
use std::{path::PathBuf, time::{Duration, Instant}};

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

struct Input { performance:bool, lanes: LaneState, ui_mode: bool, last_age_ms: Option<f64>, quit: bool, back:bool, library_session:bool, restarted:bool, toggle_pause:bool, production:bool, focused:bool, keys:[Scancode;4], transport:Transport, nav:ui::session_nav::SessionNav }
impl Default for Input {fn default()->Self{Self{performance:false,lanes:LaneState::default(),ui_mode:false,last_age_ms:None,quit:false,back:false,library_session:false,restarted:false,toggle_pause:false,production:false,focused:true,keys:[Scancode::D,Scancode::F,Scancode::J,Scancode::K],transport:Transport::Running,nav:Default::default()}}}
impl Input {
    fn event(&mut self, e: Event, g:&mut EguiCanvas, m:&mut Metrics, capture:bool, audio: Option<&Audio>, mut game:Option<&mut game::Game<'_>>) {
        let received=ticks_ns();
        self.nav.sync(self.production,game.as_deref(),self.transport);
        match &e {
            Event::Quit{..} | Event::Window{win_event:WindowEvent::CloseRequested,..} => {self.quit=true; return;}
            Event::Window{win_event:WindowEvent::FocusLost|WindowEvent::Minimized,timestamp,..} => {self.nav.cancel_input();self.focused=false;self.lanes.clear();if let (Some(a),Some(j))=(audio,game.as_deref_mut()){if self.production{self.transport.pause(a,j,received);}else{j.clear(a,*timestamp);}}},
            Event::Window{win_event:WindowEvent::FocusGained,..}=>{self.focused=true;},
            Event::KeyDown{..} if self.production&&!self.focused=>return,
            Event::KeyDown{scancode:Some(Scancode::F2|Scancode::F3),..} if self.production&&self.nav.blocks_transport_shortcuts()=>return,
            Event::KeyDown{scancode:Some(k),keymod,repeat,..} if self.production&&self.nav.help_open()=>{self.nav.route(ui::navigation::sdl::stroke(*k,*keymod,*repeat));return;}
            Event::KeyDown{scancode:Some(Scancode::F1),repeat:false,keymod,..} => {if self.production{if self.nav.menu_active()&&!self.nav.native_popup(){self.nav.route(ui::navigation::sdl::stroke(Scancode::F1,*keymod,false));}return;}self.ui_mode=!self.ui_mode; self.lanes.clear(); if let (Some(a),Some(j))=(audio,game.as_deref_mut()){j.clear(a,received);} return;}
            Event::KeyDown{scancode:Some(Scancode::F2),repeat:false,..} if game.is_some() => {if let (Some(a),Some(j))=(audio,game.as_deref_mut()){self.lanes.clear();if self.production{self.nav.cancel_input();self.transport.retry(a,j,received);}else{j.restart();self.restarted=true;a.send(Command::Restart);}} return;}
            Event::KeyDown{scancode:Some(Scancode::F3),repeat:false,..} if audio.is_some() => {if self.production{if let (Some(a),Some(j))=(audio,game.as_deref_mut()){self.nav.cancel_input();self.transport.toggle(a,j,received);self.lanes.clear();}}else{self.toggle_pause=true;}return;}
            Event::KeyDown{scancode:Some(k),repeat,..} if *k==performance::shortcut(&self.keys) => {
                if !*repeat {self.performance=!self.performance;m.clear_recent();}
                return;
            }
            Event::KeyDown{..} if self.production&&self.nav.native_popup()=>{let _=g.on_event(&e);return;}
            Event::KeyDown{scancode:Some(k),keymod,repeat,..} if self.production&&self.focused&&self.nav.route(ui::navigation::sdl::stroke(*k,*keymod,*repeat))=>return,
            Event::KeyDown{scancode:Some(Scancode::Escape),repeat:false,..} if self.library_session || !self.ui_mode => { self.back=self.library_session; self.quit=true; return; }
            Event::KeyDown{scancode:Some(Scancode::Space),..} if self.production&&self.nav.menu_active()&&self.nav.editing()=>return,
            Event::KeyDown{scancode:Some(k),repeat,..} if self.production&&game.as_deref().is_some_and(|j|j.replaying()&&!j.complete)&&*k==Scancode::Space=>{
                if *repeat||!self.focused{return;}
                if let (Some(a),Some(j))=(audio,game.as_deref_mut()){
                    self.nav.cancel_input();self.transport.toggle(a,j,received);
                    self.lanes.clear();
                }return;
            }
            Event::KeyDown{scancode:Some(Scancode::Space),..} if self.production&&self.nav.menu_active()=>return,
            Event::KeyDown{scancode:Some(k),timestamp,repeat,..} if !self.ui_mode => {
                if let Some(lane)=self.keys.iter().position(|v|v==k) {
                    if self.production&&(!self.focused||!self.transport.accepts_input()||game.as_deref().is_some_and(|j|j.complete)||audio.is_some_and(|a|!a.position_at(*timestamp).is_some_and(|(_,_,p)|p))){return;}
                    if game.as_deref().is_some_and(|j|j.assisted()){return;}
                    if !*repeat && self.lanes.press(lane,*timestamp) {
                        self.last_age_ms=received.checked_sub(*timestamp).map(|ns|ns as f64/1e6);
                        m.input(*timestamp,received,lane,true,capture);
                        if let Some(a)=audio { if let Some(j)=game.as_deref_mut(){j.input(a,*timestamp,lane,true);}else{a.send(Command::Hit {event_ns:*timestamp,lane});} }
                    }
                    return; // DFJK never reaches egui in gameplay input mode.
                }
            }
            Event::KeyUp{scancode:Some(k),timestamp,..} if !self.ui_mode => {
                if let Some(lane)=self.keys.iter().position(|v|v==k) {
                    if self.production&&!self.transport.accepts_input(){return;}
                    if game.as_deref().is_some_and(|j|j.assisted()){return;}
                    if self.lanes.0[lane].down { self.lanes.release(lane); m.input(*timestamp,received,lane,false,capture); if let (Some(a),Some(j))=(audio,game.as_deref_mut()){j.input(a,*timestamp,lane,false);} }
                    return;
                }
            }
            Event::TextInput{..} | Event::TextEditing{..} if !self.ui_mode => return,
            _=>{}
        }
        // All text/focus/clipboard handling stays in the adapter in UI mode.
        let _=g.on_event(&e);
    }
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
    let result=(|| -> Result<(),String> {
        if library_mode {
            let db=args.library_db.clone().map(Ok).unwrap_or_else(quatrill_content::library::default_db_path)?;
            let mut screen=ui::library::Screen::new(db,args.songs.clone())?;
            let _=set_vsync(&mut g,!args.vsync_off);
            while let Some(launch)=screen.run(&mut g,&mut events,args.vsync_override(),args.fps){
                let chart=launch.chart;
                // Keep all former CLI/debug behavior in the shared gameplay session.
                let replay=if let Some(id)=launch.replay_id{match screen.scores.as_ref().ok_or("Score database unavailable".to_string()).and_then(|db|db.replay(id,&chart.chart_id)){Ok(record)=>Some(record),Err(e)=>{screen.error("Unable to open replay.",e);screen.resume();continue;}}}else{None};
                let session=Args{offset_ms:replay.as_ref().map_or(launch.options.offset_ms,|r|r.offset_ms),song_offset_ms:launch.song_offset_ms,rate:Some(replay.as_ref().map_or(launch.rate,|r|r.rate)),music:chart.music.clone(),simfile:Some(chart.simfile.clone()),chart:chart.chart_index,autoplay:launch.autoplay&&replay.is_none(),fps:args.fps,vsync_off:args.vsync_off,vsync_on:args.vsync_on,..Args::default()};
                let theme=screen.theme().clone();
                match run_session(session,&mut g,&mut events,&driver,Some((&chart,&launch.options,&theme)),screen.scores.as_mut(),Some(launch.artwork),replay,launch.navigation,&mut screen.toasts) {
                    Ok((back,_,history))=>{if !back{break;}if let Some(id)=history{screen.completed_history(id);}},
                    Err(e)=>screen.error("Playback failed. Check the song and audio device, then retry.",e),
                }
                let _=set_vsync(&mut g,!args.vsync_off);
                screen.resume();
            }
            Ok(())
        } else {run_session(args,&mut g,&mut events,&driver,None,None,None,None,Default::default(),&mut ui::toast::Toasts::default()).map(|_|())}
    })();
    g.destroy();result
}

fn run_session(mut args: Args,g:&mut EguiCanvas,events:&mut sdl3::EventPump,driver:&str,entry:Option<(&quatrill_content::library::ChartEntry,&Options,&ui::theme::Theme)>,mut score_store:Option<&mut scores::Store>,mut result_art:Option<ui::preview::ResultArt>,replay_record:Option<replay::Record>,navigation:ui::navigation::preferences::Preferences,toasts:&mut ui::toast::Toasts) -> Result<(bool,bool,Option<i64>),String> {
    let loaded=if let Some((c,_,_))=entry{Some(c.load()?)}else{args.simfile.as_deref().map(Simfile::open).transpose()?.as_ref().map(|f|f.compile(args.chart)).transpose()?};
    if loaded.is_none() && (args.autoplay || args.offset_ms!=0.0 || args.xmod.is_some() || args.exit_on_complete) {return Err("--autoplay, --offset-ms, --xmod and --exit-on-complete require --simfile".into());}
    let scroll_index=loaded.as_ref().map(scroll::ScrollIndex::new);
    if let Some(c)=loaded.as_ref() {
        if args.idle {return Err("--idle is for the synthetic renderer only".into());}
        if args.music.is_none() {args.music=c.music.clone();}
        if args.music.is_none() {return Err("chart has no MUSIC tag; specify --music FILE".into());}
        args.audio=true;
        if args.buffer.is_none() {args.buffer=Some(128);}
        println!("Chart: {} / {} | {} | {} | {} notes",c.title,c.artist,c.info.index,c.info.difficulty,c.chart.notes().len());
    }
    // Compute once before audio/SDL starts, never in an audio callback or frame loop.
    let msd=if let Some((c,_,_))=entry{c.msd.as_ref().map(|table|table.at_rate(args.rate.unwrap_or(1.0) as f32))}else{loaded.as_ref().map(|c|Calculator::new().and_then(|calc|calc.calculate(c)).and_then(|table|table.at_rate(args.rate.unwrap_or(1.0) as f32)))};
    match &msd {
        Some(Ok(scores))=>println!("MinaCalc v527 | {:.2}x | {}",args.rate.unwrap_or(1.0),SKILLSETS.iter().zip(scores).map(|(k,v)|format!("{k}={v:.2}")).collect::<Vec<_>>().join(" | ")),
        Some(Err(e))=>eprintln!("MSD unavailable (gameplay continues): {e}"),
        None=>{}
    }
    let mut settings=Settings::default();
    let production=loaded.is_some()&&!args.lab;
    // Opt-in UI preview only; do not interfere with capture or automated tests.
    let preview_results=replay_record.is_none()&&production&&args.capture.is_none()&&!args.exit_on_complete
        &&std::env::var_os("QUATRILL_DEBUG_RESULTS").as_deref()==Some(std::ffi::OsStr::new("1"));
    let mut options=entry.map(|(_,o,_)|o.clone()).unwrap_or_default();
    if let Some(path)=args.capture_options.as_ref(){
        let text=std::fs::read_to_string(path).map_err(|e|format!("Capture options: {e}"))?;
        options=toml::from_str::<Options>(&text).map_err(|e|format!("Capture options: {e}"))?;
        options.normalize();
    }
    let timing=if replay_record.is_some(){timing::TimingContext::recorded(args.offset_ms,options.visual_offset_ms)}else{timing::TimingContext::live(args.offset_ms,args.song_offset_ms,options.visual_offset_ms,args.rate.unwrap_or(1.0))};
    args.offset_ms=timing.effective_ms();
    if let Some(x)=args.xmod{options.xmod=true;options.x_multiplier=x;}
    let feedback_mode=match std::env::var("QUATRILL_FEEDBACK_MODE"){
        Ok(v)=>feedback::Mode::parse(&v).ok_or("QUATRILL_FEEDBACK_MODE must be H0, H1, H2 or H3")?,
        Err(std::env::VarError::NotPresent)=>options.feedback_mode(),
        Err(e)=>return Err(e.to_string()),
    };
    options.apply(&mut settings);settings.production=production;
    (settings.vsync,settings.fps_limit)=args.presentation(&options);
    settings.animate=!args.idle;
    let mut vsync_status=match set_vsync(g,settings.vsync) {Ok(())=>format!("requested {}: accepted",settings.vsync),Err(e)=>format!("request failed: {e}")};
    let renderer=g.painter.canvas.renderer_name.clone();
    println!("Quatrill | P3-R01 | feedback={feedback_mode:?} | video={driver} renderer={renderer} | {vsync_status}");
    let mut input=Input{library_session:entry.is_some(),production,keys:options.bindings()?,..Default::default()};input.nav.configure(navigation);
    let overlay_key=performance::shortcut(&input.keys);
    println!("Performance overlay: {overlay_key:?} (off by default)");
    let mut display=performance::DisplayInfo::query(g);
    let mut overlay_stats=metrics::OverlayStats::default();
    let mut pacer=pacing::Pacer::default();
    let mut text_input_active=false;
    let mut metrics=Metrics::default();
    let capture=args.capture.is_some();
    let mut game=loaded.as_ref().map(|c|game::Game::with_timing(&c.chart,args.rate.unwrap_or(1.0),args.autoplay||preview_results,timing,feedback_mode,options.hit_sound.enabled()));
    if let Some(record)=replay_record{
        let chart=&loaded.as_ref().ok_or("Replay requires a chart")?.chart;
        let prepared=record.prepare(chart).and_then(|r|game.as_mut().ok_or_else(||"Replay requires a game".to_string())?.set_replay(r));
        if let Err(e)=prepared{if entry.is_some(){toasts.session_error("Unable to open replay.",&e);return Ok((true,false,None));}return Err(e);}
    }
    if preview_results{if let Some(j)=game.as_mut(){j.preview_results()?;}}
    // Resolve the song-level background only when entering real gameplay. Start
    // image decoding before audio initialization; neither decoder touches CPAL.
    let mut background=if production&&!preview_results {
        let path=entry.map(|(c,_,_)|c.simfile.as_path()).or(args.simfile.as_deref());
        let plan=if options.background_brightness>0.0 {path.and_then(|p|match Simfile::open(p).and_then(|s|s.background_plan()) {Ok(plan)=>Some(plan),Err(e)=>{eprintln!("Quatrill background: {e}");None}}).unwrap_or_default()}else{Default::default()};
        Some(background::Background::new(plan,options.background_brightness,options.background_video))
    }else{None};
    let mut audio = if args.audio&&!preview_results {
        let source = match &args.music { Some(path) => Source::decode(path)?, None => Source::Metronome };
        if let Some(j)=game.as_mut(){if let Some(d)=source.duration(){j.end=j.end.max(d);}}
        let a = if let Some(j)=game.as_ref() {Audio::open_range(source,args.buffer,args.rate.unwrap_or(1.0),ticks_ns,args.capture.as_deref(),j.start,Some(j.end))?}
            else {Audio::open(source,args.buffer,args.rate.unwrap_or(1.0),ticks_ns,args.capture.as_deref())?};
        println!("Audio: {} | duration={:?}", a.description, a.duration);
        let volume=if options.hit_sound.enabled()&&(loaded.is_none()||feedback_mode.audio()){options.hit_volume}else{0.0};
        a.send(Command::HitVolume(volume));
        a.send(Command::MusicVolume(options.music_volume));
        Some(a)
    } else { None };
    // Texture test: build once on exactly the same SDL renderer used by egui.
    let creator=g.painter.canvas.texture_creator();
    let native_texture=if production{None}else{
    let mut native_texture=creator.create_texture_streaming(sdl3::pixels::PixelFormat::RGBA32,64,64).map_err(|e|e.to_string())?;
    let mut checker=vec![0u8;64*64*4];
    for y in 0..64 { for x in 0..64 {
        let color=if (x/16+y/16)%2==0 {[79,124,158,255]} else {[26,47,67,255]};
        let i=(y*64+x)*4;
        checker[i..i+4].copy_from_slice(&color);
    }}
    native_texture.update(None,&checker,64*4).map_err(|e|e.to_string())?;
    Some(native_texture)};
    let mut audio_snapshot=Snapshot::default();
    let mut audio_rate=args.rate.unwrap_or(1.0);
    let mut music_volume=options.music_volume;
    let mut hit_volume=if options.hit_sound.enabled()&&(loaded.is_none()||feedback_mode.audio()){options.hit_volume}else{0.0};
    let mut playing=true;
    let started=Instant::now();
    let mut last_frame:Option<Instant>=None;
    let mut sim_seconds=0.0_f64;
    let mut sim_clock=Instant::now();
    let mut text=String::new();
    let mut redraw=true;
    let mut next_repaint=Instant::now();
    let mut stats=(0.0,0.0,0.0,0.0);
    let mut last_stats=Instant::now();
    let mut result=Ok(());
    let mut audio_failed=false;
    let mut theme_pending=production;
    let mut saved_result:Option<scores::SaveStatus>=None;
    let mut open_history=None;
    toasts.hide_active();
    let mut replay_controls=ui::gameplay::ReplayControls::new();
    let mut was_results=false;
    let mut result_epoch=None;
    let mut result_bins=[0;19];
    let mut result_history:Option<Result<Vec<scores::Ranked>,String>>=None;
    if preview_results{
        // No score write, audio device, music decode, or video decoder.
        saved_result=Some(scores::SaveStatus::Preview);
        if let Some(j)=game.as_ref(){result_bins=ui::results::timing_bins(j);}
        result_history=entry.map(|(c,_,_)|score_store.as_deref().ok_or_else(||"Score database unavailable".to_string()).and_then(|store|store.top_five(&c.chart_id,audio_rate)));
    }
    // Only real manual Library attempts, never capture, replay or debug runs.
    let mut tracker=if production&&!preview_results&&!capture&&score_store.is_some()&&game.as_ref().is_some_and(|j|!j.assisted()){
        entry.and_then(|(c,_,_)|scores::path().ok().map(|path|analytics::Tracker::new(c,audio_rate,msd.as_ref().and_then(|r|r.as_ref().ok()).map(|v|v[0]),path)))
    }else{None};
    let fallback_theme=ui::theme::builtins().into_iter().find(|t|t.id=="graphite").expect("built-in Graphite");
    macro_rules! track {
        () => {if let (Some(t),Some(j),Some(a),Some(store))=(tracker.as_mut(),game.as_ref(),audio.as_ref(),score_store.as_deref_mut()){
            t.poll(j,a,input.transport,input.focused&&!input.quit,ticks_ns(),store);
        }};
    }
    while !input.quit {
        if args.seconds.is_some_and(|s|started.elapsed().as_secs_f64()>=s) {break;}
        let frame_start=Instant::now();
        if let Some(a)=audio.as_mut() {
            let polled=a.poll(ticks_ns());
            match polled { Ok(s)=>audio_snapshot=s, Err(e)=>{audio_failed=true;result=Err(e);break;} }
            // Results already saved are not invalidated by a later device loss.
            // Retry/seek returns to the active-session check on the next frame.
            if game.as_ref().is_some_and(|j|!j.complete||j.restart_pending){
                if let Err(e)=a.check_health(ticks_ns()){
                    audio_failed=true;result=Err(format!("{e} Play interrupted; check the audio device and retry."));break;
                }
            }
        }
        track!();
        if production {if let (Some(a),Some(j))=(audio.as_ref(),game.as_mut()){
            let now=ticks_ns();
            if !input.focused{input.transport.pause(a,j,now);}
            if let Some(cmd)=input.transport.observe(a.position_at(now),now){a.send(cmd);}
            if !input.focused{input.transport.pause(a,j,now);}
        }}
        track!();
        // When idle, block waiting for OS events or egui's scheduled repaint.
        let pulse_active=input.lanes.0.iter().any(|l|pulse(ticks_ns(),l.last_press_ns,125.0)>0.0);
        if !settings.animate && !pulse_active && !redraw && Instant::now()<next_repaint {
            let timeout=next_repaint.saturating_duration_since(Instant::now()).min(Duration::from_millis(200));
            if let Some(e)=events.wait_event_timeout(timeout) { input.event(e,g,&mut metrics,capture,audio.as_ref(),game.as_mut()); redraw=true; }
            last_frame=None;pacer.reset();metrics.clear_recent();overlay_stats=Default::default();
            continue;
        }
        let overlay_before=input.performance;
        for e in events.poll_iter() {input.event(e,g,&mut metrics,capture,audio.as_ref(),game.as_mut());track!();if input.quit{break;}}
        if input.quit {break;}
        if overlay_before!=input.performance {
            overlay_stats=Default::default();
            last_stats=Instant::now();
            if input.performance {display=performance::DisplayInfo::query(g);}
        }
        if input.restarted {playing=true;input.restarted=false;}
        if input.toggle_pause {
            input.toggle_pause=false;
            if let Some(a)=audio.as_ref(){playing=!playing;if let Some(j)=game.as_mut(){j.clear(a,ticks_ns());input.lanes.clear();}a.send(Command::Playing(playing));}
        }
        if let (Some(a),Some(j))=(audio.as_ref(),game.as_mut()){
            let active=!j.complete||j.restart_pending;
            // A backend failure may arrive during event dispatch. Check again
            // before engine advancement and before accepting a new result.
            if active{if let Err(e)=a.check_health(ticks_ns()){
                audio_failed=true;result=Err(format!("{e} Play interrupted; check the audio device and retry."));break;
            }}
            let feedback_active=!production||input.transport.accepts_input();
            j.update(a,ticks_ns(),feedback_active);
            if active&&j.complete{if let Err(e)=a.check_health(ticks_ns()){
                j.complete=false;audio_failed=true;result=Err(format!("{e} Play interrupted; check the audio device and retry."));break;
            }}
            if let (Some(t),Some(store))=(tracker.as_mut(),score_store.as_deref_mut()){t.poll(j,a,input.transport,input.focused&&!input.quit,ticks_ns(),store);}
            // Also clear while the clock is unavailable or awaiting a new epoch.
            if !feedback_active{j.clear_feedback();}
            if j.assisted(){for lane in 0..4{input.lanes.0[lane].down=(!production||input.transport.accepts_input())&&j.engine.key_down(lane);}}
            if !j.complete {saved_result=None;}
            if j.complete && !j.restart_pending {
                playing=false;
                if production && (saved_result.is_none() || result_epoch!=j.attempt_epoch()){
                    let status=if let Some(status)=j.replay_status(){status}else if j.autoplay(){scores::SaveStatus::Autoplay}else if let (Some((c,_,_)),Some(store),Some(loaded))=(entry,score_store.as_deref_mut(),loaded.as_ref()){
                        let attempt=tracker.as_mut().and_then(analytics::Tracker::completed);
                        let status=store.save_with_attempt(&c.chart_id,&c.title,&c.artist,&c.difficulty,&loaded.chart,j,audio_rate,msd.as_ref().and_then(|v|v.as_ref().ok()).map(|v|v[0]),&options,attempt.as_ref()).unwrap_or_else(scores::SaveStatus::Failed);
                        if !matches!(&status,scores::SaveStatus::Saved{..}){if let Some(a)=attempt.as_ref(){store.persist_attempt(a);}}
                        status
                    }else if entry.is_some(){scores::SaveStatus::Failed("Score database unavailable".into())}else{scores::SaveStatus::Unranked};
                    result_bins=ui::results::timing_bins(j);
                    result_history=entry.map(|(c,_,_)|score_store.as_deref().ok_or_else(||"Score database unavailable".to_string()).and_then(|store|store.top_five(&c.chart_id,audio_rate)));
                    if let Some(Err(e))=&result_history{toasts.error("Unable to load score history.",e);}
                    match &status{
                        scores::SaveStatus::Failed(e)=>toasts.session_error("Score could not be saved.",e),
                        scores::SaveStatus::Replay{verified:false,..}=>toasts.session_error("Replay verification failed.","Recorded result does not match playback"),
                        _=>{},
                    }
                    result_epoch=j.attempt_epoch();
                    saved_result=Some(status);
                }
                if args.exit_on_complete{break;}
            }
        }
        let showing_results=production&&game.as_ref().is_some_and(|j|j.complete&&!j.restart_pending);
        if showing_results!=was_results {
            pacer.reset();metrics.clear_recent();overlay_stats=Default::default();
            if !showing_results{toasts.hide_active();}
            last_stats=Instant::now();was_results=showing_results;
        }
        let interval=last_frame.map(|t|frame_start.duration_since(t).as_secs_f64()*1000.0).unwrap_or(0.0);
        last_frame=Some(frame_start);
        let delta=frame_start.duration_since(sim_clock).as_secs_f64(); sim_clock=frame_start;
        if settings.animate {
            if audio.is_some() { sim_seconds=audio_snapshot.song_seconds.map(|s|game.as_ref().map(|j|j.chart_seconds(s)).unwrap_or(s)).unwrap_or_else(||game.as_ref().map(|j|j.chart_seconds(j.start)).unwrap_or(0.0)); }
            else { sim_seconds+=delta; }
        }
        let (ww,wh)=g.painter.canvas.window().size();
        let (pw,ph)=match g.painter.canvas.output_size(){Ok(v)=>v,Err(e)=>{result=Err(e.to_string());break;}};
        if pw==0 || ph==0 {std::thread::sleep(Duration::from_millis(50)); last_frame=None;pacer.reset();metrics.clear_recent();overlay_stats=Default::default();continue;}
        if ((input.performance&&!showing_results)||!production) && last_stats.elapsed()>=Duration::from_millis(250) {
            if !production {stats=metrics.summary();}
            if input.performance {
                let new_display=performance::DisplayInfo::query(g);
                if new_display.target_ms(settings.fps_limit)!=display.target_ms(settings.fps_limit) {metrics.clear_recent();}
                display=new_display;
                overlay_stats=metrics.overlay(display.target_ms(settings.fps_limit));
            }
            last_stats=Instant::now();
        }
        let old_vsync=settings.vsync;
        let old_fps=settings.fps_limit;
        let old_mode=input.ui_mode;
        g.run(|ctx| {
            if production {
                if theme_pending{if entry.is_none(){ui::theme::install_fonts(ctx);}ui::theme::apply(ctx,entry.map(|(_,_,t)|t).unwrap_or(&fallback_theme));theme_pending=false;}
                if let (Some(c),Some(j))=(loaded.as_ref(),game.as_ref()) {
                    let rating=msd.as_ref().and_then(|v|v.as_ref().ok()).map(|v|v[0]);
                    if !input.focused{replay_controls.clear_draft();}
                    input.nav.sync(true,Some(j),input.transport);
                    let actions=if j.complete&&!j.restart_pending {
                        if let Some(art)=result_art.as_mut(){art.poll(ctx);}
                        ui::results::draw(ctx,entry.map(|(_,_,t)|t).unwrap_or(&fallback_theme),c,j,audio_rate,rating,saved_result.as_ref().unwrap_or(&scores::SaveStatus::Unranked),&result_bins,input.library_session,entry.map(|(c,_,_)|c),result_art.as_ref(),result_history.as_ref(),&mut input.nav)
                    }else{ui::gameplay::draw(ctx,c,j,&options,audio_rate,rating,sim_seconds,input.transport,input.library_session,overlay_key,entry.map(|(_,_,t)|t).unwrap_or(&fallback_theme),&mut replay_controls,&mut input.nav)};
                    if actions.exit{input.back=input.library_session;input.quit=true;}
                    if actions.view_history{if let Some(scores::SaveStatus::Saved{id,..})=saved_result.as_ref(){open_history=Some(*id);input.back=true;input.quit=true;}}
                    if let (Some(a),Some(j))=(audio.as_ref(),game.as_mut()){
                        if actions.watch_replay {
                            let prepared=(||{
                                if a.position_at(ticks_ns()).is_none(){return Err("Audio clock unavailable; try again".to_string());}
                                let id=match saved_result.as_ref(){Some(scores::SaveStatus::Saved{id,..})=>*id,_=>return Err("No saved attempt".to_string())};
                                let chart_id=&entry.ok_or("Replay requires a library chart")?.0.chart_id;
                                let record=score_store.as_deref().ok_or("Score database unavailable")?.replay(id,chart_id)?;
                                record.prepare(&c.chart).and_then(|r|j.set_replay(r))
                            })();
                            match prepared{Ok(())=>{input.transport.retry(a,j,ticks_ns());input.lanes.clear();},Err(e)=>toasts.session_error("Unable to open replay.",&e)}
                        }
                        if actions.retry{replay_controls.clear_draft();input.transport.retry(a,j,ticks_ns());input.lanes.clear();}
                        if actions.toggle{input.transport.toggle(a,j,ticks_ns());input.lanes.clear();}
                        if let Some(target)=actions.seek.filter(|_|input.focused){input.transport.seek(a,j,ticks_ns(),target);input.lanes.clear();}
                        if let Some(speed)=actions.replay_speed{if j.replaying()&&input.focused&&input.transport.can_seek(){
                            if let Some(effective)=ui::gameplay::viewing_rate(audio_rate,speed){if a.try_send(Command::Rate(effective)){replay_controls.speed=speed;}}
                        }}
                    }
                }
                if showing_results&&game.as_ref().is_some_and(|j|j.complete&&!j.restart_pending){toasts.draw(ctx,entry.map(|(_,_,t)|t).unwrap_or(&fallback_theme));}
                if input.performance && !game.as_ref().is_some_and(|j|j.complete&&!j.restart_pending) {
                    performance::draw(ctx,entry.map(|(_,_,t)|t).unwrap_or(&fallback_theme),&overlay_stats,display,settings.vsync,settings.fps_limit,&renderer,overlay_key,settings.width);
                }
                return;
            }
            if input.performance {performance::draw(ctx,&fallback_theme,&overlay_stats,display,settings.vsync,settings.fps_limit,&renderer,overlay_key,settings.width);}
            egui::Window::new("P1-R01 / Render Lab").default_pos([12.0,12.0]).default_width(290.0).show(ctx,|ui| {
                ui.heading("Rendering foundation");
                if let Some(c)=loaded.as_ref() {
                    ui.label(&c.title);
                    ui.label(format!("{} | {} | {} notes",c.artist,c.info.difficulty,c.chart.notes().len()));
                    if let Some(Ok(scores))=&msd {
                        ui.label(format!("MSD {:.2} @ {:.2}x",scores[0],audio_rate));
                        ui.collapsing("MinaCalc skillsets",|ui|{for (name,value) in SKILLSETS.iter().zip(scores){ui.label(format!("{name}: {value:.2}"));}});
                    } else if let Some(Err(e))=&msd {ui.small(format!("MSD unavailable: {e}"));}
                    ui.monospace(format!("Beat {:.3} | Song {:.3}s",c.beat_at(sim_seconds),sim_seconds));
                    ui.small(format!("{}-style scroll; J4; offset {:+.1} ms",if settings.xmod{"X"}else{"C"},args.offset_ms));
                    if args.autoplay{ui.heading("AUTOPLAY — UNRANKED");}
                }
                ui.label(format!("Video: {driver} / renderer: {renderer}"));
                ui.label(format!("Window {ww}×{wh} | Output {pw}×{ph}"));
                ui.label(format!("DPI scale: {:.2}",ctx.pixels_per_point()));
                ui.monospace(format!("FPS {:.1} | p50 {:.2} ms\np95 {:.2} | p99 {:.2} ms",stats.0,stats.1,stats.2,stats.3));
                ui.small(&vsync_status);
                ui.separator();
                ui.checkbox(&mut input.ui_mode,"UI input mode (F1)");
                ui.label(if input.ui_mode {"UI mode: type or paste below"} else {"GAME mode: press D F J K"});
                ui.add_enabled_ui(input.ui_mode,|ui| {ui.text_edit_singleline(&mut text);});
                ui.small("Test text, IME, Ctrl+C / Ctrl+V; no lane events in UI mode.");
                ui.horizontal(|ui| {for (i,k) in ["D","F","J","K"].iter().enumerate() {let l=input.lanes.0[i];ui.label(format!("{k}:{} {}",l.presses,if l.down {"↓"}else{"·"}));}});
                ui.label(format!("SDL event queue age: {}",input.last_age_ms.map(|x|format!("{x:.3} ms")).unwrap_or_else(||"—".into())));
                ui.small("Not hardware input-to-display latency.");
                ui.separator();
                ui.horizontal_wrapped(|ui| {for (style,label) in Style::CHOICES{ui.selectable_value(&mut settings.style,style,label);}});
                if loaded.is_some(){ui.horizontal(|ui|{ui.selectable_value(&mut settings.xmod,false,"C-Mod");ui.selectable_value(&mut settings.xmod,true,"X-Mod");});}
                if settings.xmod{ui.add(egui::Slider::new(&mut settings.x_multiplier,0.25..=10.0).text("X multiplier"));}else{ui.add(egui::Slider::new(&mut settings.speed,150.0..=1200.0).text("Scroll px/s @720p"));}
                if loaded.is_none() {ui.add(egui::Slider::new(&mut settings.density,2.0..=32.0).text("Rows/s"));}
                ui.add(egui::Slider::new(&mut settings.width,0.25..=0.55).text("Field width"));
                ui.add(egui::Slider::new(&mut settings.opacity,0.0..=1.0).text("Field opacity"));
                ui.add(egui::Slider::new(&mut settings.intensity,0.0..=1.0).text("Input pulse"));
                ui.checkbox(&mut settings.reverse,"Reverse");
                if loaded.is_none() {ui.checkbox(&mut settings.animate,"Animate synthetic chart");}
                ui.checkbox(&mut settings.vsync,"Request VSync");
                ui.add(egui::Slider::new(&mut settings.fps_limit,0..=360).text("FPS cap (0 = off)"));
                if ui.button("Reset frame statistics").clicked(){metrics.clear_recent();stats=(0.0,0.0,0.0,0.0);}
                if ui.button(if entry.is_some(){"Back to library"}else{"Quit"}).clicked(){input.back=entry.is_some();input.quit=true;}
                ui.small(if game.is_some(){"DFJK: judged hit sounds; F1: UI mode; F2: retry; F3: pause"}else{"DFJK triggers input sound, not judged hits."});
            });
            if let Some(a)=audio.as_ref() {
                egui::Window::new("P1-R02 / Audio Lab").default_pos([850.0,12.0]).default_width(300.0).show(ctx,|ui| {
                    ui.small(&a.description);
                    ui.monospace(format!("Song time: {} | epoch {}",audio_snapshot.song_seconds.map(|x|format!("{x:.3}s")).unwrap_or_else(||"warming up".into()),audio_snapshot.epoch));
                    ui.label(format!("Buffer: {} frames | lead {:.2} ms",audio_snapshot.buffer_frames,audio_snapshot.playback_lead_ms));
                    ui.label(format!("Mapping residual: {:?} ms",audio_snapshot.mapping_residual_ms));
                    ui.label(format!("Playback continuity residual: {:?} ms",audio_snapshot.continuity_ms));
                    ui.label(format!("Last input-to-predicted-buffer: {:?} ms",audio_snapshot.last_hit_ms));
                    ui.small("Estimates only; not measured DAC or acoustic latency.");
                    ui.label(format!("Callbacks {} | stream errors {}",audio_snapshot.callbacks,audio_snapshot.stream_errors));
                    ui.label(format!("Queue drops: cmd {} / clock {} / hit {}",audio_snapshot.command_drops,audio_snapshot.clock_drops,audio_snapshot.hit_drops));
                    ui.label(format!("Voice steals {} | clamped samples {}",audio_snapshot.voice_steals,audio_snapshot.clipped_samples));
                    ui.horizontal(|ui| {
                        if ui.button(if playing {"Pause music"} else {"Resume music"}).clicked() {playing=!playing;if let Some(j)=game.as_mut(){j.clear(a,ticks_ns());input.lanes.clear();}a.send(Command::Playing(playing));}
                        if ui.button("Restart").clicked() {playing=true;if let Some(j)=game.as_mut(){j.restart();input.lanes.clear();}a.send(Command::Restart);}
                    });
                    if game.is_none(){if ui.add(egui::Slider::new(&mut audio_rate,0.5..=2.0).text("Music rate")).changed() { a.send(Command::Rate(audio_rate)); }}else{ui.label(format!("Rate: {:.2}x (fixed per attempt; --rate)",audio_rate));}
                    if ui.add(egui::Slider::new(&mut music_volume,0.0..=1.0).text("Music volume")).changed() {a.send(Command::MusicVolume(music_volume));}
                    if ui.add(egui::Slider::new(&mut hit_volume,0.0..=1.0).text("Hit volume")).changed() {a.send(Command::HitVolume(hit_volume));}
                    ui.label("Hit sound: Percussive");
                });
            }
            if let Some(j)=game.as_ref(){
                let s=&j.engine.score;
                egui::Window::new(if j.complete {"Results"}else{"P1-R04 / Judgment"}).default_pos([12.0,440.0]).default_width(275.0).show(ctx,|ui|{
                    if j.autoplay(){ui.label("AUTOPLAY / UNRANKED");}
                    ui.heading(format!("Wife3 {:.2}%",if j.complete{s.final_accuracy()}else{s.accuracy()}));
                    ui.label(format!("Combo {} | Max {}",s.combo,s.max_combo));
                    ui.label(format!("{} / {} heads",s.judged_heads,s.total_heads));
                    if let Some(k)=j.last {ui.heading(format!("{k:?}"));}
                    for (name,n) in ["W1","W2","W3","W4","W5","Miss"].iter().zip(s.counts){ui.label(format!("{name}: {n}"));}
                    ui.label(format!("Held {} | Dropped {}",s.held,s.dropped));
                    ui.label(format!("Mines hit {} | Avoided {}",s.mines_hit,s.mines_avoided));
                    ui.small(format!("Late inputs {} | Clock rejects {}",j.engine.late_edges,j.clock_rejected));
                    if j.complete {if let Some(Ok(scores))=&msd {ui.label(format!("Chart MSD: {:.2} @ {:.2}x",scores[0],audio_rate));}ui.label(format!("Grade: {} | Mean offset: {:?} ms",s.grade(),s.mean_offset_ms()));ui.label("Chart complete. F2 restart or Esc quit.");}
                });
            }
        });
        if old_mode!=input.ui_mode {input.lanes.clear();if let (Some(a),Some(j))=(audio.as_ref(),game.as_mut()){j.clear(a,ticks_ns());}}
        if text_input_active != input.ui_mode {
            // Start/stop SDL text events explicitly for the debug input mode.
            let raw=g.painter.canvas.window().raw();
            unsafe { if input.ui_mode { sdl3::sys::keyboard::SDL_StartTextInput(raw); } else { sdl3::sys::keyboard::SDL_StopTextInput(raw); } }
            text_input_active=input.ui_mode;
        }
        track!();
        if old_vsync!=settings.vsync {vsync_status=match set_vsync(g,settings.vsync){Ok(())=>format!("requested {}: accepted",settings.vsync),Err(e)=>format!("request failed: {e}")};display=performance::DisplayInfo::query(g);}
        if old_vsync!=settings.vsync || old_fps!=settings.fps_limit {pacer.reset();metrics.clear_recent();overlay_stats=Default::default();}
        // One clear, SDL game pass, SDL texture, egui pass, ONE present.
        g.clear([23,29,40,255]);
        let mut note_render_ms=None;
        if !(production&&game.as_ref().is_some_and(|j|j.complete&&!j.restart_pending)){
        if let Some(bg)=background.as_mut(){
            // Raw audio source time (not chart offset or wall time); epoch resets video on retry.
            let clock=audio.as_ref().and_then(|a|a.song_at(ticks_ns()));
            if let Err(e)=bg.draw(&mut g.painter.canvas,clock,pw,ph){eprintln!("Quatrill background disabled: {e}");background=None;}
        }
        // Sample the already-polled audio clock immediately before drawing notes.
        // No additional audio poll, engine update, offset change or extrapolation.
        let render_ns=ticks_ns();
        let render_seconds=if production&&input.transport.accepts_input() {
            audio.as_ref().and_then(|a|a.position_at(render_ns))
                .filter(|(_,epoch,playing)|*playing&&*epoch==audio_snapshot.epoch)
                .map(|(s,_,_)|game.as_ref().map(|j|j.chart_seconds(s)).unwrap_or(s))
                .unwrap_or(sim_seconds)
        }else{sim_seconds};
        // Only note rendering sees visual correction; HUD, replay seek and MV retain the original clocks.
        let viewing_rate=if game.as_ref().is_some_and(|j|j.replaying()){audio_rate*replay_controls.speed}else{audio_rate};
        let render_seconds=game.as_ref().map_or(render_seconds,|j|j.timing.render_seconds(render_seconds,viewing_rate));
        let note_render_start=capture.then(Instant::now);
        if let Err(e)=render::draw(&mut g.painter.canvas,&settings,&input.lanes,render_seconds,render_ns,loaded.as_ref().zip(scroll_index.as_ref()),audio_rate,game.as_ref().map(|j|(&j.engine,&j.feedback)),!production||input.transport.accepts_input()){result=Err(e);break;}
        note_render_ms=note_render_start.map(|start|start.elapsed().as_secs_f64()*1000.0);
        }
        if let Some(texture)=native_texture.as_ref() {if let Err(e)=g.painter.canvas.copy(texture,None::<FRect>,FRect::new(pw as f32-52.0,8.0,44.0,44.0)){result=Err(e.to_string());break;}}
        g.paint();
        let present_start=Instant::now();
        g.present();
        let end=Instant::now();
        if capture||(input.performance&&!showing_results)||!production {metrics.push(Frame {elapsed_ms:started.elapsed().as_secs_f64()*1000.0,interval_ms:interval,work_ms:present_start.duration_since(frame_start).as_secs_f64()*1000.0,present_ms:end.duration_since(present_start).as_secs_f64()*1000.0,note_render_ms},capture);}
        redraw=old_mode!=input.ui_mode || old_vsync!=settings.vsync || pulse_active;
        next_repaint=end+g.repaint_delay().min(if audio.is_some() {Duration::from_millis(100)} else {Duration::from_secs(3600)});
        if production&&game.as_ref().is_some_and(|j|j.complete&&!j.restart_pending){
            pacer.reset();
            if let Some(wait)=Duration::from_millis(16).checked_sub(frame_start.elapsed()){std::thread::sleep(wait);}
        }else if settings.animate || pulse_active {
            pacer.wait(frame_start,settings.fps_limit);
        }else{pacer.reset();}
    }
    // Do not advance accounting against a stale audio anchor after failure.
    // An already-open manual attempt is finalized as Interrupted below; no
    // new attempt or score/replay may be created on this failure path.
    if !audio_failed{track!();}
    if let (Some(mut t),Some(store))=(tracker.take(),score_store.as_deref_mut()){
        t.end(if result.is_err(){analytics::Outcome::Interrupted}else{analytics::Outcome::Abandoned},store);
    }
    if let Some(a)=audio.take() {
        if let Err(e)=a.finish(ticks_ns(),args.capture.as_deref()) { if result.is_ok() {result=Err(e);} }
    }
    // egui-sdl3 enables SDL unsafe_textures; explicitly destroy while renderer is alive.
    if let Some(texture)=native_texture{unsafe { texture.destroy(); }}
    if let Some(bg)=background.take(){
        if let Some(dir)=args.capture.as_ref(){std::fs::write(dir.join("background-summary.txt"),bg.report()).map_err(|e|e.to_string())?;}
        drop(bg);
    }
    drop(creator);
    if text_input_active { unsafe {sdl3::sys::keyboard::SDL_StopTextInput(g.painter.canvas.window().raw());} }
    if let Some(dir)=args.capture {
        metrics.write(&dir).map_err(|e|e.to_string())?;
        if let Some(j)=game.as_ref(){j.write(&dir)?;}
        let display=performance::DisplayInfo::query(g);
        std::fs::write(dir.join("environment.txt"),format!("actual_vsync={:?}\ndisplay_refresh_hz={:?}\nframe_pacer=absolute_deadline\nwork_ms_scope=full_loop_before_present\nnote_render_ms_scope=cpu_wall_time_render_draw_only\nvideo_driver={driver}\nrenderer={renderer}\nrequested_vsync={}\nvsync_status={vsync_status}\nfps_cap={}\nanimate={}\nwindow_session={}\n",display.vsync,display.refresh_hz,settings.vsync,settings.fps_limit,settings.animate,std::env::var("XDG_SESSION_TYPE").unwrap_or_default())).map_err(|e|e.to_string())?;
        std::fs::write(dir.join("feedback-settings.txt"),format!("mode={feedback_mode:?}\nrate={audio_rate}\nchart_index={}\noffset_ms={}\nautoplay={}\nvisual_intensity={}\nhit_volume={}\nhit_sound={:?}\nscroll_speed={}\nxmod={}\nx_multiplier={}\nfield_width={}\nreverse={}\nstyle={:?}\nhud_animation={}\ndynamic_feedback={}\nbackground_video={}\nbackground_brightness={}\n",args.chart,args.offset_ms,args.autoplay,settings.intensity,hit_volume,options.hit_sound,settings.speed,settings.xmod,settings.x_multiplier,settings.width,settings.reverse,settings.style,options.hud_animation,feedback_mode.dynamic(),options.background_video,options.background_brightness)).map_err(|e|e.to_string())?;
        println!("Capture: {} ({} frames, {} lane events)",dir.display(),metrics.captured.len(),metrics.input_events.len());
    }
    result.map(|_|(input.back,game.is_some(),open_history))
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
