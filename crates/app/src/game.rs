use quatrill_core::{autoplay::AutoPlayer,chart::CompiledChart,judgment::{Edge,Engine,Judgment}};
use quatrill_media::{Audio,Command};
use crate::feedback::{Feedback,Mode};
use std::{io::Write,path::Path};

pub struct Game<'a> {
    chart:&'a CompiledChart, rate:f64, pub engine:Engine, epoch:Option<u64>,
    auto:Option<AutoPlayer>, offset_seconds:f64,
    pub feedback:Feedback, sound_enabled:bool, feedback_cursor:usize, roll_seen:[u64;4], pub complete:bool, pub last:Option<Judgment>, pub last_offset:Option<i64>,
    pub clock_rejected:u64, pub end:f64, pub start:f64, pub restart_pending:bool,
}
fn us(s:f64)->i64{(s*1e6).round() as i64}
impl<'a> Game<'a> {
    pub fn new(chart:&'a CompiledChart,rate:f64,autoplay:bool,offset_ms:f64,mode:Mode,sound_enabled:bool)->Self {
        let first=chart.notes().first().map(|n|n.hit_us).unwrap_or(0) as f64/1e6;
        let last=chart.notes().iter().map(|n|n.end_us.unwrap_or(n.hit_us).max(n.hit_us)).max().unwrap_or(0) as f64/1e6;
        // Positive offset advances chart time relative to audio, in real ms.
        let offset_seconds=offset_ms*rate/1000.0;
        Self{chart,rate,engine:Engine::new(chart,rate),epoch:None,auto:autoplay.then(||AutoPlayer::new(chart,rate)),offset_seconds,feedback:Feedback::new(mode),sound_enabled,feedback_cursor:0,roll_seen:[0;4],complete:false,last:None,last_offset:None,clock_rejected:0,start:(first-offset_seconds).min(0.0)-2.0*rate,end:(last-offset_seconds).max(0.0)+rate, restart_pending:false}
    }
    pub fn autoplay(&self)->bool {self.auto.is_some()}
    pub fn attempt_epoch(&self)->Option<u64>{self.epoch}
    /// Debug-only synthetic attempt. Use the real engine, but never permit saving.
    /// A constant per-lane timing shift preserves each lane's original edge order.
    pub fn preview_results(&mut self)->Result<(),String>{
        let auto=self.auto.as_ref().ok_or("Results preview requires an unranked game")?;
        let shifts=[-48_000.0,-12_000.0,8_000.0,30_000.0];
        let mut edges=auto.edges().to_vec();
        for edge in &mut edges{edge.source_us=edge.source_us.saturating_add((shifts[edge.lane]*self.rate).round() as i64);}
        edges.sort_by_key(|e|(e.source_us,e.lane));
        self.engine=Engine::new(self.chart,self.rate);
        let last=edges.last().map(|e|e.source_us).unwrap_or(0);
        for edge in edges{self.engine.input(edge);}
        let end=us(self.end+self.offset_seconds).max(last.saturating_add(us(self.rate)));
        self.engine.advance(end);
        if !self.engine.finished(){return Err("Results preview did not settle".into());}
        self.complete=true;
        Ok(())
    }
    pub fn chart_seconds(&self,s:f64)->f64 {s+self.offset_seconds}
    fn sync(&mut self,epoch:u64)->bool {
        if self.epoch.is_some_and(|e|epoch<e) {return false;}
        if self.epoch!=Some(epoch) {
            self.engine=Engine::new(self.chart,self.rate);if let Some(a)=self.auto.as_mut(){a.reset();}self.epoch=Some(epoch);self.feedback.clear();self.feedback_cursor=0;self.roll_seen=[0;4];self.complete=false;self.last=None;self.last_offset=None;self.clock_rejected=0;self.restart_pending=false;
        }
        !self.restart_pending
    }
    // Consume every new judgment, including mines resolved by advance() and timeouts
    // produced during input(). The cursor prevents a second sound on the next frame.
    fn collect_feedback(&mut self,now:u64,audible:bool,mut emit:impl FnMut(Command)){
        for e in &self.engine.events[self.feedback_cursor..] {
            if e.kind==Judgment::MineAvoided{continue;}
            self.last=Some(e.kind);self.last_offset=e.offset_us;self.feedback.judgment_at=Some(now);
            if e.kind.is_hit()||e.kind==Judgment::MineHit {
                let n=&self.chart.notes()[e.note];let lane=n.lane as usize;
                let gain=self.feedback.trigger(lane,n.row,now,e.kind,false);
                if audible&&self.sound_enabled&&self.feedback.mode.audio(){emit(Command::FeedbackHit{event_ns:now,lane,gain,mine:e.kind==Judgment::MineHit});}
            }
        }
        self.feedback_cursor=self.engine.events.len();
        for lane in 0..4 {
            let n=self.engine.roll_refreshes[lane];
            if n!=self.roll_seen[lane] {
                self.roll_seen[lane]=n;
                // A roll sustain is not a new scored head. Visual only; a simultaneous
                // judged tap/mine retains its stronger feedback.
                if self.feedback.bursts[lane].is_none_or(|b|b.at!=now) {
                    self.feedback.trigger(lane,0,now,Judgment::W1,true);
                }
            }
        }
    }
    pub fn input(&mut self,a:&Audio,ns:u64,lane:usize,down:bool){
        if self.autoplay(){return;}
        let Some((s,e,playing))=a.position_at(ns) else {self.clock_rejected+=1;return;};
        if !self.sync(e)||self.complete {return;}
        if !playing {if !down {self.engine.clear_keys(us(s+self.offset_seconds));self.collect_feedback(ns,false,|cmd|a.send(cmd));}return;}
        self.engine.input(Edge{source_us:us(s+self.offset_seconds),lane,down});
        self.collect_feedback(ns,true,|cmd|a.send(cmd));
    }
    pub fn clear(&mut self,a:&Audio,ns:u64) {
        if !self.autoplay(){if let Some((s,e,_))=a.position_at(ns) {if self.sync(e)&&!self.complete {self.engine.clear_keys(us(s+self.offset_seconds));self.collect_feedback(ns,false,|cmd|a.send(cmd));}}}
        self.feedback.clear();
    }
    pub fn update(&mut self,a:&Audio,now:u64) {
        // Leave 30ms of dispatch slack for late SDL events; hits themselves are immediate.
        if let Some((s,e,playing))=a.position_at(if self.autoplay(){now}else{now.saturating_sub(30_000_000)}) {
            if !self.sync(e)||self.complete{return;}
            let target=us(s+self.offset_seconds);
            let before_edges=self.engine.edges.len();
            if let Some(auto)=self.auto.as_mut(){auto.advance(&mut self.engine,target);}else{self.engine.advance(target);}
            if self.auto.is_some(){for edge in &self.engine.edges[before_edges..]{if edge.down{self.feedback.auto_press[edge.lane]=Some(now);}}}
            self.collect_feedback(now,playing,|cmd|a.send(cmd));
            if self.engine.finished() && s+0.000001>=self.end {
                self.complete=true;
                println!("Results{}: Wife3 {:.4}% | max combo {} | counts {:?} | held {} dropped {} | mines {} | late edges {}",if self.autoplay(){" (AUTOPLAY, unranked)"}else{""},self.engine.score.final_accuracy(),self.engine.score.max_combo,self.engine.score.counts,self.engine.score.held,self.engine.score.dropped,self.engine.score.mines_hit,self.engine.late_edges);
            }
        }
    }
    pub fn restart_from(&mut self,epoch:u64){self.epoch=Some(epoch);self.restart();}
    pub fn restart(&mut self){self.restart_pending=true;self.feedback.clear();}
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

#[cfg(test)]
mod tests {
    use super::*;
    use quatrill_core::chart::{Note,NoteKind};
    fn note(t:i64,lane:u8,kind:NoteKind,end:Option<i64>)->Note{Note{row:0,lane,kind,hit_us:t,tail_row:end.map(|_|48),end_us:end,judgable:true,keysound_index:None}}
    #[test] fn feedback_consumes_each_judgment_once_including_passive_mine(){
        let chart=CompiledChart::new(vec![note(0,0,NoteKind::Tap,None),note(300_000,1,NoteKind::Mine,None)]);
        let mut g=Game::new(&chart,1.0,false,0.0,Mode::H2,true);let mut cmds=Vec::new();
        g.engine.input(Edge{source_us:0,lane:0,down:true});g.collect_feedback(1,true,|c|cmds.push(c));
        g.collect_feedback(2,true,|c|cmds.push(c));assert_eq!(cmds.len(),1);
        assert!(matches!(cmds[0],Command::FeedbackHit{mine:false,lane:0,..}));
        g.engine.input(Edge{source_us:100_000,lane:1,down:true});g.collect_feedback(3,true,|c|cmds.push(c));assert_eq!(cmds.len(),1);
        g.engine.advance(300_001);g.collect_feedback(4,true,|c|cmds.push(c));assert_eq!(cmds.len(),2);
        assert!(matches!(cmds[1],Command::FeedbackHit{mine:true,lane:1,..}));
        g.collect_feedback(5,true,|c|cmds.push(c));assert_eq!(cmds.len(),2);
    }
    #[test] fn preview_is_complete_unranked_and_has_varied_timing(){
        let chart=CompiledChart::new((0..4).map(|lane|note(500_000,lane,NoteKind::Tap,None)).collect());
        let mut g=Game::new(&chart,1.0,true,0.0,Mode::H0,false);
        g.preview_results().unwrap();assert!(g.complete&&g.autoplay()&&g.engine.finished());
        assert_eq!(g.engine.score.counts,[2,1,1,0,0,0]);
        assert_eq!(g.engine.score.judged_heads,4);
        let mut manual=Game::new(&chart,1.0,false,0.0,Mode::H0,false);
        assert!(manual.preview_results().is_err());assert!(!manual.complete);
    }
    #[test] fn feedback_modes_mute_without_changing_judgment(){
        let chart=CompiledChart::new(vec![note(0,0,NoteKind::Tap,None)]);
        for (mode,enabled) in [(Mode::H0,true),(Mode::H1,true),(Mode::H2,false),(Mode::H2,true),(Mode::H3,true)]{
            let mut g=Game::new(&chart,1.0,false,0.0,mode,enabled);let mut count=0;
            g.engine.input(Edge{source_us:0,lane:0,down:true});g.collect_feedback(1,true,|_|count+=1);
            assert_eq!(count,(mode.audio()&&enabled) as usize);assert_eq!(g.engine.score.counts,[1,0,0,0,0,0]);
        }
    }
}
