//! Structured settings bridge. Native mouse controls remain usable; keyboard
//! edits use an explicit draft, committed only by Apply/Enter.
use super::{icons::Icon, widgets as qw};
use super::{navigation::{controller::*,keymap::{Keymap,InputRouter,Route,Stroke,Key},menu::{Menu,TOOLBAR,NOTICE}},theme::Theme};
use egui_sdl3::egui;
use std::time::Instant;

pub const APPEARANCE:GroupId=GroupId("settings.appearance");
pub const DIRECTORIES:GroupId=GroupId("settings.directories");
pub const PREVIEW:GroupId=GroupId("settings.preview");
pub const FIELD:GroupId=GroupId("settings.notefield");
pub const KEYS:GroupId=GroupId("settings.lane_keys");
pub const FEEDBACK:GroupId=GroupId("settings.hit_feedback");
pub const BACKGROUND:GroupId=GroupId("settings.background");
pub const AUDIO:GroupId=GroupId("settings.audio_display");
pub const TIMING:GroupId=GroupId("settings.timing");
pub const NAVIGATION:GroupId=GroupId("settings.navigation");
const ORDER:[GroupId;12]=[TOOLBAR,APPEARANCE,DIRECTORIES,PREVIEW,FIELD,KEYS,FEEDBACK,BACKGROUND,AUDIO,TIMING,NAVIGATION,NOTICE];
pub fn id(s:&'static str)->NavId{NavId::fixed(s)}
pub fn indexed(s:&'static str,i:usize)->NavId{NavId::dynamic(s,[i.to_string().into()])}

#[derive(Clone,Debug)]
enum Value{Text(String),Number(f64),Color([u8;3])}
#[derive(Clone,Copy,Debug)]
enum Editor{Text,Number{min:f64,max:f64},Adjust{min:f64,max:f64,step:f64},Color}
#[derive(Clone,Debug)]
struct Spec{label:String,editor:Editor,value:Value}
struct Draft{id:NavId,spec:Spec,text:String,request:bool}
impl Draft{
    fn new(id:NavId,spec:Spec)->Self{let text=match &spec.value{Value::Text(s)=>s.clone(),Value::Number(n)=>format!("{n:.3}"),Value::Color(c)=>format!("{:02X}{:02X}{:02X}",c[0],c[1],c[2])};Self{id,spec,text,request:true}}
    fn value(&self)->Option<Value>{match self.spec.editor{
        Editor::Text=>Some(Value::Text(self.text.clone())),
        Editor::Number{min,max}=>self.text.trim().parse::<f64>().ok().filter(|n|n.is_finite()).map(|n|Value::Number(n.clamp(min,max))),
        Editor::Adjust{..}=>Some(self.spec.value.clone()),
        Editor::Color=>parse_rgb(&self.text).map(Value::Color),
    }}
    fn adjust(&mut self,d:i8){if let (Editor::Adjust{min,max,step},Value::Number(n))=(&self.spec.editor,&mut self.spec.value){*n=(*n+f64::from(d)*step).clamp(*min,*max);}}
}
fn parse_rgb(s:&str)->Option<[u8;3]>{let s=s.trim().trim_start_matches('#');if s.len()!=6||!s.is_ascii(){return None;}Some([u8::from_str_radix(&s[0..2],16).ok()?,u8::from_str_radix(&s[2..4],16).ok()?,u8::from_str_radix(&s[4..6],16).ok()?])}
#[derive(Default)]
pub struct SettingsNav{
    menu:Menu<NavId>,specs:Vec<(NavId,Spec)>,activation:Option<NavId>,commit:Option<(NavId,Value)>,draft:Option<Draft>,
    draft_finish:Option<bool>,release:Option<egui::Id>,native:Option<egui::Id>,native_finish:bool,native_origin:Option<(NavId,Value)>,editor_focus:Option<egui::Id>,
    pub help:bool,pub back:bool,
}
impl SettingsNav{
    pub fn reset(&mut self){*self=Self::default();}
    pub fn begin(&mut self){self.menu.begin();self.specs.clear();self.native=None;}
    pub fn row(&mut self,g:GroupId){self.menu.row(g);}
    pub fn wants_text(&self)->bool{self.native.is_some()||self.draft.as_ref().is_some_and(|d|!matches!(d.spec.editor,Editor::Adjust{..}))}
    pub fn cancel_input(&mut self,frame:&mut NavFrame){self.draft=None;self.draft_finish=None;self.activation=None;if let Some(origin)=self.native_origin.take(){self.commit=Some(origin);}self.menu.commands.clear();let release=self.editor_focus.take().or(self.native.take());if release.is_some(){self.release=release;}self.native=None;self.native_finish=true;self.native_origin=None;self.help=false;frame.reset_input();}
    /// Surrender before the next widget pass so canceled native inputs cannot
    /// immediately capture focus again or recreate the edit origin.
    pub fn release_native_focus(&mut self,ctx:&egui::Context){if let Some(id)=self.release.take(){ctx.memory_mut(|m|m.surrender_focus(id));}}
    pub fn route(&mut self,frame:&mut NavFrame,router:&mut InputRouter,keymap:Keymap,s:Stroke,ime:bool)->bool{
        if self.help{if matches!(s.key,Key::Escape|Key::Enter)&&!s.repeat{self.help=false;}return true;}
        if let Some(d)=&mut self.draft{
            if ime&&matches!(s.key,Key::Enter|Key::Escape){return false;}
            if !s.mods.ctrl&&!s.mods.alt&&!s.mods.super_key{
                match s.key{Key::Enter|Key::Escape=>{if !s.repeat{self.draft_finish=Some(s.key==Key::Enter);}return true;},Key::Tab=>return true,_=>{}}
            }
            if matches!(d.spec.editor,Editor::Adjust{..}){match router.route(keymap,InputMode::Edit(EditKind::Adjustment),s,Instant::now()){Route::Adjust(x)=>d.adjust(x),_=>{}}return true;}
            return false;
        }
        if self.native.is_some(){
            if !ime&&!s.mods.ctrl&&!s.mods.alt&&!s.mods.super_key&&matches!(s.key,Key::Escape|Key::Enter|Key::Tab){if !s.repeat&&s.key!=Key::Tab{self.native_finish=true;self.release=self.native.take();if s.key==Key::Escape{self.commit=self.native_origin.take();}else{self.native_origin=None;}frame.reset_input();}return true;}
            return false;
        }
        match router.route(keymap,InputMode::Normal,s,Instant::now()){
            Route::Command(NavCommand::Help)=>{self.help=true;true},Route::Command(c)=>{self.menu.commands.push_back(c);true},Route::Consume=>true,_=>false,
        }
    }
    fn track(&mut self,frame:&NavFrame,ui:&egui::Ui,t:&Theme,g:GroupId,key:NavId,kind:TargetKind,r:&egui::Response){
        if self.menu.reveal&&frame.is_active(&key)&&g!=TOOLBAR&&g!=NOTICE{r.scroll_to_me(None);}
        self.menu.track(frame,ui,t,g,key.clone(),kind,key,r,false);
    }
    fn activated(&mut self,key:&NavId)->bool{if self.activation.as_ref()==Some(key){self.activation=None;true}else{false}}
    pub fn button(&mut self,frame:&NavFrame,ui:&egui::Ui,t:&Theme,g:GroupId,key:NavId,r:egui::Response)->bool{
        self.track(frame,ui,t,g,key.clone(),TargetKind::Button,&r);let pending=self.activated(&key);!self.help&&self.draft.is_none()&&r.enabled()&&(r.clicked()||pending)
    }
    pub fn text(&mut self,frame:&NavFrame,ui:&mut egui::Ui,t:&Theme,g:GroupId,key:NavId,label:&str,value:&mut String,width:f32){
        if let Some(Value::Text(v))=self.take_value(&key){*value=v;}
        let original=value.clone();let r=ui.add(egui::TextEdit::singleline(value).desired_width(width));
        if r.has_focus()&&!self.native_finish&&self.draft.is_none(){self.native=Some(r.id);if self.native_origin.as_ref().is_none_or(|(id,_)|id!=&key){self.native_origin=Some((key.clone(),Value::Text(original)));}}
        self.track(frame,ui,t,g,key.clone(),TargetKind::Text,&r);
        self.specs.push((key,Spec{label:label.into(),editor:Editor::Text,value:Value::Text(value.clone())}));
    }
    fn take_value(&mut self,key:&NavId)->Option<Value>{if self.commit.as_ref().is_some_and(|(id,_)|id==key){self.commit.take().map(|(_,v)|v)}else{None}}
    fn capture_slider_text(&mut self,key:&NavId,slider:egui::Id,before:Option<egui::Id>,after:Option<egui::Id>,original:Value){
        if self.draft.is_some()||self.native_finish{return;}
        if let Some(id)=after.filter(|id|*id!=slider&&(after!=before||self.native_origin.as_ref().is_some_and(|(k,_)|k==key))){
            self.native=Some(id);if self.native_origin.as_ref().is_none_or(|(k,_)|k!=key){self.native_origin=Some((key.clone(),original));}
        }
    }
    pub fn slider(&mut self,frame:&NavFrame,ui:&mut egui::Ui,t:&Theme,g:GroupId,key:NavId,label:&str,value:&mut f32,min:f32,max:f32,step:f32,enabled:bool){
        if let Some(Value::Number(v))=self.take_value(&key){if enabled{*value=v as f32;}}
        let original=*value;let before=ui.memory(|m|m.focused());
        let r=ui.add_enabled(enabled,egui::Slider::new(value,min..=max).text(label));
        let after=ui.memory(|m|m.focused());
        self.capture_slider_text(&key,r.id,before,after,Value::Number(original as f64));
        self.track(frame,ui,t,g,key.clone(),TargetKind::Slider,&r);
        if enabled{self.specs.push((key,Spec{label:label.into(),editor:Editor::Adjust{min:min as f64,max:max as f64,step:step as f64},value:Value::Number(*value as f64)}));}
    }
    pub fn fps(&mut self,frame:&NavFrame,ui:&mut egui::Ui,t:&Theme,key:NavId,value:&mut u32){
        if let Some(Value::Number(v))=self.take_value(&key){*value=v.round().clamp(1.0,1000.0) as u32;}
        let original=*value;let before=ui.memory(|m|m.focused());
        let r=ui.add(egui::Slider::new(value,1..=1000).text("Gameplay FPS cap"));
        let after=ui.memory(|m|m.focused());self.capture_slider_text(&key,r.id,before,after,Value::Number(f64::from(original)));
        self.track(frame,ui,t,AUDIO,key.clone(),TargetKind::Slider,&r);
        self.specs.push((key,Spec{label:"Gameplay FPS cap".into(),editor:Editor::Adjust{min:1.,max:1000.,step:1.},value:Value::Number(f64::from(*value))}));
    }
    pub fn offset(&mut self,frame:&NavFrame,ui:&mut egui::Ui,t:&Theme,key:NavId,label:&str,value:&mut f64,reset:NavId){
        if let Some(Value::Number(v))=self.take_value(&key){*value=v;}
        let wide=ui.available_width()>=300.;if !wide{ui.label(label);}
        ui.horizontal_wrapped(|ui|{if wide{ui.allocate_ui_with_layout(egui::vec2(120.,0.),egui::Layout::left_to_right(egui::Align::Center),|ui|{ui.label(label);});}
            let original=*value;let r=ui.add_sized([100.,ui.spacing().interact_size.y],egui::DragValue::new(value).range(-500.0..=500.0).speed(0.1).fixed_decimals(1).suffix(" ms"));
            if r.has_focus()&&!self.native_finish&&self.draft.is_none(){self.native=Some(r.id);if self.native_origin.as_ref().is_none_or(|(id,_)|id!=&key){self.native_origin=Some((key.clone(),Value::Number(original)));}}
            let r=r.on_hover_text(if label=="Global Offset"{"Real-time ms; positive advances judgment and notes relative to audio."}else{"Real-time ms; positive advances only note rendering."});self.track(frame,ui,t,TIMING,key.clone(),TargetKind::Number,&r);
            let r=qw::action_button(ui,t,Icon::Retry,"Reset",true);if self.button(frame,ui,t,TIMING,reset,r){*value=0.;}
        });
        *value=crate::timing::normalize_ms(*value);
        self.specs.push((key,Spec{label:label.into(),editor:Editor::Number{min:-500.,max:500.},value:Value::Number(*value)}));
    }
    pub fn color(&mut self,frame:&NavFrame,ui:&mut egui::Ui,t:&Theme,key:NavId,label:&str,value:&mut [u8;3]){
        if let Some(Value::Color(v))=self.take_value(&key){*value=v;}
        let r=ui.add(egui::Button::new(" ").fill(egui::Color32::from_rgb(value[0],value[1],value[2])).min_size(egui::vec2(36.,20.)));
        self.track(frame,ui,t,FIELD,key.clone(),TargetKind::Popup,&r);
        self.specs.push((key,Spec{label:label.into(),editor:Editor::Color,value:Value::Color(*value)}));
    }
    fn draw_editor(&mut self,ctx:&egui::Context,frame:&mut NavFrame){
        // The modal blocks pointer input to the underlying UI and owns text.
        if let Some(d)=&mut self.draft{
            let mut finish=self.draft_finish.take();
            let modal=egui::Modal::new(egui::Id::new("settings-editor")).show(ctx,|ui|{
                ui.heading(format!("Edit {}",d.spec.label));
                match &d.spec.editor{
                    Editor::Adjust{min,max,..}=>{if let Value::Number(n)=&mut d.spec.value{ui.add(egui::Slider::new(n,*min..=*max));ui.small("Left / right (h / l with Vim) to adjust.");}},
                    _=>{if matches!(d.spec.editor,Editor::Color){if let Some(mut c)=parse_rgb(&d.text){let mut changed=false;for (i,label) in ["R","G","B"].into_iter().enumerate(){changed|=ui.add(egui::Slider::new(&mut c[i],0..=255).text(label)).changed();}if changed{d.text=format!("{:02X}{:02X}{:02X}",c[0],c[1],c[2]);}ui.colored_label(egui::Color32::from_rgb(c[0],c[1],c[2]),"████████");}ui.small("RGB hex, e.g. 70BEEB");}
                        let r=ui.text_edit_singleline(&mut d.text);self.editor_focus=Some(r.id);if d.request{r.request_focus();d.request=false;}
                    }
                }
                ui.horizontal(|ui|{if ui.add_enabled(d.value().is_some(),egui::Button::new("Apply (Enter)")).clicked(){finish=Some(true);}if ui.button("Cancel (Esc)").clicked(){finish=Some(false);}});
            });
            if modal.should_close(){finish=Some(false);}
            if let Some(apply)=finish{if !apply||d.value().is_some(){let d=self.draft.take().unwrap();if apply{self.commit=d.value().map(|v|(d.id,v));}self.release=self.editor_focus.take();frame.reset_input();frame.show();ctx.request_repaint();}}
            self.menu.commands.clear();
        }
    }
    pub fn finish(&mut self,ctx:&egui::Context,frame:&mut NavFrame,prefs:super::navigation::preferences::Preferences){
        self.release_native_focus(ctx);
        self.native_finish=false;
        if self.draft.is_some(){self.draw_editor(ctx,frame);return;}
        if self.help{self.menu.commands.clear();super::navigation::preferences::help(ctx,&mut self.help,prefs);return;}
        if self.native.is_some(){frame.begin_edit(EditKind::Text);self.menu.commands.clear();}else{self.native_origin=None;if matches!(frame.mode(),InputMode::Edit(_)){frame.reset_input();}}
        self.activation=None;self.commit=None;
        let intent=self.menu.finish_ordered(frame,APPEARANCE,None,None,&ORDER);
        match intent{
            Intent::BeginEdit(kind,key)=>{if let Some((_,spec))=self.specs.iter().find(|(id,_)|id==&key){self.draft=Some(Draft::new(key,spec.clone()));frame.begin_edit(kind);}},
            Intent::Activate(key)=>{if !self.menu.mouse_activation{self.activation=Some(key);}else if let Some((_,spec))=self.specs.iter().find(|(id,spec)|id==&key&&matches!(spec.editor,Editor::Color)){self.draft=Some(Draft::new(key,spec.clone()));frame.begin_edit(EditKind::Popup);}},
            Intent::Back=>self.back=true,Intent::Help=>self.help=true,_=>{}
        }
        if self.draft.is_some(){self.draw_editor(ctx,frame);}
        if self.menu.reveal||self.activation.is_some()||self.draft.is_some(){ctx.request_repaint();}
    }
}
#[cfg(test)]mod tests{use super::*;#[test]fn rgb_validation(){assert_eq!(parse_rgb("#70BEEB"),Some([112,190,235]));for s in ["abc","1234567","gggggg","é1234"]{assert_eq!(parse_rgb(s),None);}}#[test]fn draft_validation_and_clamp(){let mut d=Draft::new(id("x"),Spec{label:"x".into(),editor:Editor::Number{min:-500.,max:500.},value:Value::Number(5.)});d.text="NaN".into();assert!(d.value().is_none());d.text="900".into();assert!(matches!(d.value(),Some(Value::Number(n)) if n==500.));}#[test]fn adjust_clamps(){let mut d=Draft::new(id("x"),Spec{label:"x".into(),editor:Editor::Adjust{min:0.,max:1.,step:0.1},value:Value::Number(0.95)});d.adjust(1);assert!(matches!(d.value(),Some(Value::Number(n)) if n==1.));}}

#[cfg(test)]mod route_tests{
    use super::*;use super::super::navigation::keymap::Modifiers;
    fn press(key:Key)->Stroke{Stroke{key,mods:Modifiers::default(),repeat:false}}
    #[test]fn adjustment_does_not_cycle_groups_or_commit_on_escape(){
        let mut n=SettingsNav::default();let mut frame=NavFrame::default();let mut router=InputRouter::default();
        n.draft=Some(Draft::new(id("test"),Spec{label:"test".into(),editor:Editor::Adjust{min:0.,max:1.,step:0.1},value:Value::Number(0.5)}));
        frame.begin_edit(EditKind::Adjustment);
        assert!(n.route(&mut frame,&mut router,Keymap{vim:true},press(Key::Char('l')),false));
        assert!(matches!(n.draft.as_ref().unwrap().value(),Some(Value::Number(x)) if (x-0.6).abs()<1e-9));
        assert!(n.route(&mut frame,&mut router,Keymap{vim:true},press(Key::Tab),false));assert!(n.menu.commands.is_empty());
        assert!(n.route(&mut frame,&mut router,Keymap{vim:true},press(Key::Escape),false));assert_eq!(n.draft_finish,Some(false));assert!(n.commit.is_none());
    }
    #[test]fn text_draft_owns_vim_letters_and_ime(){
        let mut n=SettingsNav::default();let mut frame=NavFrame::default();let mut router=InputRouter::default();n.draft=Some(Draft::new(id("test"),Spec{label:"test".into(),editor:Editor::Text,value:Value::Text(String::new())}));
        assert!(!n.route(&mut frame,&mut router,Keymap{vim:true},press(Key::Char('j')),false));assert!(!n.route(&mut frame,&mut router,Keymap{vim:true},press(Key::Enter),true));assert!(n.menu.commands.is_empty());
    }
    #[test]fn repeated_focus_loss_preserves_native_rollback_and_release(){
        let mut n=SettingsNav::default();let mut frame=NavFrame::default();
        let key=id("test");let native=egui::Id::new("native-test");
        n.native=Some(native);n.native_origin=Some((key.clone(),Value::Text("original".into())));
        frame.begin_edit(EditKind::Text);n.cancel_input(&mut frame);n.cancel_input(&mut frame);
        assert_eq!(frame.mode(),InputMode::Normal);assert!(!n.wants_text());
        assert_eq!(n.release,Some(native));assert!(n.native_finish);
        assert!(matches!(n.take_value(&key),Some(Value::Text(s)) if s=="original"));
    }
}
