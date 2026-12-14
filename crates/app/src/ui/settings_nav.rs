//! Structured settings bridge. Native mouse controls remain usable; keyboard
//! edits use an explicit draft, committed only by Apply/Enter.
use super::{qds::icons::Icon, qds::widgets as qw,settings::{Category,SIDEBAR}};
use super::{navigation::{controller::*,keymap::{Keymap,InputRouter,Route,Stroke,Key},menu::{Menu,TOOLBAR}},qds::theme::Theme};
use egui_sdl3::egui;
use std::time::Instant;

// Legacy section names are retained at control call sites; sections within a
// category share its content group and therefore its row/focus memory.
pub const APPEARANCE:GroupId=Category::Appearance.group();
pub const DIRECTORIES:GroupId=Category::Library.group();
pub const PREVIEW:GroupId=DIRECTORIES;
pub const FIELD:GroupId=Category::NoteField.group();
pub const KEYS:GroupId=Category::Controls.group();
pub const FEEDBACK:GroupId=Category::HitFeedback.group();
pub const AUDIO:GroupId=Category::AudioDisplay.group();
pub const BACKGROUND:GroupId=AUDIO;
pub const TIMING:GroupId=Category::Timing.group();
pub const NAVIGATION:GroupId=Category::Navigation.group();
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
        Editor::Number{min,max}|Editor::Adjust{min,max,..}=>self.text.trim().parse::<f64>().ok().filter(|n|n.is_finite()).map(|n|{
            // Preserve the exact stored value when an untouched rounded draft
            // is confirmed, rather than introducing a rounding-only edit.
            let n=match &self.spec.value{Value::Number(original) if self.text==format!("{original:.3}")=>*original,_=>n};
            Value::Number(n.clamp(min,max))
        }),
        Editor::Color=>parse_rgb(&self.text).map(Value::Color),
    }}
    fn adjust(&mut self,d:i8){
        if let (Editor::Adjust{min,max,step},Some(Value::Number(n)))=(self.spec.editor,self.value()){
            self.text=format!("{:.3}",(n+f64::from(d)*step).clamp(min,max));
        }
    }
}
fn parse_rgb(s:&str)->Option<[u8;3]>{let s=s.trim().trim_start_matches('#');if s.len()!=6||!s.is_ascii(){return None;}Some([u8::from_str_radix(&s[0..2],16).ok()?,u8::from_str_radix(&s[2..4],16).ok()?,u8::from_str_radix(&s[4..6],16).ok()?])}
#[derive(Default)]
pub struct SettingsNav{
    menu:Menu<NavId>,specs:Vec<(NavId,Spec)>,activation:Option<NavId>,commit:Option<(NavId,Value)>,draft:Option<Draft>,
    draft_finish:Option<bool>,release:Option<egui::Id>,native:Option<egui::Id>,native_finish:bool,native_origin:Option<(NavId,Value)>,editor_focus:Option<egui::Id>,
    pub help:bool,pub back:bool,category:Category,
    pub confirm_gameplay_reset:bool,
}
impl SettingsNav{
    pub fn reset(&mut self){*self=Self::default();}
    pub fn category(&self)->Category{self.category}
    /// A calibration child page owns a different NavFrame. Preserve the
    /// category while dropping transient menu/editor input on the round trip.
    pub fn suspend(&mut self){let category=self.category;self.reset();self.category=category;self.menu.reveal=true;}
    fn select_category(&mut self,category:Category,frame:&mut NavFrame){
        if self.category!=category{
            self.category=category;self.confirm_gameplay_reset=false;
            // Clicking the sidebar while an inline native editor owns focus
            // ends that mouse edit; the value has already been updated.
            if let Some(native)=self.native.take(){self.release=Some(native);}
            self.native_origin=None;self.native_finish=false;frame.reset_input();
            self.activation=None;self.commit=None;
            self.menu.reveal=true;
        }
    }
    pub fn begin(&mut self){self.menu.begin();self.specs.clear();self.native=None;}
    pub fn row(&mut self,g:GroupId){self.menu.row(g);}
    pub fn wants_text(&self)->bool{self.native.is_some()||self.draft.is_some()}
    pub fn cancel_input(&mut self,frame:&mut NavFrame){self.draft=None;self.draft_finish=None;self.activation=None;if let Some(origin)=self.native_origin.take(){self.commit=Some(origin);}self.menu.commands.clear();self.menu.transition=None;let release=self.editor_focus.take().or(self.native.take());if release.is_some(){self.release=release;}self.native=None;self.native_finish=true;self.native_origin=None;self.help=false;self.confirm_gameplay_reset=false;frame.reset_input();}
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
            if matches!(d.spec.editor,Editor::Adjust{..}){
                // Keep step motions, but send numeric typing and clipboard
                // shortcuts to the native text field rather than a slider.
                if ime{return false;}
                return match router.route(keymap,InputMode::Edit(EditKind::Adjustment),s,Instant::now()){
                    Route::Adjust(x)=>{d.adjust(x);true},Route::Native=>false,_=>true,
                };
            }
            return false;
        }
        if self.native.is_some(){
            if !ime&&!s.mods.ctrl&&!s.mods.alt&&!s.mods.super_key&&matches!(s.key,Key::Escape|Key::Enter|Key::Tab){if !s.repeat&&s.key!=Key::Tab{self.native_finish=true;self.release=self.native.take();if s.key==Key::Escape{self.commit=self.native_origin.take();}else{self.native_origin=None;}frame.reset_input();}return true;}
            return false;
        }
        if self.confirm_gameplay_reset&&s.key==Key::Escape&&!s.mods.ctrl&&!s.mods.alt&&!s.mods.super_key{
            if !s.repeat{self.confirm_gameplay_reset=false;self.activation=None;self.menu.commands.clear();}
            return true;
        }
        match router.route(keymap,InputMode::Normal,s,Instant::now()){
            Route::Command(NavCommand::Help)=>{self.help=true;true},Route::Command(c)=>{self.menu.commands.push_back(c);true},Route::Consume=>true,_=>false,
        }
    }
    fn track(&mut self,frame:&NavFrame,ui:&egui::Ui,t:&Theme,g:GroupId,key:NavId,kind:TargetKind,r:&egui::Response){
        if self.menu.reveal&&frame.is_active(&key)&&g!=TOOLBAR{r.scroll_to_me(None);}
        self.menu.track(frame,ui,t,g,key.clone(),kind,key,r,false);
    }
    fn activated(&mut self,key:&NavId)->bool{if self.activation.as_ref()==Some(key){self.activation=None;true}else{false}}
    pub fn button(&mut self,frame:&NavFrame,ui:&egui::Ui,t:&Theme,g:GroupId,key:NavId,r:egui::Response)->bool{
        self.track(frame,ui,t,g,key.clone(),TargetKind::Button,&r);let pending=self.activated(&key);!self.help&&self.draft.is_none()&&r.enabled()&&(r.clicked()||pending)
    }
    pub fn text(&mut self,frame:&NavFrame,ui:&mut egui::Ui,t:&Theme,g:GroupId,key:NavId,label:&str,value:&mut String,width:f32){
        if let Some(Value::Text(v))=self.take_value(&key){*value=v;}
        let original=value.clone();let r=qw::toolbar_text_edit(ui,width,egui::TextEdit::singleline(value).desired_width(width));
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
    /// SettingRow owns the visible label; keep the label in the editor spec
    /// and tooltip without duplicating it on the native slider.
    pub fn row_slider(&mut self,frame:&NavFrame,ui:&mut egui::Ui,t:&Theme,g:GroupId,key:NavId,label:&str,value:&mut f32,min:f32,max:f32,step:f32,enabled:bool){
        ui.spacing_mut().slider_width=(ui.available_width()-84.0).clamp(48.0,200.0);
        if let Some(Value::Number(v))=self.take_value(&key){if enabled{*value=v as f32;}}
        let original=*value;let before=ui.memory(|m|m.focused());
        let slider=egui::Slider::new(value,min..=max);
        let r=ui.add_enabled(enabled,slider).on_hover_text(label);
        let after=ui.memory(|m|m.focused());
        self.capture_slider_text(&key,r.id,before,after,Value::Number(original as f64));
        self.track(frame,ui,t,g,key.clone(),TargetKind::Slider,&r);
        if enabled{self.specs.push((key,Spec{label:label.into(),editor:Editor::Adjust{min:min as f64,max:max as f64,step:step as f64},value:Value::Number(*value as f64)}));}
    }
    pub fn fps(&mut self,frame:&NavFrame,ui:&mut egui::Ui,t:&Theme,key:NavId,value:&mut u32){
        if let Some(Value::Number(v))=self.take_value(&key){*value=v.round().clamp(1.0,1000.0) as u32;}
        let original=*value;let before=ui.memory(|m|m.focused());
        ui.spacing_mut().slider_width=(ui.available_width()-84.0).clamp(48.0,200.0);
        let r=ui.add(egui::Slider::new(value,1..=1000)).on_hover_text("Gameplay FPS cap");
        let after=ui.memory(|m|m.focused());self.capture_slider_text(&key,r.id,before,after,Value::Number(f64::from(original)));
        self.track(frame,ui,t,AUDIO,key.clone(),TargetKind::Slider,&r);
        self.specs.push((key,Spec{label:"Gameplay FPS cap".into(),editor:Editor::Adjust{min:1.,max:1000.,step:1.},value:Value::Number(f64::from(*value))}));
    }
    pub fn offset(&mut self,frame:&NavFrame,ui:&mut egui::Ui,t:&Theme,key:NavId,label:&str,value:&mut f64,reset:NavId){
        if let Some(Value::Number(v))=self.take_value(&key){*value=v;}
        ui.horizontal_wrapped(|ui|{
            let original=*value;let r=ui.add_sized([100.,qw::TOOLBAR_HEIGHT],egui::DragValue::new(value).range(-500.0..=500.0).speed(0.1).fixed_decimals(1).suffix(" ms"));
            if r.has_focus()&&!self.native_finish&&self.draft.is_none(){self.native=Some(r.id);if self.native_origin.as_ref().is_none_or(|(id,_)|id!=&key){self.native_origin=Some((key.clone(),Value::Number(original)));}}
            let r=r.on_hover_text(if label=="Global Offset"{"Real-time ms; positive advances judgment and notes relative to audio."}else{"Real-time ms; positive advances only note rendering."});self.track(frame,ui,t,TIMING,key.clone(),TargetKind::Number,&r);
            let r=qw::toolbar_button(ui,t,Icon::Retry,"Reset","Reset offset to zero",true);if self.button(frame,ui,t,TIMING,reset,r){*value=0.;}
        });
        *value=crate::timing::normalize_ms(*value);
        self.specs.push((key,Spec{label:label.into(),editor:Editor::Number{min:-500.,max:500.},value:Value::Number(*value)}));
    }
    pub fn color(&mut self,frame:&NavFrame,ui:&mut egui::Ui,t:&Theme,key:NavId,label:&str,value:&mut [u8;3]){
        if let Some(Value::Color(v))=self.take_value(&key){*value=v;}
        let r=super::qds::controls::color_swatch(ui,t,egui::Color32::from_rgb(value[0],value[1],value[2]),label);
        self.track(frame,ui,t,FIELD,key.clone(),TargetKind::Popup,&r);
        self.specs.push((key,Spec{label:label.into(),editor:Editor::Color,value:Value::Color(*value)}));
    }
    fn draw_editor(&mut self,ctx:&egui::Context,frame:&mut NavFrame){
        // The modal blocks pointer input to the underlying UI and owns text.
        if let Some(d)=&mut self.draft{
            let mut finish=self.draft_finish.take();
            let modal=egui::Modal::new(egui::Id::new("settings-editor")).show(ctx,|ui|{
                ui.heading(format!("Edit {}",d.spec.label));
                match d.spec.editor{
                    Editor::Adjust{..}=>{ui.small("Type a value, or use Left / Right (h / l with Vim) to adjust.");},
                    Editor::Color=>{
                        if let Some(mut c)=parse_rgb(&d.text){
                            let mut changed=false;
                            ui.horizontal(|ui|{
                                for (i,label) in ["R","G","B"].into_iter().enumerate(){
                                    ui.label(label);
                                    changed|=ui.add(egui::DragValue::new(&mut c[i]).range(0..=255).speed(1.0)).changed();
                                }
                            });
                            if changed{d.text=format!("{:02X}{:02X}{:02X}",c[0],c[1],c[2]);}
                            let (rect,_)=ui.allocate_exact_size(egui::vec2(160.0,24.0),egui::Sense::hover());
                            ui.painter().rect_filled(rect,0,egui::Color32::from_rgb(c[0],c[1],c[2]));
                        }
                        ui.small("RGB hex, e.g. 70BEEB");
                    },
                    _=>{}
                }
                let width=if matches!(d.spec.editor,Editor::Text){280.0}else{160.0};
                let r=qw::toolbar_text_edit(ui,width,egui::TextEdit::singleline(&mut d.text).id(egui::Id::new(("settings-draft-value",&d.id))).desired_width(width));
                self.editor_focus=Some(r.id);
                if d.request{r.request_focus();d.request=false;}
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
        let content=self.category.group();
        let intent=self.menu.finish_ordered(frame,content,None,None,&[TOOLBAR,SIDEBAR,content]);
        // Sidebar motion follows the category, like the Library pack list.
        // Read the final focus, not only FocusChanged: the last command of a
        // batch can be Activate or a no-op at a boundary.
        let previous=self.category;
        if let Some(category)=frame.active().filter(|f|f.group==SIDEBAR).and_then(|f|Category::from_sidebar(&f.item)){
            self.select_category(category,frame);
        }
        match intent{
            Intent::BeginEdit(kind,key)=>{if let Some((_,spec))=self.specs.iter().find(|(id,_)|id==&key){self.draft=Some(Draft::new(key,spec.clone()));frame.begin_edit(kind);}},
            Intent::Activate(key)=>{if let Some(category)=Category::from_sidebar(&key){
                self.select_category(category,frame);
                if !self.menu.mouse_activation{
                    // Resolve on the next draw, when the new content exists.
                    self.menu.transition=Some(FocusTransition::Group(category.group()));
                    self.menu.reveal=true;
                }
            }else if !self.menu.mouse_activation{self.activation=Some(key);}else if let Some((_,spec))=self.specs.iter().find(|(id,spec)|id==&key&&matches!(spec.editor,Editor::Color)){self.draft=Some(Draft::new(key,spec.clone()));frame.begin_edit(EditKind::Popup);}},
            Intent::Back=>self.back=true,Intent::Help=>self.help=true,_=>{}
        }
        if self.draft.is_some(){self.draw_editor(ctx,frame);}
        if previous!=self.category||self.menu.reveal||self.menu.transition.is_some()||self.activation.is_some()||self.draft.is_some(){ctx.request_repaint();}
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
    #[test]fn numeric_draft_accepts_typing_and_keeps_step_motion(){
        let mut n=SettingsNav::default();let mut frame=NavFrame::default();let mut router=InputRouter::default();
        n.draft=Some(Draft::new(id("test"),Spec{label:"test".into(),editor:Editor::Adjust{min:0.,max:1.,step:0.01},value:Value::Number(0.65)}));
        assert!(n.wants_text());
        assert!(!n.route(&mut frame,&mut router,Keymap{vim:true},press(Key::Char('7')),false));
        n.draft.as_mut().unwrap().text="0.72".into();
        assert!(n.route(&mut frame,&mut router,Keymap{vim:true},press(Key::Right),false));
        assert!(matches!(n.draft.as_ref().unwrap().value(),Some(Value::Number(v)) if (v-0.73).abs()<1e-9));
        n.draft.as_mut().unwrap().text="NaN".into();assert!(n.draft.as_ref().unwrap().value().is_none());
        n.draft.as_mut().unwrap().text="2".into();assert!(matches!(n.draft.as_ref().unwrap().value(),Some(Value::Number(v)) if v==1.0));
        assert!(n.route(&mut frame,&mut router,Keymap{vim:true},press(Key::Enter),false));assert_eq!(n.draft_finish,Some(true));
    }
    #[test]fn text_draft_owns_vim_letters_and_ime(){
        let mut n=SettingsNav::default();let mut frame=NavFrame::default();let mut router=InputRouter::default();n.draft=Some(Draft::new(id("test"),Spec{label:"test".into(),editor:Editor::Text,value:Value::Text(String::new())}));
        assert!(!n.route(&mut frame,&mut router,Keymap{vim:true},press(Key::Char('j')),false));assert!(!n.route(&mut frame,&mut router,Keymap{vim:true},press(Key::Enter),true));assert!(n.menu.commands.is_empty());
    }
    #[test]fn reset_confirmation_cancels_without_back_or_activation(){
        let mut n=SettingsNav::default();let mut frame=NavFrame::default();let mut router=InputRouter::default();
        n.confirm_gameplay_reset=true;n.activation=Some(id("confirm-gameplay-reset"));
        assert!(n.route(&mut frame,&mut router,Keymap{vim:true},press(Key::Escape),false));
        assert!(!n.confirm_gameplay_reset);assert!(!n.back);assert!(n.activation.is_none());assert!(n.menu.commands.is_empty());
        n.confirm_gameplay_reset=true;n.select_category(Category::Library,&mut frame);assert!(!n.confirm_gameplay_reset);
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

#[cfg(test)]
mod category_tests{
    use super::*;
    // Register a small representative content page through the real Menu
    // bridge. Distinct IDs per category model the production registration.
    fn control(c:Category,index:usize)->NavId{NavId::dynamic("test-setting",[c.group().0.into(),index.to_string().into()])}
    fn pass(n:&mut SettingsNav,frame:&mut NavFrame,ui:&mut egui::Ui,step:usize,cmd:Option<NavCommand>,mouse:Option<Category>){
        n.begin();let t=super::super::qds::theme::builtins().remove(0);let c=n.category();
        ui.push_id(step,|ui|{
            let r=ui.button("Back");n.button(frame,ui,&t,TOOLBAR,id("test-back"),r);
            for category in Category::ALL{n.row(SIDEBAR);let r=ui.button(category.title());n.button(frame,ui,&t,SIDEBAR,category.sidebar_id(),r);}
            for i in 0..2{n.row(c.group());let r=ui.button(format!("Setting {i}"));n.button(frame,ui,&t,c.group(),control(c,i),r);}
        });
        if let Some(cmd)=cmd{n.menu.commands.push_back(cmd);}
        if let Some(c)=mouse{n.menu.click(c.sidebar_id(),c.sidebar_id());}
        n.finish(ui.ctx(),frame,super::super::navigation::preferences::Preferences::default());
    }
    #[test]fn category_motion_and_independent_content_memory(){
        egui::__run_test_ui(|ui|{
            let mut n=SettingsNav::default();let mut f=NavFrame::default();
            pass(&mut n,&mut f,ui,0,None,None);
            assert_eq!(f.active().unwrap().item,control(Category::Appearance,0));
            pass(&mut n,&mut f,ui,1,Some(NavCommand::Move(Direction::Down)),None);
            assert_eq!(f.active().unwrap().item,control(Category::Appearance,1));
            pass(&mut n,&mut f,ui,2,Some(NavCommand::CycleGroup(-1)),None);
            assert_eq!(f.active().unwrap().group,SIDEBAR);
            pass(&mut n,&mut f,ui,3,Some(NavCommand::Move(Direction::Down)),None);
            assert_eq!(n.category(),Category::Library);
            pass(&mut n,&mut f,ui,4,Some(NavCommand::Activate),None);
            pass(&mut n,&mut f,ui,5,None,None);
            assert_eq!(f.active().unwrap().item,control(Category::Library,0));
            pass(&mut n,&mut f,ui,6,Some(NavCommand::Move(Direction::Down)),None);
            pass(&mut n,&mut f,ui,7,Some(NavCommand::CycleGroup(-1)),None);
            pass(&mut n,&mut f,ui,8,Some(NavCommand::Move(Direction::Up)),None);
            assert_eq!(n.category(),Category::Appearance);
            pass(&mut n,&mut f,ui,9,Some(NavCommand::CycleGroup(1)),None);
            assert_eq!(f.active().unwrap().item,control(Category::Appearance,1));
            pass(&mut n,&mut f,ui,10,None,Some(Category::Library));
            assert_eq!(n.category(),Category::Library);assert!(!f.visible());
            pass(&mut n,&mut f,ui,11,Some(NavCommand::Activate),None);
            pass(&mut n,&mut f,ui,12,None,None);
            assert_eq!(f.active().unwrap().item,control(Category::Library,1));
        });
    }
    #[test]fn gameplay_reset_requires_separate_confirmation_and_preserves_offsets(){
        use super::super::{gameplay::Options,settings::controls};
        egui::__run_test_ui(|ui|{
            let t=super::super::qds::theme::builtins().remove(0);
            let mut n=SettingsNav::default();let f=NavFrame::default();
            let mut o=Options::default();o.music_volume=0.31;o.offset_ms=17.;o.visual_offset_ms=-23.;
            let before=o.clone();let mut keys=o.keys.clone();let mut feedback=None;
            n.begin();n.activation=Some(id("reset-gameplay"));
            ui.push_id("open",|ui|controls::draw(ui,&t,&mut o,&mut keys,&mut feedback,&mut n,&f));
            assert!(n.confirm_gameplay_reset);assert_eq!(o,before);
            n.begin();n.activation=Some(id("cancel-gameplay-reset"));
            ui.push_id("cancel",|ui|controls::draw(ui,&t,&mut o,&mut keys,&mut feedback,&mut n,&f));
            assert!(!n.confirm_gameplay_reset);assert_eq!(o,before);
            n.begin();n.activation=Some(id("reset-gameplay"));
            ui.push_id("reopen",|ui|controls::draw(ui,&t,&mut o,&mut keys,&mut feedback,&mut n,&f));
            n.begin();n.activation=Some(id("confirm-gameplay-reset"));
            ui.push_id("confirm",|ui|controls::draw(ui,&t,&mut o,&mut keys,&mut feedback,&mut n,&f));
            assert!(!n.confirm_gameplay_reset);assert!(matches!(feedback,Some(controls::Feedback::Reset)));assert_eq!(o.music_volume,Options::default().music_volume);
            assert_eq!((o.offset_ms,o.visual_offset_ms),(17.,-23.));assert_eq!(keys,o.keys);
        });
    }
    #[test]fn calibration_round_trip_preserves_category_and_parent_focus(){
        use super::super::activity::{Activity,ActivityStack};
        egui::__run_test_ui(|ui|{
            let mut stack=ActivityStack::default();assert!(stack.push(Activity::Settings(SettingsNav::default())));
            let (n,nav)=stack.settings();
            pass(n,nav,ui,0,None,Some(Category::Timing));
            pass(n,nav,ui,1,Some(NavCommand::Activate),None);
            pass(n,nav,ui,2,None,None);
            pass(n,nav,ui,3,Some(NavCommand::Move(Direction::Down)),None);
            let before=nav.active().unwrap().item.clone();
            assert!(stack.push(Activity::Calibration(Box::default())));assert!(stack.pop());
            let (n,nav)=stack.settings();pass(n,nav,ui,4,None,None);
            assert_eq!(n.category(),Category::Timing);assert_eq!(nav.active().unwrap().item,before);
            assert!(stack.pop());assert!(stack.push(Activity::Settings(SettingsNav::default())));
            assert_eq!(stack.settings().0.category(),Category::Appearance);
        });
    }
    #[test]fn category_group_aliases_cover_existing_controls(){
        assert_eq!([APPEARANCE,DIRECTORIES,FIELD,KEYS,FEEDBACK,AUDIO,TIMING,NAVIGATION],Category::ALL.map(Category::group));
        assert_eq!(PREVIEW,DIRECTORIES);assert_eq!(BACKGROUND,AUDIO);
    }
}
