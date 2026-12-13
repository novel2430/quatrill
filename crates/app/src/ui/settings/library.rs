//! Directory drafts stay local until Apply and refresh; preview saves immediately.
use std::path::PathBuf;
use egui_sdl3::egui;
use super::components as c;
use super::super::{icons::Icon,navigation::controller::{NavFrame,NavId},settings_nav::{self as n,SettingsNav},theme::Theme,widgets as qw};

#[derive(Default)]
pub struct Outcome { pub refresh:bool,pub preview_changed:bool }
fn add_directory(roots:&mut Vec<PathBuf>,input:&mut String)->bool{
    let path=PathBuf::from(input.trim());
    if !path.is_absolute()||roots.contains(&path){return false;}
    roots.push(path);input.clear();true
}
pub fn draw(ui:&mut egui::Ui,t:&Theme,roots:&mut Vec<PathBuf>,input:&mut String,preview:&mut bool,notice:&mut String,can_refresh:bool,nav:&mut SettingsNav,frame:&NavFrame)->Outcome{
    let mut out=Outcome::default();
    c::section(ui,t,"SONGS DIRECTORIES","Manage the folders scanned by your music library.");
    let mut remove=None;
    for (i,path) in roots.iter().enumerate(){
        nav.row(n::DIRECTORIES);
        c::row(ui,t,&path.display().to_string(),"",|ui|{
            let r=qw::icon_button(ui,t,Icon::Remove,"Remove directory",can_refresh&&roots.len()>1);
            if nav.button(frame,ui,t,n::DIRECTORIES,NavId::dynamic("remove-directory",[path.as_os_str().to_owned()]),r){remove=Some(i);}
        });
    }
    if let Some(i)=remove{roots.remove(i);}
    nav.row(n::DIRECTORIES);
    c::row(ui,t,"Add directory","Enter an absolute Songs path.",|ui|{
        ui.horizontal_wrapped(|ui|{
            let width=(ui.available_width()-qw::TOOLBAR_HEIGHT-ui.spacing().item_spacing.x).clamp(80.0,360.0);
            nav.text(frame,ui,t,n::DIRECTORIES,n::id("directory-input"),"Songs directory",input,width);
            let r=qw::icon_button(ui,t,Icon::Add,"Add directory",can_refresh);
            if nav.button(frame,ui,t,n::DIRECTORIES,n::id("add-directory"),r)&&!add_directory(roots,input){*notice="Enter a new absolute Songs path".into();}
        });
    });
    nav.row(n::DIRECTORIES);
    c::row(ui,t,"Apply directories","Save the folder list and rescan the library.",|ui|{
        let r=qw::action_button(ui,t,Icon::Check,"Apply and refresh",can_refresh);
        out.refresh=nav.button(frame,ui,t,n::DIRECTORIES,n::id("refresh-directories"),r);
    });
    ui.separator();ui.add_space(c::ROW_GAP);
    c::section(ui,t,"PREVIEW","");
    nav.row(n::PREVIEW);
    c::row(ui,t,"Auto preview","Automatically play a preview of the selected song.",|ui|{
        let mut v=*preview;let r=ui.checkbox(&mut v,"Enabled");
        if nav.button(frame,ui,t,n::PREVIEW,n::id("preview"),r){*preview=!*preview;out.preview_changed=true;}
    });
    out
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn directory_draft_rejects_relative_and_duplicate_paths(){
        let mut roots=vec![PathBuf::from("/music/first")];
        for s in ["relative/Songs"," /music/first ",""]{
            let mut input=s.to_owned();assert!(!add_directory(&mut roots,&mut input));assert_eq!(input,s);
        }
        let mut input=" /music/second ".to_owned();assert!(add_directory(&mut roots,&mut input));assert!(input.is_empty());assert_eq!(roots.len(),2);
    }
}
