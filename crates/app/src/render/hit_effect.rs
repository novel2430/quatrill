//! R05-R6-r3: geometry only. Time, density, judgment weights and colour
//! remain in the original feedback/render path. Block stays on that path.
use super::{
    Style, arrow_skin,
    circle_skin::{self, Vertex},
    classic_skin,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Family {
    Block,
    Circle,
    Arrow,
    Classic,
}
impl Family {
    pub(super) fn of(style: Style) -> Self {
        match style {
            Style::BlockFlat | Style::BlockLayered | Style::BlockOutline => Self::Block,
            Style::CircleFlat
            | Style::CircleLayered
            | Style::CircleOutline
            | Style::CircleOrbit => Self::Circle,
            Style::Arrow | Style::ArrowLayered | Style::ArrowOutline => Self::Arrow,
            Style::Classic => Self::Classic,
        }
    }
    /// Modest local brightness compensation, not an area normalization.
    /// Never apply this to full-lane flashes, sustain rails or particles.
    pub(super) fn local_gain(self) -> f32 {
        match self {
            Self::Block => 1.0,
            Self::Circle => 1.10,
            Self::Arrow | Self::Classic => 1.15,
        }
    }
    pub(super) fn silhouette<E>(
        self,
        lane: usize,
        center: [f32; 2],
        radius: f32,
        fill: f32,
        stroke: f32,
        emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
    ) -> Result<(), E> {
        match self {
            Self::Block => unreachable!("Block uses the legacy rectangular effect"),
            Self::Circle => circle_skin::hit_effect(center, radius, fill, stroke, emit),
            Self::Arrow => arrow_skin::hit_effect(lane, center, radius, fill, stroke, emit),
            Self::Classic => classic_skin::hit_effect(lane, center, radius, fill, stroke, emit),
        }
    }
    pub(super) fn particle<E>(
        self,
        center: [f32; 2],
        diameter: f32,
        opacity: f32,
        emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
    ) -> Result<(), E> {
        match self {
            Self::Block => unreachable!("Block uses legacy square particles"),
            Self::Circle => circle_skin::hit_effect(center, diameter * 0.5, opacity, 0.0, emit),
            Self::Arrow | Self::Classic => {
                arrow_skin::hit_particle(center, diameter, opacity, emit)
            }
        }
    }
}
// Fit the silhouette (including its inward AA fringe) inside the original
// lane and field limits. Ordinary receptor positions never need y clipping.
pub(super) fn fit_radius(radius: f32, receptor: f32, top: f32, bottom: f32) -> f32 {
    radius.min(receptor - top).min(bottom - receptor).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mesh(family: Family, lane: usize, radius: f32, fill: f32, stroke: f32) -> Vec<[Vertex; 3]> {
        let mut tris = Vec::new();
        family
            .silhouette(lane, [0.0, 0.0], radius, fill, stroke, &mut |t| {
                tris.push(t);
                Ok::<(), ()>(())
            })
            .unwrap();
        tris
    }
    #[test]
    fn all_eleven_skins_map_to_four_families() {
        let count = |family| {
            Style::CHOICES
                .iter()
                .filter(|(s, _)| Family::of(*s) == family)
                .count()
        };
        assert_eq!(count(Family::Block), 3);
        assert_eq!(count(Family::Circle), 4);
        assert_eq!(count(Family::Arrow), 3);
        assert_eq!(count(Family::Classic), 1);
    }
    #[test]
    fn local_gain_is_modest_and_shared_by_skin_family() {
        assert_eq!(Family::Block.local_gain(), 1.0);
        assert_eq!(Family::Circle.local_gain(), 1.10);
        assert_eq!(Family::Arrow.local_gain(), 1.15);
        assert_eq!(Family::Classic.local_gain(), 1.15);
        for (style, _) in Style::CHOICES {
            assert!((1.0..=1.15).contains(&Family::of(style).local_gain()));
        }
    }
    #[test]
    fn silhouettes_are_bounded_and_use_feedback_alpha() {
        for family in [Family::Circle, Family::Arrow, Family::Classic] {
            for lane in 0..4 {
                for radius in [0.5, 1.0, 4.0, 12.0, 36.0, 96.0, 240.0] {
                    for (fill, stroke) in [(0.3, 0.8), (0.2, 0.0), (0.0, 0.8)] {
                        let tris = mesh(family, lane, radius, fill, stroke);
                        assert!(!tris.is_empty() && tris.len() <= 504);
                        for v in tris.iter().flatten() {
                            assert!(v.x.is_finite() && v.y.is_finite() && v.opacity.is_finite());
                            assert!(v.x.abs() <= radius + 0.001 && v.y.abs() <= radius + 0.001);
                            assert!((0.0..=fill.max(stroke)).contains(&v.opacity) && v.tint == 0.0);
                        }
                        assert!(tris.iter().flatten().any(|v| v.opacity == fill.max(stroke)));
                    }
                }
            }
            assert!(mesh(family, 0, 0.0, 0.3, 0.8).is_empty());
            assert!(mesh(family, 0, 20.0, 0.0, 0.0).is_empty());
        }
    }
    #[test]
    fn arrow_effects_rotate_with_lane_not_scroll_direction() {
        for family in [Family::Arrow, Family::Classic] {
            let up = mesh(family, 2, 30.0, 0.3, 0.8);
            for lane in 0..4 {
                let turned = mesh(family, lane, 30.0, 0.3, 0.8);
                assert_eq!(up.len(), turned.len());
                for (a, b) in up.iter().flatten().zip(turned.iter().flatten()) {
                    let [x, y] = arrow_skin::rotate([a.x, a.y], lane);
                    assert!(
                        (b.x - x).abs() < 0.001
                            && (b.y - y).abs() < 0.001
                            && b.opacity == a.opacity
                    );
                }
            }
        }
    }
    #[test]
    fn particles_keep_original_size_and_are_bounded() {
        for family in [Family::Circle, Family::Arrow, Family::Classic] {
            for d in [1.0, 2.5, 4.5] {
                let mut tris = Vec::new();
                family
                    .particle([10.0, 20.0], d, 0.7, &mut |t| {
                        tris.push(t);
                        Ok::<(), ()>(())
                    })
                    .unwrap();
                assert!(!tris.is_empty() && tris.len() <= 72);
                for v in tris.iter().flatten() {
                    assert!(
                        (v.x - 10.0).abs() <= d * 0.5 + 0.001
                            && (v.y - 20.0).abs() <= d * 0.5 + 0.001
                    );
                    assert!((0.0..=0.7).contains(&v.opacity));
                }
            }
        }
    }
    #[test]
    fn field_boundaries_shrink_effect_without_moving_center() {
        assert_eq!(fit_radius(40.0, 50.0, 0.0, 100.0), 40.0);
        assert_eq!(fit_radius(40.0, 5.0, 0.0, 100.0), 5.0);
        assert_eq!(fit_radius(40.0, 95.0, 0.0, 100.0), 5.0);
        assert_eq!(fit_radius(40.0, -1.0, 0.0, 100.0), 0.0);
    }
}
