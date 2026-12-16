//! Gameplay diagnostics; read-only, no input focus and no disk writes.
use crate::{metrics::OverlayStats, ui::qds::theme::Theme, ui_canvas::EguiCanvas};
use egui_sdl3::{
    egui::{self, Align2, FontId, Pos2, Rect, Stroke, Vec2},
    sdl3::{self, keyboard::Scancode},
};

/// Never steal a previously valid lane binding. Four lanes cannot occupy all five keys.
pub fn shortcut(keys: &[Scancode; 4]) -> Scancode {
    [
        Scancode::F4,
        Scancode::F5,
        Scancode::F6,
        Scancode::F7,
        Scancode::F8,
    ]
    .into_iter()
    .find(|k| !keys.contains(k))
    .expect("five diagnostic keys for four lanes")
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DisplayInfo {
    pub refresh_hz: Option<f64>,
    pub vsync: Option<i32>,
}
impl DisplayInfo {
    pub fn query(g: &EguiCanvas) -> Self {
        // SDL owns the display mode pointer. Read it immediately on the video thread.
        unsafe {
            let id = sdl3::sys::video::SDL_GetDisplayForWindow(g.painter.canvas.window().raw());
            let refresh_hz = sdl3::sys::video::SDL_GetCurrentDisplayMode(id)
                .as_ref()
                .map(|mode| f64::from(mode.refresh_rate))
                .filter(|v| v.is_finite() && *v > 0.0);
            let mut vsync = 0;
            let ok = sdl3::sys::render::SDL_GetRenderVSync(g.painter.canvas.raw(), &mut vsync);
            Self {
                refresh_hz,
                vsync: ok.then_some(vsync),
            }
        }
    }
    // Baseline uses the slower of active VSync and explicit CPU cap. In
    // unlimited mode the display period is a diagnostic reference, not a cap.
    pub fn target_ms(self, cap: u32) -> Option<f64> {
        let refresh = self.refresh_hz.map(|v| 1000.0 / v);
        let cap = (cap > 0).then(|| 1000.0 / f64::from(cap));
        match (self.vsync, refresh, cap) {
            (Some(v), Some(r), Some(c)) if v != 0 => Some((r * f64::from(v.max(1))).max(c)),
            (Some(v), Some(r), None) if v != 0 => Some(r * f64::from(v.max(1))),
            (_, _, Some(c)) => Some(c),
            (_, r, None) => r,
        }
    }
    pub fn mode(self, requested: bool, cap: u32) -> String {
        let mode = match (self.vsync, cap) {
            (Some(0), 0) => "Unlimited".into(),
            (Some(0), n) => format!("Fixed {n} FPS"),
            (Some(_), 0) => "VSync".into(),
            (Some(_), n) => format!("VSync + {n} FPS cap"),
            (None, _) => "VSync state unknown".into(),
        };
        if self.vsync.is_some_and(|v| (v != 0) != requested) {
            format!("{mode} (request mismatch)")
        } else {
            mode
        }
    }
}

pub fn draw(
    ctx: &egui::Context,
    t: &Theme,
    stats: &OverlayStats,
    display: DisplayInfo,
    requested: bool,
    cap: u32,
    renderer: &str,
    key: Scancode,
    field: f32,
) {
    let screen = ctx.content_rect();
    // Use the left gutter rather than cover moving notes or judgment text.
    let margin = (screen.width() * 0.025).clamp(8.0, 24.0);
    let side = screen.width() * (1.0 - field) * 0.5 - margin - 8.0;
    let width = side.min(252.0).max(0.0);
    let top = screen.top() + margin + 64.0;
    let height = 198.0_f32.min((screen.bottom() - margin - top).max(0.0));
    // Never cover the note field even in a very small window.
    if width < 80.0 || height < 40.0 {
        return;
    }
    let rect = Rect::from_min_size(
        Pos2::new(screen.left() + margin, top),
        Vec2::new(width, height),
    );
    let painter = ctx
        .layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("performance-overlay"),
        ))
        .with_clip_rect(rect.intersect(screen));
    painter.rect_filled(rect, 0.0, t.surface);
    let left = rect.left() + 9.0;
    let right = rect.right() - 9.0;
    let y = rect.top() + 8.0;
    let text = |x, y, align, value: String, size, color| {
        painter.text(
            Pos2::new(x, y),
            align,
            value,
            FontId::monospace(size),
            color,
        );
    };
    text(
        left,
        y,
        Align2::LEFT_TOP,
        format!("PERFORMANCE / {key:?}"),
        10.0,
        t.muted,
    );
    if stats.samples == 0 {
        text(
            left,
            y + 20.0,
            Align2::LEFT_TOP,
            "Collecting frames…".into(),
            12.0,
            t.text,
        );
        return;
    }
    text(
        left,
        y + 16.0,
        Align2::LEFT_TOP,
        format!("{:.1} FPS", stats.fps),
        20.0,
        t.accent,
    );
    if width >= 190.0 {
        text(
            right,
            y + 23.0,
            Align2::RIGHT_TOP,
            format!("{:.2} ms", 1000.0 / stats.fps),
            12.0,
            t.text,
        );
    }
    let mode = display.mode(requested, cap);
    text(left, y + 41.0, Align2::LEFT_TOP, mode, 10.0, t.muted);
    let graph = Rect::from_min_max(Pos2::new(left, y + 58.0), Pos2::new(right, y + 99.0));
    let baseline = display.target_ms(cap);
    let scale = baseline.unwrap_or(16.667).max(1.0) * 2.5;
    let point = |i: usize, v: f64| {
        Pos2::new(
            graph.right() - (stats.history.len() - 1 - i) as f32 * graph.width() / 119.0,
            graph.bottom() - (v / scale).clamp(0.0, 1.0) as f32 * graph.height(),
        )
    };
    if let Some(ms) = baseline {
        let y = graph.bottom() - (ms / scale) as f32 * graph.height();
        painter.line_segment(
            [Pos2::new(left, y), Pos2::new(right, y)],
            Stroke::new(1.0_f32, t.border),
        );
    }
    for (i, pair) in stats.history.windows(2).enumerate() {
        let color = if baseline.is_some_and(|v| pair[1] >= 1.5 * v) {
            t.warning
        } else {
            t.accent
        };
        painter.line_segment(
            [point(i, pair[0]), point(i + 1, pair[1])],
            Stroke::new(1.0_f32, color),
        );
    }
    let hz = display
        .refresh_hz
        .map(|v| format!("{v:.2} Hz"))
        .unwrap_or_else(|| "Hz unknown".into());
    let long = stats
        .long
        .map(|v| v.to_string())
        .unwrap_or_else(|| "—".into());
    let threshold = baseline
        .map(|v| format!("≥{:.1}ms", v * 1.5))
        .unwrap_or_else(|| "threshold n/a".into());
    for (i, line) in [
        format!("P95 {:5.2}  P99 {:5.2} ms", stats.p95, stats.p99),
        format!("Max {:5.2}  Long {long} / {}", stats.max, stats.samples),
        format!(
            "Work {:.2}  Present {:.2} ms",
            stats.mean_work, stats.mean_present
        ),
        format!("{hz} · {renderer}"),
        format!("≤10s · Long {threshold}"),
    ]
    .into_iter()
    .enumerate()
    {
        text(
            left,
            y + 105.0 + i as f32 * 15.0,
            Align2::LEFT_TOP,
            line,
            10.0,
            t.text,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_binding_conflict() {
        assert_eq!(
            shortcut(&[Scancode::D, Scancode::F, Scancode::J, Scancode::K]),
            Scancode::F4
        );
        assert_eq!(
            shortcut(&[Scancode::F4, Scancode::F5, Scancode::F6, Scancode::F7]),
            Scancode::F8
        );
    }
    #[test]
    fn target_uses_effective_mode() {
        let d = DisplayInfo {
            refresh_hz: Some(60.0),
            vsync: Some(1),
        };
        assert_eq!(d.target_ms(120), Some(1000.0 / 60.0));
        assert_eq!(d.target_ms(30), Some(1000.0 / 30.0));
        let d = DisplayInfo {
            vsync: Some(0),
            ..d
        };
        assert_eq!(d.target_ms(120), Some(1000.0 / 120.0));
        assert_eq!(d.target_ms(0), Some(1000.0 / 60.0));
    }
}
