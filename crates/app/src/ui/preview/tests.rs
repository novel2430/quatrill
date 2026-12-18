use super::*;
use crate::test_support::TempDir;
struct Fixture(TempDir);
impl Fixture {
    fn new(names: &[&str]) -> Self {
        let fixture = Self(TempDir::new("art"));
        for name in names {
            std::fs::write(fixture.0.path().join(name), b"fixture").unwrap();
        }
        fixture
    }
    fn request(&self, banner: Option<&str>, background: Option<&str>) -> ArtRequest {
        ArtRequest {
            dir: self.0.path().to_owned(),
            banner: banner.map(|p| self.0.path().join(p)),
            background: background.map(|p| self.0.path().join(p)),
        }
    }
}
#[test]
fn r06_stopped_preview_discards_inflight_generation() {
    let f = Fixture::new(&[]);
    let mut preview = Preview::new(f.0.path().join("media.db"));
    preview.desired = Some(Key {
        music: None,
        art: f.request(None, None),
        start: 0.0,
        length: 12.0,
        enabled: false,
    });
    let generation = preview.generation;
    preview.stop();
    assert_ne!(preview.generation, generation);
    // Inject a completed stale decode; no real worker, SDL or CPAL needed.
    preview.accept(
        generation,
        Ok(Decoded {
            audio: Ok(None),
            art: Ok(Some(ArtFrame::Fresh(
                None,
                Artwork {
                    size: [1, 1],
                    rgba: vec![0; 4],
                },
            ))),
        }),
    );
    assert!(preview.pending_art.is_none());
    assert!(preview.audio.is_none());
    assert!(preview.job.is_none());
    assert!(!preview.active());
}

#[test]
fn stale_preview_failure_does_not_settle_new_selection() {
    let f = Fixture::new(&[]);
    let mut preview = Preview::new(f.0.path().join("media.db"));
    let old = preview.generation;
    preview.generation = old.wrapping_add(1);
    preview.desired = Some(Key {
        music: None,
        art: f.request(None, None),
        start: 0.0,
        length: 12.0,
        enabled: false,
    });
    preview.status = "Loading preview".into();
    preview.accept(old, Err("retired worker failed".into()));
    assert!(preview.settled.is_none());
    assert_eq!(preview.status, "Loading preview");
    preview.accept(preview.generation, Err("current worker failed".into()));
    assert!(preview.settled == preview.desired);
    assert!(preview.status.is_empty());
}

#[test]
fn stop_retires_preview_without_waiting_for_worker() {
    let f = Fixture::new(&[]);
    let mut preview = Preview::new(f.0.path().join("media.db"));
    let (tx, rx) = std::sync::mpsc::channel();
    let (done_tx, done) = std::sync::mpsc::channel();
    let job = Job::spawn(&preview.reaper, "test-preview-stop", move |stop| {
        let released = rx.recv_timeout(Duration::from_secs(2)).is_ok();
        done_tx
            .send(released && stop.load(std::sync::atomic::Ordering::Relaxed))
            .unwrap();
        Decoded {
            audio: Ok(None),
            art: Ok(None),
        }
    })
    .unwrap();
    preview.job = Some((preview.generation, job));
    preview.stop();
    assert!(!preview.active());
    tx.send(()).unwrap();
    preview.shutdown();
    assert!(done.recv().unwrap());
}

#[test]
fn result_art_suspension_keeps_request_without_live_job() {
    let f = Fixture::new(&[]);
    let reaper = Reaper::default();
    let mut art = ResultArt {
        texture: None,
        request: Some((f.request(None, None), f.0.path().join("media.db"))),
        reaper: reaper.clone(),
        job: None,
    };
    assert!(art.loading());
    assert!(art.job.is_none());
    let (tx, rx) = std::sync::mpsc::channel();
    art.job = Some(
        Job::spawn(&reaper, "test-art", move |stop| {
            rx.recv().unwrap();
            check_cancel(stop)?;
            Ok(None)
        })
        .unwrap(),
    );
    art.suspend();
    assert!(art.job.is_none() && art.request.is_some());
    tx.send(()).unwrap();
    reaper.shutdown();
}

