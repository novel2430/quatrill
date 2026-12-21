use super::*;
use crate::{
    replay,
    session::request::{PlayMode, Presentation, SessionRequest, SessionSource},
    ui::gameplay::Options,
};
use std::ffi::OsString;
fn command(args: &[&str]) -> Result<Command, String> {
    parse(args.iter().map(|&s| OsString::from(s)))
}
fn direct(args: &[&str]) -> SessionRequest {
    match command(args).unwrap() {
        Command::Launch(LaunchRequest::Direct(r)) => r,
        _ => panic!("expected direct session"),
    }
}
#[test]
fn library_defaults_and_overrides() {
    assert!(
        matches!(command(&[]).unwrap(),Command::Launch(LaunchRequest::Library(r)) if r.songs.is_empty()&&r.presentation==Presentation::default())
    );
    let Command::Launch(LaunchRequest::Library(r)) = command(&[
        "--songs",
        "a",
        "--songs",
        "b",
        "--library-db",
        "db",
        "--fps",
        "144",
        "--no-vsync",
    ])
    .unwrap() else {
        panic!()
    };
    assert_eq!(r.songs, vec![PathBuf::from("a"), PathBuf::from("b")]);
    assert_eq!(r.library_db, Some(PathBuf::from("db")));
    assert_eq!(
        r.presentation,
        Presentation {
            vsync: Some(false),
            fps: Some(144)
        }
    );
}
#[test]
fn play_and_capture_share_request() {
    let play = direct(&[
        "play",
        "song.sm",
        "--chart",
        "2",
        "--rate",
        "1.2",
        "--autoplay",
        "--offset-ms",
        "-20",
        "--buffer",
        "128",
    ]);
    let cap = direct(&[
        "dev",
        "capture",
        "gameplay",
        "song.sm",
        "--chart",
        "2",
        "--rate",
        "1.2",
        "--autoplay",
        "--offset-ms",
        "-20",
        "--buffer",
        "128",
        "--output",
        "out",
        "--seconds",
        "20",
        "--capture-options",
        "config.toml",
    ]);
    for r in [&play, &cap] {
        assert_eq!(r.chart_path(), Some(std::path::Path::new("song.sm")));
        assert_eq!(r.chart_index(), 2);
        assert_eq!(r.effective_rate(), 1.2);
        assert_eq!(r.effective_offset(), -20.0);
        assert_eq!(r.buffer, Some(128));
        assert!(r.production() && r.audio_enabled());
        assert!(matches!(&r.mode, PlayMode::Autoplay));
    }
    assert!(play.capture.output.is_none());
    assert_eq!(cap.capture.output, Some(PathBuf::from("out")));
    assert_eq!(cap.capture.seconds, Some(20.0));
    assert_eq!(cap.capture.options, Some(PathBuf::from("config.toml")));
}
#[test]
fn charts_and_analytics_are_headless() {
    assert!(
        matches!(command(&["charts","x.ssc"]).unwrap(),Command::Charts(p) if p.as_path()==std::path::Path::new("x.ssc"))
    );
    for (kind, name) in [
        (Summary::Activity, "activity"),
        (Summary::Patterns, "patterns"),
        (Summary::Timing, "timing"),
        (Summary::Progression, "progression"),
    ] {
        assert!(
            matches!(command(&["analytics","summary",name]).unwrap(),Command::Analytics(AnalyticsCommand::Summary(k,None)) if k==kind)
        );
    }
    for (kind, name) in [
        (Backfill::Patterns, "patterns"),
        (Backfill::Timing, "timing"),
        (Backfill::All, "all"),
    ] {
        assert!(
            matches!(command(&["analytics","backfill",name,"--library-db","db"]).unwrap(),Command::Analytics(AnalyticsCommand::Backfill(k,Some(p))) if k==kind&&p.as_path()==std::path::Path::new("db"))
        );
    }
}
#[test]
fn explicit_lab_and_capture_modes() {
    let r = direct(&["dev", "lab", "--idle"]);
    assert!(r.idle() && !r.audio_enabled() && !r.production());
    let r = direct(&["dev", "lab", "--simfile", "chart.sm", "--chart", "3"]);
    assert!(matches!(
        &r.source,
        SessionSource::Chart {
            diagnostic: true,
            index: 3,
            ..
        }
    ));
    assert!(!r.production() && r.audio_enabled());
    let r = direct(&[
        "dev", "capture", "renderer", "--output", "r", "--fps", "120",
    ]);
    assert!(!r.audio_enabled() && !r.production());
    let r = direct(&[
        "dev", "capture", "audio", "--output", "a", "--buffer", "256",
    ]);
    assert!(r.audio_enabled() && !r.production());
    assert_eq!(r.buffer, Some(256));
    let r = direct(&["dev", "lab", "--music", "song.wav", "--rate", "0.8"]);
    assert!(r.audio_enabled());
    assert_eq!(r.rate, 0.8);
}
#[test]
fn invalid_combinations_do_not_dispatch() {
    for args in [
        &["--buffer", "128"][..],
        &["--rate", "1"],
        &["--simfile", "x"],
        &["--lab"],
        &["unknown"],
        &["play"],
        &["charts", "x", "--fps", "120"],
        &["play", "x", "--songs", "p"],
        &["play", "x", "--fps", "120", "--fps", "120"],
        &["--vsync", "--no-vsync"],
        &["--songs", "--fps", "120"],
        &["play", "x", "--rate", "NaN"],
        &["play", "x", "--rate", "2.1"],
        &["play", "x", "--fps", "1001"],
        &["play", "x", "--buffer", "31"],
        &["play", "x", "--offset-ms", "501"],
        &["play", "x", "--xmod", "inf"],
        &["dev", "capture", "renderer"],
        &[
            "dev",
            "capture",
            "renderer",
            "--output",
            "x",
            "--seconds",
            "0",
        ],
        &["dev", "capture", "renderer", "--output", "x", "--autoplay"],
        &[
            "dev",
            "capture",
            "gameplay",
            "x",
            "--output",
            "y",
            "--capture-options",
            "cfg",
        ],
        &["dev", "lab", "--idle", "--simfile", "x"],
        &["dev", "lab", "--chart", "0"],
        &["dev", "lab", "--buffer", "128"],
        &["analytics", "summary", "patterns", "--library-db", "x"],
        &["analytics", "backfill", "progression"],
        &["analytics", "summary", "activity", "timing"],
        &["--version", "--fps", "120"],
    ] {
        assert!(command(args).is_err(), "accepted {args:?}");
    }
}
#[test]
fn help_and_version_are_explicit() {
    for (args, topic) in [
        (&["--help"][..], Topic::Root),
        (&["play", "-h"], Topic::Play),
        (&["charts", "--help"], Topic::Charts),
        (&["analytics", "--help"], Topic::Analytics),
        (&["analytics", "summary", "--help"], Topic::Summary),
        (&["analytics", "backfill", "--help"], Topic::Backfill),
        (&["dev", "--help"], Topic::Dev),
        (&["dev", "lab", "--help"], Topic::Lab),
        (&["dev", "capture", "--help"], Topic::Capture),
        (&["dev", "capture", "renderer", "--help"], Topic::Renderer),
        (&["dev", "capture", "gameplay", "--help"], Topic::Gameplay),
        (&["dev", "capture", "audio", "--help"], Topic::Audio),
    ] {
        assert!(matches!(command(args).unwrap(),Command::Help(t) if t==topic));
    }
    assert!(matches!(command(&["-V"]).unwrap(), Command::Version));
}
#[cfg(unix)]
#[test]
fn paths_preserve_non_utf8() {
    use std::os::unix::ffi::OsStringExt;
    let path = OsString::from_vec(b"song-\xff.sm".to_vec());
    let Command::Launch(LaunchRequest::Direct(r)) = parse(["play".into(), path.clone()]).unwrap()
    else {
        panic!()
    };
    assert_eq!(r.chart_path().unwrap().as_os_str(), path.as_os_str());
    let Command::Launch(LaunchRequest::Library(r)) =
        parse(["--songs".into(), path.clone()]).unwrap()
    else {
        panic!()
    };
    assert_eq!(r.songs[0].as_os_str(), path.as_os_str());
}
#[test]
fn default_and_cli_overrides() {
    let o = Options::default();
    assert_eq!(Presentation::default().resolve(&o), (false, 120));
    assert_eq!(
        Presentation {
            vsync: Some(true),
            fps: None
        }
        .resolve(&o),
        (true, 0)
    );
    assert_eq!(
        Presentation {
            vsync: Some(true),
            fps: Some(144)
        }
        .resolve(&o),
        (true, 144)
    );
    assert_eq!(
        Presentation {
            vsync: Some(false),
            fps: Some(0)
        }
        .resolve(&o),
        (false, 0)
    );
    let saved = Options {
        vsync: true,
        fps_limit: 0,
        ..Options::default()
    };
    assert_eq!(Presentation::default().resolve(&saved), (true, 0));
    assert_eq!(
        Presentation {
            vsync: Some(false),
            fps: None
        }
        .resolve(&saved),
        (false, 0)
    );
}
#[test]
fn replay_metadata_overrides_launch_defaults() {
    let mut request = SessionRequest::chart("song.sm".into(), 0);
    request.rate = 1.2;
    request.offset_ms = 99.0;
    request.mode = PlayMode::Replay(replay::Record {
        id: 1,
        rate: 0.8,
        offset_ms: -14.0,
        engine_version: String::new(),
        journal: None,
        inputs: String::new(),
        clears: String::new(),
        judgments: String::new(),
        accuracy: 0.0,
        points: 0.0,
        combo: 0,
        late_edges: 0,
    });
    assert_eq!(request.effective_rate(), 0.8);
    assert_eq!(request.effective_offset(), -14.0);
}

