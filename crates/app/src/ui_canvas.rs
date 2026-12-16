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
        Self {
            ctx,
            state,
            output: EguiRunOutput::default(),
            painter: Painter::new(window.into_canvas()),
            paint_error: None,
        }
    }
    pub fn on_event(&mut self, event: &sdl3::event::Event) -> egui_sdl3::EventResponse {
        self.state.on_event(self.painter.canvas.window(), event)
    }
    pub fn run(&mut self, f: impl FnMut(&egui::Context)) {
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

#[cfg(test)]
mod tests {
    use super::*;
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
