use quatrill_core::{autoplay::AutoPlayer,chart::CompiledChart,judgment::{Edge,Engine,Judgment}};
use quatrill_media::{Audio,Command};
use crate::feedback::{Feedback,Mode};
use std::{io::Write,path::Path};

pub struct Game {
    chart:CompiledChart, rate:f64, pub engine:Engine, epoch:Option<u64>,
    auto:Option<AutoPlayer>, replay:Option<crate::replay::Playback>, offset_seconds:f64,
    pub timing:crate::timing::TimingContext,
    pub feedback:Feedback, sound_enabled:bool, feedback_cursor:usize, roll_seen:[u64;4], pub complete:bool, pub last:Option<Judgment>, pub last_offset:Option<i64>,
    pub clock_rejected:u64, pub end:f64, pub start:f64, pub restart_pending:bool, seek_pending:bool,
}
fn us(s:f64)->i64{(s*1e6).round() as i64}
impl Game {
    #[cfg(test)]
    pub fn new(chart:&CompiledChart,rate:f64,autoplay:bool,offset_ms:f64,mode:Mode,sound_enabled:bool)->Self {
        Self::with_timing(chart,rate,autoplay,crate::timing::TimingContext::recorded(offset_ms,0.0),mode,sound_enabled)
    }
    pub fn with_timing(chart:&CompiledChart,rate:f64,autoplay:bool,timing:crate::timing::TimingContext,mode:Mode,sound_enabled:bool)->Self {
        let first=chart.notes().first().map(|n|n.hit_us).unwrap_or(0) as f64/1e6;
        let last=chart.notes().iter().map(|n|n.end_us.unwrap_or(n.hit_us).max(n.hit_us)).max().unwrap_or(0) as f64/1e6;
        // Positive offset advances chart time relative to audio, in real ms.
        let offset_seconds=timing.judgment_seconds(rate);
        let mut engine=Engine::new(chart,rate);if !autoplay{engine.record_operations();}
        Self{chart:chart.clone(),rate,engine,epoch:None,replay:None,auto:autoplay.then(||AutoPlayer::new(chart,rate)),offset_seconds,timing,feedback:Feedback::new(mode),sound_enabled,feedback_cursor:0,roll_seen:[0;4],complete:false,last:None,last_offset:None,clock_rejected:0,start:(first-offset_seconds).min(0.0)-2.0*rate,end:(last-offset_seconds).max(0.0)+rate, restart_pending:false,seek_pending:false}
    }
    pub fn autoplay(&self)->bool {self.auto.is_some()}
    pub fn replaying(&self)->bool{self.replay.is_some()}
    pub fn assisted(&self)->bool{self.autoplay()||self.replaying()}
    pub fn set_replay(&mut self,replay:crate::replay::Playback)->Result<(),String>{
        if self.rate.to_bits()!=replay.rate.to_bits()||self.offset_seconds.to_bits()!=(replay.offset_ms*replay.rate/1000.0).to_bits(){return Err("Replay rate or offset mismatch".into());}
        self.auto=None;self.replay=Some(replay);Ok(())
    }
    pub fn replay_status(&self)->Option<crate::scores::SaveStatus>{self.replay.as_ref().map(|r|crate::scores::SaveStatus::Replay{id:r.id,legacy:r.legacy,verified:r.verified(&self.engine)})}
    pub fn attempt_epoch(&self)->Option<u64>{self.epoch}
    /// Debug-only synthetic attempt. Use the real engine, but never permit saving.
    /// A constant per-lane timing shift preserves each lane's original edge order.
    pub fn preview_results(&mut self)->Result<(),String>{
        let auto=self.auto.as_ref().ok_or("Results preview requires an unranked game")?;
        let shifts=[-48_000.0,-12_000.0,8_000.0,30_000.0];
        let mut edges=auto.edges().to_vec();
        for edge in &mut edges{edge.source_us=edge.source_us.saturating_add((shifts[edge.lane]*self.rate).round() as i64);}
        edges.sort_by_key(|e|(e.source_us,e.lane));
        self.engine=Engine::new(&self.chart,self.rate);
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
            self.engine=Engine::new(&self.chart,self.rate);if !self.assisted(){self.engine.record_operations();}if let Some(a)=self.auto.as_mut(){a.reset();}if let Some(r)=self.replay.as_mut(){r.reset();}self.epoch=Some(epoch);self.feedback.clear();self.feedback_cursor=0;self.roll_seen=[0;4];self.complete=false;self.last=None;self.last_offset=None;self.clock_rejected=0;self.restart_pending=false;
        }
        !self.restart_pending
    }
    // Consume every new judgment, including mines resolved by advance() and timeouts
    // produced during input(). The cursor prevents a second sound on the next frame.
    fn collect_feedback(&mut self,now:u64,audible:bool,mut emit:impl FnMut(Command)){
        for e in &self.engine.events[self.feedback_cursor..] {
            if audible {self.feedback.combo.observe(e.kind,now);}
            if e.kind==Judgment::MineAvoided{continue;}
            self.last=Some(e.kind);self.last_offset=e.offset_us;self.feedback.judgment_at=audible.then_some(now);
            if audible&&(e.kind.is_hit()||e.kind==Judgment::MineHit) {
                let n=&self.chart.notes()[e.note];let lane=n.lane as usize;
                let gain=self.feedback.trigger(lane,n.row,now,e.kind,false);
                if self.sound_enabled&&self.feedback.mode.audio(){emit(Command::FeedbackHit{event_ns:now,lane,gain,mine:e.kind==Judgment::MineHit});}
            }
        }
        self.feedback_cursor=self.engine.events.len();
        if !audible {
            // Paused audio can still settle engine events. Consume them without
            // generating transient flashes, roll refreshes or density history.
            self.clear_feedback();self.roll_seen=self.engine.roll_refreshes;
            return;
        }
        self.feedback.combo.reconcile(self.engine.score.combo);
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
        if self.assisted(){return;}
        let Some((s,e,playing))=a.position_at(ns) else {self.clock_rejected+=1;return;};
        if !self.sync(e)||self.complete {return;}
        if !playing {if !down {let target=us(self.chart_seconds(s));self.engine.clear_keys(target);self.collect_feedback(ns,false,|cmd|a.send(cmd));}return;}
        let source_us=us(self.chart_seconds(s));
        self.engine.input(Edge{source_us,lane,down});
        self.collect_feedback(ns,true,|cmd|a.send(cmd));
    }
    pub fn clear(&mut self,a:&Audio,ns:u64) {
        if !self.assisted(){if let Some((s,e,_))=a.position_at(ns) {if self.sync(e)&&!self.complete {let target=us(self.chart_seconds(s));self.engine.clear_keys(target);self.collect_feedback(ns,false,|cmd|a.send(cmd));}}}
        self.clear_feedback();
    }
    /// Presentation only; retain the engine score, journal and static HUD.
    pub fn clear_feedback(&mut self){self.feedback.clear();self.feedback.combo.reset(self.engine.score.combo);}
    pub fn update(&mut self,a:&Audio,now:u64,feedback_active:bool) {
        // Leave 30ms of dispatch slack for late SDL events; hits themselves are immediate.
        if let Some((s,e,playing))=a.position_at(if self.assisted(){now}else{now.saturating_sub(30_000_000)}) {
            self.update_position(s,e,playing&&feedback_active,now,|cmd|a.send(cmd));
        }
    }
    fn update_position(&mut self,s:f64,e:u64,playing:bool,now:u64,emit:impl FnMut(Command)) {
        // Do not consume the stale audio epoch while a seek is queued.
        let seeking=self.seek_pending;
        if !self.sync(e)||self.complete{return;}
        self.seek_pending=false;
        let target=us(self.chart_seconds(s));
        let before_edges=self.engine.edges.len();
        if let Some(replay)=self.replay.as_mut(){replay.advance(&mut self.engine,target);}else if let Some(auto)=self.auto.as_mut(){auto.advance(&mut self.engine,target);}else{self.engine.advance(target);}
        // Only tolerate final sample rounding; never fast-forward arbitrary
        // future operations if the source audio is shorter than before.
        if s+0.000001>=self.end {if let Some(replay)=self.replay.as_mut(){replay.advance(&mut self.engine,target.saturating_add(2));}}
        if seeking {
            // Catch-up is state reconstruction, not live performance. Do not
            // emit historical hit sounds or flashes, including roll refreshes.
            self.suppress_history_feedback();
        }else{
            if playing&&self.assisted(){for edge in &self.engine.edges[before_edges..]{if edge.down{self.feedback.auto_press[edge.lane]=Some(now);}}}
            self.collect_feedback(now,playing,emit);
        }
        if (self.replaying()||self.engine.finished()) && s+0.000001>=self.end {
            self.complete=true;
            if let Some(r)=self.replay.as_ref(){r.report_completion(&self.engine);}
            println!("Results{}: Wife3 {:.4}% | max combo {} | counts {:?} | held {} dropped {} | mines {} | late edges {}",if self.replaying(){" (REPLAY, unranked)"}else if self.autoplay(){" (AUTOPLAY, unranked)"}else{""},self.engine.score.final_accuracy(),self.engine.score.max_combo,self.engine.score.counts,self.engine.score.held,self.engine.score.dropped,self.engine.score.mines_hit,self.engine.late_edges);
        }
    }
    fn suppress_history_feedback(&mut self){
        self.clear_feedback();self.feedback_cursor=self.engine.events.len();self.roll_seen=self.engine.roll_refreshes;
        self.last=None;self.last_offset=None;
    }
    pub fn seek_from(&mut self,epoch:u64){self.restart_from(epoch);self.seek_pending=true;}
    pub fn restart_from(&mut self,epoch:u64){self.epoch=Some(epoch);self.restart();}
    pub fn restart(&mut self){self.seek_pending=false;self.restart_pending=true;self.feedback.clear();}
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
    #[test] fn attempt_outlives_its_chart_source_and_resets_independently(){
        let mut attempt={
            let chart=CompiledChart::new(vec![note(0,0,NoteKind::Tap,None)]);
            Game::new(&chart,1.0,false,0.0,Mode::H0,false)
        };
        assert!(attempt.sync(1));
        attempt.engine.input(Edge{source_us:0,lane:0,down:true});
        assert_eq!(attempt.engine.score.combo,1);
        attempt.restart_from(1);
        assert!(!attempt.sync(1));
        assert!(attempt.sync(2));
        assert_eq!(attempt.engine.score.combo,0);
        assert!(attempt.engine.operations().unwrap().is_empty());
        attempt.engine.input(Edge{source_us:0,lane:0,down:true});
        assert_eq!(attempt.engine.score.combo,1);
    }
    #[test] fn visual_offset_never_changes_engine_operations(){
        use crate::timing::TimingContext;
        let chart=CompiledChart::new(vec![note(1_000_000,0,NoteKind::Tap,None),note(1_500_000,1,NoteKind::Hold,Some(2_000_000))]);
        let simulate=|visual|{
            let rate=1.4;
            let timing=TimingContext::live(-12.0,33.0,visual,rate);
            let mut g=Game::with_timing(&chart,rate,false,timing,Mode::H0,false);
            g.update_position(0.0,1,true,1,|_|{});
            for (chart_time,lane,down) in [(1.0,0,true),(1.1,0,false),(1.5,1,true),(2.1,1,false)]{
                let audio_time=chart_time-timing.judgment_seconds(rate);
                let source_us=us(g.chart_seconds(audio_time));
                g.engine.input(Edge{source_us,lane,down});
            }
            g.update_position(g.end,1,true,2,|_|{});
            assert!(g.complete);
            let render=g.timing.render_seconds(g.chart_seconds(1.0),rate);
            (g.engine.score,g.engine.events,g.engine.edges,render)
        };
        let zero=simulate(0.0);
        for visual in [-50.0,50.0]{let other=simulate(visual);assert_eq!(zero.0,other.0);assert_eq!(zero.1,other.1);assert_eq!(zero.2,other.2);assert!((other.3-zero.3-visual*1.4/1000.0).abs()<1e-12);}
    }
    #[test] fn timing_survives_pause_resume_and_restart_at_multiple_rates(){
        use crate::timing::TimingContext;
        let chart=CompiledChart::new(vec![note(1_000_000,0,NoteKind::Tap,None)]);
        for rate in [0.5,0.7,1.0,1.4,2.0]{
            let timing=TimingContext::live(-23.0,41.0,17.0,rate);
            let mut g=Game::with_timing(&chart,rate,false,timing,Mode::H0,false);
            let initial=g.chart_seconds(0.0);
            let start=0.5-timing.judgment_seconds(rate);
            g.update_position(start,1,true,1,|_|{});
            g.update_position(start,1,false,2,|_|panic!("paused feedback"));
            g.update_position(start,1,true,3,|_|{});
            assert_eq!(g.chart_seconds(0.0).to_bits(),initial.to_bits());
            let audio_hit=1.0-timing.judgment_seconds(rate);
            g.engine.input(Edge{source_us:us(g.chart_seconds(audio_hit)),lane:0,down:true});
            g.update_position(g.end,1,true,4,|_|{});
            assert!(g.complete);assert_eq!(g.engine.score.counts,[1,0,0,0,0,0]);
            g.restart_from(1);
            g.update_position(start,1,true,5,|_|panic!("stale epoch feedback"));
            assert!(g.restart_pending);
            g.update_position(start,2,true,6,|_|{});
            assert!(!g.restart_pending&&!g.complete);assert!(g.engine.events.is_empty());
            assert_eq!(g.chart_seconds(0.0).to_bits(),initial.to_bits());
            assert_eq!(g.timing.visual_ms,17.0);
        }
    }
    // R06-R1-A: a retry is acknowledged by the audio epoch, not by a frame.
    #[test]
    fn r06_repeated_attempt_epochs_reject_stale_audio_and_reset_journal() {
        let chart = CompiledChart::new(vec![note(1_000_000, 0, NoteKind::Tap, None)]);
        let mut g = Game::new(&chart, 1.0, false, 0.0, Mode::H0, false);
        for epoch in 1..=100_u64 {
            g.update_position(0.0, epoch, true, 1, |_| {});
            assert_eq!(g.attempt_epoch(), Some(epoch));
            assert!(!g.complete && !g.restart_pending);
            assert!(g.engine.events.is_empty());
            g.engine.input(Edge { source_us: 1_000_000, lane: 0, down: true });
            g.update_position(g.end, epoch, true, 2, |_| {});
            assert!(g.complete);
            assert_eq!(g.engine.score.counts, [1, 0, 0, 0, 0, 0]);
            let journal = g.engine.operations().unwrap().to_vec();
            g.restart_from(epoch);
            g.update_position(g.end, epoch, true, 3, |_| panic!("stale feedback"));
            assert!(g.restart_pending);
            assert_eq!(g.engine.operations().unwrap(), journal.as_slice());
            g.update_position(0.0, epoch + 1, true, 4, |_| {});
            assert!(g.engine.events.is_empty());
            assert!(g.engine.edges.is_empty());
            assert_eq!(g.engine.score.counts, [0; 6]);
            let fresh = g.engine.operations().unwrap().to_vec();
            g.update_position(g.end, epoch, true, 5, |_| panic!("old epoch feedback"));
            assert_eq!(g.attempt_epoch(), Some(epoch + 1));
            assert_eq!(g.engine.operations().unwrap(), fresh.as_slice());
            assert!(!g.complete);
        }
    }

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
    #[test] fn combo_feedback_tracks_real_engine_across_batches_and_pause(){
        use crate::feedback::ComboVisual;
        let chart=CompiledChart::new((0..103).map(|i|note(i*100_000,(i%4) as u8,NoteKind::Tap,None)).collect());
        let mut g=Game::new(&chart,1.0,false,0.0,Mode::H0,false);
        for i in 0..98 {g.engine.input(Edge{source_us:i*100_000,lane:(i%4) as usize,down:true});g.engine.input(Edge{source_us:i*100_000+1_000,lane:(i%4) as usize,down:false});}
        g.collect_feedback(1,true,|_|{});assert_eq!(g.engine.score.combo,98);
        for i in 98..101 {g.engine.input(Edge{source_us:i*100_000,lane:(i%4) as usize,down:true});g.engine.input(Edge{source_us:i*100_000+1_000,lane:(i%4) as usize,down:false});}
        g.collect_feedback(2,true,|_|{});assert_eq!(g.engine.score.combo,101);assert_eq!(g.feedback.combo.sample(2).milestone_tint,1.0);
        g.collect_feedback(3,false,|_|{});assert_eq!(g.feedback.combo.sample(3),ComboVisual::REST);
        g.engine.input(Edge{source_us:10_100_000,lane:1,down:true});g.collect_feedback(4,true,|_|{});
        assert_eq!(g.engine.score.combo,102);assert_eq!(g.feedback.combo.sample(4).milestone_tint,0.0);assert!(g.feedback.combo.sample(4).scale>1.0);
        g.engine.advance(10_400_000);g.collect_feedback(5,true,|_|{});assert_eq!(g.engine.score.combo,0);assert_eq!(g.feedback.combo.sample(5),ComboVisual::REST);
    }
    #[test] fn judgment_feedback_retriggers_only_for_live_judgments(){
        use crate::feedback::JudgmentVisual;
        let chart=CompiledChart::new(vec![note(0,0,NoteKind::Tap,None),note(500_000,1,NoteKind::Tap,None),note(1_000_000,2,NoteKind::Mine,None),note(1_500_000,3,NoteKind::Tap,None)]);
        let mut g=Game::new(&chart,1.0,false,0.0,Mode::H0,false);
        g.engine.input(Edge{source_us:0,lane:0,down:true});g.collect_feedback(1,true,|_|{});
        assert_eq!(g.last,Some(Judgment::W1));assert_eq!(g.last_offset,Some(0));assert_eq!(g.feedback.judgment_at,Some(1));
        g.collect_feedback(2,true,|_|{});assert_eq!(g.feedback.judgment_at,Some(1));
        g.engine.input(Edge{source_us:530_000,lane:1,down:true});g.collect_feedback(3,true,|_|{});
        assert_eq!(g.last,Some(Judgment::W2));assert_eq!(g.last_offset,Some(30_000));assert_eq!(g.feedback.judgment_at,Some(3));
        g.engine.advance(1_000_001);g.collect_feedback(4,true,|_|{});
        assert_eq!(g.last,Some(Judgment::W2));assert_eq!(g.feedback.judgment_at,Some(3));
        g.collect_feedback(5,false,|_|{});assert_eq!(g.feedback.judgment_at,None);
        assert_eq!(JudgmentVisual::sample(5,g.feedback.judgment_at,g.last),JudgmentVisual::HIDDEN);
        g.engine.advance(1_800_000);g.collect_feedback(6,true,|_|{});
        assert_eq!(g.last,Some(Judgment::Miss));assert_eq!(g.last_offset,None);assert_eq!(g.feedback.judgment_at,Some(6));
        g.restart();assert_eq!(g.feedback.judgment_at,None);
    }
    #[test] fn paused_catchup_clears_all_transients_without_losing_score(){
        use crate::feedback::{ComboVisual,JudgmentVisual};
        let chart=CompiledChart::new(vec![note(0,0,NoteKind::Roll,Some(900_000)),note(100_000,1,NoteKind::Tap,None),note(200_000,2,NoteKind::Tap,None)]);
        let mut g=Game::new(&chart,1.0,false,0.0,Mode::H3,true);
        assert!(g.sync(1));
        g.engine.input(Edge{source_us:0,lane:0,down:true});g.collect_feedback(1,true,|_|{});
        g.feedback.auto_press[0]=Some(1);
        assert!(g.feedback.bursts[0].is_some());
        // A late judgment and roll refresh reach the engine during pause.
        g.engine.input(Edge{source_us:100_000,lane:1,down:true});
        g.engine.input(Edge{source_us:110_000,lane:0,down:false});
        g.engine.input(Edge{source_us:150_000,lane:0,down:true});
        assert_eq!(g.engine.roll_refreshes[0],1);
        let score=g.engine.score.clone();let events=g.engine.events.clone();
        g.collect_feedback(2,false,|_|panic!("paused feedback sound"));
        assert_eq!(g.engine.score,score);assert_eq!(g.engine.events,events);
        assert_eq!(g.last,Some(Judgment::W1));assert_eq!(g.last_offset,Some(0));
        assert_eq!(g.feedback_cursor,g.engine.events.len());assert_eq!(g.roll_seen,g.engine.roll_refreshes);
        assert!(g.feedback.bursts.iter().all(Option::is_none));assert!(g.feedback.auto_press.iter().all(Option::is_none));
        assert_eq!(g.feedback.combo.sample(2),ComboVisual::REST);
        assert_eq!(JudgmentVisual::sample(2,g.feedback.judgment_at,g.last),JudgmentVisual::HIDDEN);
        g.collect_feedback(3,true,|_|panic!("old event replayed"));
        assert!(g.feedback.bursts.iter().all(Option::is_none));
        g.engine.input(Edge{source_us:200_000,lane:2,down:true});g.collect_feedback(4,true,|_|{});
        assert_eq!(g.engine.score.combo,3);let b=g.feedback.bursts[2].unwrap();
        assert_eq!(b.duration_ms,185.0);assert_eq!(b.weight,1.0);assert_eq!(g.feedback.judgment_at,Some(4));
    }
    #[test] fn paused_assisted_catchup_does_not_leave_press_pulses(){
        let chart=CompiledChart::new(vec![note(0,0,NoteKind::Tap,None),note(500_000,1,NoteKind::Tap,None)]);
        let mut g=Game::new(&chart,1.0,true,0.0,Mode::H3,true);
        g.update_position(0.1,1,false,100,|_|panic!("paused autoplay sound"));
        assert_eq!(g.engine.score.combo,1);
        assert!(g.feedback.auto_press.iter().all(Option::is_none));assert!(g.feedback.bursts.iter().all(Option::is_none));
        g.update_position(0.1,1,true,101,|_|panic!("historical autoplay sound"));
        assert!(g.feedback.auto_press.iter().all(Option::is_none));
        g.update_position(0.6,1,true,102,|_|{});
        assert_eq!(g.engine.score.combo,2);assert_eq!(g.feedback.auto_press[1],Some(102));assert!(g.feedback.bursts[1].is_some());
        g.restart_from(1);assert!(g.feedback.auto_press.iter().all(Option::is_none));assert!(g.feedback.bursts.iter().all(Option::is_none));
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
    #[test] fn seek_reconstructs_holds_silently_and_replays_final_score(){
        let chart=CompiledChart::new(vec![note(0,0,NoteKind::Hold,Some(900_000)),note(400_000,1,NoteKind::Tap,None),note(1_000_000,2,NoteKind::Tap,None)]);
        let mut g=Game::new(&chart,1.0,false,17.0,Mode::H2,true);
        let mut e=Engine::new(&chart,1.0);e.record_operations();
        e.input(Edge{source_us:0,lane:0,down:true});
        e.input(Edge{source_us:400_000,lane:1,down:true});
        e.input(Edge{source_us:450_000,lane:1,down:false});
        e.advance(900_000);e.input(Edge{source_us:920_000,lane:0,down:false});
        e.input(Edge{source_us:1_000_000,lane:2,down:true});e.advance(1_500_000);
        let r=crate::replay::Record{id:1,rate:1.0,offset_ms:17.0,engine_version:crate::scores::ENGINE_VERSION.into(),journal:Some(crate::replay::encode(e.operations().unwrap())),inputs:crate::replay::inputs(&e),clears:crate::replay::clears(&e),judgments:crate::replay::judgments(&chart,&e),accuracy:e.score.final_accuracy(),points:e.score.points,combo:e.score.max_combo as i64,late_edges:e.late_edges as i64};
        g.set_replay(r.prepare(&chart).unwrap()).unwrap();
        g.update_position(-2.0,0,true,1,|_|panic!("unexpected feedback"));
        g.seek_from(0);
        g.update_position(0.5,0,true,2,|_|panic!("stale epoch"));assert!(g.restart_pending);
        g.update_position(0.5,1,false,3,|_|panic!("seek hit sound"));
        assert!(!g.restart_pending);assert!(g.engine.key_down(0));assert_eq!(g.engine.score.combo,2);
        assert!(g.feedback.bursts.iter().all(Option::is_none));assert_eq!(g.feedback_cursor,g.engine.events.len());assert!(g.last.is_none());
        assert_eq!(g.feedback.combo.sample(3),crate::feedback::ComboVisual::REST);assert_eq!(g.feedback.judgment_at,None);
        g.update_position(0.5,1,false,4,|_|panic!("repeated paused feedback"));
        g.seek_from(1);g.update_position(0.1,2,false,5,|_|panic!("backward seek feedback"));
        assert_eq!(g.engine.score.combo,1);assert!(g.engine.key_down(0));
        g.update_position(0.45,2,true,6,|_|{});
        assert!(g.feedback.combo.sample(6).scale>1.0);assert_eq!(g.feedback.judgment_at,Some(6));
        g.seek_from(2);g.update_position(1.1,3,false,7,|_|panic!("forward seek feedback"));
        assert!(!g.engine.key_down(0));assert_eq!(g.engine.score.held,1);
        g.update_position(g.end,3,true,8,|_|{});
        assert!(g.complete);assert_eq!(g.engine.events,e.events);assert_eq!(g.engine.score,e.score);
        assert!(matches!(g.replay_status(),Some(crate::scores::SaveStatus::Replay{verified:true,..})));
        assert!(g.engine.operations().is_none());
    }
    #[test] fn replay_epoch_reset_and_manual_journal_isolation(){
        let chart=CompiledChart::new(vec![note(0,0,NoteKind::Tap,None)]);
        let mut g=Game::new(&chart,1.0,false,17.0,Mode::H0,false);
        assert!(g.sync(1));g.engine.input(Edge{source_us:0,lane:0,down:true});g.engine.advance(500_000);
        let e=&g.engine;
        let r=crate::replay::Record{id:1,rate:1.0,offset_ms:17.0,engine_version:crate::scores::ENGINE_VERSION.into(),journal:Some(crate::replay::encode(e.operations().unwrap())),inputs:crate::replay::inputs(e),clears:crate::replay::clears(e),judgments:crate::replay::judgments(&chart,e),accuracy:e.score.final_accuracy(),points:e.score.points,combo:e.score.max_combo as i64,late_edges:e.late_edges as i64};
        g.set_replay(r.prepare(&chart).unwrap()).unwrap();g.restart_from(1);
        assert!(!g.sync(1));assert!(g.sync(2));assert!(!g.sync(1));
        assert!(g.engine.operations().is_none());assert!(g.engine.events.is_empty());
        g.replay.as_mut().unwrap().advance(&mut g.engine,500_000);
        assert!(matches!(g.replay_status(),Some(crate::scores::SaveStatus::Replay{verified:true,..})));
        g.restart_from(2);assert!(g.sync(3));assert!(g.engine.events.is_empty());
        g.replay.as_mut().unwrap().advance(&mut g.engine,500_000);
        assert!(matches!(g.replay_status(),Some(crate::scores::SaveStatus::Replay{verified:true,..})));
        let mut manual=Game::new(&chart,1.0,false,0.0,Mode::H0,false);
        assert!(manual.sync(1));manual.engine.advance(-100_000);manual.restart_from(1);assert!(manual.sync(2));assert!(manual.engine.operations().unwrap().is_empty());
    }
}
