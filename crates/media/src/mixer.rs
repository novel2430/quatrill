use crate::source::{PCM_RATE, Source};

#[derive(Clone, Copy, Debug)]
pub enum Command {
    Hit { event_ns: u64, lane: usize },
    FeedbackHit { event_ns:u64, lane:usize, gain:f32, mine:bool },
    Playing(bool), Restart, Rate(f64), MusicVolume(f32), HitVolume(f32),
}
const VOICES: usize = 32;
const PERCUSSIVE: usize = 0;
const MINE: usize = 1;
#[derive(Clone, Copy)]
struct Voice { pos: usize, sound: usize, gain:f32, active: bool }
impl Default for Voice { fn default() -> Self { Self { pos: 0, sound: 0, gain:1.0, active: false } } }

pub(crate) struct Mixer {
    pub source: Source, pub cursor: f64, pub rate: f64, pub playing: bool,
    pub epoch: u64, start_cursor: f64, end_cursor: Option<f64>, output_rate: u32, music_volume: f32, hit_volume: f32,
    bank: [Vec<f32>; 2], voices: [Voice; VOICES], pub stolen: u64,
    pub clipped: u64,
}
impl Mixer {
    #[cfg(test)]
    pub fn new(source: Source, output_rate: u32, rate: f64) -> Self {
        Self::with_range(source, output_rate, rate, 0.0, None)
    }
    pub fn with_range(source: Source, output_rate: u32, rate: f64, start: f64, end: Option<f64>) -> Self {
        let end_cursor = source.duration().map(|d|end.unwrap_or(d).max(d)*PCM_RATE as f64);
        let start_cursor = start.min(0.0)*PCM_RATE as f64;
        let bank = std::array::from_fn(|kind| {
            (0..(output_rate as f64 * 0.055) as usize).map(|i| {
                let t = i as f64 / output_rate as f64;
                let tone = |hz: f64| (t * hz * std::f64::consts::TAU).sin();
                let s = match kind {
                    PERCUSSIVE => (tone(720.0) * 0.65 + tone(1730.0) * 0.35) * (-t * 105.0).exp(),
                    _ => (tone(170.0) * 0.65 + tone(293.0) * 0.35) * (-t * 85.0).exp(),
                };
                (s * (t / 0.0005).min(1.0) * ((0.055-t)/0.004).clamp(0.0,1.0) * 0.65) as f32
            }).collect()
        });
        Self { source, cursor: start_cursor, rate, playing: true, epoch: 0, start_cursor, end_cursor, output_rate,
            music_volume: 0.75, hit_volume: 1.0, bank, voices: [Voice::default(); VOICES], stolen: 0, clipped: 0 }
    }
    pub fn command(&mut self, cmd: Command) {
        match cmd {
            Command::Hit { .. } => self.trigger(PERCUSSIVE,1.0),
            Command::FeedbackHit { gain,mine,.. } => self.trigger(if mine{MINE}else{PERCUSSIVE},gain),
            Command::Playing(p) => {self.playing=p;if !p{self.voices.fill(Voice::default());}},
            Command::Restart => { self.cursor = self.start_cursor; self.playing = true; self.epoch += 1; self.voices.fill(Voice::default()); }
            Command::Rate(r) if r.is_finite() => self.rate = r.clamp(0.5, 2.0),
            Command::MusicVolume(v) if v.is_finite() => self.music_volume = v.clamp(0.0, 1.0),
            Command::HitVolume(v) if v.is_finite() => self.hit_volume = v.clamp(0.0, 1.0),
            _ => {}
        }
    }
    fn trigger(&mut self,sound:usize,gain:f32){
        if !self.playing || self.hit_volume==0.0 || !gain.is_finite() || gain<=0.0 {return;}
        let i=self.voices.iter().position(|v|!v.active).unwrap_or_else(||{
            self.stolen+=1;
            self.voices.iter().enumerate().max_by_key(|(_,v)|v.pos).unwrap().0
        });
        self.voices[i]=Voice{pos:0,sound,gain:gain.min(1.25),active:true};
    }
    pub fn frame(&mut self) -> [f32; 2] {
        let mut out = [0.0; 2];
        if self.playing {
            if self.cursor >= 0.0 { out = self.source.sample(self.cursor); }
            self.cursor += self.rate * PCM_RATE as f64 / self.output_rate as f64;
            if let Some(end) = self.end_cursor {
                if self.cursor >= end { self.cursor = end; self.playing = false; }
            }
        }
        let mut hit = 0.0;
        for v in &mut self.voices {
            if v.active {
                hit += self.bank[v.sound][v.pos]*v.gain;
                v.pos += 1;
                if v.pos >= self.bank[v.sound].len() { v.active = false; }
            }
        }
        // Fixed music headroom, continuous soft knee for the entire effect bus.
        // No per-voice count normalization (which jumps as voices end).
        hit *= self.hit_volume * 0.45;
        let excess=(hit.abs()-0.20).max(0.0);
        if excess>0.0{hit=hit.signum()*(0.20+0.08*excess/(0.08+excess));}
        for x in &mut out {
            let v = *x * self.music_volume * 0.72 + hit;
            if v.abs() > 1.0 { self.clipped += 1; }
            *x = v.clamp(-1.0, 1.0);
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn transport() {
        let mut m = Mixer::new(Source::Metronome, 48_000, 0.8);
        for _ in 0..480 { m.frame(); }
        assert!((m.cursor - 384.0).abs() < 1e-6);
        m.command(Command::Playing(false)); m.frame(); assert!((m.cursor-384.0).abs()<1e-6);
        m.command(Command::Restart); assert_eq!(m.cursor, 0.0); assert_eq!(m.epoch, 1);
    }
    #[test] fn silent_pre_and_post_roll() {
        let mut m=Mixer::with_range(Source::Pcm(vec![[0.5;2];480].into()),48000,1.0,-0.01,Some(0.02));
        for _ in 0..480 {assert_eq!(m.frame(),[0.0;2]);}
        assert!(m.frame()[0]>0.0);
        for _ in 0..479 {m.frame();}
        assert!(m.playing);assert_eq!(m.frame(),[0.0;2]);
        for _ in 0..479 {m.frame();}
        assert!(!m.playing);assert_eq!(m.cursor,960.0);
        m.command(Command::Restart);assert_eq!(m.cursor,-480.0);
    }
    #[test] fn bounded_polyphony() {
        let mut m = Mixer::new(Source::Metronome, 48_000, 1.0);
        for _ in 0..100 { m.command(Command::Hit { event_ns: 0, lane: 0 }); }
        assert_eq!(m.stolen, 68);
        for _ in 0..4000 { assert!(m.frame().iter().all(|v| v.is_finite() && v.abs() <= 1.0)); }
        assert!(m.voices.iter().all(|v| !v.active));
    }
    #[test] fn feedback_mine_sound_and_mute(){
        let mut m=Mixer::new(Source::Pcm(vec![[0.0;2];4800].into()),48_000,1.0);
        assert_ne!(m.bank[PERCUSSIVE],m.bank[MINE]);assert_eq!(m.hit_volume,1.0);m.command(Command::FeedbackHit{event_ns:0,lane:0,gain:1.0,mine:true});
        assert_eq!(m.voices[0].sound,MINE);assert!(m.voices[0].active);
        m.command(Command::Playing(false));assert!(m.voices.iter().all(|v|!v.active));
        m.command(Command::Playing(true));m.command(Command::HitVolume(0.0));m.command(Command::FeedbackHit{event_ns:1,lane:0,gain:1.0,mine:false});
        assert!(m.voices.iter().all(|v|!v.active));
    }
    #[test] fn normal_hits_use_percussive(){
        let mut m=Mixer::new(Source::Metronome,48_000,1.0);
        m.command(Command::Hit{event_ns:0,lane:0});
        m.command(Command::FeedbackHit{event_ns:1,lane:1,gain:1.0,mine:false});
        assert!(m.voices[..2].iter().all(|v|v.active&&v.sound==PERCUSSIVE));
    }
    #[test] fn feedback_peak_headroom(){
        let mut m=Mixer::new(Source::Pcm(vec![[1.0,-1.0];4800].into()),48_000,1.0);
        m.command(Command::MusicVolume(1.0));m.command(Command::HitVolume(1.0));
        for _ in 0..32 {m.command(Command::FeedbackHit{event_ns:0,lane:0,gain:1.25,mine:false});}
        for _ in 0..4000 {assert!(m.frame().iter().all(|v|v.is_finite()&&v.abs()<=1.0));}
        assert_eq!(m.clipped,0);assert!(m.voices.iter().all(|v|!v.active));
    }
    #[test] fn pcm_eof_and_rate() {
        let mut m = Mixer::new(Source::Pcm(vec![[0.5; 2]; 480].into()), 48_000, 2.0);
        for _ in 0..240 { m.frame(); }
        assert!(!m.playing); assert_eq!(m.cursor, 480.0);
    }
}
