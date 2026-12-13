//! Static sample of the current production playfield. This intentionally
//! mirrors the production renderer geometry without starting a Session.
//! Custom Block and Circle skins share geometry and tint definitions with SDL.
use egui_sdl3::egui::{self,Align2,Color32,FontId,Painter,Pos2,Rect,Stroke,Vec2};
use super::super::gameplay::{beat_color_index,Coloring,Hud,Options};
use crate::render::{Style,SkinPart,circle_skin,arrow_skin,classic_skin,block_parts,block_tint,receptor_parts,special_parts,sustain_parts,tail_parts};
use quatrill_core::chart::NoteKind;
use std::convert::Infallible;

const MAX_WIDTH:f32=480.0;
// Cover all five beat palette entries, including uncommon subdivisions.
const NOTES:[(usize,i32,f32);5]=[(0,0,0.44),(2,24,0.53),(1,16,0.62),(3,12,0.71),(0,6,0.80)];

#[derive(Clone,Copy)]
struct Layout{field:Rect,lane_width:f32,note_size:f32,receptor:f32}
impl Layout{
    fn new(rect:Rect,o:&Options)->Self{
        let width=rect.width()*o.width.clamp(0.25,0.55);
        let lane_width=width/4.0;
        let field=Rect::from_min_max(
            egui::pos2(rect.center().x-width*0.5,rect.top()+rect.height()*0.12),
            egui::pos2(rect.center().x+width*0.5,rect.top()+rect.height()*0.88));
        Self{field,lane_width,note_size:(lane_width*0.68).min(rect.height()*0.15),receptor:sample_y(rect,0.22,o.reverse)}
    }
    fn lane_x(self,lane:usize)->f32{self.field.left()+self.lane_width*(lane as f32+0.5)}
}
fn sample_y(rect:Rect,fraction:f32,reverse:bool)->f32{
    rect.top()+rect.height()*if reverse{1.0-fraction}else{fraction}
}
fn rgb([r,g,b]:[u8;3])->Color32{Color32::from_rgb(r,g,b)}
fn note_color(o:&Options,lane:usize,row:i32)->Color32{
    rgb(match o.coloring{Coloring::Lane=>o.lane_colors[lane],Coloring::Beat=>o.beat_colors[beat_color_index(row)]})
}
fn note(p:&Painter,style:Style,lane:usize,center:Pos2,size:f32,color:Color32){
    match style{
        Style::BlockFlat=>{p.rect_filled(Rect::from_center_size(center,Vec2::new(size,size*0.32)),0,color);},
        Style::BlockLayered|Style::BlockOutline=>{
            for &([dx,dy,w,h],tint) in block_parts(style){
                let [r,g,b]=block_tint([color.r(),color.g(),color.b()],tint);
                let rect=Rect::from_min_size(center+Vec2::new(dx*size,dy*size),Vec2::new(w*size,h*size));
                p.rect_filled(rect,0,Color32::from_rgb(r,g,b));
            }
        },
        Style::CircleFlat|Style::CircleLayered|Style::CircleOutline|Style::CircleOrbit=>{paint_circle(p,center,size,[color.r(),color.g(),color.b()],color.a(),|emit|circle_skin::head_parts(style,emit));},
        Style::Classic=>paint_mesh(p,[color.r(),color.g(),color.b()],color.a(),|aa,emit|classic_skin::head(lane,[center.x,center.y],size,aa,emit)),
        Style::Arrow|Style::ArrowLayered|Style::ArrowOutline=>paint_mesh(p,[color.r(),color.g(),color.b()],color.a(),|aa,emit|arrow_skin::head(style,lane,[center.x,center.y],size,aa,0.0,emit)),
    }
}

