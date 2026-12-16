//! Native compiled chart. All time values are source-audio microseconds, not wall time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind {
    Tap,
    Hold,
    Roll,
    Mine,
    Lift,
    Fake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Note {
    pub row: i32,
    pub lane: u8,
    pub kind: NoteKind,
    pub hit_us: i64,
    pub tail_row: Option<i32>,
    pub end_us: Option<i64>,
    pub judgable: bool,
    pub keysound_index: Option<u32>,
}

/// Immutable compiled data. Cloning a chart shares its note and visibility
/// indexes; each Engine still owns its mutable judgment state.
#[derive(Debug, Clone)]
pub struct CompiledChart {
    data: std::sync::Arc<ChartData>,
}
#[derive(Debug)]
struct ChartData {
    notes: Vec<Note>,
    prefix_max_end: Vec<i64>,
}
impl CompiledChart {
    pub fn new(mut notes: Vec<Note>) -> Self {
        notes.sort_by_key(|n| (n.hit_us, n.row, n.lane));
        let mut max = i64::MIN;
        let prefix_max_end = notes
            .iter()
            .map(|n| {
                max = max.max(n.hit_us).max(n.end_us.unwrap_or(n.hit_us));
                max
            })
            .collect();
        Self {
            data: std::sync::Arc::new(ChartData {
                notes,
                prefix_max_end,
            }),
        }
    }
    pub fn notes(&self) -> &[Note] {
        &self.data.notes
    }
    /// Includes long notes whose heads precede the visible time interval.
    pub fn visible(&self, start_us: i64, end_us: i64) -> &[Note] {
        &self.data.notes[self.visible_range(start_us, end_us)]
    }
    pub fn visible_range(&self, start_us: i64, end_us: i64) -> std::ops::Range<usize> {
        if start_us > end_us {
            return 0..0;
        }
        let lo = self.data.prefix_max_end.partition_point(|&t| t < start_us);
        let hi = self.data.notes.partition_point(|n| n.hit_us <= end_us);
        lo.min(hi)..hi
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clone_shares_immutable_chart_storage() {
        let c = CompiledChart::new(vec![]);
        let other = c.clone();
        assert!(std::sync::Arc::ptr_eq(&c.data, &other.data));
        drop(c);
        assert!(other.notes().is_empty());
    }
    #[test]
    fn visible_long_note() {
        let note = |hit, end| Note {
            row: 0,
            lane: 0,
            kind: NoteKind::Hold,
            hit_us: hit,
            tail_row: Some(48),
            end_us: Some(end),
            judgable: true,
            keysound_index: None,
        };
        let c = CompiledChart::new(vec![note(10, 100), note(20, 30), note(200, 300)]);
        assert_eq!(c.visible(80, 90)[0].hit_us, 10);
        assert!(c.visible(110, 190).is_empty());
    }
}
