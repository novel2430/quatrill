//! Arrow packs: shared straight-edge AA mesh for gameplay and preview.
use super::{
    Style,
    circle_skin::{Vertex, clipped},
};
use quatrill_core::chart::NoteKind;

type Point = [f32; 2];
const HEAD: [Point; 7] = [
    [0., -0.47],
    [0.5, 0.08],
    [0.195, 0.08],
    [0.195, 0.455],
    [-0.195, 0.455],
    [-0.195, 0.08],
    [-0.5, 0.08],
];
const DIAMOND: [Point; 4] = [[0., -0.35], [0.35, 0.], [0., 0.35], [-0.35, 0.]];
const TAIL: [Point; 4] = [[-0.18, -0.06], [0.18, -0.06], [0.18, 0.06], [-0.18, 0.06]];
// Single concave X, no overlapping diagonal strokes.
const CROSS: [Point; 12] = [
    [0., -0.045],
    [0.09, -0.135],
    [0.135, -0.09],
    [0.045, 0.],
    [0.135, 0.09],
    [0.09, 0.135],
    [0., 0.045],
    [-0.09, 0.135],
    [-0.135, 0.09],
    [-0.045, 0.],
    [-0.135, -0.09],
    [-0.09, -0.135],
];
// Star-shaped release/roll mark, with its centre inside the upper band.
const CHEVRON: [Point; 6] = [
    [0., -0.09],
    [0.14, 0.05],
    [0.105, 0.085],
    [0., -0.02],
    [-0.105, 0.085],
    [-0.14, 0.05],
];
const INNER: f32 = 0.72;
const RAIL: f32 = 0.030;
const OUTER: f32 = 0.18;

