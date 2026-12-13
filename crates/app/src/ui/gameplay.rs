//! P2-R03: persistent gameplay options, audio-clock transport and presentation.
use super::{icons::Icon, widgets as qw};
use egui_sdl3::{egui::{self, Align2, Color32, FontId, Pos2, Rect, Vec2}, sdl3::keyboard::Scancode};
use quatrill_content::LoadedChart;
use quatrill_core::judgment::Judgment;
use quatrill_media::{Audio, Command};
use serde::{Deserialize, Serialize};
use super::{session_nav::{SessionNav,Action as SA},navigation::controller::TargetKind};
use crate::{feedback::{Mode,Sound,VISUAL_REFERENCE,visual_gain},game::Game, render::{Settings, Style}, ticks_ns};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Coloring { Lane, Beat }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Hud { Standard, Minimal }

/// Default fraction of the viewport occupied by the four-lane field.
pub const DEFAULT_FIELD_WIDTH: f32 = 0.30;
pub const DEFAULT_FIELD_OPACITY: f32 = 0.65;
pub const DEFAULT_BACKGROUND_BRIGHTNESS: f32 = 0.20;
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub style: Style, pub coloring: Coloring, pub hud: Hud, pub reverse: bool,
    pub speed: f32, pub xmod: bool, pub x_multiplier: f32,
    pub width: f32, pub opacity: f32, pub keys: [String;4],
    pub visual_intensity:f32, pub hit_sound:Sound, pub hit_volume:f32, pub dynamic_feedback:bool,
    pub background_brightness:f32, pub background_video:bool,
    pub music_volume:f32,pub offset_ms:f64,pub visual_offset_ms:f64,pub vsync:bool,pub fps_limit:u32,
    pub lane_colors: [[u8;3];4], pub beat_colors: [[u8;3];5],
}
impl Default for Options {
    fn default()->Self { Self { style:Style::Block, coloring:Coloring::Lane, hud:Hud::Standard,
        reverse:false, speed:550.0, xmod:false, x_multiplier:2.0, width:DEFAULT_FIELD_WIDTH, opacity:DEFAULT_FIELD_OPACITY,
        visual_intensity:VISUAL_REFERENCE,hit_sound:Sound::Percussive,hit_volume:quatrill_media::DEFAULT_HIT_VOLUME,dynamic_feedback:true,
        background_brightness:DEFAULT_BACKGROUND_BRIGHTNESS,background_video:true,
        music_volume:0.75,offset_ms:0.0,visual_offset_ms:0.0,vsync:true,fps_limit:0,
        keys:["D","F","J","K"].map(str::to_owned),
        lane_colors:[[112,190,235],[173,151,232],[112,190,235],[231,151,167]],
        beat_colors:[[232,119,119],[117,167,235],[170,214,126],[228,199,111],[188,155,232]],
    } }
}
fn bounded(x:f32,lo:f32,hi:f32,default:f32)->f32 {if x.is_finite(){x.clamp(lo,hi)}else{default}}
impl Options {
    pub fn normalize(&mut self) {
        let d=Self::default();
        self.speed=bounded(self.speed,150.0,1200.0,d.speed);
        self.x_multiplier=bounded(self.x_multiplier,0.25,10.0,d.x_multiplier);
        self.width=bounded(self.width,0.25,0.55,d.width);
        self.opacity=bounded(self.opacity,0.0,1.0,d.opacity);
        self.visual_intensity=bounded(self.visual_intensity,0.0,1.0,d.visual_intensity);
        self.hit_volume=bounded(self.hit_volume,0.0,1.0,d.hit_volume);
        self.background_brightness=bounded(self.background_brightness,0.0,1.0,d.background_brightness);
        self.music_volume=bounded(self.music_volume,0.0,1.0,d.music_volume);
        self.offset_ms=crate::timing::normalize_ms(self.offset_ms);
        self.visual_offset_ms=crate::timing::normalize_ms(self.visual_offset_ms);
        self.fps_limit=self.fps_limit.min(1000);
        if self.bindings().is_err(){self.keys=d.keys;}
    }
    /// Applying calibration must never change the other offset or any play option.
    pub fn apply_calibration(&mut self,mode:crate::calibration::Mode,value:f64){
        let value=crate::timing::normalize_ms(value);
        match mode{crate::calibration::Mode::Audio=>self.offset_ms=value,crate::calibration::Mode::Visual=>self.visual_offset_ms=value}
    }
    pub fn reset_gameplay(&mut self){
        // Timing now has its own section and explicit Reset controls.
        let (global,visual)=(self.offset_ms,self.visual_offset_ms);
        *self=Self::default();self.offset_ms=global;self.visual_offset_ms=visual;
    }
    pub fn bindings(&self)->Result<[Scancode;4],String> {
        let mut result=[Scancode::D,Scancode::F,Scancode::J,Scancode::K];
        for (i,name) in self.keys.iter().enumerate(){
            if name.contains('\0'){return Err("Invalid key name".into());}
            let key=Scancode::from_name(name.trim()).filter(|k|*k!=Scancode::Unknown).ok_or_else(||format!("Unknown key: {name}"))?;
            if matches!(key,Scancode::Escape|Scancode::F1|Scancode::F2|Scancode::F3){return Err(format!("Reserved control: {name}"));}
            if result[..i].contains(&key){return Err("Each lane needs a different key".into());}
            result[i]=key;
        }
        Ok(result)
    }
    pub fn feedback_mode(&self)->Mode{if self.dynamic_feedback{Mode::H3}else{Mode::H2}}
    pub fn apply(&self,s:&mut Settings){
        s.intensity=self.visual_intensity;
        s.style=self.style;s.speed=self.speed;s.xmod=self.xmod;s.x_multiplier=self.x_multiplier;
        s.width=self.width;s.opacity=self.opacity;s.reverse=self.reverse;s.coloring=self.coloring;
        s.lane_colors=self.lane_colors;s.beat_colors=self.beat_colors;s.key_labels=self.keys.clone();
    }
}
/// StepMania rows use 48 units per beat. More unusual subdivisions share Other.
pub fn beat_color_index(row:i32)->usize {let r=row.rem_euclid(48);if r==0{0}else if r%24==0{1}else if r%16==0{2}else if r%12==0{3}else{4}}

