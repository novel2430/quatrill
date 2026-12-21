//! SDL canvas bridge for egui's premultiplied RGBA output.
//! Keep egui-sdl3's event/platform handling and frame collection; own only
//! texture uploads and the geometry pass, whose blend mode must match egui.
use crate::terminal::{self, Style as TermStyle};
use egui_sdl3::{EguiRunOutput, State, egui, sdl3};
use sdl3::sys::{
    blendmode::SDL_BLENDMODE_BLEND_PREMULTIPLIED,
    pixels::SDL_FColor,
    rect::SDL_FPoint,
    render::{SDL_RenderGeometry, SDL_SetRenderDrawBlendMode, SDL_SetTextureBlendMode, SDL_Vertex},
};
use sdl3::{
    pixels::{Color, PixelFormat},
    rect::Rect,
    render::{BlendMode, Canvas, Texture},
    video::Window,
};
use std::{collections::HashMap, time::Duration};

pub struct EguiCanvas {
    ctx: egui::Context,
    state: State,
    output: EguiRunOutput,
    pub painter: Painter,
    paint_error: Option<String>,
}

impl EguiCanvas {
    pub fn new(window: Window) -> Self {
        let ctx = egui::Context::default();
        let state = State::new(&window, ctx.clone(), egui::ViewportId::ROOT);
        let mut this = Self {
            ctx,
            state,
            output: EguiRunOutput::default(),
            painter: Painter::new(window.into_canvas()),
            paint_error: None,
        };
        this.sync_window_metrics();
        this
    }
    fn sync_window_metrics(&mut self) {
        let window = self.painter.canvas.window();
        if self.state.get_window_size() != window.size()
            || self.state.get_drawable_size() != window.size_in_pixels()
        {
            self.state.sync_window_size(window);
        }
    }
    pub fn on_event(&mut self, event: &sdl3::event::Event) -> egui_sdl3::EventResponse {
        self.sync_window_metrics();
        let native_ppp =
            native_pixel_density(self.state.get_window_size(), self.state.get_drawable_size());
        let adjusted = scale_pointer_event_for_egui_sdl3(event, native_ppp);
        let event = adjusted.as_ref().unwrap_or(event);
        self.state.on_event(self.painter.canvas.window(), event)
    }
    pub fn run(&mut self, f: impl FnMut(&egui::Context)) {
        self.sync_window_metrics();
        self.output.update(&self.ctx, &mut self.state, f);
    }
    pub fn repaint_delay(&self) -> Duration {
        self.output.repaint_delay
    }
    pub fn clear(&mut self, c: [u8; 4]) {
        self.painter
            .canvas
            .set_draw_color(Color::RGBA(c[0], c[1], c[2], c[3]));
        self.painter.canvas.clear();
    }
    pub fn paint(&mut self) {
        let scale = self.output.pixels_per_point;
        let (delta, shapes) = self.output.take();
        let meshes = self.ctx.tessellate(shapes, scale);
        match self.painter.paint(scale, delta, meshes) {
            Ok(()) => self.paint_error = None,
            Err(e) => {
                if self.paint_error.as_ref() != Some(&e) {
                    eprintln!(
                        "{} {e}",
                        terminal::stderr().paint(TermStyle::Warning, "Quatrill UI paint:")
                    );
                }
                self.paint_error = Some(e);
            }
        }
    }
    pub fn present(&mut self) {
        self.painter.canvas.present();
    }
}

/// Standalone textures are renderer-scoped, not automatically freed by SDL's
/// unsafe_textures binding. The runtime drops activities before this canvas.
pub(crate) struct OwnedTexture(Option<Texture>);
impl OwnedTexture {
    pub(crate) fn new(texture: Texture) -> Self {
        Self(Some(texture))
    }
    pub(crate) fn get(&self) -> &Texture {
        self.0.as_ref().expect("live texture")
    }
    pub(crate) fn get_mut(&mut self) -> &mut Texture {
        self.0.as_mut().expect("live texture")
    }
}
impl Drop for OwnedTexture {
    fn drop(&mut self) {
        if let Some(t) = self.0.take() {
            unsafe {
                t.destroy();
            }
        }
    }
}

