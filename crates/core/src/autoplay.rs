//! Synthetic timestamped input, shared by the live demo and headless regression.
//! This is a test driver, not a second scoring implementation. Unplayable or
//! overlapping note patterns can legitimately produce misses/drops; report them.
use crate::{
    chart::{CompiledChart, NoteKind},
    judgment::{Edge, Engine, Judgment, ROLL_US, WINDOWS_US},
};

#[derive(Clone)]
pub struct AutoPlayer {
    edges: Vec<Edge>,
    cursor: usize,
}

// Keep the original plan as a conservative fallback for awkward/overlapping
// charts. Auxiliary edges are physical edges: they may hit other notes.
fn plan(chart: &CompiledChart, rate: f64, improved: bool) -> Vec<Edge> {
    let mut edges = Vec::new();
    let tick = (rate * 200_000.0).round().max(2.0) as i64;
    // Leave 1 ms of real-time margin for source-time rounding.
    let roll_gap = (rate * (ROLL_US - 1_000) as f64).floor().max(2.0) as i64;
    let lift_window = (rate * WINDOWS_US[4] as f64).ceil() as i64;
    for lane in 0..4 {
        let mut push = |source_us, down| {
            edges.push(Edge {
                source_us,
                lane,
                down,
            })
        };
        let heads: Vec<_> = chart
            .notes()
            .iter()
            .filter(|n| {
                n.judgable
                    && n.lane as usize == lane
                    && !matches!(n.kind, NoteKind::Fake | NoteKind::Mine)
            })
            .collect();
        let mut carry = false;
        for (i, n) in heads.iter().enumerate() {
            let t = n.hit_us;
            let next = heads.get(i + 1).map(|v| v.hit_us).unwrap_or(i64::MAX);
            // Only keep a key down across a nearby Lift that the original
            // release could steal. Do not hold a key through arbitrary rests.
            let next_lift = |release: i64| {
                improved
                    && heads.get(i + 1).is_some_and(|v| {
                        v.kind == NoteKind::Lift
                            && v.hit_us > t
                            && v.hit_us.saturating_sub(release) <= lift_window.saturating_add(2)
                    })
            };
            match n.kind {
                NoteKind::Lift => {
                    if !carry {
                        push(t.saturating_sub(2), true);
                    }
                    push(t, false);
                    carry = false;
                }
                NoteKind::Hold | NoteKind::Roll => {
                    push(t, true);
                    let end = n
                        .end_us
                        .unwrap_or(t)
                        .max(t)
                        .min(next.saturating_sub(2))
                        .max(t);
                    if n.kind == NoteKind::Roll {
                        let mut last = t;
                        let mut p = t.saturating_add(tick);
                        // Stop refreshing once the remaining tail is within the
                        // roll grace period. Late unnecessary presses can steal
                        // the next head, even outside the roll itself.
                        while p < end && (!improved || end.saturating_sub(last) > roll_gap) {
                            push(p - 2, false);
                            push(p, true);
                            last = p;
                            p = p.saturating_add(tick);
                        }
                    }
                    let release = end.saturating_add(1).min(next);
                    carry = next_lift(release);
                    if !carry {
                        push(release, false);
                    }
                }
                NoteKind::Tap => {
                    push(t, true);
                    // Let the following Lift consume the release at its own
                    // timestamp instead of stealing it with a tap release.
                    let release = t.saturating_add(1).min(next);
                    carry = next_lift(release);
                    if !carry {
                        push(release, false);
                    }
                }
                _ => {}
            }
        }
    }
    // Stable order preserves release/press order for same-lane ties.
    edges.sort_by_key(|e| (e.source_us, e.lane));
    edges
}

fn settlement_end(chart: &CompiledChart, rate: f64) -> i64 {
    let last = chart
        .notes()
        .iter()
        .map(|n| n.end_us.unwrap_or(n.hit_us).max(n.hit_us))
        .max()
        .unwrap_or(0);
    last.saturating_add((rate * 1_000_000.0).ceil() as i64)
}