#[test]
fn movie_banner_uses_static_sibling_or_background() {
    let f = Fixture::new(&["Mina-bn.avi", "Mina-bn.png", "Mina-bg1.jpg", "Jubo.png"]);
    let c = artwork_candidates(&f.request(Some("Mina-bn.avi"), Some("Mina-bg1.jpg")));
    assert_eq!(c.banners, vec![f.0.path().join("Mina-bn.png")]);
    assert_eq!(c.backgrounds, vec![f.0.path().join("Mina-bg1.jpg")]);
    let f = Fixture::new(&[
        "BALDR banner vid.avi",
        "BALDR bg1.jpg",
        "BALDR bg2.jpg",
        "FaceofFact.png",
        "lkred1.png",
    ]);
    let c = artwork_candidates(&f.request(Some("BALDR banner vid.avi"), Some("BALDR bg1.jpg")));
    assert!(c.banners.is_empty());
    assert_eq!(
        c.inferred,
        vec![
            f.0.path().join("FaceofFact.png"),
            f.0.path().join("lkred1.png")
        ]
    );
    assert_eq!(
        c.backgrounds,
        vec![
            f.0.path().join("BALDR bg1.jpg"),
            f.0.path().join("BALDR bg2.jpg")
        ]
    );
}
#[test]
fn explicit_static_banner_wins_and_untagged_background_is_found() {
    let f = Fixture::new(&["cover.png", "other-bn.png", "other-bg1.jpg", "CDTitle.png"]);
    let req = f.request(Some("cover.png"), Some("other-bg1.jpg"));
    let art = load_artwork_with(&req, |p| {
        assert!(p.ends_with("cover.png"));
        parse_artwork(pam(320, 100))
    })
    .unwrap()
    .unwrap();
    assert_eq!(art.size, [320, 100]);
    let f = Fixture::new(&["bg1.JPG", "bg2.jpg", "CDTitle.png"]);
    let c = artwork_candidates(&f.request(None, None));
    assert_eq!(
        c.backgrounds,
        vec![f.0.path().join("bg1.JPG"), f.0.path().join("bg2.jpg")]
    );
    assert!(c.inferred.is_empty());
}
#[test]
fn broken_banner_falls_back_and_movie_only_has_no_artwork() {
    let f = Fixture::new(&["BN.PNG", "bg.jpg", "movie.avi"]);
    let req = f.request(Some("bn.png"), Some("bg.jpg"));
    let mut attempted = Vec::new();
    let art = load_artwork_with(&req, |p| {
        attempted.push(p.to_path_buf());
        if p.ends_with("BN.PNG") {
            Err("bad image".into())
        } else {
            parse_artwork(pam(2, 2))
        }
    })
    .unwrap()
    .unwrap();
    assert_eq!(
        attempted,
        vec![f.0.path().join("BN.PNG"), f.0.path().join("bg.jpg")]
    );
    assert_eq!(art.size, [2, 2]);
    let f = Fixture::new(&["movie.avi", "Charter.png"]);
    assert!(
        load_artwork_with(&f.request(Some("movie.avi"), None), |_| panic!(
            "must not decode video or named auxiliary artwork"
        ))
        .unwrap()
        .is_none()
    );
}
#[test]
fn geometry_precedes_background_and_ranks_by_ratio() {
    let f = Fixture::new(&[
        "movie.avi",
        "a.png",
        "FaceofFact.png",
        "b.png",
        "lkred1.png",
        "CDTitle.png",
        "bg.jpg",
    ]);
    let req = f.request(Some("movie.avi"), Some("bg.jpg"));
    let art = load_artwork_with(&req, |p| {
        let (w, h) = match p.file_name().unwrap().to_str().unwrap() {
            "a.png" => (400, 100),
            "FaceofFact.png" => (512, 160),
            "b.png" => (256, 80),
            "lkred1.png" => (96, 30),
            _ => panic!("must not decode background or named CDTitle when a banner is found"),
        };
        parse_artwork(pam(w, h))
    })
    .unwrap()
    .unwrap();
    assert_eq!(art.size, [512, 160]);
}
#[test]
fn geometry_rejects_small_or_nonwide_images_and_falls_back() {
    let f = Fixture::new(&[
        "square.png",
        "wide-logo.png",
        "tiny.png",
        "broken.png",
        "landscape.jpg",
        "bg.jpg",
    ]);
    let req = f.request(None, Some("bg.jpg"));
    let art = load_artwork_with(&req, |p| {
        let (w, h) = match p.file_name().unwrap().to_str().unwrap() {
            "square.png" => (200, 200),
            "tiny.png" => (160, 50),
            "landscape.jpg" => (640, 360),
            "bg.jpg" => (640, 480),
            "broken.png" => return Err("invalid".into()),
            _ => panic!("must not decode named logo"),
        };
        parse_artwork(pam(w, h))
    })
    .unwrap()
    .unwrap();
    assert_eq!(art.size, [640, 480]);
    for size in [
        [0, 0],
        [160, 50],
        [300, 30],
        [640, 360],
        [400, 400],
        [1000, 100],
    ] {
        assert!(banner_score(size).is_none());
    }
    assert_eq!(banner_score([256, 80]), Some(0.0));
    assert!(banner_score([400, 100]).is_some());
}
#[test]
fn media_discovery_and_texture_hits_skip_candidate_decodes() {
    let f = Fixture::new(&["a.png", "b.png", "bg.jpg"]);
    let req = f.request(None, Some("bg.jpg"));
    let db = f.0.path().join("media.db");
    let mut calls = Vec::new();
    let first = cached_artwork_with(&req, &db, &[], |p| {
        calls.push(p.to_path_buf());
        parse_artwork(if p.ends_with("a.png") {
            pam(400, 100)
        } else {
            pam(256, 80)
        })
    })
    .unwrap()
    .unwrap();
    let ArtFrame::Fresh(Some(k), _) = first else {
        panic!("expected cacheable artwork");
    };
    assert_eq!(
        calls,
        vec![f.0.path().join("a.png"), f.0.path().join("b.png")]
    );
    assert!(
        matches!(cached_artwork_with(&req,&db,&[k],|_|panic!("texture hit must not decode")).unwrap(),Some(ArtFrame::Cached(hit)) if hit==k)
    );
    // New application instance: no textures, but the SQLite winner survives.
    let second = cached_artwork_with(&req, &db, &[], |p| {
        assert!(p.ends_with("b.png"));
        parse_artwork(pam(256, 80))
    })
    .unwrap();
    assert!(matches!(second,Some(ArtFrame::Fresh(Some(hit),_)) if hit==k));
    // A new named banner must defeat the old inferred winner.
    std::fs::write(f.0.path().join("new-bn.png"), b"new").unwrap();
    let third = cached_artwork_with(&req, &db, &[k], |p| {
        assert!(p.ends_with("new-bn.png"));
        parse_artwork(pam(512, 160))
    })
    .unwrap();
    let Some(ArtFrame::Fresh(Some(k2), _)) = third else {
        panic!("inventory change must miss");
    };
    assert_ne!(k, k2);
    std::fs::write(f.0.path().join("new-bn.png"), b"replaced").unwrap();
    let fourth = cached_artwork_with(&req, &db, &[k2], |p| {
        assert!(p.ends_with("new-bn.png"));
        parse_artwork(pam(320, 100))
    })
    .unwrap();
    assert!(matches!(fourth,Some(ArtFrame::Fresh(Some(hit),_)) if hit!=k2));
}
#[test]
fn media_discovery_failure_retries_and_db_failure_is_nonfatal() {
    let f = Fixture::new(&["a-bn.png", "bg.jpg"]);
    let req = f.request(None, Some("bg.jpg"));
    let db = f.0.path().join("media.db");
    assert!(
        cached_artwork_with(&req, &db, &[], |_| parse_artwork(pam(256, 80)))
            .unwrap()
            .is_some()
    );
    let result = cached_artwork_with(&req, &db, &[], |p| {
        if p.ends_with("a-bn.png") {
            Err("broken".into())
        } else {
            parse_artwork(pam(640, 480))
        }
    })
    .unwrap();
    assert!(matches!(result,Some(ArtFrame::Fresh(_,a)) if a.size==[640,480]));
    let bad_db = f.0.path().join("a-bn.png").join("media.db");
    assert!(
        cached_artwork_with(&req, &bad_db, &[], |_| parse_artwork(pam(256, 80)))
            .unwrap()
            .is_some()
    );
}
#[test]
fn media_pcm_cache_shares_arc_and_checks_segment() {
    let f = Fixture::new(&["music.mp3"]);
    let pcm = Mutex::new(ByteLru::new(PCM_BUDGET));
    let mut key = Key {
        music: Some(f.0.path().join("music.mp3")),
        art: f.request(None, None),
        start: 0.0,
        length: 12.0,
        enabled: true,
    };
    let a = cached_audio_with(&key, &pcm, |_, _, _| {
        Ok(Source::Pcm(vec![[0.0, 0.0]; 32].into()))
    })
    .unwrap()
    .unwrap();
    let b = cached_audio_with(&key, &pcm, |_, _, _| panic!("PCM hit must not decode"))
        .unwrap()
        .unwrap();
    let (Source::Pcm(a), Source::Pcm(b)) = (a, b) else {
        panic!("expected PCM");
    };
    assert!(Arc::ptr_eq(&a, &b));
    key.start = 1.0;
    let c = cached_audio_with(&key, &pcm, |_, _, _| {
        Ok(Source::Pcm(vec![[1.0, 1.0]; 32].into()))
    })
    .unwrap()
    .unwrap();
    let Source::Pcm(c) = c else {
        panic!("expected PCM");
    };
    assert!(!Arc::ptr_eq(&a, &c));
    key.enabled = false;
    assert!(
        cached_audio_with(&key, &pcm, |_, _, _| panic!(
            "disabled preview must not decode"
        ))
        .unwrap()
        .is_none()
    );
}
fn pam(w: usize, h: usize) -> Vec<u8> {
    let mut data =
        format!("P7\nWIDTH {w}\nHEIGHT {h}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n")
            .into_bytes();
    data.extend(std::iter::repeat_n(127, w * h * 4));
    data
}
#[test]
fn artwork_dimensions_and_alpha_are_preserved() {
    for (w, h) in [(640, 100), (400, 400), (200, 600), (1024, 768)] {
        let art = parse_artwork(pam(w, h)).unwrap();
        assert_eq!(art.size, [w, h]);
        assert_eq!(art.rgba.len(), w * h * 4);
        assert!(art.rgba.iter().all(|&v| v == 127));
        for width in [180.0, 384.0, 500.5, 720.0] {
            let shown = artwork_size(art.size, width);
            assert_eq!(shown.x, width);
            assert!((shown.y / width - h as f32 / w as f32).abs() < 0.00001);
        }
    }
}
#[test]
fn malformed_artwork_is_rejected() {
    assert!(parse_artwork(vec![]).is_err());
    assert!(parse_artwork(pam(0, 10)).is_err());
    assert!(parse_artwork(pam(1025, 1)).is_err());
    let mut truncated = pam(2, 2);
    truncated.pop();
    assert!(parse_artwork(truncated).is_err());
}
