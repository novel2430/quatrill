//! P2-R02 Library screen. A committed SQLite snapshot drives the UI; never calculate MSD per frame.
use super::{icons::Icon, widgets as qw};
use super::{model::{self,Filter,Preferences,SongRow,Sort},theme::{self,Theme},preview::Preview,navigation::{Page,PageStack,controller::{Direction,EditKind,InputMode,NavCommand,NavFrame,NavId,Intent,FocusTransition,TargetKind,ActionOutcome,PageTransition,Registry},keymap::{InputRouter,Route},sdl as nav_sdl}};
use egui_sdl3::{egui::{self,RichText,Vec2},sdl3};
use crate::ui_canvas::EguiCanvas;
use quatrill_content::library::{self,ChartEntry,Library,ScanEvent};
use super::library_nav::{self as ln,Action as A,Edit};
use super::{history_nav::HistoryMenu,navigation::menu as nm};
use super::scores::Action as HA;
use std::{collections::{HashSet,VecDeque},path::PathBuf,sync::mpsc::{Receiver,TryRecvError},time::{Duration,Instant}};
use sdl3::{event::{Event,WindowEvent},keyboard::{Scancode,Mod}};

// Register the exact response used by mouse input, not a duplicate invisible widget.
macro_rules! track {
    ($s:expr,$ui:expr,$t:expr,$group:expr,$action:expr,$kind:expr,$response:expr) => {{
        let response=$response;let action=$action;
        $s.nav_ui.track($s.pages.nav(),$ui,$t,$group,action.fixed(),action,$kind,&response);
        response
    }};
}
macro_rules! button {
    ($s:expr,$ui:expr,$t:expr,$group:expr,$action:expr,$response:expr) => {{
        let action=$action;
        let response=track!($s,$ui,$t,$group,action.clone(),TargetKind::Button,$response);
        if response.clicked(){$s.nav_actions.push(action);}
        response
    }};
}
// Shared column inset for the fixed header and virtualized song rows.
const SONG_COLUMN_INSET:f32=12.0;
const SONG_ROW_HEIGHT:f32=58.0;
const SONG_MIN_VIEWPORT:f32=64.0;

/// Keep a fully visible selection stationary; otherwise reveal the nearest edge.
/// Match egui 0.34.3 show_rows: row spacing is included except after the last row.
/// Clamp BEFORE show_rows paints, not just when ScrollArea commits its state.
fn song_scroll_target(previous:Option<f32>,cursor:usize,count:usize,spacing:f32,viewport:f32)->Option<f32>{
    list_scroll_target(previous,cursor,count,SONG_ROW_HEIGHT,spacing,viewport.max(SONG_MIN_VIEWPORT))
}
fn list_scroll_target(previous:Option<f32>,cursor:usize,count:usize,row_height:f32,spacing:f32,viewport:f32)->Option<f32>{
    let stride=row_height+spacing;
    let content=(count as f32*stride-spacing).max(0.0);
    let max_offset=(content-viewport).max(0.0);
    let raw=previous.unwrap_or(0.0);
    let offset=raw.clamp(0.0,max_offset);
    let mut target=offset;
    if count>0 {
        let top=cursor.min(count-1) as f32*stride;
        let bottom=top+row_height;
        if top<offset {target=top;}
        else if bottom>offset+viewport {target=bottom-viewport;}
    }
    target=target.clamp(0.0,max_offset);
    // Avoid forcing an offset when egui's committed viewport already fits.
    // A sub-point difference can arise from egui's device-pixel rounding.
    if previous.is_none() || (target-raw).abs()>0.5 {Some(target)} else {None}
}
fn song_columns(rect:egui::Rect)->(f32,f32){
    let inset=SONG_COLUMN_INSET.min(rect.width().max(0.0)*0.5);
    (rect.left()+inset,rect.right()-inset)
}
fn song_header(ui:&egui::Ui,t:&Theme,header:egui::Rect,columns:(f32,f32)){
    let (left,right)=columns;
    let p=ui.painter_at(header);
    let font=egui::FontId::proportional(11.0);
    let y=header.center().y;
    // Keep a separate clip for the title so it cannot overlap MSD in a narrow panel.
    let clip=egui::Rect::from_min_max(egui::pos2(left,header.top()),egui::pos2((right-42.0).max(left),header.bottom()));
    p.with_clip_rect(clip).text(egui::pos2(left,y),egui::Align2::LEFT_CENTER,"TRACK / ARTIST",font.clone(),t.muted);
    p.text(egui::pos2(right,y),egui::Align2::RIGHT_CENTER,"MSD",font,t.muted);
}

