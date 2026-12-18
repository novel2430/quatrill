//! Shared clipped cells and right-aligned metric columns. No row allocation or navigation ownership.
use super::theme::Theme;
use egui_sdl3::egui::{Align2, FontId, Rect, Stroke, Ui, pos2};

/// Right-to-left equal-width columns. Visibility and width budgets belong to the page.
pub struct MetricColumns {
    next: f32,
    pub width: f32,
}
impl MetricColumns {
    pub fn new(right: f32, width: f32) -> Self {
        Self { next: right, width }
    }
    pub fn take(&mut self) -> f32 {
        let center = self.next - self.width * 0.5;
        self.next -= self.width;
        center
    }
    pub fn remaining_right(&self) -> f32 {
        self.next
    }
}
pub fn metric_clip(rect: Rect, width: f32, x: f32) -> Rect {
    let half = width * 0.5;
    let padding = 2.0_f32.min(half);
    Rect::from_min_max(
        pos2(x - half + padding, rect.top()),
        pos2(x + half - padding, rect.bottom()),
    )
}
// All rows and the header use identical normalized columns, with clipped cells.
pub fn cell_rect(rect: Rect, edges: &[f32], k: usize) -> Rect {
    cell_bounds(rect, edges, k, 5.0)
}
pub fn cell_bounds(rect: Rect, edges: &[f32], k: usize, padding: f32) -> Rect {
    let a = rect.left() + rect.width() * edges[k];
    let b = rect.left() + rect.width() * edges[k + 1];
    let pad = padding.min((b - a) * 0.5);
    Rect::from_min_max(pos2(a + pad, rect.top()), pos2(b - pad, rect.bottom()))
}
pub fn cells(ui: &Ui, t: &Theme, rect: Rect, edges: &[f32], values: &[&str], header: bool) {
    let p = ui.painter_at(rect);
    for (k, value) in values.iter().enumerate() {
        let clip = cell_rect(rect, edges, k);
        let (x, align) = if k == 0 {
            (clip.left(), Align2::LEFT_CENTER)
        } else {
            (clip.center().x, Align2::CENTER_CENTER)
        };
        p.with_clip_rect(clip).text(
            pos2(x, rect.center().y),
            align,
            *value,
            FontId::proportional(if header { 12.0 } else { 14.0 }),
            if header { t.muted } else { t.text },
        );
    }
}
pub fn separator(ui: &Ui, t: &Theme, rect: Rect) {
    ui.painter_at(rect).line_segment(
        [rect.left_top(), rect.right_top()],
        Stroke::new(1.0_f32, t.border),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metric_columns_keep_right_to_left_anchors_and_nonoverlapping_clips() {
        let rect = Rect::from_min_max(pos2(10., 20.), pos2(410., 70.));
        let mut columns = MetricColumns::new(400., 80.);
        let right = columns.take();
        let left = columns.take();
        assert_eq!((left, right, columns.remaining_right()), (280., 360., 240.));
        assert!(
            metric_clip(rect, columns.width, left).right()
                < metric_clip(rect, columns.width, right).left()
        );
    }
    #[test]
    fn narrow_cells_never_invert() {
        let rect = Rect::from_min_max(pos2(0., 0.), pos2(5., 20.));
        for width in [0., 1., 4., 5.] {
            let clip = metric_clip(rect, width, 2.5);
            assert!(
                clip.width() >= 0. && clip.left() >= rect.left() && clip.right() <= rect.right()
            );
        }
    }
}
