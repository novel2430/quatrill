//! Bounded, cancellable FFmpeg background decoder. No audio or SDL work here.
use std::{
    io::{BufRead, BufReader},
    path::PathBuf,
    process::Stdio,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use crate::frame::{self, Limits, RgbaFrame};

pub const FPS: f64 = 30.0;
pub const QUEUE: usize = 3;
// Normalize source PTS and resample by timestamp, not by original frame index.
// PAM has per-frame dimensions; its CFR presentation time is index / FPS.
const SCALE: &str = "scale=w='max(1,trunc(iw*if(gt(sar,0),sar,1)*min(1,min(960/(iw*if(gt(sar,0),sar,1)),540/ih))))':h='max(1,trunc(ih*min(1,min(960/(iw*if(gt(sar,0),sar,1)),540/ih))))',setsar=1";
const VIDEO_FILTER: &str = "setpts=PTS-STARTPTS,fps=30:start_time=0,scale=w='max(1,trunc(iw*if(gt(sar,0),sar,1)*min(1,min(960/(iw*if(gt(sar,0),sar,1)),540/ih))))':h='max(1,trunc(ih*min(1,min(960/(iw*if(gt(sar,0),sar,1)),540/ih))))',setsar=1";
pub struct Frame {
    pub image: RgbaFrame,
    pub pts: f64,
}

pub struct Decoder {
    rx: Option<Receiver<Result<Frame, String>>>,
    cancel: Arc<AtomicBool>,
    supervisor: Option<JoinHandle<()>>,
}
impl Decoder {
    pub fn start(path: PathBuf, movie: bool, repeat: bool) -> Self {
        let (tx, rx) = mpsc::sync_channel(QUEUE);
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let report = tx.clone();
        let supervisor = thread::Builder::new()
            .name("quatrill-video".into())
            .spawn(move || {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let mut cmd = match crate::ffmpeg::command() {
                    Ok(cmd) => cmd,
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        return;
                    }
                };
                cmd.args([
                    "-nostdin",
                    "-hide_banner",
                    "-v",
                    "error",
                    "-threads",
                    "2",
                    "-filter_threads",
                    "1",
                ]);
                if movie && repeat {
                    cmd.args(["-stream_loop", "-1"]);
                }
                cmd.arg("-i").arg(path).args([
                    "-map",
                    "0:v:0",
                    "-an",
                    "-sn",
                    "-dn",
                    "-vf",
                    if movie { VIDEO_FILTER } else { SCALE },
                ]);
                if !movie {
                    cmd.args(["-frames:v", "1"]);
                }
                let mut child = match cmd
                    .args([
                        "-pix_fmt",
                        "rgba",
                        "-c:v",
                        "pam",
                        "-threads",
                        "1",
                        "-fps_mode",
                        "passthrough",
                        "-f",
                        "image2pipe",
                        "pipe:1",
                    ])
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = tx.send(Err(format!("start {:?}: {e}", cmd.get_program())));
                        return;
                    }
                };
                let Some(stdout) = child.stdout.take() else {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = tx.send(Err("missing video stdout".into()));
                    return;
                };
                let frames = tx.clone();
                let reader = thread::Builder::new()
                    .name("quatrill-video-read".into())
                    .spawn(move || {
                        let mut input = BufReader::new(stdout);
                        let mut index = 0u64;
                        loop {
                            match read_frame(&mut input, index as f64 / FPS) {
                                Ok(Some(frame)) => {
                                    if frames.send(Ok(frame)).is_err() {
                                        return Ok(index);
                                    }
                                    index += 1;
                                }
                                Ok(None) => return Ok(index),
                                Err(e) => return Err(e),
                            }
                        }
                    });
                let mut reader = match reader {
                    Ok(r) => Some(r),
                    Err(e) => {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = tx.send(Err(e.to_string()));
                        return;
                    }
                };
                let mut read = None;
                // Reader can block on pipe IO or the bounded channel; this supervisor
                // can always kill/reap FFmpeg after the consumer drops the Decoder.
                let status = loop {
                    if stop.load(Ordering::Relaxed) {
                        let _ = child.kill();
                        break child.wait();
                    }
                    if reader.as_ref().is_some_and(|r| r.is_finished()) {
                        let result = reader.take().unwrap().join();
                        let failed = !matches!(&result, Ok(Ok(_)));
                        read = Some(result);
                        if failed {
                            let _ = child.kill();
                            break child.wait();
                        }
                    }
                    match child.try_wait() {
                        Ok(Some(s)) => break Ok(s),
                        Ok(None) => thread::sleep(Duration::from_millis(10)),
                        Err(e) => {
                            let _ = child.kill();
                            let _ = child.wait();
                            break Err(e);
                        }
                    }
                };
                let read = match read {
                    Some(result) => result,
                    None => reader.take().unwrap().join(),
                };
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                let error = match (status, read) {
                    (Ok(s), Ok(Ok(n))) if s.success() && n > 0 => None,
                    (Ok(s), Ok(Ok(_))) => Some(format!("ffmpeg failed or empty: {s}")),
                    (_, Ok(Err(e))) => Some(e),
                    (Err(e), _) => Some(e.to_string()),
                    _ => Some("background reader failed".into()),
                };
                if let Some(e) = error {
                    let _ = tx.send(Err(e));
                }
            });
        let supervisor = match supervisor {
            Ok(h) => Some(h),
            Err(e) => {
                let _ = report.send(Err(e.to_string()));
                None
            }
        };
        Self {
            rx: Some(rx),
            cancel,
            supervisor,
        }
    }
    pub fn try_recv(&self) -> Result<Result<Frame, String>, TryRecvError> {
        self.rx.as_ref().expect("live decoder").try_recv()
    }
    /// Signal cancellation and disconnect the bounded queue before returning
    /// the reaper. The owner may poll/join it outside the frame hot path.
    pub fn retire(mut self) -> Option<JoinHandle<()>> {
        self.cancel.store(true, Ordering::Relaxed);
        drop(self.rx.take());
        self.supervisor.take()
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        // Fallback for a decoder that was never transferred to a reaper.
        // All live frame paths call retire(), which takes the handle first.
        self.cancel.store(true, Ordering::Relaxed);
        drop(self.rx.take());
        if let Some(handle) = self.supervisor.take() {
            if handle.join().is_err() {
                eprintln!("Video supervisor panicked");
            }
        }
    }
}

