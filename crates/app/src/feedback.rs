//! R04: bounded, time-based presentation state. Never feeds back into scoring.
use quatrill_core::judgment::Judgment;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode { H0, H1, H2, H3 }
impl Mode {
    pub fn visual(self)->bool { self!=Self::H0 }
    pub fn audio(self)->bool { matches!(self,Self::H2|Self::H3) }
    pub fn dynamic(self)->bool { self==Self::H3 }
    pub fn parse(s:&str)->Option<Self>{match s {"H0"=>Some(Self::H0),"H1"=>Some(Self::H1),"H2"=>Some(Self::H2),"H3"=>Some(Self::H3),_=>None}}
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Sound { Off, #[default] #[serde(alias="click", alias="digital")] Percussive }
impl Sound { pub fn enabled(self)->bool{self!=Self::Off} }

#[derive(Debug, Clone, Copy)]
pub struct Burst { pub at:u64, pub weight:f32, pub duration_ms:f32, pub mine:bool, pub roll:bool }
impl Burst {
    pub fn envelope(self,now:u64)->f32 {quatrill_core::pulse(now,Some(self.at),self.duration_ms)}
    pub fn phase(self,now:u64)->f32 {(now.saturating_sub(self.at) as f32/1_000_000.0/self.duration_ms).clamp(0.0,1.0)}
}
/// Exactly one transient per lane. Retrigger replaces, never appends.
#[derive(Debug)]
pub struct Feedback {
    pub mode:Mode, pub bursts:[Option<Burst>;4], pub auto_press:[Option<u64>;4], pub judgment_at:Option<u64>,
    previous_hit:[Option<u64>;4], chord:Option<(i32,u64,u8)>, last_row:Option<(i32,u64,bool)>,
}
impl Feedback {
    pub fn new(mode:Mode)->Self {Self{mode,bursts:[None;4],auto_press:[None;4],judgment_at:None,previous_hit:[None;4],chord:None,last_row:None}}
    pub fn clear(&mut self){*self=Self::new(self.mode);}
    pub fn trigger(&mut self,lane:usize,row:i32,now:u64,judgment:Judgment,roll:bool)->f32 {
        let mine=judgment==Judgment::MineHit;
        let mut weight:f32=if roll{0.62}else{1.0};let mut duration:f32=if mine{240.0}else{170.0};let mut gain:f32=if roll{0.6}else{1.0};
        if self.mode.dynamic()&&!mine&&!roll {
            let quality=match judgment{Judgment::W1=>1.0,Judgment::W2=>0.92,Judgment::W3=>0.80,Judgment::W4=>0.66,_=>0.55};
            // Count already-arrived distinct lanes of the same chart row. No lookahead/wait.
            let mask=self.chord.filter(|(r,t,_)|*r==row&&now.saturating_sub(*t)<=35_000_000).map_or(0,|(_,_,m)|m);
            let first=self.chord.filter(|(r,t,_)|*r==row&&now.saturating_sub(*t)<=35_000_000).map_or(now,|(_,t,_)|t);
            let mask=mask|(1u8<<lane);self.chord=Some((row,first,mask));
            let chord=1.0+0.09*(mask.count_ones().saturating_sub(1) as f32);
            // Distinct-row cadence detects dense alternating streams; lane cadence detects jacks.
            let row_dense=match self.last_row {
                Some((r,_,d)) if r==row=>d,
                Some((_,t,_))=>{let d=now.saturating_sub(t)<70_000_000;self.last_row=Some((row,now,d));d},
                None=>{self.last_row=Some((row,now,false));false},
            };
            let dense=row_dense||self.previous_hit[lane].is_some_and(|t|now.saturating_sub(t)<95_000_000);
            weight=quality*chord*if dense{0.72}else{1.0};duration=if dense{95.0}else{170.0};
            gain=quality*chord*if dense{0.83}else{1.0};
        }
        if !mine&&!roll{self.previous_hit[lane]=Some(now);}
        self.bursts[lane]=Some(Burst{at:now,weight:weight.min(1.25),duration_ms:duration,mine,roll});
        gain.min(1.25)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn retrigger_is_bounded(){let mut f=Feedback::new(Mode::H3);for n in 0..10_000 {f.trigger(n%4,n as i32, n as u64*1_000_000,Judgment::W1,false);}assert_eq!(f.bursts.iter().flatten().count(),4);assert!(f.bursts.iter().flatten().all(|b|b.envelope(20_000_000_000)==0.0));f.clear();assert!(f.bursts.iter().all(Option::is_none));}
    #[test] fn modes_and_chords(){let mut f=Feedback::new(Mode::H3);assert_eq!(f.trigger(0,0,0,Judgment::W1,false),1.0);assert!(f.trigger(1,0,1_000_000,Judgment::W1,false)>1.0);f.trigger(0,1,20_000_000,Judgment::W3,false);assert_eq!(f.bursts[0].unwrap().duration_ms,95.0);assert!(!Mode::H0.visual());assert!(!Mode::H1.audio());assert!(Mode::H2.audio());assert!(!Mode::H2.dynamic());}
    #[test] fn alternating_stream_suppresses_effects(){let mut f=Feedback::new(Mode::H3);f.trigger(0,0,0,Judgment::W1,false);f.trigger(1,12,50_000_000,Judgment::W1,false);assert_eq!(f.bursts[1].unwrap().duration_ms,95.0);f.trigger(2,12,51_000_000,Judgment::W1,false);assert_eq!(f.bursts[2].unwrap().duration_ms,95.0);f.trigger(3,48,250_000_000,Judgment::W1,false);assert_eq!(f.bursts[3].unwrap().duration_ms,170.0);}
    #[test] fn mine_and_roll_distinct(){let mut f=Feedback::new(Mode::H2);f.trigger(0,0,0,Judgment::MineHit,false);assert!(f.bursts[0].unwrap().mine);assert_eq!(f.trigger(0,0,1,Judgment::W1,true),0.6);assert!(f.bursts[0].unwrap().roll);}
}
