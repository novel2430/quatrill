//! P3-R02 history browser. Only summaries are cached, with virtualized rows.
use crate::scores::{HistoryRecord,HistorySnapshot,Store};
use super::theme::Theme;
use std::collections::HashSet;
#[derive(Debug)]
pub enum Action { Chart(String,f64), Details(i64), Replay(i64,String,f64), Play(String,f64), GoToSong(String,f64) }
pub fn playable(r:&HistoryRecord,available:&HashSet<String>)->bool{
    available.contains(&r.chart_id) && r.engine_version==crate::scores::ENGINE_VERSION && (0.5..=2.0).contains(&r.rate)
}
pub fn replay_button(ui:&mut egui::Ui,t:&Theme,rect:egui::Rect,id:egui::Id,enabled:bool)->bool{
    let response=ui.interact(rect,id,if enabled{egui::Sense::click()}else{egui::Sense::hover()});
    let p=ui.painter_at(rect);let button=rect.shrink(3.0);
    p.rect_filled(button,0,if enabled&&response.hovered(){t.hover}else{t.surface});
    p.rect_stroke(button,0,egui::Stroke::new(1.0_f32,t.border),egui::StrokeKind::Inside);
    let c=button.center();let color=if enabled{t.accent}else{t.muted};
    p.add(egui::Shape::convex_polygon(vec![c+egui::vec2(-4.0,-6.0),c+egui::vec2(6.0,0.0),c+egui::vec2(-4.0,6.0)],color,egui::Stroke::NONE));
    let clicked=enabled&&response.clicked();
    response.on_hover_text(if enabled{"Watch replay"}else{"Replay unavailable: missing chart/audio or incompatible scoring version"});clicked
}

