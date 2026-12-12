//! R07: QDS results page, with centred player/song columns.
use egui_sdl3::egui::{self,RichText,Vec2};
use quatrill_content::{LoadedChart,library::ChartEntry};
use crate::{game::Game,scores::{Ranked,SaveStatus}};
use super::{gameplay::Actions,preview::ResultArt,theme::Theme};

pub fn timing_bins(j:&Game<'_>)->[usize;19]{
    // 20 ms bins centred on zero, outer bins include all outliers.
    let mut bins=[0;19];
    for e in &j.engine.events{if let Some(us)=e.offset_us{if e.kind.is_hit(){let i=((us as f64/20_000.0).round() as i64+9).clamp(0,18) as usize;bins[i]+=1;}}}
    bins
}
// Results-only typography: do not change the shared QDS theme or gameplay HUD.
const FONT_SCALE:f32=1.2;
fn section(ui:&mut egui::Ui,t:&Theme,label:&str){
    ui.label(RichText::new(label).size(11.0*FONT_SCALE).strong().color(t.muted));
}
const COLUMN_MAX:f32=480.0;
const COLUMN_GAP:f32=112.0;
fn columns(width:f32)->(f32,f32,bool){
    if width>=760.0 {let gap=COLUMN_GAP.min(width*0.16);(((width-gap)*0.5).min(COLUMN_MAX),gap,true)}
    else{(width.min(COLUMN_MAX).max(1.0),0.0,false)}
}
fn column(ui:&mut egui::Ui,width:f32,draw:impl FnOnce(&mut egui::Ui)){
    ui.allocate_ui_with_layout(Vec2::new(width,0.0),egui::Layout::top_down(egui::Align::Center),|ui|{
        ui.set_width(width);ui.spacing_mut().item_spacing=egui::vec2(8.0,14.0);draw(ui);
    });
}

