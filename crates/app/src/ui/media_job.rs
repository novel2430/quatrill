//! Finite media jobs owned by activities; cancelled workers transfer only their
//! join handle to the browse media scope. No worker or audio callback sees it.
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread::{self, JoinHandle},
};

#[derive(Clone, Default)]
pub(super) struct Reaper(Rc<RefCell<Retired>>);
#[derive(Default)]
struct Retired(Vec<JoinHandle<()>>);
impl Retired {
    fn join_all(&mut self) {
        for h in self.0.drain(..) {
            if h.join().is_err() {
                eprintln!("Media worker panicked during cleanup");
            }
        }
    }
}
impl Drop for Retired {
    fn drop(&mut self) {
        self.join_all();
    }
}
impl Reaper {
    pub(super) fn poll(&self) {
        let mut jobs = self.0.borrow_mut();
        let mut i = 0;
        while i < jobs.0.len() {
            if jobs.0[i].is_finished() {
                let h = jobs.0.swap_remove(i);
                if h.join().is_err() {
                    eprintln!("Retired media worker panicked");
                }
            } else {
                i += 1;
            }
        }
    }
    pub(super) fn shutdown(&self) {
        self.0.borrow_mut().join_all();
    }
}

pub(super) struct Job<T> {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
    result: Receiver<T>,
    reaper: Reaper,
}
impl<T: Send + 'static> Job<T> {
    pub(super) fn spawn(
        reaper: &Reaper,
        name: &str,
        work: impl FnOnce(&AtomicBool) -> T + Send + 'static,
    ) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let (tx, result) = mpsc::channel();
        let handle = thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let _ = tx.send(work(&flag));
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            stop,
            handle: Some(handle),
            result,
            reaper: reaper.clone(),
        })
    }
    pub(super) fn poll(&mut self) -> Option<Result<T, String>> {
        if !self.handle.as_ref()?.is_finished() {
            return None;
        }
        let joined = self.handle.take().unwrap().join();
        Some(if joined.is_err() {
            Err("media worker panicked".into())
        } else {
            self.result
                .try_recv()
                .map_err(|_| "media worker returned no result".into())
        })
    }
}
impl<T> Job<T> {
    pub(super) fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.cancel();
        if let Some(handle) = self.handle.take() {
            self.reaper.0.borrow_mut().0.push(handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_retires_running_work_without_waiting() {
        let reaper = Reaper::default();
        let (started_tx, started) = mpsc::channel();
        let (release_tx, release) = mpsc::channel();
        let (done_tx, done) = mpsc::channel();
        let mut job = Job::spawn(&reaper, "test-media", move |stop| {
            started_tx.send(()).unwrap();
            release.recv().unwrap();
            done_tx.send(stop.load(Ordering::Relaxed)).unwrap();
        })
        .unwrap();
        started.recv().unwrap();
        job.cancel();
        assert!(job.poll().is_none());
        drop(job);
        reaper.poll();
        assert_eq!(reaper.0.borrow().0.len(), 1);
        release_tx.send(()).unwrap();
        reaper.shutdown();
        assert!(done.recv().unwrap());
        assert!(reaper.0.borrow().0.is_empty());
    }
}
