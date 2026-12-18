//! Headless installed-binary regression: no source tree, SDL session or real HOME.
#![cfg(unix)]

#[path = "../../../tests/support/temp_dir.rs"]
mod temp_dir;

use std::{fs, path::Path, process::Command};
use temp_dir::TempDir;

#[test]
fn relocated_cli_and_xdg_data_paths() {
    let fixture = TempDir::new("installed-cli");
    let root = fixture.path();
    let bin = root.join("installed/usr/bin/quatrill");
    fs::create_dir_all(bin.parent().unwrap()).unwrap();
    let original = Path::new(env!("CARGO_BIN_EXE_quatrill"));
    if fs::hard_link(original, &bin).is_err() {
        fs::copy(original, &bin).unwrap();
    }
    let cwd = root.join("unrelated cwd");
    fs::create_dir(&cwd).unwrap();
    let home = root.join("home");
    let data = root.join("data");
    let command = || {
        let mut cmd = Command::new(&bin);
        cmd.current_dir(&cwd)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", root.join("config"))
            .env("XDG_DATA_HOME", &data)
            .env("XDG_CACHE_HOME", root.join("cache"))
            .env("XDG_STATE_HOME", root.join("state"))
            .env("QUATRILL_FFMPEG", root.join("missing decoder"))
            .env("SDL_VIDEO_DRIVER", "quatrill-invalid")
            .env("SDL_AUDIO_DRIVER", "quatrill-invalid");
        cmd
    };
    for arg in ["--help", "--version"] {
        let output = command().arg(arg).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(!String::from_utf8_lossy(&output.stderr).contains("FFmpeg"));
    }
    assert!(!data.exists());
    let summary = |mut cmd: Command| {
        cmd.args(["analytics", "summary", "activity", "--library-db"])
            .arg(root.join("absent-library.db"))
            .output()
            .unwrap()
    };
    let mut invalid = command();
    invalid
        .env("HOME", "relative-home")
        .env("XDG_DATA_HOME", "relative-data");
    let output = summary(invalid);
    assert!(!output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("Absolute HOME or XDG_DATA_HOME"));
    assert!(!cwd.join("relative-home").exists());
    assert!(!cwd.join("relative-data").exists());

    let mut fallback = command();
    fallback.env("XDG_DATA_HOME", "relative-data");
    let output = summary(fallback);
    assert!(output.status.success(), "{output:?}");
    assert!(home.join(".local/share/quatrill/scores.db").is_file());
    assert!(!cwd.join("relative-data").exists());

    let mut explicit = command();
    explicit.env("HOME", "relative-home");
    let output = summary(explicit);
    assert!(output.status.success(), "{output:?}");
    assert!(data.join("quatrill/scores.db").is_file());
    assert!(!cwd.join("relative-home").exists());
}
