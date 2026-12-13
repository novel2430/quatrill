//! QDS primitives for settings. Each interactive element returns its one native
//! egui Response; callers declare logical rows and register stable NavIds.
use egui_sdl3::egui::{self, Align, Align2, Color32, FontId, Rect, Response, RichText, Stroke, Ui, Vec2};
use super::super::{icons::{self, Icon}, theme::Theme};

pub const ROW_GAP:f32=12.0;
pub const CARD_GAP:f32=12.0;
const CARD_MIN:f32=160.0;
const CARD_MAX:f32=250.0;
const CARD_HEIGHT:f32=132.0;
const STACK_AT:f32=480.0;

/// Section heading with an optional explanation. No extra card/frame.
pub fn section(ui:&mut Ui,t:&Theme,title:&str,description:&str){
    ui.label(RichText::new(title).size(13.0).strong().color(t.muted));
    if !description.is_empty(){ui.label(RichText::new(description).size(13.0).color(t.muted));}
    ui.add_space(6.0);
}

pub(super) fn row_label(ui:&mut Ui,t:&Theme,label:&str,description:&str){
    ui.label(RichText::new(label).size(16.0).strong().color(t.text));
    if !description.is_empty(){ui.label(RichText::new(description).size(13.0).color(t.muted));}
}

/// Label and controls share a row on wide panels; narrow panels stack them.
/// The caller owns registration so a multi-control row stays one logical row.
pub fn row<R>(ui:&mut Ui,t:&Theme,label:&str,description:&str,draw:impl FnOnce(&mut Ui)->R)->R{
    let width=ui.available_width().max(0.0);
    let result=if width>=STACK_AT{
        ui.horizontal_top(|ui|{
            ui.spacing_mut().item_spacing.x=ROW_GAP;
            let label_width=(width*0.40).min(300.0);
            ui.allocate_ui_with_layout(Vec2::new(label_width,0.0),egui::Layout::top_down(Align::Min),|ui|{
                ui.set_width(label_width);row_label(ui,t,label,description);
            });
            let controls_width=(width-label_width-ROW_GAP).max(0.0);
            ui.allocate_ui_with_layout(Vec2::new(controls_width,0.0),egui::Layout::top_down(Align::Min),|ui|{ui.set_width(controls_width);draw(ui)}).inner
        }).inner
    }else{
        row_label(ui,t,label,description);draw(ui)
    };
    ui.add_space(ROW_GAP);
    result
}

/// One native selectable per option, with tight spacing and no rounded edges.
/// Use the callback to preserve navigation registration and application actions.
pub fn segmented(ui:&mut Ui,draw:impl FnOnce(&mut Ui)){
    ui.horizontal_wrapped(|ui|{ui.spacing_mut().item_spacing=Vec2::new(2.0,4.0);draw(ui);});
}
pub fn segment(ui:&mut Ui,label:&str,selected:bool)->Response{
    ui.add(egui::Button::new(label).selected(selected).corner_radius(0).min_size(Vec2::new(64.0,32.0)))
}

/// Preserve the native click target for the existing RGB editor.
pub fn color_swatch(ui:&mut Ui,t:&Theme,color:Color32,label:&str)->Response{
    ui.add(egui::Button::new(" ").fill(color).stroke(Stroke::new(1.0_f32,t.border)).corner_radius(0)
        .min_size(Vec2::new(36.0,20.0)))
        .on_hover_text(format!("{label} · #{:02X}{:02X}{:02X}",color.r(),color.g(),color.b()))
}

/// Native full-width sidebar target; the label remains visible on narrow panels.
pub fn sidebar_item(ui:&mut Ui,t:&Theme,icon:Icon,label:&str,selected:bool)->Response{
    let width=ui.available_width().max(0.0);
    let r=ui.add_sized([width,36.0],egui::Button::new("").selected(selected).corner_radius(0));
    r.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,r.enabled(),label));
    let p=ui.painter_at(r.rect);let show_icon=r.rect.width()>=140.0;
    let left=r.rect.left()+10.0;
    if show_icon{icons::paint(&p,Rect::from_center_size(egui::pos2(left+9.0,r.rect.center().y),Vec2::splat(18.0)),icon,if selected{t.accent}else{t.muted});}
    let x=left+if show_icon{26.0}else{0.0};
    let text_rect=Rect::from_min_max(egui::pos2(x,r.rect.top()),egui::pos2((r.rect.right()-6.0).max(x),r.rect.bottom()));
    p.with_clip_rect(text_rect).text(egui::pos2(x,r.rect.center().y),Align2::LEFT_CENTER,label,FontId::proportional(15.0),if selected{t.text}else{t.muted});
    r.on_hover_text(label)
}

/// Explicit grid plan: each visual row can be registered as one NavRow.
pub fn card_grid(width:f32)->(usize,f32){
    let width=width.max(0.0);
    let cols=(((width+CARD_GAP)/(CARD_MIN+CARD_GAP)).floor() as usize).clamp(1,3);
    (cols,((width-CARD_GAP*(cols-1) as f32)/cols as f32).clamp(0.0,CARD_MAX))
}