pub struct Painter {
    pub canvas: Canvas<Window>,
    textures: HashMap<egui::TextureId, OwnedTexture>,
    vertices: Vec<SDL_Vertex>,
    premultiplied: bool,
}
impl Painter {
    fn new(mut canvas: Canvas<Window>) -> Self {
        let legacy = std::env::var("QUATRILL_UI_LEGACY_BLEND").ok().as_deref() == Some("1");
        // Probe once; some SDL renderers cannot implement every blend mode.
        let supported = if legacy {
            false
        } else {
            let creator = canvas.texture_creator();
            match creator.create_texture_streaming(PixelFormat::RGBA32, 1, 1) {
                Ok(tex) => {
                    let tex = OwnedTexture::new(tex);
                    unsafe {
                        SDL_SetTextureBlendMode(tex.get().raw(), SDL_BLENDMODE_BLEND_PREMULTIPLIED)
                            && SDL_SetRenderDrawBlendMode(
                                canvas.raw(),
                                SDL_BLENDMODE_BLEND_PREMULTIPLIED,
                            )
                    }
                }
                Err(_) => false,
            }
        };
        canvas.set_blend_mode(BlendMode::Blend);
        eprintln!(
            "{} alpha={}",
            terminal::stderr().paint(TermStyle::Heading, "Quatrill UI:"),
            if supported {
                "premultiplied"
            } else if legacy {
                "legacy (requested)"
            } else {
                "legacy (renderer unsupported)"
            }
        );
        Self {
            canvas,
            textures: HashMap::new(),
            vertices: Vec::new(),
            premultiplied: supported,
        }
    }
    fn free(&mut self, id: egui::TextureId) {
        drop(self.textures.remove(&id));
    }
    fn destroy(&mut self) {
        self.textures.clear();
    }
    fn upload_texture(
        &mut self,
        id: egui::TextureId,
        delta: &egui::epaint::ImageDelta,
    ) -> Result<(), String> {
        let egui::ImageData::Color(img) = &delta.image;
        let (w, h) = (img.width() as u32, img.height() as u32);
        if delta.pos.is_none()
            && self.textures.get(&id).is_some_and(|t| {
                let q = t.get().query();
                q.width != w || q.height != h
            })
        {
            self.free(id);
        }
        if !self.textures.contains_key(&id) {
            if delta.pos.is_some() {
                return Err(format!("partial update for missing texture {id:?}"));
            }
            let creator = self.canvas.texture_creator();
            let mut tex = OwnedTexture::new(
                creator
                    .create_texture_streaming(PixelFormat::RGBA32, w, h)
                    .map_err(|e| e.to_string())?,
            );
            if self.premultiplied {
                if !unsafe {
                    SDL_SetTextureBlendMode(tex.get().raw(), SDL_BLENDMODE_BLEND_PREMULTIPLIED)
                } {
                    return Err(sdl3::get_error().to_string());
                }
            } else {
                tex.get_mut().set_blend_mode(BlendMode::Blend);
            }
            // Linear sampling is appropriate for glyph coverage and scaled artwork.
            tex.get_mut()
                .set_scale_mode(sdl3::render::ScaleMode::Linear);
            self.textures.insert(id, tex);
        }
        // Color32 is packed premultiplied RGBA. Borrow the existing pixel
        // allocation; SDL copies synchronously during update. No high-water
        // scratch buffer retained for the lifetime of the application.
        let pixels = rgba_bytes(&img.pixels);
        let rect = delta.pos.map(|[x, y]| Rect::new(x as i32, y as i32, w, h));
        self.textures
            .get_mut(&id)
            .unwrap()
            .get_mut()
            .update(rect, pixels, w as usize * 4)
            .map_err(|e| e.to_string())
    }
    fn paint(
        &mut self,
        scale: f32,
        delta: egui::TexturesDelta,
        meshes: Vec<egui::ClippedPrimitive>,
    ) -> Result<(), String> {
        let result = (|| {
            for (id, image) in &delta.set {
                self.upload_texture(*id, image)?;
            }
            self.canvas.set_scale(1.0, 1.0).map_err(|e| e.to_string())?;
            self.canvas.set_viewport(None::<Rect>);
            let (w, h) = self.canvas.output_size().map_err(|e| e.to_string())?;
            if w == 0 || h == 0 {
                return Ok(());
            }
            if self.premultiplied
                && !unsafe {
                    SDL_SetRenderDrawBlendMode(self.canvas.raw(), SDL_BLENDMODE_BLEND_PREMULTIPLIED)
                }
            {
                return Err(sdl3::get_error().to_string());
            }
            let mut last_clip = None;
            let mut callback_error = None;
            for job in meshes {
                let mesh = match job.primitive {
                    egui::epaint::Primitive::Mesh(mesh) => mesh,
                    egui::epaint::Primitive::Callback(callback) => {
                        // Only registered, typed native payloads can draw. A
                        // callback never receives the texture store or renderer
                        // ownership, and cannot reorder subsequent egui meshes.
                        let Some(preview) = callback
                            .callback
                            .downcast_ref::<crate::render::PreviewPaint>()
                        else {
                            continue;
                        };
                        let Some((bounds, clip)) =
                            native_region(callback.rect, job.clip_rect, scale, w, h)
                        else {
                            continue;
                        };
                        self.canvas.set_clip_rect(clip);
                        self.canvas.set_blend_mode(BlendMode::Blend);
                        let result = preview.draw(&mut self.canvas, bounds);
                        // Preview draws absolute pixels and never touches scale,
                        // viewport or render target. Restore egui's blend mode
                        // even if native drawing fails; invalidate the clip cache.
                        if self.premultiplied
                            && !unsafe {
                                SDL_SetRenderDrawBlendMode(
                                    self.canvas.raw(),
                                    SDL_BLENDMODE_BLEND_PREMULTIPLIED,
                                )
                            }
                        {
                            return Err(sdl3::get_error().to_string());
                        }
                        last_clip = None;
                        if let Err(e) = result {
                            callback_error.get_or_insert(e);
                        }
                        continue;
                    }
                };
                if mesh.indices.is_empty() || mesh.vertices.is_empty() {
                    continue;
                }
                let Some(clip) = pixel_clip(job.clip_rect, scale, w, h) else {
                    continue;
                };
                if last_clip != Some(clip) {
                    self.canvas.set_clip_rect(clip);
                    last_clip = Some(clip);
                }
                let texture = self
                    .textures
                    .get(&mesh.texture_id)
                    .ok_or_else(|| format!("missing UI texture {:?}", mesh.texture_id))?
                    .get()
                    .raw();
                self.vertices.clear();
                self.vertices.reserve(mesh.vertices.len());
                for v in &mesh.vertices {
                    let c = v.color;
                    self.vertices.push(SDL_Vertex {
                        position: SDL_FPoint {
                            x: v.pos.x * scale,
                            y: v.pos.y * scale,
                        },
                        color: SDL_FColor {
                            r: c.r() as f32 / 255.0,
                            g: c.g() as f32 / 255.0,
                            b: c.b() as f32 / 255.0,
                            a: c.a() as f32 / 255.0,
                        },
                        tex_coord: SDL_FPoint {
                            x: v.uv.x,
                            y: v.uv.y,
                        },
                    });
                }
                // egui indices are u32; SDL consumes the same 32-bit representation.
                let ok = unsafe {
                    SDL_RenderGeometry(
                        self.canvas.raw(),
                        texture,
                        self.vertices.as_ptr(),
                        self.vertices.len() as i32,
                        mesh.indices.as_ptr().cast(),
                        mesh.indices.len() as i32,
                    )
                };
                if !ok {
                    return Err(sdl3::get_error().to_string());
                }
            }
            callback_error.map_or(Ok(()), Err)
        })();
        self.canvas.set_clip_rect(None::<Rect>);
        self.canvas.set_blend_mode(BlendMode::Blend);
        for id in delta.free {
            self.free(id);
        }
        result
    }
}

