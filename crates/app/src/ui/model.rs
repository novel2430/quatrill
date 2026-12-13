//! Library state and pure query model; no rendering or audio dependency.
use quatrill_content::library::ChartEntry;
use nucleo_matcher::{Matcher,Config,Utf32Str,pattern::{Pattern,CaseMatching,Normalization}};
use serde::{Serialize,Deserialize};
use std::{collections::{BTreeMap,BTreeSet},path::{Path,PathBuf}};
#[derive(Clone,Default,Serialize,Deserialize)]
#[serde(default)]
pub struct Preferences { pub theme:String,pub pack:String,pub root:Option<PathBuf>,pub scope:String,pub favorites:BTreeSet<String>,pub recent:Vec<String>,pub selected:Option<String>,pub preview:bool,
    pub songs_dirs:Option<Vec<PathBuf>>,pub pack_panel_width:Option<f32>,pub detail_panel_width:Option<f32>, pub gameplay:super::gameplay::Options, pub song_offsets:BTreeMap<String,f64>, pub navigation:super::navigation::preferences::Preferences }
impl Preferences {
    pub fn song_correction(&self,key:&str)->f64{crate::timing::normalize_ms(self.song_offsets.get(key).copied().unwrap_or(0.0))}
    pub fn set_song_correction(&mut self,key:String,value:f64){
        let value=crate::timing::normalize_ms(value);
        if value==0.0{self.song_offsets.remove(&key);}else{self.song_offsets.insert(key,value);}
    }
    pub fn load(p:&Path)->Result<Self,String>{match std::fs::read_to_string(p){Ok(s)=>toml::from_str(&s).map_err(|e|e.to_string()),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(Self{theme:"fog".into(),preview:true,..Default::default()}),Err(e)=>Err(e.to_string())}}
    pub fn save(&self,p:&Path)->Result<(),String>{std::fs::create_dir_all(p.parent().ok_or("invalid preferences path")?).map_err(|e|e.to_string())?;let tmp=p.with_extension("tmp");std::fs::write(&tmp,toml::to_string(self).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;std::fs::rename(tmp,p).map_err(|e|e.to_string())}
}
/// Widths are egui logical points, including panel margins.
/// Scale down minimums on narrow windows instead of starving the song list.
#[derive(Clone,Copy,Debug)]
pub struct PanelWidths {pub pack:f32,pub detail:f32,pub pack_min:f32,pub pack_max:f32,pub detail_min:f32,pub center_min:f32}
pub fn panel_widths(width:f32,pack:Option<f32>,detail:Option<f32>)->PanelWidths{
    let w=width.max(0.0);
    let pack_min=(w*0.20).min(180.0);
    let detail_min=(w*0.28).min(260.0);
    let center_min=(w*0.40).min(360.0);
    let detail_max=(w-pack_min-center_min).max(detail_min);
    let detail=detail.filter(|v|v.is_finite()).unwrap_or((w*0.35).min(560.0)).clamp(detail_min,detail_max);
    let pack_max=(w-detail-center_min).max(pack_min);
    let pack=pack.filter(|v|v.is_finite()).unwrap_or((w*0.23).min(360.0)).clamp(pack_min,pack_max);
    PanelWidths{pack,detail,pack_min,pack_max,detail_min,center_min}
}

pub fn config_dir()->Result<PathBuf,String>{std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p|p.is_absolute()).or_else(||std::env::var_os("HOME").map(|p|PathBuf::from(p).join(".config"))).map(|p|p.join("quatrill")).ok_or("HOME or XDG_CONFIG_HOME required".into())}
#[derive(Clone,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub struct SongKey(pub PathBuf,pub String,pub String);
impl SongKey {pub fn of(c:&ChartEntry)->Self{Self(c.root.clone(),c.pack.clone(),c.song.clone())}}
#[derive(Clone,Debug)]
pub struct SongRow {pub key:SongKey,pub charts:Vec<usize>,pub score:u32}
#[derive(Clone,Copy,PartialEq,Eq,Debug)]
pub enum Sort { Relevance, Title, Msd, Recent }
#[derive(Clone,PartialEq)]
pub struct Filter { pub text:String,pub min:f32,pub max:f32,pub limit:bool,pub rate:f32,pub sort:Sort }
impl Default for Filter {fn default()->Self{Self{text:String::new(),min:0.0,max:40.0,limit:false,rate:1.0,sort:Sort::Relevance}}}
impl Filter {
    pub fn searching(&self)->bool{!self.text.trim().is_empty()}
}
/// Search is a temporary view, independent of the persisted Pack/root selection.
/// Collections remain restricted to their chart membership even during search.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum SearchScope { AllPacks, Favorites, Recent }
impl SearchScope {
    pub fn of(f:&Filter,p:&Preferences)->Option<Self>{
        f.searching().then(||match p.scope.as_str(){"favorites"=>Self::Favorites,"recent"=>Self::Recent,_=>Self::AllPacks})
    }
    pub fn label(self)->&'static str{match self{Self::AllPacks=>"All packs",Self::Favorites=>"Favorites",Self::Recent=>"Recently played"}}
}
pub fn browse_label(p:&Preferences)->&str{
    match p.scope.as_str(){"favorites"=>"Favorites","recent"=>"Recently played",_ if !p.pack.is_empty()=>&p.pack,_=>"Your music"}
}