fn paint_part(p:&Painter,part:SkinPart,center:Pos2,size:f32,color:[u8;3],alpha:u8)->Result<(),Infallible>{
    let [dx,dy,w,h]=part.rect;
    let [r,g,b]=block_tint(color,part.tint);
    p.rect_filled(Rect::from_min_size(center+Vec2::new(dx*size,dy*size),Vec2::new(w*size,h*size)),0,
        Color32::from_rgba_unmultiplied(r,g,b,(alpha as f32*part.opacity).round() as u8));
    Ok(())
}
fn paint_mesh(p:&Painter,color:[u8;3],alpha:u8,draw:impl FnOnce(f32,&mut dyn FnMut([circle_skin::Vertex;3])->Result<(),Infallible>)->Result<(),Infallible>){
    let mut mesh=egui::epaint::Mesh::default();
    let aa=1.0/p.ctx().pixels_per_point().max(0.01);
    draw(aa,&mut |tri|{
        let index=mesh.vertices.len() as u32;
        for v in tri{
            let [r,g,b]=block_tint(color,v.tint);
            mesh.vertices.push(egui::epaint::Vertex{pos:egui::pos2(v.x,v.y),uv:egui::epaint::WHITE_UV,color:Color32::from_rgba_unmultiplied(r,g,b,(alpha as f32*v.opacity).round() as u8)});
        }
        mesh.indices.extend_from_slice(&[index,index+1,index+2]);
        Ok(())
    }).unwrap();
    if !mesh.indices.is_empty(){p.add(egui::Shape::mesh(mesh));}
}
fn paint_circle(p:&Painter,center:Pos2,size:f32,color:[u8;3],alpha:u8,draw:impl FnOnce(&mut dyn FnMut(circle_skin::Part)->Result<(),Infallible>)->Result<(),Infallible>){
    paint_mesh(p,color,alpha,|aa,emit|draw(&mut |part|part.triangles([center.x,center.y],size,aa,None,&mut *emit)));
}
// Use the same sample for every skin. Two of the five palette samples become
// Hold/Roll heads (Roll retains its special green), and Mine/Lift are added.
fn sample_notes(p:&Painter,rect:Rect,l:Layout,o:&Options){
    let center=|lane,y|egui::pos2(l.lane_x(lane),sample_y(rect,y,o.reverse));
    let size=l.note_size;
    let hold_color=note_color(o,2,24);
    let roll_color=Color32::from_rgb(148,213,160);
    for (lane,head,tail,color,roll) in [(2,0.53,0.82,hold_color,false),(1,0.62,0.83,roll_color,true)]{
        let a=center(lane,head);let b=center(lane,tail);
        let y0=a.y.min(b.y);let y1=a.y.max(b.y);
        let rgb=[color.r(),color.g(),color.b()];
        if o.style==Style::Classic{
            let dir=if b.y>=a.y{1.0}else{-1.0};
            paint_mesh(p,rgb,210,|aa,emit|classic_skin::sustain(roll,a.x,y0,y1,a.y,b.y,size,1.0,aa,emit));
            paint_mesh(p,rgb,255,|aa,emit|classic_skin::tail([b.x,b.y],size,dir,aa,None,emit));
        }else if o.style.custom_arrow(){
            paint_mesh(p,rgb,120,|aa,emit|arrow_skin::sustain(o.style,lane,roll,a.x,y0,y1,a.y,b.y,size,1.0,aa,emit));
            paint_mesh(p,rgb,255,|aa,emit|arrow_skin::tail(o.style,[b.x,b.y],size,aa,None,emit));
        }else if o.style.custom_circle(){
            paint_circle(p,Pos2::ZERO,1.0,rgb,120,|emit|circle_skin::sustain_parts(o.style,roll,a.x,y0,y1,a.y,b.y,size,1.0,emit));
            paint_circle(p,b,size,rgb,255,|emit|circle_skin::tail_parts(o.style,emit));
        }else if o.style.custom_block(){
            sustain_parts(o.style,roll,a.x,y0,y1,b.y,size,|part|paint_part(p,part,Pos2::ZERO,1.0,rgb,120)).unwrap();
            tail_parts(o.style,|part|paint_part(p,part,b,size,rgb,255)).unwrap();
        }else{
            p.rect_filled(Rect::from_min_size(egui::pos2(a.x-size*0.18,y0),Vec2::new(size*0.36,y1-y0)),0,Color32::from_rgba_unmultiplied(rgb[0],rgb[1],rgb[2],120));
            p.rect_filled(Rect::from_center_size(b,Vec2::new(size*0.7,(rect.height()/720.0*4.0).max(1.0))),0,color);
        }
    }
    for (lane,row,y) in NOTES{
        let color=if lane==1{roll_color}else{note_color(o,lane,row)};
        note(p,o.style,lane,center(lane,y),size,color);
    }
    // An extra tap keeps the third beat color visible even with the Roll sample.
    note(p,o.style,1,center(1,0.45),size,note_color(o,1,16));
    for (kind,y,rgb) in [(NoteKind::Mine,0.49,[242,100,95]),(NoteKind::Lift,0.84,[236,205,108])]{
        let c=center(3,y);
        if o.style==Style::Classic{let rgb=if kind==NoteKind::Lift{classic_skin::LIFT}else{rgb};paint_mesh(p,rgb,255,|aa,emit|classic_skin::special(kind,3,[c.x,c.y],size,aa,emit));}
        else if o.style.custom_arrow(){paint_mesh(p,rgb,255,|aa,emit|arrow_skin::special(o.style,kind,3,[c.x,c.y],size,aa,emit));}
        else if o.style.custom_circle(){paint_circle(p,c,size,rgb,255,|emit|circle_skin::special_parts(o.style,kind,emit));}
        else if o.style.custom_block(){special_parts(o.style,kind,|part|paint_part(p,part,c,size,rgb,255)).unwrap();}
        else{
            let mine=kind==NoteKind::Mine;
            p.rect_stroke(Rect::from_center_size(c,Vec2::new(size*if mine{0.46}else{0.9},size*if mine{0.46}else{0.32})),0,Stroke::new(1.0_f32,Color32::from_rgb(rgb[0],rgb[1],rgb[2])),egui::StrokeKind::Inside);
            if mine{p.rect_filled(Rect::from_center_size(c,Vec2::new((rect.height()/720.0*4.0).max(1.0),size*0.46)),0,Color32::from_rgb(rgb[0],rgb[1],rgb[2]));}
        }
    }
}

