//! P1-R04: deterministic J4 judgment in real-time microseconds.
//! Chart and input times are source-audio microseconds; rate is fixed per attempt.
use crate::chart::{CompiledChart, Note, NoteKind};
use std::{cmp::Reverse, collections::BinaryHeap};

pub const WINDOWS_US: [i64; 5] = [22_500, 45_000, 90_000, 135_000, 180_000];
pub const MINE_US: i64 = 75_000;
pub const HOLD_US: i64 = 250_000;
pub const ROLL_US: i64 = 500_000;
pub const MISS_POINTS: f64 = -5.5;
pub const DROP_POINTS: f64 = -4.5;
pub const MINE_POINTS: f64 = -7.0;

/// J4 Wife3 curve; port of Etterna RageUtil.h (MIT), with f64 arithmetic.
/// Abramowitz & Stegun 7.1.26 erf approximation, as in the reference.
pub fn wife3(offset_us: i64) -> f64 {
    let ms = offset_us.unsigned_abs() as f64 / 1000.0;
    if ms <= 5.0 {
        return 2.0;
    }
    if ms <= 65.0 {
        let x = (65.0 - ms) / 22.7;
        let t = 1.0 / (1.0 + 0.3275911 * x);
        let y = 1.0
            - (((((1.061405429 * t - 1.453152027) * t + 1.421413741) * t - 0.284496736) * t
                + 0.254829592)
                * t)
                * (-x * x).exp();
        return 2.0 * y;
    }
    if ms <= 180.0 {
        return (ms - 65.0) * MISS_POINTS / 115.0;
    }
    MISS_POINTS
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Judgment {
    W1,
    W2,
    W3,
    W4,
    W5,
    Miss,
    Held,
    Dropped,
    MineHit,
    MineAvoided,
}
impl Judgment {
    pub fn tap(offset: i64) -> Option<Self> {
        WINDOWS_US
            .iter()
            .position(|&w| offset.unsigned_abs() <= w as u64)
            .map(|i| [Self::W1, Self::W2, Self::W3, Self::W4, Self::W5][i])
    }
    pub fn is_hit(self) -> bool {
        matches!(self, Self::W1 | Self::W2 | Self::W3 | Self::W4 | Self::W5)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Pending,
    Active,
    Hit,
    Miss,
    Held,
    Dropped,
    MineHit,
    Avoided,
    Ignored,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Judged {
    pub note: usize,
    pub at_us: i64,
    pub kind: Judgment,
    pub offset_us: Option<i64>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge {
    pub source_us: i64,
    pub lane: usize,
    pub down: bool,
}
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Score {
    pub counts: [u64; 6],
    pub combo: u64,
    pub max_combo: u64,
    pub held: u64,
    pub dropped: u64,
    pub mines_hit: u64,
    pub mines_avoided: u64,
    pub points: f64,
    pub judged_heads: u64,
    pub total_heads: u64,
    pub offset_sum_us: i128,
    pub hit_count: u64,
}
impl Score {
    pub fn accuracy(&self) -> f64 {
        if self.judged_heads == 0 {
            0.0
        } else {
            100.0 * self.points / (2.0 * self.judged_heads as f64)
        }
    }
    pub fn final_accuracy(&self) -> f64 {
        if self.total_heads == 0 {
            0.0
        } else {
            100.0 * self.points / (2.0 * self.total_heads as f64)
        }
    }
    /// Major grade thresholds from Etterna Grade.cpp (mid-grades omitted).
    pub fn grade(&self) -> &'static str {
        let p = self.final_accuracy();
        if self.total_heads == 0 {
            "N/A"
        } else if p >= 99.9935 {
            "AAAAA"
        } else if p >= 99.955 {
            "AAAA"
        } else if p >= 99.7 {
            "AAA"
        } else if p >= 93.0 {
            "AA"
        } else if p >= 80.0 {
            "A"
        } else if p >= 70.0 {
            "B"
        } else if p >= 60.0 {
            "C"
        } else {
            "D"
        }
    }
    pub fn mean_offset_ms(&self) -> Option<f64> {
        (self.hit_count > 0).then(|| self.offset_sum_us as f64 / self.hit_count as f64 / 1000.0)
    }
}
// Static deadlines and dynamically scheduled hold/roll life deadlines.
// Tail before expiration at the same microsecond. Stale gap entries are ignored.
const TAIL: u8 = 0;
const GAP: u8 = 1;
const MINE: u8 = 2;
const MISS: u8 = 3;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Advance(i64),
    Input(Edge),
    Clear(i64),
}
impl Operation {
    pub fn source_us(self) -> i64 {
        match self {
            Self::Advance(t) | Self::Clear(t) => t,
            Self::Input(e) => e.source_us,
        }
    }
    pub fn apply(self, engine: &mut Engine) {
        match self {
            Self::Advance(t) => engine.advance(t),
            Self::Input(e) => {
                engine.input(e);
            }
            Self::Clear(t) => engine.clear_keys(t),
        }
    }
}
pub struct Engine {
    notes: Vec<Note>,
    times: Vec<i64>,
    tails: Vec<Option<i64>>,
    states: Vec<State>,
    lanes: [Vec<usize>; 4],
    active: [Option<usize>; 4],
    down: [bool; 4],
    gap: Vec<Option<i64>>,
    deadlines: BinaryHeap<Reverse<(i64, u8, usize)>>,
    rate: f64,
    now: i64,
    pub roll_refreshes: [u64; 4],
    journal: Option<Vec<Operation>>,
    pub score: Score,
    pub events: Vec<Judged>,
    pub edges: Vec<Edge>,
    pub clears: Vec<i64>,
    pub late_edges: u64,
}
impl Engine {
    pub fn new(chart: &CompiledChart, rate: f64) -> Self {
        assert!(rate.is_finite() && rate > 0.0);
        let notes = chart.notes().to_vec();
        let times: Vec<_> = notes
            .iter()
            .map(|n| (n.hit_us as f64 / rate).round() as i64)
            .collect();
        let tails = notes
            .iter()
            .map(|n| n.end_us.map(|v| (v as f64 / rate).round() as i64))
            .collect::<Vec<_>>();
        let mut lanes: [Vec<usize>; 4] = std::array::from_fn(|_| Vec::new());
        let mut states = Vec::with_capacity(notes.len());
        let mut deadlines = BinaryHeap::new();
        let mut score = Score::default();
        for (i, n) in notes.iter().enumerate() {
            if !n.judgable || n.kind == NoteKind::Fake || n.lane >= 4 {
                states.push(State::Ignored);
                continue;
            }
            states.push(State::Pending);
            lanes[n.lane as usize].push(i);
            if n.kind == NoteKind::Mine {
                deadlines.push(Reverse((times[i] + 1, MINE, i)));
            } else {
                score.total_heads += 1;
                deadlines.push(Reverse((times[i] + WINDOWS_US[4] + 1, MISS, i)));
            }
        }
        let len = notes.len();
        Self {
            notes,
            times,
            tails,
            states,
            lanes,
            active: [None; 4],
            down: [false; 4],
            gap: vec![None; len],
            deadlines,
            rate,
            now: i64::MIN,
            roll_refreshes: [0; 4],
            journal: None,
            score,
            events: Vec::new(),
            edges: Vec::new(),
            clears: Vec::new(),
            late_edges: 0,
        }
    }
    /// Enable only on a fresh engine, before any scoring operations.
    pub fn record_operations(&mut self) {
        assert!(self.now == i64::MIN);
        self.journal = Some(Vec::new());
    }
    pub fn operations(&self) -> Option<&[Operation]> {
        self.journal.as_deref()
    }
    fn log(&mut self, op: Operation) {
        if let Some(log) = self.journal.as_mut() {
            // A paused audio clock may repeatedly request the same advance.
            if matches!(op, Operation::Advance(_)) && log.last() == Some(&op) {
                return;
            }
            log.push(op);
        }
    }
    fn real(&self, source: i64) -> i64 {
        (source as f64 / self.rate).round() as i64
    }
    pub fn state(&self, i: usize) -> State {
        self.states[i]
    }
    pub fn active_kind(&self, lane: usize) -> Option<NoteKind> {
        self.active
            .get(lane)
            .copied()
            .flatten()
            .map(|i| self.notes[i].kind)
    }
    pub fn key_down(&self, lane: usize) -> bool {
        self.down.get(lane).copied().unwrap_or(false)
    }
    pub fn finished(&self) -> bool {
        self.deadlines.is_empty() && self.active.iter().all(Option::is_none)
    }
    fn record(&mut self, i: usize, t: i64, j: Judgment, offset: Option<i64>) {
        let s = &mut self.score;
        match j {
            Judgment::W1 | Judgment::W2 | Judgment::W3 | Judgment::W4 | Judgment::W5 => {
                let k = match j {
                    Judgment::W1 => 0,
                    Judgment::W2 => 1,
                    Judgment::W3 => 2,
                    Judgment::W4 => 3,
                    _ => 4,
                };
                let o = offset.unwrap();
                s.counts[k] += 1;
                s.judged_heads += 1;
                s.points += wife3(o);
                s.offset_sum_us += i128::from(o);
                s.hit_count += 1;
                if k <= 2 {
                    s.combo += 1;
                    s.max_combo = s.max_combo.max(s.combo);
                } else {
                    s.combo = 0;
                }
            }
            Judgment::Miss => {
                s.counts[5] += 1;
                s.judged_heads += 1;
                s.points += MISS_POINTS;
                s.combo = 0;
            }
            Judgment::Held => s.held += 1,
            Judgment::Dropped => {
                s.dropped += 1;
                s.points += DROP_POINTS;
                s.combo = 0;
            }
            Judgment::MineHit => {
                s.mines_hit += 1;
                s.points += MINE_POINTS;
                s.combo = 0;
            }
            Judgment::MineAvoided => s.mines_avoided += 1,
        }
        self.events.push(Judged {
            note: i,
            at_us: t,
            kind: j,
            offset_us: offset,
        });
    }
    fn finish_hold(&mut self, i: usize, t: i64, held: bool) {
        let lane = self.notes[i].lane as usize;
        if self.active[lane] == Some(i) {
            self.active[lane] = None;
        }
        self.gap[i] = None;
        self.states[i] = if held { State::Held } else { State::Dropped };
        self.record(
            i,
            t,
            if held {
                Judgment::Held
            } else {
                Judgment::Dropped
            },
            None,
        );
    }
    fn gap_at(&mut self, i: usize, t: i64) {
        self.gap[i] = Some(t);
        self.deadlines.push(Reverse((t, GAP, i)));
    }
    fn mine(&mut self, i: usize, t: i64, hit: bool) {
        self.states[i] = if hit { State::MineHit } else { State::Avoided };
        self.record(
            i,
            t,
            if hit {
                Judgment::MineHit
            } else {
                Judgment::MineAvoided
            },
            hit.then_some(t - self.times[i]),
        );
    }
    fn advance_real(&mut self, t: i64) {
        if t < self.now {
            return;
        }
        while let Some(&Reverse((at, kind, i))) = self.deadlines.peek() {
            if at > t {
                break;
            }
            self.deadlines.pop();
            match kind {
                MISS if self.states[i] == State::Pending => {
                    self.states[i] = State::Miss;
                    self.record(i, at, Judgment::Miss, None);
                    if self.tails[i].is_some() {
                        self.finish_hold(i, at, false);
                    }
                }
                MINE if self.states[i] == State::Pending => {
                    self.mine(i, at - 1, self.down[self.notes[i].lane as usize])
                }
                TAIL if self.states[i] == State::Active => self.finish_hold(i, at, true),
                GAP if self.states[i] == State::Active && self.gap[i] == Some(at) => {
                    self.finish_hold(i, at, false)
                }
                _ => {}
            }
        }
        self.now = t;
    }
    pub fn advance(&mut self, source_us: i64) {
        self.log(Operation::Advance(source_us));
        self.advance_real(self.real(source_us));
    }
    /// Returns the judgment of the matched head/mine, not passive timeouts.
    pub fn input(&mut self, edge: Edge) -> Option<Judgment> {
        if edge.lane >= 4 {
            return None;
        }
        self.log(Operation::Input(edge));
        let t = self.real(edge.source_us);
        if t < self.now {
            self.late_edges += 1;
            return None;
        }
        // At exact mine center, let a release happen before the center check;
        // a press is evaluated by the closest-note match below.
        self.advance_real(t.saturating_sub(1));
        let lane = edge.lane;
        if self.down[lane] == edge.down {
            self.advance_real(t);
            return None;
        }
        self.edges.push(edge);
        self.down[lane] = edge.down;
        if let Some(i) = self.active[lane] {
            if self.notes[i].kind == NoteKind::Roll {
                if edge.down {
                    self.gap_at(i, t + ROLL_US + 1);
                    self.roll_refreshes[lane] = self.roll_refreshes[lane].saturating_add(1);
                }
            } else if edge.down {
                self.gap[i] = None;
            } else {
                self.gap_at(i, t + HOLD_US + 1);
            }
        }
        let indices = &self.lanes[lane];
        let lo = indices.partition_point(|&i| self.times[i] < t - WINDOWS_US[4]);
        let hi = indices.partition_point(|&i| self.times[i] <= t + WINDOWS_US[4]);
        // Closest eligible note, tie goes to future note (Etterna GetClosestNote).
        let best = indices[lo..hi]
            .iter()
            .copied()
            .filter(|&i| {
                if self.states[i] != State::Pending {
                    return false;
                }
                match self.notes[i].kind {
                    NoteKind::Mine => {
                        edge.down && self.times[i] >= t && self.times[i] - t <= MINE_US
                    }
                    NoteKind::Lift => !edge.down,
                    _ => edge.down,
                }
            })
            .min_by_key(|&i| ((self.times[i] - t).abs(), Reverse(self.times[i]), i));
        let mut result = None;
        if let Some(i) = best {
            if self.notes[i].kind == NoteKind::Mine {
                self.mine(i, t, true);
                result = Some(Judgment::MineHit);
            } else if let Some(j) = Judgment::tap(t - self.times[i]) {
                self.states[i] = State::Hit;
                self.record(i, t, j, Some(t - self.times[i]));
                result = Some(j);
                if let Some(tail) = self.tails[i] {
                    if let Some(old) = self.active[lane] {
                        self.finish_hold(old, t, false);
                    }
                    self.states[i] = State::Active;
                    self.active[lane] = Some(i);
                    self.deadlines.push(Reverse((tail.max(t), TAIL, i)));
                    if self.notes[i].kind == NoteKind::Roll {
                        self.gap_at(i, t + ROLL_US + 1);
                    }
                }
            }
        }
        self.advance_real(t);
        result
    }
    /// Focus loss/pause is not a lift judgment. Clear held keys and start grace periods.
    pub fn clear_keys(&mut self, source_us: i64) {
        self.log(Operation::Clear(source_us));
        let t = self.real(source_us).max(self.now);
        self.advance_real(t);
        self.clears.push(source_us);
        for lane in 0..4 {
            if self.down[lane] {
                self.down[lane] = false;
                if let Some(i) = self.active[lane] {
                    if self.notes[i].kind == NoteKind::Hold {
                        self.gap_at(i, t + HOLD_US + 1);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn n(t: i64, l: u8, k: NoteKind, end: Option<i64>) -> Note {
        Note {
            row: 0,
            lane: l,
            kind: k,
            hit_us: t,
            tail_row: end.map(|_| 48),
            end_us: end,
            judgable: k != NoteKind::Fake,
            keysound_index: None,
        }
    }
    fn edge(e: &mut Engine, t: i64, l: usize, d: bool) -> Option<Judgment> {
        e.input(Edge {
            source_us: t,
            lane: l,
            down: d,
        })
    }
    #[test]
    fn curve_and_windows() {
        assert_eq!(wife3(5000), 2.0);
        assert!(wife3(65000).abs() < 1e-6);
        assert_eq!(wife3(180000), -5.5);
        assert_eq!(wife3(-30000), wife3(30000));
        assert_eq!(Judgment::tap(22500), Some(Judgment::W1));
        assert_eq!(Judgment::tap(180001), None);
    }
    // Reference vectors obtained by compiling the supplied Etterna C++ wife3 at J4.
    #[test]
    fn wife3_reference_vectors() {
        for (offset, expected) in [
            (0, 2.0),
            (5000, 2.0),
            (22500, 1.983794212),
            (45000, 1.574473381),
            (65000, 0.0),
            (90000, -1.195652127),
            (135000, -3.347826004),
            (180000, -5.5),
        ] {
            assert!((wife3(offset) - expected).abs() < 0.000002);
        }
    }
    #[test]
    fn rate_chord_miss_fake() {
        let c = CompiledChart::new(vec![
            n(1000000, 0, NoteKind::Tap, None),
            n(1000000, 1, NoteKind::Tap, None),
            n(2000000, 2, NoteKind::Tap, None),
            n(2000000, 3, NoteKind::Fake, None),
        ]);
        let mut e = Engine::new(&c, 2.0);
        assert_eq!(edge(&mut e, 1045000, 0, true), Some(Judgment::W1));
        assert_eq!(edge(&mut e, 1045000, 1, true), Some(Judgment::W1));
        e.advance(2400000);
        assert_eq!(e.score.counts, [2, 0, 0, 0, 0, 1]);
        assert_eq!(e.score.total_heads, 3);
        assert!(e.finished());
    }
    #[test]
    fn hold_roll_mine_lift() {
        let c = CompiledChart::new(vec![
            n(0, 0, NoteKind::Hold, Some(1000000)),
            n(0, 1, NoteKind::Roll, Some(1000000)),
            n(300000, 2, NoteKind::Mine, None),
            n(900000, 3, NoteKind::Lift, None),
        ]);
        let mut e = Engine::new(&c, 1.0);
        edge(&mut e, 0, 0, true);
        edge(&mut e, 0, 1, true);
        edge(&mut e, 200000, 2, true);
        edge(&mut e, 300000, 0, false);
        edge(&mut e, 400000, 0, true);
        edge(&mut e, 400000, 3, true);
        edge(&mut e, 900000, 3, false);
        e.advance(1500000);
        assert_eq!(e.score.held, 1);
        assert_eq!(e.score.dropped, 1);
        assert_eq!(e.score.mines_hit, 1);
        assert_eq!(e.score.counts[0], 3);
        assert_eq!(e.score.points, 6.0 - 4.5 - 7.0);
    }
    #[test]
    fn roll_feedback_observes_only_accepted_refreshes() {
        let c = CompiledChart::new(vec![n(0, 0, NoteKind::Roll, Some(1_000_000))]);
        let mut e = Engine::new(&c, 1.0);
        edge(&mut e, 0, 0, true);
        assert_eq!(e.active_kind(0), Some(NoteKind::Roll));
        assert_eq!(e.roll_refreshes[0], 0);
        edge(&mut e, 100_000, 0, true);
        assert_eq!(e.roll_refreshes[0], 0);
        edge(&mut e, 150_000, 0, false);
        edge(&mut e, 200_000, 0, true);
        assert_eq!(e.roll_refreshes[0], 1);
        assert_eq!(e.score.judged_heads, 1);
        e.advance(800_000);
        assert_eq!(e.active_kind(0), None);
        edge(&mut e, 810_000, 0, false);
        edge(&mut e, 820_000, 0, true);
        assert_eq!(e.roll_refreshes[0], 1);
    }
    #[test]
    fn deterministic_frames() {
        let c = CompiledChart::new(vec![
            n(100000, 0, NoteKind::Tap, None),
            n(400000, 0, NoteKind::Tap, None),
        ]);
        let mut a = Engine::new(&c, 1.0);
        let mut b = Engine::new(&c, 1.0);
        for (t, d) in [(100000, true), (150000, false), (410000, true)] {
            edge(&mut a, t, 0, d);
            b.advance(t - 1);
            edge(&mut b, t, 0, d);
        }
        a.advance(1000000);
        b.advance(1000000);
        assert_eq!(a.events, b.events);
        assert_eq!(a.score.points, b.score.points);
    }
    #[test]
    fn operation_journal_preserves_rejected_and_equal_time_calls() {
        let c = CompiledChart::new(vec![
            n(0, 0, NoteKind::Hold, Some(900_000)),
            n(300_000, 1, NoteKind::Mine, None),
        ]);
        let mut a = Engine::new(&c, 1.0);
        a.record_operations();
        edge(&mut a, 0, 0, true);
        a.advance(200_000);
        a.advance(200_000);
        a.clear_keys(200_000);
        edge(&mut a, 200_000, 0, true);
        edge(&mut a, 199_999, 1, true);
        a.advance(1_000_000);
        let ops = a.operations().unwrap();
        assert_eq!(ops.len(), 6);
        assert_eq!(a.late_edges, 1);
        let mut b = Engine::new(&c, 1.0);
        for &op in ops {
            op.apply(&mut b);
        }
        assert_eq!(a.events, b.events);
        assert_eq!(a.score, b.score);
        assert_eq!(a.late_edges, b.late_edges);
        assert!(b.finished());
    }
    #[test]
    fn mine_same_timestamp_chord() {
        let c = CompiledChart::new(vec![
            n(100000, 0, NoteKind::Tap, None),
            n(100000, 1, NoteKind::Mine, None),
        ]);
        let mut e = Engine::new(&c, 1.0);
        assert_eq!(edge(&mut e, 100000, 0, true), Some(Judgment::W1));
        assert_eq!(edge(&mut e, 100000, 1, true), Some(Judgment::MineHit));
        assert_eq!(e.score.mines_hit, 1);
    }
    #[test]
    fn missed_hold_and_late_edge() {
        let c = CompiledChart::new(vec![n(0, 0, NoteKind::Hold, Some(500000))]);
        let mut e = Engine::new(&c, 1.0);
        e.advance(200000);
        assert_eq!(e.score.points, -10.0);
        assert_eq!(edge(&mut e, 0, 0, true), None);
        assert_eq!(e.late_edges, 1);
    }
    // Characterize existing same-time ordering, not a new scoring contract.
    // A synthetic compiled chart can contain adjacent long notes at the same
    // timestamp. Real simfile reachability and Etterna parity remain unverified.
    #[test]
    fn adjacent_hold_tail_head_characterization() {
        let c = CompiledChart::new(vec![
            n(0, 0, NoteKind::Hold, Some(1_000_000)),
            n(1_000_000, 0, NoteKind::Hold, Some(1_500_000)),
        ]);
        for advance_tail_first in [false, true] {
            let mut e = Engine::new(&c, 1.0);
            edge(&mut e, 0, 0, true);
            edge(&mut e, 999_999, 0, false);
            if advance_tail_first {
                e.advance(1_000_000);
            }
            edge(&mut e, 1_000_000, 0, true);
            e.advance(2_000_000);
            assert_eq!(e.score.counts, [2, 0, 0, 0, 0, 0]);
            assert_eq!(e.score.dropped, if advance_tail_first { 0 } else { 1 });
            assert_eq!(e.score.held, if advance_tail_first { 2 } else { 1 });
        }
    }
}
