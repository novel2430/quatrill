//! R04/R05: bounded, time-based presentation state. Never feeds back into scoring.
use quatrill_core::judgment::Judgment;
use serde::{Deserialize, Serialize};

/// The previous full-strength visual response now sits at 65% of the slider.
pub const VISUAL_REFERENCE: f32 = 0.65;
pub fn visual_gain(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0) / VISUAL_REFERENCE
    } else {
        1.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    H0,
    H1,
    H2,
    H3,
}
impl Mode {
    pub fn visual(self) -> bool {
        self != Self::H0
    }
    pub fn audio(self) -> bool {
        matches!(self, Self::H2 | Self::H3)
    }
    pub fn dynamic(self) -> bool {
        self == Self::H3
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "H0" => Some(Self::H0),
            "H1" => Some(Self::H1),
            "H2" => Some(Self::H2),
            "H3" => Some(Self::H3),
            _ => None,
        }
    }
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
    Off,
    #[default]
    #[serde(alias = "click", alias = "digital")]
    Percussive,
}
impl Sound {
    pub fn enabled(self) -> bool {
        self != Self::Off
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Burst {
    pub at: u64,
    pub weight: f32,
    pub duration_ms: f32,
    pub mine: bool,
    pub roll: bool,
}
impl Burst {
    pub fn envelope(self, now: u64) -> f32 {
        // Preserve special-note flashes; ordinary hits hold a readable peak
        // for 24 ms even in dense streams. Density mainly trims the tail.
        let hold = if self.mine || self.roll {
            self.duration_ms * 0.08
        } else {
            24.0
        };
        let tail = self.tail(now, hold, self.duration_ms);
        tail * tail * (1.65 - 0.65 * tail)
    }
    pub fn phase(self, now: u64) -> f32 {
        (now.saturating_sub(self.at) as f32 / 1_000_000.0 / self.duration_ms).clamp(0.0, 1.0)
    }
    fn tail(self, now: u64, hold: f32, total: f32) -> f32 {
        if now < self.at {
            return 0.0;
        }
        let age = (now - self.at) as f32 / 1_000_000.0;
        (1.0 - (age - hold).max(0.0) / (total - hold)).clamp(0.0, 1.0)
    }
    /// Receptor rebound is independent of the expanding lane-local effect.
    /// Never extend beyond the burst in dense play. Mine remains a warning,
    /// and roll refresh gets a shorter, lighter rebound.
    pub fn receptor_envelope(self, now: u64) -> f32 {
        if self.mine {
            return 0.0;
        }
        let (hold, total) = if self.roll {
            (16.0, 80.0)
        } else {
            (24.0, self.duration_ms.min(130.0))
        };
        self.tail(now, hold, total).powi(2)
    }
}

/// Immediate input response, independent of judgment and visual intensity.
pub fn receptor_input(now: u64, at: Option<u64>) -> f32 {
    remaining(now, at, 70_000_000).powi(2)
}

/// Take the larger response, rather than stacking input and judged peaks.
/// At reference intensity: idle .90, empty press 1.00, full hit 1.16.
/// Higher slider values retain headroom, bounded by the existing gain cap.
pub fn receptor_scale(input: f32, hit: f32, headroom: f32) -> f32 {
    0.90 + (0.10 * input).max(0.26 * hit.min(headroom))
}
/// R05-R6-r1: two bounded, independent HUD envelopes. This is presentation
/// state only; the authoritative combo always comes from Engine::score.
#[derive(Debug, Default)]
pub struct ComboAnimation {
    count: u64,
    hit_at: Option<u64>,
    milestone_at: Option<u64>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ComboVisual {
    pub scale: f32,
    pub milestone_tint: f32,
    pub milestone_outline: f32,
}
impl ComboVisual {
    pub const REST: Self = Self {
        scale: 1.0,
        milestone_tint: 0.0,
        milestone_outline: 0.0,
    };
}
impl ComboAnimation {
    pub const PEAK_SCALE: f32 = 1.40;
    pub fn reset(&mut self, count: u64) {
        *self = Self {
            count,
            ..Self::default()
        };
    }
    /// Observe the ordered judgment stream, not the final frame total. A chord
    /// can cross a hundred, and a break followed by another hit in the same
    /// batch must still cancel the old milestone. Mirrors J4's combo rules.
    pub fn observe(&mut self, j: Judgment, now: u64) {
        match j {
            Judgment::W1 | Judgment::W2 | Judgment::W3 => {
                let previous = self.count;
                self.count = self.count.saturating_add(1);
                self.hit_at = Some(now);
                if self.count / 100 > previous / 100 {
                    self.milestone_at = Some(now);
                }
            }
            Judgment::W4
            | Judgment::W5
            | Judgment::Miss
            | Judgment::Dropped
            | Judgment::MineHit => self.reset(0),
            Judgment::Held | Judgment::MineAvoided => {}
        }
    }
    /// Never invent a pulse on resynchronization (pause/seek or an engine reset).
    pub fn reconcile(&mut self, count: u64) {
        if self.count != count {
            self.reset(count);
        }
    }
    pub fn sample(&self, now: u64) -> ComboVisual {
        let ordinary = remaining(now, self.hit_at, 110_000_000).powi(3);
        let scale_tail = held_remaining(now, self.milestone_at, 70_000_000, 250_000_000);
        // Complement of smoothstep: keep the peak readable, then ease back.
        let milestone_scale = scale_tail * scale_tail * (3.0 - 2.0 * scale_tail);
        let milestone_tint = held_remaining(now, self.milestone_at, 140_000_000, 420_000_000);
        let milestone_outline = held_remaining(now, self.milestone_at, 70_000_000, 350_000_000);
        ComboVisual {
            scale: (1.0 + 0.18 * ordinary).max(1.0 + (Self::PEAK_SCALE - 1.0) * milestone_scale),
            milestone_tint,
            milestone_outline,
        }
    }
}
fn remaining(now: u64, start: Option<u64>, duration: u64) -> f32 {
    start.filter(|&at| now >= at).map_or(0.0, |at| {
        1.0 - (now.saturating_sub(at) as f64 / duration as f64).min(1.0) as f32
    })
}

/// A full-strength plateau followed by a finite linear tail. Missing or
/// future events are silent; all callers have total > hold.
fn held_remaining(now: u64, start: Option<u64>, hold: u64, total: u64) -> f32 {
    start.filter(|&at| now >= at).map_or(0.0, |at| {
        1.0 - (now.saturating_sub(at).saturating_sub(hold) as f64 / (total - hold) as f64).min(1.0)
            as f32
    })
}

/// R05-R6-r2: sample the latest judgment only. The existing event timestamp
/// is authoritative for presentation; no queue, allocation or scoring state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JudgmentVisual {
    pub scale: f32,
    pub alpha: f32,
    pub rise: f32,
}
impl JudgmentVisual {
    pub const PEAK_SCALE: f32 = 1.15;
    pub const MAX_RISE: f32 = 7.0;
    pub const STATIC: Self = Self {
        scale: 1.0,
        alpha: 1.0,
        rise: 0.0,
    };
    pub const HIDDEN: Self = Self {
        scale: 1.0,
        alpha: 0.0,
        rise: 0.0,
    };
    fn amplitude(j: Judgment) -> f32 {
        match j {
            Judgment::W1 => 0.15,
            Judgment::W2 => 0.12,
            Judgment::W3 | Judgment::Held => 0.08,
            Judgment::W4 => 0.04,
            Judgment::W5
            | Judgment::Miss
            | Judgment::Dropped
            | Judgment::MineHit
            | Judgment::MineAvoided => 0.0,
        }
    }
    pub fn sample(now: u64, at: Option<u64>, judgment: Option<Judgment>) -> Self {
        let (Some(at), Some(j)) = (at, judgment) else {
            return Self::HIDDEN;
        };
        if now < at || now - at >= 380_000_000 || j == Judgment::MineAvoided {
            return Self::HIDDEN;
        }
        let attack = remaining(now, Some(at), 100_000_000).powi(3);
        let alpha = held_remaining(now, Some(at), 220_000_000, 380_000_000);
        Self {
            scale: 1.0 + Self::amplitude(j) * attack,
            alpha,
            rise: Self::MAX_RISE * (1.0 - alpha),
        }
    }
}

/// Exactly one transient per lane. Retrigger replaces, never appends.
#[derive(Debug)]
pub struct Feedback {
    pub mode: Mode,
    pub bursts: [Option<Burst>; 4],
    pub auto_press: [Option<u64>; 4],
    pub judgment_at: Option<u64>,
    pub combo: ComboAnimation,
    previous_hit: [Option<u64>; 4],
    chord: Option<(i32, u64, u8)>,
    last_row: Option<(i32, u64, f32)>,
}
// Continuous density response based on actual elapsed time, not frame count.
fn density(interval_ns: u64, fast_ms: f32, slow_ms: f32) -> f32 {
    ((slow_ms - interval_ns as f32 / 1_000_000.0) / (slow_ms - fast_ms)).clamp(0.0, 1.0)
}
fn chord_weight(mask: u8) -> f32 {
    1.0 + 0.10 * mask.count_ones().saturating_sub(1) as f32
}
impl Feedback {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            bursts: [None; 4],
            auto_press: [None; 4],
            judgment_at: None,
            combo: ComboAnimation::default(),
            previous_hit: [None; 4],
            chord: None,
            last_row: None,
        }
    }
    pub fn clear(&mut self) {
        *self = Self::new(self.mode);
    }
    pub fn trigger(
        &mut self,
        lane: usize,
        row: i32,
        now: u64,
        judgment: Judgment,
        roll: bool,
    ) -> f32 {
        let mine = judgment == Judgment::MineHit;
        let mut weight: f32 = if roll { 0.80 } else { 1.0 };
        let mut duration: f32 = if mine {
            220.0
        } else if roll {
            120.0
        } else {
            185.0
        };
        let mut gain: f32 = if roll { 0.6 } else { 1.0 };
        if self.mode.dynamic() && !mine && !roll {
            // Preserve positive feedback even for imperfect hits; color/text still distinguish quality.
            let quality = match judgment {
                Judgment::W1 => 1.0,
                Judgment::W2 => 0.96,
                Judgment::W3 => 0.88,
                Judgment::W4 => 0.78,
                _ => 0.68,
            };
            let existing = self
                .chord
                .filter(|(r, t, _)| *r == row && now.saturating_sub(*t) <= 35_000_000);
            let (first, old_mask) = existing.map_or((now, 0), |(_, t, m)| (t, m));
            let mask = old_mask | (1u8 << lane);
            self.chord = Some((row, first, mask));
            let chord = chord_weight(mask);
            // Strengthen already visible bursts of this chord, without retriggering
            // their animation or delaying any sound. Mine/roll replacements are excluded.
            if mask != old_mask {
                for i in 0..4 {
                    if i != lane && old_mask & (1u8 << i) != 0 {
                        if let Some(b) = self.bursts[i].as_mut() {
                            if b.at >= first && !b.mine && !b.roll {
                                b.weight = (b.weight * chord / chord_weight(old_mask)).min(1.30);
                            }
                        }
                    }
                }
            }
            let row_density = match self.last_row {
                Some((r, _, d)) if r == row => d,
                Some((_, t, _)) => {
                    let d = density(now.saturating_sub(t), 45.0, 115.0);
                    self.last_row = Some((row, now, d));
                    d
                }
                None => {
                    self.last_row = Some((row, now, 0.0));
                    0.0
                }
            };
            let lane_density = self.previous_hit[lane]
                .map_or(0.0, |t| density(now.saturating_sub(t), 55.0, 140.0));
            let dense = row_density.max(lane_density);
            weight = quality * chord * (1.0 - 0.05 * dense);
            duration = 185.0 - 90.0 * dense;
            gain = (0.80 + 0.20 * quality) * chord * (1.0 - 0.12 * dense);
        }
        if !mine && !roll {
            self.previous_hit[lane] = Some(now);
        }
        self.bursts[lane] = Some(Burst {
            at: now,
            weight: weight.min(1.30),
            duration_ms: duration,
            mine,
            roll,
        });
        gain.min(1.25)
    }
}
#[cfg(test)]
mod tests;

#[cfg(test)]
mod combo_tests;

#[cfg(test)]
mod judgment_tests;
