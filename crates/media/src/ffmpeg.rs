//! Resolve the external decoder independently of the current working directory.
use std::{
    env,
    ffi::OsString,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const OVERRIDE: &str = "QUATRILL_FFMPEG";
const FFMPEG_BIN: &str = if cfg!(windows) {
    "ffmpeg.exe"
} else {
    "ffmpeg"
};

fn resolve(override_path: Option<OsString>, executable: &Path) -> Result<PathBuf, String> {
    if let Some(value) = override_path {
        let path = PathBuf::from(value);
        if !path.is_absolute() {
            return Err(format!("{OVERRIDE} must be an absolute executable path"));
        }
        // Even a missing explicit path is authoritative. The spawn error must
        // reach the caller rather than falling through to a different decoder.
        return Ok(path);
    }
    #[cfg(windows)]
    if let Some(dir) = executable.parent() {
        let adjacent = dir.join(FFMPEG_BIN);
        match fs::symlink_metadata(&adjacent) {
            Ok(_) => return Ok(adjacent),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(format!("inspect {}: {e}", adjacent.display())),
        }
    }
    // Only the installed bin/libexec layout has a private decoder. Cargo's
    // target/release and target/debug directories use the system decoder.
    if let Some(prefix) = executable
        .parent()
        .filter(|p| p.ends_with("bin"))
        .and_then(Path::parent)
    {
        let bundled = prefix.join("libexec").join("quatrill").join(FFMPEG_BIN);
        match fs::symlink_metadata(&bundled) {
            Ok(_) => return Ok(bundled),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(format!("inspect {}: {e}", bundled.display())),
        }
    }
    Ok(PathBuf::from(FFMPEG_BIN))
}

/// All audio, video and artwork decoders share this policy. No shell, global
/// PATH changes, compile-time paths or per-decode version probes.
pub fn command() -> Result<Command, String> {
    let override_path = env::var_os(OVERRIDE);
    let executable = if override_path.is_some() {
        PathBuf::new()
    } else {
        env::current_exe().map_err(|e| format!("locate Quatrill executable: {e}"))?
    };
    let cmd = Command::new(resolve(override_path, &executable)?);
    #[cfg(windows)]
    let cmd = {
        use std::os::windows::process::CommandExt;
        let mut cmd = cmd;
        // CREATE_NO_WINDOW: avoid flashing a console window when decoding media.
        cmd.creation_flags(0x0800_0000);
        cmd
    };
    Ok(cmd)
}

/// A short startup availability check, not a codec/capability certification.
/// No captured pipes: a broken or hanging program cannot block a pipe reader.
pub fn probe() -> Result<(), String> {
    check(command()?.arg("-version"), Duration::from_secs(2))
}

fn check(cmd: &mut Command, timeout: Duration) -> Result<(), String> {
    let program = PathBuf::from(cmd.get_program());
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("start {}: {e}", program.display()))?;
    let start = Instant::now();
    let result = loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => return Err(format!("{}: {status}", program.display())),
            Ok(None) if start.elapsed() < timeout => thread::sleep(Duration::from_millis(5)),
            Ok(None) => break Err(format!("{}: version check timed out", program.display())),
            Err(e) => break Err(format!("wait for {}: {e}", program.display())),
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    result
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::test_temp_dir::TempDir;

    #[test]
    fn installed_layout_and_explicit_override() {
        let dir = TempDir::new("ffmpeg-resolution");
        let prefix = dir.path().join("App Dir/usr");
        let executable = prefix.join("bin/quatrill");
        let bundled = prefix.join("libexec/quatrill/ffmpeg");
        assert_eq!(resolve(None, &executable).unwrap(), Path::new("ffmpeg"));
        fs::create_dir_all(bundled.parent().unwrap()).unwrap();
        fs::write(&bundled, b"not executable").unwrap();
        assert_eq!(resolve(None, &executable).unwrap(), bundled);
        let explicit = dir.path().join("custom decoder/ffmpeg");
        assert_eq!(
            resolve(Some(explicit.clone().into_os_string()), &executable).unwrap(),
            explicit
        );
        fs::create_dir_all(explicit.parent().unwrap()).unwrap();
        // A renamed BusyBox applet dispatches by argv[0], unlike GNU true.
        // Use a standalone executable fixture so the symlink works on both.
        use std::os::unix::fs::PermissionsExt;
        let stub = dir.path().join("decoder-stub");
        fs::write(&stub, b"#!/bin/sh\nexit 0\n").unwrap();
        fs::set_permissions(&stub, fs::Permissions::from_mode(0o700)).unwrap();
        std::os::unix::fs::symlink(&stub, &explicit).unwrap();
        let chosen = resolve(Some(explicit.into_os_string()), &executable).unwrap();
        check(&mut Command::new(chosen), Duration::from_secs(1)).unwrap();
        for invalid in ["", "ffmpeg", "./ffmpeg"] {
            assert!(resolve(Some(invalid.into()), &executable).is_err());
        }
        assert_eq!(
            resolve(None, &prefix.join("target/release/quatrill")).unwrap(),
            Path::new("ffmpeg")
        );
        fs::remove_file(&bundled).unwrap();
        std::os::unix::fs::symlink(dir.path().join("missing"), &bundled).unwrap();
        // A broken installed symlink is an error at spawn, not a fallback.
        assert_eq!(resolve(None, &executable).unwrap(), bundled);
        assert!(check(&mut Command::new(bundled), Duration::from_secs(1)).is_err());
    }

    #[test]
    fn probe_handles_success_failure_and_timeout() {
        let timeout = Duration::from_secs(1);
        assert!(check(&mut Command::new("true"), timeout).is_ok());
        assert!(check(&mut Command::new("false"), timeout).is_err());
        let dir = TempDir::new("ffmpeg-probe");
        assert!(check(&mut Command::new(dir.path().join("missing")), timeout).is_err());
        assert!(
            check(Command::new("sleep").arg("30"), Duration::from_millis(30))
                .unwrap_err()
                .contains("timed out")
        );
    }
}