/// Consistent editable value and Reset; narrow panels wrap the label first.
#[allow(dead_code)]
pub fn offset_control(ui:&mut egui::Ui,label:&str,value:&mut f64,help:&str)->bool{
    let mut focused=false;
    let wide=ui.available_width()>=300.0;
    if !wide{ui.label(label).on_hover_text(help);}
    ui.horizontal_wrapped(|ui|{
        if wide{
            ui.allocate_ui_with_layout(egui::vec2(120.0,0.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{ui.label(label).on_hover_text(help);});
        }
        let response=ui.add_sized([100.0,ui.spacing().interact_size.y],egui::DragValue::new(value).range(-500.0..=500.0).speed(0.1).fixed_decimals(1).suffix(" ms")).on_hover_text(help);
        focused=response.has_focus();
        if ui.button("Reset").clicked(){*value=0.0;response.surrender_focus();focused=false;}
        *value=crate::timing::normalize_ms(*value);
    });
    focused
}

/// Settings owns the Calibrate navigation action; timing controls share a row geometry.
pub fn timing_ui(ui:&mut egui::Ui,o:&mut Options,nav:&mut super::settings_nav::SettingsNav,frame:&super::navigation::controller::NavFrame,t:&super::theme::Theme)->bool{
    use super::settings_nav as n;
    nav.row(n::TIMING);ui.push_id("global-offset",|ui|nav.offset(frame,ui,t,n::id("global-offset"),"Global Offset",&mut o.offset_ms,n::id("global-reset")));
    nav.row(n::TIMING);ui.push_id("visual-offset",|ui|nav.offset(frame,ui,t,n::id("visual-offset"),"Visual Offset",&mut o.visual_offset_ms,n::id("visual-reset")));
    ui.add_space(6.0);nav.row(n::TIMING);
    ui.horizontal_wrapped(|ui|{let r=qw::action_button(ui,t,Icon::Target,"Calibrate",true);let start=nav.button(frame,ui,t,n::TIMING,n::id("calibrate"),r);ui.small("Calibrate audio and visual timing.");start}).inner
}

pub fn options_ui(ui:&mut egui::Ui,o:&mut Options,key_draft:&mut [String;4],notice:&mut String,nav:&mut super::settings_nav::SettingsNav,frame:&super::navigation::controller::NavFrame,t:&super::theme::Theme){
    use super::settings_nav as n;
    macro_rules! select{($ui:expr,$g:expr,$id:expr,$selected:expr,$label:expr)=>{{let r=$ui.selectable_label($selected,$label);nav.button(frame,$ui,t,$g,$id,r)}};}
    macro_rules! button{($ui:expr,$g:expr,$id:expr,$icon:expr,$label:expr)=>{{let r=qw::action_button($ui,t,$icon,$label,true);nav.button(frame,$ui,t,$g,n::id($id),r)}};}
    macro_rules! toggle{($g:expr,$id:expr,$v:expr,$label:expr)=>{{nav.row($g);let mut v=$v;let r=ui.checkbox(&mut v,$label);if nav.button(frame,ui,t,$g,n::id($id),r){$v=!$v;}}};}
    macro_rules! slider{($g:expr,$id:expr,$label:expr,$v:expr,$lo:expr,$hi:expr,$step:expr,$enabled:expr)=>{{nav.row($g);nav.slider(frame,ui,t,$g,n::id($id),$label,&mut $v,$lo,$hi,$step,$enabled);}};}
    nav.row(n::FIELD);ui.horizontal_wrapped(|ui|{ui.label("Notes");for (i,(v,label)) in [(Style::Arrow,"Arrow"),(Style::Circle,"Circle"),(Style::Block,"Block")].into_iter().enumerate(){if select!(ui,n::FIELD,n::indexed("style",i),o.style==v,label){o.style=v;}}});
    nav.row(n::FIELD);ui.horizontal_wrapped(|ui|{ui.label("Coloring");for (i,(v,label)) in [(Coloring::Lane,"Lane"),(Coloring::Beat,"Beat")].into_iter().enumerate(){if select!(ui,n::FIELD,n::indexed("coloring",i),o.coloring==v,label){o.coloring=v;}}});
    nav.row(n::FIELD);ui.horizontal_wrapped(|ui|{match o.coloring{Coloring::Lane=>{for (i,c) in o.lane_colors.iter_mut().enumerate(){ui.label(format!("{}",i+1));nav.color(frame,ui,t,n::indexed("lane-color",i),&format!("Lane {} color",i+1),c);}},Coloring::Beat=>{for (i,(label,c)) in ["4th","8th","12th","16th","Other"].iter().zip(&mut o.beat_colors).enumerate(){ui.label(*label);nav.color(frame,ui,t,n::indexed("beat-color",i),&format!("{label} color"),c);}}}});
    nav.row(n::FIELD);ui.horizontal(|ui|{ui.label("HUD");for (i,(v,label)) in [(Hud::Standard,"Standard"),(Hud::Minimal,"Minimal")].into_iter().enumerate(){if select!(ui,n::FIELD,n::indexed("hud",i),o.hud==v,label){o.hud=v;}}});
    slider!(n::FIELD,"width","NoteField width",o.width,0.25,0.55,0.01,true);
    slider!(n::FIELD,"opacity","NoteField opacity",o.opacity,0.0,1.0,0.01,true);
    toggle!(n::FIELD,"reverse",o.reverse,"Reverse (downscroll)");
    nav.row(n::FIELD);ui.horizontal(|ui|{if select!(ui,n::FIELD,n::id("cmod"),!o.xmod,"C-Mod"){o.xmod=false;}if select!(ui,n::FIELD,n::id("xmod"),o.xmod,"X-Mod"){o.xmod=true;}});
    if o.xmod{slider!(n::FIELD,"x-speed","X multiplier",o.x_multiplier,0.25,10.0,0.05,true);}else{slider!(n::FIELD,"c-speed","C-Mod",o.speed,150.0,1200.0,10.0,true);}
    ui.label("Lane keys (SDL physical key names; e.g. D, F, J, K, Left, Space)");
    nav.row(n::KEYS);ui.horizontal_wrapped(|ui|{for (i,k) in key_draft.iter_mut().enumerate(){ui.label(format!("{}",i+1));nav.text(frame,ui,t,n::KEYS,n::indexed("lane-key",i),&format!("Lane {} key",i+1),k,85.0);}});
    nav.row(n::KEYS);ui.horizontal(|ui|{if button!(ui,n::KEYS,"apply-keys",Icon::Check,"Apply keys"){let mut next=o.clone();next.keys=key_draft.clone();match next.bindings(){Ok(_)=>{o.keys=next.keys;*notice="Lane keys updated".into();},Err(e)=>*notice=e}}if button!(ui,n::KEYS,"reset-gameplay",Icon::Retry,"Reset gameplay defaults"){o.reset_gameplay();*key_draft=o.keys.clone();*notice="Gameplay defaults restored (timing preserved)".into();}});
    ui.small("Esc, F1, F2 and F3 are reserved. Music rate and autoplay are selected before play.");
    ui.separator();ui.label("Hit feedback");
    slider!(n::FEEDBACK,"visual-intensity","Visual intensity",o.visual_intensity,0.0,1.0,0.01,true);
    nav.row(n::FEEDBACK);ui.horizontal_wrapped(|ui|{ui.label("Hit sound");for (i,(v,label)) in [(Sound::Off,"Off"),(Sound::Percussive,"Percussive")].into_iter().enumerate(){if select!(ui,n::FEEDBACK,n::indexed("hit-sound",i),o.hit_sound==v,label){o.hit_sound=v;}}});
    let sound_enabled=o.hit_sound!=Sound::Off;slider!(n::FEEDBACK,"hit-volume","Hit sound volume",o.hit_volume,0.0,1.0,0.01,sound_enabled);
    toggle!(n::FEEDBACK,"dynamic-feedback",o.dynamic_feedback,"Dynamic hit feedback (experimental)");
    ui.separator();ui.label("Background / Video");
    slider!(n::BACKGROUND,"brightness","Background brightness",o.background_brightness,0.0,1.0,0.01,true);
    toggle!(n::BACKGROUND,"background-video",o.background_video,"Background video");
    ui.small("0 brightness disables background media. Video is always muted.");
    ui.separator();ui.label("Audio / display");
    slider!(n::AUDIO,"music-volume","Music volume",o.music_volume,0.0,1.0,0.01,true);
    nav.row(n::AUDIO);ui.horizontal_wrapped(|ui|{
        ui.label("Present mode");
        if select!(ui,n::AUDIO,n::id("vsync"),o.vsync&&o.fps_limit==0,"VSync"){o.vsync=true;o.fps_limit=0;}
        if select!(ui,n::AUDIO,n::id("fixed-fps"),!o.vsync&&o.fps_limit>0,"Fixed FPS"){o.vsync=false;if o.fps_limit==0{o.fps_limit=120;}}
        if select!(ui,n::AUDIO,n::id("unlimited"),!o.vsync&&o.fps_limit==0,"Unlimited"){o.vsync=false;o.fps_limit=0;}
    });
    if !o.vsync&&o.fps_limit>0{
        nav.row(n::AUDIO);nav.fps(frame,ui,t,n::id("fps-cap"),&mut o.fps_limit);
        nav.row(n::AUDIO);ui.horizontal_wrapped(|ui|{for fps in [60,120,144,240]{let r=ui.button(fps.to_string());if nav.button(frame,ui,t,n::AUDIO,n::indexed("fps-preset",fps as usize),r){o.fps_limit=fps;}}});
    }else if o.vsync&&o.fps_limit>0{ui.small(format!("Legacy combined mode: VSync + {} FPS cap. Select a mode above to change it.",o.fps_limit));}
    let key=crate::performance::shortcut(&o.bindings().unwrap_or([Scancode::D,Scancode::F,Scancode::J,Scancode::K]));
    ui.small(format!("{key:?}: toggle performance overlay during play (off by default)."));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport { Running, Pausing, Paused, Countdown{until:u64}, Resuming, Restarting{epoch:u64}, Seeking{epoch:u64} }
impl Default for Transport {fn default()->Self{Self::Running}}
impl Transport {
    pub fn accepts_input(self)->bool{matches!(self,Self::Running)}
    pub fn observe(&mut self,position:Option<(f64,u64,bool)>,now:u64)->Option<Command>{
        match *self {
            Self::Pausing if position.is_some_and(|(_,_,p)|!p)=>*self=Self::Paused,
            Self::Countdown{until} if now>=until=>{*self=Self::Resuming;return Some(Command::Playing(true));},
            Self::Resuming if position.is_some_and(|(_,_,p)|p)=>*self=Self::Running,
            Self::Seeking{epoch} if position.is_some_and(|(_,e,p)|e>epoch&&!p)=>*self=Self::Paused,
            Self::Restarting{epoch} if position.is_some_and(|(_,e,_)|e>epoch)=>*self=Self::Running,
            _=>{}
        }None
    }
    pub fn toggle(&mut self,a:&Audio,j:&mut Game<'_>,now:u64){
        if j.complete&&!j.restart_pending{return;}
        match *self {
            Self::Running|Self::Resuming=>self.pause(a,j,now),
            Self::Paused if j.replaying()=>{if a.try_send(Command::Playing(true)){*self=Self::Resuming;}},
            Self::Paused=>*self=Self::Countdown{until:now.saturating_add(3_000_000_000)},
            Self::Countdown{..}=>*self=Self::Paused,
            _=>{}
        }
    }
    pub fn pause(&mut self,a:&Audio,j:&mut Game<'_>,now:u64){
        if j.complete&&!j.restart_pending{return;}
        match *self {
            Self::Running|Self::Resuming=>{if a.try_send(Command::Playing(false)){j.clear(a,now);*self=Self::Pausing;}},
            Self::Countdown{..}=>*self=Self::Paused,
            _=>{}
        }
    }
    pub fn retry(&mut self,a:&Audio,j:&mut Game<'_>,now:u64){
        if matches!(self,Self::Restarting{..}|Self::Seeking{..}){return;}
        if let Some((_,epoch,_))=a.position_at(now){if a.try_send(Command::Restart){j.restart_from(epoch);*self=Self::Restarting{epoch};}}
    }
    pub fn can_seek(self)->bool{matches!(self,Self::Running|Self::Paused)}
    pub fn seek(&mut self,a:&Audio,j:&mut Game<'_>,now:u64,seconds:f64){
        if !self.can_seek()||!j.replaying()||j.complete||!seconds.is_finite(){return;}
        if let Some((_,epoch,_))=a.position_at(now){
            if a.try_send(Command::SeekPaused(seconds.clamp(j.start,j.end))){
                j.seek_from(epoch);*self=Self::Seeking{epoch};
            }
        }
    }
    fn countdown(self,now:u64)->Option<u64>{if let Self::Countdown{until}=self{Some(until.saturating_sub(now).div_ceil(1_000_000_000).max(1))}else{None}}
}
#[derive(Default)]
pub struct Actions {pub toggle:bool,pub retry:bool,pub exit:bool,pub watch_replay:bool,pub view_history:bool,pub seek:Option<f64>,pub replay_speed:Option<f64>}
fn snap_pixel(v:f32,scale:f32)->f32{(v*scale).round()/scale}
fn label(p:&egui::Painter,pos:Pos2,align:Align2,text:impl ToString,size:f32,color:Color32){
    let scale=p.pixels_per_point();
    let galley=p.layout_no_wrap(text.to_string(),FontId::proportional(snap_pixel(size,scale).max(1.0/scale)),color);
    // Snap the final top-left position, not just its center/right anchor.
    let origin=align.anchor_size(pos,galley.size()).min;
    p.galley(Pos2::new(snap_pixel(origin.x,scale),snap_pixel(origin.y,scale)),galley,color);
}
fn judgment_text(j:Judgment)->(&'static str,Color32){let (n,rgb)=match j{Judgment::W1=>("Marvelous",[146,224,242]),Judgment::W2=>("Perfect",[241,219,148]),Judgment::W3=>("Great",[159,216,158]),Judgment::W4=>("Good",[180,175,232]),Judgment::W5=>("Boo",[239,179,130]),Judgment::Miss=>("Miss",[242,129,129]),Judgment::Held=>("Held",[159,216,158]),Judgment::Dropped=>("Dropped",[242,129,129]),Judgment::MineHit=>("Mine",[242,129,129]),Judgment::MineAvoided=>("",[220,230,235])};(n,Color32::from_rgb(rgb[0],rgb[1],rgb[2]))}
pub fn progress(seconds:f64,start:f64,end:f64)->f32 {if end<=start{0.0}else{((seconds-start)/(end-start)).clamp(0.0,1.0) as f32}}
/// Row origins in logical points, with gaps between measured text bounds.
fn feedback_row_offsets(h:[f32;4])->[f32;4]{
    let combo=h[0]+8.0;
    let caption=combo+h[1]+5.0;
    [0.0,combo,caption,caption+h[2]+7.0]
}
fn feedback_stack_top(receptor:f32,gap:f32,height:f32,reverse:bool,top:f32,bottom:f32)->f32{
    let desired=if reverse{receptor-gap-height}else{receptor+gap};
    desired.clamp(top,(bottom-height).max(top))
}
/// HUD is drawn in logical points, independent of application light/dark palette.
pub struct ReplayControls {draft:Option<f64>,pub speed:f64}
impl ReplayControls {pub fn new()->Self{Self{draft:None,speed:1.0}}pub fn clear_draft(&mut self){self.draft=None;}}
fn clock_text(seconds:f64)->String{
    let t=seconds.abs().floor() as u64;
    format!("{}{}:{:02}",if seconds<0.0{"-"}else{""},t/60,t%60)
}
/// Viewing speed is relative to the recorded rate; never changes score semantics.
pub fn viewing_rate(recorded:f64,speed:f64)->Option<f64>{
    let rate=recorded*speed;
    (speed.is_finite()&&speed>0.0&&(0.5..=2.0).contains(&rate)).then_some(rate)
}
fn replay_dock(ctx:&egui::Context,j:&Game<'_>,rate:f64,seconds:f64,transport:Transport,t:&super::theme::Theme,controls:&mut ReplayControls,actions:&mut Actions,nav:&mut SessionNav)->f32{
    let source=(seconds-j.chart_seconds(0.0)).clamp(j.start,j.end);
    let enabled=transport.can_seek()&&!j.restart_pending;
    let mut root=egui::Ui::new(ctx.clone(),egui::Id::new("replay-dock-root"),egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(ctx.content_rect()));
    egui::Panel::bottom("replay-dock").frame(egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::symmetric(8,4))).show_inside(&mut root,|ui|{
        // Local compact controls; do not change the global QDS or gameplay HUD.
        ui.spacing_mut().item_spacing=Vec2::new(6.0,3.0);
        ui.spacing_mut().button_padding=Vec2::new(6.0,2.0);
        ui.spacing_mut().interact_size.y=20.0;
        for style in [egui::TextStyle::Button,egui::TextStyle::Body,egui::TextStyle::Small] {
            if let Some(font)=ui.style_mut().text_styles.get_mut(&style){font.size=12.0;}
        }
        if !enabled{controls.clear_draft();}
        let mut target=nav.timeline().or(controls.draft).unwrap_or(source);
        let width=ui.available_width().max(1.0);
        let response=ui.scope(|ui|{
            ui.spacing_mut().slider_width=width;
            // The default QDS extreme background equals the panel surface.
            // Override only the timeline: visible track, elapsed fill, square handle.
            let v=ui.visuals_mut();
            v.extreme_bg_color=t.border;
            v.selection.bg_fill=t.accent;
            v.slider_trailing_fill=true;
            v.widgets.noninteractive.bg_fill=t.border;
            v.widgets.noninteractive.weak_bg_fill=t.border;
            for w in [&mut v.widgets.inactive,&mut v.widgets.hovered,&mut v.widgets.active]{
                w.bg_fill=t.accent;w.weak_bg_fill=t.accent;w.bg_stroke=egui::Stroke::new(1.0_f32,t.text);
            }
            ui.add_enabled(enabled,egui::Slider::new(&mut target,j.start..=j.end).show_value(false))
        }).inner;
        nav.row();nav.track(ui,t,SA::Timeline,TargetKind::Slider,&response);
        // Preview while dragging; commit only once on release (or a keyboard edit).
        if enabled&&nav.timeline().is_none() {
            if response.is_pointer_button_down_on(){controls.draft=Some(target);}
            else if controls.draft.take().is_some()||response.changed(){actions.seek=Some(target);}
        }
        ui.horizontal_wrapped(|ui|{
            // Give transport controls room to breathe, including wrapped rows.
            ui.spacing_mut().item_spacing=Vec2::new(10.0,6.0);
            nav.row();
            for (legal,label,tooltip,action) in [(enabled,"(F3)",if transport==Transport::Paused{"Play (F3)"}else{"Pause (F3)"},SA::Toggle),(enabled,"","Seek back 5 seconds",SA::Back5),(enabled,"","Seek forward 5 seconds",SA::Forward5),(!matches!(transport,Transport::Seeking{..}|Transport::Restarting{..}),"(F2)","Restart (F2)",SA::Retry)]{
                let icon=match action{SA::Toggle=>if transport==Transport::Paused{Icon::Play}else{Icon::Pause},SA::Back5=>Icon::SkipBack,SA::Forward5=>Icon::SkipForward,SA::Retry=>Icon::Retry,_=>unreachable!()};let response=qw::toolbar_button(ui,t,icon,label,tooltip,legal);nav.track(ui,t,action,TargetKind::Button,&response);
            }
            let speed_response=ui.add_enabled_ui(enabled,|ui|{
                ui.spacing_mut().interact_size.y=qw::TOOLBAR_HEIGHT;
                ui.spacing_mut().button_padding.y=4.0;
                egui::ComboBox::from_id_salt("replay-speed").width(82.0).selected_text(format!("View {:.2}x",nav.speed().unwrap_or(controls.speed))).show_ui(ui,|ui|{
                    for speed in [0.5,0.75,1.0,1.25,1.5,2.0]{
                        if ui.add_enabled(viewing_rate(rate,speed).is_some(),egui::Button::new(format!("{speed:.2}x")).selected(controls.speed==speed)).clicked(){actions.replay_speed=Some(speed);ui.close();}
                    }
                })
            }).inner;
            nav.set_native_popup(speed_response.inner.is_some());
            nav.track(ui,t,SA::Speed,TargetKind::Slider,&speed_response.response);
            let state=match transport{Transport::Running=>"Playing",Transport::Paused=>"Paused",Transport::Seeking{..}=>"Seeking…",Transport::Restarting{..}=>"Restarting…",Transport::Pausing=>"Pausing…",_=>"Resuming…"};
            ui.label(egui::RichText::new(format!("{} / {}",clock_text(target),clock_text(j.end))).strong());
            ui.label(egui::RichText::new("REPLAY · UNRANKED").strong().color(t.accent));
            ui.small(format!("{state} · Recorded {rate:.2}x"));nav.indicator(ui);
        });
    }).response.rect.top()
}
pub fn draw(ctx:&egui::Context,c:&LoadedChart,j:&Game<'_>,o:&Options,rate:f64,msd:Option<f32>,seconds:f64,transport:Transport,library:bool,overlay_key:Scancode,t:&super::theme::Theme,replay_controls:&mut ReplayControls,nav:&mut SessionNav)->Actions {
    let mut actions=Actions::default();nav.begin();let r=ctx.content_rect();
    let p=ctx.layer_painter(egui::LayerId::new(egui::Order::Background,egui::Id::new("gameplay-hud")));
    let fg=Color32::from_rgb(225,232,239);let muted=Color32::from_rgb(163,179,194);
    let margin=(r.width()*0.025).clamp(8.0,24.0);let x=r.left()+margin;let right=r.right()-margin;
    let y=r.top()+margin;let bottom=r.bottom()-margin;let center=r.center();let s=&j.engine.score;
    let text_size=(r.width()*0.018).clamp(11.0,21.0);
    let song_x=if j.replaying(){
        let back=super::header::replay_back(ctx,t,Pos2::new(x,y),library,|ui,response|nav.track_toolbar(ui,t,SA::Exit,response));
        back.right()+super::header::GAP
    }else{x};
    if o.hud==Hud::Standard {
        // Clip song metadata rather than overlap the Back target or accuracy.
        let song_right=(center.x-4.0).max(x);
        if song_x<song_right{
            let song_clip=Rect::from_min_max(Pos2::new(song_x,y),Pos2::new(song_right,y+54.0));let song=p.with_clip_rect(song_clip);
            label(&song,Pos2::new(song_x,y),Align2::LEFT_TOP,&c.title,text_size,fg);
            label(&song,Pos2::new(song_x,y+text_size+4.0),Align2::LEFT_TOP,format!("{} · {}",c.artist,c.info.difficulty),12.0,muted);
        }
        let right_clip=p.with_clip_rect(Rect::from_min_max(Pos2::new(center.x+4.0,y),Pos2::new(right.max(center.x+4.0),y+54.0)));
        label(&right_clip,Pos2::new(right,y),Align2::RIGHT_TOP,if s.judged_heads==0{"—".into()}else{format!("{:.2}%",s.accuracy())},text_size+5.0,fg);
        let bpm=c.bpm_at(seconds)*rate;
        label(&right_clip,Pos2::new(right,y+text_size+8.0),Align2::RIGHT_TOP,format!("{bpm:.0} BPM · {rate:.2}x · MSD {}",msd.map(|v|format!("{v:.2}")).unwrap_or_else(||"—".into())),12.0,muted);
    }
    if j.autoplay(){label(&p,Pos2::new(right,bottom-8.0),Align2::RIGHT_BOTTOM,"AUTOPLAY · UNRANKED",11.0,muted);}
    // Leave more breathing room around the receptor. Use measured galley heights,
    // not font sizes or a fraction of them, to position every subsequent row.
    let field=r.width()*o.width;
    let receptor_y=r.top()+r.height()*if o.reverse {0.78}else{0.22};
    let judge_size=(field*0.070).clamp(15.0,27.0);
    let combo_size=(field*0.098).clamp(20.0,42.0);
    // Preserve the Fix 03 breathing room independently of the narrower lanes.
    let receptor_gap=(r.width()*0.0559).clamp(44.0,78.0);
    let scale=p.pixels_per_point();
    let layout=|text:String,size:f32,color:Color32|{
        p.layout_no_wrap(text,FontId::proportional(snap_pixel(size,scale).max(1.0/scale)),color)
    };
    let (name,color)=j.last.map(judgment_text).unwrap_or(("",fg));
    // Brightness-only pulse; keep galley dimensions and combo layout stable.
    let glow=if j.feedback.mode.visual()&&transport==Transport::Running{quatrill_core::pulse(ticks_ns(),j.feedback.judgment_at,160.0)*visual_gain(o.visual_intensity)*0.46}else{0.0};
    let brighten=|v:u8| (v as f32+(255.0-v as f32)*glow).round() as u8;
    let color=Color32::from_rgb(brighten(color.r()),brighten(color.g()),brighten(color.b()));
    let timing=j.last_offset.map(|offset|{
        let direction=if offset<0{"Early"}else if offset>0{"Late"}else{"On time"};
        format!("{direction} {:+.1} ms",offset as f64/1000.0)
    });
    // Reserve empty judgment/timing rows so the combo does not jump on a miss,
    // a hold judgment, or before the first judged note (especially in Reverse).
    let rows=[
        (layout((if name.is_empty(){"Marvelous"}else{name}).into(),judge_size,color),color,!name.is_empty()),
        (layout(s.combo.to_string(),combo_size,fg),fg,true),
        (layout("COMBO".into(),11.0,muted),muted,true),
        (layout(timing.as_deref().unwrap_or("On time +0.0 ms").into(),11.0,muted),muted,timing.is_some()),
    ];
    let heights=rows.each_ref().map(|row|row.0.size().y);
    let offsets=feedback_row_offsets(heights);
    let count=if o.hud==Hud::Standard{4}else{3};
    let stack_height=offsets[count-1]+heights[count-1];
    let top_limit=y+if o.hud==Hud::Standard {52.0}else{12.0};
    let dock_top=if j.replaying(){Some(replay_dock(ctx,j,rate,seconds,transport,t,replay_controls,&mut actions,nav))}else{None};
    let bottom_limit=dock_top.map_or(bottom-36.0,|top|top-8.0);
    let top_y=feedback_stack_top(receptor_y,receptor_gap,stack_height,o.reverse,top_limit,bottom_limit);
    for (i,(galley,color,visible)) in rows.into_iter().take(count).enumerate(){
        if visible {
            let origin=Pos2::new(center.x-galley.size().x*0.5,top_y+offsets[i]);
            p.galley(Pos2::new(snap_pixel(origin.x,scale),snap_pixel(origin.y,scale)),galley,color);
        }
    }
    if j.replaying(){nav.finish(ctx,&mut actions,(seconds-j.chart_seconds(0.0)).clamp(j.start,j.end),j.start,j.end,rate,replay_controls.speed,transport.can_seek()&&!j.restart_pending);return actions;}
    let bar=Rect::from_min_size(Pos2::new(x,bottom-4.0),Vec2::new((right-x).max(0.0),3.0));
    p.rect_filled(bar,0.0,Color32::from_rgb(60,72,86));
    let fill=Rect::from_min_size(bar.min,Vec2::new(bar.width()*progress(seconds,j.chart_seconds(0.0),j.chart_seconds(j.end)),3.0));p.rect_filled(fill,0.0,Color32::from_rgb(143,184,204));
    label(&p,Pos2::new(x,bottom-8.0),Align2::LEFT_BOTTOM,format!("F3 Pause · F2 Retry · {overlay_key:?} Perf · Esc Exit"),11.0,muted);
    if transport!=Transport::Running {
        let title=match transport{Transport::Pausing=>"Pausing…",Transport::Paused=>"Paused",Transport::Countdown{..}=>"Get ready",Transport::Resuming=>"Resuming…",Transport::Restarting{..}=>"Restarting…",_=>""};
        egui::Window::new(title).id(egui::Id::new("r03-pause")).anchor(Align2::CENTER_CENTER,[0.0,0.0]).collapsible(false).resizable(false).show(ctx,|ui|{
            if let Some(n)=transport.countdown(ticks_ns()){ui.heading(n.to_string());ui.label("Press F3 to cancel");}
            ui.horizontal(|ui|{
                ui.spacing_mut().item_spacing.x=super::header::GAP;
                nav.row();
                let response=super::header::back(ui,t,library,true);nav.track(ui,t,SA::Exit,TargetKind::Button,&response);
                let response=qw::toolbar_button(ui,t,Icon::Retry,"(F2)","Retry (F2)",true);nav.track(ui,t,SA::Retry,TargetKind::Button,&response);
                if transport==Transport::Paused||matches!(transport,Transport::Countdown{..}){
                    let (icon,label)=if transport==Transport::Paused{(Icon::Play,"Resume (F3)")}else{(Icon::Close,"Cancel (F3)")};
                    let response=qw::primary_button(ui,t,icon,label,true,Vec2::new(0.0,qw::TOOLBAR_HEIGHT));nav.track(ui,t,SA::Toggle,TargetKind::Button,&response);
                }
            });
            ui.horizontal_wrapped(|ui|nav.indicator(ui));
        });
    }
    nav.finish(ctx,&mut actions,0.0,0.0,0.0,rate,1.0,false);
    actions
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn hud_snap_pixels(){for scale in [0.75_f32,1.0,1.25,1.5,2.0,3.0]{for v in [11.0,21.6,35.75,100.3,-2.4]{let px=snap_pixel(v,scale)*scale;assert!((px-px.round()).abs()<0.001);assert!((snap_pixel(v,scale)-v).abs()<=0.5/scale+0.001);}}}
    #[test] fn feedback_rows_do_not_overlap(){
        for h in [[27.0,42.0,11.0,11.0],[32.5,52.25,14.0,13.5],[19.0,25.0,12.0,12.0]] {
            let y=feedback_row_offsets(h);
            for i in 0..3 {assert!(y[i+1]-y[i]-h[i]>=4.99);}
            for scale in [0.75_f32,1.0,1.25,1.5,2.0,3.0] {
                for i in 0..3 {
                    assert!(snap_pixel(123.4+y[i+1],scale)>=snap_pixel(123.4+y[i],scale)+h[i]);
                }
            }
        }
    }
    #[test] fn feedback_stack_respects_direction(){
        let height=130.0;let gap=67.0;
        let normal=feedback_stack_top(167.2,gap,height,false,76.0,700.0);
        let reverse=feedback_stack_top(592.8,gap,height,true,76.0,700.0);
        assert!((normal-167.2-gap).abs()<0.001);
        assert!((592.8-reverse-height-gap).abs()<0.001);
        assert_eq!(feedback_stack_top(20.0,gap,height,true,12.0,100.0),12.0);
    }
    #[test] fn subdivisions(){for (row,i) in [(0,0),(48,0),(24,1),(16,2),(32,2),(12,3),(36,3),(6,4),(-12,3)]{assert_eq!(beat_color_index(row),i);}}
    #[test] fn countdown_waits_for_audio(){let mut t=Transport::Pausing;assert!(t.observe(Some((1.0,0,true)),0).is_none());assert_eq!(t,Transport::Pausing);t.observe(Some((1.1,0,false)),0);assert_eq!(t,Transport::Paused);t=Transport::Countdown{until:3_000_000_000};assert!(t.observe(None,2_999_999_999).is_none());assert!(matches!(t.observe(None,3_000_000_000),Some(Command::Playing(true))));assert!(!t.accepts_input());t.observe(Some((1.1,0,false)),3_000_000_001);assert_eq!(t,Transport::Resuming);t.observe(Some((1.2,0,true)),3_000_000_002);assert!(t.accepts_input());}
    #[test] fn retry_waits_for_new_epoch(){let mut t=Transport::Restarting{epoch:3};t.observe(Some((3.0,3,true)),0);assert!(!t.accepts_input());t.observe(Some((-2.0,4,true)),0);assert!(t.accepts_input());}
    #[test] fn seek_ack_requires_new_paused_epoch(){
        let mut t=Transport::Seeking{epoch:4};
        for p in [None,Some((2.0,4,false)),Some((3.0,5,true))]{t.observe(p,0);assert_eq!(t,Transport::Seeking{epoch:4});assert!(!t.can_seek());}
        t.observe(Some((3.0,5,false)),0);assert_eq!(t,Transport::Paused);assert!(t.can_seek());assert!(!t.accepts_input());
    }
    #[test] fn viewing_speed_keeps_original_rate_and_mixer_limits(){
        assert_eq!(viewing_rate(1.0,0.5),Some(0.5));assert_eq!(viewing_rate(1.2,1.5),Some(1.2*1.5));
        assert_eq!(viewing_rate(0.5,0.5),None);assert_eq!(viewing_rate(2.0,1.25),None);
        assert_eq!(viewing_rate(1.0,f64::NAN),None);assert_eq!(viewing_rate(1.0,0.0),None);
        assert_eq!(clock_text(-2.0),"-0:02");assert_eq!(clock_text(125.3),"2:05");
    }
    #[test] fn progress_bounds(){assert_eq!(progress(-2.0,0.0,10.0),0.0);assert_eq!(progress(5.0,0.0,10.0),0.5);assert_eq!(progress(20.0,0.0,10.0),1.0);assert_eq!(progress(1.0,1.0,1.0),0.0);}
    #[test] fn key_validation(){let mut o=Options::default();assert_eq!(o.bindings().unwrap(),[Scancode::D,Scancode::F,Scancode::J,Scancode::K]);o.keys[0]="F".into();assert!(o.bindings().is_err());o.keys[0]="Escape".into();assert!(o.bindings().is_err());o.keys[0]="not a key".into();assert!(o.bindings().is_err());o.normalize();assert_eq!(o.keys,Options::default().keys);}
    #[test] fn old_preferences_default_gameplay(){let p:super::super::model::Preferences=toml::from_str("theme = \"fog\"
