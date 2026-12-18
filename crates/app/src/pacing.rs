//! Absolute-deadline CPU limiter. VSync-only and unlimited sessions do not wait here.
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Pacer {
    fps: u32,
    next: Option<Instant>,
}

impl Pacer {
    pub fn reset(&mut self) {
        self.next = None;
    }

    // Pure scheduling logic, separated from the OS wait for deterministic tests.
    fn deadline(&mut self, start: Instant, now: Instant, fps: u32) -> Option<Instant> {
        if fps == 0 {
            self.reset();
            self.fps = 0;
            return None;
        }
        let period = Duration::from_secs_f64(1.0 / f64::from(fps));
        if self.fps != fps {
            self.reset();
            self.fps = fps;
        }
        let target = self.next.unwrap_or(start + period);
        // Never accumulate a debt of missed deadlines or render catch-up bursts.
        // Ordinary sleep overshoot is absorbed by the next absolute deadline.
        if target <= now {
            self.reset();
            return None;
        }
        self.next = Some(target + period);
        Some(target)
    }

    pub fn wait(&mut self, start: Instant, fps: u32) {
        let Some(target) = self.deadline(start, Instant::now(), fps) else {
            return;
        };
        // Short final spin reduces scheduler granularity without busy-waiting
        // for the entire frame. The OS can still preempt us at any time.
        let spin = Duration::from_micros(150);
        loop {
            let remaining = target.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            if remaining > spin {
                std::thread::sleep(remaining - spin);
            } else {
                std::hint::spin_loop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deadline_does_not_drift_with_small_oversleep() {
        let mut p = Pacer::default();
        let t = Instant::now();
        let ms = Duration::from_millis;
        assert_eq!(p.deadline(t, t + ms(2), 100), Some(t + ms(10)));
        assert_eq!(p.deadline(t + ms(11), t + ms(13), 100), Some(t + ms(20)));
    }
    #[test]
    fn overruns_reset_without_catchup() {
        let mut p = Pacer::default();
        let t = Instant::now();
        let ms = Duration::from_millis;
        assert_eq!(p.deadline(t, t, 100), Some(t + ms(10)));
        assert_eq!(p.deadline(t + ms(10), t + ms(45), 100), None);
        assert_eq!(p.deadline(t + ms(45), t + ms(46), 100), Some(t + ms(55)));
    }
    #[test]
    fn mode_changes_and_idle_reset() {
        let mut p = Pacer::default();
        let t = Instant::now();
        let ms = Duration::from_millis;
        assert_eq!(p.deadline(t, t, 100), Some(t + ms(10)));
        assert_eq!(p.deadline(t + ms(10), t + ms(10), 50), Some(t + ms(30)));
        assert_eq!(p.deadline(t + ms(30), t + ms(30), 0), None);
        assert_eq!(p.deadline(t + ms(40), t + ms(40), 50), Some(t + ms(60)));
        p.reset();
        assert_eq!(p.deadline(t + ms(90), t + ms(90), 50), Some(t + ms(110)));
    }
}
