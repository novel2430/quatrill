//! Synthetic timestamped input, shared by the live demo and headless regression.
//! This is a test driver, not a second scoring implementation. Unplayable or
//! overlapping note patterns can legitimately produce misses/drops; report them.
use crate::{chart::{CompiledChart, NoteKind}, judgment::{Edge, Engine}};

pub struct AutoPlayer { edges: Vec<Edge>, cursor: usize }
impl AutoPlayer {
    pub fn new(chart: &CompiledChart, rate: f64) -> Self {
        assert!(rate.is_finite() && rate > 0.0);
        let mut edges = Vec::new();
        let tick = (rate * 200_000.0).round().max(2.0) as i64;
        for lane in 0..4 {
            let mut push = |source_us, down| edges.push(Edge {source_us, lane, down});
            let heads: Vec<_> = chart.notes().iter().filter(|n| n.judgable && n.lane as usize == lane && !matches!(n.kind, NoteKind::Fake|NoteKind::Mine)).collect();
            for (i,n) in heads.iter().enumerate() {
                let t=n.hit_us;
                let next=heads.get(i+1).map(|v|v.hit_us).unwrap_or(i64::MAX);
                match n.kind {
                    NoteKind::Lift => {push(t.saturating_sub(2),true);push(t,false);}
                    NoteKind::Hold|NoteKind::Roll => {
                        push(t,true);
                        let end=n.end_us.unwrap_or(t).max(t).min(next.saturating_sub(2)).max(t);
                        if n.kind==NoteKind::Roll {
                            let mut p=t.saturating_add(tick);
                            while p<end {push(p-2,false);push(p,true);p=p.saturating_add(tick);}
                        }
                        push(end.saturating_add(1).min(next),false);
                    }
                    NoteKind::Tap => {push(t,true);push(t.saturating_add(1).min(next),false);}
                    _ => {}
                }
            }
        }
        // Stable order preserves release/press order for same-lane ties.
        edges.sort_by_key(|e|(e.source_us,e.lane));
        Self {edges,cursor:0}
    }
    pub fn reset(&mut self) {self.cursor=0;}
    pub fn advance(&mut self, engine:&mut Engine, target_us:i64) {
        while let Some(&edge)=self.edges.get(self.cursor) {
            if edge.source_us>target_us {break;}
            engine.input(edge);
            self.cursor+=1;
        }
        engine.advance(target_us);
    }
    pub fn edges(&self)->&[Edge] {&self.edges}
}

/// Compare identical synthetic inputs under two frame cadences. Jump over idle
/// periods instead of simulating hours of empty frames. Every edge is evaluated
/// at its original timestamp, not at its dispatch frame.
pub fn check(chart:&CompiledChart,rate:f64)->Result<Engine,String> {
    let mut auto=AutoPlayer::new(chart,rate);
    let last=chart.notes().iter().map(|n|n.end_us.unwrap_or(n.hit_us).max(n.hit_us)).max().unwrap_or(0);
    let end=last.saturating_add((rate*1_000_000.0).ceil() as i64);
    let mut direct=Engine::new(chart,rate);auto.advance(&mut direct,end);
    for fps in [60,144,240] {
        let mut a=AutoPlayer::new(chart,rate);
        let mut e=Engine::new(chart,rate);
        let step=(rate*1_000_000.0/fps as f64).round().max(1.0) as i64;
        // Dispatch only on frames containing an input and finally advance to end.
        let mut targets:Vec<_>=a.edges().iter().map(|v| v.source_us.div_euclid(step).saturating_add(1).saturating_mul(step).min(end)).collect();
        targets.dedup();
        for t in targets {a.advance(&mut e,t);}
        a.advance(&mut e,end);
        if direct.events!=e.events || direct.score.points!=e.score.points || e.late_edges!=0 || !e.finished() {
            return Err(format!("autoplay determinism failed at {fps} fps, rate {rate}"));
        }
    }
    if direct.late_edges!=0 || !direct.finished() || direct.score.total_heads!=direct.score.judged_heads {
        return Err("autoplay settlement incomplete".into());
    }
    Ok(direct)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::Note;
    fn n(t:i64,lane:u8,kind:NoteKind,end:Option<i64>)->Note {Note{row:0,lane,kind,hit_us:t,tail_row:end.map(|_|48),end_us:end,judgable:kind!=NoteKind::Fake,keysound_index:None}}
    #[test] fn mixed_chart_perfect_at_multiple_rates(){
        let c=CompiledChart::new(vec![n(-100000,0,NoteKind::Tap,None),n(0,0,NoteKind::Tap,None),n(0,1,NoteKind::Hold,Some(900000)),n(0,2,NoteKind::Roll,Some(1200000)),n(500000,0,NoteKind::Mine,None),n(1500000,3,NoteKind::Lift,None),n(1600000,0,NoteKind::Fake,None)]);
        for r in [0.5,1.0,1.5,2.0] {let e=check(&c,r).unwrap();assert_eq!(e.score.counts,[5,0,0,0,0,0]);assert_eq!(e.score.held,2);assert_eq!(e.score.mines_avoided,1);assert_eq!(e.score.final_accuracy(),100.0);}
    }
}