#[test]
fn global_color_is_consumed_only_at_the_boundary() {
    use crate::terminal::ColorMode;
    for (value, mode) in [
        ("auto", ColorMode::Auto),
        ("always", ColorMode::Always),
        ("never", ColorMode::Never),
    ] {
        let mut args = ["--color", value, "play", "x.sm"]
            .map(OsString::from)
            .into_iter()
            .peekable();
        assert_eq!(color_mode(&mut args).unwrap(), mode);
        assert!(matches!(
            parse(args).unwrap(),
            Command::Launch(LaunchRequest::Direct(_))
        ));
    }
    for values in [&["--color"][..], &["--color", "blue"]] {
        let mut args = values.iter().map(|&s| OsString::from(s)).peekable();
        assert!(color_mode(&mut args).is_err());
    }
    let mut args = ["charts", "--", "--color"]
        .map(OsString::from)
        .into_iter()
        .peekable();
    assert_eq!(color_mode(&mut args).unwrap(), ColorMode::Auto);
    assert!(
        matches!(parse(args).unwrap(),Command::Charts(p) if p.as_path()==std::path::Path::new("--color"))
    );
    let mut args = ["--color", "always", "--color", "never"]
        .map(OsString::from)
        .into_iter()
        .peekable();
    assert_eq!(color_mode(&mut args).unwrap(), ColorMode::Always);
    assert!(parse(args).is_err());
}

