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
        // Preserve special-note flashes; ordinary hits hold a readable peak
        // for 24 ms even in dense streams. Density mainly trims the tail.
        let hold=if self.mine||self.roll{self.duration_ms*0.08}else{24.0};
        let tail=self.tail(now,hold,self.duration_ms);
        tail*tail*(1.65-0.65*tail)
    }
    pub fn phase(self,now:u64)->f32 {(now.saturating_sub(self.at) as f32/1_000_000.0/self.duration_ms).clamp(0.0,1.0)}
    fn tail(self,now:u64,hold:f32,total:f32)->f32 {
        if now<self.at{return 0.0;}
        let age=(now-self.at) as f32/1_000_000.0;
        (1.0-(age-hold).max(0.0)/(total-hold)).clamp(0.0,1.0)
    }
    /// Receptor rebound is independent of the expanding lane-local effect.
    /// Never extend beyond the burst in dense play. Mine remains a warning,
    /// and roll refresh gets a shorter, lighter rebound.
    pub fn receptor_envelope(self,now:u64)->f32 {
        if self.mine{return 0.0;}
        let (hold,total)=if self.roll{(16.0,80.0)}else{(24.0,self.duration_ms.min(130.0))};
        self.tail(now,hold,total).powi(2)
    }
}

/// Immediate input response, independent of judgment and visual intensity.
pub fn receptor_input(now:u64,at:Option<u64>)->f32 {
    remaining(now,at,70_000_000).powi(2)
}

