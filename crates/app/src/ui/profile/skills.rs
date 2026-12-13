//! Theme-aware Skills UI. Only cached numbers reach this renderer.
use super::*;
use crate::analytics::rating::Rated;
use egui::{Color32,Shape};

pub(super) fn value(v:Option<f32>)->String{v.map_or("—".into(),|v|format!("{v:.2}"))}
pub(super) fn coverage(r:Option<&Ratings>,running:bool,all:bool)->String{
    let scope=if all{"All-time Player Rating (Etterna-style aggregation)"}else{"Peak SSR in selected date range"};
    if let Some(r)=r{let (done,total)=if all{(r.all_rated,r.all_eligible)}else{(r.rated,r.eligible)};
        format!("{scope}\n{done}/{total} eligible scores rated\n{}\nMinaCalc v527 · Quatrill J4 Wife3",if running{"Calculating missing ratings"}else if done==total{"Rating cache up to date"}else{"Some ratings unavailable; original chart or calculation missing"})
    }else{format!("{scope}\nRating unavailable")}
}
pub(super) fn tile(ui:&mut Ui,t:&Theme,label:&str,value:&str,tip:String){
    egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(12)).show(ui,|ui|{
        ui.set_min_width(ui.available_width().max(0.0));ui.label(RichText::new(label).color(t.muted).size(12.0));ui.label(RichText::new(value).size(25.0).strong().color(t.text));
    }).response.on_hover_text(tip);
}
fn axis(v:&[f32;8])->f32{let max=v[1..].iter().copied().fold(0.0,f32::max);(max/5.0).ceil().max(1.0)*5.0}
pub(super) const RADAR_WIDTH:f32=350.0;
pub(super) const BARS_WIDTH:f32=310.0;
pub(super) const CHART_HEIGHT:f32=250.0;
pub(super) const CHART_SCALE:f32=2.25;
pub(super) const CHART_GAP:f32=60.0;
pub(super) fn pair_scale(width:f32)->Option<f32>{
    let base=RADAR_WIDTH+BARS_WIDTH;
    (width>=base+CHART_GAP).then(||((width-CHART_GAP)/base).min(CHART_SCALE))
}
fn radar(ui:&mut Ui,t:&Theme,r:Option<[f32;8]>,factor:f32){
    heading(ui,t,"Skill Profile");radar_body(ui,t,r,None,factor);
}
pub(super) fn radar_body(ui:&mut Ui,t:&Theme,r:Option<[f32;8]>,previous:Option<[f32;8]>,factor:f32){
    let (rect,response)=ui.allocate_exact_size(Vec2::new((RADAR_WIDTH*factor).min(ui.available_width()).max(1.0),CHART_HEIGHT*factor),Sense::hover());
    if rect.width()<180.0{return;}
    let radius=(rect.width()*0.5-85.0*factor).clamp(10.0,90.0*factor);
    paint_radar(ui,t,r,previous,factor,rect,response,radius,rect.center(),13.0*factor);
}
// Overview can use the asymmetric vertical space around the seven axes.
// Keep the label font scale and horizontal center, but reduce excess label
// padding and fit the polygon and its labels together rather than assuming
// equal top/bottom extents. Skills and Progression keep their old geometry.
const OVERVIEW_RADAR_GROWTH:f32=1.2;
const OVERVIEW_RADAR_PADDING:f32=3.0;
fn radar_dir(k:usize)->Vec2{
    let a=k as f32*std::f32::consts::TAU/7.0-std::f32::consts::FRAC_PI_2;
    egui::vec2(a.cos(),a.sin())
}
fn overview_radar_bounds(radius:f32,gap:f32,labels:&[Vec2;7])->Rect{
    let mut bounds=Rect::from_min_max(pos2(0.0,0.0),pos2(0.0,0.0));
    for (k,label) in labels.iter().enumerate(){
        let dir=radar_dir(k);let vertex=dir*radius;let anchor=dir*(radius+gap);
        let min=anchor-egui::vec2(if k==0{label.x*0.5}else if k<4{0.0}else{label.x},if k==0{label.y}else{label.y*0.5});
        bounds=bounds.union(Rect::from_min_size(pos2(min.x,min.y),*label));
        bounds=bounds.union(Rect::from_min_max(pos2(vertex.x,vertex.y),pos2(vertex.x,vertex.y)));
    }
    bounds
}
fn overview_radar_geometry(width:f32,height:f32,factor:f32,labels:&[Vec2;7])->(f32,f32,f32){
    // Previous radius is the reference for the requested ~20% enlargement.
    let mut old_radius=(height*0.5-8.0).min(width*0.5-8.0);
    for (k,label) in labels.iter().enumerate(){
        let dir=radar_dir(k);let (x,y)=(dir.x.abs(),dir.y.abs());
        if x>0.0001{old_radius=old_radius.min((width*0.5-label.x-8.0)/x-13.0*factor);}
        if y>0.0001{old_radius=old_radius.min((height*0.5-label.y*(if k==0{1.0}else{0.5})-8.0)/y-13.0*factor);}
    }
    let gap=5.0*factor;
    let pad=OVERVIEW_RADAR_PADDING;
    let fits=|radius:f32|{let b=overview_radar_bounds(radius,gap,labels);b.left()>=-width*0.5+pad&&b.right()<=width*0.5-pad&&b.height()<=height-2.0*pad};
    let mut low=0.0;let mut high=(old_radius.max(1.0)*OVERVIEW_RADAR_GROWTH).max(1.0);
    // Largest feasible radius up to the requested size, without moving x.
    if fits(high){low=high;}else{for _ in 0..20{let mid=(low+high)*0.5;if fits(mid){low=mid;}else{high=mid;}}}
    let radius=low.max(1.0);let b=overview_radar_bounds(radius,gap,labels);
    // Center the labeled silhouette, then use up to 18pt of spare space
    // above it to reduce the visual distance from the Skill Profile heading.
    let lift=((height-2.0*pad-b.height())*0.5).clamp(0.0,18.0);
    (radius,-b.center().y-lift,gap)
}
pub(super) fn overview_radar(ui:&mut Ui,t:&Theme,r:Option<[f32;8]>,height:f32){
    let width=ui.available_width().max(1.0);
    let (rect,response)=ui.allocate_exact_size(Vec2::new(width,height),Sense::hover());
    if width<180.0{return;}
    let factor=(width/RADAR_WIDTH).min(height/CHART_HEIGHT).min(CHART_SCALE).max(0.01);
    let p=ui.painter_at(rect);
    let labels=std::array::from_fn(|k|p.layout_no_wrap(SKILLSETS[k+1].into(),FontId::proportional(11.0*factor),t.text).size());
    let (radius,shift,gap)=overview_radar_geometry(width,height,factor,&labels);
    let center=rect.center()+egui::vec2(0.0,shift);
    paint_radar(ui,t,r,None,factor,rect,response,radius,center,gap);
}
fn paint_radar(ui:&Ui,t:&Theme,r:Option<[f32;8]>,previous:Option<[f32;8]>,factor:f32,rect:Rect,response:egui::Response,radius:f32,center:egui::Pos2,label_gap:f32){
    let p=ui.painter_at(rect);
    let scale=r.as_ref().map_or(5.0,axis).max(previous.as_ref().map_or(5.0,axis));
    let dir=radar_dir;
    let point=|k:usize,f:f32|center+dir(k)*radius*f;
    for j in 1..=5{let f=j as f32/5.0;let mut pts=(0..7).map(|k|point(k,f)).collect::<Vec<_>>();pts.push(pts[0]);p.add(Shape::line(pts,Stroke::new(0.8_f32*factor,t.border)));p.text(point(0,f)+egui::vec2(4.0*factor,0.0),Align2::LEFT_CENTER,format!("{:.0}",scale*f),FontId::proportional(9.0*factor),t.muted);}
    for k in 0..7{p.line_segment([center,point(k,1.0)],Stroke::new(0.8_f32*factor,t.border));let anchor=point(k,1.0)+dir(k)*label_gap;let align=if k==0{Align2::CENTER_BOTTOM}else if k<4{Align2::LEFT_CENTER}else{Align2::RIGHT_CENTER};p.text(anchor,align,SKILLSETS[k+1],FontId::proportional(11.0*factor),t.text);}
    if let Some(v)=previous{
        let pts=(0..7).map(|k|point(k,(v[k+1]/scale).clamp(0.0,1.0))).collect::<Vec<_>>();
        let c=t.muted;let fill=Color32::from_rgba_unmultiplied(c.r(),c.g(),c.b(),24);
        for k in 0..7{let a=pts[k];let b=pts[(k+1)%7];p.add(Shape::convex_polygon(vec![center,a,b],fill,Stroke::NONE));
            let len=a.distance(b);if len>0.0{let d=(b-a)/len;let mut i=0.0;while i<len{p.line_segment([a+d*i,a+d*(i+4.0*factor).min(len)],Stroke::new(1.3_f32*factor,c));i+=7.0*factor;}}
        }
    }
    if let Some(v)=r{let mut pts=(0..7).map(|k|point(k,(v[k+1]/scale).clamp(0.0,1.0))).collect::<Vec<_>>();let fill=Color32::from_rgba_unmultiplied(t.accent.r(),t.accent.g(),t.accent.b(),52);
        for k in 0..7{p.add(Shape::convex_polygon(vec![center,pts[k],pts[(k+1)%7]],fill,Stroke::NONE));}
        for &pt in &pts{p.circle_filled(pt,2.5*factor,t.accent);}pts.push(pts[0]);p.add(Shape::line(pts,Stroke::new(1.7_f32*factor,t.accent)));
        response.on_hover_text((1..8).map(|k|if let Some(old)=previous{format!("{}: {:.2} (previous {:.2})",SKILLSETS[k],v[k],old[k])}else{format!("{}: {:.2}",SKILLSETS[k],v[k])}).collect::<Vec<_>>().join("\n"));
    }else{p.text(center,Align2::CENTER_CENTER,"—",FontId::proportional(22.0),t.muted);}
}
fn skill_bars(ui:&mut Ui,t:&Theme,r:Option<[f32;8]>,factor:f32){
    heading(ui,t,"Skillset Rating");let scale=r.as_ref().map_or(5.0,axis);
    let row_height=((CHART_HEIGHT*factor-6.0*ui.spacing().item_spacing.y)/7.0).max(26.0);
    for (k,label) in SKILLSETS.iter().enumerate().skip(1){let (rect,_)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0),row_height),Sense::hover());let p=ui.painter_at(rect);
        p.text(rect.left_top(),Align2::LEFT_TOP,*label,FontId::proportional(13.0*factor),t.text);
        p.text(rect.right_top(),Align2::RIGHT_TOP,value(r.map(|v|v[k])),FontId::proportional(13.0*factor),t.text);
        let track=Rect::from_min_max(pos2(rect.left(),rect.bottom()-11.0*factor),pos2(rect.right(),rect.bottom()-4.0*factor));p.rect_filled(track,0,t.surface);
        if let Some(v)=r{p.rect_filled(Rect::from_min_size(track.min,Vec2::new(track.width()*(v[k]/scale).clamp(0.0,1.0),track.height())),0,t.accent);}
    }
}
// Use the same fixed Painter anchors for header and rows, as on Scores.
#[derive(Clone,Copy,Debug)]
struct PerformanceColumns{title_right:f32,cell_width:f32,rate:Option<f32>,msd:Option<f32>,accuracy:Option<f32>,ssr:f32}
fn performance_columns(rect:Rect)->PerformanceColumns{
    let w=rect.width().max(0.0);
    let wide=w>=520.0;let compact=w<300.0;
    let count=if wide{4}else if compact{1}else{2};
    let cell_width=(w*0.65/count as f32).min(104.0);
    let mut x=rect.right()-(w*0.04).min(12.0);
    let mut take=||{let at=x-cell_width*0.5;x-=cell_width;at};
    let ssr=take();let accuracy=(!compact).then(&mut take);
    let msd=wide.then(&mut take);let rate=wide.then(&mut take);
    PerformanceColumns{title_right:(x-8.0).max(rect.left()),cell_width,rate,msd,accuracy,ssr}
}
fn performance_metric_clip(rect:Rect,c:PerformanceColumns,x:f32)->Rect{
    let half=c.cell_width*0.5;let pad=2.0_f32.min(half);
    Rect::from_min_max(pos2(x-half+pad,rect.top()),pos2(x+half-pad,rect.bottom()))
}
fn performance_title_clip(rect:Rect,c:PerformanceColumns)->Rect{
    let left=(rect.left()+12.0).min(c.title_right);
    Rect::from_min_max(pos2(left,rect.top()),pos2((c.title_right-10.0).max(left),rect.bottom()))
}
fn performances(ui:&mut Ui,t:&Theme,rows:&[Rated],skill:usize,menu:&mut Menu<Action>,frame:&NavFrame){
    if rows.is_empty(){ui.label("No rated performances");return;}
    let width=ui.available_width().max(1.0);
    let spacing=ui.spacing().item_spacing.y;ui.spacing_mut().item_spacing.y=0.0;
    let (header,_)=ui.allocate_exact_size(Vec2::new(width,26.0),Sense::hover());
    let c=performance_columns(header);let p=ui.painter_at(header);let clip=performance_title_clip(header,c);
    p.with_clip_rect(clip).text(pos2(clip.left(),header.center().y),Align2::LEFT_CENTER,"SONG",FontId::proportional(12.0),t.muted);
    for (x,label) in [(c.rate,"RATE"),(c.msd,"MSD"),(c.accuracy,"WIFE3"),(Some(c.ssr),"SSR")]{
        if let Some(x)=x{p.with_clip_rect(performance_metric_clip(header,c,x)).text(pos2(x,header.center().y),Align2::CENTER_CENTER,label,FontId::proportional(12.0),t.muted);}
    }
    for (i,r) in rows.iter().enumerate(){
        menu.row(nm::LIST);
        let (rect,allocation)=ui.allocate_exact_size(Vec2::new(width,58.0),Sense::hover());
        let res=ui.interact(rect,allocation.id.with("body"),Sense::click());
        let p=ui.painter_at(rect);let c=performance_columns(rect);
        p.rect_filled(rect,0,if ui.rect_contains_pointer(rect){t.hover}else{t.background});
        let clip=performance_title_clip(rect,c);let text=p.with_clip_rect(clip);
        text.text(pos2(clip.left(),rect.top()+10.0),Align2::LEFT_TOP,if r.title.is_empty(){"Untitled"}else{&r.title},FontId::proportional(16.0),t.text);
        text.text(pos2(clip.left(),rect.top()+32.0),Align2::LEFT_TOP,&r.artist,FontId::proportional(12.0),t.muted);
        let metric=|x:Option<f32>,value:&str,color|{if let Some(x)=x{p.with_clip_rect(performance_metric_clip(rect,c,x)).text(pos2(x,rect.center().y),Align2::CENTER_CENTER,value,FontId::proportional(14.0),color);}};
        metric(c.rate,&format!("{:.2}×",r.rate),t.muted);
        metric(c.msd,&r.msd.map_or("—".into(),|v|format!("{v:.2}")),t.muted);
        metric(c.accuracy,&format!("{:.2}%",r.accuracy),t.text);
        metric(Some(c.ssr),&format!("{:.2}",r.values[skill]),t.accent);
        if i>0{let y=rect.top()+0.5;p.line_segment([pos2(rect.left(),y),pos2(rect.right(),y)],Stroke::new(1.0_f32,t.border));}
        let res=res.on_hover_text(format!("{}\n{}\n{:.2}× · MSD {} · {:.2}%\n{} SSR {:.2}\nOpen recorded results",r.title,r.artist,r.rate,r.msd.map_or("—".into(),|v|format!("{v:.2}")),r.accuracy,SKILLSETS[skill],r.values[skill]));
        track(menu,frame,ui,t,nm::LIST,Action::Recorded(r.id),&res);
    }
    ui.spacing_mut().item_spacing.y=spacing;
}
pub(super) fn centered_chart(ui:&mut Ui,width:f32,draw:impl FnOnce(&mut Ui)){
    let offset=((ui.available_width()-width)*0.5).max(0.0);
    ui.horizontal_top(|ui|{
        let spacing=ui.spacing().item_spacing.x;ui.spacing_mut().item_spacing.x=0.0;
        ui.add_space(offset);
        ui.allocate_ui_with_layout(Vec2::new(width,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{
            ui.spacing_mut().item_spacing.x=spacing;ui.set_width(width);draw(ui);
        });
    });
}
fn skill_charts(ui:&mut Ui,t:&Theme,r:Option<[f32;8]>){
    let width=ui.available_width().max(1.0);
    if let Some(factor)=pair_scale(width){
        let left=RADAR_WIDTH*factor;let right=BARS_WIDTH*factor;
        let group=left+CHART_GAP+right;
        centered_chart(ui,group,|ui|{
            ui.horizontal_top(|ui|{
                let spacing=ui.spacing().item_spacing.x;ui.spacing_mut().item_spacing.x=CHART_GAP;
                ui.allocate_ui_with_layout(Vec2::new(left,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{ui.spacing_mut().item_spacing.x=spacing;ui.set_width(left);radar(ui,t,r,factor);});
                ui.allocate_ui_with_layout(Vec2::new(right,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{ui.spacing_mut().item_spacing.x=spacing;ui.set_width(right);skill_bars(ui,t,r,factor);});
            });
        });
    }else{
        let factor=(width/RADAR_WIDTH).min(CHART_SCALE);
        centered_chart(ui,RADAR_WIDTH*factor,|ui|radar(ui,t,r,factor));
        let factor=(width/BARS_WIDTH).min(CHART_SCALE);
        centered_chart(ui,BARS_WIDTH*factor,|ui|skill_bars(ui,t,r,factor));
    }
}
pub(super) fn draw(ui:&mut Ui,t:&Theme,ratings:Option<&Result<Ratings,String>>,skill:usize,running:bool,error:Option<&str>,menu:&mut Menu<Action>,frame:&NavFrame){
    let Some(Ok(r))=ratings else{ui.label("Ratings unavailable").on_hover_text(ratings.and_then(|r|r.as_ref().err()).map(String::as_str).unwrap_or("No score database"));return;};
    let metrics=[("Player Rating",value(r.player.map(|v|v[0])),coverage(Some(r),running,true)),("Peak SSR",value(r.peak),coverage(Some(r),running,false)),("Rated Charts",r.charts.to_string(),format!("{} / {} eligible scores rated in selected range",r.rated,r.eligible))];
    let n=if ui.available_width()>=560.0{3}else if ui.available_width()>=360.0{2}else{1};for chunk in metrics.chunks(n){ui.columns(n,|cols|{for (col,(label,val,tip)) in cols.iter_mut().zip(chunk){tile(col,t,label,val,tip.clone());}});}
    if running{ui.horizontal(|ui|{ui.spinner();ui.label("Calculating ratings…");});}else if let Some(error)=error{ui.colored_label(t.warning,"Rating calculation incomplete").on_hover_text(error);}
    skill_charts(ui,t,r.player);
    heading(ui,t,"Top Performances");menu.row(nm::ACTIONS);ui.horizontal_wrapped(|ui|{for (k,name) in SKILLSETS.iter().enumerate(){let res=ui.add(egui::Button::new(*name).selected(skill==k).corner_radius(0));track(menu,frame,ui,t,nm::ACTIONS,Action::Skill(k),&res);}});
    performances(ui,t,&r.top[skill],skill,menu,frame);
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn overview_radar_fits_labels_and_grows(){
        for width in [320.0_f32,360.0,400.0,454.4,600.0]{for height in [280.0_f32,320.0,380.0,420.0]{
            let factor=(width/RADAR_WIDTH).min(height/CHART_HEIGHT).min(CHART_SCALE);
            let labels=[35.0,75.0,66.0,44.0,58.0,54.0,53.0].map(|w|Vec2::new(w*factor,14.0*factor));
            let (radius,shift,gap)=overview_radar_geometry(width,height,factor,&labels);
            let b=overview_radar_bounds(radius,gap,&labels);
            assert!(radius>1.0);assert!(b.left()>=-width*0.5+OVERVIEW_RADAR_PADDING-0.01&&b.right()<=width*0.5-OVERVIEW_RADAR_PADDING+0.01);
            assert!(b.top()+shift>=-height*0.5+OVERVIEW_RADAR_PADDING-0.01&&b.bottom()+shift<=height*0.5-OVERVIEW_RADAR_PADDING+0.01);
            let mut old=(height*0.5-8.0).min(width*0.5-8.0);
            for (k,label) in labels.iter().enumerate(){let d=radar_dir(k);if d.x.abs()>0.0001{old=old.min((width*0.5-label.x-8.0)/d.x.abs()-13.0*factor);}if d.y.abs()>0.0001{old=old.min((height*0.5-label.y*(if k==0{1.0}else{0.5})-8.0)/d.y.abs()-13.0*factor);}}
            assert!(radius>=old-0.01&&radius<=old*OVERVIEW_RADAR_GROWTH+0.01);
        }}
    }
    #[test]fn scale_covers_every_skill(){assert_eq!(axis(&[0.0;8]),5.0);assert_eq!(axis(&[7.0,9.0,5.0,2.0,4.0,3.0,7.0,5.0]),10.0);assert_eq!(axis(&[100.0;8]),100.0);}
    #[test]fn chart_pair_centered_and_bounded(){
        assert_eq!(pair_scale(719.0),None);assert_eq!(pair_scale(720.0),Some(1.0));
        assert_eq!(pair_scale(1050.0),Some(1.5));assert_eq!(pair_scale(1545.0),Some(2.25));assert_eq!(pair_scale(1800.0),Some(2.25));
        for width in 720..=2400{let w=width as f32;let f=pair_scale(w).unwrap();let group=(RADAR_WIDTH+BARS_WIDTH)*f+CHART_GAP;let offset=(w-group)*0.5;assert!(group<=w+0.001);assert!((offset+group*0.5-w*0.5).abs()<0.001);}
    }
    #[test]fn performance_header_and_body_share_anchors(){
        for w in [1.0,160.0,299.0,300.0,519.0,520.0,740.0,1920.0]{
            let header=Rect::from_min_size(pos2(21.0,0.0),Vec2::new(w,26.0));let body=Rect::from_min_size(pos2(21.0,26.0),Vec2::new(w,58.0));
            let h=performance_columns(header);let b=performance_columns(body);
            assert_eq!((h.rate,h.msd,h.accuracy,h.ssr,h.title_right),(b.rate,b.msd,b.accuracy,b.ssr,b.title_right));
            let mut last=h.title_right;
            for x in [h.rate,h.msd,h.accuracy,Some(h.ssr)].into_iter().flatten(){let clip=performance_metric_clip(header,h,x);assert!(clip.left()>=last-0.001&&clip.right()<=header.right()+0.001);last=clip.right();}
        }
    }
}