// Compare per-note head error and tail/mine failures, not aggregate Wife3.
// A gain on one lane must not hide a new miss, drop, mine hit or worse timing
// elsewhere. Use the actual Engine, including its same-time event ordering.
fn outcomes(chart: &CompiledChart, rate: f64, edges: &[Edge]) -> Option<Vec<[u64; 2]>> {
    let mut engine = Engine::new(chart, rate);
    for &edge in edges {
        engine.input(edge);
    }
    engine.advance(settlement_end(chart, rate));
    if engine.late_edges != 0
        || !engine.finished()
        || engine.score.total_heads != engine.score.judged_heads
    {
        return None;
    }
    let mut result = vec![[0, 0]; chart.notes().len()];
    for event in &engine.events {
        match event.kind {
            Judgment::Miss => result[event.note][0] = u64::MAX,
            Judgment::Dropped | Judgment::MineHit => result[event.note][1] = 1,
            j if j.is_hit() => {
                result[event.note][0] = event.offset_us.expect("head offset").unsigned_abs()
            }
            _ => {}
        }
    }
    Some(result)
}

impl AutoPlayer {
    pub fn new(chart: &CompiledChart, rate: f64) -> Self {
        assert!(rate.is_finite() && rate > 0.0);
        let mut edges = plan(chart, rate, false);
        if chart
            .notes()
            .iter()
            .any(|n| n.judgable && matches!(n.kind, NoteKind::Roll | NoteKind::Lift))
        {
            let candidate = plan(chart, rate, true);
            if candidate != edges {
                // Whole-chart guard: simultaneous edges on different lanes can
                // affect deadline ordering, so a lane-only simulation is not enough.
                if let (Some(old), Some(new)) = (
                    outcomes(chart, rate, &edges),
                    outcomes(chart, rate, &candidate),
                ) {
                    if new
                        .iter()
                        .zip(&old)
                        .all(|(a, b)| a[0] <= b[0] && a[1] <= b[1])
                        && (new != old || candidate.len() < edges.len())
                    {
                        edges = candidate;
                    }
                }
            }
        }
        Self { edges, cursor: 0 }
    }
    /// Historical input plan for headless diagnostics only, never the live driver.
    pub fn legacy_edges_for_diagnostics(chart: &CompiledChart, rate: f64) -> Vec<Edge> {
        assert!(rate.is_finite() && rate > 0.0);
        plan(chart, rate, false)
    }
    pub fn reset(&mut self) {
        self.cursor = 0;
    }
    pub fn advance(&mut self, engine: &mut Engine, target_us: i64) {
        while let Some(&edge) = self.edges.get(self.cursor) {
            if edge.source_us > target_us {
                break;
            }
            engine.input(edge);
            self.cursor += 1;
        }
        engine.advance(target_us);
    }
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }
}