#[test]
fn unattended_is_only_timed_gameplay_autoplay_capture() {
    let cap = direct(&[
        "dev",
        "capture",
        "gameplay",
        "x",
        "--output",
        "out",
        "--seconds",
        "20",
        "--autoplay",
        "--unattended",
    ]);
    assert!(cap.capture.unattended);
    assert!(!direct(&["play", "x", "--autoplay"]).capture.unattended);
    for args in [
        &[
            "dev",
            "capture",
            "gameplay",
            "x",
            "--output",
            "out",
            "--seconds",
            "20",
            "--unattended",
        ][..],
        &[
            "dev",
            "capture",
            "gameplay",
            "x",
            "--output",
            "out",
            "--autoplay",
            "--unattended",
        ],
        &["play", "x", "--autoplay", "--unattended"],
        &[
            "dev",
            "capture",
            "renderer",
            "--output",
            "out",
            "--seconds",
            "20",
            "--unattended",
        ],
    ] {
        assert!(command(args).is_err(), "accepted {args:?}");
    }
}

#[test]
fn isolated_benchmark_commands_are_explicit_and_bounded() {
    let Command::Launch(LaunchRequest::Library(r)) =
        command(&["dev", "scenario", "workspace", "8", "12"]).unwrap()
    else {
        panic!("scenario")
    };
    let s = r.scenario.unwrap();
    assert_eq!((s.cycles, s.idle), (8, 12));
    assert_eq!(s.workspace, PathBuf::from("workspace"));
    assert!(
        matches!(command(&["dev","scale","1000","new.db"]).unwrap(),Command::Scale(1000,p) if p.as_path()==std::path::Path::new("new.db"))
    );
    for args in [
        &["dev", "scenario", "w", "51", "12"][..],
        &["dev", "scenario", "w", "8", "0"],
        &["dev", "scale", "99", "new.db"],
        &["dev", "scale", "1000"],
    ] {
        assert!(command(args).is_err());
    }
}

#[test]
fn media_check_is_headless_and_strict() {
    assert!(
        matches!(command(&["dev","media-check","my files","--expect-ffmpeg","bin/ffmpeg"]).unwrap(),
        Command::MediaCheck(dir, Some(path)) if dir == std::path::Path::new("my files") && path == std::path::Path::new("bin/ffmpeg"))
    );
    for tail in [&[][..], &["dir", "--expect-ffmpeg"], &["dir", "extra"]] {
        assert!(command(&[&["dev", "media-check"][..], tail].concat()).is_err());
    }
}