fn player(ui:&mut egui::Ui,t:&Theme,j:&Game<'_>,status:&SaveStatus,bins:&[usize;19]){
    let s=&j.engine.score;
    section(ui,t,"YOUR SCORE");
    ui.label(RichText::new(format!("{}   {:.2}%",s.grade(),s.final_accuracy())).size(46.0*FONT_SCALE).color(t.accent));
    ui.label(RichText::new(format!("MAX COMBO   {}",s.max_combo)).size(16.0*FONT_SCALE).color(t.text));
    match status{
        SaveStatus::Preview=>{ui.label(RichText::new("DEBUG PREVIEW · NOT SAVED").color(t.warning));},
        SaveStatus::Autoplay=>{ui.label(RichText::new("AUTOPLAY · UNRANKED").color(t.warning));},
        SaveStatus::Unranked=>{ui.label(RichText::new("Unranked · not saved").color(t.muted));},
        SaveStatus::Failed(e)=>{ui.label(RichText::new(format!("Score not saved: {e}")).color(t.danger));},
        SaveStatus::Saved{new_best,previous,..}=>{
            ui.label(RichText::new(if *new_best{"NEW PERSONAL BEST"}else{"Score saved"}).color(if *new_best{t.success}else{t.muted}));
            if let Some(pb)=previous{ui.small(format!("Previous best: {} · {:.2}% · {:+.2} pp",pb.grade,pb.accuracy,s.final_accuracy()-pb.accuracy));}
        },
    }
    let offset=s.mean_offset_ms().map(|v|format!("{v:+.2} ms")).unwrap_or_else(||"—".into());
    ui.small(format!("Mean offset: {offset} · Heads: {} / {}",s.judged_heads,s.total_heads));
    ui.add_space(22.0);section(ui,t,"JUDGMENTS");
    for (name,count,color) in [("Marvelous",s.counts[0],t.accent),("Perfect",s.counts[1],t.success),("Great",s.counts[2],t.success),("Good",s.counts[3],t.warning),("Boo",s.counts[4],t.warning),("Miss",s.counts[5],t.danger)]{
        // Keep the bars aligned within the centred score column.
        let width=ui.available_width();
        ui.horizontal(|ui|{
            let gap=ui.spacing().item_spacing.x;
            let label=(width*0.30).min(100.0*FONT_SCALE);let number=(width*0.18).min(54.0*FONT_SCALE);
            ui.add_sized([label,20.0*FONT_SCALE],egui::Label::new(name));
            let fraction=count as f32/s.total_heads.max(1) as f32;
            // ProgressBar uses rounded caps and a minimum fill width. Draw
            // square bars directly so even very small counts remain proportional.
            let bar_width=(width-label-number-2.0*gap-2.0).max(1.0);
            let bar_height=ui.spacing().interact_size.y;
            let (rect,_)=ui.allocate_exact_size(Vec2::new(bar_width,bar_height),egui::Sense::hover());
            let painter=ui.painter_at(rect);
            painter.rect_filled(rect,0.0,t.surface);
            let fill_width=rect.width()*fraction.clamp(0.0,1.0);
            if fill_width>0.0{
                let fill=egui::Rect::from_min_size(rect.min,Vec2::new(fill_width,rect.height()));
                painter.rect_filled(fill,0.0,color);
            }
            ui.add_sized([number,20.0*FONT_SCALE],egui::Label::new(count.to_string()));
        });
    }
    ui.add_space(24.0);section(ui,t,"TIMING DISTRIBUTION");
    let peak=bins.iter().copied().max().unwrap_or(0);
    if peak==0{ui.label("No timed hits.");}else{
        let (rect,_)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0),76.0),egui::Sense::hover());let p=ui.painter_at(rect);let w=rect.width()/19.0;
        for (i,n) in bins.iter().enumerate(){let h=*n as f32/peak as f32*rect.height();let x=rect.left()+i as f32*w;p.rect_filled(egui::Rect::from_min_max(egui::pos2(x,rect.bottom()-h),egui::pos2(x+(w-1.0).max(0.0),rect.bottom())),0.0,if i==9{t.accent}else{t.muted});}
        ui.small("−180 ms (early)   ·   0   ·   +180 ms (late)");
    }
}
// Open grid: internal rules only, with no enclosing frame or row gaps.
const HISTORY_EDGES:[f32;5]=[0.0,0.18,0.40,0.74,1.0];
const HISTORY_HEADER:f32=30.0*FONT_SCALE;
const HISTORY_ROW:f32=38.0*FONT_SCALE;
fn history_row(p:&egui::Painter,rect:egui::Rect,cells:[&str;4],font_size:f32,color:egui::Color32){
    for (i,text) in cells.into_iter().enumerate(){
        let left=rect.left()+HISTORY_EDGES[i]*rect.width();
        let right=rect.left()+HISTORY_EDGES[i+1]*rect.width();
        let cell=egui::Rect::from_min_max(egui::pos2(left,rect.top()),egui::pos2(right,rect.bottom()));
        p.with_clip_rect(cell).text(cell.center(),egui::Align2::CENTER_CENTER,text,egui::FontId::proportional(font_size*FONT_SCALE),color);
    }
}
fn history_table(ui:&mut egui::Ui,t:&Theme,rows:&[Ranked],current:Option<i64>){
    let height=HISTORY_HEADER+HISTORY_ROW*rows.len() as f32;
    let (rect,_)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0),height),egui::Sense::hover());
    let p=ui.painter_at(rect);
    let stroke=egui::Stroke::new(1.0_f32,t.border);
    for edge in &HISTORY_EDGES[1..4]{
        let x=rect.left()+*edge*rect.width();
        p.line_segment([egui::pos2(x,rect.top()),egui::pos2(x,rect.bottom())],stroke);
    }
    let row_rect=|top:f32,height:f32|egui::Rect::from_min_size(egui::pos2(rect.left(),rect.top()+top),Vec2::new(rect.width(),height));
    history_row(&p,row_rect(0.0,HISTORY_HEADER),["RANK","GRADE","WIFE3","COMBO"],11.0,t.muted);
    for (i,row) in rows.iter().enumerate(){
        let top=HISTORY_HEADER+i as f32*HISTORY_ROW;
        let y=rect.top()+top;
        // A rule before each score separates it from the preceding row,
        // including the header. No rule is drawn after the final score.
        p.line_segment([egui::pos2(rect.left(),y),egui::pos2(rect.right(),y)],stroke);
        let rank=format!("{:02}",i+1);let accuracy=format!("{:.2}%",row.score.accuracy);let combo=row.score.combo.to_string();
        history_row(&p,row_rect(top,HISTORY_ROW),[&rank,&row.score.grade,&accuracy,&combo],16.0,if Some(row.id)==current{t.accent}else{t.text});
    }
}
fn song(ui:&mut egui::Ui,t:&Theme,c:&LoadedChart,rate:f64,msd:Option<f32>,entry:Option<&ChartEntry>,art:Option<&ResultArt>,history:Option<&Result<Vec<Ranked>,String>>,status:&SaveStatus){
    section(ui,t,"SONG / CHART");
    if let Some(tex)=art.and_then(|a|a.texture.as_ref()){
        // Preserve the original proportions, including background fallback.
        let size=tex.size();let scale=(ui.available_width()/size[0].max(1) as f32).min(180.0/size[1].max(1) as f32);
        ui.add(egui::Image::new((tex.id(),Vec2::new(size[0] as f32*scale,size[1] as f32*scale))));
    }else if art.is_some_and(ResultArt::loading){ui.small("Loading artwork…");}
    ui.add_space(8.0);
    ui.label(RichText::new(entry.map(super::model::title).unwrap_or(&c.title)).size(26.0*FONT_SCALE).color(t.text));
    if let Some(e)=entry{if !e.subtitle.is_empty(){ui.label(&e.subtitle);}}
    ui.label(RichText::new(&c.artist).color(t.muted));
    if let Some(e)=entry{ui.small(&e.pack);let charter=if e.credit.is_empty(){&e.description}else{&e.credit};if !charter.is_empty(){ui.small(format!("Charter: {charter}"));}}
    ui.add_space(6.0);
    ui.label(format!("{} · {:.2}x · MSD {}",c.info.difficulty,rate,msd.map(|v|format!("{v:.2}")).unwrap_or_else(||"—".into())));
    ui.add_space(28.0);section(ui,t,"TOP 5 LOCAL SCORES");
    ui.small(format!("This chart · {:.2}x",rate));
    ui.add_space(6.0);
    let current=match status{SaveStatus::Saved{id,..}=>Some(*id),_=>None};
    match history{
        Some(Ok(rows)) if rows.is_empty()=>{ui.label(RichText::new("No saved scores yet.").color(t.muted));},
        Some(Ok(rows))=>{
            history_table(ui,t,rows,current);
            if rows.iter().any(|row|Some(row.id)==current){ui.small(RichText::new("Highlighted: this run").color(t.accent));}
        },
        Some(Err(e))=>{ui.label(RichText::new(format!("Scores unavailable: {e}")).color(t.danger));},
        None=>{ui.label(RichText::new("Local scores unavailable for this session.").color(t.muted));},
    }
}
pub fn draw(ctx:&egui::Context,t:&Theme,c:&LoadedChart,j:&Game<'_>,rate:f64,msd:Option<f32>,status:&SaveStatus,bins:&[usize;19],library:bool,entry:Option<&ChartEntry>,art:Option<&ResultArt>,history:Option<&Result<Vec<Ranked>,String>>)->Actions{
    let mut actions=Actions::default();
    let mut root=egui::Ui::new(ctx.clone(),egui::Id::new("quatrill-results-root"),egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(ctx.content_rect()));
    // Child panels inherit this local style. Keep footer buttons at the
    // original QDS size; explicit RichText/painter sizes scale separately.
    for (style,font) in root.style_mut().text_styles.iter_mut(){
        if *style!=egui::TextStyle::Button{font.size*=FONT_SCALE;}
    }
    egui::Panel::top("results-top").frame(egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(20))).show_inside(&mut root,|ui|{
        ui.horizontal_wrapped(|ui|{ui.label(RichText::new("quatrill.").size(30.0*FONT_SCALE));ui.label(RichText::new("RESULTS").color(t.muted));});
    });
    egui::Panel::bottom("results-footer").frame(egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(16))).show_inside(&mut root,|ui|{
        // Explicit sizes keep footer labels independent of Results scaling
        // and make these secondary actions visually quieter than body text.
        const FOOTER_FONT_SIZE:f32=13.0;
        ui.horizontal_wrapped(|ui|{
            actions.exit=ui.button(RichText::new(if library{"Back to library (Esc)"}else{"Quit (Esc)"}).size(FOOTER_FONT_SIZE)).clicked();
            if !matches!(status,SaveStatus::Preview){actions.retry=ui.button(RichText::new("Retry (F2)").size(FOOTER_FONT_SIZE)).clicked();}
        });
    });
    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(t.background).inner_margin(egui::Margin::same(24))).show_inside(&mut root,|ui|{
        egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
            let available=ui.available_width().max(1.0);let (width,gap,two)=columns(available);
            ui.add_space(20.0);
            if two{
                ui.horizontal_top(|ui|{ui.spacing_mut().item_spacing.x=0.0;
                    ui.add_space(((available-2.0*width-gap)*0.5).max(0.0));
                    column(ui,width,|ui|player(ui,t,j,status,bins));
                    ui.add_space(gap);
                    column(ui,width,|ui|song(ui,t,c,rate,msd,entry,art,history,status));
                });
            }else{
                ui.horizontal_top(|ui|{ui.spacing_mut().item_spacing.x=0.0;ui.add_space(((available-width)*0.5).max(0.0));column(ui,width,|ui|player(ui,t,j,status,bins));});
                ui.add_space(44.0);
                ui.horizontal_top(|ui|{ui.spacing_mut().item_spacing.x=0.0;ui.add_space(((available-width)*0.5).max(0.0));column(ui,width,|ui|song(ui,t,c,rate,msd,entry,art,history,status));});
            }
        });
    });actions
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn centred_columns_fit(){for available in [240.0,480.0,719.0,720.0,759.0,760.0,960.0,1152.0,2000.0]{let (w,g,two)=columns(available);assert!(w>0.0&&w<=COLUMN_MAX);assert!(if two{2.0*w+g<=available}else{w<=available});assert_eq!(two,available>=760.0);}}
}
