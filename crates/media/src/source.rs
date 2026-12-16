use std::{
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::atomic::AtomicBool,
    time::Duration,
};

pub const PCM_RATE: u32 = 48_000;
const MAX_BYTES: usize = 256 * 1024 * 1024;

#[derive(Clone)]
pub enum Source {
    Pcm(std::sync::Arc<Vec<[f32; 2]>>),
    LoopingPcm(std::sync::Arc<Vec<[f32; 2]>>),
    Metronome,
}
impl Source {
    /// Temporary FFmpeg process adapter. Decoding is completed before opening CPAL.
    /// The bound protects against unexpectedly long or malformed media.
    pub fn decode(path: &Path) -> Result<Self, String> {
        Self::decode_segment(path, None, &AtomicBool::new(false))
    }
    /// Decode only the requested preview, keeping memory and playback bounded.
    pub fn decode_preview(path: &Path, start: f64, length: f64) -> Result<Self, String> {
        Self::decode_preview_cancellable(path, start, length, &AtomicBool::new(false))
    }
    pub fn decode_preview_cancellable(
        path: &Path,
        start: f64,
        length: f64,
        stop: &AtomicBool,
    ) -> Result<Self, String> {
        if !start.is_finite()
            || start < 0.0
            || !length.is_finite()
            || length <= 0.0
            || length > 30.0
        {
            return Err("invalid preview range".into());
        }
        Self::decode_segment(path, Some((start, length)), stop)
    }
    fn decode_segment(
        path: &Path,
        segment: Option<(f64, f64)>,
        stop: &AtomicBool,
    ) -> Result<Self, String> {
        crate::process::check_cancel(stop)?;
        let path = path
            .canonicalize()
            .map_err(|e| format!("music path: {e}"))?;
        if !path.is_file() {
            return Err("music path must be a file".into());
        }
        let mut cmd = Command::new("ffmpeg");
        cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error"]);
        if let Some((start, _)) = segment {
            cmd.arg("-ss").arg(start.to_string());
        }
        cmd.arg("-i").arg(path);
        if let Some((_, length)) = segment {
            cmd.arg("-t").arg(length.to_string());
        }
        cmd.args([
            "-map", "0:a:0", "-vn", "-sn", "-dn", "-ac", "2", "-ar", "48000", "-f", "f32le",
            "pipe:1",
        ])
        .stderr(Stdio::inherit());
        let timeout = Duration::from_secs(if segment.is_some() { 15 } else { 120 });
        let mut pcm = crate::process::read_process(&mut cmd, stop, timeout, |mut reader| {
            let mut pcm = Vec::new();
            let mut block = [0u8; 8192];
            let mut used = 0;
            loop {
                let n = reader.read(&mut block[used..]).map_err(|e| e.to_string())?;
                if n == 0 {
                    if used != 0 {
                        return Err("partial PCM frame".into());
                    }
                    break;
                }
                let total = used + n;
                let whole = total / 8 * 8;
                if pcm.len() * 8 + whole > MAX_BYTES {
                    return Err("decoded PCM exceeds 256 MiB limit".into());
                }
                for b in block[..whole].as_chunks::<8>().0 {
                    let l = f32::from_le_bytes(b[..4].try_into().unwrap());
                    let r = f32::from_le_bytes(b[4..].try_into().unwrap());
                    if !l.is_finite() || !r.is_finite() {
                        return Err("non-finite decoded PCM".into());
                    }
                    pcm.push([l, r]);
                }
                block.copy_within(whole..total, 0);
                used = total - whole;
            }
            if pcm.is_empty() {
                return Err("ffmpeg decode returned empty audio".into());
            }
            Ok(pcm)
        })?;
        // Preview buffers stay in the byte-budgeted cache; trim geometric Vec growth.
        if segment.is_some() {
            pcm.shrink_to_fit();
        }
        Ok(Self::Pcm(pcm.into()))
    }
    /// Preview-only transport: repeat the already decoded PCM without restarting CPAL.
    pub fn looped(self) -> Self {
        match self {
            Self::Pcm(p) if !p.is_empty() => Self::LoopingPcm(p),
            other => other,
        }
    }
    pub fn duration(&self) -> Option<f64> {
        match self {
            Self::Pcm(p) => Some(p.len() as f64 / PCM_RATE as f64),
            Self::LoopingPcm(_) | Self::Metronome => None,
        }
    }
    pub(crate) fn sample(&self, frame: f64) -> [f32; 2] {
        match self {
            Self::Pcm(p) => {
                let i = frame.floor() as usize;
                let a = p.get(i).copied().unwrap_or([0.0; 2]);
                let b = p.get(i.saturating_add(1)).copied().unwrap_or([0.0; 2]);
                let t = (frame - i as f64) as f32;
                [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
            }
            Self::LoopingPcm(p) => {
                if p.is_empty() {
                    return [0.0; 2];
                }
                let frame = frame.rem_euclid(p.len() as f64);
                let i = frame.floor() as usize;
                let a = p[i];
                let b = p[(i + 1) % p.len()];
                let t = (frame - i as f64) as f32;
                [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
            }
            Self::Metronome => {
                let t = (frame / PCM_RATE as f64).rem_euclid(0.5);
                let beat = (frame / (PCM_RATE as f64 * 0.5)).floor() as u64;
                let hz = if beat.is_multiple_of(4) {
                    1250.0
                } else {
                    850.0
                };
                let s = if t < 0.045 {
                    (0.35 * (-t * 110.0).exp() * (t * hz * std::f64::consts::TAU).sin()) as f32
                } else {
                    0.0
                };
                [s; 2]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_wraps_without_silence() {
        let s = Source::Pcm(vec![[0.0, 1.0], [1.0, 0.0]].into()).looped();
        assert_eq!(s.duration(), None);
        assert_eq!(s.sample(2.0), [0.0, 1.0]);
        assert_eq!(s.sample(3.5), [0.5, 0.5]);
    }
    #[test]
    fn linear_interpolation() {
        let s = Source::Pcm(vec![[0.0, 1.0], [1.0, 0.0]].into());
        assert_eq!(s.sample(0.5), [0.5, 0.5]);
        assert_eq!(s.sample(2.0), [0.0, 0.0]);
    }
    #[test]
    fn missing_music_and_invalid_preview_fail_before_decode() {
        let fixture = crate::test_temp_dir::TempDir::new("missing-audio-r4");
        let missing = fixture.path().join("missing.wav");
        assert!(
            Source::decode(&missing)
                .err()
                .unwrap()
                .contains("music path")
        );
        assert!(
            Source::decode(fixture.path())
                .err()
                .unwrap()
                .contains("must be a file")
        );
        for (start, length) in [(-1.0, 1.0), (f64::NAN, 1.0), (0.0, 0.0), (0.0, 31.0)] {
            assert!(
                Source::decode_preview(&missing, start, length)
                    .err()
                    .unwrap()
                    .contains("invalid preview range")
            );
        }
    }
    #[test]
    #[ignore = "requires installed FFmpeg"]
    fn ffmpeg_fixture() {
        let fixture = crate::test_temp_dir::TempDir::new("ffmpeg-audio");
        let p = fixture.path().join("source.wav");
        let status = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:sample_rate=44100:duration=0.25",
            ])
            .arg(&p)
            .status()
            .unwrap();
        assert!(status.success());
        let decoded = Source::decode(&p);
        let preview = Source::decode_preview(&p, 0.05, 0.10).unwrap();
        assert!((preview.duration().unwrap() - 0.10).abs() < 0.002);
        let s = decoded.unwrap();
        assert!((s.duration().unwrap() - 0.25).abs() < 0.002);
        assert!(s.sample(50.0).iter().any(|x| x.abs() > 0.001));
    }
}
