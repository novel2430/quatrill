//! Versioned, rate-independent 4K pattern geometry. No score or UI dependency.
//! These are Quatrill heuristics, not MinaCalc skillset labels.
use crate::chart::{CompiledChart, NoteKind};

/// Bump whenever eligibility, matching rules, or speed semantics change.
pub const DETECTOR_VERSION: u32 = 1;
/// Source-audio time. A slower isolated sequence is not classified as a trick.
pub const MAX_GAP_US: i64 = 375_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Pattern {
    Stream,
    Jack,
    Trill,
    Staircase,
    Anchor,
    Jumpstream,
    Handstream,
    Chordjack,
    Jumptrill,
    SplitTrill,
}
impl Pattern {
    pub const ALL: [Self; 10] = [
        Self::Stream,
        Self::Jack,
        Self::Trill,
        Self::Staircase,
        Self::Anchor,
        Self::Jumpstream,
        Self::Handstream,
        Self::Chordjack,
        Self::Jumptrill,
        Self::SplitTrill,
    ];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Stream => "Stream",
            Self::Jack => "Jack",
            Self::Trill => "Trill",
            Self::Staircase => "Staircase",
            Self::Anchor => "Anchor",
            Self::Jumpstream => "Jumpstream",
            Self::Handstream => "Handstream",
            Self::Chordjack => "Chordjack",
            Self::Jumptrill => "Jumptrill",
            Self::SplitTrill => "Split Trill",
        }
    }
    const fn bit(self) -> u16 {
        1 << (self as u8)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternRow {
    pub row: i32,
    pub hit_us: i64,
    pub mask: u8,
    /// Exact indices into CompiledChart::notes(), keyed by lane. No synthesized notes.
    pub heads: [Option<usize>; 4],
}
impl PatternRow {
    pub fn note_count(&self) -> u32 {
        self.mask.count_ones()
    }
    pub fn note_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.heads.iter().copied().flatten()
    }
    fn single(&self) -> bool {
        self.note_count() == 1
    }
}

/// Hold/roll heads also participate in press patterns; their tail outcomes are
/// separate. Lifts are release events and mines are hazards, not press heads.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SpecialNotes {
    pub holds: Vec<usize>,
    pub rolls: Vec<usize>,
    pub mines: Vec<usize>,
    pub lifts: Vec<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalSpeed {
    pub rps: f64,
    pub nps: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternAnalysis {
    rows: Vec<PatternRow>,
    // One bit per pattern per edge between adjacent rows. Unioning matching
    // windows ensures each row/head contributes at most once per pattern.
    edges: Vec<u16>,
    special: SpecialNotes,
}
impl PatternAnalysis {
    pub fn rows(&self) -> &[PatternRow] {
        &self.rows
    }
    pub fn special(&self) -> &SpecialNotes {
        &self.special
    }
    fn member_bits(&self, index: usize) -> u16 {
        if index >= self.rows.len() {
            return 0;
        }
        let left = index
            .checked_sub(1)
            .and_then(|i| self.edges.get(i))
            .copied()
            .unwrap_or(0);
        left | self.edges.get(index).copied().unwrap_or(0)
    }
    pub fn contains(&self, index: usize, pattern: Pattern) -> bool {
        self.member_bits(index) & pattern.bit() != 0
    }
    pub fn matching_rows(
        &self,
        pattern: Pattern,
    ) -> impl Iterator<Item = (usize, &PatternRow)> + '_ {
        self.rows
            .iter()
            .enumerate()
            .filter(move |(i, _)| self.contains(*i, pattern))
    }
    pub fn matching_notes(&self, pattern: Pattern) -> impl Iterator<Item = usize> + '_ {
        self.matching_rows(pattern)
            .flat_map(|(_, r)| r.note_indices())
    }
    /// Per-row speed from only the adjacent edges belonging to this pattern.
    /// RPS = transitions / elapsed time; NPS uses the mean endpoint chord size
    /// on each edge. Endpoints use one edge, interiors use both. No rest outside
    /// the pattern dilutes speed. Rate scales source-audio speed exactly once.
    pub fn speed_at(&self, index: usize, pattern: Pattern, rate: f64) -> Option<LocalSpeed> {
        if !rate.is_finite() || rate <= 0.0 || !self.contains(index, pattern) {
            return None;
        }
        let mut elapsed = 0.0;
        let mut transitions = 0.0;
        let mut notes = 0.0;
        for edge in [index.checked_sub(1), Some(index)].into_iter().flatten() {
            if self
                .edges
                .get(edge)
                .is_none_or(|bits| *bits & pattern.bit() == 0)
            {
                continue;
            }
            let a = &self.rows[edge];
            let b = &self.rows[edge + 1];
            elapsed += gap(a, b)? as f64 / 1_000_000.0;
            transitions += 1.0;
            notes += f64::from(a.note_count() + b.note_count()) / 2.0;
        }
        if elapsed <= 0.0 {
            return None;
        }
        let speed = LocalSpeed {
            rps: transitions / elapsed * rate,
            nps: notes / elapsed * rate,
        };
        (speed.rps.is_finite() && speed.nps.is_finite() && speed.rps > 0.0 && speed.nps > 0.0)
            .then_some(speed)
    }
}