pub fn rating(c:&ChartEntry,rate:f32)->Option<f32>{c.msd.as_ref()?.at_rate(rate).ok().map(|v|v[0])}
pub fn title(c:&ChartEntry)->&str{if c.title.is_empty(){&c.song}else{&c.title}}
/// Display chart extent at the selected playback rate, rounded to whole seconds.
pub fn duration_label(duration_us:i64,rate:f32)->String {
    if !rate.is_finite() || rate<=0.0 {return "—".into();}
    let seconds=(duration_us.max(0) as f64/1_000_000.0/f64::from(rate)).round() as u64;
    format!("{}:{:02}",seconds/60,seconds%60)
}
/// Number of equal-width cells fitting a row, including gaps.
pub fn detail_columns(width:f32,gap:f32,min_cell:f32,max_columns:usize)->usize {
    (((width.max(0.0)+gap)/(min_cell+gap)).floor() as usize).clamp(1,max_columns)
}
/// Statistics use balanced rows: four, two, or one column.
pub fn stat_columns(width:f32,gap:f32)->usize {
    match detail_columns(width,gap,132.0,4) {4=>4,2|3=>2,_=>1}
}

pub fn haystacks(charts:&[ChartEntry])->Vec<String>{charts.iter().map(|c|format!("{} {} {} {} {} {} {} {}",c.title,c.subtitle,c.artist,c.pack,c.song,c.credit,c.description,c.difficulty)).collect()}
pub fn query(charts:&[ChartEntry],hay:&[String],f:&Filter,p:&Preferences)->Vec<SongRow>{
    let search=SearchScope::of(f,p);
    let mut matcher=Matcher::new(Config::DEFAULT);let pattern=Pattern::parse(&f.text,CaseMatching::Ignore,Normalization::Smart);let mut scratch=vec![];
    let mut groups=BTreeMap::<SongKey,SongRow>::new();
    for (i,c) in charts.iter().enumerate(){
        if search.is_none() && !p.pack.is_empty() && (c.pack!=p.pack || p.root.as_ref().is_some_and(|r|r!=&c.root)){continue;}
        if p.scope=="favorites" && !p.favorites.contains(&c.chart_id){continue;}
        if p.scope=="recent" && !p.recent.contains(&c.chart_id){continue;}
        if f.limit && !rating(c,f.rate).is_some_and(|n|n>=f.min&&n<=f.max){continue;}
        let score=if search.is_none(){0}else{let Some(s)=pattern.score(Utf32Str::new(&hay[i],&mut scratch),&mut matcher)else{continue;};s};
        let key=SongKey::of(c);let row=groups.entry(key.clone()).or_insert(SongRow{key,charts:vec![],score:0});row.charts.push(i);row.score=row.score.max(score);
    }
    let msd=|i:usize|rating(&charts[i],f.rate).unwrap_or(f32::INFINITY);
    let mut rows=groups.into_values().collect::<Vec<_>>();
    for r in &mut rows{r.charts.sort_by(|a,b|msd(*a).total_cmp(&msd(*b)).then_with(||a.cmp(b)));}
    let recent=|r:&SongRow|r.charts.iter().filter_map(|i|p.recent.iter().position(|id|id==&charts[*i].chart_id)).min().unwrap_or(usize::MAX);
    rows.sort_by(|a,b|{let by=match f.sort{Sort::Relevance=>b.score.cmp(&a.score),Sort::Title=>std::cmp::Ordering::Equal,Sort::Msd=>msd(a.charts[0]).total_cmp(&msd(b.charts[0])),Sort::Recent=>recent(a).cmp(&recent(b))};by.then_with(||title(&charts[a.charts[0]]).to_lowercase().cmp(&title(&charts[b.charts[0]]).to_lowercase())).then_with(||a.key.cmp(&b.key))});rows
}

