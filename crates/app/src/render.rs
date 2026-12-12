use egui_sdl3::sdl3::{pixels::Color, rect::Rect, render::{BlendMode, Canvas, FRect}, video::Window};
use quatrill_content::LoadedChart;
use crate::feedback::{Feedback,VISUAL_REFERENCE,visual_gain};
use crate::{scroll::ScrollIndex,ui::gameplay::{Coloring,DEFAULT_FIELD_WIDTH,DEFAULT_FIELD_OPACITY,beat_color_index}};
use serde::{Deserialize,Serialize};
use quatrill_core::{LaneState, note_y, pulse, chart::NoteKind, judgment::{Engine,State}};

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Style { Arrow, Circle, Block }
#[derive(Debug)]
pub struct Settings {
    pub style: Style,
    pub production: bool,
    pub coloring: Coloring,
    pub lane_colors: [[u8;3];4],
    pub beat_colors: [[u8;3];5],
    pub key_labels: [String;4],
    pub speed: f32,
    pub xmod: bool,
    pub x_multiplier: f32,
    pub density: f32,
    pub width: f32,
    pub opacity: f32,
    pub intensity: f32,
    pub reverse: bool,
    pub animate: bool,
    pub fps_limit: u32,
    pub vsync: bool,
}
impl Default for Settings {
    fn default() -> Self { Self {style: Style::Block, production:false, coloring:Coloring::Lane, lane_colors:[[112,190,235],[173,151,232],[112,190,235],[231,151,167]], beat_colors:[[232,119,119],[117,167,235],[170,214,126],[228,199,111],[188,155,232]], key_labels:["D","F","J","K"].map(str::to_owned), speed: 550.0, xmod:false, x_multiplier:2.0, density: 8.0, width: DEFAULT_FIELD_WIDTH, opacity: DEFAULT_FIELD_OPACITY, intensity: VISUAL_REFERENCE, reverse: false, animate: true, fps_limit: 0, vsync: true} }
}

fn fill(c: &mut Canvas<Window>, x:f32,y:f32,w:f32,h:f32,color:Color) -> Result<(),String> {
    if w <= 0.0 || h <= 0.0 { return Ok(()); }
    c.set_draw_color(color); c.fill_rect(FRect::new(x,y,w,h)).map_err(|e|e.to_string())
}
fn outline(c:&mut Canvas<Window>, x:f32,y:f32,w:f32,h:f32,color:Color) -> Result<(),String> {
    c.set_draw_color(color); c.draw_rect(FRect::new(x,y,w,h)).map_err(|e|e.to_string())
}
fn shape(c:&mut Canvas<Window>,style:Style,lane:usize,x:f32,y:f32,size:f32,color:Color) -> Result<(),String> {
    c.set_draw_color(color);
    match style {
        Style::Block => fill(c,x-size*0.5,y-size*0.16,size,size*0.32,color),
        Style::Circle => {
            let mut rows = [FRect::new(0.0,0.0,1.0,1.0); 24];
            let r=size*0.46;
            for (i,row) in rows.iter_mut().enumerate() {
                let t=(i as f32+0.5)/24.0*2.0-1.0;
                let w=(1.0-t*t).sqrt()*r;
                *row=FRect::new(x-w,y-r+i as f32*2.0*r/24.0,2.0*w,2.0*r/24.0+0.15);
            }
            c.fill_rects(&rows).map_err(|e|e.to_string())
        }
        Style::Arrow => {
            // 12 strips for the triangular head and one for the stem. Rotate by lane.
            let mut rows=[FRect::new(0.0,0.0,1.0,1.0);13];
            let mut part=|i:usize,dx:f32,dy:f32,w:f32,h:f32| {
                let (dx,dy,w,h)=match lane {0=>(dy,-dx,h,w),1=>(-dx,-dy,w,h),2=>(dx,dy,w,h),_=>(-dy,dx,h,w)};
                rows[i]=FRect::new(x+dx-w/2.0,y+dy-h/2.0,w,h);
            };
            for i in 0..12 { let t=(i as f32+0.5)/12.0; part(i,0.0,(-0.47+t*0.55)*size,t*size,0.55*size/12.0+0.2); }
            part(12,0.0,size*0.24,size*0.39,size*0.43);
            c.fill_rects(&rows).map_err(|e|e.to_string())
        }
    }
}

