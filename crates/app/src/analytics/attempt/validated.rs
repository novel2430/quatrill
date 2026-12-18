//! Shared, strictly aligned input for all attempt analyzers.
use quatrill_core::{
    chart::{CompiledChart, NoteKind},
    judgment::{Judgment, MISS_POINTS, wife3},
    patterns::{self, Pattern},
};
use std::{collections::HashMap, fmt::Write};
const HEADER: &str = "note\trow\tlane\tjudgment\treal_us\toffset_real_us";

#[derive(Clone, Debug, PartialEq)]
pub(in crate::analytics) struct Geometry {
    notes: Vec<Head>,
}
#[derive(Clone, Debug, PartialEq)]
pub(in crate::analytics) struct Head {
    index: usize,
    row: i32,
    pub lane: u8,
    pub kind: NoteKind,
    pub hit_us: i64,
    pub speeds: Vec<(usize, f64, f64)>,
}
fn kind_id(k: NoteKind) -> u8 {
    match k {
        NoteKind::Tap => 0,
        NoteKind::Hold => 1,
        NoteKind::Roll => 2,
        NoteKind::Mine => 3,
        NoteKind::Lift => 4,
        NoteKind::Fake => 5,
    }
}
fn kind(id: u8) -> Result<NoteKind, String> {
    Ok(match id {
        0 => NoteKind::Tap,
        1 => NoteKind::Hold,
        2 => NoteKind::Roll,
        3 => NoteKind::Mine,
        4 => NoteKind::Lift,
        _ => return Err("Invalid cached note kind".into()),
    })
}
fn number<T: std::str::FromStr>(v: &str) -> Result<T, String> {
    v.parse().map_err(|_| "Invalid pattern number".into())
}
impl Geometry {
    pub(in crate::analytics) fn build(chart: &CompiledChart) -> Result<Self, String> {
        let a = patterns::analyze(chart)?;
        let mut notes = Vec::new();
        let mut map = HashMap::new();
        for (index, n) in chart.notes().iter().enumerate() {
            if !n.judgable || n.kind == NoteKind::Fake {
                continue;
            }
            map.insert(index, notes.len());
            notes.push(Head {
                index,
                row: n.row,
                lane: n.lane,
                kind: n.kind,
                hit_us: n.hit_us,
                speeds: vec![],
            });
        }
        for (p, pattern) in Pattern::ALL.into_iter().enumerate() {
            for (i, r) in a.matching_rows(pattern) {
                let speed = a
                    .speed_at(i, pattern, 1.0)
                    .ok_or("Missing local pattern speed")?;
                for index in r.note_indices() {
                    notes[map[&index]].speeds.push((p, speed.rps, speed.nps));
                }
            }
        }
        Ok(Self { notes })
    }
    // Sparse text geometry: stable original note index, exact identity, source-rate speeds.
    // No full chart or audio is needed after a successful cache write.
    pub(in crate::analytics) fn encode(&self) -> String {
        let mut out = String::new();
        for n in &self.notes {
            write!(
                out,
                "{}\t{}\t{}\t{}\t{}",
                n.index,
                n.row,
                n.lane,
                kind_id(n.kind),
                n.hit_us
            )
            .unwrap();
            for &(p, rps, nps) in &n.speeds {
                write!(out, "\t{p},{rps},{nps}").unwrap();
            }
            out.push('\n');
        }
        out
    }
    pub(in crate::analytics) fn decode(raw: &str) -> Result<Self, String> {
        let mut notes: Vec<Head> = Vec::new();
        for line in raw.lines() {
            let mut f = line.split('\t');
            let index = number(f.next().ok_or("Missing note index")?)?;
            let row = number(f.next().ok_or("Missing note row")?)?;
            let lane = number(f.next().ok_or("Missing note lane")?)?;
            let kind = kind(number(f.next().ok_or("Missing note kind")?)?)?;
            let hit_us = number(f.next().ok_or("Missing note time")?)?;
            if lane >= 4 || notes.last().is_some_and(|n| n.index >= index) {
                return Err("Invalid geometry order/lane".into());
            }
            let mut speeds = Vec::new();
            for entry in f {
                let parts: Vec<_> = entry.split(',').collect();
                let [p, r, n] = parts.as_slice() else {
                    return Err("Invalid geometry speed".into());
                };
                let p: usize = number(p)?;
                let r: f64 = number(r)?;
                let n: f64 = number(n)?;
                if p >= Pattern::ALL.len()
                    || !r.is_finite()
                    || !n.is_finite()
                    || r <= 0.0
                    || n <= 0.0
                    || speeds.iter().any(|&(k, _, _)| k == p)
                    || matches!(kind, NoteKind::Mine | NoteKind::Lift)
                {
                    return Err("Invalid geometry membership".into());
                }
                speeds.push((p, r, n));
            }
            notes.push(Head {
                index,
                row,
                lane,
                kind,
                hit_us,
                speeds,
            });
        }
        Ok(Self { notes })
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::analytics) struct Hit {
    pub index: usize,
    pub offset: Option<i64>,
}
#[derive(Default)]
pub(in crate::analytics) struct Events {
    pub head: Option<Hit>,
    pub outcome: Option<bool>,
}
#[derive(Clone, Debug)]
pub(in crate::analytics) struct Expected {
    pub counts: [u64; 6],
    pub held: u64,
    pub dropped: u64,
    pub mines_hit: u64,
    pub mines_avoided: u64,
    pub total: u64,
    pub points: f64,
}

/// Strictly align every stored judgment, including non-pattern notes and tails.
/// A missing, duplicate or mismatched event rejects the entire score. Real-time
/// offset is already rate-adjusted by the engine: never divide it by rate again.
fn align(g: &Geometry, raw: &str, rate: f64, expected: &Expected) -> Result<Vec<Events>, String> {
    if !rate.is_finite() || !(0.5..=2.0).contains(&rate) {
        return Err("Invalid score rate".into());
    }
    let mut lines = raw.lines();
    if lines.next() != Some(HEADER) {
        return Err("Unsupported judgment header".into());
    }
    let map: HashMap<_, _> = g
        .notes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.index, i))
        .collect();
    let mut events: Vec<Events> = (0..g.notes.len()).map(|_| Events::default()).collect();
    let mut counts = [0u64; 6];
    let mut points = 0.0;
    let (mut held, mut dropped, mut mines_hit, mut mines_avoided) = (0, 0, 0, 0);
    for line in lines {
        let f: Vec<_> = line.split('\t').collect();
        let [index, row, lane, label, real, offset] = f.as_slice() else {
            return Err("Invalid judgment columns".into());
        };
        let index: usize = number(index)?;
        let pos = *map.get(&index).ok_or("Unknown or ignored judgment note")?;
        let n = &g.notes[pos];
        let ev = &mut events[pos];
        if number::<i32>(row)? != n.row || number::<u8>(lane)? != n.lane {
            return Err("Judgment row/lane mismatch".into());
        }
        let real: i64 = number(real)?;
        let offset = if offset.is_empty() {
            None
        } else {
            Some(number::<i64>(offset)?)
        };
        let center = (n.hit_us as f64 / rate).round() as i64;
        if let Some(o) = offset {
            if real.checked_sub(center) != Some(o) {
                return Err("Judgment time/offset mismatch".into());
            }
        }
        let hit_index = match *label {
            "W1" => Some(0),
            "W2" => Some(1),
            "W3" => Some(2),
            "W4" => Some(3),
            "W5" => Some(4),
            "Miss" => Some(5),
            _ => None,
        };
        if let Some(k) = hit_index {
            if n.kind == NoteKind::Mine || ev.head.is_some() {
                return Err("Invalid or duplicate head judgment".into());
            }
            if k == 5 {
                if offset.is_some() {
                    return Err("Miss has an offset".into());
                }
            } else if offset.and_then(Judgment::tap)
                != Some(
                    [
                        Judgment::W1,
                        Judgment::W2,
                        Judgment::W3,
                        Judgment::W4,
                        Judgment::W5,
                    ][k],
                )
            {
                return Err("Hit outside stored window".into());
            }
            ev.head = Some(Hit { index: k, offset });
            counts[k] += 1;
            points += offset.map_or(MISS_POINTS, wife3);
        } else {
            let success = match *label {
                "Held" | "Dropped"
                    if matches!(n.kind, NoteKind::Hold | NoteKind::Roll)
                        && ev.head.is_some()
                        && offset.is_none() =>
                {
                    if *label == "Held" {
                        if ev.head.is_some_and(|h| h.index == 5) {
                            return Err("Missed head marked held".into());
                        }
                        held += 1;
                        true
                    } else {
                        dropped += 1;
                        points += quatrill_core::judgment::DROP_POINTS;
                        false
                    }
                }
                "MineAvoided" if n.kind == NoteKind::Mine && offset.is_none() => {
                    mines_avoided += 1;
                    true
                }
                "MineHit"
                    if n.kind == NoteKind::Mine
                        && offset.is_some_and(|o| {
                            (-quatrill_core::judgment::MINE_US..=0).contains(&o)
                        }) =>
                {
                    mines_hit += 1;
                    points += quatrill_core::judgment::MINE_POINTS;
                    false
                }
                _ => return Err("Invalid special-note judgment".into()),
            };
            if ev.outcome.replace(success).is_some() {
                return Err("Duplicate special-note outcome".into());
            }
        }
    }
    if counts != expected.counts
        || counts.iter().sum::<u64>() != expected.total
        || (held, dropped, mines_hit, mines_avoided)
            != (
                expected.held,
                expected.dropped,
                expected.mines_hit,
                expected.mines_avoided,
            )
    {
        return Err("Judgments disagree with saved score counts".into());
    }
    if !expected.points.is_finite() || (points - expected.points).abs() > 1e-6 {
        return Err("Judgments disagree with saved Wife3 points".into());
    }
    for (n, ev) in g.notes.iter().zip(&events) {
        if n.kind == NoteKind::Mine {
            ev.outcome.ok_or("Missing mine outcome")?;
            continue;
        }
        ev.head.ok_or("Missing head judgment")?;
        if matches!(n.kind, NoteKind::Hold | NoteKind::Roll) {
            ev.outcome.ok_or("Missing hold/roll outcome")?;
        }
    }
    Ok(events)
}
/// A score's immutable geometry and strictly validated events, prepared once.
pub(in crate::analytics) struct ValidatedAttempt<'a> {
    g: &'a Geometry,
    events: Vec<Events>,
    rate: f64,
}
impl<'a> ValidatedAttempt<'a> {
    pub(in crate::analytics) fn new(
        g: &'a Geometry,
        raw: &str,
        rate: f64,
        expected: &Expected,
    ) -> Result<Self, String> {
        Ok(Self {
            g,
            events: align(g, raw, rate, expected)?,
            rate,
        })
    }
    pub(in crate::analytics) fn rate(&self) -> f64 {
        self.rate
    }
    pub(in crate::analytics) fn notes(&self) -> impl Iterator<Item = (&Head, &Events)> {
        self.g.notes.iter().zip(&self.events)
    }
}
