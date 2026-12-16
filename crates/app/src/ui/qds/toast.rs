//! Transient, theme-aware feedback for explicit failures and worker faults.
//! A shared queue survives transitions between Library and Results.
use super::theme::Theme;
use crate::terminal::{self, Style as TermStyle};
use egui_sdl3::egui::{self, Align2, RichText, Stroke};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const LIFETIME: Duration = Duration::from_secs(4);
const MAX_PENDING: usize = 4;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Success,
    Warning,
    Error,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Message {
    kind: Kind,
    text: &'static str,
}
#[derive(Default)]
pub(crate) struct Toasts {
    pending: VecDeque<Message>,
    active: Option<(Message, Instant)>,
}
impl Toasts {
    pub fn error(&mut self, message: &'static str, detail: &str) {
        eprintln!(
            "{} {message} {detail}",
            terminal::stderr().paint(TermStyle::Error, "Quatrill:")
        );
        self.push(message);
    }
    pub fn push(&mut self, message: &'static str) {
        self.enqueue(Kind::Error, message);
    }
    pub fn success(&mut self, message: &'static str) {
        self.enqueue(Kind::Success, message);
    }
    pub fn warning(&mut self, message: &'static str) {
        self.enqueue(Kind::Warning, message);
    }
    pub fn warn_detail(&mut self, message: &'static str, detail: &str) {
        eprintln!(
            "{} {message} {detail}",
            terminal::stderr().paint(TermStyle::Warning, "Quatrill:")
        );
        self.warning(message);
    }
    fn enqueue(&mut self, kind: Kind, text: &'static str) {
        let message = Message { kind, text };
        if self.active.is_some_and(|(m, _)| m == message) || self.pending.contains(&message) {
            return;
        }
        if self.pending.len() == MAX_PENDING {
            self.pending.pop_front();
        }
        self.pending.push_back(message);
    }
    // Session failures take precedence over old background notifications.
    pub fn session_error(&mut self, text: &'static str, detail: &str) {
        eprintln!(
            "{} {text} {detail}",
            terminal::stderr().paint(TermStyle::Error, "Quatrill:")
        );
        let message = Message {
            kind: Kind::Error,
            text,
        };
        if self.active.is_some_and(|(m, _)| m == message) {
            return;
        }
        self.active = None;
        self.pending.retain(|m| *m != message);
        if self.pending.len() == MAX_PENDING {
            self.pending.pop_back();
        }
        self.pending.push_front(message);
    }
    // Do not carry an expired visible notification into a new play attempt.
    pub fn hide_active(&mut self) {
        self.active = None;
    }
    fn advance(&mut self, now: Instant) {
        if self.active.is_some_and(|(_, until)| now >= until) {
            self.active = None;
        }
        if self.active.is_none() {
            self.active = self
                .pending
                .pop_front()
                .map(|message| (message, now + LIFETIME));
        }
    }
    pub fn draw(&mut self, ctx: &egui::Context, t: &Theme) {
        let now = Instant::now();
        self.advance(now);
        let Some((message, until)) = self.active else {
            return;
        };
        let width = (ctx.content_rect().width() - 64.0).clamp(96.0, 360.0);
        let close = egui::Area::new(egui::Id::new("quatrill-toast"))
            .order(egui::Order::Foreground)
            .anchor(
                Align2::RIGHT_BOTTOM,
                [
                    -f32::from(super::header::INSET),
                    -super::bottom_line::TOAST_CLEARANCE,
                ],
            )
            .movable(false)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(t.surface)
                    .stroke(Stroke::new(1.0_f32, t.border))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.set_max_width(width);
                        ui.horizontal(|ui| {
                            let (bar, _) =
                                ui.allocate_exact_size(egui::vec2(3.0, 28.0), egui::Sense::hover());
                            ui.painter().rect_filled(
                                bar,
                                0,
                                match message.kind {
                                    Kind::Success => t.success,
                                    Kind::Warning => t.warning,
                                    Kind::Error => t.danger,
                                },
                            );
                            let text_width =
                                (width - 3.0 - 24.0 - 2.0 * ui.spacing().item_spacing.x).max(1.0);
                            ui.add_sized(
                                [text_width, 28.0],
                                egui::Label::new(
                                    RichText::new(message.text).size(14.0).color(t.text),
                                )
                                .wrap(),
                            );
                            // Pointer-only close: do not register a keyboard-focusable widget.
                            let (rect, r) =
                                ui.allocate_exact_size(egui::vec2(24.0, 28.0), egui::Sense::CLICK);
                            if r.hovered() {
                                ui.painter().rect_filled(rect, 0, t.hover);
                            }
                            ui.painter().text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                "×",
                                egui::FontId::proportional(19.0),
                                t.muted,
                            );
                            r.clicked()
                        })
                        .inner
                    })
                    .inner
            })
            .inner;
        if close {
            self.active = None;
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(until.saturating_duration_since(now));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn error(text: &'static str) -> Message {
        Message {
            kind: Kind::Error,
            text,
        }
    }
    #[test]
    fn duplicate_does_not_extend_lifetime_and_queue_advances() {
        let mut q = Toasts::default();
        let now = Instant::now();
        q.push("A");
        q.advance(now);
        q.push("A");
        q.push("B");
        q.push("B");
        assert_eq!(q.pending.len(), 1);
        q.advance(now + LIFETIME - Duration::from_millis(1));
        assert_eq!(q.active, Some((error("A"), now + LIFETIME)));
        q.advance(now + LIFETIME);
        assert_eq!(q.active, Some((error("B"), now + LIFETIME * 2)));
        q.advance(now + LIFETIME * 2);
        assert!(q.active.is_none());
    }
    #[test]
    fn session_error_precedes_background_queue() {
        let mut q = Toasts::default();
        let now = Instant::now();
        q.push("background");
        q.advance(now);
        q.push("other");
        q.session_error("session", "fixture");
        q.advance(now);
        assert_eq!(q.active, Some((error("session"), now + LIFETIME)));
        assert_eq!(q.pending.front(), Some(&error("other")));
    }
    #[test]
    fn pending_is_bounded() {
        let mut q = Toasts::default();
        for m in ["A", "B", "C", "D", "E"] {
            q.push(m);
        }
        assert_eq!(q.pending.len(), MAX_PENDING);
        assert_eq!(q.pending.front(), Some(&error("B")));
    }
    #[test]
    fn semantic_types_and_hidden_active() {
        let mut q = Toasts::default();
        q.success("same");
        q.warning("same");
        q.push("same");
        q.success("same");
        assert_eq!(q.pending.len(), 3);
        let now = Instant::now();
        q.advance(now);
        assert_eq!(q.active.unwrap().0.kind, Kind::Success);
        q.hide_active();
        q.advance(now);
        assert_eq!(q.active.unwrap().0.kind, Kind::Warning);
    }
}
