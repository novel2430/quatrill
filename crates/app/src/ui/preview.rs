//! A single in-flight preview worker. Selection changes cancel stale work; no decoding in a UI frame.
use super::media_cache::{self as cache, ART_BUDGET, ByteLru, CacheKey, Discovery, PCM_BUDGET};
use super::media_job::{Job, Reaper};
use crate::terminal::{self, Style as TermStyle};
use egui_sdl3::egui;
use quatrill_content::library::ChartEntry;
use quatrill_media::process::{check_cancel, read_bounded};
use quatrill_media::{Audio, Command, Source};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex, atomic::AtomicBool};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
// Preserve artwork proportions, with a bounded texture size and no black padding.
use quatrill_media::frame::{self, Limits};
const ART_SCALE: &str =
    "scale=w='min(1024,iw)':h='min(1024,ih)':force_original_aspect_ratio=decrease";
pub(super) use quatrill_media::frame::RgbaFrame as Artwork;
#[derive(Clone, PartialEq)]
struct ArtRequest {
    dir: PathBuf,
    banner: Option<PathBuf>,
    background: Option<PathBuf>,
}
#[derive(Clone, PartialEq)]
struct Key {
    music: Option<PathBuf>,
    art: ArtRequest,
    start: f64,
    length: f64,
    enabled: bool,
}

