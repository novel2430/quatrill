use std::{io::Read, path::Path, process::{Command, Stdio}};

pub const PCM_RATE: u32 = 48_000;
const MAX_BYTES: usize = 256 * 1024 * 1024;

#[derive(Clone)]
pub enum Source {
    Pcm(std::sync::Arc<Vec<[f32; 2]>>),
    Metronome,
}
impl Source {
    /// Temporary FFmpeg process adapter. Decoding is completed before opening CPAL.
    /// The bound protects against unexpectedly long or malformed media.
    pub fn decode(path: &Path) -> Result<Self, String> {
        let path = path.canonicalize().map_err(|e| format!("music path: {e}"))?;
        if !path.is_file() { return Err("music path must be a file".into()); }
        let mut child = Command::new("ffmpeg")
            .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-i"])
            .arg(path)
            .args(["-map", "0:a:0", "-vn", "-sn", "-dn", "-ac", "2", "-ar", "48000", "-f", "f32le", "pipe:1"])
            .stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn()
            .map_err(|e| format!("start ffmpeg (install ffmpeg): {e}"))?;
        let mut pcm = Vec::new();
        let read_result = (|| -> Result<(), String> {
            let mut reader = child.stdout.take().ok_or("missing ffmpeg stdout")?;
            let mut block = [0u8; 8192];
            let mut used = 0;
            loop {
                let n = reader.read(&mut block[used..]).map_err(|e| e.to_string())?;
                if n == 0 { if used != 0 { return Err("partial PCM frame".into()); } break; }
                let total = used + n;
                let whole = total / 8 * 8;
                if pcm.len() * 8 + whole > MAX_BYTES { return Err("decoded PCM exceeds 256 MiB limit".into()); }
                for b in block[..whole].chunks_exact(8) {
                    let l = f32::from_le_bytes(b[..4].try_into().unwrap());
                    let r = f32::from_le_bytes(b[4..].try_into().unwrap());
                    if !l.is_finite() || !r.is_finite() { return Err("non-finite decoded PCM".into()); }
                    pcm.push([l, r]);
                }
                block.copy_within(whole..total, 0);
                used = total - whole;
            }
            Ok(())
        })();
        if read_result.is_err() { let _ = child.kill(); }
        let status = child.wait().map_err(|e| e.to_string())?;
        read_result?;
        if !status.success() || pcm.is_empty() { return Err(format!("ffmpeg decode failed or empty audio: {status}")); }
        Ok(Self::Pcm(pcm.into()))
    }
    pub fn duration(&self) -> Option<f64> {
        match self { Self::Pcm(p) => Some(p.len() as f64 / PCM_RATE as f64), Self::Metronome => None }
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
            Self::Metronome => {
                let t = (frame / PCM_RATE as f64).rem_euclid(0.5);
                let beat = (frame / (PCM_RATE as f64 * 0.5)).floor() as u64;
                let hz = if beat % 4 == 0 { 1250.0 } else { 850.0 };
                let s = if t < 0.045 { (0.35 * (-t * 110.0).exp() * (t * hz * std::f64::consts::TAU).sin()) as f32 } else { 0.0 };
                [s; 2]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linear_interpolation() {
        let s = Source::Pcm(vec![[0.0, 1.0], [1.0, 0.0]].into());
        assert_eq!(s.sample(0.5), [0.5, 0.5]);
        assert_eq!(s.sample(2.0), [0.0, 0.0]);
    }
    #[test]
    #[ignore = "requires installed FFmpeg"]
    fn ffmpeg_fixture() {
        let p = std::env::temp_dir().join(format!("quatrill-r02-{}.wav", std::process::id()));
        let status = Command::new("ffmpeg").args(["-nostdin","-v","error","-y","-f","lavfi","-i","sine=frequency=440:sample_rate=44100:duration=0.25"]).arg(&p).status().unwrap();
        assert!(status.success());
        let decoded = Source::decode(&p);
        let _ = std::fs::remove_file(&p);
        let s = decoded.unwrap();
        assert!((s.duration().unwrap()-0.25).abs() < 0.002);
        assert!(s.sample(50.0).iter().any(|x| x.abs() > 0.001));
    }
}
