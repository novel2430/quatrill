//! R06: native SDL background pass, clock-driven frame selection, fail-soft media.
use crate::terminal::{self, Style as TermStyle};
use crate::ui_canvas::OwnedTexture;
use egui_sdl3::sdl3::{
    pixels::{Color, PixelFormat},
    rect::Rect,
    render::{BlendMode, Canvas, FRect, ScaleMode},
    video::Window,
};
use quatrill_content::background::Plan;
use quatrill_media::video::{Decoder, Frame};
use std::{
    path::PathBuf,
    sync::mpsc::TryRecvError,
    thread::JoinHandle,
    time::{Duration, Instant},
};

const MAX_LAG: f64 = 0.30;
const STALL: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Stats {
    uploaded: u64,
    discarded: u64,
    failures: u64,
    late_frames: u64,
    max_display_lag: f64,
}
struct Slot {
    decoder: Option<Decoder>,
    texture: Option<OwnedTexture>,
    pending: Option<Frame>,
    pts: Option<f64>,
    finished: bool,
    failed: bool,
    last_progress: Instant,
}
impl Slot {
    fn new(path: PathBuf, movie: bool, repeat: bool) -> Self {
        Self {
            decoder: Some(Decoder::start(path, movie, repeat)),
            texture: None,
            pending: None,
            pts: None,
            finished: false,
            failed: false,
            last_progress: Instant::now(),
        }
    }
    fn fail(&mut self, error: &str, stats: &mut Stats, retired: &mut Vec<JoinHandle<()>>) {
        eprintln!(
            "{} {error}",
            terminal::stderr().paint(TermStyle::Warning, "Quatrill background fallback:")
        );
        stats.failures += 1;
        self.failed = true;
        self.retire(retired);
    }
    fn retire_decoder(&mut self, retired: &mut Vec<JoinHandle<()>>) {
        if let Some(decoder) = self.decoder.take() {
            if let Some(handle) = decoder.retire() {
                retired.push(handle);
            }
        }
    }
    fn retire(&mut self, retired: &mut Vec<JoinHandle<()>>) {
        self.retire_decoder(retired);
        self.pending = None;
        self.free_texture();
    }
    fn free_texture(&mut self) {
        drop(self.texture.take());
    }
    fn upload(&mut self, canvas: &mut Canvas<Window>, f: Frame) -> Result<(), String> {
        let [w, h] = f.image.size;
        if self.texture.as_ref().is_some_and(|t| {
            let q = t.get().query();
            q.width != w as u32 || q.height != h as u32
        }) {
            self.free_texture();
        }
        if self.texture.is_none() {
            let creator = canvas.texture_creator();
            let mut t = creator
                .create_texture_streaming(PixelFormat::RGBA32, w as u32, h as u32)
                .map_err(|e| e.to_string())?;
            t.set_scale_mode(ScaleMode::Linear);
            t.set_blend_mode(BlendMode::Blend);
            self.texture = Some(OwnedTexture::new(t));
        }
        self.texture
            .as_mut()
            .unwrap()
            .get_mut()
            .update(None, &f.image.rgba, w * 4)
            .map_err(|e| e.to_string())?;
        self.pts = Some(f.pts);
        Ok(())
    }
    /// Only take frames whose PTS has arrived. Drop superseded frames before GPU
    /// upload and cap per-frame drain work even when decoding is far behind.
    fn poll(
        &mut self,
        canvas: &mut Canvas<Window>,
        target: f64,
        stats: &mut Stats,
        retired: &mut Vec<JoinHandle<()>>,
    ) {
        if self.failed {
            return;
        }
        let mut newest = None;
        for _ in 0..8 {
            let f = if let Some(f) = self.pending.take() {
                f
            } else {
                let Some(d) = self.decoder.as_ref() else {
                    break;
                };
                match d.try_recv() {
                    Ok(Ok(f)) => {
                        self.last_progress = Instant::now();
                        f
                    }
                    Ok(Err(e)) => {
                        self.fail(&e, stats, retired);
                        return;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.finished = true;
                        self.retire_decoder(retired);
                        break;
                    }
                }
            };
            if f.pts > target + 0.000001 {
                self.pending = Some(f);
                break;
            }
            if newest.replace(f).is_some() {
                stats.discarded += 1;
            }
        }
        if let Some(f) = newest {
            if let Err(e) = self.upload(canvas, f) {
                self.fail(&e, stats, retired);
                return;
            }
            stats.uploaded += 1;
        }
        let needs_frame = self.pts.is_none_or(|pts| target - pts > MAX_LAG);
        if !self.finished && needs_frame && self.last_progress.elapsed() > STALL {
            self.fail("decoder stalled for five seconds", stats, retired);
        }
        if self.finished && self.pts.is_none() {
            self.fail("empty background", stats, retired);
        }
    }
    fn drawable(&self, target: f64) -> bool {
        !self.failed
            && self.texture.is_some()
            && (self.pts.is_some_and(|pts| {
                pts <= target + 1.0 / quatrill_media::video::FPS
                    && (self.finished || target - pts <= MAX_LAG)
            }))
    }
    fn draw(&self, canvas: &mut Canvas<Window>, w: u32, h: u32) -> Result<bool, String> {
        let Some(t) = self.texture.as_ref() else {
            return Ok(false);
        };
        let q = t.get().query();
        let (x, y, dw, dh) = fit(w as f32, h as f32, q.width as f32, q.height as f32);
        canvas
            .copy(t.get(), None::<FRect>, FRect::new(x, y, dw, dh))
            .map_err(|e| e.to_string())?;
        Ok(true)
    }
}
impl Drop for Slot {
    fn drop(&mut self) {
        self.decoder = None;
        self.free_texture();
    }
}
fn fit(w: f32, h: f32, iw: f32, ih: f32) -> (f32, f32, f32, f32) {
    let scale = (w / iw).min(h / ih);
    let (dw, dh) = (iw * scale, ih * scale);
    ((w - dw) * 0.5, (h - dh) * 0.5, dw, dh)
}