fn rgba_bytes(pixels: &[egui::Color32]) -> &[u8] {
    bytemuck::cast_slice(pixels)
}

impl Drop for Painter {
    fn drop(&mut self) {
        self.destroy();
    }
}

// Round endpoints independently, not an already-truncated width. Clamp first
// so unbounded egui clips and fractional DPI never produce invalid SDL rects.
fn pixel_clip(r: egui::Rect, scale: f32, w: u32, h: u32) -> Option<Rect> {
    let edge = |v: f32, limit: u32| (v * scale).round().clamp(0.0, limit as f32) as i32;
    let (l, t, r, b) = (
        edge(r.min.x, w),
        edge(r.min.y, h),
        edge(r.max.x, w),
        edge(r.max.y, h),
    );
    if r <= l || b <= t {
        None
    } else {
        Some(Rect::new(l, t, (r - l) as u32, (b - t) as u32))
    }
}

// Keep the original layout bounds even when partially scrolled off screen.
// Clipping may shrink the visible area but must never resize the playfield.
fn native_region(
    rect: egui::Rect,
    clip: egui::Rect,
    scale: f32,
    w: u32,
    h: u32,
) -> Option<(crate::render::FieldBounds, Rect)> {
    let [x, y, r, b] =
        [rect.min.x, rect.min.y, rect.max.x, rect.max.y].map(|v| (v * scale).round());
    if !scale.is_finite()
        || scale <= 0.0
        || ![x, y, r, b].into_iter().all(f32::is_finite)
        || r <= x
        || b <= y
    {
        return None;
    }
    let visible = pixel_clip(rect.intersect(clip), scale, w, h)?;
    Some((
        crate::render::FieldBounds {
            x,
            y,
            w: r - x,
            h: b - y,
        },
        visible,
    ))
}

