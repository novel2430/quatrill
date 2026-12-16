//! Platform-independent input bookkeeping and rendering test helpers.
//! No scoring, song timing, or real gameplay judgment in R01.

#[derive(Debug, Clone, Copy, Default)]
pub struct Lane {
    pub down: bool,
    pub presses: u64,
    pub last_press_ns: Option<u64>,
}

#[derive(Debug, Default)]
pub struct LaneState(pub [Lane; 4]);

impl LaneState {
    /// Returns true only for a new physical down edge.
    pub fn press(&mut self, lane: usize, timestamp_ns: u64) -> bool {
        let Some(state) = self.0.get_mut(lane) else {
            return false;
        };
        if state.down {
            return false;
        }
        state.down = true;
        state.presses += 1;
        state.last_press_ns = Some(timestamp_ns);
        true
    }
    pub fn release(&mut self, lane: usize) {
        if let Some(state) = self.0.get_mut(lane) {
            state.down = false;
        }
    }
    pub fn clear(&mut self) {
        for lane in &mut self.0 {
            lane.down = false;
            lane.last_press_ns = None;
        }
    }
}

/// A time-based visual envelope, independent of rendering frame count.
pub fn pulse(now_ns: u64, hit_ns: Option<u64>, duration_ms: f32) -> f32 {
    let Some(hit) = hit_ns else { return 0.0 };
    if !duration_ms.is_finite() || duration_ms <= 0.0 {
        return 0.0;
    }
    let age = now_ns.saturating_sub(hit) as f64 / 1_000_000.0;
    let p = (1.0 - age / duration_ms as f64).clamp(0.0, 1.0) as f32;
    p * p
}

pub fn note_y(receptor: f32, until_seconds: f64, pixels_per_second: f32, reverse: bool) -> f32 {
    receptor + (if reverse { -1.0 } else { 1.0 }) * until_seconds as f32 * pixels_per_second
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edges_and_chords() {
        let mut s = LaneState::default();
        for i in 0..4 {
            assert!(s.press(i, 100));
        }
        assert!(!s.press(0, 101));
        assert_eq!(s.0[0].presses, 1);
        s.release(0);
        assert!(s.press(0, 200));
        assert_eq!(s.0[0].last_press_ns, Some(200));
        s.clear();
        assert!(s.0.iter().all(|x| !x.down && x.last_press_ns.is_none()));
        assert!(!s.press(4, 0));
    }
    #[test]
    fn time_based_pulse() {
        assert_eq!(pulse(10, Some(10), 100.0), 1.0);
        assert_eq!(pulse(50_000_000, Some(0), 100.0), 0.25);
        assert_eq!(pulse(100_000_000, Some(0), 100.0), 0.0);
        assert_eq!(pulse(0, None, 100.0), 0.0);
    }
    #[test]
    fn positions() {
        assert_eq!(note_y(100.0, 0.5, 600.0, false), 400.0);
        assert_eq!(note_y(700.0, 0.5, 600.0, true), 400.0);
        assert_eq!(note_y(100.0, 0.0, 600.0, false), 100.0);
    }
}

pub mod chart;

pub mod judgment;

pub mod autoplay;

pub mod patterns;