preview = true").unwrap();assert_eq!(p.gameplay,Options::default());}
    #[test] fn narrower_field_default_preserves_explicit_widths(){
        assert_eq!(Options::default().width,0.30);
        let default:Options=toml::from_str("").unwrap();
        assert_eq!(default.width,0.30);
        let mut saved:Options=toml::from_str("width = 0.43").unwrap();
        saved.normalize();
        assert_eq!(saved.width,0.43);
        let mut custom:Options=toml::from_str("width = 0.31").unwrap();
        custom.normalize();
        assert_eq!(custom.width,0.31);
    }
    #[test] fn legacy_sound_preferences(){
        for name in ["click","digital","percussive","off"] {
            let input=format!("hit_sound = \"{name}\"\nvisual_intensity = 0.42\nhit_volume = 0.25\ndynamic_feedback = false");
            let o:Options=toml::from_str(&input).unwrap();
            assert_eq!(o.hit_sound,if name=="off"{Sound::Off}else{Sound::Percussive});
            assert_eq!(o.visual_intensity,0.42);assert_eq!(o.hit_volume,0.25);assert!(!o.dynamic_feedback);
            let saved=toml::to_string(&o).unwrap();
            assert!(!saved.contains("click")&&!saved.contains("digital"));
        }
    }
    #[test] fn feedback_settings_defaults_and_bounds(){let mut o=Options::default();assert_eq!(o.feedback_mode(),Mode::H3);assert_eq!(o.hit_sound,Sound::Percussive);assert_eq!(o.hit_volume,0.65);assert_eq!(o.visual_intensity,0.65);o.dynamic_feedback=false;assert_eq!(o.feedback_mode(),Mode::H2);o.hit_volume=5.0;o.visual_intensity=-1.0;o.normalize();assert_eq!(o.hit_volume,1.0);assert_eq!(o.visual_intensity,0.0);}
    #[test] fn multimedia_defaults_preserve_saved_values(){
        let defaults=Options::default();
        assert_eq!(defaults.opacity,0.65);
        assert_eq!(defaults.background_brightness,0.20);
        assert!(defaults.background_video);
        assert_eq!(Settings::default().opacity,0.65);
        let missing:Options=toml::from_str("").unwrap();
        assert_eq!(missing.opacity,0.65);
        assert_eq!(missing.background_brightness,0.20);
        let mut saved:Options=toml::from_str("opacity = 0.55\nbackground_brightness = 0.35\nbackground_video = false").unwrap();
        saved.normalize();
        assert_eq!(saved.opacity,0.55);
        assert_eq!(saved.background_brightness,0.35);
        assert!(!saved.background_video);
    }
    #[test] fn settings_roundtrip(){let o=Options::default();let s=toml::to_string(&o).unwrap();assert_eq!(toml::from_str::<Options>(&s).unwrap(),o);}
}

#[cfg(test)]
mod r07_settings_tests {
    use super::*;
    #[test]fn r07_defaults_and_roundtrip(){
        let old:Options=toml::from_str("width = 0.30\nopacity = 0.65").unwrap();
        assert_eq!(old.music_volume,0.75);assert_eq!(old.offset_ms,0.0);assert_eq!(old.visual_offset_ms,0.0);assert!(old.vsync);assert_eq!(old.fps_limit,0);
        let mut o=old;o.music_volume=0.4;o.offset_ms=-17.0;o.visual_offset_ms=12.3;o.vsync=false;o.fps_limit=240;
        assert_eq!(toml::from_str::<Options>(&toml::to_string(&o).unwrap()).unwrap(),o);
        o.offset_ms=f64::NAN;o.music_volume=2.0;o.fps_limit=2000;o.normalize();assert_eq!(o.offset_ms,0.0);assert_eq!(o.music_volume,1.0);assert_eq!(o.fps_limit,1000);
    }
}