pub fn draw(c:&mut Canvas<Window>,s:&Settings,lanes:&LaneState,seconds:f64,now:u64,chart:Option<(&LoadedChart,&ScrollIndex)>,rate:f64,game:Option<(&Engine,&Feedback)>,feedback_active:bool) -> Result<(),String> {
    // egui may change viewport, clip and blend state. Reset before the game pass.
    c.set_viewport(None::<Rect>);
    c.set_clip_rect(None::<Rect>);
    c.set_scale(1.0,1.0).map_err(|e|e.to_string())?;
    c.set_blend_mode(BlendMode::Blend);
    let (w,h)=c.output_size().map_err(|e|e.to_string())?;
    if w<4 || h<4 { return Ok(()); }
    let (w,h)=(w as f32,h as f32);
    // Center normal gameplay. Keep the right-side stage only in the diagnostic lab.
    let field=(w*s.width).min(w*0.55); let left=w*(if s.production{0.50}else{0.70})-field/2.0; let lane_w=field/4.0;
    let top=h*if s.production{0.12}else{0.045}; let bottom=h*if s.production{0.88}else{0.955}; let receptor=if s.reverse {h*if s.production{0.78}else{0.82}} else {h*if s.production{0.22}else{0.18}};
    let size=if s.production{(lane_w*0.68).min(h*0.15)}else{lane_w*0.68}; let px_scale=h/720.0;
    let palette=s.lane_colors.map(|[r,g,b]|Color::RGB(r,g,b));
    let beat_palette=s.beat_colors.map(|[r,g,b]|Color::RGB(r,g,b));
    let enhanced=feedback_active&&game.is_some_and(|(_,f)|f.mode.visual());
    let intensity=visual_gain(s.intensity);
    // Keep the original caps through the reference setting; allow extra
    // headroom above it, while still respecting the 8-bit alpha limit.
    let headroom=intensity.max(1.0);
    let alpha=|value:f32,cap:f32| value.min(cap*headroom).clamp(0.0,255.0) as u8;
    // Input pulse is independent of the judgment result and visual intensity.
    let input_pulse=|lane:usize|if feedback_active{pulse(now,lanes.0[lane].last_press_ns.or_else(||game.and_then(|(_,f)|f.auto_press[lane])),95.0)}else{0.0};
    let sustain=|lane:usize|feedback_active&&game.is_some_and(|(g,_)|match g.active_kind(lane){Some(NoteKind::Hold)=>g.key_down(lane),Some(NoteKind::Roll)=>true,_=>false});
    for lane in 0..4 {
        let x=left+lane_w*lane as f32;let state=lanes.0[lane];let cx=x+lane_w*0.5;
        fill(c,x+1.0,top,lane_w-2.0,bottom-top,Color::RGBA(4,8,15,(s.opacity*255.0) as u8))?;
        if feedback_active&&state.down {fill(c,x+1.0,top,lane_w-2.0,bottom-top,Color::RGBA(88,155,207,14))?;}
        if !enhanced||intensity==0.0{continue;}
        if sustain(lane){
            let a=(58.0*intensity) as u8;
            fill(c,x+2.0,top,2.0,bottom-top,Color::RGBA(136,218,222,a))?;
            fill(c,x+lane_w-4.0,top,2.0,bottom-top,Color::RGBA(136,218,222,a))?;
            fill(c,cx-size*0.55,receptor-size*0.55,size*1.10,size*1.10,Color::RGBA(136,218,222,(40.0*intensity) as u8))?;
        }
        if let Some(b)=game.and_then(|(_,f)|f.bursts[lane]){
            let e=b.envelope(now)*b.weight*intensity;
            if e<=0.0{continue;}
            let phase=b.phase(now);
            let (r,g,bl)=if b.mine{(246,93,86)}else if b.roll{(143,224,169)}else{(132,202,247)};
            // Low-alpha lane flash behind notes. Local afterglow is the same envelope.
            fill(c,x+1.0,top,lane_w-2.0,bottom-top,Color::RGBA(r,g,bl,alpha(e*38.0,48.0)))?;
            let radius=(size*(0.57+phase*0.20)).min(lane_w*0.47);
            let yr=(receptor-radius).max(top);let yb=(receptor+radius).min(bottom);
            fill(c,cx-radius,yr,radius*2.0,yb-yr,Color::RGBA(r,g,bl,alpha(e*84.0,108.0)))?;
            outline(c,cx-radius,yr,radius*2.0,yb-yr,Color::RGBA(r,g,bl,alpha(e*220.0,255.0)))?;
            // Compact bright core at the receptor, behind notes, rather than a stronger full-lane flash.
            let core=(size*0.46).min(radius);
            let core_top=(receptor-core*0.35).max(top);let core_bottom=(receptor+core*0.35).min(bottom);
            fill(c,cx-core,core_top,core*2.0,core_bottom-core_top,Color::RGBA(r,g,bl,alpha(e*128.0,150.0)))?;
            // At most four particles per lane, emitted away from incoming notes.
            let away=if s.reverse{1.0}else{-1.0};
            for i in 0..4 {
                let dx=if i%2==0{-1.0}else{1.0};
                let xx=cx+dx*size*(0.23+phase*(0.16+(i/2) as f32*0.07));
                let yy=receptor+away*size*(0.20+(i/2) as f32*0.20+phase*0.36);
                let d=(size*0.065).clamp(1.0,4.5);
                if xx-d>=x&&xx+d<=x+lane_w&&yy-d>=top&&yy+d<=bottom{
                    fill(c,xx-d*0.5,yy-d*0.5,d,d,Color::RGBA(r,g,bl,alpha(e*210.0,240.0)))?;
                }
            }
        }
    }
    // Synthetic time-based sequence: deterministic pattern, no chart parsing or judgment.
    let speed=s.speed*px_scale;
    if let Some((loaded,index))=chart {
        let chart=&loaded.chart;
        // C-style: constant pixels per real second at the selected playback rate.
        let scale=speed/rate.clamp(0.5,2.0) as f32;
        let span=h as f64/scale as f64;
        let lo=((seconds-0.20*rate)*1e6) as i64;
        let hi=((seconds+span)*1e6) as i64;
        let beat=if s.xmod {loaded.beat_at(seconds)} else {0.0};
        let displayed=if s.xmod {loaded.displayed_beat(beat)} else {0.0};
        let x_scale=64.0*s.x_multiplier as f64*px_scale as f64*if s.xmod {loaded.scroll_speed(beat,seconds)}else{1.0};
        // For a zero SPEEDS multiplier every note would collapse onto the receptor.
        // Use a bounded time neighborhood in that exceptional case.
        let (time_indices,scroll_indices)=if s.xmod && x_scale.is_finite() && x_scale.abs()>1e-6 && displayed.is_finite(){
            let reach=h as f64/x_scale.abs();
            (0..0,index.visible(displayed-reach,displayed+reach))
        }else{(chart.visible_range(lo,hi),&[][..])};
        let candidates=time_indices.chain(scroll_indices.iter().copied());
        let y_at=|i:usize,tail:bool|{
            let n=&chart.notes()[i];
            if s.xmod && x_scale.is_finite() && displayed.is_finite(){
                let (a,b)=index.positions[i];
                note_y(receptor,if tail{b-displayed}else{a-displayed},x_scale as f32,s.reverse)
            }else{note_y(receptor,(if tail{n.end_us.unwrap_or(n.hit_us)}else{n.hit_us}) as f64/1e6-seconds,scale,s.reverse)}
        };
        let color_for=|kind:NoteKind,lane:usize,judgable:bool,row:i32| {
            if !judgable {Color::RGBA(130,138,153,110)} else {match kind {
                NoteKind::Mine=>Color::RGB(242,100,95), NoteKind::Lift=>Color::RGB(236,205,108),
                NoteKind::Roll=>Color::RGB(148,213,160), _=>if s.coloring==Coloring::Beat{beat_palette[beat_color_index(row)]}else{palette[lane]},
            }}
        };
        // Bodies first, then heads. Cull by actual visible time, not frame count.
        for i in candidates.clone() {
            let n=&chart.notes()[i];
            let state=game.map(|(g,_)|g.state(i)).unwrap_or(State::Pending);
            if !matches!(state,State::Pending|State::Active|State::Ignored){continue;}
            if let Some(end)=n.end_us {
                if end<lo {continue;}
                let lane=n.lane as usize;
                let x=left+lane_w*(lane as f32+0.5);
                let a=if state==State::Active && n.hit_us<= (seconds*1e6) as i64 {receptor}else{y_at(i,false)}; let b=y_at(i,true);
                let y0=a.min(b).max(top); let y1=a.max(b).min(bottom);
                let color=color_for(n.kind,lane,n.judgable,n.row);
                let body=if state==State::Active {Color::RGBA(195,235,255,210)} else if !n.judgable {Color::RGBA(130,138,153,55)} else if n.kind==NoteKind::Roll {Color::RGBA(148,213,160,120)} else {let [r,g,b]=if s.coloring==Coloring::Beat{s.beat_colors[beat_color_index(n.row)]}else{s.lane_colors[lane]};Color::RGBA(r,g,b,120)};
                fill(c,x-size*0.18,y0,size*0.36,y1-y0,body)?;
                if b>=top && b<=bottom {fill(c,x-size*0.35,b-2.0,size*0.7,4.0,color)?;}
            }
        }
        for i in candidates {
            let n=&chart.notes()[i];
            if game.is_some_and(|(g,_)|!matches!(g.state(i),State::Pending|State::Ignored)){continue;}
            if n.hit_us<lo {continue;}
            let y=y_at(i,false);
            if y<top+size*0.5 || y>bottom-size*0.5 {continue;}
            let lane=n.lane as usize;
            let x=left+lane_w*(lane as f32+0.5);
            let color=color_for(n.kind,lane,n.judgable,n.row);
            match n.kind {
                NoteKind::Mine=>{outline(c,x-size*0.23,y-size*0.23,size*0.46,size*0.46,color)?;fill(c,x-2.0,y-size*0.23,4.0,size*0.46,color)?;}
                NoteKind::Lift=>outline(c,x-size*0.45,y-size*0.16,size*0.9,size*0.32,color)?,
                _=>shape(c,s.style,lane,x,y,size,color)?,
            }
        }
    } else {
    let step=1.0/s.density as f64;
    let first=(seconds/step).ceil() as i64;
    let last=first+((h/speed.max(1.0)) as f64/step).ceil() as i64+1;
    for i in first..last {
        let y=note_y(receptor,i as f64*step-seconds,speed,s.reverse);
        if y<top+size*0.5 || y>bottom-size*0.5 { continue; }
        let lane=(i*3+i/7).rem_euclid(4) as usize;
        let x=left+lane_w*(lane as f32+0.5);
        shape(c,s.style,lane,x,y,size,palette[lane])?;
        if i%7==0 { let other=(lane+2)%4; shape(c,s.style,other,left+lane_w*(other as f32+0.5),y,size,palette[other])?; }
    }
    }
    for lane in 0..4 {
        let state=lanes.0[lane];let x=left+lane_w*(lane as f32+0.5);
        let p=input_pulse(lane);
        let color=if feedback_active&&state.down||p>0.20 {Color::RGB(225,245,255)} else if enhanced&&intensity>0.0&&sustain(lane){Color::RGB(148,213,187)}else{Color::RGB(89,111,138)};
        // Immediate press/release pulse even on empty hits. No wait for chord detection.
        let hit=if enhanced{game.and_then(|(_,f)|f.bursts[lane]).filter(|b|!b.mine).map_or(0.0,|b|b.envelope(now)*b.weight*intensity)}else{0.0};
        let scale=if enhanced {0.90+0.10*p+0.10*hit.min(headroom)}else{0.90+0.10*p};
        shape(c,s.style,lane,x,receptor,size*scale,color)?;
    }
    // Key legends are useful in the diagnostic lab, not during production play.
    if !s.production {
        c.set_draw_color(Color::RGB(190,207,224));
        for (i,key) in s.key_labels.iter().enumerate() {
            c.draw_debug_text(key.as_str(),(left+lane_w*(i as f32+0.5)-4.0*key.len() as f32,if s.reverse {bottom+4.0} else {top+4.0})).map_err(|e|e.to_string())?;
        }
    }
    Ok(())
}