pub struct Preview{painter:Painter,rect:Rect}
pub fn reserve(ui:&mut egui::Ui)->Preview{
    let w=ui.available_width().clamp(0.0,MAX_WIDTH);
    let (rect,_)=ui.allocate_exact_size(Vec2::new(w,w*9.0/16.0),egui::Sense::hover());
    Preview{painter:ui.painter_at(rect),rect}
}
impl Preview{
    pub fn paint(self,o:&Options){
        let rect=self.rect;let p=self.painter;
        if rect.width()<4.0||rect.height()<4.0||!p.clip_rect().intersects(rect){return;}
        // Neutral synthetic backdrop, independent of themes and media loading.
        p.rect_filled(rect,0,Color32::from_rgb(41,54,62));
        let l=Layout::new(rect,o);
        let gap=(rect.height()/720.0).min(l.lane_width*0.15);
        let alpha=(o.opacity.clamp(0.,1.)*255.) as u8;
        for lane in 0..4{
            let lane_rect=Rect::from_center_size(egui::pos2(l.lane_x(lane),l.field.center().y),Vec2::new(l.lane_width-2.0*gap,l.field.height()));
            p.rect_filled(lane_rect,0,Color32::from_rgba_unmultiplied(4,8,15,alpha));
        }
        sample_notes(&p,rect,l,o);
        for lane in 0..4{
            let center=egui::pos2(l.lane_x(lane),l.receptor);
            if o.style==Style::Classic{paint_mesh(&p,classic_skin::IDLE,255,|aa,emit|classic_skin::head(lane,[center.x,center.y],l.note_size*0.90,aa,emit));}
            else if o.style.custom_arrow(){paint_mesh(&p,[89,111,138],255,|aa,emit|arrow_skin::head(o.style,lane,[center.x,center.y],l.note_size*0.90,aa,0.0,emit));}
            else if o.style.custom_circle(){paint_circle(&p,center,l.note_size*0.90,[89,111,138],255,|emit|circle_skin::receptor_parts(o.style,0.0,emit));}
            else if o.style.custom_block(){receptor_parts(o.style,0.0,|part|paint_part(&p,part,center,l.note_size*0.90,[89,111,138],255)).unwrap();}
            else{note(&p,o.style,lane,center,l.note_size*0.90,Color32::from_rgb(89,111,138));}
        }
        // Only a representative HUD; no judgment/animation or song clocks.
        if rect.width()>=180.0{
            let fg=Color32::from_rgb(225,235,244);let muted=Color32::from_rgb(166,181,194);
            let text=|x,y,align,value:&str,size,color|{p.text(egui::pos2(x,y),align,value,FontId::proportional(size),color);};
            let h=rect.height();let x=rect.center().x;
            text(rect.left()+6.,rect.top()+5.,Align2::LEFT_TOP,"PREVIEW",(h*0.042).clamp(9.,12.),muted);
            if o.hud==Hud::Standard{text(rect.right()-6.,rect.top()+5.,Align2::RIGHT_TOP,"98.50%",(h*0.06).clamp(10.,16.),fg);}
            // Reserve a small empty band between receptors and sample notes.
            // Keep the same text order in both scroll directions.
            let first=if o.reverse{0.64}else{0.30};
            text(x,rect.top()+h*first,Align2::CENTER_CENTER,"Marvelous",(h*0.042).clamp(8.,12.),Color32::from_rgb(174,224,245));
            text(x,rect.top()+h*(first+0.05),Align2::CENTER_CENTER,"128",(h*0.06).clamp(10.,17.),fg);
            if o.hud==Hud::Standard{text(rect.right()-6.,rect.bottom()-5.,Align2::RIGHT_BOTTOM,"On time +0.0 ms",(h*0.04).clamp(9.,11.),muted);}
        }
    }
}