fn static_image(p: &Path) -> bool {
    p.extension().and_then(|x| x.to_str()).is_some_and(|x| {
        matches!(
            x.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif" | "tga" | "tif" | "tiff" | "pcx"
        )
    })
}
fn stem(p: &Path) -> String {
    p.file_stem()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase()
}
fn named_banner(p: &Path) -> bool {
    let s = stem(p);
    s.contains("banner") || s.ends_with("bn")
}
fn named_background(p: &Path) -> bool {
    let s = stem(p);
    let s = s.trim_end_matches(|c: char| c.is_ascii_digit());
    s.contains("background") || s.ends_with("bg")
}
fn push_image(out: &mut Vec<PathBuf>, p: &Path) {
    if static_image(p) && p.is_file() && !out.iter().any(|q| q == p) {
        out.push(p.to_path_buf());
    }
}
// Keep explicit and filename-based banners ahead of geometry guesses, and
// known backgrounds behind them. Work only in the preview worker.
#[derive(Default)]
struct ArtCandidates {
    banners: Vec<PathBuf>,
    inferred: Vec<PathBuf>,
    backgrounds: Vec<PathBuf>,
}
fn declared_images(out: &mut Vec<PathBuf>, declared: Option<&Path>, dir: &Path, files: &[PathBuf]) {
    let Some(declared) = declared else {
        return;
    };
    if declared.parent() != Some(dir) {
        push_image(out, declared);
        return;
    }
    if let Some(exact) = files.iter().find(|p| p.as_path() == declared) {
        push_image(out, exact);
    }
    let name = declared
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();
    let base = stem(declared);
    for p in files {
        if p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.to_lowercase() == name)
        {
            push_image(out, p);
        }
    }
    for p in files {
        if !base.is_empty() && stem(p) == base {
            push_image(out, p);
        }
    }
}
fn auxiliary_art(p: &Path) -> bool {
    let s = stem(p);
    let compact = s
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>();
    ["cdtitle", "charter", "logo", "jacket"]
        .iter()
        .any(|tag| compact.contains(*tag))
        || s.ends_with("-char")
        || s == "disc"
        || s == "cd"
}
fn artwork_candidates(req: &ArtRequest) -> ArtCandidates {
    let mut files = std::fs::read_dir(&req.dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| static_image(p) && p.is_file())
        .collect::<Vec<_>>();
    files.sort_by(|a, b| a.file_name().cmp(&b.file_name()));
    let mut out = ArtCandidates::default();
    declared_images(&mut out.banners, req.banner.as_deref(), &req.dir, &files);
    declared_images(
        &mut out.backgrounds,
        req.background.as_deref(),
        &req.dir,
        &files,
    );
    for p in &files {
        if named_banner(p) && !auxiliary_art(p) && !out.backgrounds.contains(p) {
            push_image(&mut out.banners, p);
        }
        if named_background(p) && !auxiliary_art(p) {
            push_image(&mut out.backgrounds, p);
        }
    }
    out.backgrounds.retain(|p| !out.banners.contains(p));
    for p in files {
        if !out.banners.contains(&p) && !out.backgrounds.contains(&p) && !auxiliary_art(&p) {
            out.inferred.push(p);
        }
    }
    out
}
// A classic 256x80 or 512x160 banner is 3.2:1. Allow other wide
// artwork but reject tiny CDTitle-like assets and ordinary backgrounds.
// Dimensions here come from the actual decoded image, not its filename.
fn banner_score([w, h]: [usize; 2]) -> Option<f64> {
    if w < 200 || h < 50 {
        return None;
    }
    let ratio = w as f64 / h as f64;
    if !(2.5..=6.0).contains(&ratio) {
        return None;
    }
    Some((ratio / 3.2).ln().abs())
}
fn decode_known(
    paths: Vec<PathBuf>,
    decode: &mut impl FnMut(&Path) -> Result<Artwork, String>,
    debug: bool,
    errors: &mut Vec<String>,
) -> Option<(PathBuf, Artwork)> {
    for p in paths {
        match decode(&p) {
            Ok(a) => {
                if debug {
                    eprintln!(
                        "Artwork selected: {} ({}x{})",
                        p.display(),
                        a.size[0],
                        a.size[1]
                    );
                }
                return Some((p, a));
            }
            Err(e) => {
                if debug {
                    eprintln!("Artwork skipped: {}: {e}", p.display());
                }
                errors.push(format!("{}: {e}", p.display()));
            }
        }
    }
    None
}
#[cfg(test)]
fn load_artwork_with(
    req: &ArtRequest,
    decode: impl FnMut(&Path) -> Result<Artwork, String>,
) -> Result<Option<Artwork>, String> {
    discover_artwork(req, artwork_candidates(req), decode).map(|a| a.map(|(_, art)| art))
}
fn discover_artwork(
    req: &ArtRequest,
    candidates: ArtCandidates,
    mut decode: impl FnMut(&Path) -> Result<Artwork, String>,
) -> Result<Option<(PathBuf, Artwork)>, String> {
    let debug = std::env::var_os("QUATRILL_ARTWORK_DEBUG").is_some();
    if debug {
        eprintln!(
            "Artwork: banner={:?}, background={:?}",
            req.banner, req.background
        );
    }
    let ArtCandidates {
        banners,
        inferred,
        backgrounds,
    } = candidates;
    let mut errors = Vec::new();
    if let Some(a) = decode_known(banners, &mut decode, debug, &mut errors) {
        return Ok(Some(a));
    }
    // Keep only the best decoded candidate; no second decode or unbounded
    // image cache. Filename ordering breaks equal-score/equal-size ties.
    let mut best: Option<(f64, PathBuf, Artwork)> = None;
    for p in inferred {
        match decode(&p) {
            Ok(a) => {
                let score = banner_score(a.size);
                if debug {
                    eprintln!(
                        "Artwork inferred: {} ({}x{}), banner score={score:?}",
                        p.display(),
                        a.size[0],
                        a.size[1]
                    );
                }
                if let Some(score) = score {
                    if best.as_ref().is_none_or(|(old, _, image)| {
                        score < *old
                            || (score == *old
                                && a.size[0] * a.size[1] > image.size[0] * image.size[1])
                    }) {
                        best = Some((score, p, a));
                    }
                }
            }
            Err(e) => {
                if debug {
                    eprintln!("Artwork inference skipped: {}: {e}", p.display());
                }
            }
        }
    }
    if let Some((_, p, a)) = best {
        if debug {
            eprintln!(
                "Artwork selected (inferred banner): {} ({}x{})",
                p.display(),
                a.size[0],
                a.size[1]
            );
        }
        return Ok(Some((p, a)));
    }
    if let Some(a) = decode_known(backgrounds, &mut decode, debug, &mut errors) {
        return Ok(Some(a));
    }
    if errors.is_empty() {
        if debug {
            eprintln!("Artwork: no static candidate");
        }
        Ok(None)
    } else {
        Err(format!("No decodable static image: {}", errors.join("; ")))
    }
}
enum ArtFrame {
    Cached(CacheKey),
    Fresh(Option<CacheKey>, Artwork),
}
struct Decoded {
    audio: Result<Option<Source>, String>,
    art: Result<Option<ArtFrame>, String>,
}