/// Backing pixel density (`drawable_width / logical_width`) matching
/// `egui_sdl3::native_pixels_per_point`, falling back to `1.0` when degenerate.
fn native_pixel_density(window_size: (u32, u32), drawable_size: (u32, u32)) -> f32 {
    let (win_w, win_h) = window_size;
    let (draw_w, _draw_h) = drawable_size;
    if win_w > 0 && win_h > 0 && draw_w > 0 {
        draw_w as f32 / win_w as f32
    } else {
        1.0
    }
}

/// Compensate for `egui-sdl3 0.4.0` dividing SDL3 logical pointer coordinates
/// by `zoom_factor * native_pixels_per_point`.
///
/// SDL3 mouse events already arrive in window logical points, and `egui-sdl3`'s
/// touch handler multiplies normalized coordinates by logical `window_size`
/// before calling the same `pos_in_points` divisor. Pre-scaling by the window's
/// `native_pixels_per_point` restores `logical_pos / zoom_factor` on HiDPI
/// displays while leaving 1x scaling untouched.
fn scale_pointer_event_for_egui_sdl3(
    event: &sdl3::event::Event,
    native_ppp: f32,
) -> Option<sdl3::event::Event> {
    if !native_ppp.is_finite() || native_ppp <= 0.0 || (native_ppp - 1.0).abs() <= f32::EPSILON {
        return None;
    }
    let mut scaled = match event {
        sdl3::event::Event::MouseMotion { .. }
        | sdl3::event::Event::MouseButtonDown { .. }
        | sdl3::event::Event::MouseButtonUp { .. }
        | sdl3::event::Event::FingerDown { .. }
        | sdl3::event::Event::FingerUp { .. }
        | sdl3::event::Event::FingerMotion { .. } => event.clone(),
        _ => return None,
    };
    match &mut scaled {
        sdl3::event::Event::MouseMotion { x, y, .. }
        | sdl3::event::Event::MouseButtonDown { x, y, .. }
        | sdl3::event::Event::MouseButtonUp { x, y, .. }
        | sdl3::event::Event::FingerDown { x, y, .. }
        | sdl3::event::Event::FingerUp { x, y, .. }
        | sdl3::event::Event::FingerMotion { x, y, .. } => {
            *x *= native_ppp;
            *y *= native_ppp;
        }
        _ => unreachable!(),
    }
    Some(scaled)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_pixel_density_handles_standard_hidpi_and_degenerate_sizes() {
        assert_eq!(native_pixel_density((1200, 760), (1200, 760)), 1.0);
        assert_eq!(native_pixel_density((1200, 760), (2400, 1520)), 2.0);
        assert_eq!(native_pixel_density((1200, 760), (1800, 1140)), 1.5);
        assert_eq!(native_pixel_density((0, 760), (2400, 1520)), 1.0);
        assert_eq!(native_pixel_density((1200, 0), (2400, 1520)), 1.0);
        assert_eq!(native_pixel_density((1200, 760), (0, 0)), 1.0);
    }
    #[test]
    fn pointer_event_scaling_compensates_hidpi_and_skips_1x_and_non_pointer() {
        let motion = sdl3::event::Event::MouseMotion {
            timestamp: 1,
            window_id: 2,
            which: 3,
            mousestate: sdl3::mouse::MouseState::from_sdl_state(0),
            x: 600.0,
            y: 380.0,
            xrel: 4.0,
            yrel: -2.0,
        };
        assert!(scale_pointer_event_for_egui_sdl3(&motion, 1.0).is_none());
        assert!(scale_pointer_event_for_egui_sdl3(&motion, 0.0).is_none());
        assert!(scale_pointer_event_for_egui_sdl3(&motion, f32::NAN).is_none());

        let scaled = scale_pointer_event_for_egui_sdl3(&motion, 2.0).unwrap();
        match scaled {
            sdl3::event::Event::MouseMotion {
                x, y, xrel, yrel, ..
            } => {
                assert_eq!((x, y), (1200.0, 760.0));
                assert_eq!((xrel, yrel), (4.0, -2.0));
            }
            other => panic!("unexpected event: {other:?}"),
        }

        let down = sdl3::event::Event::MouseButtonDown {
            timestamp: 1,
            window_id: 2,
            which: 3,
            mouse_btn: sdl3::mouse::MouseButton::Left,
            clicks: 1,
            x: 300.0,
            y: 200.0,
        };
        match scale_pointer_event_for_egui_sdl3(&down, 1.5).unwrap() {
            sdl3::event::Event::MouseButtonDown { x, y, .. } => {
                assert_eq!((x, y), (450.0, 300.0));
            }
            other => panic!("unexpected event: {other:?}"),
        }

        let up = sdl3::event::Event::MouseButtonUp {
            timestamp: 1,
            window_id: 2,
            which: 3,
            mouse_btn: sdl3::mouse::MouseButton::Right,
            clicks: 1,
            x: 1200.0,
            y: 760.0,
        };
        match scale_pointer_event_for_egui_sdl3(&up, 2.0).unwrap() {
            sdl3::event::Event::MouseButtonUp { x, y, .. } => {
                assert_eq!((x, y), (2400.0, 1520.0));
            }
            other => panic!("unexpected event: {other:?}"),
        }

        let finger = sdl3::event::Event::FingerDown {
            timestamp: 1,
            touch_id: 1,
            finger_id: 2,
            x: 0.5,
            y: 0.25,
            dx: 0.0,
            dy: 0.0,
            pressure: 1.0,
            window_id: 2,
        };
        match scale_pointer_event_for_egui_sdl3(&finger, 2.0).unwrap() {
            sdl3::event::Event::FingerDown { x, y, .. } => {
                assert_eq!((x, y), (1.0, 0.5));
            }
            other => panic!("unexpected event: {other:?}"),
        }

        let wheel = sdl3::event::Event::MouseWheel {
            timestamp: 1,
            window_id: 2,
            which: 3,
            x: 0.0,
            y: -3.0,
            direction: sdl3::mouse::MouseWheelDirection::Normal,
            mouse_x: 600.0,
            mouse_y: 380.0,
            integer_x: 0,
            integer_y: -3,
        };
        assert!(scale_pointer_event_for_egui_sdl3(&wheel, 2.0).is_none());
    }
    #[test]
    fn upload_bytes_match_previous_rgba_conversion() {
        let pixels = [
            egui::Color32::TRANSPARENT,
            egui::Color32::from_rgb(17, 93, 211),
            egui::Color32::from_rgba_premultiplied(12, 34, 56, 78),
            egui::Color32::from_rgba_unmultiplied(240, 80, 10, 127),
            egui::Color32::WHITE,
        ];
        let previous: Vec<u8> = pixels
            .iter()
            .flat_map(|c| [c.r(), c.g(), c.b(), c.a()])
            .collect();
        assert_eq!(rgba_bytes(&pixels), previous.as_slice());
        assert!(rgba_bytes(&[]).is_empty());
    }
    #[test]
    fn native_region_preserves_layout_under_partial_clip_and_dpi() {
        let r = egui::Rect::from_min_max(egui::pos2(10.0, -20.0), egui::pos2(210.0, 100.0));
        let clip = egui::Rect::from_min_max(egui::pos2(30.0, 0.0), egui::pos2(180.0, 80.0));
        let (b, c) = native_region(r, clip, 1.5, 800, 600).unwrap();
        assert_eq!(
            b,
            crate::render::FieldBounds {
                x: 15.0,
                y: -30.0,
                w: 300.0,
                h: 180.0
            }
        );
        assert_eq!(c, Rect::new(45, 0, 225, 120));
    }
    #[test]
    fn native_region_rejects_empty_and_invalid() {
        let r = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(20.0, 20.0));
        let clip = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(20.0, 20.0));
        assert!(native_region(r, clip, 1.0, 800, 600).is_none());
        assert!(native_region(r, r, f32::NAN, 800, 600).is_none());
        assert!(native_region(r, r, 0.0, 800, 600).is_none());
    }
    #[test]
    fn clip_rounds_endpoints() {
        let r = egui::Rect::from_min_max(egui::pos2(10.2, 20.7), egui::pos2(100.8, 200.7));
        assert_eq!(
            pixel_clip(r, 1.0, 1200, 760),
            Some(Rect::new(10, 21, 91, 180))
        );
    }
    #[test]
    fn clip_clamps_to_framebuffer() {
        let r = egui::Rect::from_min_max(egui::pos2(-10.0, -2.0), egui::pos2(1000.0, 1000.0));
        assert_eq!(
            pixel_clip(r, 1.25, 800, 600),
            Some(Rect::new(0, 0, 800, 600))
        );
    }
    #[test]
    fn clip_skips_empty() {
        let r = egui::Rect::from_min_max(egui::pos2(900.0, 0.0), egui::pos2(1000.0, 10.0));
        assert_eq!(pixel_clip(r, 1.0, 800, 600), None);
    }
}