fn gap(a: &PatternRow, b: &PatternRow) -> Option<i64> {
    if b.row <= a.row {
        return None;
    }
    let dt = b.hit_us.checked_sub(a.hit_us)?;
    (dt > 0 && dt <= MAX_GAP_US).then_some(dt)
}

/// Match only short, locally regular sequences. max/min <= 1.5 tolerates
/// timestamp rounding and small tempo variation, but rejects a doubled gap.
fn regular(rows: &[PatternRow]) -> bool {
    let mut lo = i64::MAX;
    let mut hi = 0;
    for pair in rows.windows(2) {
        let Some(dt) = gap(&pair[0], &pair[1]) else {
            return false;
        };
        lo = lo.min(dt);
        hi = hi.max(dt);
    }
    hi > 0 && 2 * hi <= 3 * lo
}

fn window(rows: &[PatternRow], start: usize, len: usize) -> Option<&[PatternRow]> {
    rows.get(start..start.checked_add(len)?)
        .filter(|w| regular(w))
}
fn mark(edges: &mut [u16], start: usize, len: usize, pattern: Pattern) {
    for bits in &mut edges[start..start + len - 1] {
        *bits |= pattern.bit();
    }
}
fn singles(w: &[PatternRow]) -> bool {
    w.iter().all(PatternRow::single)
}
fn union(w: &[PatternRow]) -> u8 {
    w.iter().fold(0, |m, r| m | r.mask)
}
fn alternating(w: &[PatternRow]) -> bool {
    w[0].mask != w[1].mask && w.iter().enumerate().all(|(i, r)| r.mask == w[i % 2].mask)
}
fn staircase(w: &[PatternRow]) -> bool {
    if !singles(w) || union(w) != 0b1111 {
        return false;
    }
    let lane = |r: &PatternRow| r.mask.trailing_zeros();
    let step = (lane(&w[1]) + 4 - lane(&w[0])) % 4;
    (step == 1 || step == 3)
        && w.windows(2)
            .all(|p| (lane(&p[1]) + 4 - lane(&p[0])) % 4 == step)
}
fn anchor(w: &[PatternRow]) -> bool {
    singles(w)
        && w[0].mask == w[2].mask
        && w[0].mask == w[4].mask
        && w[1].mask != w[0].mask
        && w[3].mask != w[0].mask
        && w[1].mask != w[3].mask
}
fn split_trill(w: &[PatternRow]) -> bool {
    let left = |r: &PatternRow| r.mask & 0b0011 != 0;
    singles(w)
        && union(&w[..4]) == 0b1111
        && w.windows(2).all(|p| left(&p[0]) != left(&p[1]))
        && w[4].mask == w[0].mask
        && w[5].mask == w[1].mask
}

