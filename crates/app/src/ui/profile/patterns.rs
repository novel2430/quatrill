//! Cached pattern statistics only. No chart loading or score analysis in the painter.
use super::*;
use crate::analytics::patterns::{Metrics, Stats, MAX_BUCKET};
use egui::Color32;
use quatrill_core::patterns::Pattern;

const LOW_SAMPLE: u64 = 30;
const SPLIT_GAP: f32 = 28.0;
const LEFT_MIN: f32 = 450.0;
const RIGHT_MIN: f32 = 350.0;
const JUDGMENTS: [&str; 6] = ["Marvelous", "Perfect", "Great", "Good", "Bad", "Miss"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Metric { #[default] Accuracy, Miss, Deviation }
impl Metric {
    const ALL: [Self; 3] = [Self::Accuracy, Self::Miss, Self::Deviation];
    pub(super) fn label(self) -> &'static str {
        match self { Self::Accuracy => "Accuracy", Self::Miss => "Miss %", Self::Deviation => "Deviation" }
    }
    fn value(self, m: &Metrics) -> Option<f64> {
        match self { Self::Accuracy => m.accuracy(), Self::Miss => m.miss_pct(), Self::Deviation => m.deviation_ms() }
            .filter(|v| v.is_finite())
    }
    fn unit(self) -> &'static str { if self == Self::Deviation { " ms" } else { "%" } }
}

pub(super) struct State {
    pub selected: usize,
    pub metric: Metric,
    pub compare_metric: Metric,
    pub compare: [bool; 10],
    split: f32,
}
impl Default for State {
    fn default() -> Self {
        Self { selected: 0, metric: Metric::Accuracy, compare_metric: Metric::Accuracy,
            compare: [true,true,true,false,false,false,false,false,false,false], split: 0.45 }
    }
}
fn split_width(width: f32, fraction: f32) -> Option<(f32, f32)> {
    let available = width - SPLIT_GAP;
    if available < LEFT_MIN + RIGHT_MIN { return None; }
    let left = (available * fraction).clamp(LEFT_MIN, available - RIGHT_MIN);
    Some((left, available - left))
}
fn fmt(v: Option<f64>, unit: &str) -> String { v.filter(|v| v.is_finite()).map_or("—".into(), |v| format!("{v:.2}{unit}")) }
fn offset(m: &Metrics) -> String { m.mean_offset_ms().filter(|v| v.is_finite()).map_or("—".into(), |v| format!("{v:+.2} ms")) }
fn coverage(s: &PatternSummary) -> String {
    format!("{} / {} eligible scores analyzed\n{} pending · {} rejected",s.analyzed,s.eligible,s.pending,s.rejected)
}
fn bucket_label(k: u32) -> String { if k == MAX_BUCKET { format!("{k}+") } else { format!("{k}–{}",k+1) } }

// All rows and the header use identical normalized columns, with clipped cells.
fn cell_rect(rect: Rect, edges: &[f32], k: usize) -> Rect {
    let a = rect.left() + rect.width() * edges[k];
    let b = rect.left() + rect.width() * edges[k+1];
    let pad = 5.0_f32.min((b-a)*0.5);
    Rect::from_min_max(pos2(a+pad,rect.top()),pos2(b-pad,rect.bottom()))
}
pub(super) fn cells(ui: &Ui, t: &Theme, rect: Rect, edges: &[f32], values: &[&str], header: bool) {
    let p = ui.painter_at(rect);
    for (k,value) in values.iter().enumerate() {
        let clip = cell_rect(rect,edges,k);
        let (x,align) = if k==0 {(clip.left(),Align2::LEFT_CENTER)} else {(clip.center().x,Align2::CENTER_CENTER)};
        p.with_clip_rect(clip).text(pos2(x,rect.center().y),align,*value,
            FontId::proportional(if header {12.0} else {14.0}),
            if header {t.muted} else {t.text});
    }
}
pub(super) fn separator(ui: &Ui,t: &Theme,rect: Rect) {
    ui.painter_at(rect).line_segment([rect.left_top(),rect.right_top()],Stroke::new(1.0_f32,t.border));
}
const PATTERN_EDGES: [f32; 6] = [0.0,0.25,0.44,0.67,0.82,1.0];
fn overview_table(ui: &mut Ui,t: &Theme,s: &PatternSummary,selected: usize,menu: &mut Menu<Action>,frame: &NavFrame) {
    heading(ui,t,"Pattern Overview");
    // Preserve every column on narrow windows instead of overlapping labels.
    if ui.available_width()<LEFT_MIN {
        egui::ScrollArea::horizontal().id_salt("patterns-table-x").auto_shrink([false,true]).show(ui,|ui|{
            ui.set_width(LEFT_MIN); table_body(ui,t,s,selected,menu,frame);
        });
    } else { table_body(ui,t,s,selected,menu,frame); }
}
fn table_body(ui: &mut Ui,t: &Theme,s: &PatternSummary,selected: usize,menu: &mut Menu<Action>,frame: &NavFrame) {
    let width=ui.available_width().max(1.0);
    let spacing=ui.spacing().item_spacing.y; ui.spacing_mut().item_spacing.y=0.0;
    let (rect,_)=ui.allocate_exact_size(Vec2::new(width,30.0),Sense::hover());
    cells(ui,t,rect,&PATTERN_EDGES,&["PATTERN","ACCURACY","MARVELOUS %","MISS %","NOTES"],true);
    for (k,pattern) in Pattern::ALL.iter().enumerate() {
        let m=&s.stats.patterns[k].total;
        menu.row(PATTERNS);
        let (rect,alloc)=ui.allocate_exact_size(Vec2::new(width,44.0),Sense::hover());
        let res=ui.interact(rect,alloc.id.with("pattern"),Sense::click());
        let p=ui.painter_at(rect);
        p.rect_filled(rect,0,if k==selected {t.selected} else if res.hovered(){t.hover}else{t.background});
        if k>0 {separator(ui,t,rect);}
        if k==selected {p.rect_filled(Rect::from_min_size(rect.min,Vec2::new(2.0,rect.height())),0,t.accent);}
        cells(ui,t,rect,&PATTERN_EDGES,&[pattern.name(),&fmt(m.accuracy(),"%"),&fmt(m.marvelous_pct(),"%"),&fmt(m.miss_pct(),"%"),&m.notes().to_string()],false);
        let res=res.on_hover_text(format!("{}\n{} notes\nMean RPS: {} · NPS: {}\n{}",pattern.name(),m.notes(),fmt(m.mean_rps(),""),fmt(m.mean_nps(),""),coverage(s)));
        track(menu,frame,ui,t,PATTERNS,Action::Pattern(k),&res);
    }
    ui.spacing_mut().item_spacing.y=spacing;
}
pub(super) fn tile(ui: &mut Ui,t: &Theme,label: &str,value: &str,tip: &str) {
    egui::Frame::NONE.fill(t.surface).inner_margin(egui::Margin::same(10)).show(ui,|ui|{
        ui.set_min_width(ui.available_width().max(0.0));
        ui.label(RichText::new(label).size(12.0).color(t.muted));
        ui.label(RichText::new(value).size(23.0).strong().color(t.text));
    }).response.on_hover_text(tip);
}
pub(super) fn judgment_colors(t: &Theme) -> [Color32;6] {
    // Gameplay's six judgment hues, darkened for contrast on light themes.
    let rgb=if t.dark {[[146,224,242],[241,219,148],[159,216,158],[180,175,232],[239,179,130],[242,129,129]]}
        else {[[49,123,145],[151,115,29],[60,119,64],[106,90,166],[171,91,41],[174,63,63]]};
    rgb.map(|[r,g,b]|Color32::from_rgb(r,g,b))
}
fn judgments(ui: &mut Ui,t: &Theme,m: &Metrics) {
    heading(ui,t,"Judgment Distribution");
    let colors=judgment_colors(t);
    let (rect,res)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(1.0),20.0),Sense::hover());
    let p=ui.painter_at(rect);p.rect_filled(rect,0,t.surface);
    let n=m.notes();
    if n>0 {
        let mut count=0;
        for (k,&v) in m.counts.iter().enumerate() {
            let a=rect.left()+rect.width()*(count as f64/n as f64) as f32;count+=v;
            let b=rect.left()+rect.width()*(count as f64/n as f64) as f32;
            if v>0{p.rect_filled(Rect::from_min_max(pos2(a,rect.top()),pos2(b,rect.bottom())),0,colors[k]);}
        }
    }
    let detail=|k:usize|format!("{}: {} · {}",JUDGMENTS[k],m.counts[k],fmt((n>0).then(||100.0*m.counts[k] as f64/n as f64),"%"));
    res.on_hover_text((0..6).map(|k|detail(k)).collect::<Vec<_>>().join("\n"));
    ui.horizontal_wrapped(|ui|{for k in 0..6 {
        ui.horizontal(|ui|{let (r,_)=ui.allocate_exact_size(Vec2::splat(10.0),Sense::hover());ui.painter_at(r).rect_filled(r,0,colors[k]);
            ui.label(RichText::new(JUDGMENTS[k]).size(12.0).color(t.text)).on_hover_text(detail(k));});
    }});
}
fn metric_controls(ui:&mut Ui,t:&Theme,metric:Metric,compare:bool,menu:&mut Menu<Action>,frame:&NavFrame) {
    let group=if compare{PATTERN_COMPARE}else{PATTERN_DETAIL};menu.row(group);
    ui.horizontal_wrapped(|ui|for v in Metric::ALL {
        let r=ui.add(egui::Button::new(v.label()).selected(metric==v).corner_radius(0));
        track(menu,frame,ui,t,group,Action::PatternMetric(compare,v),&r);
    });
}

