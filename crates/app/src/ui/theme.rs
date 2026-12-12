//! Semantic colors, square geometry, and small reusable QDS primitives.
use egui_sdl3::egui::{self, Color32, Context, RichText, Stroke, Ui, Vec2};
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, Debug)]
pub struct Theme {
    pub id: String, pub name: String, pub dark: bool,
    pub background: Color32, pub surface: Color32, pub hover: Color32,
    pub selected: Color32, pub text: Color32, pub muted: Color32,
    pub border: Color32, pub accent: Color32, pub on_accent: Color32,
    pub disabled: Color32, pub focus: Color32, pub success: Color32, pub warning: Color32, pub danger: Color32,
}
fn color(v: u32) -> Color32 { Color32::from_rgb((v>>16) as u8,(v>>8) as u8,v as u8) }
fn preset(id: &str, dark: bool, p: [u32; 10]) -> Theme {
    Theme { id:id.to_lowercase(), name:id.into(), dark, background:color(p[0]),surface:color(p[1]),hover:color(p[2]),selected:color(p[3]),text:color(p[4]),muted:color(p[5]),border:color(p[6]),accent:color(p[7]),on_accent:color(p[8]),focus:color(p[9]),disabled:color(p[5]),
        success:color(if dark {0xa4c7a0}else{0x386843}),warning:color(if dark{0xe6c47d}else{0x805a20}),danger:color(if dark{0xf0a1a1}else{0x9d3d3d}) }
}
pub fn builtins() -> Vec<Theme> { vec![
    preset("Fog",false,[0xe8e9e6,0xf3f4f1,0xe0e5df,0xd3ded5,0x303632,0x515f57,0xc6cdc6,0x526d5e,0xffffff,0x456b57]),
    preset("Linen",false,[0xeae5d9,0xf5f1e8,0xe9dfcf,0xe4dac8,0x494238,0x645747,0xd5ccbc,0x795f42,0xffffff,0x795f42]),
    preset("Matcha",false,[0xdfe5d9,0xedf0e7,0xd5dfcd,0xccd8bf,0x394638,0x505e46,0xc4cebc,0x526b42,0xffffff,0x49633a]),
    preset("Coast",false,[0xdce5e9,0xedf2f4,0xd4e1e7,0xc9dce4,0x32434d,0x465d69,0xbbcdd4,0x426d83,0xffffff,0x355f74]),
    preset("Graphite",true,[0x212426,0x2c3033,0x303b41,0x35434b,0xe0e4e6,0xb0b8bd,0x41484c,0x8da9ba,0x182025,0x9ac4df]),
    preset("Midnight",true,[0x1c242e,0x26323f,0x2d4051,0x344b60,0xdce5ed,0xb2c0cf,0x394a5b,0x83a9c6,0x18232d,0xa0caea]),
    preset("Forest",true,[0x222c28,0x303c35,0x35483d,0x3b5143,0xdce5db,0xb4c3b5,0x43554b,0x98b39a,0x1b2920,0xafd1b1]),
    preset("Dusk",true,[0x302a32,0x3b343e,0x483a4d,0x534357,0xe6dce7,0xc9bacc,0x534659,0xb6a0bc,0x2b2030,0xd6b7de]),
] }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Custom { meta: Meta, colors: BTreeMap<String,String> }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Meta { name:String, base:String, #[serde(default)] author:Option<String>, #[serde(default="version")] version:u32 }
fn version()->u32{1}
fn parse_color(s:&str)->Result<Color32,String>{
    let hex=s.strip_prefix('#').ok_or("expected #RRGGBB")?;
    if hex.len()!=6 || !hex.bytes().all(|b|b.is_ascii_hexdigit()){return Err("expected #RRGGBB".into());}
    Ok(color(u32::from_str_radix(hex,16).map_err(|e|e.to_string())?))
}
fn custom(id:String, source:&str, bases:&[Theme])->Result<Theme,String>{
    let c:Custom=toml::from_str(source).map_err(|e|e.to_string())?;
    if c.meta.version!=1 || c.meta.name.trim().is_empty(){return Err("invalid theme metadata".into());}
    let _author=c.meta.author;
    let base=match c.meta.base.as_str(){"light"=>"fog","dark"=>"graphite",s=>s};
    let mut t=bases.iter().find(|t|t.id==base).cloned().ok_or("unknown theme base")?;
    t.id=id;t.name=c.meta.name;
    for (k,v) in c.colors { let dst=match k.as_str(){
        "background"=>&mut t.background,"surface"=>&mut t.surface,"surface_hover"=>&mut t.hover,"surface_selected"=>&mut t.selected,
        "text_primary"=>&mut t.text,"text_secondary"=>&mut t.muted,"border"=>&mut t.border,"accent"=>&mut t.accent,"on_accent"=>&mut t.on_accent,
        "text_disabled"=>&mut t.disabled,"focus"=>&mut t.focus,"success"=>&mut t.success,"warning"=>&mut t.warning,"danger"=>&mut t.danger,_=>return Err(format!("unknown color: {k}")),};
        *dst=parse_color(&v)?;
    }
    Ok(t)
}
pub fn registry(dir:&Path)->(Vec<Theme>,Vec<String>){
    let mut all=builtins();let mut errors=vec![];
    match std::fs::read_dir(dir){
        Ok(entries)=>{let mut paths=entries.filter_map(Result::ok).map(|e|e.path()).filter(|p|p.extension().is_some_and(|x|x=="toml")).collect::<Vec<_>>(); paths.sort();
            for p in paths { let id=format!("user:{}",p.file_stem().unwrap_or_default().to_string_lossy());
                match std::fs::read_to_string(&p).map_err(|e|e.to_string()).and_then(|s|custom(id,&s,&all[..8])){Ok(t)=>all.push(t),Err(e)=>errors.push(format!("{}: {e}",p.display()))}
            }
        },Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},Err(e)=>errors.push(e.to_string()),
    }
    (all,errors)
}
/// Use installed fonts via fontconfig, with egui's bundled fonts as a fallback.
/// No system font is copied into the project. TTC face indices are preserved.
pub fn install_fonts(ctx:&Context){
    let mut fonts=egui::FontDefinitions::default();
    let mut seen=std::collections::BTreeSet::new();
    for (name,pattern,primary) in [
        ("quatrill-sans","Noto Sans:lang=en",true),
        ("quatrill-symbols","DejaVu Sans:charset=21b5",false),
        ("quatrill-cjk","Noto Sans CJK JP:lang=ja:charset=65e5",false),
        ("quatrill-cjk-tc","Noto Sans CJK TC:lang=zh-tw:charset=570b",false),
    ] {
        let Ok(out)=std::process::Command::new("fc-match").args(["-f","%{file}\n%{index}\n",pattern]).output() else {break;};
        if !out.status.success(){continue;}
        let Ok(text)=String::from_utf8(out.stdout) else {continue;};
        let mut lines=text.lines();let Some(path)=lines.next() else {continue;};
        let index=lines.next().and_then(|s|s.parse::<u32>().ok()).unwrap_or(0)&0xffff;
        if !seen.insert((path.to_owned(),index)){continue;}
        let Ok(bytes)=std::fs::read(path) else {continue;};
        let mut data=egui::FontData::from_owned(bytes);data.index=index;
        fonts.font_data.insert(name.into(),data.into());
        let family=fonts.families.entry(egui::FontFamily::Proportional).or_default();
        if primary{family.insert(0,name.into());}else{family.push(name.into());}
        if !primary{fonts.families.entry(egui::FontFamily::Monospace).or_default().push(name.into());}
        eprintln!("Quatrill font {name}: {path} (face {index})");
    }
    if seen.is_empty(){eprintln!("Quatrill: using bundled fonts; install fontconfig, fonts-noto-core and fonts-noto-cjk for broader glyph coverage");}
    ctx.set_fonts(fonts);
}
pub fn apply(ctx:&Context,t:&Theme){
    let mut s=egui::Style::default();
    let mut v=if t.dark{egui::Visuals::dark()}else{egui::Visuals::light()};
    v.override_text_color=Some(t.text);v.panel_fill=t.background;v.window_fill=t.surface;v.extreme_bg_color=t.surface;v.faint_bg_color=t.hover;
    v.handle_shape=egui::style::HandleShape::Rect{aspect_ratio:0.65};v.window_corner_radius=egui::CornerRadius::ZERO;v.menu_corner_radius=egui::CornerRadius::ZERO;
    v.window_shadow=egui::epaint::Shadow::NONE;v.popup_shadow=egui::epaint::Shadow::NONE;
    v.window_stroke=Stroke::new(1.0_f32,t.border);v.selection.bg_fill=t.selected;v.selection.stroke=Stroke::new(1.0_f32,t.focus);v.hyperlink_color=t.accent;v.warn_fg_color=t.warning;v.error_fg_color=t.danger;
    for (w,b,edge) in [(&mut v.widgets.noninteractive,t.background,t.border),(&mut v.widgets.inactive,t.surface,t.border),(&mut v.widgets.hovered,t.hover,t.focus),(&mut v.widgets.active,t.selected,t.focus),(&mut v.widgets.open,t.selected,t.focus)] {
        w.corner_radius=egui::CornerRadius::ZERO;w.bg_fill=b;w.weak_bg_fill=b;w.bg_stroke=Stroke::new(1.0_f32,edge);w.fg_stroke=Stroke::new(1.0_f32,t.text);w.expansion=0.0;
    }
    s.visuals=v;s.spacing.item_spacing=Vec2::new(8.0,8.0);s.spacing.button_padding=Vec2::new(12.0,7.0);s.spacing.interact_size.y=32.0;
    s.spacing.window_margin=egui::Margin::same(16);s.spacing.menu_margin=egui::Margin::same(8);
    s.spacing.scroll.bar_width=8.0;
    // Keep scroll boundaries crisp across all QDS themes.
    s.spacing.scroll.fade.strength=0.0;
    // A generous invisible grab area around the thin split-view separators.
    s.interaction.resize_grab_radius_side=6.0;
    s.spacing.slider_width=100.0;
    for (style,size) in [(egui::TextStyle::Small,13.0),(egui::TextStyle::Body,16.0),(egui::TextStyle::Button,15.0),(egui::TextStyle::Heading,25.0)] {s.text_styles.insert(style,egui::FontId::proportional(size));}
    let mode=if t.dark{egui::Theme::Dark}else{egui::Theme::Light};
    ctx.set_theme(mode);ctx.set_style_of(mode,s);
}
/// Use a contrast-safe, square slider without changing the surrounding widget style.
pub fn slider(ui:&mut Ui,t:&Theme,enabled:bool,value:&mut f32,range:std::ops::RangeInclusive<f32>,step:f64,width:f32)->egui::Response {
    ui.scope(|ui|{
        ui.spacing_mut().slider_width=width;
        let v=ui.visuals_mut();
        v.extreme_bg_color=t.muted;
        v.selection.bg_fill=t.accent;
        v.slider_trailing_fill=true;
        v.widgets.noninteractive.bg_fill=t.muted;
        v.widgets.noninteractive.weak_bg_fill=t.muted;
        for w in [&mut v.widgets.inactive,&mut v.widgets.hovered,&mut v.widgets.active] {
            w.bg_fill=t.accent;w.weak_bg_fill=t.accent;w.bg_stroke=Stroke::new(1.0_f32,t.text);
        }
        ui.add_enabled(enabled,egui::Slider::new(value,range).step_by(step).show_value(false))
    }).inner
}
pub fn section(ui:&mut Ui,t:&Theme,label:&str){ui.label(RichText::new(label).size(11.0).strong().color(t.muted));}
/// Compact read-only metric with a fixed allocation, so long values cannot widen a split panel.
pub fn metric(ui:&mut Ui,t:&Theme,width:f32,label:&str,value:&str,help:&str){
    let (rect,response)=ui.allocate_exact_size(Vec2::new(width,52.0),egui::Sense::hover());
    let p=ui.painter_at(rect);
    let left=rect.left()+2.0;
    p.text(egui::pos2(left,rect.top()+3.0),egui::Align2::LEFT_TOP,label,egui::FontId::proportional(12.0),t.muted);
    p.text(egui::pos2(left,rect.top()+20.0),egui::Align2::LEFT_TOP,value,egui::FontId::proportional(if label=="MSD"{26.0}else{22.0}),t.text);
    response.on_hover_text(format!("{label}: {value}\n{help}"));
}
/// Snap inward to device pixels, leaving a two-pixel guard at the widget edge.
/// Work in pixels until both rectangles are computed, so opposite edges have
/// the same integer thickness even at fractional UI scales.
fn tile_outline_rects(rect:egui::Rect,scale:f32)->Option<(egui::Rect,egui::Rect)> {
    if !scale.is_finite() || scale<=0.0 {return None;}
    let x0=(rect.left()*scale).ceil()+2.0;
    let y0=(rect.top()*scale).ceil()+2.0;
    let x1=(rect.right()*scale).floor()-2.0;
    let y1=(rect.bottom()*scale).floor()-2.0;
    let border=scale.round().max(1.0);
    if x1-x0<=2.0*border || y1-y0<=2.0*border {return None;}
    let make=|l:f32,t:f32,r:f32,b:f32|egui::Rect::from_min_max(egui::pos2(l/scale,t/scale),egui::pos2(r/scale,b/scale));
    Some((make(x0,y0,x1,y1),make(x0+border,y0+border,x1-border,y1-border)))
}
/// Two-line, square selectable tile. The complete label is also available in its tooltip.
pub fn difficulty_tile(ui:&mut Ui,t:&Theme,width:f32,selected:bool,label:&str,rating:&str,help:&str)->egui::Response {
    let (rect,response)=ui.allocate_exact_size(Vec2::new(width,58.0),egui::Sense::click());
    let scale=ui.ctx().pixels_per_point();
    if let Some((outer,inner))=tile_outline_rects(rect,scale) {
        // Opaque mesh quads bypass stroke/filled-shape feathering. Use the
        // parent clip for geometry, not an extra tight per-tile SDL scissor.
        // Keep clipping to the scroll viewport so partially hidden rows stay hidden.
        let mut mesh=egui::epaint::Mesh::default();
        let quad=|l:f32,top:f32,r:f32,b:f32|egui::Rect::from_min_max(egui::pos2(l,top),egui::pos2(r,b));
        mesh.add_colored_rect(quad(outer.left(),outer.top(),outer.right(),inner.top()),t.border);
        mesh.add_colored_rect(quad(outer.left(),inner.bottom(),outer.right(),outer.bottom()),t.border);
        mesh.add_colored_rect(quad(outer.left(),inner.top(),inner.left(),inner.bottom()),t.border);
        mesh.add_colored_rect(quad(inner.right(),inner.top(),outer.right(),inner.bottom()),t.border);
        let fill=if response.hovered(){t.hover}else{t.surface};
        let mark_end=if selected {(inner.left()+((3.0*scale).round().max(1.0)/scale)).min(inner.right())}else{inner.left()};
        if selected && mark_end>inner.left(){mesh.add_colored_rect(quad(inner.left(),inner.top(),mark_end,inner.bottom()),t.focus);}
        if mark_end<inner.right(){mesh.add_colored_rect(quad(mark_end,inner.top(),inner.right(),inner.bottom()),fill);}
        ui.painter().add(egui::Shape::mesh(mesh));
    }
    let p=ui.painter_at(rect);
    let left=rect.left()+10.0;
    let text=p.with_clip_rect(egui::Rect::from_min_max(egui::pos2(left,rect.top()),egui::pos2((rect.right()-8.0).max(left),rect.bottom())));
    text.text(egui::pos2(left,rect.top()+7.0),egui::Align2::LEFT_TOP,label,egui::FontId::proportional(13.0),t.muted);
    text.text(egui::pos2(left,rect.top()+25.0),egui::Align2::LEFT_TOP,rating,egui::FontId::proportional(20.0),t.text);
    response.on_hover_text(format!("{label}\nMSD {rating}\n{help}"))
}