pub struct Background {
    plan: Plan,
    brightness: f32,
    video_enabled: bool,
    base: Option<Slot>,
    still: Option<(PathBuf, Slot)>,
    movie: Option<(usize, u64, Slot)>,
    stats: Stats,
    retired: Vec<JoinHandle<()>>,
}
impl Background {
    pub fn new(plan: Plan, brightness: f32, video_enabled: bool) -> Self {
        let base = if brightness > 0.0 {
            plan.image.clone().map(|p| Slot::new(p, false, false))
        } else {
            None
        };
        eprintln!(
            "{} image={} cues={} video={} brightness={:.2}",
            terminal::stderr().paint(TermStyle::Heading, "Quatrill background:"),
            plan.image.is_some(),
            plan.cues.len(),
            video_enabled,
            brightness
        );
        Self {
            plan,
            brightness,
            video_enabled,
            base,
            still: None,
            movie: None,
            stats: Stats::default(),
            retired: Vec::new(),
        }
    }
    fn reap(&mut self) {
        let mut i = 0;
        while i < self.retired.len() {
            if self.retired[i].is_finished() {
                let h = self.retired.swap_remove(i);
                if h.join().is_err() {
                    eprintln!(
                        "{}",
                        terminal::stderr()
                            .paint(TermStyle::Error, "Background supervisor panicked")
                    );
                }
            } else {
                i += 1;
            }
        }
    }
    fn retire_slots(&mut self) {
        if let Some(mut s) = self.base.take() {
            s.retire(&mut self.retired);
        }
        if let Some((_, mut s)) = self.still.take() {
            s.retire(&mut self.retired);
        }
        if let Some((_, _, mut s)) = self.movie.take() {
            s.retire(&mut self.retired);
        }
    }
    /// Fail soft without dropping (and joining) the background on a live frame.
    pub fn disable(&mut self) {
        self.brightness = 0.0;
        self.stats.failures += 1;
        self.retire_slots();
    }
    pub fn draw(
        &mut self,
        canvas: &mut Canvas<Window>,
        clock: Option<(f64, u64)>,
        w: u32,
        h: u32,
    ) -> Result<(), String> {
        // Retry/seek/cue changes must never join a live decoder on a frame.
        self.reap();
        if self.brightness <= 0.0 {
            return Ok(());
        }
        let (seconds, epoch) = clock.unwrap_or((-86400.0, 0));
        // During the lead-in prewarm a video that starts at or before song zero,
        // but never advance its PTS before the audible source clock reaches it.
        let scene_seconds = seconds.max(0.0);
        let (image, movie) = self.plan.scene(scene_seconds, self.video_enabled);
        let extra = image.filter(|p| Some(*p) != self.plan.image.as_deref());
        if self.still.as_ref().map(|(p, _)| p.as_path()) != extra {
            if let Some((_, mut slot)) = self.still.take() {
                slot.retire(&mut self.retired);
            }
            self.still = extra.map(|p| (p.to_owned(), Slot::new(p.to_owned(), false, false)));
        }
        let key = movie.map(|i| (i, epoch));
        if self.movie.as_ref().map(|(i, e, _)| (*i, *e)) != key {
            if let Some((_, _, mut slot)) = self.movie.take() {
                slot.retire(&mut self.retired);
            }
            self.movie = key.map(|(i, e)| {
                let c = &self.plan.cues[i];
                (i, e, Slot::new(c.path.clone(), true, c.repeat))
            });
        }
        if let Some(s) = self.base.as_mut() {
            s.poll(canvas, 0.0, &mut self.stats, &mut self.retired);
        }
        if let Some((_, s)) = self.still.as_mut() {
            s.poll(canvas, 0.0, &mut self.stats, &mut self.retired);
        }
        let mut shown = false;
        // Reset all renderer state left by the previous egui frame.
        canvas.set_viewport(None::<Rect>);
        canvas.set_clip_rect(None::<Rect>);
        canvas.set_scale(1.0, 1.0).map_err(|e| e.to_string())?;
        canvas.set_blend_mode(BlendMode::Blend);
        if let Some((i, _, s)) = self.movie.as_mut() {
            let c = &self.plan.cues[*i];
            let target = ((seconds - c.seconds) * c.rate).max(0.0);
            s.poll(canvas, target, &mut self.stats, &mut self.retired);
            if s.drawable(target) {
                match s.draw(canvas, w, h) {
                    Ok(v) => {
                        shown = v;
                        if !s.finished {
                            self.stats.max_display_lag = self
                                .stats
                                .max_display_lag
                                .max((target - s.pts.unwrap_or(target)).max(0.0));
                        }
                    }
                    Err(e) => s.fail(&e, &mut self.stats, &mut self.retired),
                }
            } else if !s.failed {
                self.stats.late_frames += 1;
            }
        }
        if !shown {
            if let Some((_, s)) = self.still.as_mut() {
                if s.drawable(0.0) {
                    match s.draw(canvas, w, h) {
                        Ok(v) => shown = v,
                        Err(e) => s.fail(&e, &mut self.stats, &mut self.retired),
                    }
                }
            }
        }
        if !shown {
            if let Some(s) = self.base.as_mut() {
                if s.drawable(0.0) {
                    match s.draw(canvas, w, h) {
                        Ok(v) => shown = v,
                        Err(e) => s.fail(&e, &mut self.stats, &mut self.retired),
                    }
                }
            }
        }
        if shown {
            canvas.set_blend_mode(BlendMode::Blend);
            canvas.set_draw_color(Color::RGBA(
                0,
                0,
                0,
                ((1.0 - self.brightness) * 255.0).round() as u8,
            ));
            canvas
                .fill_rect(FRect::new(0.0, 0.0, w as f32, h as f32))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    pub fn report(&self) -> String {
        format!(
            "uploads={}\ndiscarded={}\nfailures={}\nvideo_wait_frames={}\nmax_display_lag_ms={:.3}\n",
            self.stats.uploaded,
            self.stats.discarded,
            self.stats.failures,
            self.stats.late_frames,
            self.stats.max_display_lag * 1000.0
        )
    }
}
impl Drop for Background {
    fn drop(&mut self) {
        // First cancel every producer and disconnect all queues. Only then wait.
        // Background is dropped at a session boundary, not on a video cue.
        self.retire_slots();
        for handle in self.retired.drain(..) {
            if handle.join().is_err() {
                eprintln!(
                    "{}",
                    terminal::stderr().paint(TermStyle::Error, "Background supervisor panicked")
                );
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_preserves_ratio() {
        let (x, y, w, h) = fit(1200., 760., 640., 480.);
        assert!((x - 93.3333).abs() < 0.01 && y.abs() < 0.01 && (w / h - 4. / 3.).abs() < 0.001);
        let (x, y, w, h) = fit(1200., 760., 1920., 1080.);
        assert!(x.abs() < 0.01);
        assert!((y - 42.5).abs() < 0.01);
        assert!((w / h - 16. / 9.).abs() < 0.001);
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::*;
    #[test]
    fn disabling_background_does_not_join_live_retired_worker() {
        let mut bg = Background::new(Plan::default(), 0.0, false);
        let (tx, rx) = std::sync::mpsc::channel();
        let (done_tx, done) = std::sync::mpsc::channel();
        bg.retired.push(std::thread::spawn(move || {
            let _ = done_tx.send(rx.recv_timeout(Duration::from_secs(2)).is_ok());
        }));
        bg.disable();
        assert_eq!(bg.brightness, 0.0);
        assert_eq!(bg.retired.len(), 1);
        assert!(bg.base.is_none() && bg.still.is_none() && bg.movie.is_none());
        tx.send(()).unwrap();
        drop(bg);
        assert!(done.recv().unwrap());
    }
}
