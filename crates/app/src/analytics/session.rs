use crate::{game::Game, scores::Store, ui::gameplay::Transport};
use quatrill_content::library::ChartEntry;
use quatrill_core::judgment::Score;
use quatrill_media::Audio;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{SystemTime, UNIX_EPOCH},
};

const CHECKPOINT_NS: u64 = 30_000_000_000;
static SEQUENCE: AtomicU64 = AtomicU64::new(0);
pub(crate) fn unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    InProgress,
    Completed,
    Retried,
    Abandoned,
    Interrupted,
}
impl Outcome {
    pub(crate) fn text(self) -> &'static str {
        match self {
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::Retried => "retried",
            Self::Abandoned => "abandoned",
            Self::Interrupted => "interrupted",
        }
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Metadata {
    pub chart_id: String,
    pub title: String,
    pub artist: String,
    pub difficulty: String,
    pub pack: String,
    pub rate: f64,
    pub msd: Option<f64>,
    pub chart_duration_ms: i64,
}
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Counts {
    pub heads: u64,
    pub total: u64,
    pub combo: u64,
    pub judgments: [u64; 6],
}
impl From<&Score> for Counts {
    fn from(s: &Score) -> Self {
        Self {
            heads: s.judged_heads,
            total: s.total_heads,
            combo: s.max_combo,
            judgments: s.counts,
        }
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Attempt {
    pub key: String,
    pub owner: String,
    pub meta: Metadata,
    pub started_at_ms: i64,
    pub updated_at_ms: i64,
    pub active_ns: u64,
    pub paused_ns: u64,
    pub elapsed_ns: u64,
    pub counts: Counts,
    pub outcome: Outcome,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Active,
    Paused,
    Waiting,
}
struct Live {
    attempt: Attempt,
    epoch: u64,
    last_ns: u64,
    phase: Phase,
    checkpoint_ns: Option<u64>,
}
impl Live {
    fn advance(&mut self, now: u64, phase: Phase, counts: Counts) {
        let delta = now.saturating_sub(self.last_ns);
        self.last_ns = self.last_ns.max(now);
        self.attempt.elapsed_ns = self.attempt.elapsed_ns.saturating_add(delta);
        match self.phase {
            Phase::Active => self.attempt.active_ns = self.attempt.active_ns.saturating_add(delta),
            Phase::Paused => self.attempt.paused_ns = self.attempt.paused_ns.saturating_add(delta),
            Phase::Waiting => {}
        }
        self.phase = phase;
        self.attempt.counts = counts;
    }
    fn finish(mut self, outcome: Outcome) -> Attempt {
        self.attempt.outcome = outcome;
        self.attempt.updated_at_ms = unix_ms().max(self.attempt.started_at_ms);
        self.attempt
    }
}
/// Only periodic snapshots are asynchronous. Final writes happen at attempt
/// boundaries; a late queued checkpoint cannot overwrite a terminal record.
struct Writer {
    tx: Option<SyncSender<Attempt>>,
    join: Option<JoinHandle<()>>,
}
impl Writer {
    fn new(path: PathBuf) -> Option<Self> {
        let (tx, rx) = mpsc::sync_channel::<Attempt>(4);
        let join = thread::Builder::new()
            .name("analytics-checkpoints".into())
            .spawn(move || {
                let conn = match rusqlite::Connection::open(path).and_then(|c| {
                    c.busy_timeout(std::time::Duration::from_millis(500))?;
                    c.execute_batch("PRAGMA synchronous=FULL;")?;
                    Ok(c)
                }) {
                    Ok(c) => c,
                    Err(e) => {
                        eprintln!("Analytics checkpoint connection: {e}");
                        return;
                    }
                };
                while let Ok(a) = rx.recv() {
                    if let Err(e) = super::write(&conn, &a, None) {
                        eprintln!("Analytics checkpoint: {e}");
                    }
                }
            })
            .map_err(|e| eprintln!("Analytics checkpoint worker: {e}"))
            .ok()?;
        Some(Self {
            tx: Some(tx),
            join: Some(join),
        })
    }
    fn checkpoint(&self, a: Attempt) -> bool {
        self.tx.as_ref().is_some_and(|tx| tx.try_send(a).is_ok())
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        drop(self.tx.take());
        if let Some(join) = self.join.take() {
            if join.join().is_err() {
                eprintln!("Analytics checkpoint worker panicked");
            }
        }
    }
}

pub struct Tracker {
    meta: Metadata,
    owner: String,
    live: Option<Live>,
    writer: Option<Writer>,
}
impl Tracker {
    pub fn new(c: &ChartEntry, rate: f64, msd: Option<f32>, path: PathBuf) -> Self {
        let owner = super::storage::owner();
        Self {
            meta: Metadata {
                chart_id: c.chart_id.clone(),
                title: c.title.clone(),
                artist: c.artist.clone(),
                difficulty: c.difficulty.clone(),
                pack: c.pack.clone(),
                rate,
                msd: msd.map(f64::from).filter(|x| x.is_finite()),
                chart_duration_ms: c.duration_us.max(0) / 1000,
            },
            owner,
            live: None,
            writer: Writer::new(path),
        }
    }
    pub fn poll(
        &mut self,
        j: &Game,
        audio: &Audio,
        transport: Transport,
        focused: bool,
        now: u64,
        store: &mut Store,
    ) {
        if j.assisted() {
            return;
        }
        let epoch = j.attempt_epoch();
        let position = audio.position_at(now);
        let counts = Counts::from(&j.engine.score);
        // Retry queues a restart while the old engine is still intact. Close
        // before sync() can replace the score with a fresh engine.
        if j.restart_pending {
            if let Some(mut live) = self.live.take() {
                live.advance(now, Phase::Waiting, counts);
                store.persist_attempt(&live.finish(Outcome::Retried));
            }
            return;
        }
        if self.live.as_ref().is_some_and(|l| Some(l.epoch) != epoch) {
            if let Some(live) = self.live.take() {
                store.persist_attempt(&live.finish(Outcome::Interrupted));
            }
        }
        let phase = if !j.complete
            && focused
            && transport.accepts_input()
            && position.is_some_and(|(_, e, p)| p && Some(e) == epoch)
        {
            Phase::Active
        } else if matches!(
            transport,
            Transport::Pausing
                | Transport::Paused
                | Transport::Countdown { .. }
                | Transport::Resuming
        ) {
            Phase::Paused
        } else {
            Phase::Waiting
        };
        if self.live.is_none() && phase == Phase::Active {
            let Some(epoch) = epoch else {
                return;
            };
            let wall = unix_ms();
            let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let attempt = Attempt {
                key: format!("{}:{wall}:{seq}", self.owner),
                owner: self.owner.clone(),
                meta: self.meta.clone(),
                started_at_ms: wall,
                updated_at_ms: wall,
                active_ns: 0,
                paused_ns: 0,
                elapsed_ns: 0,
                counts,
                outcome: Outcome::InProgress,
            };
            self.live = Some(Live {
                attempt,
                epoch,
                last_ns: now,
                phase,
                checkpoint_ns: None,
            });
        }
        if let Some(live) = self.live.as_mut() {
            live.advance(now, phase, counts);
            if !j.complete
                && live
                    .checkpoint_ns
                    .is_none_or(|at| now.saturating_sub(at) >= CHECKPOINT_NS)
            {
                live.attempt.updated_at_ms = unix_ms().max(live.attempt.started_at_ms);
                // Bounded queue; on saturation skip this snapshot, retry next
                // interval. Terminal snapshots always use the foreground store.
                if let Some(writer) = self.writer.as_ref() {
                    if !writer.checkpoint(live.attempt.clone()) {
                        eprintln!(
                            "Analytics checkpoint queue unavailable; next scheduled checkpoint or terminal save will retry"
                        );
                    }
                }
                live.checkpoint_ns = Some(now);
            }
        }
    }
    pub(crate) fn completed(&mut self) -> Option<Attempt> {
        self.live.take().map(|l| l.finish(Outcome::Completed))
    }
    pub fn end(&mut self, outcome: Outcome, store: &mut Store) {
        if let Some(live) = self.live.take() {
            store.persist_attempt(&live.finish(outcome));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monotonic_active_paused_waiting_and_sub_ms_remainders() {
        let meta = Metadata {
            chart_id: "a".into(),
            title: "".into(),
            artist: "".into(),
            difficulty: "".into(),
            pack: "".into(),
            rate: 1.5,
            msd: None,
            chart_duration_ms: 10000,
        };
        let attempt = Attempt {
            key: "a".into(),
            owner: "test".into(),
            meta,
            started_at_ms: 0,
            updated_at_ms: 0,
            active_ns: 0,
            paused_ns: 0,
            elapsed_ns: 0,
            counts: Counts::default(),
            outcome: Outcome::InProgress,
        };
        let mut l = Live {
            attempt,
            epoch: 1,
            last_ns: 0,
            phase: Phase::Active,
            checkpoint_ns: None,
        };
        for (t, p) in [
            (400_000, Phase::Active),
            (1_200_000, Phase::Paused),
            (2_001_200_000, Phase::Waiting),
            (3_001_200_000, Phase::Active),
            (4_001_200_000, Phase::Waiting),
        ] {
            l.advance(t, p, Counts::default());
        }
        l.advance(1, Phase::Waiting, Counts::default());
        assert_eq!(l.attempt.active_ns, 1_001_200_000);
        assert_eq!(l.attempt.paused_ns, 2_000_000_000);
        assert_eq!(l.attempt.elapsed_ns, 4_001_200_000);
    }
}