/// Take the larger response, rather than stacking input and judged peaks.
/// At reference intensity: idle .90, empty press 1.00, full hit 1.16.
/// Higher slider values retain headroom, bounded by the existing gain cap.
pub fn receptor_scale(input:f32,hit:f32,headroom:f32)->f32 {
    0.90+(0.10*input).max(0.26*hit.min(headroom))
}
/// R05-R6-r1: two bounded, independent HUD envelopes. This is presentation
/// state only; the authoritative combo always comes from Engine::score.
#[derive(Debug, Default)]
pub struct ComboAnimation {
    count:u64, hit_at:Option<u64>, milestone_at:Option<u64>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComboVisual {pub scale:f32,pub milestone_tint:f32,pub milestone_outline:f32}
impl ComboVisual {
    pub const REST:Self=Self{scale:1.0,milestone_tint:0.0,milestone_outline:0.0};
}
impl ComboAnimation {
    pub const PEAK_SCALE:f32=1.40;
    pub fn reset(&mut self,count:u64){*self=Self{count,..Self::default()};}
    /// Observe the ordered judgment stream, not the final frame total. A chord
    /// can cross a hundred, and a break followed by another hit in the same
    /// batch must still cancel the old milestone. Mirrors J4's combo rules.
    pub fn observe(&mut self,j:Judgment,now:u64){
        match j {
            Judgment::W1|Judgment::W2|Judgment::W3=>{
                let previous=self.count;
                self.count=self.count.saturating_add(1);
                self.hit_at=Some(now);
                if self.count/100>previous/100 {self.milestone_at=Some(now);}
            }
            Judgment::W4|Judgment::W5|Judgment::Miss|Judgment::Dropped|Judgment::MineHit=>self.reset(0),
            Judgment::Held|Judgment::MineAvoided=>{},
        }
    }
    /// Never invent a pulse on resynchronization (pause/seek or an engine reset).
    pub fn reconcile(&mut self,count:u64){if self.count!=count{self.reset(count);}}
    pub fn sample(&self,now:u64)->ComboVisual {
        let ordinary=remaining(now,self.hit_at,110_000_000).powi(3);
        let scale_tail=held_remaining(now,self.milestone_at,70_000_000,250_000_000);
        // Complement of smoothstep: keep the peak readable, then ease back.
        let milestone_scale=scale_tail*scale_tail*(3.0-2.0*scale_tail);
        let milestone_tint=held_remaining(now,self.milestone_at,140_000_000,420_000_000);
        let milestone_outline=held_remaining(now,self.milestone_at,70_000_000,350_000_000);
        ComboVisual{
            scale:(1.0+0.18*ordinary).max(1.0+(Self::PEAK_SCALE-1.0)*milestone_scale),
            milestone_tint,milestone_outline,
        }
    }
}
fn remaining(now:u64,start:Option<u64>,duration:u64)->f32 {
    start.filter(|&at|now>=at).map_or(0.0,|at|1.0-(now.saturating_sub(at) as f64/duration as f64).min(1.0) as f32)
}

/// A full-strength plateau followed by a finite linear tail. Missing or
/// future events are silent; all callers have total > hold.
fn held_remaining(now:u64,start:Option<u64>,hold:u64,total:u64)->f32 {
    start.filter(|&at|now>=at).map_or(0.0,|at|{
        1.0-(now.saturating_sub(at).saturating_sub(hold) as f64/(total-hold) as f64).min(1.0) as f32
    })
}

/// R05-R6-r2: sample the latest judgment only. The existing event timestamp
/// is authoritative for presentation; no queue, allocation or scoring state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JudgmentVisual {pub scale:f32,pub alpha:f32,pub rise:f32}
impl JudgmentVisual {
    pub const PEAK_SCALE:f32=1.15;
    pub const MAX_RISE:f32=7.0;
    pub const STATIC:Self=Self{scale:1.0,alpha:1.0,rise:0.0};
    pub const HIDDEN:Self=Self{scale:1.0,alpha:0.0,rise:0.0};
    fn amplitude(j:Judgment)->f32 {
        match j {
            Judgment::W1=>0.15,Judgment::W2=>0.12,Judgment::W3|Judgment::Held=>0.08,
            Judgment::W4=>0.04,
            Judgment::W5|Judgment::Miss|Judgment::Dropped|Judgment::MineHit|Judgment::MineAvoided=>0.0,
        }
    }
    pub fn sample(now:u64,at:Option<u64>,judgment:Option<Judgment>)->Self {
        let (Some(at),Some(j))=(at,judgment) else{return Self::HIDDEN;};
        if now<at||now-at>=380_000_000||j==Judgment::MineAvoided{return Self::HIDDEN;}
        let attack=remaining(now,Some(at),100_000_000).powi(3);
        let alpha=held_remaining(now,Some(at),220_000_000,380_000_000);
        Self{scale:1.0+Self::amplitude(j)*attack,alpha,rise:Self::MAX_RISE*(1.0-alpha)}
    }
}

/// Exactly one transient per lane. Retrigger replaces, never appends.
#[derive(Debug)]
pub struct Feedback {
    pub mode:Mode, pub bursts:[Option<Burst>;4], pub auto_press:[Option<u64>;4], pub judgment_at:Option<u64>, pub combo:ComboAnimation,
    previous_hit:[Option<u64>;4], chord:Option<(i32,u64,u8)>, last_row:Option<(i32,u64,f32)>,
}
// Continuous density response based on actual elapsed time, not frame count.
fn density(interval_ns:u64, fast_ms:f32, slow_ms:f32)->f32 {
    ((slow_ms-interval_ns as f32/1_000_000.0)/(slow_ms-fast_ms)).clamp(0.0,1.0)
}
fn chord_weight(mask:u8)->f32 {1.0+0.10*mask.count_ones().saturating_sub(1) as f32}
impl Feedback {
    pub fn new(mode:Mode)->Self {Self{mode,bursts:[None;4],auto_press:[None;4],judgment_at:None,combo:ComboAnimation::default(),previous_hit:[None;4],chord:None,last_row:None}}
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
            weight=quality*chord*(1.0-0.05*dense);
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
    #[test] fn alternating_stream_shortens_tail(){let mut f=Feedback::new(Mode::H3);f.trigger(0,0,0,Judgment::W1,false);f.trigger(1,12,50_000_000,Judgment::W1,false);assert!(f.bursts[1].unwrap().duration_ms>95.0 && f.bursts[1].unwrap().duration_ms<185.0);f.trigger(2,12,51_000_000,Judgment::W1,false);assert_eq!(f.bursts[2].unwrap().duration_ms,f.bursts[1].unwrap().duration_ms);f.trigger(3,48,250_000_000,Judgment::W1,false);assert_eq!(f.bursts[3].unwrap().duration_ms,185.0);}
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
    #[test] fn dense_hits_keep_peak_but_not_tail_or_audio_gain(){
        let mut f=Feedback::new(Mode::H3);
        assert_eq!(f.trigger(0,0,0,Judgment::W1,false),1.0);
        let sparse=f.bursts[0].unwrap();
        let gain=f.trigger(1,12,40_000_000,Judgment::W1,false);
        let dense=f.bursts[1].unwrap();
        assert_eq!(dense.duration_ms,95.0);assert!((dense.weight-0.95).abs()<1e-6);
        assert!((gain-0.88).abs()<1e-6); // original audio density multiplier
        assert_eq!(dense.envelope(dense.at+24_000_000),1.0);
        assert_eq!(dense.envelope(dense.at+95_000_000),0.0);
        assert!(sparse.envelope(95_000_000)>0.0);
        assert_eq!(dense.receptor_envelope(dense.at+95_000_000),0.0);
        let mut fixed=Feedback::new(Mode::H2);
        fixed.trigger(0,0,0,Judgment::W1,false);fixed.trigger(0,1,40_000_000,Judgment::W1,false);
        let b=fixed.bursts[0].unwrap();assert_eq!(b.duration_ms,185.0);assert_eq!(b.weight,1.0);
    }
    #[test] fn receptor_input_and_hit_are_independent_and_bounded(){
        assert_eq!(receptor_input(0,None),0.0);assert_eq!(receptor_input(0,Some(1)),0.0);
        assert_eq!(receptor_input(0,Some(0)),1.0);
        assert_eq!(receptor_input(35_000_000,Some(0)),0.25);
        assert_eq!(receptor_input(70_000_000,Some(0)),0.0);
        for (p,h,want) in [(0.0,0.0,0.90),(1.0,0.0,1.00),(0.0,1.0,1.16),(1.0,1.0,1.16)]{
            assert!((receptor_scale(p,h,1.0)-want).abs()<1e-6);
        }
        let b=Burst{at:1,weight:1.0,duration_ms:185.0,mine:false,roll:false};
        assert_eq!(b.receptor_envelope(0),0.0);
        assert_eq!(b.receptor_envelope(24_000_001),1.0);
        assert!((b.receptor_envelope(77_000_001)-0.25).abs()<1e-6);
        assert_eq!(b.receptor_envelope(130_000_001),0.0);
        assert!(b.envelope(130_000_001)>0.0);
        let roll=Burst{roll:true,weight:0.80,duration_ms:120.0,..b};
        assert_eq!(roll.receptor_envelope(16_000_001),1.0);
        assert_eq!(roll.receptor_envelope(80_000_001),0.0);
        let mine=Burst{mine:true,duration_ms:220.0,..b};
        assert_eq!(mine.receptor_envelope(1),0.0);assert_eq!(mine.envelope(1),1.0);
        let gain=visual_gain(1.0);
        assert!(receptor_scale(1.0,1.30*gain,gain)<=1.301);
    }
    #[test] fn ordinary_and_special_envelopes_decay_monotonically(){
        for (duration,mine,roll) in [(95.0,false,false),(130.0,false,false),(185.0,false,false),(120.0,false,true),(220.0,true,false)]{
            let b=Burst{at:1,weight:1.0,duration_ms:duration,mine,roll};
            assert_eq!(b.envelope(0),0.0);
            let mut previous=[1.0,1.0];
            for ms in 0..=221 {
                let now=1+ms*1_000_000;
                for (i,v) in [b.envelope(now),b.receptor_envelope(now)].into_iter().enumerate(){
                    assert!((0.0..=1.0).contains(&v)&&v<=previous[i]+1e-6);previous[i]=v;
                }
            }
            assert_eq!(previous,[0.0,0.0]);
        }
    }
    #[test] fn mine_and_roll_distinct(){let mut f=Feedback::new(Mode::H2);f.trigger(0,0,0,Judgment::MineHit,false);assert!(f.bursts[0].unwrap().mine);assert_eq!(f.trigger(0,0,1,Judgment::W1,true),0.6);assert!(f.bursts[0].unwrap().roll);}
}