/// Compare identical synthetic inputs under three frame cadences. Jump over idle
/// periods instead of simulating hours of empty frames. Every edge is evaluated
/// at its original timestamp, not at its dispatch frame.
pub fn check(chart: &CompiledChart, rate: f64) -> Result<Engine, String> {
    let auto = AutoPlayer::new(chart, rate);
    let end = settlement_end(chart, rate);
    let mut direct = Engine::new(chart, rate);
    let mut immediate = auto.clone();
    immediate.advance(&mut direct, end);
    for fps in [60, 144, 240] {
        let mut a = auto.clone();
        let mut e = Engine::new(chart, rate);
        let step = (rate * 1_000_000.0 / fps as f64).round().max(1.0) as i64;
        // Dispatch only on frames containing an input and finally advance to end.
        let mut targets: Vec<_> = a
            .edges()
            .iter()
            .map(|v| {
                v.source_us
                    .div_euclid(step)
                    .saturating_add(1)
                    .saturating_mul(step)
                    .min(end)
            })
            .collect();
        targets.dedup();
        for t in targets {
            a.advance(&mut e, t);
        }
        a.advance(&mut e, end);
        if direct.events != e.events
            || direct.score.points != e.score.points
            || e.late_edges != 0
            || !e.finished()
        {
            return Err(format!(
                "autoplay determinism failed at {fps} fps, rate {rate}"
            ));
        }
    }
    if direct.late_edges != 0
        || !direct.finished()
        || direct.score.total_heads != direct.score.judged_heads
    {
        return Err("autoplay settlement incomplete".into());
    }
    Ok(direct)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::Note;
    fn n(t: i64, lane: u8, kind: NoteKind, end: Option<i64>) -> Note {
        Note {
            row: 0,
            lane,
            kind,
            hit_us: t,
            tail_row: end.map(|_| 48),
            end_us: end,
            judgable: kind != NoteKind::Fake,
            keysound_index: None,
        }
    }
    #[test]
    fn mixed_chart_perfect_at_multiple_rates() {
        let c = CompiledChart::new(vec![
            n(-100000, 0, NoteKind::Tap, None),
            n(0, 0, NoteKind::Tap, None),
            n(0, 1, NoteKind::Hold, Some(900000)),
            n(0, 2, NoteKind::Roll, Some(1200000)),
            n(500000, 0, NoteKind::Mine, None),
            n(1500000, 3, NoteKind::Lift, None),
            n(1600000, 0, NoteKind::Fake, None),
        ]);
        for r in [0.5, 1.0, 1.5, 2.0] {
            let e = check(&c, r).unwrap();
            assert_eq!(e.score.counts, [5, 0, 0, 0, 0, 0]);
            assert_eq!(e.score.held, 2);
            assert_eq!(e.score.mines_avoided, 1);
            assert_eq!(e.score.final_accuracy(), 100.0);
        }
    }
    #[test]
    fn roll_refresh_does_not_steal_next_head() {
        for rate in [0.5, 0.8, 1.0, 1.5, 2.0] {
            let t = |us: i64| (us as f64 * rate).round() as i64;
            for kind in [NoteKind::Tap, NoteKind::Hold] {
                let c = CompiledChart::new(vec![
                    n(0, 0, NoteKind::Roll, Some(t(650_000))),
                    n(
                        t(700_000),
                        0,
                        kind,
                        (kind == NoteKind::Hold).then(|| t(1_100_000)),
                    ),
                ]);
                let old = outcomes(&c, rate, &plan(&c, rate, false)).unwrap();
                assert!(old[1][0] > 22_500);
                let e = check(&c, rate).unwrap();
                assert_eq!(e.score.counts, [2, 0, 0, 0, 0, 0]);
                assert_eq!(e.score.held, if kind == NoteKind::Hold { 2 } else { 1 });
                assert_eq!(e.score.dropped, 0);
                assert_eq!(e.score.final_accuracy(), 100.0);
            }
        }
    }
    #[test]
    fn next_lift_consumes_release_at_target_time() {
        for rate in [0.5, 0.8, 1.0, 1.5, 2.0] {
            let t = |us: i64| (us as f64 * rate).round() as i64;
            for kind in [NoteKind::Tap, NoteKind::Hold, NoteKind::Roll] {
                let tail = (kind != NoteKind::Tap).then(|| t(200_000));
                let lift = if tail.is_some() {
                    t(300_000)
                } else {
                    t(100_000)
                };
                let c =
                    CompiledChart::new(vec![n(0, 0, kind, tail), n(lift, 0, NoteKind::Lift, None)]);
                let old = outcomes(&c, rate, &plan(&c, rate, false)).unwrap();
                assert!(old[1][0] > 22_500);
                let e = check(&c, rate).unwrap();
                assert_eq!(e.score.counts, [2, 0, 0, 0, 0, 0]);
                assert_eq!(e.score.dropped, 0);
                assert_eq!(e.score.final_accuracy(), 100.0);
            }
        }
    }
    #[test]
    fn fallback_preserves_mine_avoidance() {
        let c = CompiledChart::new(vec![
            n(0, 0, NoteKind::Tap, None),
            n(50_000, 0, NoteKind::Mine, None),
            n(100_000, 0, NoteKind::Lift, None),
        ]);
        let legacy = plan(&c, 1.0, false);
        let candidate = plan(&c, 1.0, true);
        assert_eq!(outcomes(&c, 1.0, &legacy).unwrap()[1][1], 0);
        assert_eq!(outcomes(&c, 1.0, &candidate).unwrap()[1][1], 1);
        assert_eq!(AutoPlayer::new(&c, 1.0).edges(), legacy.as_slice());
        assert_eq!(check(&c, 1.0).unwrap().score.mines_avoided, 1);
    }
    #[test]
    fn long_roll_still_refreshes_until_tail() {
        let c = CompiledChart::new(vec![
            n(-100_000, 0, NoteKind::Roll, Some(5_000_000)),
            n(5_100_000, 0, NoteKind::Tap, None),
        ]);
        for rate in [0.5, 1.0, 2.0] {
            let e = check(&c, rate).unwrap();
            assert_eq!(e.score.held, 1);
            assert_eq!(e.score.final_accuracy(), 100.0);
        }
    }

    #[test]
    fn distant_lift_does_not_hold_across_rest() {
        let c = CompiledChart::new(vec![
            n(0, 0, NoteKind::Tap, None),
            n(2_000_000, 0, NoteKind::Lift, None),
        ]);
        assert_eq!(
            AutoPlayer::new(&c, 1.0).edges(),
            plan(&c, 1.0, false).as_slice()
        );
        assert_eq!(check(&c, 1.0).unwrap().score.final_accuracy(), 100.0);
    }
}