use egui_sdl3::egui::{self,RichText,Vec2};
use nucleo_matcher::{Matcher,Config,Utf32Str,pattern::{Pattern,CaseMatching,Normalization}};

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
enum Tab { #[default] Records, Songs }
#[derive(Default)]
struct View {
    query:String,
    visible:Vec<usize>,
    selected:Option<i64>,
    reset_scroll:bool,
}
#[derive(Default)]
pub struct Screen {
    snapshot:HistorySnapshot,
    records:View,
    songs:View,
    tab:Tab,
    loaded:bool,
    error:Option<String>,
    pub search_focus:bool,
}

fn matches(r:&HistoryRecord,pattern:&Pattern,matcher:&mut Matcher,scratch:&mut Vec<char>)->bool {
    let hay=format!("{} {} {}",r.title,r.artist,r.difficulty);
    pattern.score(Utf32Str::new(&hay,scratch),matcher).is_some()
}
fn filter(snapshot:&HistorySnapshot,tab:Tab,query:&str)->Vec<usize>{
    let pattern=Pattern::parse(query,CaseMatching::Ignore,Normalization::Smart);
    let mut matcher=Matcher::new(Config::DEFAULT);
    let mut scratch=Vec::new();
    let count=match tab{Tab::Records=>snapshot.records.len(),Tab::Songs=>snapshot.songs.len()};
    (0..count).filter(|&i|{
        if query.trim().is_empty(){return true;}
        let r=match tab{Tab::Records=>&snapshot.records[i],Tab::Songs=>&snapshot.records[snapshot.songs[i].latest]};
        matches(r,&pattern,&mut matcher,&mut scratch)
    }).collect()
}

// Equal-width metric cells, with the same center anchors for headers and rows.
// Retain the existing responsive visibility rules and reserve space for song metadata.
#[derive(Clone,Copy)]
struct Columns {title_right:f32, cell_width:f32, difficulty:f32, rate:Option<f32>, msd:Option<f32>, combo:Option<f32>, plays:Option<f32>, grade:f32, latest:f32, best:Option<f32>}
fn columns(rect:egui::Rect,tab:Tab)->Columns{
    let w=rect.width().max(0.0);
    let show_best=tab==Tab::Songs&&w>=400.0;
    let show_combo=tab==Tab::Records&&w>=640.0;
    let show_plays=tab==Tab::Songs&&w>=560.0;
    let show_msd=w>=740.0;
    let show_rate=w>=510.0;
    let count=3+[show_best,show_combo,show_plays,show_msd,show_rate].into_iter().filter(|&show|show).count();
    let cell_width=(w*0.70/count as f32).min(104.0);
    let mut x=rect.right()-(w*0.04).min(12.0);
    let mut take=||{let at=x-cell_width*0.5;x-=cell_width;at};
    let best=show_best.then(&mut take);
    let latest=take();
    let grade=take();
    let combo=show_combo.then(&mut take);
    let plays=show_plays.then(&mut take);
    let msd=show_msd.then(&mut take);
    let rate=show_rate.then(&mut take);
    let difficulty=take();
    let title_right=(x-8.0).max(rect.left());
    Columns{title_right,cell_width,difficulty,rate,msd,combo,plays,grade,latest,best}
}
fn metric_clip(rect:egui::Rect,c:Columns,x:f32)->egui::Rect{
    let half=c.cell_width*0.5;
    let padding=2.0_f32.min(half);
    egui::Rect::from_min_max(egui::pos2(x-half+padding,rect.top()),egui::pos2(x+half-padding,rect.bottom()))
}
fn body_rect(mut rect:egui::Rect,tab:Tab)->egui::Rect{
    if tab==Tab::Records{rect.max.x=(rect.right()-38.0).max(rect.left()+1.0);}rect
}
fn header(ui:&egui::Ui,t:&Theme,rect:egui::Rect,c:Columns,tab:Tab){
    let p=ui.painter_at(rect);let y=rect.center().y;let font=egui::FontId::proportional(12.0);
    let left=(rect.left()+12.0).min(c.title_right);
    p.with_clip_rect(egui::Rect::from_min_max(egui::pos2(left,rect.top()),egui::pos2(c.title_right,rect.bottom())))
        .text(egui::pos2(left,y),egui::Align2::LEFT_CENTER,if tab==Tab::Records{"SONG / PLAYED AT"}else{"SONG / LAST PLAYED"},font.clone(),t.muted);
    for (x,label) in [(Some(c.difficulty),"DIFFICULTY"),(c.rate,"RATE"),(c.msd,"MSD"),(c.combo,"COMBO"),(c.plays,"PLAYS"),(Some(c.grade),"GRADE"),(Some(c.latest),if tab==Tab::Records{"WIFE3"}else{"LATEST"}),(c.best,"BEST")]{
        if let Some(x)=x{p.with_clip_rect(metric_clip(rect,c,x)).text(egui::pos2(x,y),egui::Align2::CENTER_CENTER,label,font.clone(),t.muted);}
    }
}
fn row(ui:&mut egui::Ui,t:&Theme,r:&HistoryRecord,best:Option<&HistoryRecord>,attempts:Option<usize>,tab:Tab,selected:bool,separator_above:bool,can_replay:bool)->(egui::Response,Columns,bool){
    let (full,allocation)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0),58.0),egui::Sense::hover());
    let rect=body_rect(full,tab);
    let response=ui.interact(rect,allocation.id.with("body"),egui::Sense::click());
    let p=ui.painter_at(full);let c=columns(rect,tab);
    // Paint the full row, including the independent replay button column.
    p.rect_filled(full,0,if selected{t.selected}else if ui.rect_contains_pointer(full){t.hover}else{t.background});
    if selected{p.rect_filled(egui::Rect::from_min_size(rect.min,Vec2::new(3.0,rect.height())),0,t.focus);}
    let left=(rect.left()+12.0).min(c.title_right);
    let clip=egui::Rect::from_min_max(egui::pos2(left,rect.top()),egui::pos2((c.title_right-10.0).max(left),rect.bottom()));
    let text=p.with_clip_rect(clip);
    text.text(egui::pos2(left,rect.top()+5.0),egui::Align2::LEFT_TOP,if r.title.is_empty(){"Untitled"}else{&r.title},egui::FontId::proportional(16.0),t.text);
    text.text(egui::pos2(left,rect.top()+25.0),egui::Align2::LEFT_TOP,&r.artist,egui::FontId::proportional(12.0),t.muted);
    text.text(egui::pos2(left,rect.top()+41.0),egui::Align2::LEFT_TOP,format!("{} · {:.2}x",r.date,r.rate),egui::FontId::proportional(11.0),t.muted);
    let metric=|x:Option<f32>,value:&str,color|{if let Some(x)=x{p.with_clip_rect(metric_clip(rect,c,x)).text(egui::pos2(x,rect.center().y),egui::Align2::CENTER_CENTER,value,egui::FontId::proportional(14.0),color);}};
    metric(Some(c.difficulty),&r.difficulty,t.text);
    metric(c.rate,&format!("{:.2}x",r.rate),t.muted);
    metric(c.msd,&r.msd.map(|m|format!("{m:.2}")).unwrap_or_else(||"—".into()),t.muted);
    metric(c.combo,&r.combo.to_string(),t.text);
    metric(c.plays,&attempts.map(|n|n.to_string()).unwrap_or_default(),t.muted);
    metric(Some(c.grade),&r.grade,t.muted);
    metric(Some(c.latest),&format!("{:.2}%",r.accuracy),t.text);
    if let Some(b)=best{metric(c.best,&format!("{:.2}%",b.accuracy),t.accent);}
    // Keep the entire stroke inside the row clip. Only draw between entries,
    // including when the previous row is outside the virtualized viewport.
    if separator_above{
        let y=rect.top()+0.5;
        p.line_segment([egui::pos2(rect.left(),y),egui::pos2(full.right(),y)],egui::Stroke::new(1.0_f32,t.border));
    }
    let tip=format!("{}\n{} · {} · {:.2}x\n{}\n{} · {:.2}% · {} combo{}",r.title,r.artist,r.difficulty,r.rate,r.date,r.grade,r.accuracy,r.combo,best.map(|b|format!("\nBest at latest rate/scoring version: {:.2}% · {} plays",b.accuracy,attempts.unwrap_or(0))).unwrap_or_default());
    let replay=tab==Tab::Records&&replay_button(ui,t,egui::Rect::from_min_size(egui::pos2(rect.right()+2.0,full.center().y-17.0),Vec2::new(34.0,34.0)),allocation.id.with("replay"),can_replay);
    (response.on_hover_text(tip),c,replay)
}
impl Screen {
    pub fn invalidate(&mut self){self.loaded=false;}
    fn reload(&mut self,db:Option<&Store>){
        self.loaded=true;
        match db.ok_or_else(||"Score database unavailable".to_string()).and_then(Store::history){
            Ok(snapshot)=>{self.snapshot=snapshot;self.error=None;},
            Err(e)=>{self.error=Some(e);self.snapshot=HistorySnapshot::default();},
        }
        self.records.visible=filter(&self.snapshot,Tab::Records,&self.records.query);
        self.songs.visible=filter(&self.snapshot,Tab::Songs,&self.songs.query);
    }
    pub fn draw(&mut self,root:&mut egui::Ui,t:&Theme,db:Option<&Store>,available:&HashSet<String>)->Option<Action>{
        let mut action=None;
        if !self.loaded{self.reload(db);}
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(t.background).inner_margin(egui::Margin::same(20))).show_inside(root,|ui|{
            ui.horizontal_wrapped(|ui|{
                ui.heading("Your scores");ui.add_space(20.0);
                theme_metric(ui,t,"TOTAL RECORDS",self.snapshot.records.len());
                theme_metric(ui,t,"CHARTS PLAYED",self.snapshot.songs.len());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    if ui.button("Reload scores").clicked(){self.reload(db);}
                });
            });
            if let Some(e)=&self.error{ui.label(RichText::new(e).color(t.warning));}
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui|{
                ui.selectable_value(&mut self.tab,Tab::Records,"Records");
                ui.selectable_value(&mut self.tab,Tab::Songs,"Songs");
                ui.label(RichText::new(if self.tab==Tab::Records{"Newest first"}else{"Last played"}).color(t.muted).size(12.0));
            });
            let tab=self.tab;
            let view=match tab{Tab::Records=>&mut self.records,Tab::Songs=>&mut self.songs};
            ui.horizontal(|ui|{
                let hint=if tab==Tab::Records{"Search records..."}else{"Search songs..."};
                let edit=ui.add_sized([ui.available_width().mul_add(0.65,0.0).max(1.0),32.0],egui::TextEdit::singleline(&mut view.query).id(egui::Id::new(("scores-search",tab==Tab::Songs))).hint_text(hint));
                let changed=edit.changed();
                if (edit.has_focus()||edit.lost_focus())&&ui.input(|i|i.key_pressed(egui::Key::Escape)||i.key_pressed(egui::Key::Enter)){edit.surrender_focus();}
                self.search_focus=edit.has_focus();
                let clear=ui.button("Clear").clicked();if clear{view.query.clear();edit.surrender_focus();self.search_focus=false;}
                if changed||clear{view.visible=filter(&self.snapshot,tab,&view.query);view.reset_scroll=true;}
                ui.label(RichText::new(format!("{} shown",view.visible.len())).color(t.muted).size(12.0));
            });
            let (header_rect,_)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0),26.0),egui::Sense::hover());
            if view.visible.is_empty(){header(ui,t,header_rect,columns(body_rect(header_rect,tab),tab),tab);ui.add_space(18.0);ui.label(if self.error.is_some(){"Unable to load scores."}else if view.query.trim().is_empty(){"No saved scores yet."}else{"No matching scores."});return;}
            let mut area=egui::ScrollArea::vertical().id_salt(("scores-rows",tab==Tab::Songs)).auto_shrink([false,false]).content_margin(egui::Margin::ZERO);
            if view.reset_scroll{area=area.vertical_scroll_offset(0.0);view.reset_scroll=false;}
            let mut anchors=None;
            // Contiguous rows share one internal divider; leave global QDS spacing alone.
            let old_spacing_y=ui.spacing().item_spacing.y;
            ui.spacing_mut().item_spacing.y=0.0;
            let output=area.show_rows(ui,58.0,view.visible.len(),|ui,range|{
                for pos in range{
                    let i=view.visible[pos];
                    let (r,best,count)=match tab{Tab::Records=>(&self.snapshot.records[i],None,None),Tab::Songs=>{let s=&self.snapshot.songs[i];(&self.snapshot.records[s.latest],Some(&self.snapshot.records[s.best]),Some(s.attempts))}};
                    let (response,c,replay)=row(ui,t,r,best,count,tab,view.selected==Some(r.id),pos>0,playable(r,available));anchors.get_or_insert(c);
                    if replay {view.selected=Some(r.id);action=Some(Action::Replay(r.id,r.chart_id.clone(),r.rate));}
                    else if response.clicked(){view.selected=Some(r.id);self.search_focus=false;action=Some(match tab{Tab::Records=>Action::Details(r.id),Tab::Songs=>Action::Chart(r.chart_id.clone(),r.rate)});}
                }
            });
            ui.spacing_mut().item_spacing.y=old_spacing_y;
            header(ui,t,header_rect,anchors.unwrap_or_else(||columns(body_rect(output.inner_rect,tab),tab)),tab);
        });
        action
    }
}
pub(super) fn theme_metric(ui:&mut egui::Ui,t:&Theme,label:&str,n:impl std::fmt::Display){
    ui.vertical(|ui|{ui.label(RichText::new(label).size(11.0).color(t.muted));ui.label(RichText::new(n.to_string()).size(23.0));});
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scores::ChartSummary;
    fn record(id:i64,title:&str,artist:&str)->HistoryRecord{
        HistoryRecord{id,chart_id:id.to_string(),rate_key:1000,rate:1.0,played_at:id,date:"test".into(),engine_version:"test".into(),title:title.into(),artist:artist.into(),difficulty:"Hard".into(),accuracy:90.0,grade:"A".into(),combo:20,msd:None}
    }
    #[test]fn fuzzy_filter_keeps_chronological_order(){
        let snapshot=HistorySnapshot{records:vec![record(3,"Morning Light","Other"),record(2,"Night Sky","Example"),record(1,"Morning Light","Example")],songs:vec![ChartSummary{latest:0,best:0,attempts:1},ChartSummary{latest:1,best:1,attempts:1},ChartSummary{latest:2,best:2,attempts:1}]};
        assert_eq!(filter(&snapshot,Tab::Records,"mrng"),vec![0,2]);
        assert_eq!(filter(&snapshot,Tab::Songs,"example hard"),vec![1,2]);
        assert_eq!(filter(&snapshot,Tab::Records,""),vec![0,1,2]);
        assert!(filter(&snapshot,Tab::Songs,"zzzzz").is_empty());
    }
    #[test]fn replay_hit_target_is_separate(){
        let rect=egui::Rect::from_min_size(egui::pos2(0.0,0.0),Vec2::new(500.0,58.0));
        assert_eq!(body_rect(rect,Tab::Records).right(),462.0);
        assert_eq!(body_rect(rect,Tab::Songs),rect);
        let mut r=record(1,"Song","Artist");let available=HashSet::from([r.chart_id.clone()]);
        assert!(!playable(&r,&available));r.engine_version=crate::scores::ENGINE_VERSION.into();
        assert!(playable(&r,&available));assert!(!playable(&r,&HashSet::new()));
    }
    #[test]fn column_layout_retains_title_space(){
        for width in [240.0,400.0,510.0,560.0,640.0,740.0,1200.0]{
            let rect=egui::Rect::from_min_size(egui::pos2(10.0,0.0),Vec2::new(width,58.0));
            for tab in [Tab::Records,Tab::Songs]{
                let c=columns(rect,tab);
                assert!(c.title_right>rect.left()+12.0);
                assert_eq!(c.best.is_some(),tab==Tab::Songs&&width>=400.0);
                let cells=[Some(c.difficulty),c.rate,c.msd,c.combo,c.plays,Some(c.grade),Some(c.latest),c.best].into_iter().flatten().collect::<Vec<_>>();
                assert!(c.title_right<metric_clip(rect,c,cells[0]).left());
                assert!(metric_clip(rect,c,*cells.last().unwrap()).right()<rect.right());
                assert!(((c.latest-c.grade)-c.cell_width).abs()<0.001);
                for pair in cells.windows(2){
                    assert!(((pair[1]-pair[0])-c.cell_width).abs()<0.001);
                    assert!(metric_clip(rect,c,pair[0]).right()<metric_clip(rect,c,pair[1]).left());
                }
            }
        }
    }
}