pub fn rotate([x, y]: Point, lane: usize) -> Point {
    match lane {
        0 => [y, -x],
        1 => [-x, -y],
        2 => [x, y],
        _ => [-y, x],
    }
}
fn scaled<const N: usize>(p: [Point; N], s: f32) -> [Point; N] {
    p.map(|[x, y]| [x * s, y * s])
}
// Mitered polygon offsets: preserve pointed tips and concave shoulders.
// Limit the physical AA width on very small preview notes.
fn offset<const N: usize>(p: [Point; N], d: f32) -> [Point; N] {
    let normal = |a: Point, b: Point| {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let l = dx.hypot(dy);
        [dy / l, -dx / l]
    };
    std::array::from_fn(|i| {
        let a = normal(p[(i + N - 1) % N], p[i]);
        let b = normal(p[i], p[(i + 1) % N]);
        let f = d / (1.0 + a[0] * b[0] + a[1] * b[1]).max(0.1);
        [p[i][0] + (a[0] + b[0]) * f, p[i][1] + (a[1] + b[1]) * f]
    })
}
fn quad<E>(
    a: Vertex,
    b: Vertex,
    c: Vertex,
    d: Vertex,
    emit: &mut impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    emit([a, b, c])?;
    emit([a, c, d])
}
// Contours are star-shaped about the supplied centre. The core, ring and
// AA fringe partition the polygon; no background-coloured cutouts.
fn polygon<E, const N: usize>(
    p: [Point; N],
    center: Point,
    size: f32,
    lane: usize,
    aa: f32,
    style: Style,
    lit: f32,
    tint: f32,
    opacity: f32,
    emit: &mut impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    if size <= 0.0 || !size.is_finite() {
        return Ok(());
    }
    let layered = style == Style::ArrowLayered;
    let outline = style == Style::ArrowOutline;
    // Keep inner and outer AA bands disjoint even on the shallow tail cap
    // and tiny preview notes. The minimum distance is to an edge's line.
    let gap = (0..N)
        .map(|i| {
            let a = p[i];
            let b = p[(i + 1) % N];
            (a[0] * b[1] - a[1] * b[0]).abs() / (b[0] - a[0]).hypot(b[1] - a[1])
        })
        .fold(f32::INFINITY, f32::min);
    let half = (aa * 0.5 / size).min(0.012).min(
        gap * if layered || outline {
            (1.0 - INNER) * 0.45
        } else {
            0.45
        },
    );
    let p0 = offset(p, -half);
    let p1 = offset(p, half);
    let inner = scaled(p, INNER);
    let i0 = offset(inner, -half);
    let i1 = offset(inner, half);
    let v = |q: Point, t: f32, a: f32| {
        let [x, y] = rotate(q, lane);
        Vertex {
            x: center[0] + x * size,
            y: center[1] + y * size,
            tint: t,
            opacity: a * opacity,
        }
    };
    for i in 0..N {
        let j = (i + 1) % N;
        let t = if layered {
            if i == 0 || i == N - 1 { 0.65 } else { -0.60 }
        } else {
            tint
        };
        quad(
            v(p0[i], t, 1.),
            v(p1[i], t, 0.),
            v(p1[j], t, 0.),
            v(p0[j], t, 1.),
            emit,
        )?;
        if layered || outline {
            let core = if layered { 1.0 } else { lit.clamp(0., 1.) };
            quad(
                v(i1[i], t, 1.),
                v(p0[i], t, 1.),
                v(p0[j], t, 1.),
                v(i1[j], t, 1.),
                emit,
            )?;
            quad(
                v(i0[i], tint, core),
                v(i1[i], t, 1.),
                v(i1[j], t, 1.),
                v(i0[j], tint, core),
                emit,
            )?;
            if core > 0.0 {
                emit([
                    v([0., 0.], tint, core),
                    v(i0[i], tint, core),
                    v(i0[j], tint, core),
                ])?;
            }
        } else {
            emit([
                v([0., 0.], tint, 1.),
                v(p0[i], tint, 1.),
                v(p0[j], tint, 1.),
            ])?;
        }
    }
    Ok(())
}
// A thin, single-colour AA contour for hit effects. The existing head
// polygons supply the geometry; unlike an Outline skin, the band thickness
// is measured in pixels. All bands partition the silhouette (no overdraw).
// The outer edge is feathered inward, so it cannot spill past its bounds.
pub(super) fn effect_contour<E, const N: usize>(
    contour: impl Fn(f32) -> [Point; N],
    kernel: Point,
    center: Point,
    size: f32,
    lane: usize,
    fill: f32,
    stroke: f32,
    emit: &mut impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    if size <= 0.0 || !size.is_finite() || (fill <= 0.0 && stroke <= 0.0) {
        return Ok(());
    }
    let width = (1.6 / size).clamp(0.012, 0.04);
    let aa = (0.8 / size).min(width * 0.45);
    let outer = contour(0.0);
    let inside = contour(-aa);
    let ring = contour(-width);
    let inner = contour(-width - aa);
    let v = |q: Point, opacity: f32| {
        let [x, y] = rotate(q, lane);
        Vertex {
            x: center[0] + x * size,
            y: center[1] + y * size,
            tint: 0.0,
            opacity,
        }
    };
    for i in 0..N {
        let j = (i + 1) % N;
        let edge = if stroke > 0.0 { stroke } else { fill };
        quad(
            v(outer[i], 0.0),
            v(inside[i], edge),
            v(inside[j], edge),
            v(outer[j], 0.0),
            emit,
        )?;
        if stroke > 0.0 {
            quad(
                v(inside[i], stroke),
                v(ring[i], stroke),
                v(ring[j], stroke),
                v(inside[j], stroke),
                emit,
            )?;
            quad(
                v(ring[i], stroke),
                v(inner[i], fill),
                v(inner[j], fill),
                v(ring[j], stroke),
                emit,
            )?;
            if fill > 0.0 {
                emit([v(kernel, fill), v(inner[i], fill), v(inner[j], fill)])?;
            }
        } else if fill > 0.0 {
            emit([v(kernel, fill), v(inside[i], fill), v(inside[j], fill)])?;
        }
    }
    Ok(())
}
pub(super) fn hit_effect<E>(
    lane: usize,
    center: Point,
    radius: f32,
    fill: f32,
    stroke: f32,
    mut emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    effect_contour(
        |d| offset(HEAD, d),
        [0.0, 0.0],
        center,
        radius * 2.0,
        lane,
        fill,
        stroke,
        &mut emit,
    )
}
pub(super) fn hit_particle<E>(
    center: Point,
    diameter: f32,
    opacity: f32,
    mut emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    effect_contour(
        |d| offset(DIAMOND, d),
        [0.0, 0.0],
        center,
        diameter / 0.70,
        2,
        opacity,
        0.0,
        &mut emit,
    )
}
pub fn head<E>(
    style: Style,
    lane: usize,
    center: Point,
    size: f32,
    aa: f32,
    lit: f32,
    mut emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    polygon(HEAD, center, size, lane, aa, style, lit, 0., 1., &mut emit)
}
pub fn tail<E>(
    style: Style,
    center: Point,
    size: f32,
    aa: f32,
    clip: Option<[f32; 2]>,
    mut emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    polygon(TAIL, center, size, 2, aa, style, 0., 0., 1., &mut |t| {
        clipped(t, clip, &mut emit)
    })
}
fn mark<E>(
    p: &[Point; 6],
    center: Point,
    size: f32,
    aa: f32,
    tint: f32,
    mut emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    // The chevron is not star-shaped about (0,0); use its upper-band centre.
    let q = p.map(|[x, y]| [x, y + 0.055]);
    polygon(
        q,
        [center[0], center[1] - 0.055 * size],
        size,
        2,
        aa,
        Style::Arrow,
        0.,
        tint,
        1.,
        &mut emit,
    )
}
pub fn special<E>(
    style: Style,
    kind: NoteKind,
    lane: usize,
    center: Point,
    size: f32,
    aa: f32,
    mut emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    let tint = if style == Style::ArrowLayered {
        -0.75
    } else {
        0.0
    };
    match kind {
        NoteKind::Mine => {
            polygon(DIAMOND, center, size, 2, aa, style, 0., 0., 1., &mut emit)?;
            polygon(
                CROSS,
                center,
                size,
                2,
                aa,
                Style::Arrow,
                0.,
                tint,
                1.,
                &mut emit,
            )?;
        }
        NoteKind::Lift => {
            polygon(
                HEAD,
                center,
                size * 0.85,
                lane,
                aa,
                style,
                0.,
                0.,
                1.,
                &mut emit,
            )?;
            // The release mark points toward the lane direction, like the head.
            let q = CHEVRON.map(|[x, y]| [x * 0.70, (y + 0.055) * 0.70]);
            let [dx, dy] = rotate([0., -0.055 * 0.70], lane);
            polygon(
                q,
                [center[0] + dx * size, center[1] + dy * size],
                size,
                lane,
                aa,
                Style::Arrow,
                0.,
                tint,
                1.,
                &mut emit,
            )?;
        }
        _ => {}
    }
    Ok(())
}
// Intersect the outermost boundary in the direction of the tail. Each
// rail edge has its own intersection, so sideways arrows also join cleanly.
fn edge(lane: usize, x: f32, scale: f32, dir: f32) -> Option<f32> {
    let p = scaled(HEAD, scale).map(|p| rotate(p, lane));
    let mut best: Option<f32> = None;
    for i in 0..p.len() {
        let a = p[i];
        let b = p[(i + 1) % p.len()];
        if x < a[0].min(b[0]) - 1e-6 || x > a[0].max(b[0]) + 1e-6 {
            continue;
        }
        let y = if (b[0] - a[0]).abs() < 1e-6 {
            if dir > 0. {
                a[1].max(b[1])
            } else {
                a[1].min(b[1])
            }
        } else {
            a[1] + (b[1] - a[1]) * ((x - a[0]) / (b[0] - a[0])).clamp(0., 1.)
        };
        if best.is_none_or(|v| y * dir > v * dir) {
            best = Some(y);
        }
    }
    best
}
fn join(lane: usize, x: f32, scale: f32, dir: f32) -> f32 {
    let outer = edge(lane, x, scale, dir).unwrap_or(0.);
    let inner = edge(lane, x, scale * INNER, dir).unwrap_or(outer);
    (outer + inner) * 0.5
}
fn rect<E>(
    [x, y, w, h]: [f32; 4],
    tint: f32,
    opacity: f32,
    emit: &mut impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    if w <= 0. || h <= 0. {
        return Ok(());
    }
    let v = |x, y| Vertex {
        x,
        y,
        tint,
        opacity,
    };
    quad(v(x, y), v(x + w, y), v(x + w, y + h), v(x, y + h), emit)
}
pub fn sustain<E>(
    style: Style,
    lane: usize,
    roll: bool,
    x: f32,
    y0: f32,
    y1: f32,
    head: f32,
    end: f32,
    size: f32,
    scale: f32,
    aa: f32,
    mut emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    if y1 <= y0
        || size <= 0.
        || scale <= 0.
        || ![x, y0, y1, head, end, size, scale]
            .into_iter()
            .all(f32::is_finite)
    {
        return Ok(());
    }
    let dir = if end >= head { 1. } else { -1. };
    let layered = style == Style::ArrowLayered;
    let cap = end - dir * 0.045 * size;
    if layered {
        if roll {
            rect(
                [x - OUTER * size, y0, 2. * OUTER * size, y1 - y0],
                -0.60,
                1.,
                &mut emit,
            )?;
        } else {
            for dx in [-OUTER, 0.115] {
                rect(
                    [x + dx * size, y0, 0.065 * size, y1 - y0],
                    -0.60,
                    1.,
                    &mut emit,
                )?;
            }
            rect(
                [x - 0.115 * size, y0, 0.23 * size, y1 - y0],
                0.,
                1.,
                &mut emit,
            )?;
        }
    } else {
        for dx in [-OUTER, OUTER - RAIL] {
            let a = head + size * join(lane, dx, scale, dir);
            let b = head + size * join(lane, dx + RAIL, scale, dir);
            if (cap - a) * dir <= 0. || (cap - b) * dir <= 0. {
                continue;
            }
            let v = |dx, y| Vertex {
                x: x + dx * size,
                y,
                tint: 0.,
                opacity: 1.,
            };
            quad(
                v(dx, a),
                v(dx + RAIL, b),
                v(dx + RAIL, cap),
                v(dx, cap),
                &mut |t| clipped(t, Some([y0, y1]), &mut emit),
            )?;
        }
    }
    if !roll {
        return Ok(());
    }
    // Tail-anchored decorative chevrons, clipped to the visible body and
    // kept out of the endpoint outlines. No new timing/roll semantics.
    let start = head + dir * size * 0.50 * scale;
    let stop = end - dir * size * 0.06;
    if (stop - start) * dir <= 0. {
        return Ok(());
    }
    let lo = y0.max(start.min(stop));
    let hi = y1.min(start.max(stop));
    if hi <= lo {
        return Ok(());
    }
    let step = (size * 0.36).max(6.);
    let mut y = lo - (lo - end).rem_euclid(step);
    while y < hi {
        mark(
            &CHEVRON,
            [x, y + step * 0.5],
            size * 0.75,
            aa,
            if layered { 0.65 } else { 0. },
            |t| clipped(t, Some([lo, hi]), &mut emit),
        )?;
        let next = y + step;
        if next <= y {
            break;
        }
        y = next;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn coverage(t: &[[Vertex; 3]], x: f32, y: f32) -> f32 {
        let mut amax = 0.0_f32;
        for &[a, b, c] in t {
            let det = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
            if det.abs() < 1e-7 {
                continue;
            }
            let u = ((x - a.x) * (c.y - a.y) - (y - a.y) * (c.x - a.x)) / det;
            let v = ((b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)) / det;
            let w = 1. - u - v;
            if u >= -1e-5 && v >= -1e-5 && w >= -1e-5 {
                amax = amax.max(w * a.opacity + u * b.opacity + v * c.opacity);
            }
        }
        amax
    }
    #[test]
    fn arrow_mesh_preserves_directions_and_hollow_center() {
        for lane in 0..4 {
            for style in [Style::Arrow, Style::ArrowLayered, Style::ArrowOutline] {
                let mut t = Vec::new();
                head(style, lane, [0., 0.], 100., 1., 0., |v| {
                    t.push(v);
                    Ok::<(), ()>(())
                })
                .unwrap();
                assert!(t.len() < 60);
                assert!(
                    t.iter()
                        .flatten()
                        .all(|v| v.x.abs() < 51.5 && v.y.abs() < 51.5)
                );
                let [x, y] = rotate([0., -40.], lane);
                assert!(coverage(&t, x, y) > 0.99);
                assert_eq!(coverage(&t, 0.1, 0.1) > 0.99, style != Style::ArrowOutline);
                assert!(t.iter().flatten().any(|v| v.opacity == 0.));
            }
        }
    }
    #[test]
    fn diagonal_edge_has_fractional_coverage() {
        let mut t = Vec::new();
        head(Style::Arrow, 2, [0., 0.], 100., 1., 0., |v| {
            t.push(v);
            Ok::<(), ()>(())
        })
        .unwrap();
        // Midpoint of the right diagonal. Offset along its outer normal.
        let l = 50.0_f32.hypot(55.0);
        let nx = 55.0 / l;
        let ny = -50.0 / l;
        assert!((coverage(&t, 25., -19.5) - 0.5).abs() < 0.02);
        assert!(coverage(&t, 25. - nx, -19.5 - ny) > 0.99);
        assert!(coverage(&t, 25. + nx, -19.5 + ny) < 0.001);
    }
    #[test]
    fn outline_receptor_fill_tracks_feedback() {
        let mut t = Vec::new();
        head(Style::ArrowOutline, 2, [0., 0.], 100., 1., 0.65, |v| {
            t.push(v);
            Ok::<(), ()>(())
        })
        .unwrap();
        assert!((coverage(&t, 0.1, 0.1) - 0.65).abs() < 0.001);
    }
    #[test]
    fn rail_edges_join_outer_stroke_for_all_lanes_and_directions() {
        for lane in 0..4 {
            for scale in [0.9, 1., 1.15] {
                for dir in [-1., 1.] {
                    for x in [-OUTER, -OUTER + RAIL, OUTER - RAIL, OUTER] {
                        let a = edge(lane, x, scale, dir).unwrap();
                        let b = edge(lane, x, scale * INNER, dir).unwrap_or(a);
                        let j = join(lane, x, scale, dir);
                        assert!(j * dir >= b * dir - 1e-6 && j * dir <= a * dir + 1e-6);
                    }
                }
            }
        }
    }
    #[test]
    fn outline_body_is_clipped_and_does_not_fill_heads() {
        for lane in 0..4 {
            for (head, end) in [(100., 500.), (500., 100.)] {
                let mut t = Vec::new();
                sustain(
                    Style::ArrowOutline,
                    lane,
                    true,
                    100.,
                    120.,
                    480.,
                    head,
                    end,
                    100.,
                    1.,
                    1.,
                    |v| {
                        t.push(v);
                        Ok::<(), ()>(())
                    },
                )
                .unwrap();
                assert!(!t.is_empty() && t.len() < 1000);
                assert!(t.iter().flatten().all(|v| v.y >= 120. && v.y <= 480.));
                assert!(coverage(&t, 100., head) < 0.001 && coverage(&t, 100., end) < 0.001);
            }
        }
    }
}