pub fn primary(ui:&mut Ui,t:&Theme,label:&str,enabled:bool)->egui::Response{
    // Equal flexible atoms on both sides center the label within the full-width
    // native button, preserving focus, accessibility and disabled interaction.
    ui.add_enabled(enabled,egui::Button::new((egui::Atom::grow(),RichText::new(label).color(t.on_accent).strong(),egui::Atom::grow())).gap(0.0).fill(t.accent).corner_radius(0).min_size(Vec2::new(ui.available_width().max(1.0),42.0)))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn luminance(c:Color32)->f64{let f=|x:u8|{let x=f64::from(x)/255.0;if x<=0.04045{x/12.92}else{((x+0.055)/1.055).powf(2.4)}};0.2126*f(c.r())+0.7152*f(c.g())+0.0722*f(c.b())}
    fn contrast(a:Color32,b:Color32)->f64{let (a,b)=(luminance(a),luminance(b));(a.max(b)+0.05)/(a.min(b)+0.05)}
    #[test]fn readable_presets(){for t in builtins(){for b in [t.background,t.surface,t.hover,t.selected]{assert!(contrast(t.text,b)>=4.5,"{} text",t.name);assert!(contrast(t.muted,b)>=4.5,"{} muted",t.name);}assert!(contrast(t.accent,t.on_accent)>=4.5,"{} accent",t.name);}}
    #[test]
    fn tile_edges_are_pixel_aligned_and_inside_allocation(){
        for scale in [0.75_f32,1.0,1.25,1.5,1.75,2.0,2.5,3.0] {
            for offset in 0..16 {for width in 100..=680 {
                let x=13.0+offset as f32/16.0;
                let rect=egui::Rect::from_min_size(egui::pos2(x,x+0.37),Vec2::new(width as f32/1.7,58.0));
                let (outer,inner)=tile_outline_rects(rect,scale).unwrap();
                let eps=0.002;
                let border=scale.round().max(1.0);
                for v in [outer.left(),outer.top(),outer.right(),outer.bottom(),inner.left(),inner.top(),inner.right(),inner.bottom()] {
                    let px=v*scale;assert!((px-px.round()).abs()<eps);
                }
                for d in [outer.left()-rect.left(),outer.top()-rect.top(),rect.right()-outer.right(),rect.bottom()-outer.bottom()] {assert!(d*scale>=2.0-eps);}
                for d in [inner.left()-outer.left(),inner.top()-outer.top(),outer.right()-inner.right(),outer.bottom()-inner.bottom()] {assert!((d*scale-border).abs()<eps);}
            }}
        }
        assert!(tile_outline_rects(egui::Rect::from_min_size(egui::pos2(0.0,0.0),Vec2::splat(2.0)),1.0).is_none());
    }
    #[test]fn custom_inherits(){let t=custom("user:x".into(),"[meta]\nname='X'\nbase='fog'\n[colors]\naccent='#123456'",&builtins()).unwrap();assert_eq!(t.accent,color(0x123456));assert_eq!(t.background,builtins()[0].background);assert!(parse_color("#oops").is_err());}
}
