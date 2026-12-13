//! Shared immediate-mode bridge for history and session screens. Actions are
//! resolved against the current frame, not against stale widget coordinates.
use super::{controller::*,widgets};
use crate::ui::theme::Theme;
use egui_sdl3::egui;
use std::collections::VecDeque;

pub const TOOLBAR:GroupId=GroupId("toolbar");
pub const FILTERS:GroupId=GroupId("filters");
pub const LIST:GroupId=GroupId("list");
pub const ACTIONS:GroupId=GroupId("actions");
pub const NOTICE:GroupId=GroupId("notice");

pub struct Menu<A>{
    groups:Vec<(GroupId,NavRows<A>)>,
    mouse:Option<NavId>,clicked:Option<A>,
    pub commands:VecDeque<NavCommand>,pub transition:Option<FocusTransition>,
    pub reveal:bool,pub mouse_activation:bool,pub end_edit:Option<FocusTransition>,
    pub scroll:ScrollState,
}
impl<A> Default for Menu<A>{fn default()->Self{Self{groups:vec![],mouse:None,clicked:None,commands:VecDeque::new(),transition:None,reveal:false,mouse_activation:false,end_edit:None,scroll:ScrollState::default()}}}
impl<A:Clone> Menu<A>{
    pub fn begin(&mut self){self.groups.clear();self.mouse=None;self.clicked=None;}
    pub fn reset(&mut self){*self=Self::default();}
    fn rows(&mut self,g:GroupId)->&mut NavRows<A>{
        if let Some(i)=self.groups.iter().position(|(id,_)|*id==g){return &mut self.groups[i].1;}
        self.groups.push((g,NavRows::default()));&mut self.groups.last_mut().unwrap().1
    }
    pub fn row(&mut self,g:GroupId){self.rows(g).start_row();}
    pub fn track(&mut self,frame:&NavFrame,ui:&egui::Ui,t:&Theme,g:GroupId,id:NavId,kind:TargetKind,a:A,response:&egui::Response,rtl:bool){
        let target=widgets::response_target(id.clone(),kind,a.clone(),response,response.enabled());
        if rtl{self.rows(g).push_front(target);}else{self.rows(g).push(target);}
        widgets::paint_cursor(ui,frame,&id,response.rect,t);
        if response.enabled(){
            if response.clicked(){self.click(id,a);}
            else if response.drag_started(){self.focus_mouse(id);}
        }
    }
    pub fn result_scroll(&mut self)->&mut ScrollState{
        // Read-only Results content has no focus targets, but half-page motion
        // still scrolls the body. Other commands stay in their original order.
        let steps=&mut self.scroll.steps;self.commands.retain(|c|{if let NavCommand::HalfPage(d)=c{*steps+=i32::from(*d);false}else{true}});
        &mut self.scroll
    }
    pub fn outcome<P>(&mut self,outcome:ActionOutcome<P>)->P{self.transition=Some(outcome.focus);outcome.page}
    pub fn click(&mut self,id:NavId,a:A){self.mouse=Some(id);self.clicked=Some(a);}
    /// Dragging an existing native slider moves focus, not its business action.
    pub fn focus_mouse(&mut self,id:NavId){self.mouse=Some(id);self.clicked=None;}
    pub fn finish(&mut self,frame:&mut NavFrame,default:GroupId,default_item:Option<NavId>,logical:Option<&dyn LogicalProvider<A>>)->Intent<A>{
        self.finish_ordered(frame,default,default_item,logical,&[TOOLBAR,FILTERS,LIST,ACTIONS,NOTICE])
    }
    pub fn finish_ordered(&mut self,frame:&mut NavFrame,default:GroupId,default_item:Option<NavId>,logical:Option<&dyn LogicalProvider<A>>,order:&[GroupId])->Intent<A>{
        let mut registry=Registry::new(Some(default));
        for &g in order{
            let item=if g==default{default_item.clone()}else{None};
            if g==LIST{if let Some(p)=logical{registry.register(Group{id:g,default:item,items:GroupItems::Logical(p)});continue;}}
            if let Some((_,rows))=self.groups.iter().find(|(id,_)|*id==g){registry.register(Group{id:g,default:item,items:GroupItems::Rows(rows.clone())});}
        }
        self.mouse_activation=false;let before=frame.active().cloned();let was_visible=frame.visible();
        frame.reconcile(&registry);
        if let Some(transition)=self.transition.take(){frame.apply(&registry,transition);}
        if let Some(transition)=self.end_edit.take(){frame.finish_edit(&registry,transition);}
        if let Some(id)=self.mouse.take(){self.mouse_activation=true;frame.mouse_focus(&registry,&id);frame.hide();self.commands.clear();self.reveal=false;return self.clicked.take().map(Intent::Activate).unwrap_or(Intent::None);}
        let mut result=Intent::None;
        while let Some(cmd)=self.commands.pop_front(){
            result=frame.command(&registry,cmd);
            if !matches!(result,Intent::None|Intent::FocusChanged(_)){self.commands.clear();break;}
        }
        self.reveal=before.as_ref()!=frame.active()||was_visible!=frame.visible();result
    }
}

