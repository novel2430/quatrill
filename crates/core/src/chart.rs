//! Native compiled chart. All time values are source-audio microseconds, not wall time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteKind { Tap, Hold, Roll, Mine, Lift, Fake }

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

#[derive(Debug, Clone)]
pub struct CompiledChart {
    notes: Vec<Note>,
    prefix_max_end: Vec<i64>,
}
impl CompiledChart {
    pub fn new(mut notes: Vec<Note>) -> Self {
        notes.sort_by_key(|n| (n.hit_us, n.row, n.lane));
        let mut max = i64::MIN;
        let prefix_max_end = notes.iter().map(|n| {
            max = max.max(n.hit_us).max(n.end_us.unwrap_or(n.hit_us)); max
        }).collect();
        Self { notes, prefix_max_end }
    }
    pub fn notes(&self) -> &[Note] { &self.notes }
    /// Includes long notes whose heads precede the visible time interval.
    pub fn visible(&self, start_us: i64, end_us: i64) -> &[Note] {
        &self.notes[self.visible_range(start_us,end_us)]
    }
    pub fn visible_range(&self,start_us:i64,end_us:i64)->std::ops::Range<usize> {
        if start_us > end_us { return 0..0; }
        let lo = self.prefix_max_end.partition_point(|&t| t < start_us);
        let hi = self.notes.partition_point(|n| n.hit_us <= end_us);
        lo.min(hi)..hi
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn visible_long_note() {
        let note = |hit, end| Note {row:0,lane:0,kind:NoteKind::Hold,hit_us:hit,tail_row:Some(48),end_us:Some(end),judgable:true,keysound_index:None};
        let c=CompiledChart::new(vec![note(10,100),note(20,30),note(200,300)]);
        assert_eq!(c.visible(80,90)[0].hit_us,10);
        assert!(c.visible(110,190).is_empty());
    }
}