#[cfg(test)]mod tests{
    use super::*;
    fn bounds()->Rect{Rect::from_min_size(egui::pos2(11.,23.),egui::vec2(480.,270.))}
    #[test]fn production_width_and_reverse_geometry(){
        let r=bounds();let mut o=Options::default();
        for w in [0.25,0.30,0.55]{
            o.width=w;o.reverse=false;let a=Layout::new(r,&o);
            assert!((a.field.width()-r.width()*w).abs()<0.001);
            assert!((a.field.center().x-r.center().x).abs()<0.001);
            assert!((a.lane_x(3)-a.lane_x(0)-3.0*a.lane_width).abs()<0.001);
            o.reverse=true;let b=Layout::new(r,&o);
            assert!((a.receptor+b.receptor-2.0*r.center().y).abs()<0.001);
            assert_eq!(a.field,b.field);
            for (_,_,y) in NOTES{assert!((sample_y(r,y,true)+sample_y(r,y,false)-2.*r.center().y).abs()<0.001);}
        }
    }
    #[test]fn palettes_use_real_lane_and_beat_indices(){
        let mut o=Options::default();o.lane_colors=[[1,2,3],[4,5,6],[7,8,9],[10,11,12]];
        o.beat_colors=[[11,0,0],[22,0,0],[33,0,0],[44,0,0],[55,0,0]];
        o.coloring=Coloring::Lane;for (lane,row,_) in NOTES{assert_eq!(note_color(&o,lane,row),rgb(o.lane_colors[lane]));}
        o.coloring=Coloring::Beat;for (i,(lane,row,_)) in NOTES.into_iter().enumerate(){assert_eq!(note_color(&o,lane,row),rgb(o.beat_colors[i]));}
    }
    #[test]fn arrows_point_in_lane_directions(){
        assert_eq!(arrow_skin::rotate([0.,-0.5],0),[-0.5,0.]);
        assert_eq!(arrow_skin::rotate([0.,-0.5],1),[0.,0.5]);
        assert_eq!(arrow_skin::rotate([0.,-0.5],2),[0.,-0.5]);
        assert_eq!(arrow_skin::rotate([0.,-0.5],3),[0.5,0.]);
    }
    #[test]fn static_preview_does_not_modify_options(){
        let mut o=Options::default();
        for (style,_) in Style::CHOICES{
            o.style=style;let before=o.clone();
            egui::__run_test_ui(|ui|reserve(ui).paint(&o));
            assert_eq!(o,before);
        }
    }
}
