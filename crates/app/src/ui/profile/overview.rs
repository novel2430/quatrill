//! Player homepage: two rows share one centered 40:60 grid.
use super::*;
const LEFT_SHARE: f32 = 0.40;
const GRID_MIN: f32 = 840.0;
const GRID_MAX: f32 = 1200.0;
const COLUMN_GAP: f32 = 64.0;
const COLUMN_GAP_MIN: f32 = 32.0;
const AVATAR_MIN: f32 = 120.0;
const AVATAR_MAX: f32 = 234.0;
const SECTION_GAP: f32 = 40.0;
const SECTION_GAP_MIN: f32 = 24.0;
const TILE_GAP: f32 = 12.0;
const TILE_HEIGHT: f32 = 76.0;
const TILE_HEIGHT_COMPACT: f32 = 64.0;
const CHART_HEIGHT_MIN: f32 = 280.0;
const CHART_HEIGHT_MAX: f32 = 420.0;
// The filter bar is outside the body viewport. Reserve only chart headings
// and incidental layout spacing here.
const HEADER_EXTRA: f32 = 64.0;
const CHART_BOTTOM_PAD: f32 = 12.0;
#[derive(Clone, Copy, Debug)]
struct Grid {
    left: f32,
    right: f32,
    gap: f32,
}
impl Grid {
    fn width(self) -> f32 {
        self.left + self.gap + self.right
    }
}
fn grid(w: f32) -> Option<Grid> {
    if w < GRID_MIN {
        return None;
    }
    let w = w.min(GRID_MAX);
    let gap = (COLUMN_GAP_MIN
        + (w - GRID_MIN) / (1024.0 - GRID_MIN) * (COLUMN_GAP - COLUMN_GAP_MIN))
        .clamp(COLUMN_GAP_MIN, COLUMN_GAP);
    let left = (w - gap) * LEFT_SHARE;
    Some(Grid {
        left,
        right: w - gap - left,
        gap,
    })
}
#[derive(Clone, Copy, Debug)]
struct Header {
    avatar: f32,
    tile_height: f32,
}
impl Header {
    fn cards_height(self) -> f32 {
        2.0 * self.tile_height + TILE_GAP
    }
    fn image_top(self) -> f32 {
        ((self.cards_height() - self.avatar) * 0.5).max(0.0)
    }
    fn cards_top(self) -> f32 {
        ((self.avatar - self.cards_height()) * 0.5).max(0.0)
    }
}
fn header(height: f32) -> Header {
    let avatar = (height - CHART_HEIGHT_MIN - SECTION_GAP_MIN - HEADER_EXTRA - CHART_BOTTOM_PAD)
        .clamp(AVATAR_MIN, AVATAR_MAX);
    let tile_height = ((avatar - TILE_GAP) * 0.5).clamp(TILE_HEIGHT_COMPACT, TILE_HEIGHT);
    Header {
        avatar,
        tile_height,
    }
}
fn section_gap(remaining: f32, heading_budget: f32) -> f32 {
    (remaining - heading_budget - CHART_HEIGHT_MIN - CHART_BOTTOM_PAD)
        .clamp(SECTION_GAP_MIN, SECTION_GAP)
}
fn chart_height(remaining: f32) -> f32 {
    (remaining - CHART_BOTTOM_PAD).clamp(CHART_HEIGHT_MIN, CHART_HEIGHT_MAX)
}
fn y(ui: &Ui) -> f32 {
    ui.available_rect_before_wrap().top()
}
fn pair(
    ui: &mut Ui,
    left: f32,
    right: f32,
    gap: f32,
    a: impl FnOnce(&mut Ui),
    b: impl FnOnce(&mut Ui),
) -> Rect {
    ui.horizontal_top(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(
            Vec2::new(left, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(left);
                ui.spacing_mut().item_spacing.x = spacing;
                a(ui);
            },
        );
        ui.add_space(gap);
        ui.allocate_ui_with_layout(
            Vec2::new(right, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(right);
                ui.spacing_mut().item_spacing.x = spacing;
                b(ui);
            },
        );
    })
    .response
    .rect
}
fn cards(
    ui: &mut Ui,
    t: &Theme,
    p: &Profile,
    ratings: Option<&Ratings>,
    running: bool,
    height: f32,
) {
    let a = &p.total;
    let values = [
        (
            "Player Rating",
            rating_value(ratings.and_then(|r| r.player.map(|v| v[0]))),
            rating_coverage(ratings, running, true),
        ),
        (
            "Peak SSR",
            rating_value(ratings.and_then(|r| r.peak)),
            rating_coverage(ratings, running, false),
        ),
        (
            "Play Time",
            if a.time() == 0 && a.unknown > 0 {
                "—".into()
            } else {
                duration(a.time())
            },
            format!(
                "{} recorded · {} estimated\n{} legacy plays with unknown duration{}",
                duration(a.recorded),
                duration(a.estimated),
                a.unknown,
                if a.unknown > 0 {
                    "; total is incomplete"
                } else {
                    ""
                }
            ),
        ),
        (
            "Best Combo",
            a.combo.to_string(),
            "Selected date range".into(),
        ),
    ];
    let w = ui.available_width().max(1.0);
    let n = if w >= 260.0 { 2 } else { 1 };
    let tile_w = (w - (n - 1) as f32 * TILE_GAP) / n as f32;
    let tile_h = height;
    let rows = (values.len() + n - 1) / n;
    // One allocation with explicit tile rectangles: the visual block height
    // is exactly 2*height+gap in the shared grid, independent of widget spacing.
    let (block, allocation) = ui.allocate_exact_size(
        Vec2::new(w, rows as f32 * tile_h + (rows - 1) as f32 * TILE_GAP),
        Sense::hover(),
    );
    for (i, (label, value, tip)) in values.iter().enumerate() {
        let min = block.min
            + egui::vec2(
                (i % n) as f32 * (tile_w + TILE_GAP),
                (i / n) as f32 * (tile_h + TILE_GAP),
            );
        let r = Rect::from_min_size(min, Vec2::new(tile_w, tile_h));
        crate::ui::qds::metric::placed_card(ui, t, r, allocation.id.with(i), label, value, tip);
    }
}
// A fresh child starts at the same y in either column. Suppress incidental
// item spacing when applying the exact geometric centering offset.
fn top_offset(ui: &mut Ui, offset: f32) {
    if offset > 0.0 {
        let spacing = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(offset);
        ui.spacing_mut().item_spacing.y = spacing;
    }
}
fn radar_in_body(ui: &mut Ui, t: &Theme, r: Option<[f32; 8]>, height: f32) {
    charts::radar::overview_radar(ui, t, r, height);
}
fn chart_heading(ui: &mut Ui, t: &Theme, label: &str) {
    ui.label(RichText::new(label).size(18.0).strong().color(t.text));
    ui.add_space(5.0);
}
fn charts(
    ui: &mut Ui,
    t: &Theme,
    p: &Profile,
    r: Option<[f32; 8]>,
    remaining: f32,
    g: Grid,
) -> Rect {
    let start = y(ui);
    let headings = pair(
        ui,
        g.left,
        g.right,
        g.gap,
        |ui| chart_heading(ui, t, "Skill Profile"),
        |ui| chart_heading(ui, t, "Daily Play Time"),
    );
    let height = chart_height(remaining - (y(ui) - start));
    let bodies = pair(
        ui,
        g.left,
        g.right,
        g.gap,
        |ui| radar_in_body(ui, t, r, height),
        |ui| time_chart_sized(ui, t, p, Period::Daily, Some(height)),
    );
    headings.union(bodies)
}
// Interior dividers use the measured row extents, never reserve layout space.
// The column divider follows the shared 40:60 gutter, not the page midpoint.
fn dividers(g: Grid, top: Rect, bottom: Rect) -> [[egui::Pos2; 2]; 2] {
    let x = top.left() + g.left + g.gap * 0.5;
    let y = (top.bottom() + bottom.top()) * 0.5;
    [
        [pos2(x, top.top()), pos2(x, bottom.bottom())],
        [pos2(top.left(), y), pos2(top.left() + g.width(), y)],
    ]
}
fn stacked(
    ui: &mut Ui,
    t: &Theme,
    p: &Profile,
    ratings: Option<&Ratings>,
    running: bool,
    avatar: &avatar::State,
) {
    let width = ui.available_width().max(1.0);
    let a = (width * 0.65).clamp(1.0, AVATAR_MAX);
    crate::ui::qds::layout::centered(ui, a, |ui| avatar.picture(ui, t, a));
    ui.add_space(16.0);
    crate::ui::qds::layout::centered(ui, width.min(560.0), |ui| {
        cards(ui, t, p, ratings, running, TILE_HEIGHT)
    });
    ui.add_space(SECTION_GAP);
    let height = (width / charts::radar::RADAR_WIDTH * charts::radar::CHART_HEIGHT)
        .clamp(CHART_HEIGHT_MIN, CHART_HEIGHT_MAX);
    heading(ui, t, "Skill Profile");
    radar_in_body(ui, t, ratings.and_then(|r| r.player), height);
    ui.add_space(20.0);
    heading(ui, t, "Daily Play Time");
    if width >= 250.0 {
        time_chart_sized(ui, t, p, Period::Daily, Some(height));
    } else {
        time_chart(ui, t, p, Period::Daily);
    }
}
pub(super) fn draw(
    ui: &mut Ui,
    t: &Theme,
    p: &Profile,
    ratings: Option<&Ratings>,
    running: bool,
    avatar: &avatar::State,
    viewport_height: f32,
) {
    let start = y(ui);
    let width = ui.available_width().max(1.0);
    let Some(g) = grid(width) else {
        stacked(ui, t, p, ratings, running, avatar);
        return;
    };
    let h = header(viewport_height);
    crate::ui::qds::layout::centered(ui, g.width(), |ui| {
        let top = pair(
            ui,
            g.left,
            g.right,
            g.gap,
            |ui| {
                top_offset(ui, h.image_top());
                crate::ui::qds::layout::centered(ui, h.avatar, |ui| {
                    avatar.picture(ui, t, h.avatar);
                });
            },
            |ui| {
                // Center the 2x2 block on the square itself, NOT on the button row.
                top_offset(ui, h.cards_top());
                cards(ui, t, p, ratings, running, h.tile_height);
            },
        );
        let remaining = (viewport_height - (y(ui) - start)).max(0.0);
        // Preserve generous row separation at normal heights; shrink only when
        // that is necessary to keep the charts within the viewport.
        let heading_budget = ui
            .painter()
            .layout_no_wrap("Skill Profile".into(), FontId::proportional(18.0), t.text)
            .size()
            .y
            .max(24.0)
            + 16.0
            + 2.0 * ui.spacing().item_spacing.y;
        ui.add_space(section_gap(remaining, heading_budget));
        let remaining = (viewport_height - (y(ui) - start)).max(0.0);
        let bottom = charts(ui, t, p, ratings.and_then(|r| r.player), remaining, g);
        // Paint on the shared parent (not a card/chart clip rect). The theme
        // border is already subdued; avoid attenuating it a second time.
        let stroke = Stroke::new(1.0_f32, t.border);
        for segment in dividers(g, top, bottom) {
            ui.painter().line_segment(segment, stroke);
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dividers_follow_measured_gutters() {
        for w in [840.0, 1024.0, 1200.0, 1920.0] {
            let g = grid(w).unwrap();
            for gap in [24.0, 40.0, 48.0] {
                let top = Rect::from_min_size(pos2(130.0, 80.0), Vec2::new(g.width(), 234.0));
                let bottom = Rect::from_min_size(
                    pos2(130.0, top.bottom() + gap),
                    Vec2::new(g.width(), 420.0),
                );
                let [v, h] = dividers(g, top, bottom);
                assert_eq!(v[0].x, v[1].x);
                assert_eq!(h[0].y, h[1].y);
                assert!((v[0].x - (top.left() + g.left + g.gap * 0.5)).abs() < 0.001);
                assert!((h[0].y - (top.bottom() + gap * 0.5)).abs() < 0.001);
                assert_eq!(v[0].y, top.top());
                assert_eq!(v[1].y, bottom.bottom());
                assert_eq!(h[0].x, top.left());
                assert!((h[1].x - top.right()).abs() < 0.001);
            }
        }
    }
    #[test]
    fn shared_columns_and_caps() {
        assert!(grid(GRID_MIN - 1.0).is_none());
        for w in 840..=4000 {
            let w = w as f32;
            let g = grid(w).unwrap();
            assert!((COLUMN_GAP_MIN..=COLUMN_GAP).contains(&g.gap));
            assert!((g.width() - w.min(GRID_MAX)).abs() < 0.001);
            assert!((g.left / (g.left + g.right) - 0.4).abs() < 0.00001);
            assert!(g.left >= 320.0 && g.right >= 480.0);
        }
        let g = grid(1920.0).unwrap();
        assert_eq!(g.gap, 64.0);
        assert!((g.width() - 1200.0).abs() < 0.001);
    }
    #[test]
    fn exact_image_and_card_center_independent_of_controls() {
        for height in 0..=2000 {
            let h = header(height as f32);
            assert!((AVATAR_MIN..=AVATAR_MAX).contains(&h.avatar));
            assert!((TILE_HEIGHT_COMPACT..=TILE_HEIGHT).contains(&h.tile_height));
            assert!(
                (h.image_top() + h.avatar * 0.5 - h.cards_top() - h.cards_height() * 0.5).abs()
                    < 0.001
            );
        }
        let h = header(900.0);
        assert_eq!(h.avatar, 234.0);
        assert_eq!(h.tile_height, 76.0);
        assert_eq!(h.cards_top(), 35.0);
        assert_eq!(header(614.0).avatar, 234.0);
    }
    #[test]
    fn height_budget_respects_spacing_and_falls_back_to_scroll() {
        for remaining in 0..=1500 {
            let r = remaining as f32;
            let gap = section_gap(r, 40.0);
            assert!((SECTION_GAP_MIN..=SECTION_GAP).contains(&gap));
            let h = chart_height(r - gap - 40.0);
            assert!((CHART_HEIGHT_MIN..=CHART_HEIGHT_MAX).contains(&h));
            if r >= SECTION_GAP_MIN + 40.0 + CHART_HEIGHT_MIN + CHART_BOTTOM_PAD {
                assert!(gap + 40.0 + h + CHART_BOTTOM_PAD <= r + 0.001);
            }
        }
        assert_eq!(section_gap(800.0, 40.0), 40.0);
        assert_eq!(chart_height(800.0), 420.0);
    }
}
