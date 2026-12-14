//! A single in-flight preview worker. Selection changes cancel stale work; no decoding in a UI frame.
use quatrill_content::library::ChartEntry;
use super::media_cache::{self as cache,ByteLru,CacheKey,Discovery,ART_BUDGET,PCM_BUDGET};
use sha2::{Digest,Sha256};
use std::sync::{Arc,Mutex,atomic::AtomicBool};
use super::media_job::{Job,Reaper};
use quatrill_media::process::{check_cancel,read_bounded};
use quatrill_media::{Audio,Source,Command};
use egui_sdl3::egui;
use std::{path::{Path,PathBuf},time::{Duration,Instant}};
// Preserve artwork proportions, with a bounded texture size and no black padding.
const MAX_ART_EDGE:usize=1024;
const ART_SCALE:&str="scale=w='min(1024,iw)':h='min(1024,ih)':force_original_aspect_ratio=decrease";
pub(super) struct Artwork {pub(super) size:[usize;2],pub(super) rgba:Vec<u8>}
#[derive(Clone,PartialEq)]
struct ArtRequest {dir:PathBuf,banner:Option<PathBuf>,background:Option<PathBuf>}
#[derive(Clone,PartialEq)]struct Key {music:Option<PathBuf>,art:ArtRequest,start:f64,length:f64,enabled:bool}