#[derive(Clone, Copy)]
struct Point<'a> { pattern: usize, bucket: u32, value: f64, metrics: &'a Metrics }
fn points<'a>(s: &'a Stats, enabled: &[bool;10], metric: Metric) -> Vec<Point<'a>> {
    let mut out=Vec::new();
    for (k,stats) in s.patterns.iter().enumerate(){if enabled[k]{
        for b in &stats.buckets {if b.metrics.notes()>0 && b.lower_rps<=MAX_BUCKET {
            if let Some(value)=metric.value(&b.metrics){out.push(Point{pattern:k,bucket:b.lower_rps,value,metrics:&b.metrics});}
        }}
    }}
    out.sort_by_key(|p|(p.pattern,p.bucket));out
}
fn axis(metric: Metric, values: impl Iterator<Item=f64>) -> (f64,f64,f64) {
    let (mut lo,mut hi) = if metric==Metric::Accuracy{(90.0_f64,100.0_f64)}else{(0.0_f64,1.0_f64)};
    for v in values.filter(|v|v.is_finite()){lo=lo.min(v);hi=hi.max(v);}
    let raw=(hi-lo)/4.0;
    let base=10_f64.powf(raw.log10().floor());
    let step=[1.0,2.0,2.5,5.0,10.0].into_iter().map(|v|v*base).find(|v|*v>=raw).unwrap_or(base*10.0).max(0.1);
    ((lo/step).floor()*step,(hi/step).ceil()*step,step)
}
fn adjacent(a: Point<'_>, b: Point<'_>) -> bool { a.pattern==b.pattern && a.bucket.checked_add(1)==Some(b.bucket) }
fn sparse(p: Point<'_>)->bool{p.metrics.notes()<LOW_SAMPLE}
fn compare_colors(t:&Theme)->[Color32;10] {
    let rgb=if t.dark{[[130,185,221],[229,158,117],[138,203,155],[190,160,225],[225,202,114],[119,202,204],[226,151,184],[231,129,129],[169,182,121],[171,185,227]]}
        else{[[35,101,150],[156,75,28],[47,119,64],[108,69,162],[128,100,17],[29,119,122],[152,61,113],[170,55,55],[93,112,35],[82,90,156]]};
    rgb.map(|[r,g,b]|Color32::from_rgb(r,g,b))
}
fn plot(ui: &mut Ui,t: &Theme,s: &Stats,enabled: &[bool;10],metric: Metric,comparison: bool) {
    let pts=points(s,enabled,metric);
    let width=ui.available_width().max(1.0);
    let height=if comparison{300.0}else{220.0};
    let (rect,res)=ui.allocate_exact_size(Vec2::new(width,height),Sense::hover());
    let painter=ui.painter_at(rect);
    if pts.is_empty() || width<120.0 {
        painter.text(rect.center(),Align2::CENTER_CENTER,if pts.is_empty(){"No samples"}else{"—"},FontId::proportional(14.0),t.muted);return;
    }
    let area=Rect::from_min_max(rect.min+egui::vec2(64.0,10.0),rect.max-egui::vec2(12.0,42.0));
    let (lo,hi,step)=axis(metric,pts.iter().map(|p|p.value));
    let first=pts.iter().map(|p|p.bucket).min().unwrap_or(0);
    let last=pts.iter().map(|p|p.bucket).max().unwrap_or(first);
    let count=last-first+1;
    let x=|k:u32|area.left()+area.width()*(k-first) as f32/count as f32+area.width()/count as f32*0.5;
    let y=|v:f64|area.bottom()-area.height()*((v-lo)/(hi-lo)) as f32;
    for i in 0..=((hi-lo)/step).round() as u32 {
        let v=lo+f64::from(i)*step;let at=y(v);
        painter.line_segment([pos2(area.left(),at),pos2(area.right(),at)],Stroke::new(1.0_f32,t.border));
        painter.text(pos2(area.left()-5.0,at),Align2::RIGHT_CENTER,format!("{v:.precision$}{}",metric.unit(),precision=if step.fract().abs()>1e-6{2}else{0}),FontId::proportional(11.0),t.muted);
    }
    let stride=(count as f32*43.0/area.width()).ceil().max(1.0) as u32;
    for k in first..=last {if (k-first)%stride==0 {
        painter.text(pos2(x(k),area.bottom()+7.0),Align2::CENTER_TOP,bucket_label(k),FontId::proportional(11.0),t.muted);
    }}
    painter.text(pos2(area.center().x,rect.bottom()-3.0),Align2::CENTER_BOTTOM,"RPS",FontId::proportional(12.0),t.text);
    let colors=compare_colors(t);let color=|k:usize|if comparison{colors[k]}else{t.accent};
    let loc=|p:Point<'_>|pos2(x(p.bucket),y(p.value));
    // Connect only adjacent, existing buckets from the same pattern.
    for pair in pts.windows(2){if adjacent(pair[0],pair[1]){
        painter.line_segment([loc(pair[0]),loc(pair[1])],Stroke::new(1.8_f32,color(pair[0].pattern)));
    }}
    for &p in &pts {
        let at=loc(p);let c=color(p.pattern);
        if sparse(p){painter.circle_filled(at,3.5,t.background);painter.circle_stroke(at,3.5,Stroke::new(1.5_f32,c));}
        else{painter.circle_filled(at,3.2,c);}
    }
    if let Some(pos)=res.hover_pos(){
        if let Some(p)=pts.iter().min_by(|a,b|loc(**a).distance(pos).total_cmp(&loc(**b).distance(pos))).filter(|p|loc(**p).distance(pos)<=12.0){
            painter.circle_stroke(loc(*p),6.0,Stroke::new(1.0_f32,t.focus));
            let m=p.metrics;
            res.on_hover_text(format!("{} · {} RPS\n{}: {}\n{} notes{}\nAccuracy: {}\nMarvelous: {} · Miss: {}\nMean offset: {} · Deviation: {}\nMean RPS: {} · NPS: {}",Pattern::ALL[p.pattern].name(),bucket_label(p.bucket),metric.label(),fmt(Some(p.value),metric.unit()),m.notes(),if sparse(*p){" (low sample)"}else{""},fmt(m.accuracy(),"%"),fmt(m.marvelous_pct(),"%"),fmt(m.miss_pct(),"%"),offset(m),fmt(m.deviation_ms()," ms"),fmt(m.mean_rps(),""),fmt(m.mean_nps(),"")));
        }
    }
}
fn details(ui:&mut Ui,t:&Theme,s:&PatternSummary,state:&State,menu:&mut Menu<Action>,frame:&NavFrame){
    let k=state.selected;let m=&s.stats.patterns[k].total;
    heading(ui,t,Pattern::ALL[k].name());
    let tip=coverage(s);
    let tiles=[("Accuracy",fmt(m.accuracy(),"%")),("Notes",m.notes().to_string()),("Mean Offset",offset(m)),("Deviation",fmt(m.deviation_ms()," ms"))];
    let n=if ui.available_width()>=280.0{2}else{1};
    for row in tiles.chunks(n){ui.columns(n,|cols|for (col,(label,value)) in cols.iter_mut().zip(row){tile(col,t,label,value,&tip);});}
    judgments(ui,t,m);
    heading(ui,t,"Speed vs. Performance");metric_controls(ui,t,state.metric,false,menu,frame);
    let mut enabled=[false;10];enabled[k]=true;plot(ui,t,&s.stats,&enabled,state.metric,false);
}
fn comparison(ui:&mut Ui,t:&Theme,s:&PatternSummary,state:&State,menu:&mut Menu<Action>,frame:&NavFrame){
    heading(ui,t,"Pattern Comparison");metric_controls(ui,t,state.compare_metric,true,menu,frame);
    let colors=compare_colors(t);menu.row(PATTERN_COMPARE);
    ui.horizontal_wrapped(|ui|for (k,pattern) in Pattern::ALL.iter().enumerate(){
        let label=RichText::new(pattern.name()).color(if state.compare[k]{colors[k]}else{t.muted});
        let r=ui.add(egui::Button::new(label).selected(state.compare[k]).corner_radius(0));
        track(menu,frame,ui,t,PATTERN_COMPARE,Action::PatternCompare(k),&r);
    });
    // Extra breathing room after the wrapped controls, before the plot.
    ui.add_space(9.0);
    plot(ui,t,&s.stats,&state.compare,state.compare_metric,true);
}
fn specials(ui:&mut Ui,t:&Theme,s:&PatternSummary){
    heading(ui,t,"Special Notes");
    let width=ui.available_width().max(1.0);let edges=[0.0,0.28,0.52,0.76,1.0];
    let spacing=ui.spacing().item_spacing.y;ui.spacing_mut().item_spacing.y=0.0;
    let (rect,_)=ui.allocate_exact_size(Vec2::new(width,30.0),Sense::hover());
    cells(ui,t,rect,&edges,&["TYPE","SUCCESS","FAILURE","SUCCESS %"],true);
    for (k,(name,m)) in ["Hold","Roll","Mine","Lift"].into_iter().zip(&s.stats.special).enumerate(){
        let (rect,res)=ui.allocate_exact_size(Vec2::new(width,40.0),Sense::hover());
        if k>0{separator(ui,t,rect);}
        let n=m.success+m.failure;
        cells(ui,t,rect,&edges,&[name,&m.success.to_string(),&m.failure.to_string(),&fmt((n>0).then(||100.0*m.success as f64/n as f64),"%")],false);
        res.on_hover_text(match k{0|1=>"Held / Dropped",2=>"Avoided / Hit",_=>"Hit / Miss"});
    }
    ui.spacing_mut().item_spacing.y=spacing;
}
pub(super) fn draw(ui:&mut Ui,t:&Theme,summary:Option<&Result<PatternSummary,String>>,state:&mut State,running:bool,menu:&mut Menu<Action>,frame:&NavFrame){
    let Some(Ok(s))=summary else{ui.label("Pattern analysis unavailable").on_hover_text(summary.and_then(|r|r.as_ref().err()).map(String::as_str).unwrap_or("No score database"));return;};
    if s.pending>0 && running {ui.horizontal(|ui|{ui.spinner();ui.label("Analyzing patterns…").on_hover_text(coverage(s));});}
    else if s.pending>0 || s.rejected>0 {ui.colored_label(t.warning,"Pattern data incomplete").on_hover_text(coverage(s));}
    let width=ui.available_width();
    if let Some((left,right))=split_width(width,state.split){
        ui.horizontal_top(|ui|{
            let spacing=ui.spacing().item_spacing.x;ui.spacing_mut().item_spacing.x=0.0;
            let body_height=ui.allocate_ui_with_layout(Vec2::new(left,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{
                ui.spacing_mut().item_spacing.x=spacing;ui.set_width(left);
                overview_table(ui,t,s,state.selected,menu,frame);
            }).response.rect.height();
            let (rect,res)=ui.allocate_exact_size(Vec2::new(SPLIT_GAP,body_height.max(100.0)),Sense::drag());
            let x=rect.center().x;ui.painter_at(rect).line_segment([pos2(x,rect.top()+12.0),pos2(x,rect.bottom())],Stroke::new(1.0_f32,if res.hovered()||res.dragged(){t.accent}else{t.border}));
            let dragged=res.dragged();res.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if dragged{let dx=ui.input(|i|i.pointer.delta().x);state.split=((left+dx)/(width-SPLIT_GAP)).clamp(0.0,1.0);}
            ui.allocate_ui_with_layout(Vec2::new(right,0.0),egui::Layout::top_down(egui::Align::Min),|ui|{
                ui.spacing_mut().item_spacing.x=spacing;ui.set_width(right);details(ui,t,s,state,menu,frame);
            });
        });
    }else{overview_table(ui,t,s,state.selected,menu,frame);details(ui,t,s,state,menu,frame);}
    ui.add_space(12.0);comparison(ui,t,s,state,menu,frame);specials(ui,t,s);
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn split_fits_and_clamps(){
        assert_eq!(split_width(827.0,0.45),None);
        for w in 828..=2600{for f in [0.0,0.2,0.45,0.8,1.0]{let(l,r)=split_width(w as f32,f).unwrap();assert!(l>=LEFT_MIN&&r>=RIGHT_MIN);assert!((l+r+SPLIT_GAP-w as f32).abs()<0.001);}}
    }
    #[test] fn table_cells_share_anchors(){
        for w in [450.0,600.0,1000.0]{let a=Rect::from_min_size(pos2(20.0,0.0),Vec2::new(w,30.0));let b=Rect::from_min_size(pos2(20.0,30.0),Vec2::new(w,44.0));
            for k in 0..5{let x=cell_rect(a,&PATTERN_EDGES,k);let y=cell_rect(b,&PATTERN_EDGES,k);assert_eq!(x.left(),y.left());assert_eq!(x.center().x,y.center().x);if k>0{assert!(cell_rect(a,&PATTERN_EDGES,k-1).right()<=x.left());}}}
    }
    #[test] fn axis_keeps_negative_accuracy_and_constant_series(){
        for (metric,vals) in [(Metric::Accuracy,vec![-13.217,99.0]),(Metric::Accuracy,vec![100.0]),(Metric::Miss,vec![0.0]),(Metric::Deviation,vec![0.0,42.0])]{let(lo,hi,step)=axis(metric,vals.iter().copied());assert!(hi>lo&&step>0.0&&vals.iter().all(|v|*v>=lo&&*v<=hi));}
    }
    #[test] fn gaps_and_sparse_buckets(){
        let mut m=Metrics::default();m.counts[0]=29;let p=Point{pattern:0,bucket:2,value:100.0,metrics:&m};assert!(sparse(p));assert!(adjacent(p,Point{bucket:3,..p}));assert!(!adjacent(p,Point{bucket:4,..p}));assert!(!adjacent(p,Point{pattern:1,bucket:3,..p}));
        let mut m=Metrics::default();m.counts[0]=30;assert!(!sparse(Point{metrics:&m,..p}));
        assert!(points(&Stats::default(),&[true;10],Metric::Accuracy).is_empty());assert_eq!(bucket_label(MAX_BUCKET),"30+");
    }
}
