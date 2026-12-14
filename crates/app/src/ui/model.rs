//! Library state and pure query model; no rendering or audio dependency.
use quatrill_content::library::ChartEntry;
use super::search::FuzzyQuery;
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
/// Both counts describe the same filtered view, not the entire database.
pub fn visible_counts(rows:&[SongRow])->(usize,usize){(rows.len(),rows.iter().map(|r|r.charts.len()).sum())}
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
    let mut query=search.as_ref().map(|_|FuzzyQuery::new(&f.text));
    let mut groups=BTreeMap::<SongKey,SongRow>::new();
    for (i,c) in charts.iter().enumerate(){
        if search.is_none() && !p.pack.is_empty() && (c.pack!=p.pack || p.root.as_ref().is_some_and(|r|r!=&c.root)){continue;}
        if p.scope=="favorites" && !p.favorites.contains(&c.chart_id){continue;}
        if p.scope=="recent" && !p.recent.contains(&c.chart_id){continue;}
        if f.limit && !rating(c,f.rate).is_some_and(|n|n>=f.min&&n<=f.max){continue;}
        let score=if let Some(query)=query.as_mut(){let Some(s)=query.score(&hay[i])else{continue;};s}else{0};
        let key=SongKey::of(c);let row=groups.entry(key.clone()).or_insert(SongRow{key,charts:vec![],score:0});row.charts.push(i);row.score=row.score.max(score);
    }
    let msd=|i:usize|rating(&charts[i],f.rate).unwrap_or(f32::INFINITY);
    let mut rows=groups.into_values().collect::<Vec<_>>();
    for r in &mut rows{r.charts.sort_by(|a,b|msd(*a).total_cmp(&msd(*b)).then_with(||a.cmp(b)));}
    let recent=|r:&SongRow|r.charts.iter().filter_map(|i|p.recent.iter().position(|id|id==&charts[*i].chart_id)).min().unwrap_or(usize::MAX);
    rows.sort_by(|a,b|{let by=match f.sort{Sort::Relevance=>b.score.cmp(&a.score),Sort::Title=>std::cmp::Ordering::Equal,Sort::Msd=>msd(a.charts[0]).total_cmp(&msd(b.charts[0])),Sort::Recent=>recent(a).cmp(&recent(b))};by.then_with(||title(&charts[a.charts[0]]).to_lowercase().cmp(&title(&charts[b.charts[0]]).to_lowercase())).then_with(||a.key.cmp(&b.key))});rows
}

#[cfg(test)]
mod query_tests;

#[cfg(test)]
mod panel_tests;

#[cfg(test)]
mod detail_tests;

#[cfg(test)]
mod r07_preferences_tests;