#[cfg(test)]
mod query_tests {
    use super::*;
    fn chart(root:&str,pack:&str,song:&str,id:&str,msd:f32)->ChartEntry{
        ChartEntry{root:root.into(),pack:pack.into(),song:song.into(),simfile:PathBuf::from(root).join(pack).join(song).join("test.sm"),chart_index:0,chart_id:id.into(),title:song.into(),subtitle:String::new(),artist:"Example Artist".into(),description:String::new(),credit:"Charter".into(),difficulty:"Hard".into(),meter:"8".into(),music:None,banner:None,background:None,preview_start:None,preview_length:None,bpm_min:Some(120.0),bpm_max:Some(120.0),note_count:100,duration_us:60_000_000,msd:Some(quatrill_content::difficulty::MsdTable{rates:[[msd;8];14]}),root_available:true}
    }
    #[test]fn group_filter_and_scope(){let c=vec![chart("/a","Pack","Morning Light","a",8.0),chart("/a","Pack","Morning Light","b",12.0),chart("/b","Pack","Morning Light","c",9.0),chart("/a","Other","Night","d",7.0)];let h=haystacks(&c);let mut f=Filter::default();let mut p=Preferences::default();assert_eq!(query(&c,&h,&f,&p).len(),3);f.text="mrng charter".into();f.limit=true;f.min=7.5;f.max=10.0;let r=query(&c,&h,&f,&p);assert_eq!(r.len(),2);assert_eq!(r.iter().map(|r|r.charts.len()).sum::<usize>(),2);p.root=Some("/a".into());p.pack="Pack".into();assert_eq!(query(&c,&h,&f,&p).len(),2);p.scope="favorites".into();assert!(query(&c,&h,&f,&p).is_empty());p.favorites.insert("a".into());assert_eq!(query(&c,&h,&f,&p).len(),1);}
    #[test]fn cross_pack_search_preserves_browse_scope_and_song_identity(){
        let c=vec![chart("/a","Pack A","Morning Light","a",8.0),chart("/a","Pack B","Morning Light","b",9.0),chart("/b","Pack A","Morning Light","c",10.0),chart("/a","Pack A","Night","d",6.0)];
        let h=haystacks(&c);let mut f=Filter::default();let p=Preferences{pack:"Pack A".into(),root:Some("/a".into()),..Default::default()};
        let original=query(&c,&h,&f,&p).into_iter().map(|r|r.key).collect::<Vec<_>>();
        assert_eq!(original.len(),2);assert_eq!(browse_label(&p),"Pack A");
        // Keep a fuzzy omission in each token, but require an o: the Night
        // control haystack has no o. Shorter tokens can match across metadata.
        f.text="mornng lght".into();assert_eq!(SearchScope::of(&f,&p),Some(SearchScope::AllPacks));
        let rows=query(&c,&h,&f,&p);assert_eq!(rows.len(),3);
        for entry in &c[..3]{assert!(rows.iter().any(|r|r.key==SongKey::of(entry)));}
        assert_eq!(p.pack,"Pack A");assert_eq!(p.root.as_deref(),Some(Path::new("/a")));
        f.text="zzzzzzzz".into();assert!(query(&c,&h,&f,&p).is_empty());
        for text in ["", "  \t "]{f.text=text.into();assert_eq!(SearchScope::of(&f,&p),None);assert_eq!(query(&c,&h,&f,&p).into_iter().map(|r|r.key).collect::<Vec<_>>(),original);}
    }
    #[test]fn collection_search_stays_within_membership_across_roots(){
        let c=vec![chart("/a","A","Light","a",8.0),chart("/b","B","Light","b",9.0),chart("/b","B","Light","c",10.0)];let h=haystacks(&c);
        let f=Filter{text:"light".into(),sort:Sort::Recent,..Default::default()};
        let mut p=Preferences{scope:"favorites".into(),favorites:BTreeSet::from(["a".into(),"c".into()]),recent:vec!["b".into(),"a".into()],..Default::default()};
        assert_eq!(SearchScope::of(&f,&p),Some(SearchScope::Favorites));assert_eq!(browse_label(&p),"Favorites");
        let indices=|p:&Preferences|query(&c,&h,&f,p).into_iter().flat_map(|r|r.charts).collect::<Vec<_>>();
        assert_eq!(indices(&p),vec![0,2]);
        p.scope="recent".into();assert_eq!(SearchScope::of(&f,&p),Some(SearchScope::Recent));assert_eq!(browse_label(&p),"Recently played");assert_eq!(indices(&p),vec![1,0]);
        p.recent.clear();assert!(indices(&p).is_empty());
    }
    #[test]fn cross_pack_search_keeps_msd_and_sort_filters(){
        let mut c=vec![chart("/a","A","Light Z","a",8.0),chart("/b","B","Light A","b",9.0),chart("/b","B","Light B","c",12.0)];
        // The first chart passes at 1.0x but exceeds the range at 1.2x.
        c[0].msd.as_mut().unwrap().rates[4..].fill([20.0;8]);
        let h=haystacks(&c);let p=Preferences{pack:"A".into(),root:Some("/a".into()),..Default::default()};
        let mut f=Filter{text:"light".into(),limit:true,min:7.0,max:10.0,rate:1.2,sort:Sort::Title};
        assert_eq!(query(&c,&h,&f,&p)[0].charts,vec![1]);assert_eq!(query(&c,&h,&f,&p).len(),1);
        f.rate=1.0;assert_eq!(query(&c,&h,&f,&p).len(),2);f.rate=1.2;
        f.limit=false;assert_eq!(query(&c,&h,&f,&p).into_iter().map(|r|r.charts[0]).collect::<Vec<_>>(),vec![1,2,0]);
        f.sort=Sort::Msd;assert_eq!(query(&c,&h,&f,&p).into_iter().map(|r|r.charts[0]).collect::<Vec<_>>(),vec![1,2,0]);
    }
    #[test]fn song_offset_preferences_are_isolated_and_resettable(){
        let mut prefs:Preferences=toml::from_str("[gameplay]\noffset_ms = -12.5").unwrap();
        assert_eq!(prefs.gameplay.offset_ms,-12.5);assert_eq!(prefs.gameplay.visual_offset_ms,0.0);
        assert_eq!(prefs.song_correction("song1:a"),0.0);
        prefs.set_song_correction("song1:a".into(),-35.4);
        prefs.set_song_correction("song1:b".into(),700.0);
        let raw=toml::to_string(&prefs).unwrap();
        let mut next:Preferences=toml::from_str(&raw).unwrap();
        assert_eq!(next.song_correction("song1:a"),-35.4);assert_eq!(next.song_correction("song1:b"),500.0);
        assert_eq!(next.song_correction("song1:c"),0.0);
        next.set_song_correction("song1:a".into(),0.0);assert!(!next.song_offsets.contains_key("song1:a"));
        next.set_song_correction("song1:b".into(),f64::NAN);assert!(next.song_offsets.is_empty());
    }
    #[test]fn calibration_apply_and_gameplay_reset_preserve_other_offsets(){
        use crate::calibration::Mode;
        let mut p=Preferences::default();
        p.gameplay.offset_ms=-12.5;p.gameplay.visual_offset_ms=6.0;
        p.gameplay.speed=800.0;
        p.set_song_correction("song1:a".into(),-35.4);
        let mut expected=p.gameplay.clone();expected.offset_ms=-18.2;
        p.gameplay.apply_calibration(Mode::Audio,-18.2);assert_eq!(p.gameplay,expected);
        expected.visual_offset_ms=25.3;
        p.gameplay.apply_calibration(Mode::Visual,25.3);assert_eq!(p.gameplay,expected);
        let saved=toml::to_string(&p).unwrap();
        let mut next:Preferences=toml::from_str(&saved).unwrap();
        assert_eq!(next.gameplay,expected);assert_eq!(next.song_correction("song1:a"),-35.4);
        next.gameplay.reset_gameplay();
        let mut defaults=super::super::gameplay::Options::default();defaults.offset_ms=-18.2;defaults.visual_offset_ms=25.3;
        assert_eq!(next.gameplay,defaults);assert_eq!(next.song_correction("song1:a"),-35.4);
    }
    #[test]fn preference_roundtrip(){let mut p=Preferences::default();p.theme="matcha".into();p.favorites.insert("q1:test".into());p.root=Some("/tmp/Songs".into());let raw=toml::to_string(&p).unwrap();let out:Preferences=toml::from_str(&raw).unwrap();assert_eq!(out.theme,p.theme);assert_eq!(out.favorites,p.favorites);assert_eq!(out.root,p.root);}
}

