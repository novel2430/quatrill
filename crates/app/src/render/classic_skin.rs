//! Original, flat-filled tribute to the classic dance arrow. Geometry is
//! shared by SDL gameplay/replay and the egui preview; no external textures.
use super::{
    arrow_skin::rotate,
    circle_skin::{Vertex, clipped},
};
use quatrill_core::chart::NoteKind;
use std::sync::OnceLock;

type Point = [f32; 2];
// One continuous symmetric outline, with diagonal wings and a wide shaft.
const HEAD: [Point; 9] = [
    [0., -0.47],
    [0.46, -0.035],
    [0.32, 0.15],
    [0.155, 0.025],
    [0.155, 0.46],
    [-0.155, 0.46],
    [-0.155, 0.025],
    [-0.32, 0.15],
    [-0.46, -0.035],
];
const HEAD_CENTER: Point = [0., -0.23];
const CHEVRON: [Point; 6] = [
    [0., -0.10],
    [0.22, 0.12],
    [0.16, 0.18],
    [0., 0.02],
    [-0.16, 0.18],
    [-0.22, 0.12],
];
const CHEVRON_CENTER: Point = [0., -0.035];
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
const TAIL: [Point; 5] = [
    [-0.19, -0.11],
    [0.19, -0.11],
    [0.19, -0.035],
    [0., 0.11],
    [-0.19, -0.035],
];
const DARK: f32 = -1.0;
const LIGHT: f32 = 0.75;
const HALF_WIDTH: f32 = 0.19;
const TAIL_LENGTH: f32 = 0.22;
pub const IDLE: [u8; 3] = [133, 141, 137];
pub const LIFT: [u8; 3] = [195, 203, 208];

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
        let f = d / (1. + a[0] * b[0] + a[1] * b[1]).max(0.1);
        [p[i][0] + (a[0] + b[0]) * f, p[i][1] + (a[1] + b[1]) * f]
    })
}
// Quadratic corner cuts, sampled at four points. A fixed number of samples
// makes corresponding contours align, without a separate tip polygon.
fn rounded<const N: usize>(p: [Point; N], trim: f32) -> [[Point; 4]; N] {
    std::array::from_fn(|i| {
        let b = p[i];
        let cut = |a: Point| {
            let dx = a[0] - b[0];
            let dy = a[1] - b[1];
            let l = dx.hypot(dy);
            let t = (trim / l).min(0.30);
            [b[0] + dx * t, b[1] + dy * t]
        };
        let a = cut(p[(i + N - 1) % N]);
        let c = cut(p[(i + 1) % N]);
        std::array::from_fn(|j| {
            let t = j as f32 / 3.;
            let u = 1. - t;
            [
                u * u * a[0] + 2. * u * t * b[0] + t * t * c[0],
                u * u * a[1] + 2. * u * t * b[1] + t * t * c[1],
            ]
        })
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
// All contours partition the shape, instead of layering translucent fills.
// Face and outline bands have constant tint; only the outer AA fringe fades.
fn framed<E, const N: usize>(
    p: [Point; N],
    kernel: Point,
    center: Point,
    size: f32,
    lane: usize,
    aa: f32,
    trim: f32,
    border: f32,
    line: f32,
    face: f32,
    emit: &mut impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    if size <= 0. || !size.is_finite() {
        return Ok(());
    }
    let h = (aa * 0.5 / size).min(0.009).min(border * 0.25);
    let outside = rounded(offset(p, h), trim);
    let inside = rounded(offset(p, -h), trim);
    let light = rounded(offset(p, -border), trim);
    let core = rounded(offset(p, -border - line), trim);
    let v = |q: Point, tint, opacity| {
        let [x, y] = rotate(q, lane);
        Vertex {
            x: center[0] + x * size,
            y: center[1] + y * size,
            tint,
            opacity,
        }
    };
    for k in 0..N * 4 {
        let j = (k + 1) % (N * 4);
        let (a, b) = (k / 4, k % 4);
        let (c, d) = (j / 4, j % 4);
        quad(
            v(inside[a][b], DARK, 1.),
            v(outside[a][b], DARK, 0.),
            v(outside[c][d], DARK, 0.),
            v(inside[c][d], DARK, 1.),
            emit,
        )?;
        quad(
            v(light[a][b], DARK, 1.),
            v(inside[a][b], DARK, 1.),
            v(inside[c][d], DARK, 1.),
            v(light[c][d], DARK, 1.),
            emit,
        )?;
        quad(
            v(core[a][b], LIGHT, 1.),
            v(light[a][b], LIGHT, 1.),
            v(light[c][d], LIGHT, 1.),
            v(core[c][d], LIGHT, 1.),
            emit,
        )?;
        emit([
            v(kernel, face, 1.),
            v(core[a][b], face, 1.),
            v(core[c][d], face, 1.),
        ])?;
    }
    Ok(())
}
fn solid<E, const N: usize>(
    p: [Point; N],
    kernel: Point,
    center: Point,
    size: f32,
    lane: usize,
    aa: f32,
    tint: f32,
    emit: &mut impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    if size <= 0. || !size.is_finite() {
        return Ok(());
    }
    let h = (aa * 0.5 / size).min(0.009);
    let outer = offset(p, h);
    let inner = offset(p, -h);
    let v = |q: Point, opacity| {
        let [x, y] = rotate(q, lane);
        Vertex {
            x: center[0] + x * size,
            y: center[1] + y * size,
            tint,
            opacity,
        }
    };
    for i in 0..N {
        let j = (i + 1) % N;
        quad(
            v(inner[i], 1.),
            v(outer[i], 0.),
            v(outer[j], 0.),
            v(inner[j], 1.),
            emit,
        )?;
        emit([v(kernel, 1.), v(inner[i], 1.), v(inner[j], 1.)])?;
    }
    Ok(())
}
pub fn head<E>(
    lane: usize,
    center: Point,
    size: f32,
    aa: f32,
    mut emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    framed(
        HEAD,
        HEAD_CENTER,
        center,
        size,
        lane,
        aa,
        0.035,
        0.045,
        0.018,
        0.,
        &mut emit,
    )
}
// Match Classic's rounded outline, but omit the skin's black/white frame
// from the transient: feedback colour and opacity have their own meaning.
pub(super) fn hit_effect<E>(
    lane: usize,
    center: Point,
    radius: f32,
    fill: f32,
    stroke: f32,
    mut emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    super::arrow_skin::effect_contour(
        |d| {
            let p = rounded(offset(HEAD, d), 0.035);
            std::array::from_fn::<_, 36, _>(|i| p[i / 4][i % 4])
        },
        HEAD_CENTER,
        center,
        radius * 2.0,
        lane,
        fill,
        stroke,
        &mut emit,
    )
}
fn gear() -> &'static [Point; 24] {
    static GEAR: OnceLock<[Point; 24]> = OnceLock::new();
    GEAR.get_or_init(|| {
        std::array::from_fn(|i| {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 24.).sin_cos();
            let r = if i % 2 == 0 { 0.36 } else { 0.29 };
            [r * c, r * s]
        })
    })
}
fn disc<E>(
    center: Point,
    size: f32,
    aa: f32,
    mut emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    static DISC: OnceLock<[Point; 36]> = OnceLock::new();
    let p = *DISC.get_or_init(|| {
        std::array::from_fn(|i| {
            let (s, c) = (i as f32 * std::f32::consts::TAU / 36.).sin_cos();
            [0.18 * c, 0.18 * s]
        })
    });
    // A flat dark center, with a thin pale ring, not a radial gradient.
    framed(
        p,
        [0., 0.],
        center,
        size,
        2,
        aa,
        0.002,
        0.012,
        0.012,
        -0.60,
        &mut emit,
    )
}
fn double_mark<E>(
    lane: usize,
    center: Point,
    size: f32,
    aa: f32,
    lift: bool,
    emit: &mut impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    for dy in [-0.17, 0.17] {
        let [dx, dy] = rotate([0., dy], lane);
        let c = [center[0] + dx * size, center[1] + dy * size];
        if lift {
            framed(
                CHEVRON,
                CHEVRON_CENTER,
                c,
                size,
                lane,
                aa,
                0.018,
                0.017,
                0.006,
                0.,
                emit,
            )?;
        } else {
            solid(CHEVRON, CHEVRON_CENTER, c, size, lane, aa, -0.75, emit)?;
        }
    }
    Ok(())
}
pub fn special<E>(
    kind: NoteKind,
    lane: usize,
    center: Point,
    size: f32,
    aa: f32,
    mut emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    match kind {
        NoteKind::Mine => {
            framed(
                *gear(),
                [0., 0.],
                center,
                size,
                2,
                aa,
                0.009,
                0.028,
                0.012,
                0.,
                &mut emit,
            )?;
            disc(center, size, aa, &mut emit)?;
            solid(CROSS, [0., 0.], center, size * 0.85, 2, aa, 0.75, &mut emit)?;
        }
        NoteKind::Lift => double_mark(lane, center, size, aa, true, &mut emit)?,
        _ => {}
    }
    Ok(())
}
fn rect<E>(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    tint: f32,
    emit: &mut impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    if w <= 0. || h <= 0. {
        return Ok(());
    }
    let v = |x, y| Vertex {
        x,
        y,
        tint,
        opacity: 1.,
    };
    quad(v(x, y), v(x + w, y), v(x + w, y + h), v(x, y + h), emit)
}
pub fn tail<E>(
    center: Point,
    size: f32,
    dir: f32,
    aa: f32,
    clip: Option<[f32; 2]>,
    mut emit: impl FnMut([Vertex; 3]) -> Result<(), E>,
) -> Result<(), E> {
    let lane = if dir >= 0. { 2 } else { 1 };
    let c = [center[0], center[1] - dir * size * TAIL_LENGTH * 0.5];
    framed(
        TAIL,
        [0., -0.015],
        c,
        size,
        lane,
        aa,
        0.012,
        0.025,
        0.012,
        0.,
        &mut |t| clipped(t, clip, &mut emit),
    )
}
pub fn sustain<E>(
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
    let cap = end - dir * size * TAIL_LENGTH;
    if (cap - head) * dir <= 0. {
        return Ok(());
    }
    let lo = y0.max(head.min(cap));
    let hi = y1.min(head.max(cap));
    if hi <= lo {
        return Ok(());
    }
    // Matching dark/bright/face stripes along the full length, no gradients.
    let mut left = x - HALF_WIDTH * size;
    for (w, tint) in [
        (0.025, DARK),
        (0.012, LIGHT),
        (0.306, 0.),
        (0.012, LIGHT),
        (0.025, DARK),
    ] {
        rect(left, lo, w * size, hi - lo, tint, &mut emit)?;
        left += w * size;
    }
    if !roll {
        return Ok(());
    }
    let start = head + dir * size * 0.50 * scale;
    if (cap - start) * dir <= 0. {
        return Ok(());
    }
    let lo = lo.max(start.min(cap));
    let hi = hi.min(start.max(cap));
    if hi <= lo {
        return Ok(());
    }
    // Tail-anchored repeated double chevrons; never imply judgment points.
    let step = (size * 0.43).max(8.);
    let mut y = lo - (lo - end).rem_euclid(step);
    while y < hi {
        double_mark(
            if dir > 0. { 2 } else { 1 },
            [x, y + step * 0.5],
            size * 0.58,
            aa,
            false,
            &mut |t| clipped(t, Some([lo, hi]), &mut emit),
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
    #[test]
    fn head_is_flat_filled_and_antialiased() {
        for lane in 0..4 {
            let mut t = Vec::new();
            head(lane, [0., 0.], 100., 1., |v| {
                t.push(v);
                Ok::<(), ()>(())
            })
            .unwrap();
            assert!(t.len() < 300);
            assert!(
                t.iter()
                    .flatten()
                    .all(|v| v.x.abs() < 50. && v.y.abs() < 50.)
            );
            for tri in &t {
                assert!(tri.iter().all(|v| v.tint == tri[0].tint));
                let [a, b, c] = *tri;
                // A negative winding would expose a folded contour or fan.
                assert!((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x) >= -0.001);
            }
            assert!(t.iter().flatten().any(|v| v.tint == 0. && v.opacity == 1.));
            assert!(
                t.iter()
                    .flatten()
                    .any(|v| v.tint == DARK && v.opacity == 0.)
            );
            assert!(t.iter().flatten().any(|v| v.tint == LIGHT));
        }
    }
    #[test]
    fn tails_point_along_scroll_and_clip() {
        for dir in [-1., 1.] {
            let mut t = Vec::new();
            tail([0., 100.], 100., dir, 1., Some([80., 120.]), |v| {
                t.push(v);
                Ok::<(), ()>(())
            })
            .unwrap();
            assert!(!t.is_empty());
            assert!(t.iter().flatten().all(|v| v.y >= 80. && v.y <= 120.));
            let tip = t
                .iter()
                .flatten()
                .map(|v| (v.y - 100.) * dir)
                .fold(f32::NEG_INFINITY, f32::max);
            assert!(tip.abs() < 2.);
        }
    }
    #[test]
    fn roll_adds_only_clipped_double_marks() {
        for (a, b) in [(0., 400.), (400., 0.)] {
            let mut h = Vec::new();
            let mut r = Vec::new();
            sustain(false, 0., 75., 325., a, b, 80., 1., 1., |v| {
                h.push(v);
                Ok::<(), ()>(())
            })
            .unwrap();
            sustain(true, 0., 75., 325., a, b, 80., 1., 1., |v| {
                r.push(v);
                Ok::<(), ()>(())
            })
            .unwrap();
            assert!(r.len() > h.len());
            assert!(r.iter().flatten().all(|v| v.y >= 75. && v.y <= 325.));
            assert!(r[h.len()..].iter().flatten().all(|v| v.tint == -0.75));
        }
    }
}