pub struct Launch {pub navigation:super::navigation::preferences::Preferences,pub chart:ChartEntry,pub rate:f64,pub song_offset_ms:f64,pub options:super::gameplay::Options,pub autoplay:bool,pub artwork:super::preview::ResultArt,pub replay_id:Option<i64>}
struct RecordedPage {
    score:crate::scores::RecordedScore,
    history:Result<Vec<crate::scores::Ranked>,String>,
    art:Option<super::preview::ResultArt>,
}
pub struct Screen {
    pub scores:Option<crate::scores::Store>, pb_key:Option<(String,i64)>, pb_label:String,pb_count:usize,pb_replays:Vec<crate::scores::Ranked>,replay_id:Option<i64>,
    db:PathBuf,pref_path:PathBuf,prefs:Preferences,roots:Vec<PathBuf>,root_input:String,
    charts:Vec<ChartEntry>,hay:Vec<String>,rows:Vec<SongRow>,packs:Vec<(PathBuf,String)>,
    filter:Filter,selected:Option<usize>,cursor:usize,scroll_to:bool,song_scroll_offset:Option<f32>,correction_key:Option<(usize,Result<String,String>)>,offset_focus:bool,search_focus:bool,search_request:bool,dirty:bool,
    themes:Vec<Theme>,theme_idx:usize,theme_dirty:bool,theme_dir:PathBuf,
    refresh:Option<Receiver<ScanEvent>>,status:String,refresh_manual:bool,refresh_partial:bool,refresh_saved:bool,pub(crate) toasts:super::toast::Toasts,preview:Preview,
    fonts_installed:bool,pages:PageStack,nav_router:InputRouter,nav_ui:ln::UiState,history_nav:HistoryMenu,settings_nav:super::settings_nav::SettingsNav,help:bool,nav_actions:Vec<A>,calibration:super::calibration::Screen,score_page:super::scores::Screen,profile_page:super::profile::Screen,rating_worker:crate::analytics::rating::Worker,history_pages:Vec<super::chart_history::Screen>,recorded_pages:Vec<RecordedPage>,available:HashSet<String>,history_launch:Option<(String,f64,Option<i64>)>,key_draft:[String;4],autoplay:bool,launch:bool,quit:bool,
}
impl Screen {
    pub fn new(db:PathBuf,explicit:Vec<PathBuf>)->Result<Self,String>{
        let dir=model::config_dir()?;let pref_path=dir.join("library-ui.toml");
        let (mut prefs,notice)=match Preferences::load(&pref_path){Ok(p)=>(p,String::new()),Err(e)=>(Preferences::default(),format!("Preferences: {e}"))};
        prefs.gameplay.normalize();let key_draft=prefs.gameplay.keys.clone();
        let theme_dir=dir.join("themes");let (themes,errors)=theme::registry(&theme_dir);let theme_idx=themes.iter().position(|t|t.id==prefs.theme).unwrap_or(0);
        let media_db=db.with_extension("media.db");
        let score_result=crate::scores::path().and_then(|p|crate::scores::Store::open(&p));
        let (scores,score_notice)=match score_result{Ok(db)=>(Some(db),String::new()),Err(e)=>(None,format!("Scores: {e}"))};
        let mut s=Self{scores,pb_key:None,pb_label:String::new(),pb_count:0,pb_replays:Vec::new(),replay_id:None,db,pref_path,prefs,roots:vec![],root_input:String::new(),charts:vec![],hay:vec![],rows:vec![],packs:vec![],filter:Filter::default(),selected:None,cursor:0,scroll_to:true,song_scroll_offset:None,correction_key:None,offset_focus:false,search_focus:false,search_request:false,dirty:true,themes,theme_idx,theme_dirty:true,theme_dir,refresh:None,status:String::new(),refresh_manual:false,refresh_partial:false,refresh_saved:false,toasts:Default::default(),preview:Preview::new(media_db),fonts_installed:false,pages:PageStack::default(),nav_router:InputRouter::default(),nav_ui:ln::UiState::default(),history_nav:HistoryMenu::default(),settings_nav:Default::default(),help:false,nav_actions:Vec::new(),calibration:super::calibration::Screen::default(),score_page:super::scores::Screen::default(),profile_page:Default::default(),rating_worker:Default::default(),history_pages:vec![],recorded_pages:vec![],available:HashSet::new(),history_launch:None,key_draft,autoplay:false,launch:false,quit:false};
        if !notice.is_empty(){s.toasts.error("Unable to load preferences.",&notice);}
        if !errors.is_empty(){s.toasts.warn_detail("Some themes could not be loaded.",&errors.join("; "));}
        if !score_notice.is_empty(){s.toasts.error("Unable to open local scores.",&score_notice);}
        if s.db.exists(){if let Err(e)=s.reload(){s.toasts.error("Unable to load library.",&e);}}
        if !explicit.is_empty(){s.roots=explicit;}else if let Some(roots)=s.prefs.songs_dirs.clone(){s.roots=roots;}else if s.roots.is_empty(){if let Some(h)=std::env::var_os("HOME").map(PathBuf::from){s.roots=[h.join(".local/share/etterna/Songs"),h.join("Games/etterna/Songs")].into_iter().filter(|p|p.is_dir()).collect();}}
        s.refresh_recent();
        if !s.roots.is_empty(){s.start_refresh(false);}else{s.pages.push(Page::Settings);s.status="Add a Songs directory to begin".into();}
        Ok(s)
    }
    pub fn theme(&self)->&Theme{&self.themes[self.theme_idx]}
    pub fn resume(&mut self){self.nav_router.reset();self.history_nav.reset();self.history_nav.reveal=true;self.nav_ui.edit=None;self.nav_ui.suppress_text=None;self.nav_ui.ime_active=false;self.pages.nav().reset_input();self.correction_key=None;self.offset_focus=false;self.score_page.invalidate();self.profile_page.invalidate();for p in &mut self.history_pages{p.reload(self.scores.as_ref());if let Some(e)=p.error(){self.toasts.error("Unable to load chart history.",e);}}if let Some(db)=&self.scores{for p in &mut self.recorded_pages{let r=&p.score.record;match db.top_five_version(&r.chart_id,r.rate,&r.engine_version){Ok(history)=>p.history=Ok(history),Err(e)=>{self.toasts.error("Unable to load score history.",&e);if p.history.is_err(){p.history=Err(e);}}}}}self.pb_key=None;self.refresh_recent();self.theme_dirty=true;self.search_focus=false;self.search_request=false;self.preview.stop();}
    pub fn error(&mut self,message:&'static str,e:String){self.toasts.session_error(message,&e);}
    fn refresh_recent(&mut self){if let Some(db)=&self.scores{match db.recent(){Ok(ids)=>{self.prefs.recent=ids;self.dirty=true;},Err(e)=>eprintln!("Recent scores: {e}")}}}
    fn save(&mut self)->bool{match self.prefs.save(&self.pref_path){Ok(())=>true,Err(e)=>{self.toasts.error("Unable to save preferences.",&e);false}}}
    fn reload(&mut self)->Result<(),String>{let db=Library::open_reader(&self.db)?;self.roots=db.roots()?;self.charts=db.charts()?;self.profile_page.invalidate();self.rating_worker.request();self.available=self.charts.iter().filter(|c|Self::can_play(c)).map(|c|c.chart_id.clone()).collect();self.hay=model::haystacks(&self.charts);self.packs=self.charts.iter().map(|c|(c.root.clone(),c.pack.clone())).collect::<std::collections::BTreeSet<_>>().into_iter().collect();self.selected=None;self.correction_key=None;self.offset_focus=false;self.dirty=true;Ok(())}
    fn start_refresh(&mut self,manual:bool){
        if self.refresh.is_some(){return;}
        if self.roots.is_empty(){self.toasts.warning("Add a Songs directory first.");return;}
        match library::refresh_background(self.db.clone(),self.roots.clone()){
            Ok(rx)=>{self.prefs.songs_dirs=Some(self.roots.clone());self.refresh_saved=self.save();self.refresh=Some(rx);self.refresh_manual=manual;self.refresh_partial=false;self.status="Scanning library…".into();},
            Err(e)=>self.toasts.error("Unable to refresh library.",&e),
        }
    }
    fn poll_refresh(&mut self){let mut finished=false;let mut reload=false;if let Some(rx)=&self.refresh{loop{match rx.try_recv(){
        Ok(ScanEvent::RootStarted(p))=>self.status=format!("Scanning {}",p.display()),
        Ok(ScanEvent::File{done,total,..})=>self.status=format!("Scanning {done}/{total} files"),
        Ok(ScanEvent::RootFailed{path,message})=>{eprintln!("Songs root {}: {message}",path.display());if !self.refresh_partial{self.toasts.warning("Some Songs directories are unavailable.");}self.refresh_partial=true;},
        Ok(ScanEvent::Finished(r))=>{finished=true;match r{Ok(r)=>{reload=true;eprintln!("Scan: {} files · {} compiled · {} reused · {} diagnostics",r.files_seen,r.charts_compiled,r.files_reused,r.diagnostics_new);},Err(e)=>self.toasts.error("Unable to refresh library.",&e)}break;},
        Err(TryRecvError::Disconnected)=>{finished=true;self.toasts.error("Unable to refresh library.","Scan worker disconnected");break;},Err(TryRecvError::Empty)=>break,
    }}}if finished{self.refresh=None;self.status.clear();}if reload{self.preview.stop();match self.reload(){Ok(())=>{if self.refresh_manual&&!self.refresh_partial&&self.refresh_saved{self.toasts.success("Library refreshed.");}},Err(e)=>self.toasts.error("Unable to load refreshed library.",&e)}}}
    fn rebuild(&mut self){if !self.dirty{return;}self.dirty=false;let old=self.selected;let old_id=self.prefs.selected.clone();self.rows=model::query(&self.charts,&self.hay,&self.filter,&self.prefs);
        let found=self.rows.iter().enumerate().find_map(|(r,row)|row.charts.iter().copied().find(|i|Some(*i)==old).map(|i|(r,i))).or_else(||self.rows.iter().enumerate().find_map(|(r,row)|row.charts.iter().copied().find(|i|old_id.as_ref()==Some(&self.charts[*i].chart_id)).map(|i|(r,i))));
        let (cursor,selected)=found.map(|(r,i)|(r,Some(i))).unwrap_or_else(||(0,self.rows.first().and_then(|r|r.charts.first().copied())));self.cursor=cursor;self.selected=selected;self.scroll_to=true;
    }
    fn select_chart(&mut self,i:usize){self.selected=Some(i);self.prefs.selected=Some(self.charts[i].chart_id.clone());}
    fn select_row(&mut self,r:usize,scroll:bool){if let Some(row)=self.rows.get(r){let i=row.charts[0];self.cursor=r;self.select_chart(i);self.scroll_to=scroll;}}
    fn move_chart(&mut self,delta:isize){if let Some(row)=self.rows.get(self.cursor){let pos=row.charts.iter().position(|i|Some(*i)==self.selected).unwrap_or(0);let i=row.charts[pos.saturating_add_signed(delta).min(row.charts.len()-1)];self.select_chart(i);}}
    fn scope(&mut self,scope:&str,pack:String,root:Option<PathBuf>){self.prefs.scope=scope.into();self.prefs.pack=pack;self.prefs.root=root;if scope=="recent"{self.filter.sort=Sort::Recent;}else if self.filter.sort==Sort::Recent{self.filter.sort=Sort::Relevance;}self.dirty=true;self.save();}
    fn favorite(&mut self){if let Some(i)=self.selected{let id=self.charts[i].chart_id.clone();if !self.prefs.favorites.remove(&id){self.prefs.favorites.insert(id);}self.dirty=true;self.save();}}
    fn random(&mut self){if !self.rows.is_empty(){let r=(crate::ticks_ns() as usize)%self.rows.len();self.select_row(r,true);}}
    fn open_page(&mut self,page:Page){
        self.nav_router.reset();self.history_nav.reset();if self.pages.current()==Page::Settings&&page==Page::Calibration{self.settings_nav.suspend();}else{self.settings_nav.reset();}self.help=false;if let Some(id)=self.nav_ui.native_focus.take(){self.nav_ui.release_focus=Some(id);}self.nav_ui.edit=None;self.nav_ui.ime_active=false;self.nav_ui.suppress_text=None;let show=self.pages.nav().visible();self.pages.push(page);if show&&matches!(page,Page::Scores|Page::ChartHistory|Page::RecordedResults|Page::Settings|Page::Calibration|Page::Profile){self.pages.nav().show();}self.offset_focus=false;self.launch=false;self.replay_id=None;self.history_launch=None;self.search_focus=false;self.search_request=false;
        self.score_page.search_focus=false;self.score_page.search_request=false;self.score_page.search_finish=None;self.preview.stop();
        if page==Page::Scores{self.score_page.invalidate();}
        if page==Page::Profile{self.profile_page.enter();}
        if page==Page::Calibration{self.rating_worker.stop();self.calibration.reset();}
    }
    fn back_page(&mut self){
        let page=self.pages.current();
        if self.pages.pop(){
            self.nav_router.reset();self.history_nav.reset();self.history_nav.reveal=true;if page==Page::Calibration&&self.pages.current()==Page::Settings{self.settings_nav.suspend();}else{self.settings_nav.reset();}self.help=false;self.nav_ui.ime_active=false;self.nav_ui.suppress_text=None;
            match page{Page::ChartHistory=>{self.history_pages.pop();},Page::RecordedResults=>{self.recorded_pages.pop();},Page::Calibration=>self.calibration.reset(),_=>{}}
            self.search_focus=false;self.search_request=false;self.score_page.search_focus=false;self.score_page.search_request=false;self.score_page.search_finish=None;self.preview.stop();
            if self.pages.current()==Page::Library{self.nav_ui.reveal=true;self.scroll_to=self.pages.nav().active().is_some_and(|f|f.group==ln::SONGS);}
        }
    }
    fn can_play(c:&ChartEntry)->bool{c.root_available&&c.simfile.is_file()&&c.music.as_ref().is_some_and(|p|p.is_file())}
    fn open_history(&mut self,id:String,rate:f64){
        if self.pages.current()==Page::ChartHistory{return;}
        let art=self.charts.iter().find(|c|c.chart_id==id&&c.root_available).map(|c|self.preview.result_art(c));
        let page=super::chart_history::Screen::new(id,rate,self.scores.as_ref(),art);if let Some(e)=page.error(){self.toasts.error("Unable to load chart history.",e);return;}
        self.history_pages.push(page);self.open_page(Page::ChartHistory);
    }
    fn open_recorded(&mut self,id:i64){
        if self.pages.current()==Page::RecordedResults{return;}
        let result=self.scores.as_ref().ok_or_else(||"Score database unavailable".to_string()).and_then(|db|db.recorded(id));
        match result{
            Ok(score)=>{
                let r=&score.record;
                let history=self.scores.as_ref().expect("record loaded").top_five_version(&r.chart_id,r.rate,&r.engine_version);
                if let Err(e)=&history{self.toasts.error("Unable to load score history.",e);}
                let art=self.charts.iter().find(|c|c.chart_id==r.chart_id&&c.root_available).map(|c|self.preview.result_art(c));
                self.recorded_pages.push(RecordedPage{score,history,art});self.open_page(Page::RecordedResults);
            },Err(e)=>self.toasts.error("Unable to open recorded results.",&e),
        }
    }
    // Session has released audio/video; represent the live saved result as its
    // historical equivalent on the stack before opening full history.
    pub fn completed_history(&mut self,id:i64){
        let result=self.scores.as_ref().ok_or_else(||"Score database unavailable".to_string()).and_then(|db|db.recorded(id));
        match result{Ok(s)=>{
            if self.pages.current()!=Page::RecordedResults&&self.pages.current()!=Page::ChartHistory{self.open_recorded(id);}
            if self.pages.current()!=Page::ChartHistory{self.open_history(s.record.chart_id,s.record.rate);}
            else if let Some(page)=self.history_pages.last_mut(){page.reload(self.scores.as_ref());if let Some(e)=page.error(){self.toasts.error("Unable to load chart history.",e);}}
        },Err(e)=>self.toasts.error("Unable to open recorded results.",&e)}
    }
    fn score_action(&mut self,action:super::scores::Action){
        use super::scores::Action;
        match action{
            Action::Back=>self.back_page(),Action::Settings=>self.open_page(Page::Settings),
            Action::Reload|Action::Tab(_)|Action::Search|Action::Clear|Action::Rate(_)=>{},
            Action::Chart(id,rate)=>self.open_history(id,rate),
            Action::Details(id)=>self.open_recorded(id),
            Action::Replay(id,chart,rate)=>{self.history_launch=Some((chart,rate,Some(id)));},
            Action::Play(chart,rate)=>{self.history_launch=Some((chart,rate,None));},
            Action::GoToSong(chart,rate)=>{
                if let Some(i)=self.charts.iter().position(|c|c.chart_id==chart){
                    self.nav_router.reset();self.pages.reset();self.history_pages.clear();self.recorded_pages.clear();
                    self.filter=Filter{rate:(rate as f32).clamp(0.7,2.0),..Filter::default()};self.scope("",String::new(),None);self.select_chart(i);self.rebuild();if let Some(r)=self.rows.get(self.cursor){let id=ln::song_id(r);self.focus_item(id);self.nav_ui.reveal=true;}self.save();
                }else{self.toasts.warning("Chart is no longer available.");}
            },
        }
    }
    // Registry borrows only the existing logical rows. Ordinary targets are a
    // small snapshot from the last rendered frame. No egui widgets per hidden row.
    fn with_nav<R>(&mut self,f:impl FnOnce(&mut NavFrame,&Registry<'_,A>)->R)->R{
        let packs=ln::Packs{rows:&self.packs,viewport:self.nav_ui.pack_viewport};
        let songs=ln::Songs{rows:&self.rows,viewport:self.nav_ui.song_viewport};
        let r=self.nav_ui.registry(&packs,&songs,&self.prefs,self.cursor);
        f(self.pages.nav(),&r)
    }
    fn focus_item(&mut self,id:NavId){self.with_nav(|f,r|{f.apply(r,FocusTransition::Item(id));});}
    fn follow_focus(&mut self){
        let Some(f)=self.pages.nav().active().cloned()else{return;};
        if f.group==ln::PACKS{self.choose_pack(f.slot.row);}
        if f.group==ln::SONGS{if f.slot.row!=self.cursor{self.select_row(f.slot.row,true);}else{self.scroll_to=true;}}
    }
    fn choose_pack(&mut self,row:usize){
        if row==ln::selected_pack(&self.packs,&self.prefs){return;}
        if let Some((scope,_))=ln::SCOPES.get(row){self.scope(scope,String::new(),None);}
        else if let Some((root,pack))=self.packs.get(row.saturating_sub(ln::SCOPES.len())).cloned(){self.scope("",pack,Some(root));}
        self.rebuild();
    }
    fn slider_value(&self,a:&A)->Option<(f32,f32)>{match a{
        A::Min=>Some((self.filter.min,self.filter.max)),A::Max=>Some((self.filter.max,self.filter.min)),A::Rate=>Some((self.filter.rate,0.0)),
        A::Speed=>Some((if self.prefs.gameplay.xmod{self.prefs.gameplay.x_multiplier}else{self.prefs.gameplay.speed},0.0)),_=>None}}
    fn set_slider(&mut self,a:&A,value:f32,restore:Option<f32>){match a{
        A::Min=>{self.filter.min=value.clamp(0.0,50.0);self.filter.max=restore.unwrap_or(self.filter.max.max(self.filter.min));self.dirty=true;},
        A::Max=>{self.filter.max=value.clamp(0.0,50.0);self.filter.min=restore.unwrap_or(self.filter.min.min(self.filter.max));self.dirty=true;},
        A::Rate=>{self.filter.rate=if restore.is_some(){value}else{(value*10.0).round()/10.0}.clamp(0.7,2.0);self.dirty=true;},
        A::Speed=>{if self.prefs.gameplay.xmod{self.prefs.gameplay.x_multiplier=value.clamp(0.25,10.0);}else{self.prefs.gameplay.speed=value.clamp(150.0,1200.0);}},_=>{}}
        self.rebuild();
    }
    fn begin_edit(&mut self,kind:EditKind,a:A){
        if self.nav_ui.edit.is_some(){self.finish_edit(true,false);}
        let draft=match &a{
            A::Search=>Edit::Search,
            A::Sort=>Edit::Sort{old:self.filter.sort,draft:self.filter.sort},
            A::Offset=>{let Some((idx,Ok(key)))=&self.correction_key else{return;};if Some(*idx)!=self.selected{return;}let old=self.prefs.song_correction(key);Edit::Number{key:key.clone(),old,draft:format!("{old:.1}"),request:true}},
            _=>{let Some((old,other))=self.slider_value(&a)else{return;};Edit::Slider{action:a.clone(),old,other}},
        };
        self.pages.nav().begin_edit(kind);self.focus_item(a.fixed());self.nav_router.reset();self.nav_ui.edit=Some(draft);
        if a==A::Search{self.search_request=true;self.search_focus=true;}
        if a==A::Offset{self.offset_focus=true;}
        self.nav_ui.reveal=true;
    }
    fn adjust_edit(&mut self,d:i8){
        if let Some(Edit::Sort{draft,..})=&mut self.nav_ui.edit{*draft=ln::next_sort(*draft,d);return;}
        if let Some(Edit::Slider{action,..})=&self.nav_ui.edit{let a=action.clone();if let Some((value,_))=self.slider_value(&a){let step=match a{A::Rate=>0.1,A::Speed if self.prefs.gameplay.xmod=>0.05,A::Speed=>10.0,_=>0.5};self.set_slider(&a,value+step*f32::from(d),None);}}
    }
    fn finish_edit(&mut self,commit:bool,explicit:bool){
        let Some(edit)=self.nav_ui.edit.take()else{return;};let search=matches!(&edit,Edit::Search);let mut transition=if !commit&&explicit{FocusTransition::Restore}else{FocusTransition::Stay};
        match edit{
            Edit::Search=>{self.search_focus=false;self.search_request=false;self.rebuild();if commit&&explicit{if self.rows.is_empty(){transition=FocusTransition::Item(A::Search.fixed());}else{self.select_row(0,true);transition=FocusTransition::Item(ln::song_id(&self.rows[0]));}}},
            Edit::Slider{action,old,other}=>{if !commit{self.set_slider(&action,old,Some(other));}else if action==A::Speed{self.save();}},
            Edit::Sort{old,draft}=>{self.filter.sort=if commit{draft}else{old};self.dirty=true;self.rebuild();},
            Edit::Number{key,old,draft,request}=>{let _=request;self.offset_focus=false;if commit{match draft.trim().parse::<f64>().ok().filter(|n|n.is_finite()){Some(n)=>{self.prefs.set_song_correction(key,n);self.save();},None=>{self.toasts.warning("Enter a valid offset value.");}}}else{self.prefs.set_song_correction(key,old);}},
        }
        if let Some(id)=self.nav_ui.native_focus.take(){self.nav_ui.release_focus=Some(id);}self.nav_ui.ime_active=false;self.nav_router.reset();
        self.with_nav(|f,r|{
            if search&&!commit&&explicit&&!f.edit_origin().is_some_and(|o|r.has_item(&o.item)){transition=FocusTransition::Item(A::Search.fixed());}
            f.finish_edit(r,transition);
        });self.nav_ui.reveal=explicit;
        if explicit{self.follow_focus();}
    }
    fn current_pb(&self)->bool{self.selected.is_some_and(|i|self.pb_key.as_ref().is_some_and(|(id,rate)|id==&self.charts[i].chart_id&&*rate==crate::scores::rate_key(f64::from(self.filter.rate))))}
    fn activate(&mut self,a:A)->ActionOutcome<PageTransition<Page,()>>{
        let mut focus=FocusTransition::Stay;let mut page=PageTransition::Stay;
        match a{
            A::Settings=>page=PageTransition::Push(Page::Settings),A::Scores=>page=PageTransition::Push(Page::Scores),A::Profile=>page=PageTransition::Push(Page::Profile),A::Refresh=>self.start_refresh(true),
            A::Search=>self.begin_edit(EditKind::Search,A::Search),A::Clear=>{self.filter.text.clear();self.dirty=true;},A::Sort=>self.begin_edit(EditKind::Popup,A::Sort),
            A::Limit=>{self.filter.limit=!self.filter.limit;self.dirty=true;},A::Random=>{self.random();if let Some(r)=self.rows.get(self.cursor){focus=FocusTransition::Item(ln::song_id(r));}},
            A::Pack(row)=>{self.choose_pack(row);if let Some(r)=self.rows.get(self.cursor){focus=FocusTransition::Item(ln::song_id(r));}},
            A::Song(row)=>{if row!=self.cursor{self.select_row(row,true);}if self.selected.is_some(){focus=if self.selected.is_some_and(|i|Self::can_play(&self.charts[i])){FocusTransition::Item(A::Play.fixed())}else{FocusTransition::Group(ln::DETAILS)};}},
            A::Play=>{if self.selected.is_some_and(|i|Self::can_play(&self.charts[i])){self.launch=true;}else{self.toasts.push("Song audio unavailable.");}},
            A::History=>{if self.current_pb()&&self.pb_count>0{if let Some(i)=self.selected{self.open_history(self.charts[i].chart_id.clone(),f64::from(self.filter.rate));}}},
            A::Replay=>{if self.current_pb()&&self.selected.is_some_and(|i|Self::can_play(&self.charts[i])){if let Some(row)=self.pb_replays.first(){self.replay_id=Some(row.id);self.launch=true;}}},
            A::Chart(id)=>{
                // A refresh may replace/reorder chart indices between draw and key dispatch.
                let i=self.rows.get(self.cursor).and_then(|r|r.charts.iter().copied().find(|&i|self.charts.get(i).is_some_and(|c|c.chart_id==id)));
                if let Some(i)=i{self.select_chart(i);}
            },
            A::Cmod=>self.prefs.gameplay.xmod=false,A::Xmod=>self.prefs.gameplay.xmod=true,
            A::ResetOffset=>{if let Some((idx,Ok(key)))=&self.correction_key{if Some(*idx)==self.selected{self.prefs.set_song_correction(key.clone(),0.0);self.save();}}},
            A::Autoplay=>self.autoplay=!self.autoplay,A::Favorite=>self.favorite(),A::Preview=>{self.prefs.preview=!self.prefs.preview;self.save();},
            A::Min|A::Max|A::Rate|A::Speed=>self.begin_edit(EditKind::Adjustment,a),A::Offset=>self.begin_edit(EditKind::Number,A::Offset),
        }
        self.rebuild();ActionOutcome{page,focus}
    }
    fn dispatch(&mut self,a:A,keyboard:bool){
        let result=self.activate(a);
        if let PageTransition::Push(page)=result.page{self.open_page(page);return;}
        if self.pages.current()!=Page::Library{return;}
        self.with_nav(|f,r|{f.apply(r,result.focus);});
        if keyboard{self.pages.nav().show();self.nav_ui.reveal=true;self.follow_focus();}
    }
    fn key(&mut self,k:Scancode,mods:Mod,repeat:bool)->bool{
        let page=self.pages.current();
        let stroke=nav_sdl::stroke(k,mods,repeat);
        let keymap=self.prefs.navigation.keymap();
        if self.help{if matches!(k,Scancode::Escape|Scancode::Return)&&!repeat{self.help=false;}return true;}
        if page==Page::Settings{if k==Scancode::Space&&!self.settings_nav.wants_text(){return true;}return self.settings_nav.route(self.pages.nav(),&mut self.nav_router,keymap,stroke,self.nav_ui.ime_active);}
        if page==Page::Calibration{
            if self.calibration.running()||k==Scancode::Space{return true;}
            return match self.nav_router.route(keymap,InputMode::Normal,stroke,Instant::now()){
                Route::Command(NavCommand::Help)=>{self.help=true;true},Route::Command(c)=>{self.calibration.command(c);true},Route::Consume=>true,_=>false,
            };
        }
        if page==Page::Profile{
            if k==Scancode::Space{return true;}
            return match self.nav_router.route(keymap,InputMode::Normal,stroke,Instant::now()){
                Route::Command(NavCommand::Help)=>{self.help=true;true},Route::Command(c)=>{self.profile_page.command(c);true},Route::Consume=>true,_=>false,
            };
        }
        if matches!(page,Page::Scores|Page::ChartHistory|Page::RecordedResults){
            if page==Page::Scores&&self.score_page.search_focus{
                if !self.nav_ui.ime_active&&!stroke.mods.ctrl&&!stroke.mods.alt&&!stroke.mods.super_key{
                    if matches!(k,Scancode::Return|Scancode::Escape|Scancode::Tab){if !repeat&&k!=Scancode::Tab{self.score_page.search_finish=Some(k==Scancode::Return);}return true;}
                }
                return false;
            }
            if k==Scancode::Space{return true;}
            return match self.nav_router.route(keymap,InputMode::Normal,stroke,Instant::now()){
                Route::Command(NavCommand::Help)=>{self.help=true;true},Route::Command(cmd)=>{self.history_nav.commands.push_back(cmd);true},Route::Consume=>true,_=>false,
            };
        }
        if self.nav_ui.edit.is_some(){
            if self.nav_ui.ime_active&&matches!(self.nav_ui.edit,Some(Edit::Search|Edit::Number{..}))&&matches!(k,Scancode::Return|Scancode::Escape){return false;}
            // Text/IME stays native; only explicit commit/cancel and Tab are owned here.
            if !stroke.mods.ctrl&&!stroke.mods.alt&&!stroke.mods.super_key{
                match k{Scancode::Tab=>return true,Scancode::Return|Scancode::Escape=>{if !repeat{self.finish_edit(k==Scancode::Return,true);}return true;},_=>{}}
            }
            if matches!(self.nav_ui.edit,Some(Edit::Sort{..})){
                if stroke.mods.ctrl||stroke.mods.alt||stroke.mods.super_key{return true;}
                match k{Scancode::Up|Scancode::Left=>self.adjust_edit(-1),Scancode::Down|Scancode::Right=>self.adjust_edit(1),Scancode::K|Scancode::H if keymap.vim=>self.adjust_edit(-1),Scancode::J|Scancode::L if keymap.vim=>self.adjust_edit(1),_=>{}}return true;
            }
        }
        let mode=self.pages.nav().mode();if mode==InputMode::Normal&&k==Scancode::Space{return true;}let route=self.nav_router.route(keymap,mode,stroke,Instant::now());
        match route{
            Route::Adjust(d)=>{self.adjust_edit(d);return true;},Route::CommitEdit=>{self.finish_edit(true,true);return true;},Route::CancelEdit=>{self.finish_edit(false,true);return true;},Route::Consume=>return true,
            Route::Command(cmd)=>{
                if self.pages.nav().active().is_some_and(|f|f.group==ln::SONGS)&&matches!(cmd,NavCommand::Move(Direction::Left|Direction::Right)){
                    self.pages.nav().show();self.move_chart(if cmd==NavCommand::Move(Direction::Left){-1}else{1});self.scroll_to=true;return true;
                }
                let intent=self.with_nav(|f,r|f.command(r,cmd));self.nav_ui.reveal=true;
                match intent{
                    Intent::FocusChanged(_)=>self.follow_focus(),Intent::Activate(a)=>self.dispatch(a,true),Intent::BeginEdit(kind,a)=>self.begin_edit(kind,a),
                    Intent::Search=>self.begin_edit(EditKind::Search,A::Search),Intent::Favorite=>self.dispatch(A::Favorite,true),Intent::Random=>self.dispatch(A::Random,true),
                    Intent::RateStep(d)=>self.set_slider(&A::Rate,self.filter.rate+0.1*f32::from(d),None),Intent::Help=>self.help=true,Intent::Back|Intent::None=>{},
                }
                if self.pages.nav().active().is_some_and(|f|f.group==ln::SONGS){self.scroll_to=true;}
                return true;
            },_=>{}
        }false
    }
    fn top(&mut self,root:&mut egui::Ui,t:&Theme){
        use super::header;
        header::bar(root,t,"library-top",|ui|{
            match self.pages.current(){
                Page::Library=>{
                    header::brand(ui,t);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        self.nav_ui.start_row(ln::TOOLBAR);
                        // Library's RTL registration prepends each target.
                        button!(self,ui,t,ln::TOOLBAR,A::Settings,qw::icon_button(ui,t,Icon::Settings,"Settings",true));
                        button!(self,ui,t,ln::TOOLBAR,A::Profile,qw::icon_button(ui,t,Icon::Profile,"Profile",true));
                        button!(self,ui,t,ln::TOOLBAR,A::Scores,qw::icon_button(ui,t,Icon::Scores,"Scores",true));
                        button!(self,ui,t,ln::TOOLBAR,A::Refresh,qw::icon_button(ui,t,Icon::Refresh,"Refresh library",self.refresh.is_none()));
                    });
                },
                Page::Profile=>self.profile_page.header(ui,t,self.pages.nav()),
                Page::Scores=>{
                    self.history_nav.row(nm::TOOLBAR);
                    let response=header::back(ui,t,true,false);
                    self.history_nav.track(self.pages.nav(),ui,t,nm::TOOLBAR,NavId::fixed("history.back"),TargetKind::Button,HA::Back,&response,false);
                    header::title(ui,t,"Scores");
                    let (settings,reload)=ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                        (qw::icon_button(ui,t,Icon::Settings,"Settings",true),qw::icon_button(ui,t,Icon::Refresh,"Reload scores",true))
                    }).inner;
                    // Append in visual order, irrespective of RTL paint order.
                    for (id,a,response) in [("scores.reload",HA::Reload,reload),("history.settings",HA::Settings,settings)]{
                        self.history_nav.track(self.pages.nav(),ui,t,nm::TOOLBAR,NavId::fixed(id),TargetKind::Button,a,&response,false);
                    }
                },
                Page::ChartHistory|Page::RecordedResults=>{
                    let response=header::back(ui,t,true,false);
                    self.history_nav.track(self.pages.nav(),ui,t,nm::TOOLBAR,NavId::fixed("history.back"),TargetKind::Button,HA::Back,&response,false);
                    header::title(ui,t,if self.pages.current()==Page::ChartHistory{"Chart History"}else{"Results"});
                },
                Page::Settings=>{
                    let r=header::back(ui,t,true,false);
                    if self.settings_nav.button(self.pages.nav(),ui,t,nm::TOOLBAR,super::settings_nav::id("settings-back"),r){self.settings_nav.back=true;}
                    header::title(ui,t,"Settings");
                },
                Page::Calibration=>{
                    let r=header::back(ui,t,true,false);
                    header::title(ui,t,"Calibration");
                    if self.calibration.toolbar(self.pages.nav(),ui,t,&r){self.back_page();}
                },
            }
        });
        if self.pages.current()!=Page::Library{return;}
        egui::Panel::top("library-filters").frame(egui::Frame::NONE.fill(t.background).inner_margin(egui::Margin::symmetric(header::INSET,8))).show_inside(root,|ui|{
            let mut sort_anchor=None;self.nav_ui.start_row(ln::FILTERS);ui.horizontal_wrapped(|ui|{
                qw::glyph(ui,t,Icon::Search);
                let search_width=ui.available_width().mul_add(0.54,0.0).max(130.0);
                let edit=track!(self,ui,t,ln::FILTERS,A::Search,TargetKind::Search,qw::toolbar_text_edit(ui,search_width,egui::TextEdit::singleline(&mut self.filter.text).hint_text("Search songs, artists, packs, charters  /")));
                let requested=self.search_request;if requested{edit.request_focus();self.search_request=false;}
                if edit.changed(){self.dirty=true;}
                self.search_focus=requested||edit.has_focus();
                if self.search_focus{
                    if !matches!(self.nav_ui.edit,Some(Edit::Search)) {self.begin_edit(EditKind::Search,A::Search);self.search_request=false;self.pages.nav().hide();}
                    self.nav_ui.native_focus=Some(edit.id);
                }else if matches!(self.nav_ui.edit,Some(Edit::Search)){self.finish_edit(true,false);}
                button!(self,ui,t,ln::FILTERS,A::Clear,qw::icon_button(ui,t,Icon::Close,"Clear search",true));
                let sort=match &self.nav_ui.edit{Some(Edit::Sort{draft,..})=>*draft,_=>self.filter.sort};
                let response=track!(self,ui,t,ln::FILTERS,A::Sort,TargetKind::Popup,qw::toolbar_button(ui,t,Icon::ChevronDown,&format!("{sort:?}"),"Sort search results",true));
                sort_anchor=Some(response.rect);
                if response.clicked(){if matches!(self.nav_ui.edit,Some(Edit::Sort{..})){self.finish_edit(true,false);}else{self.nav_actions.push(A::Sort);}}
            });
            if let (Some(Edit::Sort{draft,..}),Some(anchor))=(&self.nav_ui.edit,sort_anchor){
                let draft=*draft;let mut choose=None;
                let popup=egui::Area::new(egui::Id::new("library-sort-menu")).order(egui::Order::Foreground).fixed_pos(anchor.left_bottom()).show(ui.ctx(),|ui|{
                    egui::Frame::popup(ui.style()).show(ui,|ui|{ui.set_min_width(anchor.width());for sort in [Sort::Relevance,Sort::Title,Sort::Msd,Sort::Recent]{if ui.selectable_label(draft==sort,format!("{sort:?}")).clicked(){choose=Some(sort);}}});
                });
                if let Some(sort)=choose{if let Some(Edit::Sort{draft,..})=&mut self.nav_ui.edit{*draft=sort;}self.finish_edit(true,false);}
                else if ui.input(|i|i.pointer.any_click()&&i.pointer.interact_pos().is_some_and(|p|!anchor.contains(p)&&!popup.response.rect.contains(p))){self.finish_edit(false,false);}
            }
            let old=self.filter.clone();self.nav_ui.start_row(ln::FILTERS);ui.horizontal_wrapped(|ui|{
                track!(self,ui,t,ln::FILTERS,A::Limit,TargetKind::Toggle,ui.checkbox(&mut self.filter.limit,"MSD range"));
                track!(self,ui,t,ln::FILTERS,A::Min,TargetKind::Slider,theme::slider(ui,t,self.filter.limit,&mut self.filter.min,0.0..=50.0,0.5,100.0));ui.small(format!("{:.1}",self.filter.min));ui.label("–");
                track!(self,ui,t,ln::FILTERS,A::Max,TargetKind::Slider,theme::slider(ui,t,self.filter.limit,&mut self.filter.max,0.0..=50.0,0.5,100.0));ui.small(format!("{:.1}",self.filter.max));ui.label("Rate");
                track!(self,ui,t,ln::FILTERS,A::Rate,TargetKind::Slider,theme::slider(ui,t,true,&mut self.filter.rate,0.7..=2.0,0.1,100.0));ui.small(format!("{:.1}x",self.filter.rate));
                button!(self,ui,t,ln::FILTERS,A::Random,qw::icon_button(ui,t,Icon::Random,"Random song (r)",true));
            });if self.filter!=old{if self.filter.min>self.filter.max{if self.filter.min!=old.min{self.filter.max=self.filter.min;}else{self.filter.min=self.filter.max;}}self.dirty=true;}
        });
    }
    fn settings(&mut self,root:&mut egui::Ui,t:&Theme){
        use super::settings::{self,Category};
        let mut calibrate=false;let mut save=false;let mut feedback=None;let mut themes_reloaded=false;
        let category=self.settings_nav.category();
        settings::sidebar(root,t,&mut self.settings_nav,self.pages.nav());
        let old=self.prefs.gameplay.clone();
        settings::content(root,t,category,|ui|{match category{
            Category::Appearance=>{
            let (chosen,reload)=settings::appearance::draw(ui,t,&self.themes,self.theme_idx,&self.theme_dir,&mut self.settings_nav,self.pages.nav());
            if let Some(i)=chosen{self.theme_idx=i;self.theme_dirty=true;}
            if reload{let (themes,errors)=theme::registry(&self.theme_dir);self.themes=themes;self.theme_idx=self.themes.iter().position(|t|t.id==self.prefs.theme).unwrap_or(0);self.theme_dirty=true;if errors.is_empty(){themes_reloaded=true;}else{self.toasts.warn_detail("Some themes could not be loaded.",&errors.join("; "));}}
            if self.prefs.theme!=self.themes[self.theme_idx].id{self.prefs.theme=self.themes[self.theme_idx].id.clone();save=true;}
            },
            Category::Library=>{
                let outcome=settings::library::draw(ui,t,&mut self.roots,&mut self.root_input,&mut self.prefs.preview,self.refresh.is_none(),&mut self.settings_nav,self.pages.nav());
                save|=outcome.preview_changed;if outcome.invalid_path{self.toasts.warning("Invalid or duplicate Songs directory.");}
                if outcome.refresh{self.start_refresh(true);}
            },
            Category::NoteField=>settings::notefield::draw(ui,t,&mut self.prefs.gameplay,&mut self.settings_nav,self.pages.nav()),
            Category::HitFeedback=>settings::feedback::draw(ui,t,&mut self.prefs.gameplay,&mut self.settings_nav,self.pages.nav()),
            Category::Controls=>settings::controls::draw(ui,t,&mut self.prefs.gameplay,&mut self.key_draft,&mut feedback,&mut self.settings_nav,self.pages.nav()),
            Category::AudioDisplay=>settings::audio_display::draw(ui,t,&mut self.prefs.gameplay,&mut self.settings_nav,self.pages.nav()),
            Category::Timing=>{calibrate=settings::timing::draw(ui,t,&mut self.prefs.gameplay,&mut self.settings_nav,self.pages.nav());},
            Category::Navigation=>{
                let old=self.prefs.navigation;
                settings::navigation::draw(ui,t,&mut self.prefs.navigation,&mut self.settings_nav,self.pages.nav());
                if old.vim!=self.prefs.navigation.vim{self.nav_router.reset();}
                save|=old!=self.prefs.navigation;
            },
        }});
        save|=self.prefs.gameplay!=old;
        use super::settings::controls::Feedback;
        match feedback{
            Some(Feedback::Keys)=>{if self.save(){self.toasts.success("Lane keys updated.");}},
            Some(Feedback::Reset)=>{if self.save(){self.toasts.success("Gameplay defaults restored.");}},
            Some(Feedback::Invalid(e))=>{let msg=if e.starts_with("Reserved control:"){"This key is reserved."}else if e=="Each lane needs a different key"{"Each lane needs a different key."}else{"Invalid key name."};self.toasts.warn_detail(msg,&e);if save{self.save();}},
            None=>{let saved=!save||self.save();if themes_reloaded&&saved{self.toasts.success("Themes reloaded.");}},
        }
        self.settings_nav.finish(root.ctx(),self.pages.nav(),self.prefs.navigation);
        if self.settings_nav.back{self.back_page();}else if calibrate{self.open_page(Page::Calibration);}
    }
    fn draw(&mut self,ctx:&egui::Context){
        if !self.fonts_installed{theme::install_fonts(ctx);self.fonts_installed=true;}
        self.preview.upload(ctx);if self.theme_dirty{theme::apply(ctx,self.theme());self.theme_dirty=false;}
        // egui-sdl3 supplies a Context rather than a root Ui. Build one shared
        // background Ui for all panels, after applying the current theme.
        let mut root_ui=egui::Ui::new(ctx.clone(),egui::Id::new("quatrill-library-root"),
            egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(ctx.content_rect()));
        let root=&mut root_ui;
        let t=self.theme().clone();
        if let Some(id)=self.nav_ui.release_focus.take(){ctx.memory_mut(|m|m.surrender_focus(id));}
        if self.pages.current()==Page::Library{self.nav_ui.begin_draw();}
        if self.pages.current()==Page::Settings{self.settings_nav.release_native_focus(ctx);self.settings_nav.begin();}
        if self.pages.current()==Page::Calibration{self.calibration.begin_nav(self.pages.nav());}
        if self.pages.current()==Page::Profile{self.profile_page.begin();}
        if matches!(self.pages.current(),Page::Scores|Page::ChartHistory|Page::RecordedResults){self.history_nav.begin();}
        self.top(root,&t);
        if self.pages.current()==Page::Profile{
            if self.prefs.navigation.indicator{egui::Panel::bottom("profile-nav-indicator").frame(egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(8))).show_inside(root,|ui|{ui.horizontal_wrapped(|ui|super::navigation::preferences::indicator(ui,self.pages.nav(),self.prefs.navigation));});}
            match self.profile_page.draw(root,&t,self.scores.as_ref(),&self.charts,self.pages.nav(),self.rating_worker.running(),self.rating_worker.analytics_running(),&mut self.toasts){
                Some(super::profile::Outcome::Back)=>self.back_page(),
                Some(super::profile::Outcome::Recorded(id))=>self.open_recorded(id),
                Some(super::profile::Outcome::Reload)=>self.rating_worker.request_user(),None=>{},
            }return;
        }
        if self.pages.current()==Page::Calibration{
            if !self.calibration.running()&&self.prefs.navigation.indicator{egui::Panel::bottom("calibration-nav-indicator").frame(egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(8))).show_inside(root,|ui|{ui.horizontal_wrapped(|ui|super::navigation::preferences::indicator(ui,self.pages.nav(),self.prefs.navigation));});}
            match self.calibration.draw(root,&t,&self.prefs.gameplay,self.pages.nav()){
                super::calibration::Outcome::Apply(mode,offset)=>{self.prefs.gameplay.apply_calibration(mode,offset);if self.save(){self.toasts.success(match mode{crate::calibration::Mode::Audio=>"Audio calibration applied.",crate::calibration::Mode::Visual=>"Visual calibration applied."});}},super::calibration::Outcome::Back=>self.back_page(),super::calibration::Outcome::None=>{},
            }
            return;
        }
        if matches!(self.pages.current(),Page::Scores|Page::ChartHistory|Page::RecordedResults){
            if self.prefs.navigation.indicator{egui::Panel::bottom("history-nav-indicator").frame(egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(8))).show_inside(root,|ui|{ui.horizontal_wrapped(|ui|super::navigation::preferences::indicator(ui,self.pages.nav(),self.prefs.navigation));});}
            let action=match self.pages.current(){
                Page::Scores=>self.score_page.draw(root,&t,self.scores.as_ref(),&self.available,&mut self.history_nav,self.pages.nav(),&mut self.toasts),
                Page::ChartHistory=>if let Some(p)=self.history_pages.last_mut(){p.draw(root,&t,&self.available,&mut self.history_nav,self.pages.nav())}else{None},
                Page::RecordedResults=>{
                    if let Some(p)=self.recorded_pages.last_mut(){
                        if let Some(art)=p.art.as_mut(){art.poll(ctx);}
                        let r=&p.score.record;
                        let entry=self.charts.iter().find(|c|c.chart_id==r.chart_id);
                        let can_play=self.available.contains(&r.chart_id)&&(0.5..=2.0).contains(&r.rate);
                        super::results::draw_recorded(root,&t,&p.score,entry,p.art.as_ref(),&p.history,can_play,super::scores::playable(r,&self.available),&mut self.history_nav,self.pages.nav())
                    }else{None}
                },_=>None,
            };
            if let Some(a)=action{self.score_action(a);}return;
        }
        self.rebuild();
        egui::Panel::bottom("library-footer").frame(egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(10))).show_inside(root,|ui|{ui.horizontal_wrapped(|ui|{ui.label(RichText::new(format!("{} songs · {} charts",self.rows.len(),self.charts.len())).color(t.muted).size(12.0));super::navigation::preferences::indicator(ui,self.pages.nav(),self.prefs.navigation);if !self.status.is_empty(){ui.small(&self.status);}});});
        if self.pages.current()==Page::Settings{
            self.settings(root,&t);
            return;
        }
        // Two native egui splitters; the center fills the remaining space.
        let w=root.available_rect_before_wrap().width();
        let widths=model::panel_widths(w,self.prefs.pack_panel_width,self.prefs.detail_panel_width);
        let pack_panel=egui::Panel::left("collections").resizable(true).show_separator_line(true)
            .default_size(widths.pack).size_range(widths.pack_min..=widths.pack_max)
            .frame(egui::Frame::NONE.fill(t.background).inner_margin(egui::Margin::same(16))).show_inside(root,|ui|{
            ui.set_min_width(ui.available_width());
            theme::section(ui,&t,"COLLECTION");ui.add_space(6.0);
            let selected_pack=ln::selected_pack(&self.packs,&self.prefs);
            for (row,(_,label)) in ln::SCOPES.into_iter().enumerate(){
                let response=ui.selectable_label(self.prefs.pack.is_empty()&&selected_pack==row,label);
                self.nav_ui.row(self.pages.nav(),ui,&t,&ln::pack_id(&self.packs,row).unwrap(),&response);
                if response.clicked(){self.choose_pack(row);}
            }
            ui.add_space(16.0);ui.separator();theme::section(ui,&t,"PACKS");
            let mut chosen=None;let mut scroll=egui::ScrollArea::vertical().id_salt("pack-scroll").auto_shrink([false,false]);
            let stride=32.0+ui.spacing().item_spacing.y;self.nav_ui.pack_viewport=(ui.available_height().max(0.0)/stride).floor().max(1.0) as usize;
            if self.nav_ui.reveal{if let Some(f)=self.pages.nav().active(){if f.group==ln::PACKS&&f.slot.row>=ln::SCOPES.len(){
                if let Some(target)=list_scroll_target(self.nav_ui.pack_scroll,f.slot.row-ln::SCOPES.len(),self.packs.len(),32.0,ui.spacing().item_spacing.y,ui.available_height().max(1.0)){scroll=scroll.vertical_scroll_offset(target);}
            }}}
            let output=scroll.show_rows(ui,32.0,self.packs.len(),|ui,range|{for i in range{
                let (root,pack)=&self.packs[i];let selected=self.prefs.pack==*pack&&self.prefs.root.as_ref()==Some(root);
                let response=ui.add_sized([ui.available_width(),32.0],egui::Button::new(pack).selected(selected).truncate()).on_hover_text(format!("{} / {}",root.display(),pack));
                self.nav_ui.row(self.pages.nav(),ui,&t,&ln::pack_id(&self.packs,i+ln::SCOPES.len()).unwrap(),&response);
                if response.clicked(){chosen=Some(i+ln::SCOPES.len());}
            }});self.nav_ui.pack_scroll=Some(output.state.offset.y);
            if let Some(row)=chosen{self.choose_pack(row);}
        });
        self.rebuild();
        self.preview.select(self.selected.map(|i|&self.charts[i]),self.prefs.preview);
        let detail_max=(root.available_rect_before_wrap().width()-widths.center_min).max(0.0);
        let detail_min=widths.detail_min.min(detail_max);
                self.offset_focus=false;
        let detail_panel=egui::Panel::right("chart-details").resizable(true).show_separator_line(true)
            .default_size(widths.detail.clamp(detail_min,detail_max)).size_range(detail_min..=detail_max)
            .frame(egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(18))).show_inside(root,|ui|{
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::vertical().id_salt("detail-scroll").auto_shrink([false,false]).show(ui,|ui|{
            let Some(i)=self.selected else{ui.heading("Select a song");ui.label("No matching charts.");return;};let c=&self.charts[i];
            // Artwork fills the available column width at its own aspect ratio.
            // No reserved box or placeholder when the song has no artwork.
            if let Some(tex)=&self.preview.texture{
                super::preview::show_artwork(ui,tex);
                ui.add_space(8.0);
            }
            ui.label(RichText::new(model::title(c)).size(23.0).strong());
            ui.label(RichText::new(&c.artist).color(t.muted));
            ui.small(&c.pack);
            ui.small(format!("Charter: {}",if c.credit.is_empty(){&c.description}else{&c.credit}));
            ui.add_space(8.0);
            let can_play=c.root_available&&c.music.as_ref().is_some_and(|p|p.is_file());
            self.nav_ui.start_row(ln::DETAILS);
            let play_size=Vec2::new(ui.available_width().max(1.0),42.0);
            button!(self,ui,&t,ln::DETAILS,A::Play,qw::primary_button(ui,&t,Icon::Play,"Play",can_play,play_size));
            let key=(c.chart_id.clone(),crate::scores::rate_key(f64::from(self.filter.rate)));
            if self.pb_key.as_ref()!=Some(&key){
                self.pb_label=match &self.scores{Some(db)=>match db.best(&key.0,f64::from(self.filter.rate)){Ok(Some(b))=>format!("Personal best · {} · {:.2}% · {} combo",b.grade,b.accuracy,b.combo),Ok(None)=>"Personal best —".into(),Err(e)=>{eprintln!("Personal best: {e}");"Personal best —".into()}},None=>"Personal best unavailable".into()};self.pb_replays=self.scores.as_ref().and_then(|db|db.top_five(&key.0,f64::from(self.filter.rate)).ok()).unwrap_or_default();self.pb_count=self.scores.as_ref().and_then(|db|db.chart_count(&key.0).ok()).unwrap_or(0);self.pb_key=Some(key);
            }
            ui.label(RichText::new(&self.pb_label).size(12.0).color(t.muted));
            self.nav_ui.start_row(ln::DETAILS);
            ui.horizontal_wrapped(|ui|{
                button!(self,ui,&t,ln::DETAILS,A::History,qw::action_button(ui,&t,Icon::History,&format!("View history ({})",self.pb_count),self.pb_count>0));
                button!(self,ui,&t,ln::DETAILS,A::Replay,qw::action_button(ui,&t,Icon::Play,"Replay PB",can_play&&!self.pb_replays.is_empty()));
            });
            if !c.root_available{ui.colored_label(t.warning,"Songs root unavailable");}
            if c.root_available&&!can_play{ui.colored_label(t.warning,"Song audio unavailable");}
            ui.add_space(10.0);
            // Responsive equal-width statistics. Chart extent follows playback rate;
            // BPM remains the original simfile BPM, as in R02.
            let bpm=match(c.bpm_min,c.bpm_max){
                (Some(a),Some(b)) if (a-b).abs()>0.01=>format!("{a:.0}–{b:.0}"),
                (Some(a),_)=>format!("{a:.0}"),_=>"—".into()};
            let stats=[
                ("MSD",model::rating(c,self.filter.rate).map(|x|format!("{x:.2}")).unwrap_or_else(||"—".into()),"Overall MinaCalc rating at selected rate"),
                ("NOTES",c.note_count.to_string(),"Compiled chart note count"),
                ("DURATION",model::duration_label(c.duration_us,self.filter.rate),"Chart extent at selected rate (last note or hold end; not audio file length)"),
                ("BPM",bpm,"Original simfile BPM or BPM range (1.0x)"),
            ];
            let available=ui.available_width().max(1.0);
            let gap=ui.spacing().item_spacing.x;
            let columns=model::stat_columns(available,gap);
            let cell=(available-gap*(columns-1) as f32)/columns as f32;
            for row in stats.chunks(columns){
                ui.horizontal(|ui|{for (label,value,help) in row{theme::metric(ui,&t,cell,label,value,help);}});
            }
            ui.add_space(4.0);ui.separator();
            theme::section(ui,&t,"DIFFICULTY");
            // Keep each chart identity (including multiple charts with the same difficulty).
            // h/l uses the same MSD-sorted order as these row-major tiles.
            let mut choose=None;
            if let Some(row)=self.rows.get(self.cursor){
                // Measure again at the difficulty section, leaving a device
                // pixel of slack and rounding widths down instead of overflowing
                // the scroll viewport at fractional split positions.
                let scale=ui.ctx().pixels_per_point();
                let available=(ui.available_width()-1.0/scale).max(1.0);
                let columns=model::detail_columns(available,gap,112.0,4);
                let cell=(((available-gap*(columns-1) as f32)/columns as f32)*scale).floor()/scale;
                let cell=cell.max(1.0/scale);
                for group in row.charts.chunks(columns){
                    self.nav_ui.start_row(ln::DETAILS);
                    ui.horizontal(|ui|{for &idx in group{
                        let c=&self.charts[idx];
                        let label=format!("{} / Lv. {}",c.difficulty,c.meter);
                        let rating=model::rating(c,self.filter.rate).map(|v|format!("{v:.2}")).unwrap_or_else(||"—".into());
                        let help=format!("{} / {}",c.description,c.credit);
                        let response=theme::difficulty_tile(ui,&t,cell,idx==i,&label,&rating,&help);
                        self.nav_ui.track(self.pages.nav(),ui,&t,ln::DETAILS,ln::chart_id(&c.chart_id),A::Chart(c.chart_id.clone()),TargetKind::Select,&response);
                        if response.clicked(){choose=Some(idx);}
                    }});
                }
            }
            if let Some(idx)=choose{self.select_chart(idx);ui.ctx().request_repaint();}
            // Use the new selection for secondary actions even during the click frame.
            // The header refreshes on repaint; launch is revalidated in run().
            let c=&self.charts[self.selected.unwrap_or(i)];
            let favorite=self.prefs.favorites.contains(&c.chart_id);
            ui.add_space(10.0);self.nav_ui.start_row(ln::DETAILS);ui.horizontal(|ui|{
                track!(self,ui,&t,ln::DETAILS,A::Cmod,TargetKind::Select,ui.selectable_value(&mut self.prefs.gameplay.xmod,false,"C-Mod"));
                track!(self,ui,&t,ln::DETAILS,A::Xmod,TargetKind::Select,ui.selectable_value(&mut self.prefs.gameplay.xmod,true,"X-Mod"));
            });let width=ui.available_width().max(40.0);
            self.nav_ui.start_row(ln::DETAILS);
            if self.prefs.gameplay.xmod{ui.label(format!("X-Mod {:.2}x",self.prefs.gameplay.x_multiplier));track!(self,ui,&t,ln::DETAILS,A::Speed,TargetKind::Slider,theme::slider(ui,&t,true,&mut self.prefs.gameplay.x_multiplier,0.25..=10.0,0.05,width));}
            else{ui.label(format!("C-Mod {:.0}",self.prefs.gameplay.speed));track!(self,ui,&t,ln::DETAILS,A::Speed,TargetKind::Slider,theme::slider(ui,&t,true,&mut self.prefs.gameplay.speed,150.0..=1200.0,10.0,width));}
            ui.add_space(6.0);
            let selected=self.selected.unwrap_or(i);
            if self.correction_key.as_ref().is_none_or(|(index,_)|*index!=selected){
                self.correction_key=Some((selected,quatrill_content::Simfile::open(&c.simfile).and_then(|f|f.song_offset_key(c.chart_index))));
            }
            self.nav_ui.start_row(ln::DETAILS);
            if let Some((_,Ok(key)))=&self.correction_key{
                let key=key.clone();let mut value=self.prefs.song_correction(&key);let previous=value;
                let editing=matches!(&self.nav_ui.edit,Some(Edit::Number{key:k,..}) if k==&key);
                let help="Source-audio ms; shared by charts with the same audio and timing.";
                let wide=ui.available_width()>=300.0;
                if !wide{ui.label("Song Offset").on_hover_text(help);}
                let mut mouse_edit=false;
                ui.push_id(&key,|ui|ui.horizontal_wrapped(|ui|{
                    if wide{ui.allocate_ui_with_layout(egui::vec2(120.0,0.0),egui::Layout::left_to_right(egui::Align::Center),|ui|{ui.label("Song Offset").on_hover_text(help);});}
                    let size=[100.0,ui.spacing().interact_size.y];
                    let response=if editing{
                        let Some(Edit::Number{draft,request,..})=&mut self.nav_ui.edit else{unreachable!()};
                        let response=ui.add_sized(size,egui::TextEdit::singleline(draft)).on_hover_text(help);
                        let requested=*request;if requested{response.request_focus();*request=false;}self.nav_ui.native_focus=Some(response.id);self.offset_focus=requested||response.has_focus();response
                    }else{
                        let response=ui.add_sized(size,egui::DragValue::new(&mut value).range(-500.0..=500.0).speed(0.1).fixed_decimals(1).suffix(" ms")).on_hover_text(help);
                        self.offset_focus=response.has_focus();if response.clicked()||self.offset_focus&&!response.dragged(){mouse_edit=true;self.nav_ui.release_focus=Some(response.id);}response
                    };
                    self.nav_ui.track(self.pages.nav(),ui,&t,ln::DETAILS,A::Offset.fixed(),A::Offset,TargetKind::Number,&response);
                    button!(self,ui,&t,ln::DETAILS,A::ResetOffset,qw::action_button(ui,&t,Icon::Retry,"Reset",true));
                }));
                if !editing&&value!=previous{self.prefs.set_song_correction(key,value);self.save();}
                if mouse_edit{self.begin_edit(EditKind::Number,A::Offset);self.pages.nav().hide();ui.ctx().request_repaint();}
            }else{ui.small("Song Offset unavailable");}
            self.nav_ui.start_row(ln::DETAILS);
            track!(self,ui,&t,ln::DETAILS,A::Autoplay,TargetKind::Toggle,ui.checkbox(&mut self.autoplay,"Autoplay (unranked)"));
            self.nav_ui.start_row(ln::DETAILS);
            ui.horizontal(|ui|{
                button!(self,ui,&t,ln::DETAILS,A::Favorite,qw::toggle_button(ui,&t,if favorite{Icon::StarFilled}else{Icon::Star},if favorite{"Remove from favorites"}else{"Add to favorites"},favorite,true));
                let preview=self.prefs.preview;
                let r=track!(self,ui,&t,ln::DETAILS,A::Preview,TargetKind::Toggle,qw::toggle_button(ui,&t,if preview{Icon::Volume}else{Icon::Muted},if preview{"Disable song preview"}else{"Enable song preview"},preview,true));
                if r.clicked(){self.nav_actions.push(A::Preview);}
            });
            if self.preview.status=="Loading preview"{ui.label(RichText::new(&self.preview.status).size(12.0).color(t.muted));}
        });});
        // Keep current widths in memory; existing preference saves on launch/exit
        // persist them without writing TOML on every drag frame.
        if w>=800.0 {
            self.prefs.pack_panel_width=Some(pack_panel.response.rect.width());
            self.prefs.detail_panel_width=Some(detail_panel.response.rect.width());
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(t.background).inner_margin(egui::Margin::same(18))).show_inside(root,|ui|{
            let search=model::SearchScope::of(&self.filter,&self.prefs);
            if let Some(scope)=search{
                ui.label(RichText::new("Search results").size(25.0));
                ui.label(RichText::new(format!("{} · Clear to browse {}",scope.label(),model::browse_label(&self.prefs))).size(12.0).color(t.muted));
            }else{ui.label(RichText::new(model::browse_label(&self.prefs)).size(25.0));}
            ui.add_space(12.0);let (header,_)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0),18.0),egui::Sense::hover());ui.separator();
            if self.rows.is_empty(){self.song_scroll_offset=None;song_header(ui,&t,header,song_columns(header));ui.add_space(30.0);ui.label(if search.is_some(){"No matching songs. Try another search or adjust the filters."}else{"No songs to display. Adjust the filters or add a Songs directory in Settings."});return;}
            let row_h=SONG_ROW_HEIGHT;self.nav_ui.song_viewport=(ui.available_height().max(0.0)/(row_h+ui.spacing().item_spacing.y)).floor().max(1.0) as usize;
            // Explicitly match the geometry used by song_scroll_target. Vertical
            // scrolling has no horizontal scrollbar to subtract from the height.
            let mut scroll=egui::ScrollArea::vertical().id_salt("songs").auto_shrink([false,false])
                .content_margin(egui::Margin::ZERO).min_scrolled_height(SONG_MIN_VIEWPORT);
            if self.scroll_to || self.song_scroll_offset.is_none(){
                if let Some(target)=song_scroll_target(self.song_scroll_offset,self.cursor,self.rows.len(),ui.spacing().item_spacing.y,ui.available_height()){
                    scroll=scroll.vertical_scroll_offset(target);
                }
                self.scroll_to=false;
            }
            let mut clicked=None;let mut play=false;let mut columns=None;
            let output=scroll.show_rows(ui,row_h,self.rows.len(),|ui,range|{for r in range{let row=&self.rows[r];let c=&self.charts[row.charts[0]];let selected=r==self.cursor;let (rect,response)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0),row_h),egui::Sense::click());let p=ui.painter_at(rect);p.rect_filled(rect,0,if selected{t.selected}else if response.hovered(){t.hover}else{t.background});if selected{p.rect_filled(egui::Rect::from_min_size(rect.min,Vec2::new(3.0,rect.height())),0,t.focus);}let (left,right)=song_columns(rect);columns.get_or_insert((left,right));
                let clip=egui::Rect::from_min_max(egui::pos2(left,rect.top()),egui::pos2((right-70.0).max(left),rect.bottom()));let text=p.with_clip_rect(clip);
                let (title_y,artist_y)=if search.is_some(){(4.0,25.0)}else{(11.0,33.0)};
                text.text(egui::pos2(left,rect.top()+title_y),egui::Align2::LEFT_TOP,model::title(c),egui::FontId::proportional(16.0),t.text);text.text(egui::pos2(left,rect.top()+artist_y),egui::Align2::LEFT_TOP,&c.artist,egui::FontId::proportional(12.0),t.muted);
                // Keep the existing row height/stride for keyboard reveal and half-page motion.
                // A separate Pack line cannot be pushed offscreen by a long artist name.
                let response=if search.is_some(){
                    text.text(egui::pos2(left,rect.top()+40.0),egui::Align2::LEFT_TOP,&c.pack,egui::FontId::proportional(11.0),t.muted);
                    response.on_hover_text(format!("{}\n{}\n{} / {}",model::title(c),c.artist,c.root.display(),c.pack))
                }else{response};
                p.text(egui::pos2(right,rect.top()+11.0),egui::Align2::RIGHT_TOP,model::rating(c,self.filter.rate).map(|v|format!("{v:.2}")).unwrap_or_else(||"—".into()),egui::FontId::proportional(16.0),t.text);p.text(egui::pos2(right,rect.top()+34.0),egui::Align2::RIGHT_TOP,format!("{} charts",row.charts.len()),egui::FontId::proportional(11.0),t.muted);p.line_segment([rect.left_bottom(),rect.right_bottom()],egui::Stroke::new(1.0_f32,t.border));
                self.nav_ui.row(self.pages.nav(),ui,&t,&ln::song_id(row),&response);
                if response.clicked(){clicked=Some(r);}if response.double_clicked(){clicked=Some(r);play=true;}
            }});
            self.song_scroll_offset=Some(output.state.offset.y);
            // Draw after show_rows so the header uses the actual row anchors,
            // including any scrollbar reservation made during this frame.
            song_header(ui,&t,header,columns.unwrap_or_else(||song_columns(output.inner_rect)));
            if let Some(r)=clicked{if r!=self.cursor{self.select_row(r,false);}self.search_focus=false;}if play{self.nav_actions.push(A::Play);}
        });
        self.rebuild();
        // Resolve mouse focus and queued actions against the completed registry.
        if let Some(id)=self.nav_ui.mouse.take(){
            if self.nav_ui.edit.is_some()&&!matches!(self.nav_ui.edit,Some(Edit::Search))&&self.pages.nav().active().is_some_and(|f|f.item!=id){let commit=!matches!(self.nav_ui.edit,Some(Edit::Sort{..}));self.finish_edit(commit,false);}
            self.with_nav(|f,r|{f.mouse_focus(r,&id);});
        }
        if matches!(self.nav_ui.edit,Some(Edit::Number{..}))&&!self.offset_focus{self.finish_edit(true,false);}
        let initial=self.pages.nav().active().is_none();
        self.with_nav(|f,r|{f.reconcile(r);if initial{f.show();}});
        if self.pages.nav().active().is_some_and(|f|f.group==ln::SONGS&&f.slot.row!=self.cursor){self.follow_focus();ctx.request_repaint();}
        self.nav_ui.reveal=false;
        let actions=std::mem::take(&mut self.nav_actions);if !actions.is_empty(){ctx.request_repaint();}for a in actions{if self.pages.current()!=Page::Library||self.launch{break;}self.dispatch(a,false);}
        if initial||self.nav_ui.edit.as_ref().is_some_and(|e|matches!(e,Edit::Search)&&self.search_request||matches!(e,Edit::Number{request:true,..}))||self.nav_ui.reveal{ctx.request_repaint();}
    }
    fn launch_song_correction(&mut self,c:&ChartEntry,replay_id:Option<i64>)->f64{
        if replay_id.is_some()||self.prefs.song_offsets.is_empty(){return 0.0;}
        match quatrill_content::Simfile::open(&c.simfile).and_then(|f|f.song_offset_key(c.chart_index)){
            Ok(key)=>self.prefs.song_correction(&key),
            Err(e)=>{eprintln!("Song offset unavailable: {e}");0.0}
        }
    }
    /// Returns a validated locator. The session uses the same window and existing gameplay renderer.
    pub fn run(&mut self,g:&mut EguiCanvas,events:&mut sdl3::EventPump,vsync_override:Option<bool>,fps_override:Option<u32>)->Option<Launch>{
        let mut visual_paced=false;let mut visual_pacer=crate::pacing::Pacer::default();
        let mut text=false;let mut focused=true;let mut pending:Option<Event>=None;let mut queued=VecDeque::new();
        let (ww,wh)=g.painter.canvas.window().size();
        eprintln!("Quatrill UI: window={ww}x{wh}, renderer output={:?}",g.painter.canvas.output_size());
        let mut dpi_logged=false;self.quit=false;self.launch=false;self.replay_id=None;self.history_launch=None;self.theme_dirty=true;
        self.rating_worker.request();
        loop{let start=Instant::now();self.poll_refresh();if self.rating_worker.poll(&self.db,self.scores.is_some()&&self.refresh.is_none()&&self.pages.current()!=Page::Calibration){self.profile_page.invalidate_ratings();}for stage in self.rating_worker.take_notifications(){self.toasts.push(stage.message());}self.rebuild();
            queued.extend(pending.take());queued.extend(events.poll_iter());
            while let Some(e)=queued.pop_front(){
                if self.pages.current()==Page::Calibration&&self.calibration.event(&e){continue;}
                let library=self.pages.current()==Page::Library;
                // Commit egui focus/text changes before routing the next interactive
                // event. Keep mouse motion and noninteractive events batched.
                let history=matches!(self.pages.current(),Page::Scores|Page::ChartHistory|Page::RecordedResults);
                let settings=self.pages.current()==Page::Settings;let calibration=self.pages.current()==Page::Calibration;let profile=self.pages.current()==Page::Profile;
                let boundary=(library||history||settings||calibration||profile)&&matches!(&e,Event::KeyDown{..}|Event::MouseButtonDown{..}|Event::MouseButtonUp{..}|Event::TextInput{..}|Event::TextEditing{..});
                let mut consumed=false;
                match &e{
                    Event::Quit{..}|Event::Window{win_event:WindowEvent::CloseRequested,..}=>self.quit=true,
                    Event::Window{win_event:WindowEvent::FocusLost|WindowEvent::Minimized,..}=>{
                        focused=false;self.nav_router.reset();self.nav_ui.ime_active=false;self.nav_ui.suppress_text=None;
                        if library{self.finish_edit(false,true);self.nav_actions.clear();}
                        else if history{self.history_nav.commands.clear();if self.score_page.search_focus{self.score_page.search_finish=Some(false);}}
                        else if settings{self.settings_nav.cancel_input(self.pages.nav());}
                        else if calibration{self.calibration.cancel_navigation_input();}
                        else if profile{self.profile_page.cancel();}
                        self.help=false;
                    },
                    Event::Window{win_event:WindowEvent::FocusGained,..}=>{focused=true;},
                    Event::KeyDown{..}|Event::TextInput{..}|Event::TextEditing{..} if !focused=>{consumed=true;},
                    Event::MouseButtonDown{..}=>{self.nav_router.reset();self.nav_ui.suppress_text=None;},
                    Event::KeyDown{scancode:Some(k),repeat,keymod,..}=>{
                        self.nav_ui.suppress_text=None;
                        consumed=self.key(*k,*keymod,*repeat);
                        if consumed&&(library||history||settings||calibration||profile){let s=nav_sdl::stroke(*k,*keymod,*repeat);if let super::navigation::keymap::Key::Char(c)=s.key{if !s.mods.ctrl&&!s.mods.alt&&!s.mods.super_key{self.nav_ui.suppress_text=Some(if s.mods.shift&&c=='/'{"?".into()}else if s.mods.shift{c.to_ascii_uppercase().to_string()}else{c.to_string()});}}}
                    },
                    Event::TextEditing{text:composition,..} if library||history||settings||calibration||profile=>{self.nav_ui.ime_active=!composition.is_empty();consumed=!text;},
                    Event::TextInput{text:input,..} if library||history||settings||calibration||profile=>{self.nav_ui.ime_active=false;let suppressed=self.nav_ui.suppress_text.take().as_deref()==Some(input.as_str());consumed=!text||suppressed;},
                    _=>{}
                }
                if !consumed{let _=g.on_event(&e);}
                if boundary||self.quit{break;}
            }
            if self.quit{break;}if self.pages.current()==Page::Calibration{self.calibration.tick();}self.preview.select(if self.pages.current()!=Page::Library{None}else{self.selected.map(|i|&self.charts[i])},self.prefs.preview);self.preview.tick();
            g.run(|ctx|{if !dpi_logged{eprintln!("Quatrill UI: egui pixels_per_point={}",ctx.pixels_per_point());dpi_logged=true;}let profile=self.pages.current()==Page::Profile;self.profile_page.avatar_feedback(ctx,&mut self.toasts,profile);self.draw(ctx);super::navigation::preferences::help(ctx,&mut self.help,self.prefs.navigation);let profile=self.pages.current()==Page::Profile;self.profile_page.avatar_feedback(ctx,&mut self.toasts,profile);self.calibration.feedback(&mut self.toasts);if !self.calibration.running(){let t=self.theme().clone();self.toasts.draw(ctx,&t);}});
            let want_text=focused&&match self.pages.current(){Page::Library=>self.search_focus||self.offset_focus,Page::Scores=>self.score_page.search_focus,Page::Settings=>self.settings_nav.wants_text(),Page::ChartHistory|Page::RecordedResults|Page::Calibration|Page::Profile=>false};if text!=want_text{unsafe{if want_text{sdl3::sys::keyboard::SDL_StartTextInput(g.painter.canvas.window().raw());}else{sdl3::sys::keyboard::SDL_StopTextInput(g.painter.canvas.window().raw());}}text=want_text;}
            // The visual test shares the gameplay frame pacing, not the idle
            // Library's 30 Hz polling. Restore Library VSync on every exit.
            let visual=self.pages.current()==Page::Calibration&&self.calibration.visual_running();
            if visual!=visual_paced {
                visual_pacer.reset();
                let vsync=vsync_override.unwrap_or(if visual{self.prefs.gameplay.vsync}else{true});
                match crate::set_vsync(g,vsync){
                    Ok(())=>visual_paced=visual,
                    Err(e) if visual=>{
                        self.calibration.fail(format!("Cannot use gameplay VSync for visual calibration: {e}"));
                        let _=crate::set_vsync(g,vsync_override.unwrap_or(true));
                        visual_paced=false;
                    },
                    Err(e)=>{eprintln!("Restore Library VSync: {e}");visual_paced=false;},
                }
            }
            if visual_paced {
                g.clear([23,29,40,255]);
                self.calibration.paint_visual(g);
            }else{let bg=self.theme().background;g.clear([bg.r(),bg.g(),bg.b(),255]);}
            g.paint();g.present();
            if let Some((id,rate,replay_id))=self.history_launch.take(){
                if let Some(c)=self.charts.iter().find(|c|c.chart_id==id&&Self::can_play(c)).cloned(){
                    let artwork=self.preview.result_art(&c);self.preview.stop();
                    unsafe{sdl3::sys::keyboard::SDL_StopTextInput(g.painter.canvas.window().raw());}
                    let song_offset_ms=self.launch_song_correction(&c,replay_id);
                    self.rating_worker.stop();return Some(Launch{navigation:self.prefs.navigation,chart:c,rate,song_offset_ms,options:self.prefs.gameplay.clone(),autoplay:false,artwork,replay_id});
                }else{self.toasts.warning("Chart or song audio unavailable.");}
            }
            if self.launch&&self.pages.current()==Page::Library{self.launch=false;let replay_id=self.replay_id.take();if let Some(i)=self.selected{let c=self.charts[i].clone();if !c.root_available||!c.music.as_ref().is_some_and(|p|p.is_file()){self.toasts.push("Song audio unavailable.");}else{let artwork=self.preview.result_art(&c);self.preview.stop();self.prefs.selected=Some(c.chart_id.clone());self.save();unsafe{sdl3::sys::keyboard::SDL_StopTextInput(g.painter.canvas.window().raw());}let song_offset_ms=self.launch_song_correction(&c,replay_id);self.rating_worker.stop();return Some(Launch{navigation:self.prefs.navigation,chart:c,rate:f64::from(self.filter.rate),song_offset_ms,options:self.prefs.gameplay.clone(),autoplay:self.autoplay,artwork,replay_id});}}}
            if visual_paced {
                visual_pacer.wait(start,fps_override.unwrap_or(if vsync_override==Some(true){0}else{self.prefs.gameplay.fps_limit}));
                continue;
            }
            // Event-driven wakeup, with bounded polling for worker results and audio.
            let poll=if self.calibration.running()||self.refresh.is_some()||self.preview.active(){Duration::from_millis(33)}else{Duration::from_millis(250)};
            let wait=g.repaint_delay().min(poll).max(Duration::from_millis(16)).saturating_sub(start.elapsed());
            if queued.is_empty()&&!wait.is_zero(){pending=events.wait_event_timeout(wait.max(Duration::from_millis(1)));}
        }
        if visual_paced{let _=crate::set_vsync(g,vsync_override.unwrap_or(true));}
        self.rating_worker.stop();self.calibration.reset();self.preview.stop();if let Some(i)=self.selected{self.prefs.selected=Some(self.charts[i].chart_id.clone());}self.save();unsafe{sdl3::sys::keyboard::SDL_StopTextInput(g.painter.canvas.window().raw());}None
    }
}

