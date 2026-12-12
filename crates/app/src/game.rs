use quatrill_core::{autoplay::AutoPlayer,chart::CompiledChart,judgment::{Edge,Engine,Judgment}};
use quatrill_media::Audio;
use std::{io::Write,path::Path};

pub struct Game<'a> {
    chart:&'a CompiledChart, rate:f64, pub engine:Engine, epoch:Option<u64>,
    auto:Option<AutoPlayer>, offset_seconds:f64,
    pub hit_pulses:[Option<u64>;4], pub complete:bool, pub last:Option<Judgment>, pub last_offset:Option<i64>,
    pub clock_rejected:u64, pub end:f64, pub start:f64, pub restart_pending:bool,
}
fn us(s:f64)->i64{(s*1e6).round() as i64}
impl<'a> Game<'a> {
    pub fn new(chart:&'a CompiledChart,rate:f64,autoplay:bool,offset_ms:f64)->Self {
        let first=chart.notes().first().map(|n|n.hit_us).unwrap_or(0) as f64/1e6;
        let last=chart.notes().iter().map(|n|n.end_us.unwrap_or(n.hit_us).max(n.hit_us)).max().unwrap_or(0) as f64/1e6;
        // Positive offset advances chart time relative to audio, in real ms.
        let offset_seconds=offset_ms*rate/1000.0;
        Self{chart,rate,engine:Engine::new(chart,rate),epoch:None,auto:autoplay.then(||AutoPlayer::new(chart,rate)),offset_seconds,hit_pulses:[None;4],complete:false,last:None,last_offset:None,clock_rejected:0,start:(first-offset_seconds).min(0.0)-2.0*rate,end:(last-offset_seconds).max(0.0)+rate, restart_pending:false}
    }
    pub fn autoplay(&self)->bool {self.auto.is_some()}
    pub fn chart_seconds(&self,s:f64)->f64 {s+self.offset_seconds}
    fn sync(&mut self,epoch:u64)->bool {
        if self.epoch.is_some_and(|e|epoch<e) {return false;}
        if self.epoch!=Some(epoch) {
            self.engine=Engine::new(self.chart,self.rate);if let Some(a)=self.auto.as_mut(){a.reset();}self.epoch=Some(epoch);self.hit_pulses=[None;4];self.complete=false;self.last=None;self.last_offset=None;self.clock_rejected=0;self.restart_pending=false;
        }
        !self.restart_pending
    }
    pub fn input(&mut self,a:&Audio,ns:u64,lane:usize,down:bool)->bool {
        if self.autoplay(){return false;}
        let Some((s,e,playing))=a.position_at(ns) else {self.clock_rejected+=1;return false;};
        if !self.sync(e)||self.complete {return false;}
        if !playing {if !down {self.engine.clear_keys(us(s+self.offset_seconds));}return false;}
        let before=self.engine.events.len();
        if let Some(j)=self.engine.input(Edge{source_us:us(s+self.offset_seconds),lane,down}) {
            self.last=Some(j);self.last_offset=self.engine.events[before..].iter().rev().find(|e|e.kind==j).and_then(|e|e.offset_us);
            if j.is_hit(){self.hit_pulses[lane]=Some(ns);return true;}
        }
        false
    }
    pub fn clear(&mut self,a:&Audio,ns:u64) {
        if self.autoplay(){return;}
        if let Some((s,e,_))=a.position_at(ns) {if self.sync(e)&&!self.complete {self.engine.clear_keys(us(s+self.offset_seconds));}}
    }
    pub fn update(&mut self,a:&Audio,now:u64) {
        // Leave 30ms of dispatch slack for late SDL events; hits themselves are immediate.
        if let Some((s,e,_))=a.position_at(if self.autoplay(){now}else{now.saturating_sub(30_000_000)}) {
            if !self.sync(e)||self.complete{return;}
            let before=self.engine.events.len();
            let target=us(s+self.offset_seconds);
            if let Some(auto)=self.auto.as_mut(){auto.advance(&mut self.engine,target);}else{self.engine.advance(target);}
            if self.auto.is_some(){
                for j in &self.engine.events[before..] {if j.kind.is_hit(){self.hit_pulses[self.chart.notes()[j.note].lane as usize]=Some(now);}}
            }
            if let Some(j)=self.engine.events[before..].iter().rev().find(|j|j.kind!=Judgment::MineAvoided){self.last=Some(j.kind);self.last_offset=j.offset_us;}
            if self.engine.finished() && s+0.000001>=self.end {
                self.complete=true;
                println!("Results{}: Wife3 {:.4}% | max combo {} | counts {:?} | held {} dropped {} | mines {} | late edges {}",if self.autoplay(){" (AUTOPLAY, unranked)"}else{""},self.engine.score.final_accuracy(),self.engine.score.max_combo,self.engine.score.counts,self.engine.score.held,self.engine.score.dropped,self.engine.score.mines_hit,self.engine.late_edges);
            }
        }
    }
    pub fn restart_from(&mut self,epoch:u64){self.epoch=Some(epoch);self.restart();}
    pub fn restart(&mut self){self.restart_pending=true;self.hit_pulses=[None;4];}
    pub fn write(&self,dir:&Path)->Result<(),String>{
        let mut f=std::io::BufWriter::new(std::fs::File::create(dir.join("judgments.tsv")).map_err(|e|e.to_string())?);
        writeln!(f,"note\trow\tlane\tjudgment\treal_us\toffset_real_us").map_err(|e|e.to_string())?;
        for j in &self.engine.events {let n=self.chart.notes()[j.note];writeln!(f,"{}\t{}\t{}\t{:?}\t{}\t{}",j.note,n.row,n.lane,j.kind,j.at_us,j.offset_us.map(|v|v.to_string()).unwrap_or_default()).map_err(|e|e.to_string())?;}
        f.flush().map_err(|e|e.to_string())?;
        let mut f=std::io::BufWriter::new(std::fs::File::create(dir.join("gameplay-inputs.tsv")).map_err(|e|e.to_string())?);
        writeln!(f,"source_us\tlane\tdown").map_err(|e|e.to_string())?;
        for e in &self.engine.edges{writeln!(f,"{}\t{}\t{}",e.source_us,e.lane,u8::from(e.down)).map_err(|e|e.to_string())?;}
        f.flush().map_err(|e|e.to_string())?;
        let clears=self.engine.clears.iter().map(|t|format!("{t}\n")).collect::<String>();
        std::fs::write(dir.join("gameplay-clears.txt"),clears).map_err(|e|e.to_string())?;
        let s=&self.engine.score;
        std::fs::write(dir.join("judgment-summary.txt"),format!("complete={}\nautoplay={}\noffset_ms={}\nrate={}\ncounts={:?}\npoints={}\njudged_heads={}\ntotal_heads={}\nfinal_accuracy={}\nmax_combo={}\nheld={}\ndropped={}\nmines_hit={}\nmines_avoided={}\nmean_offset_ms={:?}\nlate_edges={}\nclock_rejected={}\n",self.complete,self.autoplay(),self.offset_seconds*1000.0/self.rate,self.rate,s.counts,s.points,s.judged_heads,s.total_heads,s.final_accuracy(),s.max_combo,s.held,s.dropped,s.mines_hit,s.mines_avoided,s.mean_offset_ms(),self.engine.late_edges,self.clock_rejected)).map_err(|e|e.to_string())
    }
}
