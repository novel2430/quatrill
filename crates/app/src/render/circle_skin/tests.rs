use super::*;
const SKINS: [Style; 4] = [
    Style::CircleFlat,
    Style::CircleLayered,
    Style::CircleOutline,
    Style::CircleOrbit,
];
fn collect(f: impl FnOnce(&mut dyn FnMut(Part) -> Result<(), ()>) -> Result<(), ()>) -> Vec<Part> {
    let mut parts = Vec::new();
    f(&mut |p| {
        parts.push(p);
        Ok(())
    })
    .unwrap();
    parts
}
fn mesh(parts: &[Part], size: f32, clip: Option<[f32; 2]>) -> Vec<[Vertex; 3]> {
    let mut tris = Vec::new();
    for &p in parts {
        p.triangles([0.0, 0.0], size, 1.0, clip, |t| {
            tris.push(t);
            Ok::<(), ()>(())
        })
        .unwrap();
    }
    tris
}
// Sample the interpolated triangle coverage, not a bounding box. Max
// rather than sum because adjacent triangles share boundary vertices.
fn coverage(tris: &[[Vertex; 3]], x: f32, y: f32) -> f32 {
    let mut opacity = 0.0_f32;
    for &[a, b, c] in tris {
        let det = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if det.abs() < 1e-7 {
            continue;
        }
        let u = ((x - a.x) * (c.y - a.y) - (y - a.y) * (c.x - a.x)) / det;
        let v = ((b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)) / det;
        let w = 1.0 - u - v;
        if u >= -1e-5 && v >= -1e-5 && w >= -1e-5 {
            opacity = opacity.max(w * a.opacity + u * b.opacity + v * c.opacity);
        }
    }
    opacity
}
#[test]
fn tap_mesh_has_subpixel_coverage_and_preserves_shape() {
    for style in SKINS {
        let t = mesh(&collect(|e| head_parts(style, e)), 100.0, None);
        assert!(!t.is_empty() && t.len() <= 576);
        for v in t.iter().flatten() {
            assert!(v.x.hypot(v.y) <= 46.501 && v.opacity >= 0.0 && v.opacity <= 1.0);
        }
        let center = coverage(&t, 0.1, 0.1);
        assert_eq!(center > 0.99, style != Style::CircleOutline);
        assert!(coverage(&t, 29.7, -29.7) > 0.95);
        let edge = coverage(&t, 0.0, -46.0);
        if style == Style::CircleOrbit {
            assert!(edge < 0.001);
        } else {
            assert!((0.4..0.6).contains(&edge));
        }
        assert!(coverage(&t, 0.0, -47.0) < 0.001);
        if style == Style::CircleLayered {
            assert!(
                t.iter().flatten().any(|v| v.tint >= 0.60)
                    && t.iter().flatten().any(|v| v.tint <= -0.55)
            );
        }
    }
}
#[test]
fn outline_has_inner_edge_coverage_and_orbit_has_four_gaps() {
    let t = mesh(
        &collect(|e| head_parts(Style::CircleOutline, e)),
        100.0,
        None,
    );
    assert!(coverage(&t, 0.0, 36.0) < 0.001);
    assert!((0.4..0.6).contains(&coverage(&t, 0.0, 46.0 * RING_INNER)));
    assert!(coverage(&t, 0.0, 40.0) > 0.99);
    let t = mesh(&collect(|e| head_parts(Style::CircleOrbit, e)), 100.0, None);
    for [x, y] in [[0.0, 42.0], [42.0, 0.0], [0.0, -42.0], [-42.0, 0.0]] {
        assert!(coverage(&t, x, y) < 0.001);
    }
    for x in [-29.7, 29.7] {
        for y in [-29.7, 29.7] {
            assert!(coverage(&t, x, y) > 0.95);
        }
    }
}
#[test]
fn receptor_fill_and_orbit_core_follow_feedback() {
    let t = |style, lit| mesh(&collect(|e| receptor_parts(style, lit, e)), 100.0, None);
    assert!(coverage(&t(Style::CircleOutline, 0.0), 0.1, 0.1) < 0.001);
    assert!((coverage(&t(Style::CircleOutline, 0.65), 0.1, 0.1) - 0.65).abs() < 0.001);
    assert!(coverage(&t(Style::CircleOrbit, 0.0), 20.0, 0.0) < 0.001);
    assert!(coverage(&t(Style::CircleOrbit, 1.0), 20.0, 0.0) > 0.99);
}
#[test]
fn special_and_tail_mesh_stay_bounded_and_clip_exactly() {
    for style in SKINS.into_iter().filter(|s| s.custom_circle()) {
        for (parts, r) in [
            (collect(|e| special_parts(style, NoteKind::Mine, e)), 34.0),
            (collect(|e| special_parts(style, NoteKind::Lift, e)), 36.0),
            (collect(|e| tail_parts(style, e)), 25.0),
        ] {
            let t = mesh(&parts, 100.0, None);
            assert!(!t.is_empty());
            for v in t.iter().flatten() {
                assert!(v.x.abs() <= r + 0.501 && v.y.abs() <= r + 0.501);
            }
            let t = mesh(&parts, 100.0, Some([-9.0, 10.0]));
            assert!(!t.is_empty());
            assert!(t.iter().flatten().all(|v| v.y >= -9.0 && v.y <= 10.0));
        }
    }
}
fn body(
    style: Style,
    roll: bool,
    head: f32,
    tail: f32,
    size: f32,
    scale: f32,
    lo: f32,
    hi: f32,
) -> Vec<Part> {
    collect(|e| sustain_parts(style, roll, 100.0, lo, hi, head, tail, size, scale, e))
}
#[test]
fn outline_rails_join_the_ring_stroke_in_both_directions() {
    for scale in [0.90, 1.0, 1.15] {
        for (head, tail) in [(100.0, 500.0), (500.0, 100.0)] {
            let p = body(
                Style::CircleOutline,
                false,
                head,
                tail,
                100.0,
                scale,
                0.0,
                600.0,
            );
            assert_eq!(p.len(), 2);
            for part in p {
                let Part::Rect(p) = part else {
                    panic!("expected a rail");
                };
                let [x, y, w, h] = p.rect;
                let (a, b) = if head < tail { (y, y + h) } else { (y + h, y) };
                for xx in [x, x + w] {
                    let head_r = (xx - 100.0).hypot(a - head);
                    let tail_r = (xx - 100.0).hypot(b - tail);
                    assert!(
                        head_r >= R * scale * 100.0 * RING_INNER && head_r <= R * scale * 100.0
                    );
                    assert!(tail_r >= TAIL_R * 100.0 * RING_INNER && tail_r <= TAIL_R * 100.0);
                }
            }
        }
    }
    assert!(
        body(
            Style::CircleOutline,
            true,
            100.0,
            120.0,
            100.0,
            1.0,
            0.0,
            600.0
        )
        .is_empty()
    );
}
#[test]
fn outline_roll_beads_do_not_enter_endpoint_holes() {
    for (head, tail) in [(100.0, 500.0), (500.0, 100.0)] {
        let t = mesh(
            &body(
                Style::CircleOutline,
                true,
                head,
                tail,
                100.0,
                1.0,
                0.0,
                600.0,
            ),
            1.0,
            None,
        );
        assert!(coverage(&t, 100.0, head) < 0.001 && coverage(&t, 100.0, tail) < 0.001);
        for y in [head - 20.0, head + 20.0, tail - 10.0, tail + 10.0] {
            assert!(coverage(&t, 100.0, y) < 0.001);
        }
    }
}
#[test]
fn long_bodies_remain_viewport_bounded_and_patterns_tail_anchored() {
    for style in SKINS.into_iter().filter(|s| s.custom_circle()) {
        for (head, tail) in [(-100000.0, 100000.0), (100000.0, -100000.0)] {
            let hold = body(style, false, head, tail, 40.0, 1.0, 20.0, 180.0);
            let roll = body(style, true, head, tail, 40.0, 1.0, 20.0, 180.0);
            assert!(roll.len() > hold.len() && roll.len() < 100);
            let t = mesh(&roll, 1.0, None);
            assert!(t.iter().flatten().all(|v| v.y >= 20.0 - 0.001
                && v.y <= 180.0 + 0.001
                && v.x >= 92.79
                && v.x <= 107.21));
            let a = body(style, true, head, tail, 40.0, 1.0, 20.0, 180.0);
            let b = body(style, true, head, tail, 40.0, 1.0, 40.0, 180.0);
            let centers = |parts: Vec<Part>| {
                parts
                    .into_iter()
                    .filter_map(|p| match p {
                        Part::Disc(d) if d.center[1] > 50.0 && d.center[1] < 170.0 => {
                            Some(d.center[1])
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(centers(a), centers(b));
        }
    }
}
