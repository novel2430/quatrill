//! Finite FFmpeg jobs: a supervisor owns the child, a reader owns its pipe.
//! Cancellation and deadlines kill/reap the child even while stdout is blocked.
use std::{
    io::{self, Read},
    process::{ChildStdout, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

pub fn check_cancel(stop: &AtomicBool) -> Result<(), String> {
    if stop.load(Ordering::Relaxed) {
        Err("media decode cancelled".into())
    } else {
        Ok(())
    }
}

pub fn read_process<T: Send + 'static>(
    cmd: &mut Command,
    stop: &AtomicBool,
    timeout: Duration,
    read: impl FnOnce(ChildStdout) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    check_cancel(stop)?;
    let program = cmd.get_program().to_owned();
    let mut child = cmd
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("start decoder {program:?}: {e}"))?;
    let stdout = match child.stdout.take() {
        Some(pipe) => pipe,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("missing decoder stdout".into());
        }
    };
    let reader = match thread::Builder::new()
        .name("quatrill-media-read".into())
        .spawn(move || read(stdout))
    {
        Ok(reader) => reader,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(e.to_string());
        }
    };
    let start = Instant::now();
    let mut status = None;
    let mut output = None;
    let mut reader = Some(reader);
    let result = loop {
        if let Err(e) = check_cancel(stop) {
            break Err(e);
        }
        if start.elapsed() >= timeout {
            break Err("media decode timed out".into());
        }
        if reader.as_ref().is_some_and(|r| r.is_finished()) {
            match reader.take().unwrap().join() {
                Ok(Ok(value)) => output = Some(value),
                Ok(Err(e)) => break Err(e),
                Err(_) => break Err("decoder reader panicked".into()),
            }
        }
        if status.is_none() {
            match child.try_wait() {
                Ok(Some(s)) => status = Some(s),
                Ok(None) => {}
                Err(e) => break Err(e.to_string()),
            }
        }
        if let (Some(s), Some(_)) = (&status, &output) {
            break if s.success() {
                Ok(output.take().unwrap())
            } else {
                Err(format!("decoder failed: {s}"))
            };
        }
        thread::sleep(Duration::from_millis(5));
    };
    // On failure, release a reader blocked in read() before joining it. FFmpeg
    // is invoked directly (no shell or subprocess that inherits the pipe).
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Some(reader) = reader {
        let _ = reader.join();
    }
    result
}

pub fn read_bounded(
    cmd: &mut Command,
    stop: &AtomicBool,
    timeout: Duration,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    read_process(cmd, stop, timeout, move |stdout| {
        let mut bytes = Vec::new();
        stdout
            .take(max_bytes as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e: io::Error| e.to_string())?;
        if bytes.len() > max_bytes {
            return Err("decoded output exceeds byte limit".into());
        }
        Ok(bytes)
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn cancellation_before_spawn() {
        let stop = AtomicBool::new(true);
        let e = read_bounded(
            &mut Command::new("nonexistent-quatrill-test-program"),
            &stop,
            Duration::from_secs(1),
            16,
        )
        .unwrap_err();
        assert!(e.contains("cancelled"));
    }
    #[test]
    fn blocked_child_is_cancelled_or_timed_out() {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let cancel = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            flag.store(true, Ordering::Relaxed);
        });
        let e = read_bounded(
            Command::new("sleep").arg("30"),
            &stop,
            Duration::from_secs(2),
            16,
        )
        .unwrap_err();
        cancel.join().unwrap();
        assert!(e.contains("cancelled"));
        let e = read_bounded(
            Command::new("sleep").arg("30"),
            &AtomicBool::new(false),
            Duration::from_millis(30),
            16,
        )
        .unwrap_err();
        assert!(e.contains("timed out"));
    }
    #[test]
    fn output_is_bounded_and_success_is_returned() {
        let stop = AtomicBool::new(false);
        assert_eq!(
            read_bounded(
                Command::new("printf").arg("abc"),
                &stop,
                Duration::from_secs(2),
                3
            )
            .unwrap()
            .as_slice(),
            b"abc"
        );
        assert!(
            read_bounded(
                Command::new("printf").arg("abcd"),
                &stop,
                Duration::from_secs(2),
                3
            )
            .unwrap_err()
            .contains("byte limit")
        );
    }
}
