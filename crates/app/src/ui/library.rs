//! P2-R02 Library screen. A committed SQLite snapshot drives the UI; never calculate MSD per frame.
use super::{model::{self,Filter,Preferences,SongRow,Sort},theme::{self,Theme},preview::Preview,navigation::{Page,PageStack}};
use egui_sdl3::{egui::{self,RichText,Vec2},sdl3};
use crate::ui_canvas::EguiCanvas;
use quatrill_content::library::{self,ChartEntry,Library,ScanEvent};
use std::{collections::HashSet,path::PathBuf,sync::mpsc::{Receiver,TryRecvError},time::{Duration,Instant}};
use sdl3::{event::{Event,WindowEvent},keyboard::{Scancode,Mod}};

// Shared column inset for the fixed header and virtualized song rows.
const SONG_COLUMN_INSET:f32=12.0;
const SONG_ROW_HEIGHT:f32=58.0;
const SONG_MIN_VIEWPORT:f32=64.0;

/// Keep a fully visible selection stationary; otherwise reveal the nearest edge.
/// Match egui 0.34.3 show_rows: row spacing is included except after the last row.
/// Clamp BEFORE show_rows paints, not just when ScrollArea commits its state.
fn song_scroll_target(previous:Option<f32>,cursor:usize,count:usize,spacing:f32,viewport:f32)->Option<f32>{
    let viewport=viewport.max(SONG_MIN_VIEWPORT);
    let stride=SONG_ROW_HEIGHT+spacing;
    let content=(count as f32*stride-spacing).max(0.0);
    let max_offset=(content-viewport).max(0.0);
    let raw=previous.unwrap_or(0.0);
    let offset=raw.clamp(0.0,max_offset);
    let mut target=offset;
    if count>0 {
        let top=cursor.min(count-1) as f32*stride;
        let bottom=top+SONG_ROW_HEIGHT;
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

pub struct Launch {pub chart:ChartEntry,pub rate:f64,pub song_offset_ms:f64,pub options:super::gameplay::Options,pub autoplay:bool,pub artwork:super::preview::ResultArt,pub replay_id:Option<i64>}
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
    refresh:Option<Receiver<ScanEvent>>,status:String,notice:String,preview:Preview,
    fonts_installed:bool,pages:PageStack,calibration:super::calibration::Screen,score_page:super::scores::Screen,history_pages:Vec<super::chart_history::Screen>,recorded_pages:Vec<RecordedPage>,available:HashSet<String>,history_launch:Option<(String,f64,Option<i64>)>,key_draft:[String;4],autoplay:bool,launch:bool,quit:bool,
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
        let mut s=Self{scores,pb_key:None,pb_label:String::new(),pb_count:0,pb_replays:Vec::new(),replay_id:None,db,pref_path,prefs,roots:vec![],root_input:String::new(),charts:vec![],hay:vec![],rows:vec![],packs:vec![],filter:Filter::default(),selected:None,cursor:0,scroll_to:true,song_scroll_offset:None,correction_key:None,offset_focus:false,search_focus:false,search_request:false,dirty:true,themes,theme_idx,theme_dirty:true,theme_dir,refresh:None,status:String::new(),notice:[notice,score_notice,errors.join("; ")].into_iter().filter(|x|!x.is_empty()).collect::<Vec<_>>().join("; "),preview:Preview::new(media_db),fonts_installed:false,pages:PageStack::default(),calibration:super::calibration::Screen::default(),score_page:super::scores::Screen::default(),history_pages:vec![],recorded_pages:vec![],available:HashSet::new(),history_launch:None,key_draft,autoplay:false,launch:false,quit:false};
        if s.db.exists(){if let Err(e)=s.reload(){s.notice=e;}}
        if !explicit.is_empty(){s.roots=explicit;}else if let Some(roots)=s.prefs.songs_dirs.clone(){s.roots=roots;}else if s.roots.is_empty(){if let Some(h)=std::env::var_os("HOME").map(PathBuf::from){s.roots=[h.join(".local/share/etterna/Songs"),h.join("Games/etterna/Songs")].into_iter().filter(|p|p.is_dir()).collect();}}
        s.refresh_recent();
        if !s.roots.is_empty(){s.start_refresh();}else{s.pages.push(Page::Settings);s.status="Add a Songs directory to begin".into();}
        Ok(s)
    }
    pub fn theme(&self)->&Theme{&self.themes[self.theme_idx]}
    pub fn resume(&mut self){self.correction_key=None;self.offset_focus=false;self.score_page.invalidate();for p in &mut self.history_pages{p.reload(self.scores.as_ref());}if let Some(db)=&self.scores{for p in &mut self.recorded_pages{let r=&p.score.record;p.history=db.top_five_version(&r.chart_id,r.rate,&r.engine_version);}}self.pb_key=None;self.refresh_recent();self.theme_dirty=true;self.search_focus=false;self.search_request=false;self.preview.stop();}
    pub fn error(&mut self,e:String){self.notice=e;}
    fn refresh_recent(&mut self){if let Some(db)=&self.scores{match db.recent(){Ok(ids)=>{self.prefs.recent=ids;self.dirty=true;},Err(e)=>self.notice=format!("Recent scores: {e}")}}}
    fn save(&mut self){if let Err(e)=self.prefs.save(&self.pref_path){self.notice=format!("Save preferences: {e}");}}
    fn reload(&mut self)->Result<(),String>{let db=Library::open_reader(&self.db)?;self.roots=db.roots()?;self.charts=db.charts()?;self.available=self.charts.iter().filter(|c|Self::can_play(c)).map(|c|c.chart_id.clone()).collect();self.hay=model::haystacks(&self.charts);self.packs=self.charts.iter().map(|c|(c.root.clone(),c.pack.clone())).collect::<std::collections::BTreeSet<_>>().into_iter().collect();self.selected=None;self.correction_key=None;self.offset_focus=false;self.dirty=true;Ok(())}
    fn start_refresh(&mut self){if self.refresh.is_some(){return;}if self.roots.is_empty(){self.notice="At least one Songs directory is required".into();return;}match library::refresh_background(self.db.clone(),self.roots.clone()){Ok(rx)=>{self.prefs.songs_dirs=Some(self.roots.clone());self.save();self.refresh=Some(rx);self.status="Scanning library…".into();},Err(e)=>self.notice=e}}
    fn poll_refresh(&mut self){let mut finished=false;let mut reload=false;if let Some(rx)=&self.refresh{loop{match rx.try_recv(){
        Ok(ScanEvent::RootStarted(p))=>self.status=format!("Scanning {}",p.display()),
        Ok(ScanEvent::File{done,total,..})=>self.status=format!("Scanning {done}/{total} files"),
        Ok(ScanEvent::RootFailed{path,message})=>self.notice=format!("{}: {message}",path.display()),
        Ok(ScanEvent::Finished(r))=>{finished=true;match r{Ok(r)=>{reload=true;self.status=format!("Scan: {} files · {} compiled · {} reused · {} diagnostics",r.files_seen,r.charts_compiled,r.files_reused,r.diagnostics_new);},Err(e)=>self.notice=e}break;},
        Err(TryRecvError::Disconnected)=>{finished=true;self.notice="Scan worker disconnected".into();break;},Err(TryRecvError::Empty)=>break,
    }}}if finished{self.refresh=None;}if reload{self.preview.stop();if let Err(e)=self.reload(){self.notice=e;}}}
    fn rebuild(&mut self){if !self.dirty{return;}self.dirty=false;let old=self.selected;let old_id=self.prefs.selected.clone();self.rows=model::query(&self.charts,&self.hay,&self.filter,&self.prefs);
        let found=self.rows.iter().enumerate().find_map(|(r,row)|row.charts.iter().copied().find(|i|Some(*i)==old).map(|i|(r,i))).or_else(||self.rows.iter().enumerate().find_map(|(r,row)|row.charts.iter().copied().find(|i|old_id.as_ref()==Some(&self.charts[*i].chart_id)).map(|i|(r,i))));
        let (cursor,selected)=found.map(|(r,i)|(r,Some(i))).unwrap_or_else(||(0,self.rows.first().and_then(|r|r.charts.first().copied())));self.cursor=cursor;self.selected=selected;self.scroll_to=true;
    }
    fn select_chart(&mut self,i:usize){self.selected=Some(i);self.prefs.selected=Some(self.charts[i].chart_id.clone());}
    fn select_row(&mut self,r:usize,scroll:bool){if let Some(row)=self.rows.get(r){let i=row.charts[0];self.cursor=r;self.select_chart(i);self.scroll_to=scroll;}}
    fn move_row(&mut self,delta:isize){if !self.rows.is_empty(){let r=self.cursor.saturating_add_signed(delta).min(self.rows.len()-1);if r!=self.cursor{self.select_row(r,true);}}}
    fn move_chart(&mut self,delta:isize){if let Some(row)=self.rows.get(self.cursor){let pos=row.charts.iter().position(|i|Some(*i)==self.selected).unwrap_or(0);let i=row.charts[pos.saturating_add_signed(delta).min(row.charts.len()-1)];self.select_chart(i);}}
    fn scope(&mut self,scope:&str,pack:String,root:Option<PathBuf>){self.prefs.scope=scope.into();self.prefs.pack=pack;self.prefs.root=root;if scope=="recent"{self.filter.sort=Sort::Recent;}else if self.filter.sort==Sort::Recent{self.filter.sort=Sort::Relevance;}self.dirty=true;self.save();}
    fn favorite(&mut self){if let Some(i)=self.selected{let id=self.charts[i].chart_id.clone();if !self.prefs.favorites.remove(&id){self.prefs.favorites.insert(id);}self.dirty=true;self.save();}}
    fn random(&mut self){if !self.rows.is_empty(){let r=(crate::ticks_ns() as usize)%self.rows.len();self.select_row(r,true);}}
    fn open_page(&mut self,page:Page){
        self.pages.push(page);self.offset_focus=false;self.launch=false;self.replay_id=None;self.history_launch=None;self.search_focus=false;self.search_request=false;
        self.score_page.search_focus=false;self.preview.stop();
        if page==Page::Scores{self.score_page.invalidate();}
        if page==Page::Calibration{self.calibration.reset();}
    }
    fn back_page(&mut self){
        let page=self.pages.current();
        if self.pages.pop(){
            match page{Page::ChartHistory=>{self.history_pages.pop();},Page::RecordedResults=>{self.recorded_pages.pop();},Page::Calibration=>self.calibration.reset(),_=>{}}
            self.search_focus=false;self.search_request=false;self.score_page.search_focus=false;self.preview.stop();
        }
    }
    fn can_play(c:&ChartEntry)->bool{c.root_available&&c.simfile.is_file()&&c.music.as_ref().is_some_and(|p|p.is_file())}
    fn open_history(&mut self,id:String,rate:f64){
        if self.pages.current()==Page::ChartHistory{return;}
        let art=self.charts.iter().find(|c|c.chart_id==id&&c.root_available).map(|c|self.preview.result_art(c));
        let page=super::chart_history::Screen::new(id,rate,self.scores.as_ref(),art);
        self.history_pages.push(page);self.open_page(Page::ChartHistory);
    }
    fn open_recorded(&mut self,id:i64){
        if self.pages.current()==Page::RecordedResults{return;}
        let result=self.scores.as_ref().ok_or_else(||"Score database unavailable".to_string()).and_then(|db|db.recorded(id));
        match result{
            Ok(score)=>{
                let r=&score.record;
                let history=self.scores.as_ref().expect("record loaded").top_five_version(&r.chart_id,r.rate,&r.engine_version);
                let art=self.charts.iter().find(|c|c.chart_id==r.chart_id&&c.root_available).map(|c|self.preview.result_art(c));
                self.recorded_pages.push(RecordedPage{score,history,art});self.open_page(Page::RecordedResults);
            },Err(e)=>self.notice=e,
        }
    }
    // Session has released audio/video; represent the live saved result as its
    // historical equivalent on the stack before opening full history.
    pub fn completed_history(&mut self,id:i64){
        let result=self.scores.as_ref().ok_or_else(||"Score database unavailable".to_string()).and_then(|db|db.recorded(id));
        match result{Ok(s)=>{
            if self.pages.current()!=Page::RecordedResults&&self.pages.current()!=Page::ChartHistory{self.open_recorded(id);}
            if self.pages.current()!=Page::ChartHistory{self.open_history(s.record.chart_id,s.record.rate);}
            else if let Some(page)=self.history_pages.last_mut(){page.reload(self.scores.as_ref());}
        },Err(e)=>self.notice=e}
    }
    fn score_action(&mut self,action:super::scores::Action){
        use super::scores::Action;
        match action{
            Action::Chart(id,rate)=>self.open_history(id,rate),
            Action::Details(id)=>self.open_recorded(id),
            Action::Replay(id,chart,rate)=>{self.history_launch=Some((chart,rate,Some(id)));},
            Action::Play(chart,rate)=>{self.history_launch=Some((chart,rate,None));},
            Action::GoToSong(chart,rate)=>{
                if let Some(i)=self.charts.iter().position(|c|c.chart_id==chart){
                    self.pages.reset();self.history_pages.clear();self.recorded_pages.clear();
                    self.filter=Filter{rate:(rate as f32).clamp(0.7,2.0),..Filter::default()};self.scope("all",String::new(),None);self.select_chart(i);self.rebuild();self.save();
                }else{self.notice="Chart is no longer in the Library".into();}
            },
        }
    }
    fn key(&mut self,k:Scancode)->bool{
        if self.pages.current()==Page::Calibration{if k==Scancode::Escape{self.back_page();return true;}return false;}
        if matches!(self.pages.current(),Page::Scores|Page::ChartHistory|Page::RecordedResults){
            if k==Scancode::Escape&&(self.pages.current()!=Page::Scores||!self.score_page.search_focus){self.back_page();return true;}
            return false;
        }
        if self.pages.current()!=Page::Library||self.search_focus||self.offset_focus{return false;}match k{
        Scancode::J|Scancode::Down=>self.move_row(1),Scancode::K|Scancode::Up=>self.move_row(-1),Scancode::H|Scancode::Left=>self.move_chart(-1),Scancode::L|Scancode::Right=>self.move_chart(1),Scancode::PageDown=>self.move_row(10),Scancode::PageUp=>self.move_row(-10),Scancode::Home=>self.select_row(0,true),Scancode::End=>self.select_row(self.rows.len().saturating_sub(1),true),Scancode::Return=>self.launch=true,Scancode::Slash=>{self.search_request=true;self.search_focus=true;},_=>return false}true}
    fn top(&mut self,root:&mut egui::Ui,t:&Theme){
        egui::Panel::top("library-top").frame(egui::Frame::NONE.fill(t.background).inner_margin(egui::Margin::same(20))).show_inside(root,|ui|{
            ui.horizontal(|ui|{ui.label(RichText::new("quatrill.").size(30.0).strong());ui.add_space(16.0);ui.label(RichText::new("FOUR KEYS. ONE FLOW.").size(11.0).color(t.muted));ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                match self.pages.current(){
                    Page::Library=>{
                        if ui.button("Settings").clicked(){self.open_page(Page::Settings);}
                        if ui.button("Scores").clicked(){self.open_page(Page::Scores);}
                        if ui.add_enabled(self.refresh.is_none(),egui::Button::new("Refresh")).clicked(){self.start_refresh();}
                    },
                    Page::Scores=>{
                        if ui.button("Settings").clicked(){self.open_page(Page::Settings);}
                        if ui.button("Back to library").clicked(){self.back_page();}
                    },
                    Page::Settings|Page::Calibration|Page::ChartHistory|Page::RecordedResults=>{if ui.button("Back").clicked(){self.back_page();}},
                }
            });});
            if self.pages.current()==Page::Library {ui.add_space(8.0);ui.horizontal_wrapped(|ui|{
                let edit=ui.add_sized([ui.available_width().mul_add(0.54,0.0).max(130.0),36.0],egui::TextEdit::singleline(&mut self.filter.text).hint_text("Search songs, artists, packs, charters  /"));
                if self.search_request{edit.request_focus();self.search_request=false;}
                if edit.changed(){self.dirty=true;}
                if (edit.has_focus()||edit.lost_focus()) && ui.input(|i|i.key_pressed(egui::Key::Escape)){edit.surrender_focus();self.search_focus=false;}
                else if (edit.has_focus()||edit.lost_focus()) && ui.input(|i|i.key_pressed(egui::Key::Enter)){edit.surrender_focus();self.search_focus=false;}
                else{self.search_focus=edit.has_focus();}
                if ui.button("Clear").clicked(){self.filter.text.clear();self.dirty=true;self.search_focus=false;edit.surrender_focus();}
                let old=self.filter.clone();egui::ComboBox::from_id_salt("sort").selected_text(format!("{:?}",self.filter.sort)).show_ui(ui,|ui|{for s in [Sort::Relevance,Sort::Title,Sort::Msd,Sort::Recent]{ui.selectable_value(&mut self.filter.sort,s,format!("{s:?}"));}});
                if self.filter!=old{if self.filter.min>self.filter.max{if self.filter.min!=old.min{self.filter.max=self.filter.min;}else{self.filter.min=self.filter.max;}}self.dirty=true;}
            });
            let old=self.filter.clone();ui.horizontal_wrapped(|ui|{ui.checkbox(&mut self.filter.limit,"MSD range");theme::slider(ui,t,self.filter.limit,&mut self.filter.min,0.0..=50.0,0.5,100.0);ui.small(format!("{:.1}",self.filter.min));ui.label("–");theme::slider(ui,t,self.filter.limit,&mut self.filter.max,0.0..=50.0,0.5,100.0);ui.small(format!("{:.1}",self.filter.max));ui.label("Rate");theme::slider(ui,t,true,&mut self.filter.rate,0.7..=2.0,0.1,100.0);ui.small(format!("{:.1}x",self.filter.rate));if ui.button("Random").clicked(){self.random();}});if self.filter!=old{if self.filter.min>self.filter.max{if self.filter.min!=old.min{self.filter.max=self.filter.min;}else{self.filter.min=self.filter.max;}}self.dirty=true;}
            }
        });
    }
    fn settings(&mut self,root:&mut egui::Ui,t:&Theme){egui::CentralPanel::default().frame(egui::Frame::NONE.fill(t.background).inner_margin(egui::Margin::same(28))).show_inside(root,|ui|{egui::ScrollArea::vertical().show(ui,|ui|{
        ui.heading("Settings");ui.add_space(18.0);theme::section(ui,t,"APPEARANCE");
        ui.horizontal_wrapped(|ui|{for (i,th) in self.themes.iter().enumerate(){let text=RichText::new(&th.name).color(th.text);let stroke=egui::Stroke::new(if i==self.theme_idx{2.0_f32}else{1.0_f32},if i==self.theme_idx{th.focus}else{th.border});if ui.add(egui::Button::new(text).fill(th.background).stroke(stroke).corner_radius(0).min_size(Vec2::new(110.0,42.0))).clicked(){self.theme_idx=i;self.theme_dirty=true;}}});
        if self.theme_dirty{self.prefs.theme=self.themes[self.theme_idx].id.clone();self.save();}
        if ui.button("Reload themes").clicked(){let (themes,errors)=theme::registry(&self.theme_dir);self.themes=themes;self.theme_idx=self.themes.iter().position(|t|t.id==self.prefs.theme).unwrap_or(0);self.theme_dirty=true;self.notice=errors.join("; ");}
        ui.small(format!("Custom themes: {}",self.theme_dir.display()));ui.add_space(20.0);theme::section(ui,t,"SONGS DIRECTORIES");
        let mut remove=None;for (i,p) in self.roots.iter().enumerate(){ui.horizontal(|ui|{ui.label(p.display().to_string());if ui.add_enabled(self.refresh.is_none()&&self.roots.len()>1,egui::Button::new("Remove")).clicked(){remove=Some(i);}});}if let Some(i)=remove{self.roots.remove(i);}
        ui.horizontal(|ui|{ui.text_edit_singleline(&mut self.root_input);if ui.add_enabled(self.refresh.is_none(),egui::Button::new("Add")).clicked(){let p=PathBuf::from(self.root_input.trim());if p.is_absolute()&&!self.roots.contains(&p){self.roots.push(p);self.root_input.clear();}else{self.notice="Enter a new absolute Songs path".into();}}});
        if ui.add_enabled(self.refresh.is_none(),egui::Button::new("Apply and refresh")).clicked(){self.start_refresh();}
        ui.add_space(20.0);theme::section(ui,t,"PREVIEW");if ui.checkbox(&mut self.prefs.preview,"Automatically preview selected song").changed(){self.save();}ui.add_space(20.0);theme::section(ui,t,"GAMEPLAY");let old=self.prefs.gameplay.clone();super::gameplay::options_ui(ui,&mut self.prefs.gameplay,&mut self.key_draft,&mut self.notice);if self.prefs.gameplay!=old{self.save();}
        ui.add_space(20.0);theme::section(ui,t,"TIMING & CALIBRATION");
        let old=self.prefs.gameplay.clone();
        let calibrate=super::gameplay::timing_ui(ui,&mut self.prefs.gameplay);
        if self.prefs.gameplay!=old{self.save();}
        if calibrate{self.open_page(Page::Calibration);}
    });});}
    fn draw(&mut self,ctx:&egui::Context){
        if !self.fonts_installed{theme::install_fonts(ctx);self.fonts_installed=true;}
        self.preview.upload(ctx);if self.theme_dirty{theme::apply(ctx,self.theme());self.theme_dirty=false;}
        // egui-sdl3 supplies a Context rather than a root Ui. Build one shared
        // background Ui for all panels, after applying the current theme.
        let mut root_ui=egui::Ui::new(ctx.clone(),egui::Id::new("quatrill-library-root"),
            egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(ctx.content_rect()));
        let root=&mut root_ui;
        let t=self.theme().clone();self.top(root,&t);
        if self.pages.current()==Page::Calibration{
            if !self.notice.is_empty(){egui::Panel::bottom("calibration-notice").frame(egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(10))).show_inside(root,|ui|{ui.horizontal_wrapped(|ui|{ui.colored_label(t.warning,&self.notice);if ui.small_button("Dismiss").clicked(){self.notice.clear();}});});}
            if let Some((mode,offset))=self.calibration.draw(root,&t,&self.prefs.gameplay){
                self.prefs.gameplay.apply_calibration(mode,offset);self.save();
            }
            return;
        }
        if matches!(self.pages.current(),Page::Scores|Page::ChartHistory|Page::RecordedResults){
            if !self.notice.is_empty(){egui::Panel::bottom("history-notice").frame(egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(10))).show_inside(root,|ui|{ui.horizontal_wrapped(|ui|{ui.colored_label(t.warning,&self.notice);if ui.small_button("Dismiss").clicked(){self.notice.clear();}});});}
            let action=match self.pages.current(){
                Page::Scores=>self.score_page.draw(root,&t,self.scores.as_ref(),&self.available),
                Page::ChartHistory=>self.history_pages.last_mut().and_then(|p|p.draw(root,&t,&self.available)),
                Page::RecordedResults=>{
                    if let Some(p)=self.recorded_pages.last_mut(){
                        if let Some(art)=p.art.as_mut(){art.poll(ctx);}
                        let r=&p.score.record;
                        let entry=self.charts.iter().find(|c|c.chart_id==r.chart_id);
                        let can_play=self.available.contains(&r.chart_id)&&(0.5..=2.0).contains(&r.rate);
                        super::results::draw_recorded(root,&t,&p.score,entry,p.art.as_ref(),&p.history,can_play,super::scores::playable(r,&self.available))
                    }else{None}
                },_=>None,
            };
            if let Some(a)=action{self.score_action(a);}return;
        }
        self.rebuild();
        egui::Panel::bottom("library-footer").frame(egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(10))).show_inside(root,|ui|{ui.horizontal_wrapped(|ui|{ui.label(RichText::new(format!("{} songs · {} charts",self.rows.len(),self.charts.len())).color(t.muted).size(12.0));ui.label(RichText::new(if self.search_focus{"SEARCH"}else{"NORMAL"}).color(t.text).strong().size(12.0));ui.small("j/k Browse · h/l Chart · / Search · Enter Play");if !self.status.is_empty(){ui.small(&self.status);}});if !self.notice.is_empty(){ui.horizontal_wrapped(|ui|{ui.label(RichText::new(&self.notice).color(t.warning).size(12.0));if ui.small_button("Dismiss").clicked(){self.notice.clear();}});}});
        if self.pages.current()==Page::Settings{
            self.settings(root,&t);
            if ctx.input(|i|i.key_pressed(egui::Key::Escape))&&ctx.memory(|m|m.focused().is_none()){self.back_page();}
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
            for (scope,label) in [("","All songs"),("favorites","Favorites"),("recent","Recently played")]{if ui.selectable_label(self.prefs.scope==scope&&self.prefs.pack.is_empty(),label).clicked(){self.scope(scope,String::new(),None);}}
            ui.add_space(16.0);ui.separator();theme::section(ui,&t,"PACKS");
            let mut chosen=None;egui::ScrollArea::vertical().id_salt("pack-scroll").auto_shrink([false,false]).show_rows(ui,32.0,self.packs.len(),|ui,range|{for i in range{let (root,pack)=&self.packs[i];let selected=self.prefs.pack==*pack&&self.prefs.root.as_ref()==Some(root);if ui.add_sized([ui.available_width(),32.0],egui::Button::new(pack).selected(selected).truncate()).on_hover_text(format!("{} / {}",root.display(),pack)).clicked(){chosen=Some((root.clone(),pack.clone()));}}});if let Some((r,p))=chosen{self.scope("",p,Some(r));}
        });
        self.rebuild();
        self.preview.select(self.selected.map(|i|&self.charts[i]),self.prefs.preview);
        let detail_max=(root.available_rect_before_wrap().width()-widths.center_min).max(0.0);
        let detail_min=widths.detail_min.min(detail_max);
        let mut chart_history_request=None;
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
            if theme::primary(ui,&t,"Play",can_play).clicked(){self.launch=true;}
            let key=(c.chart_id.clone(),crate::scores::rate_key(f64::from(self.filter.rate)));
            if self.pb_key.as_ref()!=Some(&key){
                self.pb_label=match &self.scores{Some(db)=>match db.best(&key.0,f64::from(self.filter.rate)){Ok(Some(b))=>format!("Personal best · {} · {:.2}% · {} combo",b.grade,b.accuracy,b.combo),Ok(None)=>"Personal best —".into(),Err(e)=>format!("Personal best unavailable: {e}")},None=>"Personal best unavailable".into()};self.pb_replays=self.scores.as_ref().and_then(|db|db.top_five(&key.0,f64::from(self.filter.rate)).ok()).unwrap_or_default();self.pb_count=self.scores.as_ref().and_then(|db|db.chart_count(&key.0).ok()).unwrap_or(0);self.pb_key=Some(key);
            }
            ui.label(RichText::new(&self.pb_label).size(12.0).color(t.muted));
            ui.horizontal_wrapped(|ui|{
                if ui.add_enabled(self.pb_count>0,egui::Button::new(format!("View history ({})",self.pb_count))).clicked(){chart_history_request=Some((c.chart_id.clone(),f64::from(self.filter.rate)));}
                if ui.add_enabled(can_play&&!self.pb_replays.is_empty(),egui::Button::new("Replay PB")).clicked(){if let Some(row)=self.pb_replays.first(){self.replay_id=Some(row.id);self.launch=true;}}
            });
            if !c.root_available{ui.colored_label(t.warning,"Songs root unavailable");}
            if c.root_available&&!can_play{ui.colored_label(t.warning,match &c.music{Some(p)=>format!("Missing music: {}",p.display()),None=>"No MUSIC file found".into()});}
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
                    ui.horizontal(|ui|{for &idx in group{
                        let c=&self.charts[idx];
                        let label=format!("{} / Lv. {}",c.difficulty,c.meter);
                        let rating=model::rating(c,self.filter.rate).map(|v|format!("{v:.2}")).unwrap_or_else(||"—".into());
                        let help=format!("{} / {}",c.description,c.credit);
                        if theme::difficulty_tile(ui,&t,cell,idx==i,&label,&rating,&help).clicked(){choose=Some(idx);}
                    }});
                }
            }
            if let Some(idx)=choose{self.select_chart(idx);ui.ctx().request_repaint();}
            // Use the new selection for secondary actions even during the click frame.
            // The header refreshes on repaint; launch is revalidated in run().
            let c=&self.charts[self.selected.unwrap_or(i)];
            let favorite=self.prefs.favorites.contains(&c.chart_id);
            ui.add_space(10.0);ui.horizontal(|ui|{ui.selectable_value(&mut self.prefs.gameplay.xmod,false,"C-Mod");ui.selectable_value(&mut self.prefs.gameplay.xmod,true,"X-Mod");});let width=ui.available_width().max(40.0);if self.prefs.gameplay.xmod{ui.label(format!("X-Mod {:.2}x",self.prefs.gameplay.x_multiplier));theme::slider(ui,&t,true,&mut self.prefs.gameplay.x_multiplier,0.25..=10.0,0.05,width);}else{ui.label(format!("C-Mod {:.0}",self.prefs.gameplay.speed));theme::slider(ui,&t,true,&mut self.prefs.gameplay.speed,150.0..=1200.0,10.0,width);}
            ui.add_space(6.0);
            // Resolve once per selected chart, not on each render frame. The
            // source is re-read at launch in case timing changed on disk.
            let selected=self.selected.unwrap_or(i);
            if self.correction_key.as_ref().is_none_or(|(index,_)|*index!=selected){
                self.correction_key=Some((selected,quatrill_content::Simfile::open(&c.simfile).and_then(|f|f.song_offset_key(c.chart_index))));
            }
            if let Some((_,Ok(key)))=&self.correction_key{
                let mut value=self.prefs.song_correction(key);let previous=value;
                self.offset_focus=ui.push_id(key,|ui|super::gameplay::offset_control(ui,"Song Offset",&mut value,"Source-audio ms; shared by charts with the same audio and timing.")).inner;
                if value!=previous{self.prefs.set_song_correction(key.clone(),value);self.save();}
            }else{ui.small("Song Offset unavailable");}
            ui.checkbox(&mut self.autoplay,"Autoplay (unranked)");
            ui.horizontal(|ui|{if ui.button(if favorite{"Unfavorite"}else{"Favorite"}).clicked(){self.favorite();}if ui.checkbox(&mut self.prefs.preview,"Preview").changed(){self.save();}});
            if !self.preview.status.is_empty(){ui.label(RichText::new(&self.preview.status).size(12.0).color(t.muted));}
        });});
        // Keep current widths in memory; existing preference saves on launch/exit
        // persist them without writing TOML on every drag frame.
        if w>=800.0 {
            self.prefs.pack_panel_width=Some(pack_panel.response.rect.width());
            self.prefs.detail_panel_width=Some(detail_panel.response.rect.width());
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(t.background).inner_margin(egui::Margin::same(18))).show_inside(root,|ui|{
            ui.label(RichText::new(if self.prefs.pack.is_empty(){"Your music"}else{&self.prefs.pack}).size(25.0));ui.add_space(12.0);let (header,_)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0),18.0),egui::Sense::hover());ui.separator();
            if self.rows.is_empty(){self.song_scroll_offset=None;song_header(ui,&t,header,song_columns(header));ui.add_space(30.0);ui.label("No songs to display. Adjust the filters or add a Songs directory in Settings.");return;}
            let row_h=SONG_ROW_HEIGHT;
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
                let clip=egui::Rect::from_min_max(egui::pos2(left,rect.top()),egui::pos2((right-70.0).max(left),rect.bottom()));let text=p.with_clip_rect(clip);text.text(egui::pos2(left,rect.top()+11.0),egui::Align2::LEFT_TOP,model::title(c),egui::FontId::proportional(16.0),t.text);text.text(egui::pos2(left,rect.top()+33.0),egui::Align2::LEFT_TOP,&c.artist,egui::FontId::proportional(12.0),t.muted);
                p.text(egui::pos2(right,rect.top()+11.0),egui::Align2::RIGHT_TOP,model::rating(c,self.filter.rate).map(|v|format!("{v:.2}")).unwrap_or_else(||"—".into()),egui::FontId::proportional(16.0),t.text);p.text(egui::pos2(right,rect.top()+34.0),egui::Align2::RIGHT_TOP,format!("{} charts",row.charts.len()),egui::FontId::proportional(11.0),t.muted);p.line_segment([rect.left_bottom(),rect.right_bottom()],egui::Stroke::new(1.0_f32,t.border));
                if response.clicked(){clicked=Some(r);}if response.double_clicked(){clicked=Some(r);play=true;}
            }});
            self.song_scroll_offset=Some(output.state.offset.y);
            // Draw after show_rows so the header uses the actual row anchors,
            // including any scrollbar reservation made during this frame.
            song_header(ui,&t,header,columns.unwrap_or_else(||song_columns(output.inner_rect)));
            if let Some(r)=clicked{self.select_row(r,false);self.search_focus=false;}if play{self.launch=true;}
        });
        if let Some((id,rate))=chart_history_request{self.open_history(id,rate);}
    }
    fn launch_song_correction(&mut self,c:&ChartEntry,replay_id:Option<i64>)->f64{
        if replay_id.is_some()||self.prefs.song_offsets.is_empty(){return 0.0;}
        match quatrill_content::Simfile::open(&c.simfile).and_then(|f|f.song_offset_key(c.chart_index)){
            Ok(key)=>self.prefs.song_correction(&key),
            Err(e)=>{eprintln!("Song offset unavailable: {e}");0.0}
        }
    }
    /// Returns a validated locator. The session uses the same window and existing gameplay renderer.
    pub fn run(&mut self,g:&mut EguiCanvas,events:&mut sdl3::EventPump,vsync_off:bool,fps_override:Option<u32>)->Option<Launch>{
        let mut visual_paced=false;let mut visual_pacer=crate::pacing::Pacer::default();
        let mut text=false;let mut pending:Option<Event>=None;
        let (ww,wh)=g.painter.canvas.window().size();
        eprintln!("Quatrill UI: window={ww}x{wh}, renderer output={:?}",g.painter.canvas.output_size());
        let mut dpi_logged=false;self.quit=false;self.launch=false;self.replay_id=None;self.history_launch=None;self.theme_dirty=true;
        loop{let start=Instant::now();self.poll_refresh();self.rebuild();
            for e in pending.take().into_iter().chain(events.poll_iter()){
                if self.pages.current()==Page::Calibration&&self.calibration.event(&e){continue;}
                match &e{Event::Quit{..}|Event::Window{win_event:WindowEvent::CloseRequested,..}=>self.quit=true,
                Event::KeyDown{scancode:Some(k),repeat,keymod,..} if !keymod.intersects(Mod::LCTRLMOD|Mod::RCTRLMOD|Mod::LALTMOD|Mod::RALTMOD|Mod::LGUIMOD|Mod::RGUIMOD) && (!*repeat||matches!(k,Scancode::J|Scancode::K|Scancode::Up|Scancode::Down|Scancode::H|Scancode::L|Scancode::Left|Scancode::Right))=>{if self.key(*k){continue;}},_=>{}}let _=g.on_event(&e);}
            if self.quit{break;}if self.pages.current()==Page::Calibration{self.calibration.tick();}self.preview.select(if self.pages.current()!=Page::Library{None}else{self.selected.map(|i|&self.charts[i])},self.prefs.preview);self.preview.tick();
            g.run(|ctx|{if !dpi_logged{eprintln!("Quatrill UI: egui pixels_per_point={}",ctx.pixels_per_point());dpi_logged=true;}self.draw(ctx);});
            let want_text=match self.pages.current(){Page::Library=>self.search_focus||self.offset_focus,Page::Scores=>self.score_page.search_focus,Page::Settings=>true,Page::ChartHistory|Page::RecordedResults|Page::Calibration=>false};if text!=want_text{unsafe{if want_text{sdl3::sys::keyboard::SDL_StartTextInput(g.painter.canvas.window().raw());}else{sdl3::sys::keyboard::SDL_StopTextInput(g.painter.canvas.window().raw());}}text=want_text;}
            // The visual test shares the gameplay frame pacing, not the idle
            // Library's 30 Hz polling. Restore Library VSync on every exit.
            let visual=self.pages.current()==Page::Calibration&&self.calibration.visual_running();
            if visual!=visual_paced {
                visual_pacer.reset();
                let vsync=if visual{self.prefs.gameplay.vsync&&!vsync_off}else{!vsync_off};
                match crate::set_vsync(g,vsync){
                    Ok(())=>visual_paced=visual,
                    Err(e) if visual=>{
                        self.calibration.fail(format!("Cannot use gameplay VSync for visual calibration: {e}"));
                        let _=crate::set_vsync(g,!vsync_off);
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
                    return Some(Launch{chart:c,rate,song_offset_ms,options:self.prefs.gameplay.clone(),autoplay:false,artwork,replay_id});
                }else{self.notice="Chart or song audio unavailable; refresh the Library".into();}
            }
            if self.launch&&self.pages.current()==Page::Library{self.launch=false;let replay_id=self.replay_id.take();if let Some(i)=self.selected{let c=self.charts[i].clone();if !c.root_available||!c.music.as_ref().is_some_and(|p|p.is_file()){self.notice="Song audio is missing or root is offline".into();}else{let artwork=self.preview.result_art(&c);self.preview.stop();self.prefs.selected=Some(c.chart_id.clone());self.save();unsafe{sdl3::sys::keyboard::SDL_StopTextInput(g.painter.canvas.window().raw());}let song_offset_ms=self.launch_song_correction(&c,replay_id);return Some(Launch{chart:c,rate:f64::from(self.filter.rate),song_offset_ms,options:self.prefs.gameplay.clone(),autoplay:self.autoplay,artwork,replay_id});}}}
            if visual_paced {
                visual_pacer.wait(start,fps_override.unwrap_or(self.prefs.gameplay.fps_limit));
                continue;
            }
            // Event-driven wakeup, with bounded polling for worker results and audio.
            let poll=if self.calibration.running()||self.refresh.is_some()||self.preview.active(){Duration::from_millis(33)}else{Duration::from_millis(250)};
            let wait=g.repaint_delay().min(poll).max(Duration::from_millis(16)).saturating_sub(start.elapsed());
            if !wait.is_zero(){pending=events.wait_event_timeout(wait.max(Duration::from_millis(1)));}
        }
        if visual_paced{let _=crate::set_vsync(g,!vsync_off);}
        self.calibration.reset();self.preview.stop();if let Some(i)=self.selected{self.prefs.selected=Some(self.charts[i].chart_id.clone());}self.save();unsafe{sdl3::sys::keyboard::SDL_StopTextInput(g.painter.canvas.window().raw());}None
    }
}

#[cfg(test)]
mod song_scroll_tests {
    use super::song_scroll_target;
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
