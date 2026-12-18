use crate::feedback::{Feedback, VISUAL_REFERENCE, receptor_input, receptor_scale, visual_gain};
use crate::{
    scroll::ScrollIndex,
    ui::gameplay::{
        Coloring, DEFAULT_FIELD_OPACITY, DEFAULT_FIELD_WIDTH, DEFAULT_FPS_LIMIT, beat_color_index,
    },
};
use egui_sdl3::sdl3::{
    pixels::Color,
    rect::Rect,
    render::{BlendMode, Canvas, FRect},
    video::Window,
};
use quatrill_content::LoadedChart;
use quatrill_core::{
    LaneState,
    chart::NoteKind,
    judgment::{Engine, State},
    note_y,
};
use serde::{Deserialize, Serialize};

pub mod arrow_skin;
pub mod circle_skin;
pub mod classic_skin;
mod hit_effect;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    #[serde(rename = "arrow-flat", alias = "arrow")]
    Arrow,
    #[serde(rename = "circle-flat", alias = "circle")]
    CircleFlat,
    #[serde(rename = "block-flat", alias = "block")]
    BlockFlat,
    #[serde(rename = "block-layered")]
    BlockLayered,
    #[serde(rename = "block-outline")]
    BlockOutline,
    #[serde(rename = "circle-layered")]
    CircleLayered,
    #[serde(rename = "circle-outline")]
    CircleOutline,
    #[serde(rename = "circle-orbit")]
    CircleOrbit,
    #[serde(rename = "arrow-layered")]
    ArrowLayered,
    #[serde(rename = "arrow-outline")]
    ArrowOutline,
    #[serde(rename = "classic")]
    Classic,
}
impl Style {
    // Preserve all existing option indices for settings navigation.
    pub const CHOICES: [(Self, &'static str); 11] = [
        (Self::Arrow, "Arrow Flat"),
        (Self::CircleFlat, "Circle Flat"),
        (Self::BlockFlat, "Block Flat"),
        (Self::BlockLayered, "Block Layered"),
        (Self::BlockOutline, "Block Outline"),
        (Self::CircleLayered, "Circle Layered"),
        (Self::CircleOutline, "Circle Outline"),
        (Self::CircleOrbit, "Circle Orbit"),
        (Self::ArrowLayered, "Arrow Layered"),
        (Self::ArrowOutline, "Arrow Outline"),
        (Self::Classic, "Classic"),
    ];
    pub fn custom_arrow(self) -> bool {
        matches!(self, Self::ArrowLayered | Self::ArrowOutline)
    }
    pub fn custom_circle(self) -> bool {
        matches!(
            self,
            Self::CircleLayered | Self::CircleOutline | Self::CircleOrbit
        )
    }
    /// Only the new Block skins replace the legacy Block special-note rendering.
    pub fn custom_block(self) -> bool {
        matches!(self, Self::BlockLayered | Self::BlockOutline)
    }
}

// Shared, non-overlapping normalized rectangles for the two new styles.
// Each entry is ([left, top, width, height], tint). Dimensions are in units
// of the original note width, with the hit center at (0,0). No allocations.
// Positive tint mixes toward white; negative tint mixes toward black.
// Deliberately broad, hard-edged bands: 30% highlight, 40% face,
// 30% shadow. The dark side rails frame the inset face. Keep the
// original tap bounds and five non-overlapping draws.
const BLOCK_LAYERED: [([f32; 4], f32); 5] = [
    ([-0.5, -0.16, 1.0, 0.096], 0.65),
    ([-0.5, -0.064, 0.085, 0.128], -0.60),
    ([-0.415, -0.064, 0.83, 0.128], 0.0),
    ([0.415, -0.064, 0.085, 0.128], -0.60),
    ([-0.5, 0.064, 1.0, 0.096], -0.60),
];
const BLOCK_OUTLINE: [([f32; 4], f32); 5] = [
    ([-0.5, -0.16, 1.0, 0.028], 0.0),
    ([-0.5, 0.132, 1.0, 0.028], 0.0),
    ([-0.5, -0.132, 0.028, 0.264], 0.0),
    ([0.472, -0.132, 0.028, 0.264], 0.0),
    ([-0.40, -0.012, 0.80, 0.024], 0.0),
];
pub fn block_parts(style: Style) -> &'static [([f32; 4], f32)] {
    match style {
        Style::BlockLayered => &BLOCK_LAYERED,
        Style::BlockOutline => &BLOCK_OUTLINE,
        _ => &[],
    }
}
pub fn block_tint(rgb: [u8; 3], tint: f32) -> [u8; 3] {
    rgb.map(|v| {
        let v = v as f32;
        let target = if tint >= 0.0 { 255.0 } else { 0.0 };
        (v + (target - v) * tint.abs()).round().clamp(0.0, 255.0) as u8
    })
}
// Small rectangle vocabulary for the native NoteField renderer. Coordinates
// for heads/receptors are in units of note width; bodies use actual pixels.
// Opacity is relative to the caller's color (including ignored/active state).
#[derive(Clone, Copy, Debug)]
pub struct SkinPart {
    pub rect: [f32; 4],
    pub tint: f32,
    pub opacity: f32,
}
impl SkinPart {
    fn new(rect: [f32; 4], tint: f32, opacity: f32) -> Self {
        Self {
            rect,
            tint,
            opacity,
        }
    }
}
fn frame<E>(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    t: f32,
    mut emit: impl FnMut(SkinPart) -> Result<(), E>,
) -> Result<(), E> {
    let t = t.min(w * 0.5).min(h * 0.5);
    for r in [
        [x, y, w, t],
        [x, y + h - t, w, t],
        [x, y + t, t, h - 2.0 * t],
        [x + w - t, y + t, t, h - 2.0 * t],
    ] {
        if r[2] > 0.0 && r[3] > 0.0 {
            emit(SkinPart::new(r, 0.0, 1.0))?;
        }
    }
    Ok(())
}
/// Fixed-size shapes. No per-note allocations or texture resources.
pub fn special_parts<E>(
    style: Style,
    kind: NoteKind,
    mut emit: impl FnMut(SkinPart) -> Result<(), E>,
) -> Result<(), E> {
    debug_assert!(style.custom_block());
    let layered = style == Style::BlockLayered;
    match kind {
        NoteKind::Mine => {
            if layered {
                for (r, t) in [
                    ([-0.23, -0.23, 0.46, 0.085], 0.65),
                    ([-0.23, -0.145, 0.06, 0.315], -0.60),
                    ([0.17, -0.145, 0.06, 0.315], -0.60),
                    ([-0.23, 0.17, 0.46, 0.06], -0.60),
                    ([-0.17, -0.145, 0.34, 0.315], 0.0),
                ] {
                    emit(SkinPart::new(r, t, 1.0))?;
                }
            } else {
                frame(-0.23, -0.23, 0.46, 0.46, 0.028, &mut emit)?;
            }
            // Pixel-sharp X; merge the central crossing instead of drawing it twice.
            for i in 0..7 {
                let y = -0.105 + i as f32 * 0.03;
                let x = (i as f32 - 3.0) * 0.032;
                let t = if layered { -0.75 } else { 0.0 };
                for center in (if i == 3 {
                    [Some(0.0), None]
                } else {
                    [Some(x), Some(-x)]
                })
                .into_iter()
                .flatten()
                {
                    emit(SkinPart::new([center - 0.027, y, 0.054, 0.03], t, 1.0))?;
                }
            }
        }
        NoteKind::Lift => {
            if layered {
                emit(SkinPart::new([-0.45, -0.16, 0.90, 0.075], 0.65, 1.0))?;
                emit(SkinPart::new([-0.45, -0.085, 0.90, 0.245], -0.60, 1.0))?;
                frame(-0.37, -0.065, 0.74, 0.18, 0.022, &mut emit)?;
            } else {
                frame(-0.45, -0.16, 0.90, 0.32, 0.028, &mut emit)?;
            }
            // Release chevron, distinct from an Outline tap's horizontal line.
            for i in 0..4 {
                let x = i as f32 * 0.041;
                let y = -0.045 + i as f32 * 0.027;
                emit(SkinPart::new([x - 0.020, y, 0.040, 0.026], 0.0, 1.0))?;
                if i != 0 {
                    emit(SkinPart::new([-x - 0.020, y, 0.040, 0.026], 0.0, 1.0))?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}
/// Outline receptors have no tap center line. Their interior uses existing
/// input/hit/sustain state, not an independent animation or clock.
pub fn receptor_parts<E>(
    style: Style,
    lit: f32,
    mut emit: impl FnMut(SkinPart) -> Result<(), E>,
) -> Result<(), E> {
    debug_assert!(style.custom_block());
    if style == Style::BlockLayered {
        for &(r, t) in block_parts(style) {
            emit(SkinPart::new(r, t, 1.0))?;
        }
    } else {
        frame(-0.5, -0.16, 1.0, 0.32, 0.035, &mut emit)?;
        if lit > 0.0 {
            emit(SkinPart::new(
                [-0.465, -0.125, 0.93, 0.25],
                0.0,
                lit.clamp(0.0, 1.0),
            ))?;
        }
    }
    Ok(())
}
/// Continuous hold rails or tail-anchored roll stripes. Work is bounded by
/// the clipped visible span, even for a very long hold or off-screen tail.
pub fn sustain_parts<E>(
    style: Style,
    roll: bool,
    x: f32,
    y0: f32,
    y1: f32,
    tail: f32,
    size: f32,
    mut emit: impl FnMut(SkinPart) -> Result<(), E>,
) -> Result<(), E> {
    if y1 <= y0 || size <= 0.0 || ![x, y0, y1, tail, size].into_iter().all(f32::is_finite) {
        return Ok(());
    }
    let h = y1 - y0;
    let layered = style == Style::BlockLayered;
    debug_assert!(style.custom_block());
    let rail = if layered { 0.065 } else { 0.028 };
    let tint = if layered { -0.60 } else { 0.0 };
    emit(SkinPart::new(
        [x - size * 0.18, y0, size * rail, h],
        tint,
        1.0,
    ))?;
    emit(SkinPart::new(
        [x + size * (0.18 - rail), y0, size * rail, h],
        tint,
        1.0,
    ))?;
    let inner_x = x - size * (0.18 - rail);
    let inner_w = size * (0.36 - 2.0 * rail);
    if !roll {
        if layered {
            emit(SkinPart::new([inner_x, y0, inner_w, h], 0.0, 1.0))?;
        }
        return Ok(());
    }
    // Anchor stripes to the actual tail; clipping never restarts the pattern.
    let step = (size * 0.33).max(6.0);
    let band = if layered {
        step * 0.52
    } else {
        (size * 0.028).max(0.7).min(step)
    };
    let mut y = y0 - (y0 - tail).rem_euclid(step);
    while y < y1 {
        let a = y.max(y0);
        let b = (y + band).min(y1);
        if b > a {
            if layered {
                let split = (y + band * 0.30).clamp(a, b);
                if split > a {
                    emit(SkinPart::new([inner_x, a, inner_w, split - a], 0.65, 1.0))?;
                }
                if b > split {
                    emit(SkinPart::new(
                        [inner_x, split, inner_w, b - split],
                        0.0,
                        1.0,
                    ))?;
                }
            } else {
                emit(SkinPart::new([inner_x, a, inner_w, b - a], 0.0, 1.0))?;
            }
        }
        if layered {
            let a = (y + band).max(y0);
            let b = (y + step).min(y1);
            if b > a {
                emit(SkinPart::new([inner_x, a, inner_w, b - a], -0.60, 1.0))?;
            }
        }
        y += step;
    }
    Ok(())
}
pub fn tail_parts<E>(
    style: Style,
    mut emit: impl FnMut(SkinPart) -> Result<(), E>,
) -> Result<(), E> {
    debug_assert!(style.custom_block());
    if style == Style::BlockLayered {
        for (r, t) in [
            ([-0.35, -0.06, 0.70, 0.036], 0.65),
            ([-0.35, -0.024, 0.06, 0.048], -0.60),
            ([0.29, -0.024, 0.06, 0.048], -0.60),
            ([-0.35, 0.024, 0.70, 0.036], -0.60),
            ([-0.29, -0.024, 0.58, 0.048], 0.0),
        ] {
            emit(SkinPart::new(r, t, 1.0))?;
        }
    } else {
        frame(-0.35, -0.06, 0.70, 0.12, 0.024, &mut emit)?;
    }
    Ok(())
}
#[derive(Debug)]
pub struct Settings {
    pub style: Style,
    pub production: bool,
    pub coloring: Coloring,
    pub lane_colors: [[u8; 3]; 4],
    pub beat_colors: [[u8; 3]; 5],
    pub key_labels: [String; 4],
    pub speed: f32,
    pub xmod: bool,
    pub x_multiplier: f32,
    pub density: f32,
    pub width: f32,
    pub opacity: f32,
    pub intensity: f32,
    pub reverse: bool,
    pub animate: bool,
    pub fps_limit: u32,
    pub vsync: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            style: Style::BlockFlat,
            production: false,
            coloring: Coloring::Lane,
            lane_colors: [
                [112, 190, 235],
                [173, 151, 232],
                [112, 190, 235],
                [231, 151, 167],
            ],
            beat_colors: [
                [232, 119, 119],
                [117, 167, 235],
                [170, 214, 126],
                [228, 199, 111],
                [188, 155, 232],
            ],
            key_labels: ["D", "F", "J", "K"].map(str::to_owned),
            speed: 550.0,
            xmod: false,
            x_multiplier: 2.0,
            density: 8.0,
            width: DEFAULT_FIELD_WIDTH,
            opacity: DEFAULT_FIELD_OPACITY,
            intensity: VISUAL_REFERENCE,
            reverse: false,
            animate: true,
            fps_limit: DEFAULT_FPS_LIMIT,
            vsync: false,
        }
    }
}

fn fill(
    c: &mut Canvas<Window>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: Color,
) -> Result<(), String> {
    if w <= 0.0 || h <= 0.0 {
        return Ok(());
    }
    c.set_draw_color(color);
    c.fill_rect(FRect::new(x, y, w, h))
        .map_err(|e| e.to_string())
}
fn outline(
    c: &mut Canvas<Window>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    color: Color,
) -> Result<(), String> {
    c.set_draw_color(color);
    c.draw_rect(FRect::new(x, y, w, h))
        .map_err(|e| e.to_string())
}
fn paint_part(
    c: &mut Canvas<Window>,
    part: SkinPart,
    x: f32,
    y: f32,
    size: f32,
    color: Color,
) -> Result<(), String> {
    let [dx, dy, w, h] = part.rect;
    let [r, g, b] = block_tint([color.r, color.g, color.b], part.tint);
    fill(
        c,
        x + dx * size,
        y + dy * size,
        w * size,
        h * size,
        Color::RGBA(r, g, b, (color.a as f32 * part.opacity).round() as u8),
    )
}
// SDL geometry uses straight-alpha vertex colours with BlendMode::Blend.
// A fixed stack batch keeps allocation out of the per-note render path.
fn paint_mesh(
    c: &mut Canvas<Window>,
    color: Color,
    draw: impl FnOnce(
        &mut dyn FnMut([circle_skin::Vertex; 3]) -> Result<(), String>,
    ) -> Result<(), String>,
) -> Result<(), String> {
    use egui_sdl3::sdl3::sys::{
        pixels::SDL_FColor,
        rect::SDL_FPoint,
        render::{SDL_RenderGeometry, SDL_Vertex},
    };
    use std::mem::MaybeUninit;
    let mut vertices = [const { MaybeUninit::<SDL_Vertex>::uninit() }; 1536];
    let mut len = 0;
    let rgb = [color.r, color.g, color.b];
    let light = block_tint(rgb, 0.65);
    let dark = block_tint(rgb, -0.60);
    let mark = block_tint(rgb, -0.75);
    let flush = |c: &mut Canvas<Window>, vertices: &[MaybeUninit<SDL_Vertex>], len: usize| {
        // SAFETY: only the initialized prefix is submitted, in complete
        // triangles. SDL copies the geometry during the call.
        let ok = unsafe {
            SDL_RenderGeometry(
                c.raw(),
                std::ptr::null_mut(),
                vertices.as_ptr().cast(),
                len as i32,
                std::ptr::null(),
                0,
            )
        };
        if ok {
            Ok(())
        } else {
            Err(egui_sdl3::sdl3::get_error().to_string())
        }
    };
    draw(&mut |tri| {
        if len + 3 > vertices.len() {
            flush(c, &vertices, len)?;
            len = 0;
        }
        for v in tri {
            let [r, g, b] = if v.tint == 0.0 {
                rgb
            } else if v.tint == 0.65 {
                light
            } else if v.tint == -0.60 {
                dark
            } else if v.tint == -0.75 {
                mark
            } else {
                block_tint(rgb, v.tint)
            };
            vertices[len].write(SDL_Vertex {
                position: SDL_FPoint { x: v.x, y: v.y },
                color: SDL_FColor {
                    r: r as f32 / 255.0,
                    g: g as f32 / 255.0,
                    b: b as f32 / 255.0,
                    a: color.a as f32 / 255.0 * v.opacity,
                },
                tex_coord: SDL_FPoint { x: 0.0, y: 0.0 },
            });
            len += 1;
        }
        Ok(())
    })?;
    if len > 0 {
        flush(c, &vertices, len)?;
    }
    Ok(())
}
fn paint_circle(
    c: &mut Canvas<Window>,
    x: f32,
    y: f32,
    size: f32,
    color: Color,
    clip: Option<[f32; 2]>,
    draw: impl FnOnce(&mut dyn FnMut(circle_skin::Part) -> Result<(), String>) -> Result<(), String>,
) -> Result<(), String> {
    paint_mesh(c, color, |emit| {
        draw(&mut |part| part.triangles([x, y], size, 1.0, clip, &mut *emit))
    })
}
fn shape(
    c: &mut Canvas<Window>,
    style: Style,
    lane: usize,
    x: f32,
    y: f32,
    size: f32,
    color: Color,
) -> Result<(), String> {
    c.set_draw_color(color);
    match style {
        Style::BlockFlat => fill(c, x - size * 0.5, y - size * 0.16, size, size * 0.32, color),
        Style::BlockLayered | Style::BlockOutline => {
            for &([dx, dy, w, h], tint) in block_parts(style) {
                let [r, g, b] = block_tint([color.r, color.g, color.b], tint);
                fill(
                    c,
                    x + dx * size,
                    y + dy * size,
                    w * size,
                    h * size,
                    Color::RGBA(r, g, b, color.a),
                )?;
            }
            Ok(())
        }
        Style::CircleFlat | Style::CircleLayered | Style::CircleOutline | Style::CircleOrbit => {
            paint_circle(c, x, y, size, color, None, |emit| {
                circle_skin::head_parts(style, emit)
            })
        }
        Style::Classic => paint_mesh(c, color, |emit| {
            classic_skin::head(lane, [x, y], size, 1.0, emit)
        }),
        Style::Arrow | Style::ArrowLayered | Style::ArrowOutline => paint_mesh(c, color, |emit| {
            arrow_skin::head(style, lane, [x, y], size, 1.0, 0.0, emit)
        }),
    }
}

pub fn draw(
    c: &mut Canvas<Window>,
    s: &Settings,
    lanes: &LaneState,
    seconds: f64,
    now: u64,
    chart: Option<(&LoadedChart, &ScrollIndex)>,
    rate: f64,
    game: Option<(&Engine, &Feedback)>,
    feedback_active: bool,
) -> Result<(), String> {
    // egui may change viewport, clip and blend state. Reset before the game pass.
    c.set_viewport(None::<Rect>);
    c.set_clip_rect(None::<Rect>);
    c.set_scale(1.0, 1.0).map_err(|e| e.to_string())?;
    c.set_blend_mode(BlendMode::Blend);
    let (w, h) = c.output_size().map_err(|e| e.to_string())?;
    if w < 4 || h < 4 {
        return Ok(());
    }
    draw_field(
        c,
        s,
        lanes,
        seconds,
        now,
        chart,
        rate,
        game,
        feedback_active,
        FieldBounds {
            x: 0.0,
            y: 0.0,
            w: w as f32,
            h: h as f32,
        },
    )
}

/// Physical pixel coordinates. The caller owns clipping and render state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FieldBounds {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
#[derive(Clone, Copy, Debug)]
struct FieldGeometry {
    left: f32,
    lane_w: f32,
    top: f32,
    bottom: f32,
    receptor: f32,
    size: f32,
    px_scale: f32,
}
impl FieldGeometry {
    fn new(b: FieldBounds, s: &Settings) -> Self {
        let (w, h) = (b.w, b.h);
        let field = (w * s.width).min(w * 0.55);
        let left = b.x + w * (if s.production { 0.50 } else { 0.70 }) - field / 2.0;
        let lane_w = field / 4.0;
        let top = b.y + h * if s.production { 0.12 } else { 0.045 };
        let bottom = b.y + h * if s.production { 0.88 } else { 0.955 };
        let receptor = b.y
            + if s.reverse {
                h * if s.production { 0.78 } else { 0.82 }
            } else {
                h * if s.production { 0.22 } else { 0.18 }
            };
        let size = if s.production {
            (lane_w * 0.68).min(h * 0.15)
        } else {
            lane_w * 0.68
        };
        Self {
            left,
            lane_w,
            top,
            bottom,
            receptor,
            size,
            px_scale: h / 720.0,
        }
    }
}

// Same note traversal, skin dispatch, sustain, receptor and feedback code for
// the full window and a clipped region inside the egui paint sequence.
fn draw_field(
    c: &mut Canvas<Window>,
    s: &Settings,
    lanes: &LaneState,
    seconds: f64,
    now: u64,
    chart: Option<(&LoadedChart, &ScrollIndex)>,
    rate: f64,
    game: Option<(&Engine, &Feedback)>,
    feedback_active: bool,
    bounds: FieldBounds,
) -> Result<(), String> {
    let h = bounds.h;
    // Center normal gameplay. Keep the right-side stage only in the diagnostic lab.
    let FieldGeometry {
        left,
        lane_w,
        top,
        bottom,
        receptor,
        size,
        px_scale,
    } = FieldGeometry::new(bounds, s);
    let palette = s.lane_colors.map(|[r, g, b]| Color::RGB(r, g, b));
    let beat_palette = s.beat_colors.map(|[r, g, b]| Color::RGB(r, g, b));
    let family = hit_effect::Family::of(s.style);
    let enhanced = feedback_active && game.is_some_and(|(_, f)| f.mode.visual());
    let intensity = visual_gain(s.intensity);
    let local_gain = family.local_gain();
    // Keep the original caps through the reference setting; allow extra
    // headroom above it, while still respecting the 8-bit alpha limit.
    let headroom = intensity.max(1.0);
    let alpha = |value: f32, cap: f32| value.min(cap * headroom).clamp(0.0, 255.0) as u8;
    // Input pulse is independent of the judgment result and visual intensity.
    let input_pulse = |lane: usize| {
        if feedback_active {
            receptor_input(
                now,
                lanes.0[lane]
                    .last_press_ns
                    .max(game.and_then(|(_, f)| f.auto_press[lane])),
            )
        } else {
            0.0
        }
    };
    let hit_feedback = |lane: usize| {
        if enhanced {
            game.and_then(|(_, f)| f.bursts[lane])
                .map_or(0.0, |b| b.receptor_envelope(now) * b.weight * intensity)
        } else {
            0.0
        }
    };
    let scale_for = |p: f32, hit: f32| receptor_scale(p, hit, headroom);
    let sustain = |lane: usize| {
        feedback_active
            && game.is_some_and(|(g, _)| match g.active_kind(lane) {
                Some(NoteKind::Hold) => g.key_down(lane),
                Some(NoteKind::Roll) => true,
                _ => false,
            })
    };
    for lane in 0..4 {
        let x = left + lane_w * lane as f32;
        let state = lanes.0[lane];
        let cx = x + lane_w * 0.5;
        fill(
            c,
            x + 1.0,
            top,
            lane_w - 2.0,
            bottom - top,
            Color::RGBA(4, 8, 15, (s.opacity * 255.0) as u8),
        )?;
        if feedback_active && state.down {
            fill(
                c,
                x + 1.0,
                top,
                lane_w - 2.0,
                bottom - top,
                Color::RGBA(88, 155, 207, 14),
            )?;
        }
        if !enhanced || intensity == 0.0 {
            continue;
        }
        if sustain(lane) {
            let a = (58.0 * intensity) as u8;
            fill(
                c,
                x + 2.0,
                top,
                2.0,
                bottom - top,
                Color::RGBA(136, 218, 222, a),
            )?;
            fill(
                c,
                x + lane_w - 4.0,
                top,
                2.0,
                bottom - top,
                Color::RGBA(136, 218, 222, a),
            )?;
            if family == hit_effect::Family::Block {
                fill(
                    c,
                    cx - size * 0.55,
                    receptor - size * 0.55,
                    size * 1.10,
                    size * 1.10,
                    Color::RGBA(136, 218, 222, (40.0 * intensity) as u8),
                )?;
            } else {
                let radius = hit_effect::fit_radius(size * 0.55, receptor, top, bottom);
                let opacity =
                    (40.0 * intensity * local_gain).clamp(0.0, 255.0) as u8 as f32 / 255.0;
                paint_mesh(c, Color::RGB(136, 218, 222), |emit| {
                    family.silhouette(lane, [cx, receptor], radius, opacity, 0.0, &mut *emit)
                })?;
            }
        }
        if let Some(b) = game.and_then(|(_, f)| f.bursts[lane]) {
            let e = b.envelope(now) * b.weight * intensity;
            if e <= 0.0 {
                continue;
            }
            let phase = b.phase(now);
            let (r, g, bl) = if b.mine {
                (246, 93, 86)
            } else if b.roll {
                (143, 224, 169)
            } else {
                (132, 202, 247)
            };
            // Low-alpha lane flash behind notes. Local afterglow is the same envelope.
            fill(
                c,
                x + 1.0,
                top,
                lane_w - 2.0,
                bottom - top,
                Color::RGBA(r, g, bl, alpha(e * 38.0, 48.0)),
            )?;
            let radius = (size * (0.57 + phase * 0.20)).min(lane_w * 0.47);
            if family == hit_effect::Family::Block {
                let yr = (receptor - radius).max(top);
                let yb = (receptor + radius).min(bottom);
                fill(
                    c,
                    cx - radius,
                    yr,
                    radius * 2.0,
                    yb - yr,
                    Color::RGBA(r, g, bl, alpha(e * 84.0, 108.0)),
                )?;
                outline(
                    c,
                    cx - radius,
                    yr,
                    radius * 2.0,
                    yb - yr,
                    Color::RGBA(r, g, bl, alpha(e * 220.0, 255.0)),
                )?;
                // Compact bright core at the receptor, behind notes, rather than a stronger full-lane flash.
                let core = (size * 0.46).min(radius);
                let core_top = (receptor - core * 0.35).max(top);
                let core_bottom = (receptor + core * 0.35).min(bottom);
                fill(
                    c,
                    cx - core,
                    core_top,
                    core * 2.0,
                    core_bottom - core_top,
                    Color::RGBA(r, g, bl, alpha(e * 128.0, 150.0)),
                )?;
                // At most four particles per lane, emitted away from incoming notes.
                let away = if s.reverse { 1.0 } else { -1.0 };
                for i in 0..4 {
                    let dx = if i % 2 == 0 { -1.0 } else { 1.0 };
                    let xx = cx + dx * size * (0.23 + phase * (0.16 + (i / 2) as f32 * 0.07));
                    let yy = receptor + away * size * (0.20 + (i / 2) as f32 * 0.20 + phase * 0.36);
                    let d = (size * 0.065).clamp(1.0, 4.5);
                    if xx - d >= x && xx + d <= x + lane_w && yy - d >= top && yy + d <= bottom {
                        fill(
                            c,
                            xx - d * 0.5,
                            yy - d * 0.5,
                            d,
                            d,
                            Color::RGBA(r, g, bl, alpha(e * 210.0, 240.0)),
                        )?;
                    }
                }
            } else {
                let radius = hit_effect::fit_radius(radius, receptor, top, bottom);
                let core = (size * 0.46).min(radius);
                let opacity = |value, cap| alpha(value, cap) as f32 / 255.0;
                let local = e * local_gain;
                let (fill_alpha, stroke_alpha, core_alpha, particle_alpha) = (
                    opacity(local * 84.0, 108.0),
                    opacity(local * 220.0, 255.0),
                    opacity(local * 128.0, 150.0),
                    opacity(e * 210.0, 240.0),
                );
                // One bounded mesh stream per active lane. All shapes sit
                // behind notes. Compensate local silhouettes only; keep the
                // original particle and full-lane alpha rules.
                paint_mesh(c, Color::RGB(r, g, bl), |emit| {
                    family.silhouette(
                        lane,
                        [cx, receptor],
                        radius,
                        fill_alpha,
                        stroke_alpha,
                        &mut *emit,
                    )?;
                    family.silhouette(lane, [cx, receptor], core, core_alpha, 0.0, &mut *emit)?;
                    let away = if s.reverse { 1.0 } else { -1.0 };
                    for i in 0..4 {
                        let dx = if i % 2 == 0 { -1.0 } else { 1.0 };
                        let xx = cx + dx * size * (0.23 + phase * (0.16 + (i / 2) as f32 * 0.07));
                        let yy =
                            receptor + away * size * (0.20 + (i / 2) as f32 * 0.20 + phase * 0.36);
                        let d = (size * 0.065).clamp(1.0, 4.5);
                        if xx - d >= x && xx + d <= x + lane_w && yy - d >= top && yy + d <= bottom
                        {
                            family.particle([xx, yy], d, particle_alpha, &mut *emit)?;
                        }
                    }
                    Ok(())
                })?;
            }
        }
    }
    // Synthetic time-based sequence: deterministic pattern, no chart parsing or judgment.
    let speed = s.speed * px_scale;
    if let Some((loaded, index)) = chart {
        let chart = &loaded.chart;
        // C-style: constant pixels per real second at the selected playback rate.
        let scale = speed / rate.clamp(0.5, 2.0) as f32;
        let span = h as f64 / scale as f64;
        let lo = ((seconds - 0.20 * rate) * 1e6) as i64;
        let hi = ((seconds + span) * 1e6) as i64;
        let beat = if s.xmod { loaded.beat_at(seconds) } else { 0.0 };
        let displayed = if s.xmod {
            loaded.displayed_beat(beat)
        } else {
            0.0
        };
        let x_scale = 64.0
            * s.x_multiplier as f64
            * px_scale as f64
            * if s.xmod {
                loaded.scroll_speed(beat, seconds)
            } else {
                1.0
            };
        // For a zero SPEEDS multiplier every note would collapse onto the receptor.
        // Use a bounded time neighborhood in that exceptional case.
        let (time_indices, scroll_indices) =
            if s.xmod && x_scale.is_finite() && x_scale.abs() > 1e-6 && displayed.is_finite() {
                let reach = h as f64 / x_scale.abs();
                (0..0, index.visible(displayed - reach, displayed + reach))
            } else {
                (chart.visible_range(lo, hi), &[][..])
            };
        let candidates = time_indices.chain(scroll_indices.iter().copied());
        let y_at = |i: usize, tail: bool| {
            let n = &chart.notes()[i];
            if s.xmod && x_scale.is_finite() && displayed.is_finite() {
                let (a, b) = index.positions[i];
                note_y(
                    receptor,
                    if tail { b - displayed } else { a - displayed },
                    x_scale as f32,
                    s.reverse,
                )
            } else {
                note_y(
                    receptor,
                    (if tail {
                        n.end_us.unwrap_or(n.hit_us)
                    } else {
                        n.hit_us
                    }) as f64
                        / 1e6
                        - seconds,
                    scale,
                    s.reverse,
                )
            }
        };
        let color_for = |kind: NoteKind, lane: usize, judgable: bool, row: i32| {
            if !judgable {
                Color::RGBA(130, 138, 153, 110)
            } else {
                match kind {
                    NoteKind::Mine => Color::RGB(242, 100, 95),
                    NoteKind::Lift => Color::RGB(236, 205, 108),
                    NoteKind::Roll => Color::RGB(148, 213, 160),
                    _ => {
                        if s.coloring == Coloring::Beat {
                            beat_palette[beat_color_index(row)]
                        } else {
                            palette[lane]
                        }
                    }
                }
            }
        };
        // Bodies first, then heads. Cull by actual visible time, not frame count.
        for i in candidates.clone() {
            let n = &chart.notes()[i];
            let state = game.map(|(g, _)| g.state(i)).unwrap_or(State::Pending);
            if !matches!(state, State::Pending | State::Active | State::Ignored) {
                continue;
            }
            if let Some(end) = n.end_us {
                if end < lo {
                    continue;
                }
                let lane = n.lane as usize;
                let x = left + lane_w * (lane as f32 + 0.5);
                let active_head = state == State::Active && n.hit_us <= (seconds * 1e6) as i64;
                let a = if active_head {
                    receptor
                } else {
                    y_at(i, false)
                };
                let b = y_at(i, true);
                let y0 = a.min(b).max(top);
                let y1 = a.max(b).min(bottom);
                let color = color_for(n.kind, lane, n.judgable, n.row);
                let body = if state == State::Active {
                    Color::RGBA(195, 235, 255, 210)
                } else if !n.judgable {
                    Color::RGBA(130, 138, 153, 55)
                } else if n.kind == NoteKind::Roll {
                    Color::RGBA(148, 213, 160, 120)
                } else {
                    let [r, g, b] = if s.coloring == Coloring::Beat {
                        s.beat_colors[beat_color_index(n.row)]
                    } else {
                        s.lane_colors[lane]
                    };
                    Color::RGBA(r, g, b, 120)
                };
                if s.style == Style::Classic {
                    let head_scale = if active_head {
                        scale_for(input_pulse(lane), hit_feedback(lane))
                    } else {
                        1.0
                    };
                    // Classic's solid body is more opaque; ignored notes keep their existing dim alpha.
                    let body = if n.judgable {
                        Color::RGBA(body.r, body.g, body.b, 210)
                    } else {
                        body
                    };
                    let dir = if b >= a { 1.0 } else { -1.0 };
                    paint_mesh(c, body, |emit| {
                        classic_skin::sustain(
                            n.kind == NoteKind::Roll,
                            x,
                            y0,
                            y1,
                            a,
                            b,
                            size,
                            head_scale,
                            1.0,
                            emit,
                        )
                    })?;
                    if b >= top && b <= bottom {
                        paint_mesh(c, color, |emit| {
                            classic_skin::tail([x, b], size, dir, 1.0, Some([top, bottom]), emit)
                        })?;
                    }
                } else if s.style.custom_arrow() {
                    let head_scale = if active_head {
                        scale_for(input_pulse(lane), hit_feedback(lane))
                    } else {
                        1.0
                    };
                    paint_mesh(c, body, |emit| {
                        arrow_skin::sustain(
                            s.style,
                            lane,
                            n.kind == NoteKind::Roll,
                            x,
                            y0,
                            y1,
                            a,
                            b,
                            size,
                            head_scale,
                            1.0,
                            emit,
                        )
                    })?;
                    if b >= top && b <= bottom {
                        paint_mesh(c, color, |emit| {
                            arrow_skin::tail(s.style, [x, b], size, 1.0, Some([top, bottom]), emit)
                        })?;
                    }
                } else if s.style.custom_circle() {
                    let head_scale = if active_head {
                        scale_for(input_pulse(lane), hit_feedback(lane))
                    } else {
                        1.0
                    };
                    paint_circle(c, 0.0, 0.0, 1.0, body, Some([top, bottom]), |emit| {
                        circle_skin::sustain_parts(
                            s.style,
                            n.kind == NoteKind::Roll,
                            x,
                            y0,
                            y1,
                            a,
                            b,
                            size,
                            head_scale,
                            emit,
                        )
                    })?;
                    if b >= top && b <= bottom {
                        paint_circle(c, x, b, size, color, Some([top, bottom]), |emit| {
                            circle_skin::tail_parts(s.style, emit)
                        })?;
                    }
                } else if s.style.custom_block() {
                    sustain_parts(
                        s.style,
                        n.kind == NoteKind::Roll,
                        x,
                        y0,
                        y1,
                        b,
                        size,
                        |part| paint_part(c, part, 0.0, 0.0, 1.0, body),
                    )?;
                    if b >= top && b <= bottom {
                        tail_parts(s.style, |part| paint_part(c, part, x, b, size, color))?;
                    }
                } else {
                    fill(c, x - size * 0.18, y0, size * 0.36, y1 - y0, body)?;
                    if b >= top && b <= bottom {
                        fill(c, x - size * 0.35, b - 2.0, size * 0.7, 4.0, color)?;
                    }
                }
            }
        }
        for i in candidates {
            let n = &chart.notes()[i];
            if game.is_some_and(|(g, _)| !matches!(g.state(i), State::Pending | State::Ignored)) {
                continue;
            }
            if n.hit_us < lo {
                continue;
            }
            let y = y_at(i, false);
            if y < top + size * 0.5 || y > bottom - size * 0.5 {
                continue;
            }
            let lane = n.lane as usize;
            let x = left + lane_w * (lane as f32 + 0.5);
            let color = color_for(n.kind, lane, n.judgable, n.row);
            match n.kind {
                NoteKind::Mine | NoteKind::Lift if s.style == Style::Classic => {
                    let color = if n.kind == NoteKind::Lift && n.judgable {
                        let [r, g, b] = classic_skin::LIFT;
                        Color::RGB(r, g, b)
                    } else {
                        color
                    };
                    paint_mesh(c, color, |emit| {
                        classic_skin::special(n.kind, lane, [x, y], size, 1.0, emit)
                    })?;
                }
                NoteKind::Mine | NoteKind::Lift if s.style.custom_arrow() => {
                    paint_mesh(c, color, |emit| {
                        arrow_skin::special(s.style, n.kind, lane, [x, y], size, 1.0, emit)
                    })?
                }
                NoteKind::Mine | NoteKind::Lift if s.style.custom_circle() => {
                    paint_circle(c, x, y, size, color, None, |emit| {
                        circle_skin::special_parts(s.style, n.kind, emit)
                    })?
                }
                NoteKind::Mine | NoteKind::Lift if s.style.custom_block() => {
                    special_parts(s.style, n.kind, |part| {
                        paint_part(c, part, x, y, size, color)
                    })?
                }
                NoteKind::Mine => {
                    outline(
                        c,
                        x - size * 0.23,
                        y - size * 0.23,
                        size * 0.46,
                        size * 0.46,
                        color,
                    )?;
                    fill(c, x - 2.0, y - size * 0.23, 4.0, size * 0.46, color)?;
                }
                NoteKind::Lift => outline(
                    c,
                    x - size * 0.45,
                    y - size * 0.16,
                    size * 0.9,
                    size * 0.32,
                    color,
                )?,
                _ => shape(c, s.style, lane, x, y, size, color)?,
            }
        }
    } else {
        let step = 1.0 / s.density as f64;
        let first = (seconds / step).ceil() as i64;
        let last = first + ((h / speed.max(1.0)) as f64 / step).ceil() as i64 + 1;
        for i in first..last {
            let y = note_y(receptor, i as f64 * step - seconds, speed, s.reverse);
            if y < top + size * 0.5 || y > bottom - size * 0.5 {
                continue;
            }
            let lane = (i * 3 + i / 7).rem_euclid(4) as usize;
            let x = left + lane_w * (lane as f32 + 0.5);
            shape(c, s.style, lane, x, y, size, palette[lane])?;
            if i % 7 == 0 {
                let other = (lane + 2) % 4;
                shape(
                    c,
                    s.style,
                    other,
                    left + lane_w * (other as f32 + 0.5),
                    y,
                    size,
                    palette[other],
                )?;
            }
        }
    }
    for lane in 0..4 {
        let state = lanes.0[lane];
        let x = left + lane_w * (lane as f32 + 0.5);
        let p = input_pulse(lane);
        let color = if feedback_active && state.down || p > 0.20 {
            Color::RGB(225, 245, 255)
        } else if enhanced && intensity > 0.0 && sustain(lane) {
            Color::RGB(148, 213, 187)
        } else {
            Color::RGB(89, 111, 138)
        };
        // Immediate press/release pulse even on empty hits. No wait for chord detection.
        let hit = hit_feedback(lane);
        let scale = scale_for(p, hit);
        if s.style == Style::Classic {
            let rgb = [color.r, color.g, color.b];
            let base = if rgb == [89, 111, 138] {
                classic_skin::IDLE
            } else {
                rgb
            };
            let [r, g, b] = block_tint(base, hit.clamp(0.0, 0.65));
            paint_mesh(c, Color::RGB(r, g, b), |emit| {
                classic_skin::head(lane, [x, receptor], size * scale, 1.0, emit)
            })?;
        } else if s.style.custom_block() || s.style.custom_circle() || s.style.custom_arrow() {
            let held: f32 = if feedback_active && state.down {
                0.65
            } else if enhanced && intensity > 0.0 && sustain(lane) {
                0.45
            } else {
                0.0
            };
            let lit = held.max((p * 0.65).max(hit * 0.85).min(0.85));
            let [r, g, b] = block_tint([color.r, color.g, color.b], hit.clamp(0.0, 0.65));
            if s.style.custom_arrow() {
                paint_mesh(c, Color::RGB(r, g, b), |emit| {
                    arrow_skin::head(s.style, lane, [x, receptor], size * scale, 1.0, lit, emit)
                })?;
            } else if s.style.custom_circle() {
                paint_circle(
                    c,
                    x,
                    receptor,
                    size * scale,
                    Color::RGB(r, g, b),
                    None,
                    |emit| circle_skin::receptor_parts(s.style, lit, emit),
                )?;
            } else {
                receptor_parts(s.style, lit, |part| {
                    paint_part(c, part, x, receptor, size * scale, Color::RGB(r, g, b))
                })?;
            }
        } else {
            let [r, g, b] = block_tint([color.r, color.g, color.b], hit.clamp(0.0, 0.65));
            shape(
                c,
                s.style,
                lane,
                x,
                receptor,
                size * scale,
                Color::RGB(r, g, b),
            )?;
        }
    }
    // Key legends are useful in the diagnostic lab, not during production play.
    if !s.production {
        c.set_draw_color(Color::RGB(190, 207, 224));
        for (i, key) in s.key_labels.iter().enumerate() {
            c.draw_debug_text(
                key.as_str(),
                (
                    left + lane_w * (i as f32 + 0.5) - 4.0 * key.len() as f32,
                    if s.reverse { bottom + 4.0 } else { top + 4.0 },
                ),
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

// A fixed musical sample, not a Session. Use a consistent constant tempo
// and row timestamps, covering every beat palette entry and special note.
const PREVIEW_SECONDS: f64 = -1.375;
const PREVIEW_SPEED: f32 = 115.2;
fn preview_sample() -> &'static (LoadedChart, ScrollIndex) {
    use quatrill_core::chart::Note;
    static SAMPLE: std::sync::OnceLock<(LoadedChart, ScrollIndex)> = std::sync::OnceLock::new();
    SAMPLE.get_or_init(|| {
        let time = |row: i32| (row as f64 / 96.0 * 1e6).round() as i64;
        let notes = [
            (0, 0, NoteKind::Tap, None),
            (2, 72, NoteKind::Hold, Some(216)),
            (1, 112, NoteKind::Roll, Some(228)),
            (3, 156, NoteKind::Tap, None),
            (0, 198, NoteKind::Tap, None),
            (1, 16, NoteKind::Tap, None),
            (3, 36, NoteKind::Mine, None),
            (3, 216, NoteKind::Lift, None),
        ]
        .into_iter()
        .map(|(lane, row, kind, tail_row)| Note {
            lane,
            row,
            kind,
            hit_us: time(row),
            tail_row,
            end_us: tail_row.map(time),
            judgable: true,
            keysound_index: None,
        })
        .collect();
        let chart = quatrill_content::transient_constant_bpm_chart(120.0, notes);
        let index = ScrollIndex::new(&chart);
        (chart, index)
    })
}

/// Owned paint payload: no Session, SDL handle, texture or audio ownership.
/// Fixed C-mod framing keeps all sample kinds visible as options are edited.
pub(crate) struct PreviewPaint {
    settings: Settings,
}
impl PreviewPaint {
    pub(crate) fn new(options: &crate::ui::gameplay::Options) -> Self {
        let mut settings = Settings::default();
        options.apply(&mut settings);
        settings.production = true;
        settings.xmod = false;
        settings.speed = PREVIEW_SPEED;
        Self { settings }
    }
    pub(crate) fn draw(&self, c: &mut Canvas<Window>, bounds: FieldBounds) -> Result<(), String> {
        if bounds.w < 4.0 || bounds.h < 4.0 {
            return Ok(());
        }
        fill(
            c,
            bounds.x,
            bounds.y,
            bounds.w,
            bounds.h,
            Color::RGB(41, 54, 62),
        )?;
        let (chart, index) = preview_sample();
        draw_field(
            c,
            &self.settings,
            &LaneState::default(),
            PREVIEW_SECONDS,
            0,
            Some((chart, index)),
            1.0,
            None,
            false,
            bounds,
        )
    }
}

#[cfg(test)]
mod preview_tests;

#[cfg(test)]
mod block_style_tests;