#[cfg(test)]
mod combo_tests {
    use super::*;
    #[test] fn ordinary_is_time_based_and_finite(){
        let mut a=ComboAnimation::default();
        assert_eq!(a.sample(0),ComboVisual::REST);
        a.observe(Judgment::W1,1_000_000);
        assert!((a.sample(1_000_000).scale-1.18).abs()<1e-6);
        assert!((a.sample(56_000_000).scale-1.0225).abs()<1e-6);
        assert_eq!(a.sample(111_000_000),ComboVisual::REST);
        assert_eq!(a.sample(0),ComboVisual::REST);
    }
    #[test] fn hundred_crossing_survives_retrigger_without_stacking(){
        let mut a=ComboAnimation::default();a.reset(98);
        for j in [Judgment::W1,Judgment::W2,Judgment::W3]{a.observe(j,1);}
        assert_eq!(a.count,101);assert_eq!(a.sample(1).scale,ComboAnimation::PEAK_SCALE);
        a.observe(Judgment::W1,80_000_001);
        let v=a.sample(80_000_001);assert!(v.milestone_tint>0.0&&v.milestone_outline>0.0);assert!(v.scale<=ComboAnimation::PEAK_SCALE);
        assert_eq!(a.sample(420_000_001),ComboVisual::REST);
        for n in [199,299,999]{a.reset(n);a.observe(Judgment::W1,0);assert_eq!(a.sample(0).scale,ComboAnimation::PEAK_SCALE);}
    }
    #[test] fn milestone_plateaus_and_independent_tails(){
        let mut a=ComboAnimation::default();a.reset(99);a.observe(Judgment::W1,1);
        let sample=|ms:u64|a.sample(1+ms*1_000_000);
        assert_eq!(a.sample(0),ComboVisual::REST);
        for ms in [0,16,33,70]{let v=sample(ms);assert_eq!(v.scale,ComboAnimation::PEAK_SCALE);assert_eq!(v.milestone_tint,1.0);assert_eq!(v.milestone_outline,1.0);}
        assert!((sample(160).scale-1.20).abs()<1e-6);
        assert_eq!(sample(140).milestone_tint,1.0);
        let v=sample(250);assert_eq!(v.scale,1.0);assert!(v.milestone_tint>0.0&&v.milestone_outline>0.0);
        let v=sample(350);assert_eq!(v.milestone_outline,0.0);assert!((v.milestone_tint-0.25).abs()<1e-6);
        assert_eq!(sample(420),ComboVisual::REST);
        let mut previous=sample(0);
        for ms in 1..=420 {let v=sample(ms);assert!(v.scale<=previous.scale+1e-6);assert!(v.milestone_tint<=previous.milestone_tint);assert!(v.milestone_outline<=previous.milestone_outline);previous=v;}
    }
    #[test] fn breaks_cancel_both_envelopes_even_with_new_hit_in_batch(){
        for j in [Judgment::W4,Judgment::W5,Judgment::Miss,Judgment::Dropped,Judgment::MineHit]{
            let mut a=ComboAnimation::default();a.reset(99);a.observe(Judgment::W1,0);a.observe(j,1);
            assert_eq!(a.sample(1),ComboVisual::REST);assert_eq!(a.count,0);
            a.observe(Judgment::W3,1);assert_eq!(a.sample(1).milestone_tint,0.0);assert_eq!(a.count,1);
        }
    }
    #[test] fn held_and_avoided_never_retrigger_and_resync_is_silent(){
        let mut a=ComboAnimation::default();a.reset(99);
        for j in [Judgment::Held,Judgment::MineAvoided]{a.observe(j,0);}
        assert_eq!(a.count,99);assert_eq!(a.sample(0),ComboVisual::REST);
        a.observe(Judgment::W1,0);a.observe(Judgment::Held,420_000_000);
        assert_eq!(a.sample(420_000_000),ComboVisual::REST);
        a.reconcile(199);assert_eq!(a.sample(0),ComboVisual::REST);
        a.observe(Judgment::W1,1);assert_eq!(a.sample(1).milestone_tint,1.0);
        a.reset(200);assert_eq!(a.sample(1),ComboVisual::REST);
    }
}

