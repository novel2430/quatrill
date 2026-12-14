//! Local avatar import. No network, external file picker or new dependency.
//! Decode only once, persist a bounded RGBA PAM copy, never reference the source.
use super::*;
use crate::ui::preview::{self,Artwork};
use std::{fs,io::{Read,Write},path::{Path,PathBuf},thread::JoinHandle};

const MAX_BYTES:u64=quatrill_media::frame::Limits::ARTWORK.max_bytes() as u64;
#[derive(Clone,Copy,Debug)]pub(super) enum Control{Choose,Reset,Parent,Home,Cancel,Entry(usize)}
struct Entry{path:PathBuf,dir:bool}
struct Picker{dir:PathBuf,entries:Vec<Entry>}
#[derive(Default)]pub(super) struct State{
    loaded:bool,texture:Option<egui::TextureHandle>,custom:bool,
    job:Option<JoinHandle<Result<Option<Artwork>,String>>>,picker:Option<Picker>,error:Option<String>,interactive:bool,success:Option<&'static str>,
}
fn path()->Result<PathBuf,String>{Ok(crate::scores::path()?.with_file_name("profile-avatar.pam"))}
fn home()->PathBuf{std::env::var_os("HOME").map(PathBuf::from).filter(|p|p.is_dir()).unwrap_or_else(||PathBuf::from("/"))}
fn supported(p:&Path)->bool{p.extension().and_then(|v|v.to_str()).is_some_and(|v|matches!(v.to_ascii_lowercase().as_str(),"png"|"jpg"|"jpeg"|"webp"))}
fn error(e:impl std::fmt::Display)->String{e.to_string()}
fn entries(dir:&Path)->Result<Picker,String>{
    let mut entries=Vec::new();
    for item in fs::read_dir(dir).map_err(error)?{let Ok(item)=item else{continue;};if item.file_name().as_encoded_bytes().starts_with(b"."){continue;}let p=item.path();let dir=p.is_dir();if dir||(supported(&p)&&p.is_file()){entries.push(Entry{path:p,dir});}}
    entries.sort_by(|a,b|b.dir.cmp(&a.dir).then_with(||a.path.cmp(&b.path)));Ok(Picker{dir:dir.to_owned(),entries})
}
fn load(p:&Path)->Result<Option<Artwork>,String>{
    let f=match fs::File::open(p){Ok(f)=>f,Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),Err(e)=>return Err(error(e))};
    let mut bytes=Vec::new();f.take(MAX_BYTES+1).read_to_end(&mut bytes).map_err(error)?;
    if bytes.len() as u64>MAX_BYTES{return Err("Avatar cache is too large".into());}
    preview::parse_artwork(bytes).map(Some)
}
fn save(p:&Path,art:&Artwork)->Result<(),String>{
    fs::create_dir_all(p.parent().ok_or("Invalid avatar path")?).map_err(error)?;
    // Unique temporary file avoids clobbering a concurrent import. Commit only
    // after all bytes are written; a failed import leaves the previous avatar.
    let tmp=p.with_extension(format!("{}.{}.tmp",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(error)?.as_nanos()));
    let mut f=fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(error)?;
    let result=(||{write!(f,"P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",art.size[0],art.size[1]).map_err(error)?;f.write_all(&art.rgba).map_err(error)?;f.sync_all().map_err(error)?;drop(f);fs::rename(&tmp,p).map_err(error)})();
    if result.is_err(){let _=fs::remove_file(&tmp);}result
}
fn import(source:&Path,dest:&Path)->Result<Option<Artwork>,String>{
    if !supported(source)||!source.is_file(){return Err("Choose a PNG, JPEG or WebP image".into());}
    let a=preview::image(source)?;save(dest,&a)?;Ok(Some(a))
}
fn reset(p:&Path)->Result<Option<Artwork>,String>{match fs::remove_file(p){Ok(())=>Ok(None),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(None),Err(e)=>Err(error(e))}}
impl Drop for State {
    fn drop(&mut self) {
        // An explicit import/reset is durable, not speculative preview work.
        // Memory survives navigation; only final teardown waits for it.
        if let Some(job)=self.job.take(){match job.join(){Ok(Ok(_))=>{},Ok(Err(e))=>eprintln!("Avatar shutdown: {e}"),Err(_)=>eprintln!("Avatar worker panicked")}}
    }
}
fn crop_uv([w,h]:[usize;2])->Rect{
    let w=w.max(1) as f32;let h=h.max(1) as f32;let size=egui::vec2((h/w).min(1.0),(w/h).min(1.0));
    Rect::from_center_size(pos2(0.5,0.5),size)
}
impl State{
    fn start(&mut self,work:impl FnOnce()->Result<Option<Artwork>,String>+Send+'static){
        if self.job.is_some(){return;}self.error=None;
        match std::thread::Builder::new().name("quatrill-avatar".into()).spawn(work){Ok(handle)=>self.job=Some(handle),Err(e)=>self.error=Some(error(e))}
    }
    pub(super) fn loaded(&self)->bool{self.loaded}
    pub(super) fn take_success(&mut self)->Option<&'static str>{self.success.take()}
    pub(super) fn take_error(&mut self)->Option<(String,bool)>{self.error.take().map(|e|(e,self.interactive))}
    pub(super) fn poll(&mut self,ctx:&egui::Context){
        if !self.loaded{self.loaded=true;self.custom=path().is_ok_and(|p|p.exists());self.start(||load(&path()?));}
        if !self.job.as_ref().is_some_and(|job|job.is_finished()){return;}
        let result=self.job.take().unwrap().join().unwrap_or_else(|_|Err("Avatar worker panicked".into()));match result{Ok(art)=>{if self.interactive{self.success=Some(if art.is_some(){"Avatar updated."}else{"Avatar reset."});}self.custom=art.is_some();self.texture=art.map(|a|ctx.load_texture("profile-avatar",egui::ColorImage::from_rgba_unmultiplied(a.size,&a.rgba),egui::TextureOptions::LINEAR));self.error=None;},Err(e)=>self.error=Some(e)}
    }
    pub(super) fn picker_open(&self)->bool{self.picker.is_some()}
    pub(super) fn close_picker(&mut self){self.picker=None;}
    fn browse(&mut self,dir:PathBuf){match entries(&dir){Ok(p)=>{self.picker=Some(p);self.error=None;},Err(e)=>self.error=Some(e)}}
    pub(super) fn apply(&mut self,c:Control){
        if self.job.is_some(){return;}self.interactive=true;
        match c{
            Control::Choose|Control::Home=>self.browse(home()),Control::Cancel=>self.close_picker(),
            Control::Reset=>{self.close_picker();self.start(||reset(&path()?));},
            Control::Parent=>{if let Some(p)=self.picker.as_ref().and_then(|p|p.dir.parent()).map(Path::to_owned){self.browse(p);}},
            Control::Entry(i)=>{if let Some((p,dir))=self.picker.as_ref().and_then(|p|p.entries.get(i)).map(|e|(e.path.clone(),e.dir)){if dir{self.browse(p);}else{self.close_picker();self.start(move||import(&p,&path()?));}}}
        }
    }
    pub(super) fn picture(&self,ui:&mut Ui,t:&Theme,size:f32){
        let(r,_)=ui.allocate_exact_size(Vec2::splat(size),Sense::hover());let p=ui.painter_at(r);p.rect_filled(r,0,t.surface);
        if let Some(tex)=&self.texture{p.image(tex.id(),r,crop_uv(tex.size()),egui::Color32::WHITE);}else{
            // Reuse the actual Library wordmark, not a newly invented icon.
            let font=FontId::proportional(30.0);let sample=p.layout_no_wrap(header::WORDMARK.into(),font,t.text);let scale=(size*0.75/sample.size().x.max(1.0)).max(0.1);
            let text=p.layout_no_wrap(header::WORDMARK.into(),FontId::proportional(30.0*scale),t.text);p.galley(r.center()-text.size()*0.5,text,t.text);
        }
    }
    // Match the date-filter row exactly, with Reset visible but disabled when
    // there is no custom image. Fixed widths keep the toolbar stable on reset.
    pub(super) fn controls_width(ui:&Ui)->f32{152.0+72.0+ui.spacing().item_spacing.x}
    pub(super) fn controls(&self,ui:&mut Ui,t:&Theme,menu:&mut Menu<Action>,frame:&NavFrame){
        menu.row(AVATAR);
        let width=ui.available_rect_before_wrap().width().max(1.0);
        let button=|ui:&mut Ui,menu:&mut Menu<Action>,c:Control,w:f32,label:&str,enabled:bool,rtl:bool|{
            let r=ui.add_enabled(enabled,egui::Button::new(label).corner_radius(0).truncate().min_size(Vec2::new(w.min(width),FILTER_HEIGHT)));
            let r=if matches!(c,Control::Reset){r.on_hover_text("Restore the default Quatrill logo").on_disabled_hover_text("Restore the default Quatrill logo")}else{r};
            menu.track(frame,ui,t,AVATAR,Action::Avatar(c).id(),TargetKind::Button,Action::Avatar(c),&r,rtl);
        };
        let label=if self.job.is_some(){"Working…"}else{"Change Avatar"};
        if width>=Self::controls_width(ui){
            ui.allocate_ui_with_layout(Vec2::new(width,FILTER_HEIGHT),egui::Layout::right_to_left(egui::Align::Center),|ui|{
                button(ui,menu,Control::Reset,72.0,"Reset",self.job.is_none()&&self.custom,true);
                button(ui,menu,Control::Choose,152.0,label,self.job.is_none(),true);
            });
        }else{
            ui.allocate_ui_with_layout(Vec2::new(width,FILTER_HEIGHT),egui::Layout::right_to_left(egui::Align::Center),|ui|button(ui,menu,Control::Choose,152.0,label,self.job.is_none(),false));
            menu.row(AVATAR);
            ui.allocate_ui_with_layout(Vec2::new(width,FILTER_HEIGHT),egui::Layout::right_to_left(egui::Align::Center),|ui|button(ui,menu,Control::Reset,72.0,"Reset",self.job.is_none()&&self.custom,false));
        }
    }
    // An actual modal, independent of the Overview scroll area. Its backdrop
    // blocks pointer interaction with the page while file navigation is active.
    pub(super) fn modal(&self,ctx:&egui::Context,t:&Theme,menu:&mut Menu<Action>,frame:&NavFrame)->bool{
        if !self.picker_open(){return false;}
        let screen=ctx.content_rect();
        let width=(screen.width()-64.0).clamp(160.0,560.0);
        let height=(screen.height()-200.0).clamp(100.0,420.0);
        let modal=egui::Modal::new(egui::Id::new("profile-avatar-picker")).show(ctx,|ui|{
            ui.set_width(width);ui.set_max_width(width);
            self.picker(ui,t,menu,frame,height);
        });
        modal.should_close()
    }
    fn picker(&self,ui:&mut Ui,t:&Theme,menu:&mut Menu<Action>,frame:&NavFrame,height:f32){
        let Some(p)=&self.picker else{return;};
        heading(ui,t,"Choose Avatar");ui.add(egui::Label::new(p.dir.to_string_lossy().as_ref()).wrap());menu.row(AVATAR_FILES);
        ui.horizontal_wrapped(|ui|for (label,c,enabled) in [("Home",Control::Home,true),("Up",Control::Parent,p.dir.parent().is_some()),("Cancel",Control::Cancel,true)]{
            let r=ui.add_enabled(enabled,egui::Button::new(label).corner_radius(0));track(menu,frame,ui,t,AVATAR_FILES,Action::Avatar(c),&r);
        });
        egui::ScrollArea::vertical().id_salt(("avatar-picker",&p.dir)).max_height(height).auto_shrink([false,false]).show(ui,|ui|{
            if p.entries.is_empty(){ui.label("No folders or supported images");}
            for (i,e) in p.entries.iter().enumerate(){menu.row(AVATAR_FILES);let name=e.path.file_name().unwrap_or_default().to_string_lossy();let label=if e.dir{format!("{name}/")}else{name.into_owned()};
                let r=ui.add_sized([ui.available_width(),30.0],egui::Button::new(label).corner_radius(0).truncate()).on_hover_text(e.path.to_string_lossy().as_ref());track(menu,frame,ui,t,AVATAR_FILES,Action::Avatar(Control::Entry(i)),&r);
            }
        });
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn crop_center_preserves_aspect(){for size in [[10,10],[40,20],[20,40],[1024,1],[1,1024]]{let r=crop_uv(size);assert_eq!(r.center(),pos2(0.5,0.5));assert!((r.width()*size[0] as f32-r.height()*size[1] as f32).abs()<0.01);assert!(r.left()>=0.0&&r.right()<=1.0&&r.top()>=0.0&&r.bottom()<=1.0);}}
    #[test]fn shutdown_waits_for_explicit_avatar_work(){
        let (tx,rx)=std::sync::mpsc::channel();let mut state=State::default();
        state.start(move||{tx.send(()).unwrap();Ok(None)});drop(state);assert!(rx.try_recv().is_ok());
    }
    #[test]fn cache_roundtrip_reset_and_failed_import(){let dir=std::env::temp_dir().join(format!("quatrill-avatar-test-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));fs::create_dir_all(&dir).unwrap();let p=dir.join("avatar.pam");assert!(load(&p).unwrap().is_none());let a=Artwork{size:[2,1],rgba:vec![1,2,3,4,5,6,7,8]};save(&p,&a).unwrap();let b=load(&p).unwrap().unwrap();assert_eq!(b.size,a.size);assert_eq!(b.rgba,a.rgba);assert!(import(&dir.join("missing.png"),&p).is_err());assert_eq!(load(&p).unwrap().unwrap().rgba,a.rgba);assert!(reset(&p).unwrap().is_none());assert!(load(&p).unwrap().is_none());fs::remove_dir_all(dir).unwrap();}
    #[test]fn picker_filters_and_sorts(){let dir=std::env::temp_dir().join(format!("quatrill-avatar-picker-{}-{}",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));fs::create_dir_all(dir.join("z-folder")).unwrap();fs::create_dir_all(dir.join(".hidden-folder")).unwrap();for name in ["b.JPG","a.webp","c.png","d.gif","e.png.exe",".hidden.png",".hidden.webp"]{fs::write(dir.join(name),[]).unwrap();}let p=entries(&dir).unwrap();assert_eq!(p.entries.len(),4);assert!(p.entries[0].dir);assert_eq!(p.entries.iter().map(|e|e.path.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>(),["z-folder","a.webp","b.JPG","c.png"]);fs::remove_dir_all(dir).unwrap();}
}