#[cfg(test)]
mod song_scroll_tests {
    use super::{song_scroll_target,list_scroll_target};
    #[test]fn pack_list_reveals_offscreen_rows(){assert_eq!(list_scroll_target(Some(0.0),50,100,32.0,8.0,200.0),Some(1832.0));assert_eq!(list_scroll_target(Some(3792.0),99,100,32.0,8.0,200.0),None);}
    const GAP:f32=8.0;
    const VIEW:f32=500.0;
    const COUNT:usize=100;
    const END:f32=COUNT as f32*66.0-GAP-VIEW;

    #[test]
    fn bottom_navigation_keeps_viewport_still(){
        for row in (93..100).rev(){
            assert_eq!(song_scroll_target(Some(END),row,COUNT,GAP,VIEW),None);
        }
    }
    #[test]
    fn moves_only_enough_to_reveal_selection(){
        assert_eq!(song_scroll_target(Some(END),92,COUNT,GAP,VIEW),Some(92.0*66.0));
        assert_eq!(song_scroll_target(Some(0.0),0,COUNT,GAP,VIEW),None);
        assert_eq!(song_scroll_target(Some(0.0),6,COUNT,GAP,VIEW),None);
        assert_eq!(song_scroll_target(Some(0.0),7,COUNT,GAP,VIEW),Some(20.0));
        assert_eq!(song_scroll_target(Some(1000.0),15,COUNT,GAP,VIEW),Some(990.0));
    }
    #[test]
    fn clamps_end_and_shortened_filter_results(){
        assert_eq!(song_scroll_target(Some(0.0),99,COUNT,GAP,VIEW),Some(END));
        assert_eq!(song_scroll_target(Some(END),1,2,GAP,VIEW),Some(0.0));
        assert_eq!(song_scroll_target(None,0,2,GAP,VIEW),Some(0.0));
        assert_eq!(song_scroll_target(None,99,COUNT,GAP,VIEW),Some(END));
    }
    #[test]
    fn fractional_viewport_and_resize(){
        let view=500.25;
        let end=COUNT as f32*66.0-GAP-view;
        assert_eq!(song_scroll_target(Some(end),99,COUNT,GAP,view),None);
        assert_eq!(song_scroll_target(Some(end),99,COUNT,GAP,view+100.0),Some(end-100.0));
        assert_eq!(song_scroll_target(Some(end),99,COUNT,GAP,view-100.0),Some(end+100.0));
    }
}