/// Analyze a chart once, in O(notes + rows) time and O(notes + rows) space.
/// All rules have bounded windows (3..6 rows). Matching covers entire rows,
/// including every head in a chord; memberships can overlap across categories.
pub fn analyze(chart: &CompiledChart) -> Result<PatternAnalysis, String> {
    let mut rows: Vec<PatternRow> = Vec::new();
    let mut special = SpecialNotes::default();
    for (index, n) in chart.notes().iter().enumerate() {
        if !n.judgable || n.kind == NoteKind::Fake {
            continue;
        }
        if n.lane >= 4 {
            return Err(format!("invalid 4K lane {} at row {}", n.lane, n.row));
        }
        match n.kind {
            NoteKind::Hold => special.holds.push(index),
            NoteKind::Roll => special.rolls.push(index),
            NoteKind::Mine => {
                special.mines.push(index);
                continue;
            }
            NoteKind::Lift => {
                special.lifts.push(index);
                continue;
            }
            NoteKind::Tap => {}
            NoteKind::Fake => unreachable!(),
        }
        if rows
            .last()
            .is_none_or(|r| r.row != n.row || r.hit_us != n.hit_us)
        {
            rows.push(PatternRow {
                row: n.row,
                hit_us: n.hit_us,
                mask: 0,
                heads: [None; 4],
            });
        }
        let r = rows.last_mut().expect("row just inserted");
        if r.heads[n.lane as usize].replace(index).is_some() {
            return Err(format!(
                "duplicate press head at row {}, lane {}",
                n.row, n.lane
            ));
        }
        r.mask |= 1 << n.lane;
    }
    let mut edges = vec![0; rows.len().saturating_sub(1)];
    for i in 0..rows.len() {
        if let Some(w) = window(&rows, i, 3) {
            if singles(w) && w.iter().all(|r| r.mask == w[0].mask) {
                mark(&mut edges, i, 3, Pattern::Jack);
            }
            if w.iter().all(|r| r.note_count() >= 2)
                && w.windows(2).all(|p| p[0].mask & p[1].mask != 0)
            {
                mark(&mut edges, i, 3, Pattern::Chordjack);
            }
        }
        if let Some(w) = window(&rows, i, 4) {
            if singles(w) && union(w).count_ones() >= 2 {
                mark(&mut edges, i, 4, Pattern::Stream);
            }
            if singles(w) && alternating(w) {
                mark(&mut edges, i, 4, Pattern::Trill);
            }
            if staircase(w) {
                mark(&mut edges, i, 4, Pattern::Staircase);
            }
            if w.iter().all(|r| r.note_count() == 2) && alternating(w) && w[0].mask & w[1].mask == 0
            {
                mark(&mut edges, i, 4, Pattern::Jumptrill);
            }
        }
        if let Some(w) = window(&rows, i, 5) {
            if anchor(w) {
                mark(&mut edges, i, 5, Pattern::Anchor);
                // Include adjacent offbeats only if the extended window is regular.
                if let Some(prev) = i.checked_sub(1) {
                    if window(&rows, prev, 6)
                        .is_some_and(|v| v[0].single() && v[0].mask != w[0].mask)
                    {
                        mark(&mut edges, prev, 6, Pattern::Anchor);
                    }
                }
                if window(&rows, i, 6).is_some_and(|v| v[5].single() && v[5].mask != w[0].mask) {
                    mark(&mut edges, i, 6, Pattern::Anchor);
                }
            }
        }
        if let Some(w) = window(&rows, i, 6) {
            let single = w.iter().filter(|r| r.single()).count();
            let double = w.iter().filter(|r| r.note_count() == 2).count();
            let hand = 6 - single - double;
            if single >= 2 && double >= 2 && hand == 0 {
                mark(&mut edges, i, 6, Pattern::Jumpstream);
            }
            if single >= 2 && hand >= 1 && double + hand >= 2 {
                mark(&mut edges, i, 6, Pattern::Handstream);
            }
            if split_trill(w) {
                mark(&mut edges, i, 6, Pattern::SplitTrill);
            }
        }
    }
    Ok(PatternAnalysis {
        rows,
        edges,
        special,
    })
}

#[cfg(test)]
mod tests;