#[cfg(test)]
mod judgment_tests {
    use super::*;
    #[test] fn quality_peaks_and_shared_timing(){
        for (j,peak) in [(Judgment::W1,1.15_f32),(Judgment::W2,1.12),(Judgment::W3,1.08),(Judgment::W4,1.04),(Judgment::W5,1.0),(Judgment::Miss,1.0),(Judgment::Held,1.08),(Judgment::Dropped,1.0),(Judgment::MineHit,1.0)]{
            let sample=|ms:u64|JudgmentVisual::sample(1+ms*1_000_000,Some(1),Some(j));
            assert!((sample(0).scale-peak).abs()<1e-6);
            assert!((sample(50).scale-(1.0+(peak-1.0)*0.125)).abs()<1e-6);
            assert_eq!(sample(100),JudgmentVisual::STATIC);
            assert_eq!(sample(220),JudgmentVisual::STATIC);
            let v=sample(300);assert_eq!(v.scale,1.0);assert_eq!(v.alpha,0.5);assert_eq!(v.rise,3.5);
            assert_eq!(sample(380),JudgmentVisual::HIDDEN);
            let mut prev=sample(0);
            for ms in 1..380 {let v=sample(ms);assert!(v.scale<=prev.scale&&v.alpha<=prev.alpha&&v.rise>=prev.rise);prev=v;}
        }
    }
    #[test] fn missing_future_and_unjudged_are_silent(){
        for (at,j) in [(None,Some(Judgment::W1)),(Some(0),None),(Some(2),Some(Judgment::W1)),(Some(0),Some(Judgment::MineAvoided))]{
            assert_eq!(JudgmentVisual::sample(1,at,j),JudgmentVisual::HIDDEN);
        }
        assert_eq!(JudgmentVisual::sample(u64::MAX,Some(0),Some(Judgment::W1)),JudgmentVisual::HIDDEN);
    }
    #[test] fn retrigger_replaces_and_clear_hides(){
        let mut f=Feedback::new(Mode::H3);f.judgment_at=Some(0);
        assert!(JudgmentVisual::sample(300_000_000,f.judgment_at,Some(Judgment::W1)).alpha<1.0);
        f.judgment_at=Some(300_000_000);
        assert_eq!(JudgmentVisual::sample(300_000_000,f.judgment_at,Some(Judgment::Miss)),JudgmentVisual::STATIC);
        f.clear();assert_eq!(JudgmentVisual::sample(300_000_001,f.judgment_at,Some(Judgment::Miss)),JudgmentVisual::HIDDEN);
    }
}