fn art_request_key(req: &ArtRequest) -> CacheKey {
    let mut h = Sha256::new();
    cache::hash_bytes(&mut h, b"artwork-discovery-v1/fix10/pam-1024");
    cache::hash_path(&mut h, &req.dir);
    for path in [&req.banner, &req.background] {
        match path {
            Some(p) => {
                h.update([1u8]);
                cache::hash_path(&mut h, p);
            }
            None => h.update([0u8]),
        }
    }
    cache::finish(h)
}
// Fingerprint ALL candidates, including rejected-by-geometry candidates. Adding
// a new banner or changing a formerly rejected image must invalidate a BG choice.
fn art_fingerprint(request: &CacheKey, c: &ArtCandidates) -> Option<CacheKey> {
    let mut h = Sha256::new();
    h.update(request);
    for paths in [&c.banners, &c.inferred, &c.backgrounds] {
        h.update((paths.len() as u64).to_le_bytes());
        for p in paths {
            cache::file_stamp(&mut h, p)?;
        }
    }
    Some(cache::finish(h))
}
fn cached_artwork(
    req: &ArtRequest,
    db_path: &Path,
    textures: &[CacheKey],
    stop: &AtomicBool,
) -> Result<Option<ArtFrame>, String> {
    check_cancel(stop)?;
    let result = cached_artwork_with(req, db_path, textures, |p| image_cancellable(p, stop));
    check_cancel(stop)?;
    result
}
fn cached_artwork_with(
    req: &ArtRequest,
    db_path: &Path,
    textures: &[CacheKey],
    mut decode: impl FnMut(&Path) -> Result<Artwork, String>,
) -> Result<Option<ArtFrame>, String> {
    let candidates = artwork_candidates(req);
    let request = art_request_key(req);
    let fingerprint = art_fingerprint(&request, &candidates);
    if let Some(k) = fingerprint.filter(|k| textures.contains(k)) {
        cache::debug(format!("art texture HIT {}", req.dir.display()));
        return Ok(Some(ArtFrame::Cached(k)));
    }
    cache::debug(format!("art texture MISS {}", req.dir.display()));
    let db = fingerprint.and_then(|_| match Discovery::open(db_path) {
        Ok(db) => Some(db),
        Err(e) => {
            cache::debug(format!("discovery unavailable: {e}"));
            None
        }
    });
    if let (Some(db), Some(k)) = (&db, fingerprint) {
        match db.get(&request, &k) {
            Ok(Some((p, size)))
                if candidates.banners.contains(&p)
                    || candidates.inferred.contains(&p)
                    || candidates.backgrounds.contains(&p) =>
            {
                match decode(&p) {
                    Ok(a)
                        if a.size == size
                            && art_fingerprint(&request, &artwork_candidates(req)) == Some(k) =>
                    {
                        cache::debug(format!("discovery HIT {}", p.display()));
                        return Ok(Some(ArtFrame::Fresh(Some(k), a)));
                    }
                    _ => cache::debug(format!(
                        "discovery stale/decode failed {}; rediscover",
                        p.display()
                    )),
                }
            }
            Ok(_) => cache::debug(format!("discovery MISS {}", req.dir.display())),
            Err(e) => cache::debug(format!("discovery read failed: {e}")),
        }
    }
    let Some((path, art)) = discover_artwork(req, candidates, decode)? else {
        return Ok(None);
    };
    // Do not persist/cache a decode across a concurrent media edit.
    let stable =
        fingerprint.filter(|k| art_fingerprint(&request, &artwork_candidates(req)) == Some(*k));
    if let (Some(db), Some(k)) = (&db, stable) {
        if let Err(e) = db.put(&request, &k, &path, art.size) {
            cache::debug(format!("discovery write failed: {e}"));
        }
    }
    Ok(Some(ArtFrame::Fresh(stable, art)))
}
fn cached_audio(
    key: &Key,
    pcm: &Mutex<ByteLru<Source>>,
    stop: &AtomicBool,
) -> Result<Option<Source>, String> {
    check_cancel(stop)?;
    cached_audio_with(key, pcm, |p, start, len| {
        Source::decode_preview_cancellable(p, start, len, stop)
    })
}
fn cached_audio_with(
    key: &Key,
    pcm: &Mutex<ByteLru<Source>>,
    decode: impl FnOnce(&Path, f64, f64) -> Result<Source, String>,
) -> Result<Option<Source>, String> {
    if !key.enabled {
        return Ok(None);
    }
    let p = key.music.as_deref().ok_or("No MUSIC file found")?;
    if !p.is_file() {
        return Err(format!("Missing music: {}", p.display()));
    }
    let stamp = cache::pcm_key(p, key.start, key.length);
    if let Some(k) = stamp {
        if let Ok(mut c) = pcm.lock() {
            if let Some(s) = c.get(&k) {
                cache::debug(format!(
                    "PCM HIT {} ({} bytes cached)",
                    p.display(),
                    c.bytes()
                ));
                return Ok(Some(s));
            }
        }
    }
    cache::debug(format!("PCM MISS {}", p.display()));
    let s =
        decode(p, key.start, key.length).map_err(|e| format!("Preview {}: {e}", p.display()))?;
    if let Some(k) = stamp.filter(|k| cache::pcm_key(p, key.start, key.length) == Some(*k)) {
        // Capacity, not len: account for Vec growth in the PCM decoder.
        if let Source::Pcm(samples) = &s {
            if let Ok(mut c) = pcm.lock() {
                c.insert(
                    k,
                    s.clone(),
                    samples.capacity() * std::mem::size_of::<[f32; 2]>(),
                );
                cache::debug(format!("PCM store {} bytes cached", c.bytes()));
            }
        }
    }
    Ok(Some(s))
}

