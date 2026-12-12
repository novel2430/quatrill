//! R04/R05: bounded, time-based presentation state. Never feeds back into scoring.
use quatrill_core::judgment::Judgment;
use serde::{Deserialize, Serialize};

/// The previous full-strength visual response now sits at 65% of the slider.
pub const VISUAL_REFERENCE: f32 = 0.65;
pub fn visual_gain(value: f32) -> f32 {
    if value.is_finite() { value.clamp(0.0, 1.0) / VISUAL_REFERENCE } else { 1.0 }
}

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
    pub fn envelope(self,now:u64)->f32 {
        // Instant attack, readable first few frames, then a smooth finite tail.
        let p=self.phase(now);
        if p>=1.0 {0.0} else if p<=0.08 {1.0} else {
            let t=(p-0.08)/0.92;
            (1.0-t)*(1.0-t)*(1.0+0.65*t)
        }
    }
    pub fn phase(self,now:u64)->f32 {(now.saturating_sub(self.at) as f32/1_000_000.0/self.duration_ms).clamp(0.0,1.0)}
}
/// Exactly one transient per lane. Retrigger replaces, never appends.
#[derive(Debug)]
pub struct Feedback {
    pub mode:Mode, pub bursts:[Option<Burst>;4], pub auto_press:[Option<u64>;4], pub judgment_at:Option<u64>,
    previous_hit:[Option<u64>;4], chord:Option<(i32,u64,u8)>, last_row:Option<(i32,u64,f32)>,
}
// Continuous density response based on actual elapsed time, not frame count.
fn density(interval_ns:u64, fast_ms:f32, slow_ms:f32)->f32 {
    ((slow_ms-interval_ns as f32/1_000_000.0)/(slow_ms-fast_ms)).clamp(0.0,1.0)
}
fn chord_weight(mask:u8)->f32 {1.0+0.10*mask.count_ones().saturating_sub(1) as f32}
impl Feedback {
    pub fn new(mode:Mode)->Self {Self{mode,bursts:[None;4],auto_press:[None;4],judgment_at:None,previous_hit:[None;4],chord:None,last_row:None}}
    pub fn clear(&mut self){*self=Self::new(self.mode);}
    pub fn trigger(&mut self,lane:usize,row:i32,now:u64,judgment:Judgment,roll:bool)->f32 {
        let mine=judgment==Judgment::MineHit;
        let mut weight:f32=if roll{0.80}else{1.0};let mut duration:f32=if mine{220.0}else if roll{120.0}else{185.0};let mut gain:f32=if roll{0.6}else{1.0};
        if self.mode.dynamic()&&!mine&&!roll {
            // Preserve positive feedback even for imperfect hits; color/text still distinguish quality.
            let quality=match judgment{Judgment::W1=>1.0,Judgment::W2=>0.96,Judgment::W3=>0.88,Judgment::W4=>0.78,_=>0.68};
            let existing=self.chord.filter(|(r,t,_)|*r==row&&now.saturating_sub(*t)<=35_000_000);
            let (first,old_mask)=existing.map_or((now,0),|(_,t,m)|(t,m));
            let mask=old_mask|(1u8<<lane);self.chord=Some((row,first,mask));
            let chord=chord_weight(mask);
            // Strengthen already visible bursts of this chord, without retriggering
            // their animation or delaying any sound. Mine/roll replacements are excluded.
            if mask!=old_mask {
                for i in 0..4 {
                    if i!=lane && old_mask&(1u8<<i)!=0 {
                        if let Some(b)=self.bursts[i].as_mut(){
                            if b.at>=first && !b.mine && !b.roll {
                                b.weight=(b.weight*chord/chord_weight(old_mask)).min(1.30);
                            }
                        }
                    }
                }
            }
            let row_density=match self.last_row {
                Some((r,_,d)) if r==row=>d,
                Some((_,t,_))=>{let d=density(now.saturating_sub(t),45.0,115.0);self.last_row=Some((row,now,d));d},
                None=>{self.last_row=Some((row,now,0.0));0.0},
            };
            let lane_density=self.previous_hit[lane].map_or(0.0,|t|density(now.saturating_sub(t),55.0,140.0));
            let dense=row_density.max(lane_density);
            weight=quality*chord*(1.0-0.20*dense);
            duration=185.0-90.0*dense;
            gain=(0.80+0.20*quality)*chord*(1.0-0.12*dense);
        }
        if !mine&&!roll{self.previous_hit[lane]=Some(now);}
        self.bursts[lane]=Some(Burst{at:now,weight:weight.min(1.30),duration_ms:duration,mine,roll});
        gain.min(1.25)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn visual_reference_and_headroom(){
        assert_eq!(visual_gain(0.0),0.0);
        assert_eq!(visual_gain(VISUAL_REFERENCE),1.0);
        assert!((visual_gain(1.0)-1.0/0.65).abs()<1e-6);
        assert_eq!(visual_gain(2.0),visual_gain(1.0));
        assert_eq!(visual_gain(f32::NAN),1.0);
    }
    #[test] fn retrigger_is_bounded(){let mut f=Feedback::new(Mode::H3);for n in 0..10_000 {f.trigger(n%4,n as i32, n as u64*1_000_000,Judgment::W1,false);}assert_eq!(f.bursts.iter().flatten().count(),4);assert!(f.bursts.iter().flatten().all(|b|b.envelope(20_000_000_000)==0.0));f.clear();assert!(f.bursts.iter().all(Option::is_none));}
    #[test] fn modes_and_chords(){let mut f=Feedback::new(Mode::H3);assert_eq!(f.trigger(0,0,0,Judgment::W1,false),1.0);assert!(f.trigger(1,0,1_000_000,Judgment::W1,false)>1.0);f.trigger(0,1,20_000_000,Judgment::W3,false);assert_eq!(f.bursts[0].unwrap().duration_ms,95.0);assert!(!Mode::H0.visual());assert!(!Mode::H1.audio());assert!(Mode::H2.audio());assert!(!Mode::H2.dynamic());}
    #[test] fn alternating_stream_suppresses_effects(){let mut f=Feedback::new(Mode::H3);f.trigger(0,0,0,Judgment::W1,false);f.trigger(1,12,50_000_000,Judgment::W1,false);assert!(f.bursts[1].unwrap().duration_ms>95.0 && f.bursts[1].unwrap().duration_ms<185.0);f.trigger(2,12,51_000_000,Judgment::W1,false);assert_eq!(f.bursts[2].unwrap().duration_ms,f.bursts[1].unwrap().duration_ms);f.trigger(3,48,250_000_000,Judgment::W1,false);assert_eq!(f.bursts[3].unwrap().duration_ms,185.0);}
    #[test] fn chord_visual_equalizes_without_retrigger(){
        let mut f=Feedback::new(Mode::H3);
        assert_eq!(f.trigger(0,0,100,Judgment::W1,false),1.0);
        for lane in 1..4 {f.trigger(lane,0,100+lane as u64*1_000_000,Judgment::W1,false);}
        assert_eq!(f.bursts[0].unwrap().at,100);
        for b in f.bursts.iter().flatten(){assert!((b.weight-1.30).abs()<1e-5);}
    }
    #[test] fn envelope_and_density_are_bounded(){
        let b=Burst{at:0,weight:1.0,duration_ms:185.0,mine:false,roll:false};
        let mut prev=1.0;
        for ms in 0..=200 {let v=b.envelope(ms*1_000_000);assert!((0.0..=1.0).contains(&v)&&v<=prev+1e-6);prev=v;}
        assert_eq!(prev,0.0);
        assert_eq!(density(45_000_000,45.0,115.0),1.0);
        assert_eq!(density(115_000_000,45.0,115.0),0.0);
        assert_eq!(density(80_000_000,45.0,115.0),0.5);
    }
    #[test] fn mine_and_roll_distinct(){let mut f=Feedback::new(Mode::H2);f.trigger(0,0,0,Judgment::MineHit,false);assert!(f.bursts[0].unwrap().mine);assert_eq!(f.trigger(0,0,1,Judgment::W1,true),0.6);assert!(f.bursts[0].unwrap().roll);}
}
