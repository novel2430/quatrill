//! Common head-level statistics. Excludes hold drops and mine penalties;
//! the authoritative full-attempt Wife3 score remains in Core.
use quatrill_core::judgment::{MISS_POINTS, wife3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct HeadStats {
    pub counts: [u64; 6],
    pub points: f64,
    pub offset_sum_ms: f64,
    pub offset_sq_ms: f64,
}
impl HeadStats {
    pub fn notes(&self) -> u64 {
        self.counts.iter().sum()
    }
    pub fn hits(&self) -> u64 {
        self.counts[..5].iter().sum()
    }
    pub fn accuracy(&self) -> Option<f64> {
        (self.notes() > 0).then(|| 100.0 * self.points / (2.0 * self.notes() as f64))
    }
    pub fn marvelous_pct(&self) -> Option<f64> {
        (self.notes() > 0).then(|| 100.0 * self.counts[0] as f64 / self.notes() as f64)
    }
    pub fn miss_pct(&self) -> Option<f64> {
        (self.notes() > 0).then(|| 100.0 * self.counts[5] as f64 / self.notes() as f64)
    }
    pub fn mean_offset_ms(&self) -> Option<f64> {
        (self.hits() > 0).then(|| self.offset_sum_ms / self.hits() as f64)
    }
    pub fn deviation_ms(&self) -> Option<f64> {
        self.mean_offset_ms().map(|m| {
            (self.offset_sq_ms / self.hits() as f64 - m * m)
                .max(0.0)
                .sqrt()
        })
    }
    pub(super) fn add(&mut self, k: usize, offset: Option<i64>) {
        self.counts[k] += 1;
        self.points += offset.map_or(MISS_POINTS, wife3);
        if let Some(us) = offset {
            let ms = us as f64 / 1000.0;
            self.offset_sum_ms += ms;
            self.offset_sq_ms += ms * ms;
        }
    }
    pub(super) fn merge(&mut self, b: &Self) {
        for (a, v) in self.counts.iter_mut().zip(b.counts) {
            *a += v;
        }
        self.points += b.points;
        self.offset_sum_ms += b.offset_sum_ms;
        self.offset_sq_ms += b.offset_sq_ms;
    }
}