fn static_image(p:&Path)->bool{
    p.extension().and_then(|x|x.to_str()).is_some_and(|x|
        matches!(x.to_ascii_lowercase().as_str(),"png"|"jpg"|"jpeg"|"bmp"|"webp"|"gif"|"tga"|"tif"|"tiff"|"pcx"))
}
fn stem(p:&Path)->String{p.file_stem().and_then(|n|n.to_str()).unwrap_or("").to_lowercase()}
fn named_banner(p:&Path)->bool{let s=stem(p);s.contains("banner")||s.ends_with("bn")}
fn named_background(p:&Path)->bool{
    let s=stem(p);let s=s.trim_end_matches(|c:char|c.is_ascii_digit());
    s.contains("background")||s.ends_with("bg")
}
fn push_image(out:&mut Vec<PathBuf>,p:&Path){
    if static_image(p)&&p.is_file()&&!out.iter().any(|q|q==p){out.push(p.to_path_buf());}
}
// Keep explicit and filename-based banners ahead of geometry guesses, and
// known backgrounds behind them. Work only in the preview worker.
#[derive(Default)]
struct ArtCandidates { banners:Vec<PathBuf>, inferred:Vec<PathBuf>, backgrounds:Vec<PathBuf> }
fn declared_images(out:&mut Vec<PathBuf>,declared:Option<&Path>,dir:&Path,files:&[PathBuf]){
    let Some(declared)=declared else{return;};
    push_image(out,declared);
    if declared.parent()!=Some(dir){return;}
    let name=declared.file_name().and_then(|n|n.to_str()).unwrap_or("").to_lowercase();
    let base=stem(declared);
    for p in files{if p.file_name().and_then(|n|n.to_str()).is_some_and(|n|n.to_lowercase()==name){push_image(out,p);}}
    for p in files{if !base.is_empty()&&stem(p)==base{push_image(out,p);}}
}
fn auxiliary_art(p:&Path)->bool{
    let s=stem(p);
    let compact=s.chars().filter(|c|c.is_alphanumeric()).collect::<String>();
    ["cdtitle","charter","logo","jacket"].iter().any(|tag|compact.contains(*tag))
        || s.ends_with("-char") || s=="disc" || s=="cd"
}
fn artwork_candidates(req:&ArtRequest)->ArtCandidates{
    let mut files=std::fs::read_dir(&req.dir).into_iter().flatten().filter_map(Result::ok)
        .map(|e|e.path()).filter(|p|static_image(p)&&p.is_file()).collect::<Vec<_>>();
    files.sort_by(|a,b|a.file_name().cmp(&b.file_name()));
    let mut out=ArtCandidates::default();
    declared_images(&mut out.banners,req.banner.as_deref(),&req.dir,&files);
    declared_images(&mut out.backgrounds,req.background.as_deref(),&req.dir,&files);
    for p in &files{
        if named_banner(p)&&!auxiliary_art(p)&&!out.backgrounds.contains(p){push_image(&mut out.banners,p);}
        if named_background(p)&&!auxiliary_art(p){push_image(&mut out.backgrounds,p);}
    }
    out.backgrounds.retain(|p|!out.banners.contains(p));
    for p in files{
        if !out.banners.contains(&p)&&!out.backgrounds.contains(&p)&&!auxiliary_art(&p){out.inferred.push(p);}
    }
    out
}
// A classic 256x80 or 512x160 banner is 3.2:1. Allow other wide
// artwork but reject tiny CDTitle-like assets and ordinary backgrounds.
// Dimensions here come from the actual decoded image, not its filename.
fn banner_score([w,h]:[usize;2])->Option<f64>{
    if w<200||h<50{return None;}
    let ratio=w as f64/h as f64;
    if !(2.5..=6.0).contains(&ratio){return None;}
    Some((ratio/3.2).ln().abs())
}
fn decode_known(paths:Vec<PathBuf>,decode:&mut impl FnMut(&Path)->Result<Artwork,String>,debug:bool,errors:&mut Vec<String>)->Option<(PathBuf,Artwork)>{
    for p in paths{
        match decode(&p){
            Ok(a)=>{if debug{eprintln!("Artwork selected: {} ({}x{})",p.display(),a.size[0],a.size[1]);}return Some((p,a));}
            Err(e)=>{if debug{eprintln!("Artwork skipped: {}: {e}",p.display());}errors.push(format!("{}: {e}",p.display()));}
        }
    }
    None
}
#[cfg(test)]
fn load_artwork_with(req:&ArtRequest,decode:impl FnMut(&Path)->Result<Artwork,String>)->Result<Option<Artwork>,String>{
    discover_artwork(req,artwork_candidates(req),decode).map(|a|a.map(|(_,art)|art))
}
fn discover_artwork(req:&ArtRequest,candidates:ArtCandidates,mut decode:impl FnMut(&Path)->Result<Artwork,String>)->Result<Option<(PathBuf,Artwork)>,String>{
    let debug=std::env::var_os("QUATRILL_ARTWORK_DEBUG").is_some();
    if debug{eprintln!("Artwork: banner={:?}, background={:?}",req.banner,req.background);}
    let ArtCandidates{banners,inferred,backgrounds}=candidates;
    let mut errors=Vec::new();
    if let Some(a)=decode_known(banners,&mut decode,debug,&mut errors){return Ok(Some(a));}
    // Keep only the best decoded candidate; no second decode or unbounded
    // image cache. Filename ordering breaks equal-score/equal-size ties.
    let mut best:Option<(f64,PathBuf,Artwork)>=None;
    for p in inferred{
        match decode(&p){
            Ok(a)=>{
                let score=banner_score(a.size);
                if debug{eprintln!("Artwork inferred: {} ({}x{}), banner score={score:?}",p.display(),a.size[0],a.size[1]);}
                if let Some(score)=score{
                    if best.as_ref().is_none_or(|(old,_,image)|score<*old||(score==*old&&a.size[0]*a.size[1]>image.size[0]*image.size[1])){
                        best=Some((score,p,a));
                    }
                }
            }
            Err(e)=>{if debug{eprintln!("Artwork inference skipped: {}: {e}",p.display());}}
        }
    }
    if let Some((_,p,a))=best{
        if debug{eprintln!("Artwork selected (inferred banner): {} ({}x{})",p.display(),a.size[0],a.size[1]);}
        return Ok(Some((p,a)));
    }
    if let Some(a)=decode_known(backgrounds,&mut decode,debug,&mut errors){return Ok(Some(a));}
    if errors.is_empty(){if debug{eprintln!("Artwork: no static candidate");}Ok(None)}else{Err(format!("No decodable static image: {}",errors.join("; ")))}
}
enum ArtFrame { Cached(CacheKey), Fresh(Option<CacheKey>,Artwork) }
struct Decoded{audio:Result<Option<Source>,String>,art:Result<Option<ArtFrame>,String>}

