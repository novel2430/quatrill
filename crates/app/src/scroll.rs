//! X-style rendering index. Coordinates come from RSSP SCROLLS; no assumption
//! that displayed beat is monotonic (negative ratios and reversals are legal).
use quatrill_content::LoadedChart;

pub struct ScrollIndex {
    pub positions: Vec<(f64, f64)>,
    order: Vec<usize>,
    prefix_max: Vec<f64>,
}
impl ScrollIndex {
    pub fn new(chart: &LoadedChart) -> Self {
        let positions: Vec<_> = chart
            .chart
            .notes()
            .iter()
            .map(|n| {
                let a = chart.displayed_beat(n.row as f64 / 48.0);
                let b = chart.displayed_beat(n.tail_row.unwrap_or(n.row) as f64 / 48.0);
                (a, b)
            })
            .collect();
        Self::from_positions(positions)
    }
    fn from_positions(positions: Vec<(f64, f64)>) -> Self {
        let mut order: Vec<_> = (0..positions.len()).collect();
        order.sort_by(|&i, &j| {
            positions[i]
                .0
                .min(positions[i].1)
                .total_cmp(&positions[j].0.min(positions[j].1))
        });
        let mut max = f64::NEG_INFINITY;
        let prefix_max = order
            .iter()
            .map(|&i| {
                max = max.max(positions[i].0.max(positions[i].1));
                max
            })
            .collect();
        Self {
            positions,
            order,
            prefix_max,
        }
    }
    pub fn visible(&self, lo: f64, hi: f64) -> &[usize] {
        let start = self.prefix_max.partition_point(|&x| x < lo);
        let end = self
            .order
            .partition_point(|&i| self.positions[i].0.min(self.positions[i].1) <= hi);
        &self.order[start.min(end)..end]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reversed_and_overlapping_intervals() {
        let index =
            ScrollIndex::from_positions(vec![(10.0, 0.0), (7.0, 7.0), (-4.0, -4.0), (20.0, 20.0)]);
        let ids = index.visible(5.0, 8.0);
        assert!(ids.contains(&0));
        assert!(ids.contains(&1));
        assert!(!ids.contains(&2));
        assert!(!ids.contains(&3));
    }
}