fn read_frame(input: &mut impl BufRead, pts: f64) -> Result<Option<Frame>, String> {
    Ok(frame::read(input, Limits::VIDEO)?.map(|image| Frame { image, pts }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_drop_disconnects_and_joins_supervisor() {
        let (tx, rx) = mpsc::sync_channel(1);
        tx.send(Err("first".into())).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let (done_tx, done) = mpsc::channel();
        let supervisor = thread::spawn(move || {
            assert!(tx.send(Err("second".into())).is_err());
            assert!(flag.load(Ordering::Relaxed));
            done_tx.send(()).unwrap();
        });
        drop(Decoder {
            rx: Some(rx),
            cancel: stop,
            supervisor: Some(supervisor),
        });
        assert!(done.try_recv().is_ok());
    }
    #[test]
    fn retirement_disconnects_full_queue_before_join() {
        let (tx, rx) = mpsc::sync_channel(1);
        tx.send(Err("first".into())).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let supervisor = thread::spawn(move || {
            assert!(tx.send(Err("second".into())).is_err());
            assert!(flag.load(Ordering::Relaxed));
        });
        let decoder = Decoder {
            rx: Some(rx),
            cancel: stop.clone(),
            supervisor: Some(supervisor),
        };
        let handle = decoder.retire().unwrap();
        assert!(stop.load(Ordering::Relaxed));
        handle.join().unwrap();
    }
    #[test]
    fn frame_header_and_bounds() {
        let mut bytes =
            b"P7\nWIDTH 2\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n".to_vec();
        bytes.extend_from_slice(&[0; 8]);
        let mut reader = std::io::Cursor::new(bytes);
        let f = read_frame(&mut reader, 0.25).unwrap().unwrap();
        assert_eq!((f.image.size, f.pts), ([2, 1], 0.25));
        assert!(read_frame(&mut reader, 0.3).unwrap().is_none());
        let mut bad =
            std::io::Cursor::new(b"P7\nWIDTH 9999\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nENDHDR\n");
        assert!(read_frame(&mut bad, 0.).is_err());
    }
}