fn art_request_key(req:&ArtRequest)->CacheKey{
    let mut h=Sha256::new();cache::hash_bytes(&mut h,b"artwork-discovery-v1/fix10/pam-1024");cache::hash_path(&mut h,&req.dir);
    for path in [&req.banner,&req.background]{match path{Some(p)=>{h.update([1u8]);cache::hash_path(&mut h,p);},None=>h.update([0u8])}}
    cache::finish(h)
}
// Fingerprint ALL candidates, including rejected-by-geometry candidates. Adding
// a new banner or changing a formerly rejected image must invalidate a BG choice.
fn art_fingerprint(request:&CacheKey,c:&ArtCandidates)->Option<CacheKey>{
    let mut h=Sha256::new();h.update(request);
    for paths in [&c.banners,&c.inferred,&c.backgrounds]{
        h.update((paths.len() as u64).to_le_bytes());for p in paths{cache::file_stamp(&mut h,p)?;}
    }
    Some(cache::finish(h))
}
fn cached_artwork(req:&ArtRequest,db_path:&Path,textures:&[CacheKey],stop:&AtomicBool)->Result<Option<ArtFrame>,String>{
    check_cancel(stop)?;
    let result=cached_artwork_with(req,db_path,textures,|p|image_cancellable(p,stop));
    check_cancel(stop)?;
    result
}
fn cached_artwork_with(req:&ArtRequest,db_path:&Path,textures:&[CacheKey],mut decode:impl FnMut(&Path)->Result<Artwork,String>)->Result<Option<ArtFrame>,String>{
    let candidates=artwork_candidates(req);let request=art_request_key(req);let fingerprint=art_fingerprint(&request,&candidates);
    if let Some(k)=fingerprint.filter(|k|textures.contains(k)){
        cache::debug(format!("art texture HIT {}",req.dir.display()));return Ok(Some(ArtFrame::Cached(k)));
    }
    cache::debug(format!("art texture MISS {}",req.dir.display()));
    let db=fingerprint.and_then(|_|match Discovery::open(db_path){Ok(db)=>Some(db),Err(e)=>{cache::debug(format!("discovery unavailable: {e}"));None}});
    if let (Some(db),Some(k))=(&db,fingerprint){
        match db.get(&request,&k){
            Ok(Some((p,size))) if candidates.banners.contains(&p)||candidates.inferred.contains(&p)||candidates.backgrounds.contains(&p)=>{
                match decode(&p){
                    Ok(a) if a.size==size && art_fingerprint(&request,&artwork_candidates(req))==Some(k)=>{
                        cache::debug(format!("discovery HIT {}",p.display()));return Ok(Some(ArtFrame::Fresh(Some(k),a)));
                    },
                    _=>cache::debug(format!("discovery stale/decode failed {}; rediscover",p.display())),
                }
            },
            Ok(_)=>cache::debug(format!("discovery MISS {}",req.dir.display())),
            Err(e)=>cache::debug(format!("discovery read failed: {e}")),
        }
    }
    let Some((path,art))=discover_artwork(req,candidates,decode)? else{return Ok(None);};
    // Do not persist/cache a decode across a concurrent media edit.
    let stable=fingerprint.filter(|k|art_fingerprint(&request,&artwork_candidates(req))==Some(*k));
    if let (Some(db),Some(k))=(&db,stable){if let Err(e)=db.put(&request,&k,&path,art.size){cache::debug(format!("discovery write failed: {e}"));}}
    Ok(Some(ArtFrame::Fresh(stable,art)))
}
fn cached_audio(key:&Key,pcm:&Mutex<ByteLru<Source>>,stop:&AtomicBool)->Result<Option<Source>,String>{
    check_cancel(stop)?;
    cached_audio_with(key,pcm,|p,start,len|Source::decode_preview_cancellable(p,start,len,stop))
}
fn cached_audio_with(key:&Key,pcm:&Mutex<ByteLru<Source>>,decode:impl FnOnce(&Path,f64,f64)->Result<Source,String>)->Result<Option<Source>,String>{
    if !key.enabled{return Ok(None);}
    let p=key.music.as_deref().ok_or("No MUSIC file found")?;
    if !p.is_file(){return Err(format!("Missing music: {}",p.display()));}
    let stamp=cache::pcm_key(p,key.start,key.length);
    if let Some(k)=stamp{if let Ok(mut c)=pcm.lock(){if let Some(s)=c.get(&k){cache::debug(format!("PCM HIT {} ({} bytes cached)",p.display(),c.bytes()));return Ok(Some(s));}}}
    cache::debug(format!("PCM MISS {}",p.display()));
    let s=decode(p,key.start,key.length).map_err(|e|format!("Preview {}: {e}",p.display()))?;
    if let Some(k)=stamp.filter(|k|cache::pcm_key(p,key.start,key.length)==Some(*k)){
        // Capacity, not len: account for Vec growth in the PCM decoder.
        if let Source::Pcm(samples)=&s{if let Ok(mut c)=pcm.lock(){c.insert(k,s.clone(),samples.capacity()*std::mem::size_of::<[f32;2]>());cache::debug(format!("PCM store {} bytes cached",c.bytes()));}}
    }
    Ok(Some(s))
}

