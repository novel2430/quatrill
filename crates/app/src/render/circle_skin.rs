//! Circle skins share subpixel geometry between SDL and the static preview.
//! Only the circular parts use a triangle mesh; rails keep their hard edges.
use super::{SkinPart,Style};
use quatrill_core::chart::NoteKind;
use std::sync::OnceLock;

const R:f32=0.46;
const TAIL_R:f32=0.25;
const SEGMENTS:usize=72;
const RING_INNER:f32=0.82;
const RAIL_OUTER:f32=0.18;
const RAIL_WIDTH:f32=0.030;

#[derive(Clone,Copy,Debug)]
enum Disc{Solid,Layered,Ring,Orbit}
#[derive(Clone,Copy,Debug)]
pub struct DiscPart{mode:Disc,center:[f32;2],r:f32,core:f32,core_opacity:f32,clip:Option<[f32;2]>}
#[derive(Clone,Copy,Debug)]
pub enum Part{Rect(SkinPart),Disc(DiscPart)}
#[derive(Clone,Copy,Debug)]
pub struct Vertex{pub x:f32,pub y:f32,pub tint:f32,pub opacity:f32}
impl Vertex{
    fn lerp(self,b:Self,t:f32)->Self{
        let mix=|a,b|a+(b-a)*t;
        Self{x:mix(self.x,b.x),y:mix(self.y,b.y),tint:mix(self.tint,b.tint),opacity:mix(self.opacity,b.opacity)}
    }
}
fn rect(r:[f32;4],tint:f32,opacity:f32)->Part{Part::Rect(SkinPart::new(r,tint,opacity))}
fn disc(mode:Disc,r:f32,core:f32,core_opacity:f32)->Part{
    Part::Disc(DiscPart{mode,center:[0.0,0.0],r,core,core_opacity,clip:None})
}
fn directions()->&'static [[f32;2];SEGMENTS+1]{
    static DIRECTIONS:OnceLock<[[f32;2];SEGMENTS+1]>=OnceLock::new();
    DIRECTIONS.get_or_init(||std::array::from_fn(|i|{
        let (s,c)=((i%SEGMENTS) as f32*std::f32::consts::TAU/SEGMENTS as f32).sin_cos();[c,s]
    }))
}
// Clip triangles against horizontal boundaries without a heap allocation.
// In particular, partially visible tail rings and roll beads stay continuous.
pub(super) fn clipped<E>(tri:[Vertex;3],clip:Option<[f32;2]>,emit:&mut impl FnMut([Vertex;3])->Result<(),E>)->Result<(),E>{
    let Some([lo,hi])=clip else{return emit(tri);};
    if hi<=lo||tri.iter().all(|v|v.y<lo)||tri.iter().all(|v|v.y>hi){return Ok(());}
    if tri.iter().all(|v|v.y>=lo&&v.y<=hi){return emit(tri);}
    let mut poly=[tri[0];6];poly[..3].copy_from_slice(&tri);let mut len=3;
    for (edge,lower) in [(lo,true),(hi,false)]{
        let mut out=[tri[0];6];let mut count=0;
        let inside=|v:Vertex|if lower{v.y>=edge}else{v.y<=edge};
        for i in 0..len{
            let a=poly[i];let b=poly[(i+1)%len];let ai=inside(a);let bi=inside(b);
            if ai{out[count]=a;count+=1;}
            if ai!=bi{let mut v=a.lerp(b,(edge-a.y)/(b.y-a.y));v.y=edge;out[count]=v;count+=1;}
        }
        if count<3{return Ok(());}
        poly=out;len=count;
    }
    for i in 1..len-1{emit([poly[0],poly[i],poly[i+1]])?;}
    Ok(())
}
// Radial coverage profile: [radius, tint, opacity]. The outer and (when
// present) inner ring edges have a one-physical-pixel alpha ramp. Layered
// colours transition over the same narrow band, without overdraw or a seam.
fn sector<E>(center:[f32;2],a:[f32;2],b:[f32;2],a_alpha:f32,b_alpha:f32,profile:&[[f32;3]],emit:&mut impl FnMut([Vertex;3])->Result<(),E>)->Result<(),E>{
    let vertex=|d:[f32;2],k:f32,[r,tint,opacity]:[f32;3]|Vertex{x:center[0]+d[0]*r,y:center[1]+d[1]*r,tint,opacity:opacity*k};
    for band in profile.windows(2){
        let p=band[0];let q=band[1];
        if q[0]<=p[0]||p[2]==0.0&&q[2]==0.0{continue;}
        let u=vertex(a,a_alpha,p);let v=vertex(a,a_alpha,q);let w=vertex(b,b_alpha,q);
        emit([u,v,w])?;
        if p[0]>0.0{emit([u,w,vertex(b,b_alpha,p)])?;}
    }
    Ok(())
}
fn full_disc<E>(center:[f32;2],r:f32,half_aa:f32,step:usize,opacity:f32,emit:&mut impl FnMut([Vertex;3])->Result<(),E>)->Result<(),E>{
    let h=half_aa.min(r*0.49);
    let profile=[[0.0,0.0,opacity],[r-h,0.0,opacity],[r+h,0.0,0.0]];
    let dirs=directions();
    for i in (0..SEGMENTS).step_by(step){sector(center,dirs[i],dirs[i+step],1.0,1.0,&profile,emit)?;}
    Ok(())
}
// Same cached directions and adaptive AA tessellation as the note discs.
// The ring and its low-alpha interior are a single radial coverage profile.
pub(super) fn hit_effect<E>(center:[f32;2],r:f32,fill:f32,stroke:f32,mut emit:impl FnMut([Vertex;3])->Result<(),E>)->Result<(),E>{
    if r<=0.0||!r.is_finite()||(fill<=0.0&&stroke<=0.0){return Ok(());}
    let step=if r<=12.0{3}else if r<=36.0{2}else{1};
    let width=1.6_f32.min(r*0.18);
    let aa=0.8_f32.min(width*0.45);
    let solid=[[0.0,0.0,fill],[r-aa,0.0,fill],[r,0.0,0.0]];
    let ring=[[0.0,0.0,fill],[r-width-aa,0.0,fill],[r-width,0.0,stroke],[r-aa,0.0,stroke],[r,0.0,0.0]];
    let profile:&[[f32;3]]=if stroke>0.0{&ring}else{&solid};
    let dirs=directions();
    for i in (0..SEGMENTS).step_by(step){sector(center,dirs[i],dirs[i+step],1.0,1.0,profile,&mut emit)?;}
    Ok(())
}
fn disc_mesh<E>(p:DiscPart,origin:[f32;2],size:f32,aa:f32,emit:&mut impl FnMut([Vertex;3])->Result<(),E>)->Result<(),E>{
    let r=p.r*size;
    if r<=0.0||!r.is_finite(){return Ok(());}
    let center=[origin[0]+p.center[0]*size,origin[1]+p.center[1]*size];
    // Adaptive tessellation: 24 / 36 / 72 segments, plus alpha coverage.
    // Cache unit vectors; no trigonometry for complete circles per frame.
    let step=if r<=12.0*aa{3}else if r<=36.0*aa{2}else{1};
    if matches!(p.mode,Disc::Solid){return full_disc(center,r,aa*0.5,step,1.0,emit);}
    let inner=r*if matches!(p.mode,Disc::Layered){0.68}else{RING_INNER};
    let h=(aa*0.5).min((r-inner)*0.49).min(inner*0.49);
    let dirs=directions();
    if matches!(p.mode,Disc::Orbit){
        // Four diagonal 50-degree arcs with 40-degree gaps at the axes.
        // Feather both radial edges and the angular end caps.
        let delta=(h/((r+inner)*0.5)).min(std::f32::consts::PI/90.0);
        let (sn,cs)=delta.sin_cos();
        let rot=|[x,y]:[f32;2],sign:f32|[x*cs-y*sn*sign,x*sn*sign+y*cs];
        let profile=[[inner-h,0.0,0.0],[inner+h,0.0,1.0],[r-h,0.0,1.0],[r+h,0.0,0.0]];
        for quadrant in 0..4{
            let start=quadrant*18+4;let end=quadrant*18+14;
            let mut a=rot(dirs[start],1.0);
            sector(center,rot(dirs[start],-1.0),a,0.0,1.0,&profile,emit)?;
            for i in ((start+1)..end).step_by(if step==1{1}else{2}){
                sector(center,a,dirs[i],1.0,1.0,&profile,emit)?;a=dirs[i];
            }
            let b=rot(dirs[end],-1.0);
            sector(center,a,b,1.0,1.0,&profile,emit)?;
            sector(center,b,rot(dirs[end],1.0),1.0,0.0,&profile,emit)?;
        }
        if p.core>0.0&&p.core_opacity>0.0{
            full_disc(center,(p.core*size).min(inner-2.0*h),aa*0.5,step,p.core_opacity,emit)?;
        }
    }else{
        let layered=matches!(p.mode,Disc::Layered);
        for i in (0..SEGMENTS).step_by(step){
            let tint=if layered{if i<SEGMENTS/2{-0.60}else{0.65}}else{0.0};
            let core=if layered{1.0}else{p.core_opacity};
            let profile=[[0.0,0.0,core],[inner-h,0.0,core],[inner+h,tint,1.0],[r-h,tint,1.0],[r+h,tint,0.0]];
            sector(center,dirs[i],dirs[i+step],1.0,1.0,&profile,emit)?;
        }
    }
    Ok(())
}
impl Part{
    /// Origin/size transform to screen coordinates; aa is one physical pixel
    /// in that coordinate system. Body geometry is already in screen units.
    pub fn triangles<E>(self,origin:[f32;2],size:f32,aa:f32,clip:Option<[f32;2]>,mut emit:impl FnMut([Vertex;3])->Result<(),E>)->Result<(),E>{
        match self{
            Part::Rect(p)=>{
                let [x,y,w,h]=p.rect;let v=|x,y|Vertex{x:origin[0]+x*size,y:origin[1]+y*size,tint:p.tint,opacity:p.opacity};
                let a=v(x,y);let b=v(x+w,y);let c=v(x+w,y+h);let d=v(x,y+h);
                clipped([a,b,c],clip,&mut emit)?;clipped([a,c,d],clip,&mut emit)
            }
            Part::Disc(p)=>{
                let local=p.clip.map(|[lo,hi]|[origin[1]+lo*size,origin[1]+hi*size]);
                let clip=match (clip,local){(Some(a),Some(b))=>Some([a[0].max(b[0]),a[1].min(b[1])]),(a,b)=>a.or(b)};
                disc_mesh(p,origin,size,aa,&mut |tri|clipped(tri,clip,&mut emit))
            }
        }
    }
}
fn mode(style:Style)->Disc{
    match style{Style::CircleFlat=>Disc::Solid,Style::CircleLayered=>Disc::Layered,Style::CircleOutline=>Disc::Ring,Style::CircleOrbit=>Disc::Orbit,_=>unreachable!("not a Circle skin")}
}
pub fn head_parts<E>(style:Style,mut emit:impl FnMut(Part)->Result<(),E>)->Result<(),E>{
    emit(disc(mode(style),R,0.275,if style==Style::CircleOutline{0.0}else{1.0}))
}
pub fn receptor_parts<E>(style:Style,lit:f32,mut emit:impl FnMut(Part)->Result<(),E>)->Result<(),E>{
    let lit=lit.clamp(0.0,1.0);
    let (core,opacity)=match style{
        Style::CircleLayered|Style::CircleFlat=>(0.0,1.0),
        Style::CircleOutline=>(R*RING_INNER,lit),
        Style::CircleOrbit=>(0.13+0.145*lit,0.45+0.55*lit),
        _=>unreachable!(),
    };
    emit(disc(mode(style),R,core,opacity))
}
pub fn tail_parts<E>(style:Style,mut emit:impl FnMut(Part)->Result<(),E>)->Result<(),E>{
    emit(disc(mode(style),TAIL_R,0.145,if style==Style::CircleOutline{0.0}else{1.0}))
}
pub fn special_parts<E>(style:Style,kind:NoteKind,mut emit:impl FnMut(Part)->Result<(),E>)->Result<(),E>{
    let (r,mark)=match kind{NoteKind::Mine=>(0.34,-0.75),NoteKind::Lift=>(0.36,-0.75),_=>return Ok(())};
    let layered=style==Style::CircleLayered;
    emit(disc(mode(style),r,0.0,if layered{1.0}else{0.0}))?;
    let tint=if layered{mark}else{0.0};
    // Existing X / release chevron design; only circular contours change.
    let (count,step,width)=if kind==NoteKind::Mine{(9,0.029,0.054)}else{(5,0.032,0.050)};
    for i in 0..count{
        let x=if kind==NoteKind::Mine{(i as f32-4.0)*step}else{i as f32*step};
        let y=if kind==NoteKind::Mine{x}else{-0.08+i as f32*step};
        emit(rect([x-width*0.5,y,width,step],tint,1.0))?;
        if x.abs()>0.001{emit(rect([-x-width*0.5,y,width,step],tint,1.0))?;}
    }
    Ok(())
}
// Rail centre intersects the centreline of the circular ring. The rail ends
// under the ring stroke, rather than crossing into the transparent interior.
fn ring_join(radius:f32)->f32{
    let x=RAIL_OUTER-RAIL_WIDTH*0.5;
    ((radius*(1.0+RING_INNER)*0.5).powi(2)-x*x).max(0.0).sqrt()
}
fn outline_span(head:f32,tail:f32,size:f32,head_scale:f32,head_offset:f32,tail_offset:f32,y0:f32,y1:f32)->Option<[f32;2]>{
    let direction=if tail>=head{1.0}else{-1.0};
    let a=head+direction*head_offset*size;let b=tail-direction*tail_offset*size;
    // Do not invert a very short hold when its endpoints overlap.
    if (b-a)*direction<=0.0||head_scale<=0.0{return None;}
    let lo=a.min(b).max(y0);let hi=a.max(b).min(y1);
    (hi>lo).then_some([lo,hi])
}
// True head and tail coordinates are used for joins and pattern anchoring;
// y0/y1 are the viewport-clipped interval. head_scale follows the active
// receptor's actual scale, otherwise 1.0 for a pending head.
pub fn sustain_parts<E>(style:Style,roll:bool,x:f32,y0:f32,y1:f32,head:f32,tail:f32,size:f32,head_scale:f32,mut emit:impl FnMut(Part)->Result<(),E>)->Result<(),E>{
    if y1<=y0||size<=0.0||![x,y0,y1,head,tail,size,head_scale].into_iter().all(f32::is_finite){return Ok(());}
    let layered=style==Style::CircleLayered;
    let orbit=style==Style::CircleOrbit;
    let outline=style==Style::CircleOutline;
    let rail=if layered{0.065}else{RAIL_WIDTH};
    let (y0,y1)=if outline{
        let Some([lo,hi])=outline_span(head,tail,size,head_scale,ring_join(R*head_scale),ring_join(TAIL_R),y0,y1)else{return Ok(());};(lo,hi)
    }else{(y0,y1)};
    let h=y1-y0;
    if !orbit{
        for dx in [-RAIL_OUTER,RAIL_OUTER-rail]{emit(rect([x+dx*size,y0,rail*size,h],if layered{-0.60}else{0.0},1.0))?;}
    }
    if layered{
        emit(rect([x-size*0.115,y0,size*0.23,h],if roll{-0.60}else{0.0},1.0))?;
    }else if orbit&&!roll{
        emit(rect([x-size*0.055,y0,size*0.11,h],0.0,1.0))?;
    }
    if !roll&&!orbit{return Ok(());}
    // The middle of a tail ring is closer to the rail join than its edge.
    // Keep roll beads outside both endpoint rings, even for short holds.
    let bead_span=if outline{outline_span(head,tail,size,head_scale,R*head_scale,TAIL_R,y0,y1)}else{Some([y0,y1])};
    let step=(size*0.40).max(6.0);
    let mut y=y0-(y0-tail).rem_euclid(step)-step;
    while y<y1{
        if orbit{
            let a=y.max(y0);let b=(y+step*0.55).min(y1);
            if b>a{for dx in [-RAIL_OUTER,RAIL_OUTER-rail]{emit(rect([x+dx*size,a,rail*size,b-a],0.0,0.85))?;}}
        }
        if roll{
            let center=y+step*0.5;
            let r=if layered{0.095}else if orbit{0.085}else{0.105};
            let m=if layered{Disc::Layered}else if orbit{Disc::Solid}else{Disc::Ring};
            if let Some([lo,hi])=bead_span{
                // One pixel of extra room for AA; exact clipping happens in
                // the triangle pass (also used by the preview).
                if center+r*size+1.0>lo&&center-r*size-1.0<hi{
                    emit(Part::Disc(DiscPart{mode:m,center:[x,center],r:r*size,core:0.0,core_opacity:if layered{1.0}else{0.0},clip:Some([lo,hi])}))?;
                }
            }
        }
        let next=y+step;if next<=y{break;}y=next;
    }
    Ok(())
}