#[derive(Default)]
pub struct ScrollState{pub offset:f32,steps:i32}
impl ScrollState{
    pub fn requested(&mut self,viewport:f32)->Option<f32>{let steps=std::mem::take(&mut self.steps);(steps!=0).then(||(self.offset+steps as f32*viewport*0.5).max(0.0))}
}

/// Reveal only on keyboard movement, without disturbing ordinary mouse scroll.
pub fn reveal_offset(previous:f32,row:usize,count:usize,height:f32,viewport:f32)->f32{
    let top=row as f32*height;let bottom=top+height;
    let next=if top<previous{top}else if bottom>previous+viewport{bottom-viewport}else{previous};
    next.clamp(0.0,(count as f32*height-viewport).max(0.0))
}

#[cfg(test)]mod tests{use super::*;
    fn button(id:&'static str,enabled:bool)->NavTarget<&'static str>{NavTarget{id:NavId::fixed(id),enabled,rect:None,kind:TargetKind::Button,action:id}}
    #[test]fn menu_defaults_and_dynamic_fallback(){let mut m=Menu::default();let mut f=NavFrame::default();m.rows(TOOLBAR).push(button("back",true));m.rows(ACTIONS).push(button("retry",false));m.rows(ACTIONS).push(button("watch",true));m.finish(&mut f,ACTIONS,Some(NavId::fixed("retry")),None);assert_eq!(f.active().unwrap().item,NavId::fixed("watch"));m.commands.push_back(NavCommand::CycleGroup(1));m.finish(&mut f,ACTIONS,None,None);assert_eq!(f.active().unwrap().item,NavId::fixed("back"));m.commands.push_back(NavCommand::CycleGroup(-1));m.commands.push_back(NavCommand::Activate);assert_eq!(m.finish(&mut f,ACTIONS,None,None),Intent::Activate("watch"));}
    #[test]fn explicit_group_order_and_skip_empty(){let mut m=Menu::default();let mut f=NavFrame::default();let a=GroupId("settings.a");let b=GroupId("settings.b");let c=GroupId("settings.c");m.rows(a).push(button("a",true));m.rows(b).push(button("b",false));m.rows(c).push(button("c",true));let order=[c,b,a];m.finish_ordered(&mut f,a,None,None,&order);assert_eq!(f.active().unwrap().group,a);m.commands.push_back(NavCommand::CycleGroup(1));m.finish_ordered(&mut f,a,None,None,&order);assert_eq!(f.active().unwrap().group,c);m.commands.push_back(NavCommand::CycleGroup(-1));m.finish_ordered(&mut f,a,None,None,&order);assert_eq!(f.active().unwrap().group,a);}
    #[test]fn reveal_is_nearest_edge(){assert_eq!(reveal_offset(100.,3,100,50.,200.),100.);assert_eq!(reveal_offset(100.,0,100,50.,200.),0.);assert_eq!(reveal_offset(0.,10,100,50.,200.),350.);}
    #[test]fn drag_moves_focus_without_activating_or_executing_queued_keys(){
        let mut m=Menu::default();let mut f=NavFrame::default();
        m.rows(ACTIONS).push(button("first",true));m.rows(ACTIONS).push(button("slider",true));
        f.show();m.commands.push_back(NavCommand::Activate);m.focus_mouse(NavId::fixed("slider"));
        assert_eq!(m.finish(&mut f,ACTIONS,None,None),Intent::None);
        assert_eq!(f.active().unwrap().item,NavId::fixed("slider"));assert!(!f.visible());assert!(m.commands.is_empty());
        m.commands.push_back(NavCommand::Activate);assert_eq!(m.finish(&mut f,ACTIONS,None,None),Intent::Activate("slider"));assert!(f.visible());
    }
}