// PAM carries dimensions in the same stream as RGBA pixels, so there is no
// second probe or possibility of guessing a frame size from its byte count.
pub(super) fn parse_artwork(bytes: Vec<u8>) -> Result<Artwork, String> {
    frame::decode(bytes, Limits::ARTWORK)
}
pub(crate) fn image_cancellable(p: &Path, stop: &AtomicBool) -> Result<Artwork, String> {
    check_cancel(stop)?;
    let p = p.canonicalize().map_err(|e| e.to_string())?;
    let mut cmd = quatrill_media::ffmpeg::command()?;
    cmd.args(["-nostdin", "-v", "error", "-i"])
        .arg(p)
        .args([
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-vf",
            ART_SCALE,
            "-pix_fmt",
            "rgba",
            "-c:v",
            "pam",
            "-f",
            "image2pipe",
            "pipe:1",
        ])
        .stderr(std::process::Stdio::inherit());
    parse_artwork(read_bounded(
        &mut cmd,
        stop,
        Duration::from_secs(15),
        Limits::ARTWORK.max_bytes(),
    )?)
}
fn artwork_size(size: [usize; 2], width: f32) -> egui::Vec2 {
    let width = width.max(0.0);
    egui::vec2(width, width * size[1] as f32 / size[0].max(1) as f32)
}
pub fn show_artwork(ui: &mut egui::Ui, texture: &egui::TextureHandle) {
    let size = artwork_size(texture.size(), ui.available_width());
    if size.x > 0.0 && size.y > 0.0 {
        ui.add(egui::Image::new((texture.id(), size)));
    }
}
// One session-owned handle; reuse the selected preview when possible. If the
// player launches before preview settles, decode only artwork in a worker.
pub struct ResultArt {
    pub texture: Option<egui::TextureHandle>,
    request: Option<(ArtRequest, PathBuf)>,
    reaper: Reaper,
    job: Option<Job<Result<Option<ArtFrame>, String>>>,
}
impl ResultArt {
    pub fn poll(&mut self, ctx: &egui::Context) {
        // A gameplay result does not launch artwork decode during the song.
        // History/recorded results start it on the first visible frame.
        if self.job.is_none() {
            if let Some((req, db)) = self.request.clone() {
                match Job::spawn(&self.reaper, "quatrill-result-art", move |stop| {
                    cached_artwork(&req, &db, &[], stop)
                }) {
                    Ok(job) => self.job = Some(job),
                    Err(e) => {
                        self.request = None;
                        eprintln!(
                            "{} {e}",
                            terminal::stderr().paint(TermStyle::Warning, "Result artwork worker:")
                        );
                    }
                }
            }
        }
        let Some(result) = self.job.as_mut().and_then(Job::poll) else {
            if self.loading() {
                ctx.request_repaint_after(Duration::from_millis(33));
            }
            return;
        };
        self.job = None;
        self.request = None;
        match result.and_then(|v| v) {
            Ok(Some(ArtFrame::Fresh(_, art))) => {
                self.texture = Some(ctx.load_texture(
                    "result-art",
                    egui::ColorImage::from_rgba_unmultiplied(art.size, &art.rgba),
                    egui::TextureOptions::LINEAR,
                ))
            }
            Err(e) => eprintln!(
                "{} {e}",
                terminal::stderr().paint(TermStyle::Warning, "Result artwork:")
            ),
            _ => {}
        }
    }
    pub fn loading(&self) -> bool {
        self.request.is_some() || self.job.is_some()
    }
    pub fn suspend(&mut self) {
        self.job = None;
    }
}
pub struct Preview {
    desired: Option<Key>,
    settled: Option<Key>,
    generation: u64,
    changed: Instant,
    job: Option<(u64, Job<Decoded>)>,
    audio: Option<Audio>,
    pub texture: Option<egui::TextureHandle>,
    pub status: String,
    pending_art: Option<ArtFrame>,
    reaper: Reaper,
    textures: ByteLru<egui::TextureHandle>,
    pcm: Arc<Mutex<ByteLru<Source>>>,
    db_path: PathBuf,
}
impl Preview {
    pub fn new(db_path: PathBuf) -> Self {
        Self {
            desired: None,
            settled: None,
            generation: 0,
            changed: Instant::now(),
            job: None,
            audio: None,
            texture: None,
            status: String::new(),
            pending_art: None,
            reaper: Reaper::default(),
            textures: ByteLru::new(ART_BUDGET),
            pcm: Arc::new(Mutex::new(ByteLru::new(PCM_BUDGET))),
            db_path,
        }
    }
    pub fn select(&mut self, c: Option<&ChartEntry>, enabled: bool) {
        let key = c.filter(|c| c.root_available).map(|c| Key {
            music: c.music.clone(),
            art: ArtRequest {
                dir: c.simfile.parent().unwrap_or(Path::new(".")).to_path_buf(),
                banner: c.banner.clone(),
                background: c.background.clone(),
            },
            start: c
                .preview_start
                .filter(|v| v.is_finite())
                .unwrap_or(0.0)
                .max(0.0),
            length: c
                .preview_length
                .filter(|v| *v > 0.0)
                .unwrap_or(12.0)
                .clamp(0.25, 30.0),
            enabled,
        });
        if self.desired != key {
            if let Some((_, job)) = &self.job {
                job.cancel();
            }
            self.generation = self.generation.wrapping_add(1);
            self.desired = key;
            self.settled = None;
            self.changed = Instant::now();
            self.audio = None;
            self.texture = None;
            self.pending_art = None;
            self.status = String::new();
        }
    }
    pub fn result_art(&self, c: &ChartEntry) -> ResultArt {
        let req = ArtRequest {
            dir: c.simfile.parent().unwrap_or(Path::new(".")).to_path_buf(),
            banner: c.banner.clone(),
            background: c.background.clone(),
        };
        if self.desired.as_ref().is_some_and(|k| k.art == req) {
            if let Some(texture) = &self.texture {
                return ResultArt {
                    texture: Some(texture.clone()),
                    request: None,
                    reaper: self.reaper.clone(),
                    job: None,
                };
            }
        }
        ResultArt {
            texture: None,
            request: Some((req, self.db_path.clone())),
            reaper: self.reaper.clone(),
            job: None,
        }
    }
    pub fn active(&self) -> bool {
        self.job.is_some() || self.audio.is_some() || self.desired != self.settled
    }
    pub fn stop(&mut self) {
        self.select(None, false);
        // Inactive browse no longer polls the preview job. Transfer its join
        // handle to the application media reaper rather than retaining output.
        self.job = None;
    }
    pub fn shutdown(&mut self) {
        self.stop();
        self.reaper.shutdown();
    }
    pub fn reap(&self) {
        self.reaper.poll();
    }
    pub(super) fn reaper(&self) -> &Reaper {
        &self.reaper
    }
    fn accept(&mut self, generation: u64, result: Result<Decoded, String>) {
        // Even a failed/panicking retired worker belongs to its old request.
        // It must not mark a new selection settled or clear its loading state.
        if self.generation != generation {
            return;
        }
        let d = match result {
            Ok(d) => d,
            Err(e) => {
                eprintln!(
                    "{} {e}",
                    terminal::stderr().paint(TermStyle::Warning, "Preview worker:")
                );
                self.status.clear();
                self.settled = self.desired.clone();
                return;
            }
        };
        self.settled = self.desired.clone();
        self.status.clear();
        match d.art {
            Ok(v) => self.pending_art = v,
            Err(e) => eprintln!(
                "{} {e}",
                terminal::stderr().paint(TermStyle::Warning, "Preview artwork:")
            ),
        };
        match d.audio {
            Ok(Some(s)) => match Audio::open(s.looped(), Some(256), 1.0, crate::ticks_ns, None) {
                Ok(a) => {
                    a.send(Command::MusicVolume(0.55));
                    self.audio = Some(a);
                }
                Err(e) => {
                    eprintln!(
                        "{} {e}",
                        terminal::stderr().paint(TermStyle::Warning, "Preview audio:")
                    );
                    self.status.clear();
                }
            },
            Ok(None) => {}
            Err(e) => {
                eprintln!(
                    "{} {e}",
                    terminal::stderr().paint(TermStyle::Warning, "Preview audio:")
                );
                self.status.clear();
            }
        }
    }
    pub fn tick(&mut self) {
        if let Some((generation, result)) = self
            .job
            .as_mut()
            .and_then(|(generation, job)| job.poll().map(|result| (*generation, result)))
        {
            self.job = None;
            self.accept(generation, result);
        }
        if let Some(a) = self.audio.as_mut() {
            match a.poll(crate::ticks_ns()) {
                Ok(s) => {
                    if s.stream_errors > 0 {
                        self.audio = None;
                        eprintln!("Preview audio stream error");
                        self.status.clear();
                    }
                }
                Err(e) => {
                    self.audio = None;
                    eprintln!(
                        "{} {e}",
                        terminal::stderr().paint(TermStyle::Warning, "Preview audio:")
                    );
                    self.status.clear();
                }
            }
        }
        if self.job.is_none()
            && self.desired != self.settled
            && self.changed.elapsed() >= Duration::from_millis(220)
        {
            if let Some(key) = self.desired.clone() {
                self.status = "Loading preview".into();
                let generation = self.generation;
                let textures = self.textures.keys();
                let pcm = Arc::clone(&self.pcm);
                let db_path = self.db_path.clone();
                match Job::spawn(&self.reaper, "quatrill-preview", move |stop| {
                    let audio = cached_audio(&key, &pcm, stop);
                    let art = cached_artwork(&key.art, &db_path, &textures, stop);
                    Decoded { audio, art }
                }) {
                    Ok(job) => self.job = Some((generation, job)),
                    Err(e) => {
                        self.settled = self.desired.clone();
                        eprintln!(
                            "{} {e}",
                            terminal::stderr().paint(TermStyle::Warning, "Preview worker:")
                        );
                        self.status.clear();
                    }
                }
            }
        }
    }
    pub fn upload(&mut self, ctx: &egui::Context) {
        if let Some(frame) = self.pending_art.take() {
            match frame {
                ArtFrame::Cached(k) => {
                    self.texture = self.textures.get(&k);
                    if self.texture.is_none() {
                        self.settled = None;
                    }
                }
                ArtFrame::Fresh(key, art) => {
                    let bytes = art.rgba.len();
                    let texture = ctx.load_texture(
                        "library-art",
                        egui::ColorImage::from_rgba_unmultiplied(art.size, &art.rgba),
                        egui::TextureOptions::LINEAR,
                    );
                    if let Some(k) = key {
                        self.textures.insert(k, texture.clone(), bytes);
                        cache::debug(format!(
                            "art texture store {} bytes cached",
                            self.textures.bytes()
                        ));
                    }
                    self.texture = Some(texture);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