#[cfg(test)]
mod tests{
    use super::*;
    const SKINS:[Style;4]=[Style::CircleFlat,Style::CircleLayered,Style::CircleOutline,Style::CircleOrbit];
    fn collect(f:impl FnOnce(&mut dyn FnMut(Part)->Result<(),()>)->Result<(),()>)->Vec<Part>{
        let mut parts=Vec::new();f(&mut |p|{parts.push(p);Ok(())}).unwrap();parts
    }
    fn mesh(parts:&[Part],size:f32,clip:Option<[f32;2]>)->Vec<[Vertex;3]>{
        let mut tris=Vec::new();
        for &p in parts{p.triangles([0.0,0.0],size,1.0,clip,|t|{tris.push(t);Ok::<(),()>(())}).unwrap();}
        tris
    }
    // Sample the interpolated triangle coverage, not a bounding box. Max
    // rather than sum because adjacent triangles share boundary vertices.
    fn coverage(tris:&[[Vertex;3]],x:f32,y:f32)->f32{
        let mut opacity=0.0_f32;
        for &[a,b,c] in tris{
            let det=(b.x-a.x)*(c.y-a.y)-(b.y-a.y)*(c.x-a.x);
            if det.abs()<1e-7{continue;}
            let u=((x-a.x)*(c.y-a.y)-(y-a.y)*(c.x-a.x))/det;
            let v=((b.x-a.x)*(y-a.y)-(b.y-a.y)*(x-a.x))/det;
            let w=1.0-u-v;
            if u>=-1e-5&&v>=-1e-5&&w>=-1e-5{opacity=opacity.max(w*a.opacity+u*b.opacity+v*c.opacity);}
        }
        opacity
    }
    #[test]fn tap_mesh_has_subpixel_coverage_and_preserves_shape(){
        for style in SKINS{
            let t=mesh(&collect(|e|head_parts(style,e)),100.0,None);
            assert!(!t.is_empty()&&t.len()<=576);
            for v in t.iter().flatten(){assert!(v.x.hypot(v.y)<=46.501&&v.opacity>=0.0&&v.opacity<=1.0);}
            let center=coverage(&t,0.1,0.1);
            assert_eq!(center>0.99,style!=Style::CircleOutline);
            assert!(coverage(&t,29.7,-29.7)>0.95);
            let edge=coverage(&t,0.0,-46.0);
            if style==Style::CircleOrbit{assert!(edge<0.001);}else{assert!((0.4..0.6).contains(&edge));}
            assert!(coverage(&t,0.0,-47.0)<0.001);
            if style==Style::CircleLayered{assert!(t.iter().flatten().any(|v|v.tint>=0.60)&&t.iter().flatten().any(|v|v.tint<=-0.55));}
        }
    }
    #[test]fn outline_has_inner_edge_coverage_and_orbit_has_four_gaps(){
        let t=mesh(&collect(|e|head_parts(Style::CircleOutline,e)),100.0,None);
        assert!(coverage(&t,0.0,36.0)<0.001);
        assert!((0.4..0.6).contains(&coverage(&t,0.0,46.0*RING_INNER)));
        assert!(coverage(&t,0.0,40.0)>0.99);
        let t=mesh(&collect(|e|head_parts(Style::CircleOrbit,e)),100.0,None);
        for [x,y] in [[0.0,42.0],[42.0,0.0],[0.0,-42.0],[-42.0,0.0]]{assert!(coverage(&t,x,y)<0.001);}
        for x in [-29.7,29.7]{for y in [-29.7,29.7]{assert!(coverage(&t,x,y)>0.95);}}
    }
    #[test]fn receptor_fill_and_orbit_core_follow_feedback(){
        let t=|style,lit|mesh(&collect(|e|receptor_parts(style,lit,e)),100.0,None);
        assert!(coverage(&t(Style::CircleOutline,0.0),0.1,0.1)<0.001);
        assert!((coverage(&t(Style::CircleOutline,0.65),0.1,0.1)-0.65).abs()<0.001);
        assert!(coverage(&t(Style::CircleOrbit,0.0),20.0,0.0)<0.001);
        assert!(coverage(&t(Style::CircleOrbit,1.0),20.0,0.0)>0.99);
    }
    #[test]fn special_and_tail_mesh_stay_bounded_and_clip_exactly(){
        for style in SKINS.into_iter().filter(|s|s.custom_circle()){
            for (parts,r) in [(collect(|e|special_parts(style,NoteKind::Mine,e)),34.0),(collect(|e|special_parts(style,NoteKind::Lift,e)),36.0),(collect(|e|tail_parts(style,e)),25.0)]{
                let t=mesh(&parts,100.0,None);
                assert!(!t.is_empty());
                for v in t.iter().flatten(){assert!(v.x.abs()<=r+0.501&&v.y.abs()<=r+0.501);}
                let t=mesh(&parts,100.0,Some([-9.0,10.0]));
                assert!(!t.is_empty());
                assert!(t.iter().flatten().all(|v|v.y>=-9.0&&v.y<=10.0));
            }
        }
    }
    fn body(style:Style,roll:bool,head:f32,tail:f32,size:f32,scale:f32,lo:f32,hi:f32)->Vec<Part>{
        collect(|e|sustain_parts(style,roll,100.0,lo,hi,head,tail,size,scale,e))
    }
    #[test]fn outline_rails_join_the_ring_stroke_in_both_directions(){
        for scale in [0.90,1.0,1.15]{
            for (head,tail) in [(100.0,500.0),(500.0,100.0)]{
                let p=body(Style::CircleOutline,false,head,tail,100.0,scale,0.0,600.0);
                assert_eq!(p.len(),2);
                for part in p{
                    let Part::Rect(p)=part else{panic!("expected a rail");};
                    let [x,y,w,h]=p.rect;
                    let (a,b)=if head<tail{(y,y+h)}else{(y+h,y)};
                    for xx in [x,x+w]{
                        let head_r=(xx-100.0).hypot(a-head);
                        let tail_r=(xx-100.0).hypot(b-tail);
                        assert!(head_r>=R*scale*100.0*RING_INNER&&head_r<=R*scale*100.0);
                        assert!(tail_r>=TAIL_R*100.0*RING_INNER&&tail_r<=TAIL_R*100.0);
                    }
                }
            }
        }
        assert!(body(Style::CircleOutline,true,100.0,120.0,100.0,1.0,0.0,600.0).is_empty());
    }
    #[test]fn outline_roll_beads_do_not_enter_endpoint_holes(){
        for (head,tail) in [(100.0,500.0),(500.0,100.0)]{
            let t=mesh(&body(Style::CircleOutline,true,head,tail,100.0,1.0,0.0,600.0),1.0,None);
            assert!(coverage(&t,100.0,head)<0.001&&coverage(&t,100.0,tail)<0.001);
            for y in [head-20.0,head+20.0,tail-10.0,tail+10.0]{assert!(coverage(&t,100.0,y)<0.001);}
        }
    }
    #[test]fn long_bodies_remain_viewport_bounded_and_patterns_tail_anchored(){
        for style in SKINS.into_iter().filter(|s|s.custom_circle()){
            for (head,tail) in [(-100000.0,100000.0),(100000.0,-100000.0)]{
                let hold=body(style,false,head,tail,40.0,1.0,20.0,180.0);
                let roll=body(style,true,head,tail,40.0,1.0,20.0,180.0);
                assert!(roll.len()>hold.len()&&roll.len()<100);
                let t=mesh(&roll,1.0,None);
                assert!(t.iter().flatten().all(|v|v.y>=20.0-0.001&&v.y<=180.0+0.001&&v.x>=92.79&&v.x<=107.21));
                let a=body(style,true,head,tail,40.0,1.0,20.0,180.0);
                let b=body(style,true,head,tail,40.0,1.0,40.0,180.0);
                let centers=|parts:Vec<Part>|parts.into_iter().filter_map(|p|match p{Part::Disc(d) if d.center[1]>50.0&&d.center[1]<170.0=>Some(d.center[1]),_=>None}).collect::<Vec<_>>();
                assert_eq!(centers(a),centers(b));
            }
        }
    }
}