#[cfg(test)]
mod panel_tests {
    use super::*;
    #[test] fn default_panels_are_wider(){
        let p=panel_widths(1200.0,None,None);
        assert!((p.pack-276.0).abs()<0.01);
        assert!((p.detail-420.0).abs()<0.01);
        assert!(1200.0-p.pack-p.detail>=p.center_min);
    }
    #[test] fn panel_limits_keep_room_for_songs(){
        for w in [0.0,320.0,640.0,800.0,1200.0,1920.0,3840.0]{
            for saved in [None,Some(10000.0),Some(-10.0),Some(f32::NAN)]{
                let p=panel_widths(w,saved,saved);
                assert!(p.pack>=p.pack_min&&p.pack<=p.pack_max);
                assert!(p.detail>=p.detail_min);
                assert!(w-p.pack_max-p.detail+0.01>=p.center_min);
            }
        }
    }
    #[test] fn old_preferences_and_saved_widths(){
        let mut p:Preferences=toml::from_str("theme = \"fog\"\n").unwrap();
        assert!(p.pack_panel_width.is_none()&&p.detail_panel_width.is_none());
        p.pack_panel_width=Some(300.0);p.detail_panel_width=Some(450.0);
        let restored:Preferences=toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
        assert_eq!(restored.pack_panel_width,p.pack_panel_width);
        assert_eq!(restored.detail_panel_width,p.detail_panel_width);
    }
}