/// A single native selection target. The miniature is painted inside its
/// bounds; candidate colors never change the current egui style or context.
/// The same card can later host a NoteSkin miniature via the callback.
pub fn selection_card(ui:&mut Ui,t:&Theme,width:f32,label:&str,selected:bool,preview:impl FnOnce(&egui::Painter,Rect))->Response{
    let r=ui.add_sized([width,CARD_HEIGHT],egui::Button::new("").selected(selected).corner_radius(0));
    r.widget_info(||egui::WidgetInfo::labeled(egui::WidgetType::Button,r.enabled(),label));
    let p=ui.painter_at(r.rect);
    let bounds=r.rect.shrink(8.0);
    if bounds.width()>0.0&&bounds.height()>32.0{
        let miniature=Rect::from_min_max(bounds.min,egui::pos2(bounds.right(),bounds.bottom()-30.0));
        preview(&p.with_clip_rect(miniature),miniature);
        let y=bounds.bottom()-12.0;
        let right=bounds.right()-if selected{22.0}else{0.0};
        let label_rect=Rect::from_min_max(egui::pos2(bounds.left(),miniature.bottom()),egui::pos2(right.max(bounds.left()),bounds.bottom()));
        p.with_clip_rect(label_rect).text(egui::pos2(bounds.left(),y),Align2::LEFT_CENTER,label,FontId::proportional(15.0),t.text);
        if selected{icons::paint(&p,Rect::from_center_size(egui::pos2(bounds.right()-9.0,y),Vec2::splat(18.0)),Icon::Check,t.accent);}
    }
    if selected{p.rect_stroke(r.rect,0,Stroke::new(1.0_f32,t.accent),egui::StrokeKind::Inside);}
    r.on_hover_text(label)
}

/// Theme miniature in normalized coordinates, generated from actual semantic
/// colors (including user themes). No textures, assets, or extra widgets.
pub fn theme_preview(p:&egui::Painter,rect:Rect,t:&Theme){
    let at=|x:f32,y:f32|egui::pos2(rect.left()+x*rect.width(),rect.top()+y*rect.height());
    let block=|x:f32,y:f32,w:f32,h:f32,c:Color32|{p.rect_filled(Rect::from_min_max(at(x,y),at(x+w,y+h)),0,c);};
    block(0.,0.,1.,1.,t.background);
    block(0.04,0.08,0.31,0.09,t.text);
    block(0.82,0.06,0.12,0.15,t.surface);
    icons::paint(p,Rect::from_min_max(at(0.85,0.075),at(0.91,0.195)),Icon::Settings,t.text);
    block(0.04,0.25,0.23,0.66,t.surface);
    block(0.06,0.31,0.19,0.15,t.selected);
    for (y,c) in [(0.36,t.text),(0.55,t.muted),(0.72,t.muted)]{block(0.08,y,0.13,0.04,c);}
    for (y,w) in [(0.25,0.46),(0.43,0.36),(0.61,0.42)]{
        block(0.31,y,0.65,0.15,t.surface);
        block(0.34,y+0.035,w,0.035,t.text);
        block(0.34,y+0.09,w*0.63,0.025,t.muted);
    }
    block(0.31,0.81,0.65,0.10,t.accent);
    block(0.55,0.845,0.17,0.03,t.on_accent);
    p.rect_stroke(rect,0,Stroke::new(1.0_f32,t.border),egui::StrokeKind::Inside);
}

#[cfg(test)]mod tests{
    use super::*;
    #[test]fn responsive_card_grid(){
        for width in [0.,90.,160.,300.,332.,500.,504.,640.,1280.]{
            let (cols,w)=card_grid(width);
            assert!((1..=3).contains(&cols));assert!(w>=0.&&w<=CARD_MAX);
            assert!(w*cols as f32+CARD_GAP*(cols-1) as f32<=width+0.01);
        }
        assert_eq!(card_grid(331.).0,1);assert_eq!(card_grid(332.).0,2);assert_eq!(card_grid(504.).0,3);
    }
    #[test]fn selection_cards_have_one_aligned_native_response(){
        let t=super::super::super::theme::builtins().remove(0);
        egui::__run_test_ui(|ui|{
            ui.horizontal(|ui|{
                let a=selection_card(ui,&t,160.,"Fog",true,|p,r|theme_preview(p,r,&t));
                let b=selection_card(ui,&t,160.,"Custom theme with a long name",false,|p,r|theme_preview(p,r,&t));
                assert_ne!(a.id,b.id);assert!(!a.rect.intersects(b.rect));
                assert!((a.rect.height()-CARD_HEIGHT).abs()<=1.0);
                assert!((a.rect.top()-b.rect.top()).abs()<=1.0);
            });
        });
    }
    #[test]fn wide_setting_rows_share_control_column(){
        let t=super::super::super::theme::builtins().remove(0);
        egui::__run_test_ui(|ui|{
            ui.allocate_ui_with_layout(Vec2::new(640.0,0.0),egui::Layout::top_down(Align::Min),|ui|{
                ui.set_width(640.0);
                let a=row(ui,&t,"Volume","",|ui|ui.button("Edit"));
                let b=row(ui,&t,"Background brightness","Zero disables background media.",|ui|ui.button("Edit"));
                assert!((a.rect.left()-b.rect.left()).abs()<=1.0);
            });
        });
    }
    #[test]fn reusable_controls_keep_distinct_responses(){
        let t=super::super::super::theme::builtins().remove(0);
        egui::__run_test_ui(|ui|{
            let side=sidebar_item(ui,&t,Icon::Palette,"Appearance",true);
            assert!(side.enabled());
            segmented(ui,|ui|{
                let a=segment(ui,"C-Mod",true);let b=segment(ui,"X-Mod",false);
                assert_ne!(a.id,b.id);assert!(!a.rect.intersects(b.rect));
            });
            let swatch=row(ui,&t,"Color","Edit RGB",|ui|color_swatch(ui,&t,t.accent,"Color"));
            assert!(swatch.enabled());assert_ne!(swatch.id,side.id);
        });
    }

}
