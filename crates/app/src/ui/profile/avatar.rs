//! Read-only local avatar loading, using the shared cancellable media scope.
//! Omission keeps the legacy imported PAM; an empty path selects the wordmark.
use super::{FontId, Rect, Sense, Theme, Ui, Vec2, egui, header, pos2};
use crate::ui::{
    media_job::{Job, Reaper},
    model,
    preview::{self, Artwork},
};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Duration,
};

const MAX_BYTES: u64 = quatrill_media::frame::Limits::ARTWORK.max_bytes() as u64;
#[derive(Debug, PartialEq, Eq)]
enum Source {
    Configured(PathBuf),
    Legacy(PathBuf),
}

fn source(
    configured: Option<&Path>,
    config_dir: impl FnOnce() -> Result<PathBuf, String>,
    legacy: impl FnOnce() -> Result<PathBuf, String>,
) -> Result<Option<Source>, String> {
    Ok(match configured {
        Some(p) if p.as_os_str().is_empty() => None,
        Some(p) if p.is_absolute() => Some(Source::Configured(p.to_owned())),
        Some(p) => Some(Source::Configured(config_dir()?.join(p))),
        None => Some(Source::Legacy(legacy()?)),
    })
}
fn supported(p: &Path) -> bool {
    p.extension().and_then(|v| v.to_str()).is_some_and(|v| {
        matches!(
            v.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "webp"
        )
    })
}
fn load_legacy(p: &Path) -> Result<Option<Artwork>, String> {
    // Reject special files before opening. Missing legacy data is normal.
    let metadata = match fs::metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if !metadata.is_file() {
        return Err("Legacy avatar is not a regular file".into());
    }
    if metadata.len() > MAX_BYTES {
        return Err("Avatar cache is too large".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(p)
        .map_err(|e| e.to_string())?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Avatar cache is too large".into());
    }
    preview::parse_artwork(bytes).map(Some)
}
fn load(src: Option<Source>, stop: &AtomicBool) -> Result<Option<Artwork>, String> {
    quatrill_media::process::check_cancel(stop)?;
    match src {
        None => Ok(None),
        Some(Source::Legacy(p)) => load_legacy(&p).map_err(|e| format!("{}: {e}", p.display())),
        Some(Source::Configured(p)) => {
            if !supported(&p) || !p.is_file() {
                return Err(format!(
                    "Expected a local PNG, JPEG or WebP file: {}",
                    p.display()
                ));
            }
            preview::image_cancellable(&p, stop)
                .map(Some)
                .map_err(|e| format!("{}: {e}", p.display()))
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    attempted: bool,
    texture: Option<egui::TextureHandle>,
    job: Option<Job<Result<Option<Artwork>, String>>>,
}
fn crop_uv([w, h]: [usize; 2]) -> Rect {
    let w = w.max(1) as f32;
    let h = h.max(1) as f32;
    let size = egui::vec2((h / w).min(1.0), (w / h).min(1.0));
    Rect::from_center_size(pos2(0.5, 0.5), size)
}
impl State {
    // The decoded texture belongs to retained Profile memory. Only unfinished
    // work is cancelled and retired on leaving Overview.
    pub(super) fn suspend(&mut self) {
        if self.job.take().is_some() {
            self.attempted = false;
        }
    }
    pub(super) fn poll(
        &mut self,
        ctx: &egui::Context,
        configured: Option<&Path>,
        reaper: &Reaper,
        visible: bool,
    ) -> Result<(), String> {
        if !visible {
            self.suspend();
            return Ok(());
        }
        if !self.attempted {
            self.attempted = true;
            // An explicitly empty path needs no worker or filesystem access.
            if configured.is_some_and(|p| p.as_os_str().is_empty()) {
                return Ok(());
            }
            let configured = configured.map(Path::to_owned);
            self.job = Some(Job::spawn(reaper, "quatrill-avatar", move |stop| {
                let src = source(configured.as_deref(), model::config_dir, || {
                    Ok(crate::scores::path()?.with_file_name("profile-avatar.pam"))
                })?;
                load(src, stop)
            })?);
        }
        if let Some(job) = &mut self.job {
            if let Some(result) = job.poll() {
                self.job = None;
                let artwork = result??;
                self.texture = artwork.map(|a| {
                    ctx.load_texture(
                        "profile-avatar",
                        egui::ColorImage::from_rgba_unmultiplied(a.size, &a.rgba),
                        egui::TextureOptions::LINEAR,
                    )
                });
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(Duration::from_millis(33));
            }
        }
        Ok(())
    }
    pub(super) fn picture(&self, ui: &mut Ui, t: &Theme, size: f32) {
        let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        let p = ui.painter_at(r);
        p.rect_filled(r, 0, t.surface);
        if let Some(tex) = &self.texture {
            p.image(tex.id(), r, crop_uv(tex.size()), egui::Color32::WHITE);
        } else {
            // Reuse the actual Library wordmark, not a newly invented icon.
            let font = FontId::proportional(30.0);
            let sample = p.layout_no_wrap(header::WORDMARK.into(), font, t.text);
            let scale = (size * 0.75 / sample.size().x.max(1.0)).max(0.1);
            let text = p.layout_no_wrap(
                header::WORDMARK.into(),
                FontId::proportional(30.0 * scale),
                t.text,
            );
            p.galley(r.center() - text.size() * 0.5, text, t.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    #[test]
    fn crop_center_preserves_aspect() {
        for size in [[10, 10], [40, 20], [20, 40], [1024, 1], [1, 1024]] {
            let r = crop_uv(size);
            assert_eq!(r.center(), pos2(0.5, 0.5));
            assert!((r.width() * size[0] as f32 - r.height() * size[1] as f32).abs() < 0.01);
            assert!(r.left() >= 0.0 && r.right() <= 1.0 && r.top() >= 0.0 && r.bottom() <= 1.0);
        }
    }
    #[test]
    fn path_selection_distinguishes_omission_empty_relative_and_absolute() {
        let abs_config = if cfg!(windows) {
            r"C:\config\quatrill"
        } else {
            "/config/quatrill"
        };
        let abs_legacy = if cfg!(windows) {
            r"C:\data\quatrill\profile-avatar.pam"
        } else {
            "/data/quatrill/profile-avatar.pam"
        };
        let abs_pic = if cfg!(windows) {
            r"C:\pictures\face.JPG"
        } else {
            "/pictures/face.JPG"
        };
        let config = || Ok(PathBuf::from(abs_config));
        let legacy = || Ok(PathBuf::from(abs_legacy));
        assert_eq!(
            source(None, config, legacy).unwrap(),
            Some(Source::Legacy(legacy().unwrap()))
        );
        assert_eq!(
            source(
                Some(Path::new("")),
                || panic!("no config lookup"),
                || panic!("no legacy lookup")
            )
            .unwrap(),
            None
        );
        assert_eq!(
            source(Some(Path::new("face.png")), config, || panic!(
                "no legacy lookup"
            ))
            .unwrap(),
            Some(Source::Configured(
                PathBuf::from(abs_config).join("face.png")
            ))
        );
        assert_eq!(
            source(
                Some(Path::new(abs_pic)),
                || panic!("no config lookup"),
                || panic!("no legacy lookup")
            )
            .unwrap(),
            Some(Source::Configured(PathBuf::from(abs_pic)))
        );
    }
    #[test]
    fn legacy_pam_is_read_only_and_bounded() {
        let fixture = TempDir::new("avatar-legacy");
        let p = fixture.path().join("profile-avatar.pam");
        let stop = AtomicBool::new(false);
        assert!(
            load(Some(Source::Legacy(p.clone())), &stop)
                .unwrap()
                .is_none()
        );
        let mut bytes =
            b"P7\nWIDTH 2\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n".to_vec();
        bytes.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        fs::write(&p, &bytes).unwrap();
        let art = load(Some(Source::Legacy(p.clone())), &stop)
            .unwrap()
            .unwrap();
        assert_eq!(art.size, [2, 1]);
        assert_eq!(art.rgba.as_slice(), &[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(fs::read(&p).unwrap(), bytes);
        // Explicit reset or a bad configured path must never remove the old avatar.
        assert!(load(None, &stop).unwrap().is_none());
        assert!(
            load(
                Some(Source::Configured(fixture.path().join("missing.png"))),
                &stop
            )
            .is_err()
        );
        assert_eq!(fs::read(&p).unwrap(), bytes);
        fs::write(&p, b"invalid").unwrap();
        assert!(load(Some(Source::Legacy(p.clone())), &stop).is_err());
        fs::File::create(&p)
            .unwrap()
            .set_len(MAX_BYTES + 1)
            .unwrap();
        assert!(load(Some(Source::Legacy(p)), &stop).is_err());
    }
    #[test]
    fn invalid_configured_source_is_rejected_before_decoder() {
        let fixture = TempDir::new("avatar-invalid");
        let stop = AtomicBool::new(false);
        let bad = fixture.path().join("not-an-image.txt");
        fs::write(&bad, b"invalid").unwrap();
        let directory = fixture.path().join("directory.png");
        fs::create_dir(&directory).unwrap();
        for p in [bad, directory, fixture.path().join("missing.webp")] {
            assert!(load(Some(Source::Configured(p)), &stop).is_err());
        }
        assert!(supported(Path::new("FACE.JPG")));
        assert!(supported(Path::new("face.webp")));
        assert!(!supported(Path::new("face.gif")));
    }
    #[test]
    fn empty_avatar_settles_without_starting_a_worker() {
        let mut state = State::default();
        let ctx = egui::Context::default();
        let reaper = Reaper::default();
        state
            .poll(&ctx, Some(Path::new("")), &reaper, false)
            .unwrap();
        assert!(!state.attempted);
        state
            .poll(&ctx, Some(Path::new("")), &reaper, true)
            .unwrap();
        assert!(state.attempted && state.job.is_none() && state.texture.is_none());
        state.suspend();
        assert!(state.attempted);
    }
    #[test]
    fn suspend_retires_pending_worker_without_waiting() {
        let reaper = Reaper::default();
        let (started_tx, started) = std::sync::mpsc::channel();
        let (release_tx, release) = std::sync::mpsc::channel();
        let (done_tx, done) = std::sync::mpsc::channel();
        let mut state = State {
            attempted: true,
            job: Some(
                Job::spawn(&reaper, "avatar-test", move |stop| {
                    started_tx.send(()).unwrap();
                    release.recv().unwrap();
                    done_tx
                        .send(stop.load(std::sync::atomic::Ordering::Relaxed))
                        .unwrap();
                    Ok(None)
                })
                .unwrap(),
            ),
            texture: None,
        };
        started.recv().unwrap();
        state.suspend();
        assert!(!state.attempted && state.job.is_none());
        release_tx.send(()).unwrap();
        reaper.shutdown();
        assert!(done.recv().unwrap());
    }
    #[test]
    #[ignore = "requires FFmpeg; run explicitly for avatar integration"]
    fn configured_image_decodes_without_modifying_source() {
        let fixture = TempDir::new("avatar-image");
        let p = fixture.path().join("face.png");
        let status = quatrill_media::ffmpeg::command()
            .unwrap()
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=red:s=32x16",
                "-frames:v",
                "1",
                "-threads",
                "1",
            ])
            .arg(&p)
            .status()
            .unwrap();
        assert!(status.success());
        let before = fs::read(&p).unwrap();
        let a = load(Some(Source::Configured(p.clone())), &AtomicBool::new(false))
            .unwrap()
            .unwrap();
        assert_eq!(a.size, [32, 16]);
        assert_eq!(a.rgba.len(), 32 * 16 * 4);
        assert_eq!(fs::read(&p).unwrap(), before);
        let bad = fixture.path().join("broken.png");
        fs::write(&bad, b"invalid image").unwrap();
        assert!(
            load(
                Some(Source::Configured(bad.clone())),
                &AtomicBool::new(false)
            )
            .is_err()
        );
        assert_eq!(fs::read(bad).unwrap().as_slice(), b"invalid image");
    }
}