#[cfg(test)]
mod detail_tests {
    use super::*;
    #[test] fn duration_uses_minutes_and_seconds(){
        for (us,rate,expected) in [(0,1.0,"0:00"),(9_000_000,1.0,"0:09"),
            (59_600_000,1.0,"1:00"),(155_000_000,1.0,"2:35"),
            (120_000_000,1.5,"1:20"),(3_605_000_000,1.0,"60:05"),(-1,1.0,"0:00")] {
            assert_eq!(duration_label(us,rate),expected);
        }
        assert_eq!(duration_label(1,0.0),"—");
        assert_eq!(duration_label(1,f32::NAN),"—");
    }
    #[test] fn responsive_detail_columns(){
        for (width,stats,choices) in [(160.0,1,1),(240.0,1,2),(272.0,2,2),
            (384.0,2,3),(552.0,4,4),(800.0,4,4)] {
            assert_eq!(stat_columns(width,8.0),stats);
            assert_eq!(detail_columns(width,8.0,112.0,4),choices);
        }
        for width in 1..=1200 {
            let width=width as f32;
            for n in [stat_columns(width,8.0),detail_columns(width,8.0,112.0,4)] {
                let cell=(width-8.0*(n-1) as f32)/n as f32;
                assert!(cell>0.0);
                assert!((cell*n as f32+8.0*(n-1) as f32-width).abs()<0.01);
            }
        }
    }
}

#[cfg(test)]
mod r07_preferences_tests {
    use super::*;
    #[test]fn songs_paths_roundtrip(){
        let old:Preferences=toml::from_str("theme = 'fog'").unwrap();assert!(old.songs_dirs.is_none());
        let mut p=old;p.songs_dirs=Some(vec![PathBuf::from("/tmp/Songs with spaces")]);
        let restored:Preferences=toml::from_str(&toml::to_string(&p).unwrap()).unwrap();assert_eq!(restored.songs_dirs,p.songs_dirs);
    }
}
