//! P2-R03: persistent gameplay options, audio-clock transport and presentation.
use super::{
    navigation::controller::TargetKind,
    session_nav::{Action as SA, SessionNav},
};
use super::{qds::icons::Icon, qds::widgets as qw};
use crate::{
    feedback::{
        ComboAnimation, ComboVisual, JudgmentVisual, Mode, Sound, VISUAL_REFERENCE, visual_gain,
    },
    game::Game,
    render::{Settings, Style},
    ticks_ns,
};
use egui_sdl3::{
    egui::{self, Align2, Color32, FontId, Pos2, Rect, Vec2},
    sdl3::keyboard::Scancode,
};
use quatrill_content::LoadedChart;
use quatrill_core::judgment::Judgment;
use quatrill_media::{Audio, Command};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Coloring {
    Lane,
    Beat,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hud {
    Standard,
    Minimal,
}

/// Default fraction of the viewport occupied by the four-lane field.
pub const DEFAULT_FIELD_WIDTH: f32 = 0.30;
pub const DEFAULT_FIELD_OPACITY: f32 = 0.65;
pub const DEFAULT_BACKGROUND_BRIGHTNESS: f32 = 0.20;
/// Default gameplay presentation: fixed 120 FPS, independent of VSync.
pub const DEFAULT_FPS_LIMIT: u32 = 120;
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub style: Style,
    pub coloring: Coloring,
    pub hud: Hud,
    pub reverse: bool,
    pub speed: f32,
    pub xmod: bool,
    pub x_multiplier: f32,
    pub width: f32,
    pub opacity: f32,
    pub keys: [String; 4],
    pub visual_intensity: f32,
    pub hit_sound: Sound,
    pub hit_volume: f32,
    pub dynamic_feedback: bool,
    pub hud_animation: bool,
    pub background_brightness: f32,
    pub background_video: bool,
    pub music_volume: f32,
    pub offset_ms: f64,
    pub visual_offset_ms: f64,
    pub vsync: bool,
    pub fps_limit: u32,
    pub lane_colors: [[u8; 3]; 4],
    pub beat_colors: [[u8; 3]; 5],
}
impl Default for Options {
    fn default() -> Self {
        Self {
            style: Style::BlockFlat,
            coloring: Coloring::Lane,
            hud: Hud::Standard,
            reverse: false,
            speed: 550.0,
            xmod: false,
            x_multiplier: 2.0,
            width: DEFAULT_FIELD_WIDTH,
            opacity: DEFAULT_FIELD_OPACITY,
            visual_intensity: VISUAL_REFERENCE,
            hit_sound: Sound::Percussive,
            hit_volume: quatrill_media::DEFAULT_HIT_VOLUME,
            dynamic_feedback: true,
            hud_animation: true,
            background_brightness: DEFAULT_BACKGROUND_BRIGHTNESS,
            background_video: true,
            music_volume: 0.75,
            offset_ms: 0.0,
            visual_offset_ms: 0.0,
            vsync: false,
            fps_limit: DEFAULT_FPS_LIMIT,
            keys: ["D", "F", "J", "K"].map(str::to_owned),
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
        }
    }
}
fn bounded(x: f32, lo: f32, hi: f32, default: f32) -> f32 {
    if x.is_finite() {
        x.clamp(lo, hi)
    } else {
        default
    }
}
impl Options {
    pub fn normalize(&mut self) {
        let d = Self::default();
        self.speed = bounded(self.speed, 150.0, 1200.0, d.speed);
        self.x_multiplier = bounded(self.x_multiplier, 0.25, 10.0, d.x_multiplier);
        self.width = bounded(self.width, 0.25, 0.55, d.width);
        self.opacity = bounded(self.opacity, 0.0, 1.0, d.opacity);
        self.visual_intensity = bounded(self.visual_intensity, 0.0, 1.0, d.visual_intensity);
        self.hit_volume = bounded(self.hit_volume, 0.0, 1.0, d.hit_volume);
        self.background_brightness = bounded(
            self.background_brightness,
            0.0,
            1.0,
            d.background_brightness,
        );
        self.music_volume = bounded(self.music_volume, 0.0, 1.0, d.music_volume);
        self.offset_ms = crate::timing::normalize_ms(self.offset_ms);
        self.visual_offset_ms = crate::timing::normalize_ms(self.visual_offset_ms);
        self.fps_limit = self.fps_limit.min(1000);
        if self.bindings().is_err() {
            self.keys = d.keys;
        }
    }
    /// Applying calibration must never change the other offset or any play option.
    pub fn apply_calibration(&mut self, mode: crate::calibration::Mode, value: f64) {
        let value = crate::timing::normalize_ms(value);
        match mode {
            crate::calibration::Mode::Audio => self.offset_ms = value,
            crate::calibration::Mode::Visual => self.visual_offset_ms = value,
        }
    }
    pub fn reset_gameplay(&mut self) {
        // Timing now has its own section and explicit Reset controls.
        let (global, visual) = (self.offset_ms, self.visual_offset_ms);
        *self = Self::default();
        self.offset_ms = global;
        self.visual_offset_ms = visual;
    }
    pub fn bindings(&self) -> Result<[Scancode; 4], String> {
        let mut result = [Scancode::D, Scancode::F, Scancode::J, Scancode::K];
        for (i, name) in self.keys.iter().enumerate() {
            if name.contains('\0') {
                return Err("Invalid key name".into());
            }
            let key = Scancode::from_name(name.trim())
                .filter(|k| *k != Scancode::Unknown)
                .ok_or_else(|| format!("Unknown key: {name}"))?;
            if matches!(
                key,
                Scancode::Escape | Scancode::F1 | Scancode::F2 | Scancode::F3
            ) {
                return Err(format!("Reserved control: {name}"));
            }
            if result[..i].contains(&key) {
                return Err("Each lane needs a different key".into());
            }
            result[i] = key;
        }
        Ok(result)
    }
    pub fn feedback_mode(&self) -> Mode {
        if self.dynamic_feedback {
            Mode::H3
        } else {
            Mode::H2
        }
    }
    pub fn apply(&self, s: &mut Settings) {
        s.intensity = self.visual_intensity;
        s.style = self.style;
        s.speed = self.speed;
        s.xmod = self.xmod;
        s.x_multiplier = self.x_multiplier;
        s.width = self.width;
        s.opacity = self.opacity;
        s.reverse = self.reverse;
        s.coloring = self.coloring;
        s.lane_colors = self.lane_colors;
        s.beat_colors = self.beat_colors;
        s.key_labels = self.keys.clone();
    }
}
/// StepMania rows use 48 units per beat. More unusual subdivisions share Other.
pub fn beat_color_index(row: i32) -> usize {
    let r = row.rem_euclid(48);
    if r == 0 {
        0
    } else if r % 24 == 0 {
        1
    } else if r % 16 == 0 {
        2
    } else if r % 12 == 0 {
        3
    } else {
        4
    }
}

