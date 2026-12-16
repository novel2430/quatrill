use crate::{Command, Source, mixer::Mixer, source::PCM_RATE};
use cpal::{
    SampleFormat, Stream, StreamConfig, StreamInstant,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use crossbeam_queue::ArrayQueue;
use std::{
    collections::VecDeque,
    fs::File,
    io::{BufWriter, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Copy, Debug)]
struct Block {
    callback_ns: u64,
    playback_ns: u64,
    observed_ns: u64,
    frames: u32,
    source_start: f64,
    source_end: f64,
    rate: f64,
    playing: bool,
    epoch: u64,
    stolen: u64,
    clipped: u64,
}
#[derive(Clone, Copy)]
struct Hit {
    event_ns: u64,
    lane: usize,
    callback_ns: u64,
    playback_ns: u64,
    observed_ns: u64,
}
struct Shared {
    commands: ArrayQueue<Command>,
    blocks: ArrayQueue<Block>,
    hits: ArrayQueue<Hit>,
    command_drops: AtomicU64,
    block_drops: AtomicU64,
    hit_drops: AtomicU64,
    errors: AtomicU64,
    last_callback_ns: AtomicU64,
}
impl Shared {
    fn new() -> Self {
        Self {
            commands: ArrayQueue::new(256),
            blocks: ArrayQueue::new(8192),
            hits: ArrayQueue::new(4096),
            command_drops: AtomicU64::new(0),
            block_drops: AtomicU64::new(0),
            hit_drops: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            last_callback_ns: AtomicU64::new(0),
        }
    }
}
fn ns(t: StreamInstant) -> u64 {
    t.checked_duration_since(StreamInstant::ZERO)
        .unwrap_or_default()
        .as_nanos()
        .min(u64::MAX as u128) as u64
}
fn diff(a: u64, b: u64) -> i128 {
    i128::from(a) - i128::from(b)
}
fn translate(t: u64, offset: i128) -> u64 {
    (i128::from(t) + offset).clamp(0, i128::from(u64::MAX)) as u64
}
#[derive(Clone, Copy)]
struct Anchor {
    block: Block,
    sdl_playback_ns: u64,
}
struct Clock {
    offsets: VecDeque<i128>,
    anchors: VecDeque<Anchor>,
    output_rate: u32,
}
impl Clock {
    fn new(output_rate: u32) -> Self {
        Self {
            offsets: VecDeque::with_capacity(63),
            anchors: VecDeque::with_capacity(1024),
            output_rate,
        }
    }
    fn offset(&self) -> Option<i128> {
        if self.offsets.is_empty() {
            return None;
        }
        // Main thread only. Median removes isolated callback dispatch jitter; this
        // cannot remove a constant backend timestamp bias or physical output latency.
        let mut v = [0i128; 63];
        for (i, x) in self.offsets.iter().enumerate() {
            v[i] = *x;
        }
        let n = self.offsets.len();
        v[..n].sort_unstable();
        Some(v[n / 2])
    }
    fn push(&mut self, block: Block) -> (Anchor, Option<f64>, Option<f64>) {
        let raw = diff(block.observed_ns, block.callback_ns);
        let residual = self.offset().map(|o| (raw - o) as f64 / 1e6);
        if self.offsets.len() == 63 {
            self.offsets.pop_front();
        }
        self.offsets.push_back(raw);
        let mapped = translate(block.playback_ns, self.offset().unwrap_or(raw));
        let continuity = self.anchors.back().map(|prev| {
            diff(block.playback_ns, prev.block.playback_ns) as f64 / 1e6
                - prev.block.frames as f64 * 1000.0 / self.output_rate as f64
        });
        let anchor = Anchor {
            block,
            sdl_playback_ns: mapped,
        };
        if self.anchors.len() == 1024 {
            self.anchors.pop_front();
        }
        self.anchors.push_back(anchor);
        (anchor, residual, continuity)
    }
    fn at(&self, event_ns: u64) -> Option<(f64, u64)> {
        // A queue of segments is necessary when callbacks fill audio ahead of
        // the device, especially across pause, restart or rate transitions.
        let a = self
            .anchors
            .iter()
            .rev()
            .find(|a| a.sdl_playback_ns <= event_ns)?;
        let elapsed = (event_ns - a.sdl_playback_ns) as f64 / 1e9;
        let song = (a.block.source_start + elapsed * a.block.rate * PCM_RATE as f64)
            .min(a.block.source_end);
        Some((song / PCM_RATE as f64, a.block.epoch))
    }
    fn covered_at(&self, sdl_ns: u64) -> Option<(f64, u64)> {
        let a = self
            .anchors
            .iter()
            .rev()
            .find(|a| a.sdl_playback_ns <= sdl_ns)?;
        let elapsed = (sdl_ns - a.sdl_playback_ns) as f64 / 1e9;
        // Unlike the gameplay query, do not clamp a stale event to the end
        // of an old block. Gaps are rejected rather than inventing a sample.
        if !a.block.playing
            || a.block.rate <= 0.0
            || a.block.source_end <= a.block.source_start
            || elapsed >= a.block.frames as f64 / self.output_rate as f64
            || a.block.source_start + elapsed * a.block.rate * PCM_RATE as f64 >= a.block.source_end
        {
            return None;
        }
        self.at(sdl_ns)
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Snapshot {
    pub song_seconds: Option<f64>,
    pub epoch: u64,
    pub callbacks: u64,
    pub stream_errors: u64,
    pub command_drops: u64,
    pub clock_drops: u64,
    pub hit_drops: u64,
    pub voice_steals: u64,
    pub clipped_samples: u64,
    pub buffer_frames: u32,
    pub playback_lead_ms: f64,
    pub mapping_residual_ms: Option<f64>,
    pub continuity_ms: Option<f64>,
    pub last_hit_ms: Option<f64>,
}
struct Capture {
    blocks: BufWriter<File>,
    hits: BufWriter<File>,
}
impl Capture {
    fn new(dir: &Path) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let mut blocks =
            BufWriter::new(File::create(dir.join("audio_clock.csv")).map_err(|e| e.to_string())?);
        let mut hits =
            BufWriter::new(File::create(dir.join("audio_hits.csv")).map_err(|e| e.to_string())?);
        writeln!(blocks,"callback_ns,playback_ns,sdl_observed_ns,sdl_playback_ns,frames,source_start,source_end,rate,playing,epoch,mapping_residual_ms,continuity_ms,voice_steals,clipped_samples").map_err(|e|e.to_string())?;
        writeln!(hits,"event_ns,lane,callback_ns,playback_ns,sdl_observed_ns,estimated_onset_ns,estimated_event_to_buffer_ms,estimated_input_song_seconds,input_epoch").map_err(|e|e.to_string())?;
        Ok(Self { blocks, hits })
    }
}
fn opt(v: Option<f64>) -> String {
    v.map(|x| format!("{x:.6}")).unwrap_or_default()
}

/// Explicit sizes are tried first; only move to larger standard sizes on failure.
/// None deliberately requests backend default (e.g. the R02 benchmark).
fn buffer_candidates(requested: Option<u32>) -> Vec<Option<u32>> {
    let Some(n) = requested else {
        return vec![None];
    };
    let mut out = vec![Some(n)];
    out.extend([128, 256, 512].into_iter().filter(|&v| v > n).map(Some));
    out.push(None);
    out
}

// A healthy CPAL stream keeps delivering buffers even when the mixer is paused,
// seeking, or silent. Do not use song position as a liveness signal.
const CALLBACK_TIMEOUT_NS: u64 = 5_000_000_000;
fn stream_health(
    errors: u64,
    started_ns: u64,
    last_callback_ns: u64,
    now_ns: u64,
) -> Result<(), String> {
    if errors > 0 {
        return Err(format!("Audio stream error ({errors} reported by CPAL)."));
    }
    if now_ns.saturating_sub(started_ns.max(last_callback_ns)) >= CALLBACK_TIMEOUT_NS {
        return Err("Audio output stopped responding (no callback for 5 seconds).".into());
    }
    Ok(())
}

pub struct Audio {
    stream: Option<Stream>,
    shared: Arc<Shared>,
    clock: Clock,
    capture: Option<Capture>,
    snapshot: Snapshot,
    started_ns: u64,
    pub description: String,
    pub duration: Option<f64>,
}
impl Audio {
    pub fn open(
        source: Source,
        buffer: Option<u32>,
        rate: f64,
        ticks_ns: fn() -> u64,
        capture: Option<&Path>,
    ) -> Result<Self, String> {
        Self::open_range(source, buffer, rate, ticks_ns, capture, 0.0, None)
    }
    /// Chart playback keeps the source timeline through silent pre/post-roll.
    pub fn open_range(
        source: Source,
        buffer: Option<u32>,
        rate: f64,
        ticks_ns: fn() -> u64,
        capture: Option<&Path>,
        start: f64,
        end: Option<f64>,
    ) -> Result<Self, String> {
        let duration = source.duration();
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or("CPAL: no default output device")?;
        let supported = device.default_output_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let base: StreamConfig = supported.config();
        let sample_rate = base.sample_rate;
        let channels = base.channels as usize;
        if sample_rate < 8000 || channels == 0 {
            return Err("unsupported device configuration".into());
        }
        let mut failures = Vec::new();
        for candidate in buffer_candidates(buffer) {
            let mut config = supported.config();
            config.buffer_size = candidate
                .map(cpal::BufferSize::Fixed)
                .unwrap_or(cpal::BufferSize::Default);
            let description = format!(
                "host={:?} device={} rate={} channels={} format={:?} requested_buffer={:?} selected_buffer={:?}",
                host.id(),
                device,
                sample_rate,
                channels,
                format,
                buffer,
                config.buffer_size
            );
            let shared = Arc::new(Shared::new());
            // Source PCM is immutable and shared across failed attempts, never copied.
            let mixer = Mixer::with_range(source.clone(), sample_rate, rate, start, end);
            let attempt = match format {
                SampleFormat::F32 => build(&device, config, mixer, shared.clone(), ticks_ns, |x| x),
                SampleFormat::F64 => build(&device, config, mixer, shared.clone(), ticks_ns, |x| {
                    x as f64
                }),
                SampleFormat::I16 => build(&device, config, mixer, shared.clone(), ticks_ns, |x| {
                    (x * 32767.0).round() as i16
                }),
                SampleFormat::U16 => build(&device, config, mixer, shared.clone(), ticks_ns, |x| {
                    ((x as f64 + 1.0) * 32767.5).round() as u16
                }),
                SampleFormat::I32 => build(&device, config, mixer, shared.clone(), ticks_ns, |x| {
                    (x as f64 * 2147483647.0).round() as i32
                }),
                SampleFormat::U32 => build(&device, config, mixer, shared.clone(), ticks_ns, |x| {
                    ((x as f64 + 1.0) * 2147483647.5).round() as u32
                }),
                _ => return Err(format!("unsupported CPAL default sample format {format:?}")),
            }
            .and_then(|stream| {
                stream.play().map_err(|e| e.to_string())?;
                Ok(stream)
            });
            match attempt {
                Ok(stream) => {
                    // Do not truncate capture files for failed candidates.
                    let capture = capture.map(Capture::new).transpose()?;
                    return Ok(Self {
                        stream: Some(stream),
                        shared,
                        clock: Clock::new(sample_rate),
                        capture,
                        snapshot: Snapshot::default(),
                        started_ns: ticks_ns(),
                        description,
                        duration,
                    });
                }
                Err(e) => {
                    eprintln!("CPAL buffer {candidate:?} failed: {e}");
                    failures.push(format!("{candidate:?}: {e}"));
                }
            }
        }
        Err(format!(
            "no CPAL buffer configuration started: {}",
            failures.join("; ")
        ))
    }

    /// Independent of queue draining and song transport. Call on the main thread
    /// before advancing a live game, never from the real-time callback.
    pub fn check_health(&self, now_ns: u64) -> Result<(), String> {
        stream_health(
            self.shared.errors.load(Ordering::Relaxed),
            self.started_ns,
            self.shared.last_callback_ns.load(Ordering::Relaxed),
            now_ns,
        )
    }
    pub fn send(&self, command: Command) {
        let _ = self.try_send(command);
    }
    /// Allows replay transport to avoid entering a pending state if the queue is full.
    pub fn try_send(&self, command: Command) -> bool {
        if self.shared.commands.push(command).is_err() {
            self.shared.command_drops.fetch_add(1, Ordering::Relaxed);
            false
        } else {
            true
        }
    }
    pub fn song_at(&self, sdl_ns: u64) -> Option<(f64, u64)> {
        self.clock.at(sdl_ns)
    }
    pub fn position_at(&self, sdl_ns: u64) -> Option<(f64, u64, bool)> {
        let (song, epoch) = self.clock.at(sdl_ns)?;
        let a = self
            .clock
            .anchors
            .iter()
            .rev()
            .find(|a| a.sdl_playback_ns <= sdl_ns)?;
        Some((
            song,
            epoch,
            a.block.playing && (a.block.source_end > a.block.source_start),
        ))
    }
    /// Calibration only: reject timestamps outside a covered playback block.
    pub fn covered_position_at(&self, sdl_ns: u64) -> Option<(f64, u64)> {
        self.clock.covered_at(sdl_ns)
    }
    pub fn poll(&mut self, now_ns: u64) -> Result<Snapshot, String> {
        while let Some(b) = self.shared.blocks.pop() {
            let (a, residual, continuity) = self.clock.push(b);
            self.snapshot.callbacks += 1;
            self.snapshot.buffer_frames = b.frames;
            self.snapshot.playback_lead_ms = diff(b.playback_ns, b.callback_ns) as f64 / 1e6;
            self.snapshot.mapping_residual_ms = residual;
            self.snapshot.continuity_ms = continuity;
            self.snapshot.voice_steals = b.stolen;
            self.snapshot.clipped_samples = b.clipped;
            if let Some(c) = &mut self.capture {
                writeln!(
                    c.blocks,
                    "{},{},{},{},{},{:.6},{:.6},{:.6},{},{},{},{},{},{}",
                    b.callback_ns,
                    b.playback_ns,
                    b.observed_ns,
                    a.sdl_playback_ns,
                    b.frames,
                    b.source_start,
                    b.source_end,
                    b.rate,
                    u8::from(b.playing),
                    b.epoch,
                    opt(residual),
                    opt(continuity),
                    b.stolen,
                    b.clipped
                )
                .map_err(|e| e.to_string())?;
            }
        }
        while let Some(h) = self.shared.hits.pop() {
            let onset = translate(
                h.playback_ns,
                self.clock
                    .offset()
                    .unwrap_or(diff(h.observed_ns, h.callback_ns)),
            );
            let latency = diff(onset, h.event_ns) as f64 / 1e6;
            self.snapshot.last_hit_ms = Some(latency);
            let input_time = self.clock.at(h.event_ns);
            if let Some(c) = &mut self.capture {
                writeln!(
                    c.hits,
                    "{},{},{},{},{},{},{:.6},{},{}",
                    h.event_ns,
                    h.lane,
                    h.callback_ns,
                    h.playback_ns,
                    h.observed_ns,
                    onset,
                    latency,
                    opt(input_time.map(|v| v.0)),
                    input_time.map(|v| v.1.to_string()).unwrap_or_default()
                )
                .map_err(|e| e.to_string())?;
            }
        }
        let time = self.song_at(now_ns);
        self.snapshot.song_seconds = time.map(|t| t.0);
        if let Some((_, epoch)) = time {
            self.snapshot.epoch = epoch;
        }
        self.snapshot.command_drops = self.shared.command_drops.load(Ordering::Relaxed);
        self.snapshot.clock_drops = self.shared.block_drops.load(Ordering::Relaxed);
        self.snapshot.hit_drops = self.shared.hit_drops.load(Ordering::Relaxed);
        self.snapshot.stream_errors = self.shared.errors.load(Ordering::Relaxed);
        Ok(self.snapshot)
    }
    pub fn finish(mut self, now_ns: u64, dir: Option<&Path>) -> Result<(), String> {
        drop(self.stream.take());
        let s = self.poll(now_ns)?;
        if let Some(c) = &mut self.capture {
            c.blocks.flush().map_err(|e| e.to_string())?;
            c.hits.flush().map_err(|e| e.to_string())?;
        }
        if let Some(dir) = dir {
            std::fs::write(dir.join("audio_environment.txt"),format!("{}\ncallbacks={}\nstream_errors={}\ncommand_drops={}\nclock_drops={}\nhit_drops={}\nvoice_steals={}\nclipped_samples={}\n",self.description,s.callbacks,s.stream_errors,s.command_drops,s.clock_drops,s.hit_drops,s.voice_steals,s.clipped_samples)).map_err(|e|e.to_string())?;
        }
        println!("Audio final: {s:?}");
        Ok(())
    }
}
fn build<T: cpal::SizedSample + 'static>(
    device: &cpal::Device,
    config: StreamConfig,
    mut mixer: Mixer,
    shared: Arc<Shared>,
    ticks_ns: fn() -> u64,
    convert: fn(f32) -> T,
) -> Result<Stream, String> {
    let channels = config.channels as usize;
    let errors = shared.clone();
    device
        .build_output_stream(
            config,
            move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
                let observed_ns = ticks_ns();
                let stamp = info.timestamp();
                let callback_ns = ns(stamp.callback);
                let playback_ns = ns(stamp.playback);
                // Bounded queue, preallocated voices; no disk I/O, logging, locks or allocation here.
                for _ in 0..256 {
                    let Some(cmd) = shared.commands.pop() else {
                        break;
                    };
                    if let Command::Hit { event_ns, lane }
                    | Command::FeedbackHit { event_ns, lane, .. } = cmd
                    {
                        if shared
                            .hits
                            .push(Hit {
                                event_ns,
                                lane,
                                callback_ns,
                                playback_ns,
                                observed_ns,
                            })
                            .is_err()
                        {
                            shared.hit_drops.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    mixer.command(cmd);
                }
                let source_start = mixer.cursor;
                let rate = mixer.rate;
                let playing = mixer.playing;
                let epoch = mixer.epoch;
                for frame in data.chunks_mut(channels) {
                    let s = mixer.frame();
                    if channels == 1 {
                        frame[0] = convert((s[0] + s[1]) * 0.5);
                    } else {
                        for (i, x) in frame.iter_mut().enumerate() {
                            *x = convert(if i < 2 { s[i] } else { 0.0 });
                        }
                    }
                }
                let block = Block {
                    callback_ns,
                    playback_ns,
                    observed_ns,
                    frames: (data.len() / channels) as u32,
                    source_start,
                    source_end: mixer.cursor,
                    rate,
                    playing,
                    epoch,
                    stolen: mixer.stolen,
                    clipped: mixer.clipped,
                };
                if shared.blocks.push(block).is_err() {
                    shared.block_drops.fetch_add(1, Ordering::Relaxed);
                }
                // Publish liveness even if the bounded clock queue was full. Use the
                // existing callback timestamp; no extra clock read or allocation.
                shared
                    .last_callback_ns
                    .store(observed_ns, Ordering::Relaxed);
            },
            move |_err| {
                errors.errors.fetch_add(1, Ordering::Relaxed);
            },
            Some(Duration::from_secs(5)),
        )
        .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn block(t: u64, start: f64, end: f64, epoch: u64) -> Block {
        Block {
            callback_ns: t,
            playback_ns: t + 10_000_000,
            observed_ns: t + 1_000_000_000,
            frames: 480,
            source_start: start,
            source_end: end,
            rate: 1.0,
            playing: true,
            epoch,
            stolen: 0,
            clipped: 0,
        }
    }
    #[test]
    fn stream_health_startup_timeout_and_error_priority() {
        let start = 10_000_000_000;
        assert!(stream_health(0, start, 0, start).is_ok());
        assert!(stream_health(0, start, 0, start + CALLBACK_TIMEOUT_NS - 1).is_ok());
        assert!(
            stream_health(0, start, 0, start + CALLBACK_TIMEOUT_NS)
                .unwrap_err()
                .contains("no callback")
        );
        assert!(
            stream_health(1, start, start, start)
                .unwrap_err()
                .contains("CPAL")
        );
        assert!(
            stream_health(2, start, 0, start + CALLBACK_TIMEOUT_NS)
                .unwrap_err()
                .contains("CPAL")
        );
    }
    #[test]
    fn stream_health_follows_callbacks_not_song_position() {
        let start = 10_000_000_000;
        // Long pause or silence: a fresh callback is sufficient; no song
        // position, epoch or playing flag is needed.
        for second in 1..=60 {
            let now = start + second * 1_000_000_000;
            assert!(stream_health(0, start, now - 1_000_000, now).is_ok());
        }
        let last = start + 60_000_000_000;
        assert!(stream_health(0, start, last, last + CALLBACK_TIMEOUT_NS - 1).is_ok());
        assert!(stream_health(0, start, last, last + CALLBACK_TIMEOUT_NS).is_err());
        assert!(stream_health(0, start, last, last - 1).is_ok()); // concurrent newer timestamp
    }
    #[test]
    fn fallback_order() {
        assert_eq!(
            buffer_candidates(Some(128)),
            vec![Some(128), Some(256), Some(512), None]
        );
        assert_eq!(
            buffer_candidates(Some(256)),
            vec![Some(256), Some(512), None]
        );
        assert_eq!(buffer_candidates(Some(1024)), vec![Some(1024), None]);
        assert_eq!(buffer_candidates(None), vec![None]);
    }
    #[test]
    fn calibration_requires_covered_playing_block() {
        let mut c = Clock::new(48_000);
        c.push(block(100_000_000, 0.0, 480.0, 0));
        assert!(c.covered_at(1_109_999_999).is_none());
        assert!((c.covered_at(1_115_000_000).unwrap().0 - 0.005).abs() < 1e-9);
        assert!(c.covered_at(1_120_000_000).is_none());
        assert!(c.at(1_121_000_000).is_some()); // gameplay behavior unchanged
        c.push(block(112_000_000, 480.0, 960.0, 0));
        assert!(c.covered_at(1_121_000_000).is_none());
        assert!((c.covered_at(1_127_000_000).unwrap().0 - 0.015).abs() < 1e-9);
        let mut paused = block(122_000_000, 960.0, 960.0, 0);
        paused.playing = false;
        c.push(paused);
        assert!(c.covered_at(1_133_000_000).is_none());
    }
    #[test]
    fn clock_segments() {
        let mut c = Clock::new(48_000);
        c.push(block(100_000_000, 0.0, 480.0, 0));
        c.push(block(110_000_000, 480.0, 960.0, 0));
        assert!(c.at(1_109_999_999).is_none());
        assert!((c.at(1_115_000_000).unwrap().0 - 0.005).abs() < 1e-9);
        c.push(block(120_000_000, 960.0, 960.0, 0));
        assert!((c.at(1_135_000_000).unwrap().0 - 0.020).abs() < 1e-9);
        c.push(block(130_000_000, 0.0, 480.0, 1));
        assert_eq!(c.at(1_139_000_000).unwrap().1, 0);
        assert_eq!(c.at(1_140_000_000).unwrap().1, 1);
    }
    #[test]
    fn seek_epoch_and_rate_follow_audible_segments() {
        let mut c = Clock::new(48_000);
        c.push(block(100_000_000, 0.0, 480.0, 0));
        let mut seek = block(110_000_000, 24_000.0, 24_000.0, 1);
        seek.playing = false;
        c.push(seek);
        assert_eq!(c.at(1_119_000_000).unwrap().1, 0);
        assert_eq!(c.at(1_125_000_000), Some((0.5, 1)));
        let mut resumed = block(120_000_000, 24_000.0, 24_720.0, 1);
        resumed.rate = 1.5;
        c.push(resumed);
        assert!((c.at(1_135_000_000).unwrap().0 - 0.5075).abs() < 1e-9);
        c.push(block(130_000_000, 4800.0, 4800.0, 2));
        assert_eq!(c.at(1_145_000_000), Some((0.1, 2)));
    }
    #[test]
    fn clock_rejects_single_outlier() {
        let mut c = Clock::new(48_000);
        for i in 0..5 {
            c.push(block(100_000_000 + i * 10_000_000, 0.0, 480.0, 0));
        }
        let mut b = block(150_000_000, 0.0, 480.0, 0);
        b.observed_ns += 50_000_000;
        let (a, r, _) = c.push(b);
        assert_eq!(a.sdl_playback_ns, 1_160_000_000);
        assert_eq!(r, Some(50.0));
    }
}
