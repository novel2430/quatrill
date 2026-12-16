//! Mergeable note-weighted pattern metrics. No replay execution or database access.
use crate::analytics::attempt::{Hit, ValidatedAttempt};
use quatrill_core::chart::NoteKind;
use serde::{Deserialize, Serialize};

pub const MAX_BUCKET: u32 = 30; // [0,1), ... [29,30), [30,infinity) RPS

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Metrics {
    #[serde(flatten)]
    pub heads: crate::analytics::judgment::HeadStats,
    pub rps_sum: f64,
    pub nps_sum: f64,
}
impl Metrics {
    pub fn mean_rps(&self) -> Option<f64> {
        (self.heads.notes() > 0).then(|| self.rps_sum / self.heads.notes() as f64)
    }
    pub fn mean_nps(&self) -> Option<f64> {
        (self.heads.notes() > 0).then(|| self.nps_sum / self.heads.notes() as f64)
    }
    fn add(&mut self, event: Hit, rps: f64, nps: f64) {
        self.heads.add(event.index, event.offset);
        self.rps_sum += rps;
        self.nps_sum += nps;
    }
    pub(crate) fn merge(&mut self, b: &Self) {
        self.heads.merge(&b.heads);
        self.rps_sum += b.rps_sum;
        self.nps_sum += b.nps_sum;
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Bucket {
    pub lower_rps: u32,
    pub metrics: Metrics,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PatternStats {
    pub total: Metrics,
    pub buckets: Vec<Bucket>,
}
impl PatternStats {
    fn bucket(&mut self, k: u32) -> &mut Metrics {
        let i = match self.buckets.binary_search_by_key(&k, |b| b.lower_rps) {
            Ok(i) => i,
            Err(i) => {
                self.buckets.insert(
                    i,
                    Bucket {
                        lower_rps: k,
                        metrics: Metrics::default(),
                    },
                );
                i
            }
        };
        &mut self.buckets[i].metrics
    }
    fn add(&mut self, hit: Hit, rps: f64, nps: f64) {
        self.total.add(hit, rps, nps);
        self.bucket((rps.floor() as u32).min(MAX_BUCKET))
            .add(hit, rps, nps);
    }
    fn merge(&mut self, b: &Self) {
        self.total.merge(&b.total);
        for bucket in &b.buckets {
            self.bucket(bucket.lower_rps).merge(&bucket.metrics);
        }
    }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Special {
    pub success: u64,
    pub failure: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Stats {
    // Pattern::ALL order; special order = Hold, Roll, Mine, Lift.
    pub patterns: [PatternStats; 10],
    pub special: [Special; 4],
}
impl Stats {
    pub(crate) fn merge(&mut self, b: &Self) {
        for (a, b) in self.patterns.iter_mut().zip(&b.patterns) {
            a.merge(b);
        }
        for (a, b) in self.special.iter_mut().zip(&b.special) {
            a.success += b.success;
            a.failure += b.failure;
        }
    }
}
pub(in crate::analytics) fn analyze(attempt: &ValidatedAttempt) -> Result<Stats, String> {
    let rate = attempt.rate();
    let mut stats = Stats::default();
    for (n, ev) in attempt.notes() {
        if n.kind == NoteKind::Mine {
            let ok = ev.outcome.ok_or("Missing mine outcome")?;
            let s = &mut stats.special[2];
            if ok {
                s.success += 1
            } else {
                s.failure += 1
            }
            continue;
        }
        let hit = ev.head.ok_or("Missing head judgment")?;
        let special = match n.kind {
            NoteKind::Hold => Some((0, ev.outcome.ok_or("Missing hold outcome")?)),
            NoteKind::Roll => Some((1, ev.outcome.ok_or("Missing roll outcome")?)),
            NoteKind::Lift => Some((3, hit.index != 5)),
            _ => None,
        };
        if let Some((i, ok)) = special {
            let s = &mut stats.special[i];
            if ok { s.success += 1 } else { s.failure += 1 }
        }
        for &(p, rps, nps) in &n.speeds {
            stats.patterns[p].add(hit, rps * rate, nps * rate);
        }
    }
    Ok(stats)
}