/// Consistent editable value and Reset; narrow panels wrap the label first.
#[allow(dead_code)]
pub fn offset_control(ui: &mut egui::Ui, label: &str, value: &mut f64, help: &str) -> bool {
    let mut focused = false;
    let wide = ui.available_width() >= 300.0;
    if !wide {
        ui.label(label).on_hover_text(help);
    }
    ui.horizontal_wrapped(|ui| {
        if wide {
            ui.allocate_ui_with_layout(
                egui::vec2(120.0, 0.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(label).on_hover_text(help);
                },
            );
        }
        let response = ui
            .add_sized(
                [100.0, ui.spacing().interact_size.y],
                egui::DragValue::new(value)
                    .range(-500.0..=500.0)
                    .speed(0.1)
                    .fixed_decimals(1)
                    .suffix(" ms"),
            )
            .on_hover_text(help);
        focused = response.has_focus();
        if ui.button("Reset").clicked() {
            *value = 0.0;
            response.surrender_focus();
            focused = false;
        }
        *value = crate::timing::normalize_ms(*value);
    });
    focused
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Running,
    Pausing,
    Paused,
    Countdown { until: u64 },
    Resuming,
    Restarting { epoch: u64 },
    Seeking { epoch: u64 },
}
impl Default for Transport {
    fn default() -> Self {
        Self::Running
    }
}
impl Transport {
    pub fn accepts_input(self) -> bool {
        matches!(self, Self::Running)
    }
    pub fn observe(&mut self, position: Option<(f64, u64, bool)>, now: u64) -> Option<Command> {
        match *self {
            Self::Pausing if position.is_some_and(|(_, _, p)| !p) => *self = Self::Paused,
            Self::Countdown { until } if now >= until => {
                *self = Self::Resuming;
                return Some(Command::Playing(true));
            }
            Self::Resuming if position.is_some_and(|(_, _, p)| p) => *self = Self::Running,
            Self::Seeking { epoch } if position.is_some_and(|(_, e, p)| e > epoch && !p) => {
                *self = Self::Paused
            }
            Self::Restarting { epoch } if position.is_some_and(|(_, e, _)| e > epoch) => {
                *self = Self::Running
            }
            _ => {}
        }
        None
    }
    pub fn toggle(&mut self, a: &Audio, j: &mut Game, now: u64) {
        if j.complete && !j.restart_pending {
            return;
        }
        match *self {
            Self::Running | Self::Resuming => self.pause(a, j, now),
            Self::Paused if j.replaying() => {
                if a.try_send(Command::Playing(true)) {
                    *self = Self::Resuming;
                }
            }
            Self::Paused => {
                *self = Self::Countdown {
                    until: now.saturating_add(3_000_000_000),
                }
            }
            Self::Countdown { .. } => *self = Self::Paused,
            _ => {}
        }
    }
    pub fn pause(&mut self, a: &Audio, j: &mut Game, now: u64) {
        if j.complete && !j.restart_pending {
            return;
        }
        match *self {
            Self::Running | Self::Resuming => {
                if a.try_send(Command::Playing(false)) {
                    j.clear(a, now);
                    *self = Self::Pausing;
                }
            }
            Self::Countdown { .. } => *self = Self::Paused,
            _ => {}
        }
    }
    pub fn retry(&mut self, a: &Audio, j: &mut Game, now: u64) {
        if matches!(self, Self::Restarting { .. } | Self::Seeking { .. }) {
            return;
        }
        if let Some((_, epoch, _)) = a.position_at(now) {
            if a.try_send(Command::Restart) {
                j.restart_from(epoch);
                *self = Self::Restarting { epoch };
            }
        }
    }
    pub fn can_seek(self) -> bool {
        matches!(self, Self::Running | Self::Paused)
    }
    pub fn seek(&mut self, a: &Audio, j: &mut Game, now: u64, seconds: f64) {
        if !self.can_seek() || !j.replaying() || j.complete || !seconds.is_finite() {
            return;
        }
        if let Some((_, epoch, _)) = a.position_at(now) {
            if a.try_send(Command::SeekPaused(seconds.clamp(j.start, j.end))) {
                j.seek_from(epoch);
                *self = Self::Seeking { epoch };
            }
        }
    }
    fn countdown(self, now: u64) -> Option<u64> {
        if let Self::Countdown { until } = self {
            Some(until.saturating_sub(now).div_ceil(1_000_000_000).max(1))
        } else {
            None
        }
    }
}
#[derive(Default)]
pub struct Actions {
    pub toggle: bool,
    pub retry: bool,
    pub exit: bool,
    pub watch_replay: bool,
    pub view_history: bool,
    pub seek: Option<f64>,
    pub replay_speed: Option<f64>,
}
fn snap_pixel(v: f32, scale: f32) -> f32 {
    (v * scale).round() / scale
}
fn label(
    p: &egui::Painter,
    pos: Pos2,
    align: Align2,
    text: impl ToString,
    size: f32,
    color: Color32,
) {
    let scale = p.pixels_per_point();
    let galley = p.layout_no_wrap(
        text.to_string(),
        FontId::proportional(snap_pixel(size, scale).max(1.0 / scale)),
        color,
    );
    // Snap the final top-left position, not just its center/right anchor.
    let origin = align.anchor_size(pos, galley.size()).min;
    p.galley(
        Pos2::new(snap_pixel(origin.x, scale), snap_pixel(origin.y, scale)),
        galley,
        color,
    );
}
pub fn progress(seconds: f64, start: f64, end: f64) -> f32 {
    if end <= start {
        0.0
    } else {
        ((seconds - start) / (end - start)).clamp(0.0, 1.0) as f32
    }
}
/// Row origins in logical points, with gaps between measured text bounds.
fn feedback_row_offsets(h: [f32; 4]) -> [f32; 4] {
    let combo = h[0] + 8.0;
    let caption = combo + h[1] + 5.0;
    [0.0, combo, caption, caption + h[2] + 7.0]
}
fn feedback_stack_top(
    receptor: f32,
    gap: f32,
    height: f32,
    reverse: bool,
    top: f32,
    bottom: f32,
) -> f32 {
    let desired = if reverse {
        receptor - gap - height
    } else {
        receptor + gap
    };
    desired.clamp(top, (bottom - height).max(top))
}
/// HUD is drawn in logical points, independent of application light/dark palette.
pub struct ReplayControls {
    draft: Option<f64>,
    pub speed: f64,
}
impl ReplayControls {
    pub fn new() -> Self {
        Self {
            draft: None,
            speed: 1.0,
        }
    }
    pub fn clear_draft(&mut self) {
        self.draft = None;
    }
}
fn clock_text(seconds: f64) -> String {
    let t = seconds.abs().floor() as u64;
    format!(
        "{}{}:{:02}",
        if seconds < 0.0 { "-" } else { "" },
        t / 60,
        t % 60
    )
}
/// Viewing speed is relative to the recorded rate; never changes score semantics.
pub fn viewing_rate(recorded: f64, speed: f64) -> Option<f64> {
    let rate = recorded * speed;
    (speed.is_finite() && speed > 0.0 && (0.5..=2.0).contains(&rate)).then_some(rate)
}
fn replay_dock(
    ctx: &egui::Context,
    j: &Game,
    rate: f64,
    seconds: f64,
    transport: Transport,
    t: &super::qds::theme::Theme,
    controls: &mut ReplayControls,
    actions: &mut Actions,
    nav: &mut SessionNav,
) -> f32 {
    let source = (seconds - j.chart_seconds(0.0)).clamp(j.start, j.end);
    let enabled = transport.can_seek() && !j.restart_pending;
    let mut root = egui::Ui::new(
        ctx.clone(),
        egui::Id::new("replay-dock-root"),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.content_rect()),
    );
    egui::Panel::bottom("replay-dock")
        .resizable(false)
        .show_separator_line(true)
        .frame(
            egui::Frame::NONE
                .fill(t.surface)
                .inner_margin(egui::Margin::symmetric(super::qds::header::INSET, 8)),
        )
        .show_inside(&mut root, |ui| {
            // Local compact controls; do not change the global QDS or gameplay HUD.
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 3.0);
            ui.spacing_mut().button_padding = Vec2::new(6.0, 2.0);
            ui.spacing_mut().interact_size.y = 20.0;
            for style in [
                egui::TextStyle::Button,
                egui::TextStyle::Body,
                egui::TextStyle::Small,
            ] {
                if let Some(font) = ui.style_mut().text_styles.get_mut(&style) {
                    font.size = 12.0;
                }
            }
            if !enabled {
                controls.clear_draft();
            }
            let mut target = nav.timeline().or(controls.draft).unwrap_or(source);
            let width = ui.available_width().max(1.0);
            let (summary, _) = ui.allocate_exact_size(Vec2::new(width, 24.0), egui::Sense::hover());
            let response = ui
                .scope(|ui| {
                    ui.spacing_mut().slider_width = width;
                    // The default QDS extreme background equals the panel surface.
                    // Override only the timeline: visible track, elapsed fill, square handle.
                    let v = ui.visuals_mut();
                    v.extreme_bg_color = t.border;
                    v.selection.bg_fill = t.accent;
                    v.slider_trailing_fill = true;
                    v.widgets.noninteractive.bg_fill = t.border;
                    v.widgets.noninteractive.weak_bg_fill = t.border;
                    for w in [
                        &mut v.widgets.inactive,
                        &mut v.widgets.hovered,
                        &mut v.widgets.active,
                    ] {
                        w.bg_fill = t.accent;
                        w.weak_bg_fill = t.accent;
                        w.bg_stroke = egui::Stroke::new(1.0_f32, t.text);
                    }
                    ui.add_enabled(
                        enabled,
                        egui::Slider::new(&mut target, j.start..=j.end).show_value(false),
                    )
                })
                .inner;
            nav.row();
            nav.track(ui, t, SA::Timeline, TargetKind::Slider, &response);
            // Preview while dragging; commit only once on release (or a keyboard edit).
            if enabled && nav.timeline().is_none() {
                if response.is_pointer_button_down_on() {
                    controls.draft = Some(target);
                } else if controls.draft.take().is_some() || response.changed() {
                    actions.seek = Some(target);
                }
            }
            let state = match transport {
                Transport::Running => "Playing",
                Transport::Paused => "Paused",
                Transport::Seeking { .. } => "Seeking…",
                Transport::Restarting { .. } => "Restarting…",
                Transport::Pausing => "Pausing…",
                _ => "Resuming…",
            };
            let time = format!("{} / {}", clock_text(target), clock_text(j.end));
            super::qds::bottom_line::paint(
                ui,
                t,
                summary,
                Some(("Replay · Unranked", t.accent)),
                Some(state),
                Some(&time),
            );
            ui.horizontal_wrapped(|ui| {
                // Give transport controls room to breathe, including wrapped rows.
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 6.0);
                nav.row();
                for (legal, label, tooltip, action) in [
                    (
                        enabled,
                        "(F3)",
                        if transport == Transport::Paused {
                            "Play (F3)"
                        } else {
                            "Pause (F3)"
                        },
                        SA::Toggle,
                    ),
                    (enabled, "", "Seek back 5 seconds", SA::Back5),
                    (enabled, "", "Seek forward 5 seconds", SA::Forward5),
                    (
                        !matches!(
                            transport,
                            Transport::Seeking { .. } | Transport::Restarting { .. }
                        ),
                        "(F2)",
                        "Restart (F2)",
                        SA::Retry,
                    ),
                ] {
                    let icon = match action {
                        SA::Toggle => {
                            if transport == Transport::Paused {
                                Icon::Play
                            } else {
                                Icon::Pause
                            }
                        }
                        SA::Back5 => Icon::SkipBack,
                        SA::Forward5 => Icon::SkipForward,
                        SA::Retry => Icon::Retry,
                        _ => unreachable!(),
                    };
                    let response = qw::toolbar_button(ui, t, icon, label, tooltip, legal);
                    nav.track(ui, t, action, TargetKind::Button, &response);
                }
                let speed_response = ui
                    .add_enabled_ui(enabled, |ui| {
                        ui.spacing_mut().interact_size.y = qw::TOOLBAR_HEIGHT;
                        ui.spacing_mut().button_padding.y = 4.0;
                        egui::ComboBox::from_id_salt("replay-speed")
                            .width(82.0)
                            .selected_text(format!(
                                "View {:.2}x",
                                nav.speed().unwrap_or(controls.speed)
                            ))
                            .show_ui(ui, |ui| {
                                for speed in [0.5, 0.75, 1.0, 1.25, 1.5, 2.0] {
                                    if ui
                                        .add_enabled(
                                            viewing_rate(rate, speed).is_some(),
                                            egui::Button::new(format!("{speed:.2}x"))
                                                .selected(controls.speed == speed),
                                        )
                                        .clicked()
                                    {
                                        actions.replay_speed = Some(speed);
                                        ui.close();
                                    }
                                }
                            })
                    })
                    .inner;
                nav.set_native_popup(speed_response.inner.is_some());
                nav.track(
                    ui,
                    t,
                    SA::Speed,
                    TargetKind::Slider,
                    &speed_response.response,
                );
                // The original chart rate is also available in the minimal HUD.
                let _ = speed_response
                    .response
                    .on_hover_text(format!("Recorded rate {rate:.2}x"))
                    .on_disabled_hover_text(format!("Recorded rate {rate:.2}x"));
                if let Some(help) = nav.status().help {
                    super::qds::bottom_line::trailing_help(ui, t, help);
                }
            });
        })
        .response
        .rect
        .top()
}
pub fn draw(
    ctx: &egui::Context,
    c: &LoadedChart,
    j: &Game,
    o: &Options,
    rate: f64,
    msd: Option<f32>,
    seconds: f64,
    transport: Transport,
    library: bool,
    t: &super::qds::theme::Theme,
    replay_controls: &mut ReplayControls,
    nav: &mut SessionNav,
) -> Actions {
    let mut actions = Actions::default();
    nav.begin();
    let r = ctx.content_rect();
    let p = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Background,
        egui::Id::new("gameplay-hud"),
    ));
    let fg = Color32::from_rgb(225, 232, 239);
    let muted = Color32::from_rgb(163, 179, 194);
    let margin = (r.width() * 0.025).clamp(8.0, 24.0);
    let x = r.left() + margin;
    let right = r.right() - margin;
    let y = r.top() + margin;
    let bottom = r.bottom() - margin;
    let center = r.center();
    let s = &j.engine.score;
    let text_size = (r.width() * 0.018).clamp(11.0, 21.0);
    let song_x = if j.replaying() {
        let back =
            super::qds::header::replay_back(ctx, t, Pos2::new(x, y), library, |ui, response| {
                nav.track_toolbar(ui, t, SA::Exit, response)
            });
        back.right() + super::qds::header::GAP
    } else {
        x
    };
    if o.hud == Hud::Standard {
        // Clip song metadata rather than overlap the Back target or accuracy.
        let song_right = (center.x - 4.0).max(x);
        if song_x < song_right {
            let song_clip =
                Rect::from_min_max(Pos2::new(song_x, y), Pos2::new(song_right, y + 54.0));
            let song = p.with_clip_rect(song_clip);
            label(
                &song,
                Pos2::new(song_x, y),
                Align2::LEFT_TOP,
                &c.title,
                text_size,
                fg,
            );
            label(
                &song,
                Pos2::new(song_x, y + text_size + 4.0),
                Align2::LEFT_TOP,
                format!("{} · {}", c.artist, c.info.difficulty),
                12.0,
                muted,
            );
        }
        let right_clip = p.with_clip_rect(Rect::from_min_max(
            Pos2::new(center.x + 4.0, y),
            Pos2::new(right.max(center.x + 4.0), y + 54.0),
        ));
        label(
            &right_clip,
            Pos2::new(right, y),
            Align2::RIGHT_TOP,
            if s.judged_heads == 0 {
                "—".into()
            } else {
                format!("{:.2}%", s.accuracy())
            },
            text_size + 5.0,
            fg,
        );
        let bpm = c.bpm_at(seconds) * rate;
        label(
            &right_clip,
            Pos2::new(right, y + text_size + 8.0),
            Align2::RIGHT_TOP,
            format!(
                "{bpm:.0} BPM · {rate:.2}x · MSD {}",
                msd.map(|v| format!("{v:.2}")).unwrap_or_else(|| "—".into())
            ),
            12.0,
            muted,
        );
    }
    if j.autoplay() {
        label(
            &p,
            Pos2::new(right, bottom - 8.0),
            Align2::RIGHT_BOTTOM,
            "AUTOPLAY · UNRANKED",
            11.0,
            muted,
        );
    }
    // Leave more breathing room around the receptor. Use measured galley heights,
    // not font sizes or a fraction of them, to position every subsequent row.
    let field = r.width() * o.width;
    let receptor_y = r.top() + r.height() * if o.reverse { 0.78 } else { 0.22 };
    let judge_size = (field * 0.070).clamp(15.0, 27.0);
    let combo_size = (field * 0.098).clamp(20.0, 42.0);
    // Preserve the Fix 03 breathing room independently of the narrower lanes.
    let receptor_gap = (r.width() * 0.0559).clamp(44.0, 78.0);
    let scale = p.pixels_per_point();
    let layout = |text: String, size: f32, color: Color32| {
        p.layout_no_wrap(
            text,
            FontId::proportional(snap_pixel(size, scale).max(1.0 / scale)),
            color,
        )
    };
    let (name, color) = j.last.map(super::qds::judgment::hud).unwrap_or(("", fg));
    let now = ticks_ns();
    let running = transport == Transport::Running && !j.restart_pending;
    let judgment_visual = if !o.hud_animation {
        JudgmentVisual::STATIC
    } else if running {
        JudgmentVisual::sample(now, j.feedback.judgment_at, j.last)
    } else {
        JudgmentVisual::HIDDEN
    };
    // Preserve the original glow with animation disabled. Negative judgments
    // use their original readable color rather than a rewarding white flash.
    let positive = matches!(
        j.last,
        Some(Judgment::W1 | Judgment::W2 | Judgment::W3 | Judgment::W4 | Judgment::Held)
    );
    let glow = if j.feedback.mode.visual() && running && (!o.hud_animation || positive) {
        quatrill_core::pulse(now, j.feedback.judgment_at, 160.0)
            * visual_gain(o.visual_intensity)
            * 0.46
    } else {
        0.0
    };
    let brighten = |v: u8| (v as f32 + (255.0 - v as f32) * glow).round() as u8;
    let color = Color32::from_rgb(
        brighten(color.r()),
        brighten(color.g()),
        brighten(color.b()),
    );
    let timing = j.last_offset.map(|offset| {
        let direction = if offset < 0 {
            "Early"
        } else if offset > 0 {
            "Late"
        } else {
            "On time"
        };
        format!("{direction} {:+.1} ms", offset as f64 / 1000.0)
    });
    // Reserve empty judgment/timing rows so the combo does not jump on a miss,
    // a hold judgment, or before the first judged note (especially in Reverse).
    let fade = |c: Color32| {
        Color32::from_rgba_unmultiplied(
            c.r(),
            c.g(),
            c.b(),
            (255.0 * judgment_visual.alpha).round() as u8,
        )
    };
    let judge_color = fade(color);
    let timing_color = fade(muted);
    let rows = [
        (
            layout(
                (if name.is_empty() {
                    super::qds::judgment::HEAD_LABELS[0]
                } else {
                    name
                })
                .into(),
                judge_size,
                judge_color,
            ),
            judge_color,
            !name.is_empty() && judgment_visual.alpha > 0.0,
        ),
        (layout(s.combo.to_string(), combo_size, fg), fg, true),
        (layout("COMBO".into(), 11.0, muted), muted, true),
        (
            layout(
                timing.as_deref().unwrap_or("On time +0.0 ms").into(),
                11.0,
                timing_color,
            ),
            timing_color,
            timing.is_some() && judgment_visual.alpha > 0.0,
        ),
    ];
    let mut heights = rows.each_ref().map(|row| row.0.size().y);
    if o.hud_animation {
        // A fixed slot sized for both the peak and the upward release. Do not
        // measure the animated font to position the remaining HUD rows.
        let base = layout(super::qds::judgment::HEAD_LABELS[0].into(), judge_size, fg)
            .size()
            .y;
        let peak = layout(
            super::qds::judgment::HEAD_LABELS[0].into(),
            judge_size * JudgmentVisual::PEAK_SCALE,
            fg,
        )
        .size()
        .y;
        heights[0] = heights[0]
            .max(base)
            .max(peak)
            .max(base + 2.0 * JudgmentVisual::MAX_RISE);
    }
    // Reserve the peak height (including the milestone outline) once for this
    // layout, not according to the current pulse. Keep neighboring rows still.
    let peak = if o.hud_animation {
        Some(layout(
            s.combo.to_string(),
            combo_size * ComboAnimation::PEAK_SCALE,
            fg,
        ))
    } else {
        None
    };
    if let Some(peak) = &peak {
        heights[1] = heights[1].max(peak.size().y + 20.0);
    }
    let combo_visual = if o.hud_animation && running {
        j.feedback.combo.sample(now)
    } else {
        ComboVisual::REST
    };
    let offsets = feedback_row_offsets(heights);
    let count = if o.hud == Hud::Standard { 4 } else { 3 };
    let stack_height = offsets[count - 1] + heights[count - 1];
    let top_limit = y + if o.hud == Hud::Standard { 52.0 } else { 12.0 };
    let dock_top = if j.replaying() {
        Some(replay_dock(
            ctx,
            j,
            rate,
            seconds,
            transport,
            t,
            replay_controls,
            &mut actions,
            nav,
        ))
    } else {
        None
    };
    let bottom_limit = dock_top.map_or(bottom - 36.0, |top| top - 8.0);
    let top_y = feedback_stack_top(
        receptor_y,
        receptor_gap,
        stack_height,
        o.reverse,
        top_limit,
        bottom_limit,
    );
    for (i, (galley, color, visible)) in rows.into_iter().take(count).enumerate() {
        if visible {
            let row_top = top_y + offsets[i];
            let row_center = Pos2::new(
                center.x,
                row_top + heights[i] * 0.5 - if i == 0 { judgment_visual.rise } else { 0.0 },
            );
            let (galley, color) =
                if i == 1 && (combo_visual.scale > 1.0 || combo_visual.milestone_tint > 0.0) {
                    let gold = [255, 222, 153];
                    let tint = |v: u8, target: u8| {
                        (v as f32 + (target as f32 - v as f32) * combo_visual.milestone_tint)
                            .round() as u8
                    };
                    let color = Color32::from_rgb(
                        tint(fg.r(), gold[0]),
                        tint(fg.g(), gold[1]),
                        tint(fg.b(), gold[2]),
                    );
                    (
                        layout(s.combo.to_string(), combo_size * combo_visual.scale, color),
                        color,
                    )
                } else if i == 0 && judgment_visual.scale > 1.0 {
                    (
                        layout(name.into(), judge_size * judgment_visual.scale, color),
                        color,
                    )
                } else {
                    (galley, color)
                };
            if i == 1 && combo_visual.milestone_outline > 0.0 {
                if let Some(peak) = &peak {
                    let phase = 1.0 - combo_visual.milestone_outline;
                    let size = Vec2::new(
                        peak.size().x + 18.0 + 20.0 * phase,
                        peak.size().y + 8.0 + 8.0 * phase,
                    );
                    let outline = Rect::from_center_size(row_center, size);
                    let alpha = (217.0 * combo_visual.milestone_outline).round() as u8;
                    p.rect_stroke(
                        outline,
                        0,
                        egui::Stroke::new(
                            2.2_f32,
                            Color32::from_rgba_unmultiplied(245, 219, 160, alpha),
                        ),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            let origin = Pos2::new(
                center.x - galley.size().x * 0.5,
                row_center.y - galley.size().y * 0.5,
            );
            p.galley(
                Pos2::new(snap_pixel(origin.x, scale), snap_pixel(origin.y, scale)),
                galley,
                color,
            );
        }
    }
    if j.replaying() {
        nav.finish(
            ctx,
            &mut actions,
            (seconds - j.chart_seconds(0.0)).clamp(j.start, j.end),
            j.start,
            j.end,
            rate,
            replay_controls.speed,
            transport.can_seek() && !j.restart_pending,
        );
        return actions;
    }
    let bar = Rect::from_min_size(
        Pos2::new(x, bottom - 4.0),
        Vec2::new((right - x).max(0.0), 3.0),
    );
    p.rect_filled(bar, 0.0, Color32::from_rgb(60, 72, 86));
    let fill = Rect::from_min_size(
        bar.min,
        Vec2::new(
            bar.width() * progress(seconds, j.chart_seconds(0.0), j.chart_seconds(j.end)),
            3.0,
        ),
    );
    p.rect_filled(fill, 0.0, Color32::from_rgb(143, 184, 204));
    label(
        &p,
        Pos2::new(x, bottom - 8.0),
        Align2::LEFT_BOTTOM,
        "F3 Pause · F2 Retry · Esc Exit",
        11.0,
        muted,
    );
    if transport != Transport::Running {
        let title = match transport {
            Transport::Pausing => "Pausing…",
            Transport::Paused => "Paused",
            Transport::Countdown { .. } => "Get ready",
            Transport::Resuming => "Resuming…",
            Transport::Restarting { .. } => "Restarting…",
            _ => "",
        };
        egui::Window::new(title)
            .id(egui::Id::new("r03-pause"))
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                if let Some(n) = transport.countdown(ticks_ns()) {
                    ui.heading(n.to_string());
                    ui.label("Press F3 to cancel");
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = super::qds::header::GAP;
                    nav.row();
                    let response = super::qds::header::back(ui, t, library, true);
                    nav.track(ui, t, SA::Exit, TargetKind::Button, &response);
                    let response =
                        qw::toolbar_button(ui, t, Icon::Retry, "(F2)", "Retry (F2)", true);
                    nav.track(ui, t, SA::Retry, TargetKind::Button, &response);
                    if transport == Transport::Paused
                        || matches!(transport, Transport::Countdown { .. })
                    {
                        let (icon, label) = if transport == Transport::Paused {
                            (Icon::Play, "Resume (F3)")
                        } else {
                            (Icon::Close, "Cancel (F3)")
                        };
                        let response = qw::primary_button(
                            ui,
                            t,
                            icon,
                            label,
                            true,
                            Vec2::new(0.0, qw::TOOLBAR_HEIGHT),
                        );
                        nav.track(ui, t, SA::Toggle, TargetKind::Button, &response);
                    }
                });
                super::qds::bottom_line::inline(ui, t, nav.status());
            });
    }
    nav.finish(ctx, &mut actions, 0.0, 0.0, 0.0, rate, 1.0, false);
    actions
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod r07_settings_tests;