// PAM carries dimensions in the same stream as RGBA pixels, so there is no
// second probe or possibility of guessing a frame size from its byte count.
pub(super) fn parse_artwork(mut bytes:Vec<u8>)->Result<Artwork,String>{
    const END:&[u8]=b"ENDHDR\n";
    let end=bytes[..bytes.len().min(512)].windows(END.len()).position(|w|w==END)
        .ok_or("Invalid artwork header")?+END.len();
    let header=std::str::from_utf8(&bytes[..end]).map_err(|_|"Invalid artwork header")?;
    let mut lines=header.lines();
    if lines.next()!=Some("P7"){return Err("Invalid artwork format".into());}
    let (mut width,mut height,mut depth,mut maxval)=(0usize,0usize,0usize,0usize);
    for line in lines{
        let mut fields=line.split_whitespace();
        let Some(key)=fields.next() else{continue;};
        let target=match key{"WIDTH"=>&mut width,"HEIGHT"=>&mut height,"DEPTH"=>&mut depth,"MAXVAL"=>&mut maxval,_=>continue};
        *target=fields.next().and_then(|v|v.parse::<usize>().ok()).ok_or("Invalid artwork dimensions or pixel format")?;
    }
    if width==0||height==0||width>MAX_ART_EDGE||height>MAX_ART_EDGE||depth!=4||maxval!=255||bytes.len()-end!=width*height*4{
        return Err("Invalid artwork dimensions or RGBA payload".into());
    }
    bytes.drain(..end);
    Ok(Artwork{size:[width,height],rgba:bytes})
}
pub(super) fn image(p:&Path)->Result<Artwork,String>{
    image_cancellable(p,&AtomicBool::new(false))
}
fn image_cancellable(p:&Path,stop:&AtomicBool)->Result<Artwork,String>{
    check_cancel(stop)?;
    let p=p.canonicalize().map_err(|e|e.to_string())?;
    let mut cmd=std::process::Command::new("ffmpeg");
    cmd.args(["-nostdin","-v","error","-i"]).arg(p).args(["-map","0:v:0","-frames:v","1","-vf",ART_SCALE,"-pix_fmt","rgba","-c:v","pam","-f","image2pipe","pipe:1"]).stderr(std::process::Stdio::inherit());
    parse_artwork(read_bounded(&mut cmd,stop,Duration::from_secs(15),MAX_ART_EDGE*MAX_ART_EDGE*4+512)?)
}
fn artwork_size(size:[usize;2],width:f32)->egui::Vec2{
    let width=width.max(0.0);
    egui::vec2(width,width*size[1] as f32/size[0].max(1) as f32)
}
pub fn show_artwork(ui:&mut egui::Ui,texture:&egui::TextureHandle){
    let size=artwork_size(texture.size(),ui.available_width());
    if size.x>0.0&&size.y>0.0{
        ui.add(egui::Image::new((texture.id(),size)));
    }
}
// One session-owned handle; reuse the selected preview when possible. If the
// player launches before preview settles, decode only artwork in a worker.
pub struct ResultArt {
    pub texture:Option<egui::TextureHandle>,
    request:Option<(ArtRequest,PathBuf)>,
    reaper:Reaper,
    job:Option<Job<Result<Option<ArtFrame>,String>>>,
}
impl ResultArt {
    pub fn poll(&mut self,ctx:&egui::Context){
        // A gameplay result does not launch artwork decode during the song.
        // History/recorded results start it on the first visible frame.
        if self.job.is_none(){if let Some((req,db))=self.request.clone(){
            match Job::spawn(&self.reaper,"quatrill-result-art",move|stop|cached_artwork(&req,&db,&[],stop)){
                Ok(job)=>self.job=Some(job),Err(e)=>{self.request=None;eprintln!("Result artwork worker: {e}");},
            }
        }}
        let Some(result)=self.job.as_mut().and_then(Job::poll) else{if self.loading(){ctx.request_repaint_after(Duration::from_millis(33));}return;};
        self.job=None;self.request=None;
        match result.and_then(|v|v){
            Ok(Some(ArtFrame::Fresh(_,art)))=>self.texture=Some(ctx.load_texture("result-art",egui::ColorImage::from_rgba_unmultiplied(art.size,&art.rgba),egui::TextureOptions::LINEAR)),
            Err(e)=>eprintln!("Result artwork: {e}"),_=>{},
        }
    }
    pub fn loading(&self)->bool{self.request.is_some()||self.job.is_some()}
    pub fn suspend(&mut self){self.job=None;}
}
pub struct Preview {
    desired:Option<Key>,settled:Option<Key>,generation:u64,changed:Instant,job:Option<(u64,Job<Decoded>)>,
    audio:Option<Audio>,pub texture:Option<egui::TextureHandle>,pub status:String,pending_art:Option<ArtFrame>,
    reaper:Reaper,textures:ByteLru<egui::TextureHandle>,pcm:Arc<Mutex<ByteLru<Source>>>,db_path:PathBuf,
}
impl Preview {
    pub fn new(db_path:PathBuf)->Self{Self{desired:None,settled:None,generation:0,changed:Instant::now(),job:None,audio:None,texture:None,status:String::new(),pending_art:None,reaper:Reaper::default(),textures:ByteLru::new(ART_BUDGET),pcm:Arc::new(Mutex::new(ByteLru::new(PCM_BUDGET))),db_path}}
    pub fn select(&mut self,c:Option<&ChartEntry>,enabled:bool){
        let key=c.filter(|c|c.root_available).map(|c|Key{music:c.music.clone(),art:ArtRequest{dir:c.simfile.parent().unwrap_or(Path::new(".")).to_path_buf(),banner:c.banner.clone(),background:c.background.clone()},start:c.preview_start.filter(|v|v.is_finite()).unwrap_or(0.0).max(0.0),length:c.preview_length.filter(|v|*v>0.0).unwrap_or(12.0).clamp(0.25,30.0),enabled});
        if self.desired!=key{if let Some((_,job))=&self.job{job.cancel();}self.generation=self.generation.wrapping_add(1);self.desired=key;self.settled=None;self.changed=Instant::now();self.audio=None;self.texture=None;self.pending_art=None;self.status=String::new();}
    }
    pub fn result_art(&self,c:&ChartEntry)->ResultArt{
        let req=ArtRequest{dir:c.simfile.parent().unwrap_or(Path::new(".")).to_path_buf(),banner:c.banner.clone(),background:c.background.clone()};
        if self.desired.as_ref().is_some_and(|k|k.art==req){
            if let Some(texture)=&self.texture{return ResultArt{texture:Some(texture.clone()),request:None,reaper:self.reaper.clone(),job:None};}
        }
        ResultArt{texture:None,request:Some((req,self.db_path.clone())),reaper:self.reaper.clone(),job:None}
    }
    pub fn active(&self)->bool{self.job.is_some()||self.audio.is_some()||self.desired!=self.settled}
    pub fn stop(&mut self){
        self.select(None,false);
        // Inactive browse no longer polls the preview job. Transfer its join
        // handle to the application media reaper rather than retaining output.
        self.job=None;
    }
    pub fn shutdown(&mut self){self.stop();self.reaper.shutdown();}
    pub fn reap(&self){self.reaper.poll();}
    fn accept(&mut self,generation:u64,result:Result<Decoded,String>){
        // Even a failed/panicking retired worker belongs to its old request.
        // It must not mark a new selection settled or clear its loading state.
        if self.generation!=generation{return;}
        let d=match result{Ok(d)=>d,Err(e)=>{eprintln!("Preview worker: {e}");self.status.clear();self.settled=self.desired.clone();return;}};
        self.settled=self.desired.clone();self.status.clear();
        match d.art{Ok(v)=>self.pending_art=v,Err(e)=>eprintln!("Preview artwork: {e}")};
        match d.audio{Ok(Some(s))=>match Audio::open(s.looped(),Some(256),1.0,crate::ticks_ns,None){Ok(a)=>{a.send(Command::MusicVolume(0.55));self.audio=Some(a);},Err(e)=>{eprintln!("Preview audio: {e}");self.status.clear();}},Ok(None)=>{},Err(e)=>{eprintln!("Preview audio: {e}");self.status.clear();}}
    }
    pub fn tick(&mut self){
        if let Some((generation,result))=self.job.as_mut().and_then(|(generation,job)|job.poll().map(|result|(*generation,result))){
            self.job=None;
            self.accept(generation,result);
        }
        if let Some(a)=self.audio.as_mut(){match a.poll(crate::ticks_ns()){Ok(s)=>{if s.stream_errors>0{self.audio=None;eprintln!("Preview audio stream error");self.status.clear();}},Err(e)=>{self.audio=None;eprintln!("Preview audio: {e}");self.status.clear();}}}
        if self.job.is_none() && self.desired!=self.settled && self.changed.elapsed()>=Duration::from_millis(220){if let Some(key)=self.desired.clone(){
            self.status="Loading preview".into();
            let generation=self.generation;let textures=self.textures.keys();let pcm=Arc::clone(&self.pcm);let db_path=self.db_path.clone();
            match Job::spawn(&self.reaper,"quatrill-preview",move|stop|{
                let audio=cached_audio(&key,&pcm,stop);let art=cached_artwork(&key.art,&db_path,&textures,stop);Decoded{audio,art}
            }){Ok(job)=>self.job=Some((generation,job)),Err(e)=>{self.settled=self.desired.clone();eprintln!("Preview worker: {e}");self.status.clear();}}

        }}
    }
    pub fn upload(&mut self,ctx:&egui::Context){
        if let Some(frame)=self.pending_art.take(){match frame{
            ArtFrame::Cached(k)=>{self.texture=self.textures.get(&k);if self.texture.is_none(){self.settled=None;}},
            ArtFrame::Fresh(key,art)=>{
                let bytes=art.rgba.len();let texture=ctx.load_texture("library-art",egui::ColorImage::from_rgba_unmultiplied(art.size,&art.rgba),egui::TextureOptions::LINEAR);
                if let Some(k)=key{self.textures.insert(k,texture.clone(),bytes);cache::debug(format!("art texture store {} bytes cached",self.textures.bytes()));}
                self.texture=Some(texture);
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Fixture(PathBuf);
    impl Fixture{
        fn new(names:&[&str])->Self{
            static NEXT:std::sync::atomic::AtomicUsize=std::sync::atomic::AtomicUsize::new(0);
            let dir=std::env::temp_dir().join(format!("quatrill-art-{}-{}",std::process::id(),NEXT.fetch_add(1,std::sync::atomic::Ordering::Relaxed)));
            std::fs::create_dir(&dir).unwrap();
            let fixture=Self(dir);
            for name in names{std::fs::write(fixture.0.join(name),b"fixture").unwrap();}
            fixture
        }
        fn request(&self,banner:Option<&str>,background:Option<&str>)->ArtRequest{
            ArtRequest{dir:self.0.clone(),banner:banner.map(|p|self.0.join(p)),background:background.map(|p|self.0.join(p))}
        }
    }
    impl Drop for Fixture{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);}}
    #[test]
    fn r06_stopped_preview_discards_inflight_generation() {
        let f = Fixture::new(&[]);
        let mut preview = Preview::new(f.0.join("media.db"));
        preview.desired = Some(Key { music: None, art: f.request(None, None),
                                    start: 0.0, length: 12.0, enabled: false });
        let generation = preview.generation;
        preview.stop();
        assert_ne!(preview.generation, generation);
        // Inject a completed stale decode; no real worker, SDL or CPAL needed.
        preview.accept(generation,Ok(Decoded { audio: Ok(None),
            art: Ok(Some(ArtFrame::Fresh(None, Artwork { size: [1, 1], rgba: vec![0; 4] })))
        }));
        assert!(preview.pending_art.is_none());
        assert!(preview.audio.is_none());
        assert!(preview.job.is_none());
        assert!(!preview.active());
    }

    #[test]
    fn stale_preview_failure_does_not_settle_new_selection(){
        let f=Fixture::new(&[]);
        let mut preview=Preview::new(f.0.join("media.db"));
        let old=preview.generation;
        preview.generation=old.wrapping_add(1);
        preview.desired=Some(Key{music:None,art:f.request(None,None),start:0.0,length:12.0,enabled:false});
        preview.status="Loading preview".into();
        preview.accept(old,Err("retired worker failed".into()));
        assert!(preview.settled.is_none());
        assert_eq!(preview.status,"Loading preview");
        preview.accept(preview.generation,Err("current worker failed".into()));
        assert!(preview.settled==preview.desired);
        assert!(preview.status.is_empty());
    }

    #[test]
    fn stop_retires_preview_without_waiting_for_worker(){
        let f=Fixture::new(&[]);
        let mut preview=Preview::new(f.0.join("media.db"));
        let (tx,rx)=std::sync::mpsc::channel();
        let (done_tx,done)=std::sync::mpsc::channel();
        let job=Job::spawn(&preview.reaper,"test-preview-stop",move|stop|{
            let released=rx.recv_timeout(Duration::from_secs(2)).is_ok();
            done_tx.send(released&&stop.load(std::sync::atomic::Ordering::Relaxed)).unwrap();
            Decoded{audio:Ok(None),art:Ok(None)}
        }).unwrap();
        preview.job=Some((preview.generation,job));
        preview.stop();
        assert!(!preview.active());
        tx.send(()).unwrap();
        preview.shutdown();
        assert!(done.recv().unwrap());
    }

    #[test]
    fn result_art_suspension_keeps_request_without_live_job(){
        let f=Fixture::new(&[]);let reaper=Reaper::default();
        let mut art=ResultArt{texture:None,request:Some((f.request(None,None),f.0.join("media.db"))),reaper:reaper.clone(),job:None};
        assert!(art.loading());assert!(art.job.is_none());
        let (tx,rx)=std::sync::mpsc::channel();
        art.job=Some(Job::spawn(&reaper,"test-art",move|stop|{rx.recv().unwrap();check_cancel(stop)?;Ok(None)}).unwrap());
        art.suspend();assert!(art.job.is_none()&&art.request.is_some());
        tx.send(()).unwrap();reaper.shutdown();
    }

    #[test]
    fn movie_banner_uses_static_sibling_or_background(){
        let f=Fixture::new(&["Mina-bn.avi","Mina-bn.png","Mina-bg1.jpg","Jubo.png"]);
        let c=artwork_candidates(&f.request(Some("Mina-bn.avi"),Some("Mina-bg1.jpg")));
        assert_eq!(c.banners,vec![f.0.join("Mina-bn.png")]);
        assert_eq!(c.backgrounds,vec![f.0.join("Mina-bg1.jpg")]);
        let f=Fixture::new(&["BALDR banner vid.avi","BALDR bg1.jpg","BALDR bg2.jpg","FaceofFact.png","lkred1.png"]);
        let c=artwork_candidates(&f.request(Some("BALDR banner vid.avi"),Some("BALDR bg1.jpg")));
        assert!(c.banners.is_empty());
        assert_eq!(c.inferred,vec![f.0.join("FaceofFact.png"),f.0.join("lkred1.png")]);
        assert_eq!(c.backgrounds,vec![f.0.join("BALDR bg1.jpg"),f.0.join("BALDR bg2.jpg")]);
    }
    #[test]
    fn explicit_static_banner_wins_and_untagged_background_is_found(){
        let f=Fixture::new(&["cover.png","other-bn.png","other-bg1.jpg","CDTitle.png"]);
        let req=f.request(Some("cover.png"),Some("other-bg1.jpg"));
        let art=load_artwork_with(&req,|p|{assert!(p.ends_with("cover.png"));parse_artwork(pam(320,100))}).unwrap().unwrap();
        assert_eq!(art.size,[320,100]);
        let f=Fixture::new(&["bg1.JPG","bg2.jpg","CDTitle.png"]);
        let c=artwork_candidates(&f.request(None,None));
        assert_eq!(c.backgrounds,vec![f.0.join("bg1.JPG"),f.0.join("bg2.jpg")]);
        assert!(c.inferred.is_empty());
    }
    #[test]
    fn broken_banner_falls_back_and_movie_only_has_no_artwork(){
        let f=Fixture::new(&["BN.PNG","bg.jpg","movie.avi"]);
        let req=f.request(Some("bn.png"),Some("bg.jpg"));
        let mut attempted=Vec::new();
        let art=load_artwork_with(&req,|p|{attempted.push(p.to_path_buf());if p.ends_with("BN.PNG"){Err("bad image".into())}else{parse_artwork(pam(2,2))}}).unwrap().unwrap();
        assert_eq!(attempted,vec![f.0.join("BN.PNG"),f.0.join("bg.jpg")]);assert_eq!(art.size,[2,2]);
        let f=Fixture::new(&["movie.avi","Charter.png"]);
        assert!(load_artwork_with(&f.request(Some("movie.avi"),None),|_|panic!("must not decode video or named auxiliary artwork")).unwrap().is_none());
    }
    #[test]
    fn geometry_precedes_background_and_ranks_by_ratio(){
        let f=Fixture::new(&["movie.avi","a.png","FaceofFact.png","b.png","lkred1.png","CDTitle.png","bg.jpg"]);
        let req=f.request(Some("movie.avi"),Some("bg.jpg"));
        let art=load_artwork_with(&req,|p|{
            let (w,h)=match p.file_name().unwrap().to_str().unwrap(){
                "a.png"=>(400,100),"FaceofFact.png"=>(512,160),"b.png"=>(256,80),"lkred1.png"=>(96,30),
                _=>panic!("must not decode background or named CDTitle when a banner is found"),
            };parse_artwork(pam(w,h))
        }).unwrap().unwrap();
        assert_eq!(art.size,[512,160]);
    }
    #[test]
    fn geometry_rejects_small_or_nonwide_images_and_falls_back(){
        let f=Fixture::new(&["square.png","wide-logo.png","tiny.png","broken.png","landscape.jpg","bg.jpg"]);
        let req=f.request(None,Some("bg.jpg"));
        let art=load_artwork_with(&req,|p|{
            let (w,h)=match p.file_name().unwrap().to_str().unwrap(){
                "square.png"=>(200,200),"tiny.png"=>(160,50),"landscape.jpg"=>(640,360),"bg.jpg"=>(640,480),
                "broken.png"=>return Err("invalid".into()),_=>panic!("must not decode named logo"),
            };parse_artwork(pam(w,h))
        }).unwrap().unwrap();
        assert_eq!(art.size,[640,480]);
        for size in [[0,0],[160,50],[300,30],[640,360],[400,400],[1000,100]]{assert!(banner_score(size).is_none());}
        assert_eq!(banner_score([256,80]),Some(0.0));
        assert!(banner_score([400,100]).is_some());
    }
    #[test]
    fn media_discovery_and_texture_hits_skip_candidate_decodes(){
        let f=Fixture::new(&["a.png","b.png","bg.jpg"]);
        let req=f.request(None,Some("bg.jpg"));let db=f.0.join("media.db");
        let mut calls=Vec::new();
        let first=cached_artwork_with(&req,&db,&[],|p|{
            calls.push(p.to_path_buf());parse_artwork(if p.ends_with("a.png"){pam(400,100)}else{pam(256,80)})
        }).unwrap().unwrap();
        let ArtFrame::Fresh(Some(k),_)=first else{panic!("expected cacheable artwork");};
        assert_eq!(calls,vec![f.0.join("a.png"),f.0.join("b.png")]);
        assert!(matches!(cached_artwork_with(&req,&db,&[k],|_|panic!("texture hit must not decode")).unwrap(),Some(ArtFrame::Cached(hit)) if hit==k));
        // New application instance: no textures, but the SQLite winner survives.
        let second=cached_artwork_with(&req,&db,&[],|p|{assert!(p.ends_with("b.png"));parse_artwork(pam(256,80))}).unwrap();
        assert!(matches!(second,Some(ArtFrame::Fresh(Some(hit),_)) if hit==k));
        // A new named banner must defeat the old inferred winner.
        std::fs::write(f.0.join("new-bn.png"),b"new").unwrap();
        let third=cached_artwork_with(&req,&db,&[k],|p|{assert!(p.ends_with("new-bn.png"));parse_artwork(pam(512,160))}).unwrap();
        let Some(ArtFrame::Fresh(Some(k2),_))=third else{panic!("inventory change must miss");};assert_ne!(k,k2);
        std::fs::write(f.0.join("new-bn.png"),b"replaced").unwrap();
        let fourth=cached_artwork_with(&req,&db,&[k2],|p|{assert!(p.ends_with("new-bn.png"));parse_artwork(pam(320,100))}).unwrap();
        assert!(matches!(fourth,Some(ArtFrame::Fresh(Some(hit),_)) if hit!=k2));
    }
    #[test]
    fn media_discovery_failure_retries_and_db_failure_is_nonfatal(){
        let f=Fixture::new(&["a-bn.png","bg.jpg"]);let req=f.request(None,Some("bg.jpg"));let db=f.0.join("media.db");
        assert!(cached_artwork_with(&req,&db,&[],|_|parse_artwork(pam(256,80))).unwrap().is_some());
        let result=cached_artwork_with(&req,&db,&[],|p|if p.ends_with("a-bn.png"){Err("broken".into())}else{parse_artwork(pam(640,480))}).unwrap();
        assert!(matches!(result,Some(ArtFrame::Fresh(_,a)) if a.size==[640,480]));
        let bad_db=f.0.join("a-bn.png").join("media.db");
        assert!(cached_artwork_with(&req,&bad_db,&[],|_|parse_artwork(pam(256,80))).unwrap().is_some());
    }
    #[test]
    fn media_pcm_cache_shares_arc_and_checks_segment(){
        let f=Fixture::new(&["music.mp3"]);let pcm=Mutex::new(ByteLru::new(PCM_BUDGET));
        let mut key=Key{music:Some(f.0.join("music.mp3")),art:f.request(None,None),start:0.0,length:12.0,enabled:true};
        let a=cached_audio_with(&key,&pcm,|_,_,_|Ok(Source::Pcm(vec![[0.0,0.0];32].into()))).unwrap().unwrap();
        let b=cached_audio_with(&key,&pcm,|_,_,_|panic!("PCM hit must not decode")).unwrap().unwrap();
        let (Source::Pcm(a),Source::Pcm(b))=(a,b) else{panic!("expected PCM");};assert!(Arc::ptr_eq(&a,&b));
        key.start=1.0;let c=cached_audio_with(&key,&pcm,|_,_,_|Ok(Source::Pcm(vec![[1.0,1.0];32].into()))).unwrap().unwrap();
        let Source::Pcm(c)=c else{panic!("expected PCM");};assert!(!Arc::ptr_eq(&a,&c));
        key.enabled=false;assert!(cached_audio_with(&key,&pcm,|_,_,_|panic!("disabled preview must not decode")).unwrap().is_none());
    }
    fn pam(w:usize,h:usize)->Vec<u8>{
        let mut data=format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n").into_bytes();
        data.extend(std::iter::repeat_n(127,w*h*4));
        data
    }
    #[test]
    fn artwork_dimensions_and_alpha_are_preserved(){
        for (w,h) in [(640,100),(400,400),(200,600),(1024,768)]{
            let art=parse_artwork(pam(w,h)).unwrap();
            assert_eq!(art.size,[w,h]);assert_eq!(art.rgba.len(),w*h*4);
            assert!(art.rgba.iter().all(|&v|v==127));
            for width in [180.0,384.0,500.5,720.0]{
                let shown=artwork_size(art.size,width);
                assert_eq!(shown.x,width);
                assert!((shown.y/width-h as f32/w as f32).abs()<0.00001);
            }
        }
    }
    #[test]
    fn malformed_artwork_is_rejected(){
        assert!(parse_artwork(vec![]).is_err());
        assert!(parse_artwork(pam(0,10)).is_err());
        assert!(parse_artwork(pam(MAX_ART_EDGE+1,1)).is_err());
        let mut truncated=pam(2,2);truncated.pop();
        assert!(parse_artwork(truncated).is_err());
    }
}
