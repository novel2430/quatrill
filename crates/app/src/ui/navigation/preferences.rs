use serde::{Deserialize,Serialize};
use egui_sdl3::egui;
use super::controller::{InputMode,NavFrame};

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
#[serde(default)]
pub struct Preferences{pub vim:bool,pub indicator:bool}
impl Default for Preferences{fn default()->Self{Self{vim:true,indicator:true}}}
impl Preferences{pub fn keymap(self)->super::keymap::Keymap{super::keymap::Keymap{vim:self.vim}}}
pub fn indicator(ui:&mut egui::Ui,frame:&NavFrame,prefs:Preferences){
    if !prefs.indicator||matches!(frame.mode(),InputMode::Exclusive(_)){return;}
    let mode=if matches!(frame.mode(),InputMode::Edit(_)){"EDIT"}else{"NORMAL"};
    ui.label(egui::RichText::new(mode).size(12.0).strong());
    if let Some(f)=frame.active(){ui.small(f.group.0.rsplit('.').next().unwrap_or(f.group.0).replace('_'," ").to_uppercase());}
    ui.small(if prefs.vim{"Tab Group · hjkl Move · Enter Activate · ? Help"}else{"Tab Group · Arrows Move · Enter Activate · F1 Help"});
}
pub fn help(ctx:&egui::Context,open:&mut bool,prefs:Preferences){
    if !*open{return;}
    let mut close=false;
    let modal=egui::Modal::new(egui::Id::new("navigation-help")).show(ctx,|ui|{
        ui.heading("Keyboard navigation");
        ui.label("Move inside a group. Tab cycles between groups.");
        egui::Grid::new("navigation-keybindings").striped(true).show(ui,|ui|{
            for (action,standard,vim) in [
                ("Move","Arrow keys","h j k l"),("First / last","Home / End","gg / G"),("Half page","PageUp / PageDown","Ctrl+u / Ctrl+d"),
                ("Next / previous group","Tab / Shift+Tab","Tab / Shift+Tab"),("Activate / commit","Enter","Enter"),("Cancel / back","Escape","Escape"),
                ("Search","Ctrl+f","/"),("Help","F1","?"),("Favorite / random (Library)","—","f / r"),("Music rate (Library)","—","+ / -"),
                ("Pause / resume (session)","F3","F3"),("Retry / restart (session)","F2","F2"),("Play / pause (Replay)","Space","Space")]{
                ui.label(action);ui.label(standard);ui.label(if prefs.vim{vim}else{"—"});ui.end_row();
            }
        });
        ui.small("In Edit, Enter confirms and Escape cancels. Gameplay and running calibration use dedicated inputs.");
        close=ui.button("Close (Enter / Esc)").clicked();
    });
    if close||modal.should_close(){*open=false;}
}
#[cfg(test)]mod tests{use super::*;#[test]fn old_config_defaults_to_enabled(){let p:Preferences=toml::from_str("").unwrap();assert_eq!(p,Preferences::default());let p=Preferences{vim:false,indicator:false};assert_eq!(toml::from_str::<Preferences>(&toml::to_string(&p).unwrap()).unwrap(),p);}}
