//! Headless release check. Use normal decoder discovery, including any explicit
//! user override. The expected path is an assertion, never a configuration.
use quatrill_media::{Source, ffmpeg, video::Decoder};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    sync::{atomic::AtomicBool, mpsc::TryRecvError},
    thread,
    time::{Duration, Instant},
};

const MANIFEST: &str = include_str!("../../../../tests/fixtures/media/SHA256SUMS");

fn video(path: &Path) -> Result<(), String> {
    let decoder = Decoder::start(path.to_owned(), true, false);
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut count = 0;
    while Instant::now() < deadline {
        match decoder.try_recv() {
            Ok(frame) => {
                let image = frame?.image;
                if image.size != [64, 64] || image.rgba.len() != 64 * 64 * 4 {
                    return Err("unexpected video dimensions".into());
                }
                count += 1;
            }
            Err(TryRecvError::Empty) => thread::sleep(Duration::from_millis(5)),
            Err(TryRecvError::Disconnected) if count >= 2 => return Ok(()),
            Err(TryRecvError::Disconnected) => return Err("expected multiple frames".into()),
        }
    }
    Err("video decode timed out".into())
}

fn check(path: &Path, name: &str) -> Result<(), String> {
    if name.starts_with("audio.") {
        let Source::Pcm(samples) = Source::decode(path)? else {
            return Err("missing PCM".into());
        };
        if samples.len() < 8000 || !samples.iter().flatten().any(|v| v.abs() > 0.01) {
            return Err("short or silent PCM".into());
        }
        if name == "audio.wav" {
            let preview = Source::decode_preview(path, 0.05, 0.10)?;
            if !preview.duration().is_some_and(|s| (s - 0.10).abs() < 0.002) {
                return Err("wrong preview duration".into());
            }
        }
    } else if name.starts_with("image.") {
        let image = crate::ui::preview::image_cancellable(path, &AtomicBool::new(false))?;
        if image.size != [64, 64] || image.rgba.len() != 64 * 64 * 4 {
            return Err("unexpected artwork dimensions".into());
        }
    } else if name.starts_with("video") {
        video(path)?;
    } else {
        return Err("unknown fixture".into());
    }
    Ok(())
}

pub(super) fn run(root: &Path, expected: Option<&Path>) -> Result<(), String> {
    let command = ffmpeg::command()?;
    let program = Path::new(command.get_program());
    println!("FFmpeg: {}", program.display());
    if let Some(expected) = expected {
        let resolve = |p: &Path| {
            p.canonicalize()
                .map_err(|e| format!("{}: {e}", p.display()))
        };
        if !program.is_absolute() || resolve(program)? != resolve(expected)? {
            return Err(format!("expected private FFmpeg at {}", expected.display()));
        }
    }
    ffmpeg::probe()?;
    let mut count = 0;
    for line in MANIFEST.lines() {
        let (digest, name) = line.split_once("  ").ok_or("invalid media manifest")?;
        let path = root.join(name);
        let data = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if format!("{:x}", Sha256::digest(data)) != digest {
            return Err(format!("fixture checksum mismatch: {name}"));
        }
        check(&path, name).map_err(|e| format!("{name}: {e}"))?;
        count += 1;
        println!("PASS: {name}");
    }
    if count != 20 {
        return Err(format!("expected 20 fixtures, found {count}"));
    }
    println!("PASS: Quatrill media-check ({count} files)");
    Ok(())
}
