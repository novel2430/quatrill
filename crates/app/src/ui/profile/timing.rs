//! R5-C: read-only, theme-aware views of the R5-A timing cache.
use super::*;
use crate::analytics::timing::{Distribution, Moments, Stats};
use crate::ui::qds::format::{measurement as fmt, signed_ms as signed};
use egui::Color32;
use quatrill_core::judgment::WINDOWS_US;

const HEIGHT: f32 = 320.0;
const GAP: f32 = 60.0;
const CONTROL_GAP: f32 = 27.0;
const SECTION_GAP: f32 = 32.0;
const LOW_SAMPLE: u64 = 30;
const TABLE_MIN: f32 = 790.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Lane {
    #[default]
    All,
    One,
    Two,
    Three,
    Four,
    Left,
    Right,
}
impl Lane {
    const ALL: [Self; 7] = [
        Self::All,
        Self::One,
        Self::Two,
        Self::Three,
        Self::Four,
        Self::Left,
        Self::Right,
    ];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::One => "Lane 1",
            Self::Two => "Lane 2",
            Self::Three => "Lane 3",
            Self::Four => "Lane 4",
            Self::Left => "Lane 1+2",
            Self::Right => "Lane 3+4",
        }
    }
    fn index(self) -> usize {
        self as usize
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Metric {
    #[default]
    Accuracy,
    Deviation,
    Mean,
    Miss,
    Marvelous,
}
impl Metric {
    const ALL: [Self; 5] = [
        Self::Accuracy,
        Self::Deviation,
        Self::Mean,
        Self::Miss,
        Self::Marvelous,
    ];
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Accuracy => "Accuracy",
            Self::Deviation => "Deviation",
            Self::Mean => "Mean Offset",
            Self::Miss => "Miss %",
            Self::Marvelous => "Marvelous %",
        }
    }
    fn unit(self) -> &'static str {
        if matches!(self, Self::Mean | Self::Deviation) {
            " ms"
        } else {
            "%"
        }
    }
    fn value(self, m: &Moments) -> Option<f64> {
        match self {
            Self::Accuracy => m.heads.accuracy(),
            Self::Deviation => m.heads.deviation_ms(),
            Self::Mean => m.heads.mean_offset_ms(),
            Self::Miss => m.heads.miss_pct(),
            Self::Marvelous => m.heads.marvelous_pct(),
        }
        .filter(|v| v.is_finite())
    }
    fn samples(self, m: &Moments) -> u64 {
        if matches!(self, Self::Mean | Self::Deviation) {
            m.heads.hits()
        } else {
            m.heads.notes()
        }
    }
}
#[derive(Default)]
pub(super) struct State {
    pub lane: Lane,
    pub metric: Metric,
}

fn groups(s: &Stats) -> [Distribution; 7] {
    [
        s.total.clone(),
        s.lanes[0].clone(),
        s.lanes[1].clone(),
        s.lanes[2].clone(),
        s.lanes[3].clone(),
        s.lane_pair(false),
        s.lane_pair(true),
    ]
}
// Compute the derived lane pairs once per cache refresh, not in the painter.
pub(super) struct View {
    summary: TimingSummary,
    groups: [Distribution; 7],
}
impl View {
    pub(super) fn new(summary: TimingSummary) -> Self {
        let groups = groups(&summary.stats);
        Self { summary, groups }
    }
}
fn lane_colors(t: &Theme) -> [Color32; 6] {
    let rgb = if t.dark {
        [
            [137, 183, 221],
            [200, 172, 219],
            [143, 206, 167],
            [222, 189, 136],
            [137, 183, 221],
            [143, 206, 167],
        ]
    } else {
        [
            [35, 101, 150],
            [108, 69, 162],
            [47, 119, 64],
            [156, 95, 28],
            [35, 101, 150],
            [47, 119, 64],
        ]
    };
    rgb.map(|[r, g, b]| Color32::from_rgb(r, g, b))
}
fn no_samples(ui: &Ui, t: &Theme, r: Rect) {
    ui.painter_at(r).text(
        r.center(),
        Align2::CENTER_CENTER,
        if r.width() < 160.0 {
            "—"
        } else {
            "No samples"
        },
        FontId::proportional(14.0),
        t.muted,
    );
}
fn pair_width(w: f32) -> Option<f32> {
    (w >= 2.0 * 480.0 + GAP).then_some((w - GAP) * 0.5)
}
fn pair_row(ui: &mut Ui, width: f32, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(
            Vec2::new(width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.x = spacing;
                left(ui);
            },
        );
        ui.add_space(GAP);
        ui.allocate_ui_with_layout(
            Vec2::new(width, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.x = spacing;
                right(ui);
            },
        );
    });
}
fn tiles(ui: &mut Ui, t: &Theme, s: &TimingSummary) {
    let d = &s.stats.total;
    let m = &d.moments;
    let tip = coverage(s);
    let values = [
        ("Mean Offset", signed(m.heads.mean_offset_ms())),
        ("Deviation", fmt(m.heads.deviation_ms(), " ms")),
        ("Median", signed(d.quantile_ms(0.5))),
        ("Marvelous", fmt(m.heads.marvelous_pct(), "%")),
    ];
    let n = if ui.available_width() >= 720.0 {
        4
    } else if ui.available_width() >= 360.0 {
        2
    } else {
        1
    };
    for row in values.chunks(n) {
        ui.columns(n, |cols| {
            for (col, (label, value)) in cols.iter_mut().zip(row) {
                crate::ui::qds::metric::card(
                    col,
                    t,
                    label,
                    value,
                    tip.as_str(),
                    crate::ui::qds::metric::CardDensity::Compact,
                );
            }
        });
    }
}
fn lane_controls(
    ui: &mut Ui,
    t: &Theme,
    selected: Lane,
    ds: &[Distribution; 7],
    menu: &mut Menu<Action>,
    frame: &NavFrame,
) {
    menu.row(TIMING_DISTRIBUTION);
    ui.horizontal_wrapped(|ui| {
        for lane in Lane::ALL {
            let m = &ds[lane.index()].moments;
            let r = ui
                .add(
                    egui::Button::new(lane.label())
                        .selected(lane == selected)
                        .corner_radius(0),
                )
                .on_hover_text(format!(
                    "{} hits · {} misses\nMean offset: {}\nDeviation: {}",
                    m.heads.hits(),
                    m.heads.counts[5],
                    signed(m.heads.mean_offset_ms()),
                    fmt(m.heads.deviation_ms(), " ms")
                ));
            track(
                menu,
                frame,
                ui,
                t,
                TIMING_DISTRIBUTION,
                Action::TimingLane(lane),
                &r,
            );
        }
    });
    ui.add_space(CONTROL_GAP);
}
fn count_step(max: u64) -> f64 {
    charts::nice_step((max as f64 / 4.0).max(1.0), &[1., 2., 5., 10.])
}
fn histogram(ui: &mut Ui, t: &Theme, d: &Distribution) {
    let width = ui.available_width().max(1.0);
    let (rect, res) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    if d.moments.heads.hits() == 0 || width < 160.0 {
        no_samples(ui, t, rect);
        return;
    }
    let p = ui.painter_at(rect);
    let bins = d.histogram_5ms();
    let max = bins.iter().copied().max().unwrap_or(0);
    let step = count_step(max);
    let top = (max as f64 / step).ceil().max(1.0) * step;
    let area = Rect::from_min_max(
        rect.min + egui::vec2(64.0, 8.0),
        rect.max - egui::vec2(30.0, 48.0),
    );
    let x = |v: f64| charts::x_at(area, (-180., 180.), v);

    let colors = crate::ui::qds::judgment::profile_colors(t);
    let mut prev = 0.0;
    for (k, us) in WINDOWS_US.into_iter().enumerate() {
        let edge = us as f64 / 1000.0;
        for (a, b) in [(-edge, -prev), (prev, edge)] {
            p.rect_filled(
                Rect::from_min_max(pos2(x(a), area.top()), pos2(x(b), area.bottom())),
                0,
                charts::alpha(colors[k], 18),
            );
        }
        prev = edge;
    }
    charts::grid_y(&p, t, area, (0., top), step, 6., 12., false, |v| {
        format!("{v:.0}")
    });
    let bar_gap = (area.width() / 72.0 * 0.16).min(2.0);
    let hovered = res
        .hover_pos()
        .filter(|pos| area.contains(*pos))
        .map(|pos| (((pos.x - area.left()) / area.width() * 72.0).floor() as usize).min(71));
    charts::histogram_bars(
        &p,
        area,
        bins,
        72,
        top,
        (bar_gap * 0.5, bar_gap * 0.5),
        |i| {
            if hovered == Some(i) {
                t.focus
            } else {
                t.accent
            }
        },
    );
    p.line_segment(
        [pos2(x(0.0), area.top()), pos2(x(0.0), area.bottom())],
        Stroke::new(1.5_f32, t.text),
    );
    let stride = if area.width() >= 440.0 {
        45
    } else if area.width() >= 200.0 {
        90
    } else {
        180
    };
    for v in (-180..=180).step_by(stride) {
        p.text(
            pos2(x(v as f64), area.bottom() + 8.0),
            Align2::CENTER_TOP,
            v.to_string(),
            FontId::proportional(12.0),
            t.muted,
        );
    }
    if area.width() >= 160.0 {
        p.text(
            pos2(area.left(), rect.bottom() - 2.0),
            Align2::LEFT_BOTTOM,
            "Early",
            FontId::proportional(12.0),
            t.muted,
        );
        p.text(
            pos2(area.right(), rect.bottom() - 2.0),
            Align2::RIGHT_BOTTOM,
            "Late",
            FontId::proportional(12.0),
            t.muted,
        );
    }
    p.text(
        pos2(area.center().x, rect.bottom() - 2.0),
        Align2::CENTER_BOTTOM,
        "Offset (ms)",
        FontId::proportional(12.0),
        t.text,
    );
    if let Some(i) = hovered {
        let lo = -180 + i as i32 * 5;
        let n = bins[i];
        let close = if i == 71 { "]" } else { ")" };
        res.on_hover_text(format!(
            "[{lo}, {}{close} ms\n{} hits · {:.2}% of hits",
            lo + 5,
            n,
            100.0 * n as f64 / d.moments.heads.hits() as f64
        ));
    }
}
fn quantiles(d: &Distribution) -> Option<[f64; 5]> {
    Some([
        d.quantile_ms(0.05)?,
        d.quantile_ms(0.25)?,
        d.quantile_ms(0.5)?,
        d.quantile_ms(0.75)?,
        d.quantile_ms(0.95)?,
    ])
}
fn lane_plot(ui: &mut Ui, t: &Theme, ds: &[Distribution; 7]) {
    let width = ui.available_width().max(1.0);
    let (rect, res) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    let qs = ds[1..].iter().map(quantiles).collect::<Vec<_>>();
    if qs.iter().all(Option::is_none) || width < 160.0 {
        no_samples(ui, t, rect);
        return;
    }
    let p = ui.painter_at(rect);
    let area = Rect::from_min_max(
        rect.min + egui::vec2(90.0, 6.0),
        rect.max - egui::vec2(26.0, 38.0),
    );
    let bound = qs
        .iter()
        .flatten()
        .flatten()
        .map(|v| v.abs())
        .fold(45.0_f64, f64::max);
    let step = (bound / 2.0 / 15.0).ceil() * 15.0;
    let limit = step * 2.0;
    let x = |v: f64| charts::x_at(area, (-limit, limit), v);
    for i in -2..=2 {
        if area.width() < 180.0 && i % 2 != 0 {
            continue;
        }
        let v = i as f64 * step;
        p.line_segment(
            [pos2(x(v), area.top()), pos2(x(v), area.bottom())],
            Stroke::new(
                if i == 0 { 1.5_f32 } else { 1.0_f32 },
                if i == 0 { t.text } else { t.border },
            ),
        );
        p.text(
            pos2(x(v), area.bottom() + 8.0),
            Align2::CENTER_TOP,
            format!("{v:.0}"),
            FontId::proportional(11.0),
            t.muted,
        );
    }
    p.text(
        pos2(area.center().x, rect.bottom() - 1.0),
        Align2::CENTER_BOTTOM,
        "Offset (ms)",
        FontId::proportional(12.0),
        t.text,
    );
    let colors = lane_colors(t);
    let pitch = area.height() / 6.35;
    let cy = |i: usize| area.top() + (i as f32 + 0.5 + if i >= 4 { 0.35 } else { 0.0 }) * pitch;
    let sep = area.top() + 4.175 * pitch;
    p.line_segment(
        [pos2(rect.left(), sep), pos2(area.right(), sep)],
        Stroke::new(1.0_f32, t.border),
    );
    for (i, q) in qs.iter().enumerate() {
        let y = cy(i);
        let c = colors[i];
        p.text(
            pos2(rect.left() + 4.0, y),
            Align2::LEFT_CENTER,
            Lane::ALL[i + 1].label(),
            FontId::proportional(13.0),
            t.text,
        );
        if let Some([a, b, m, d, e]) = *q {
            let h = (pitch * 0.26).min(12.0);
            p.line_segment([pos2(x(a), y), pos2(x(e), y)], Stroke::new(1.5_f32, c));
            for v in [a, e] {
                p.line_segment(
                    [pos2(x(v), y - h * 0.6), pos2(x(v), y + h * 0.6)],
                    Stroke::new(1.5_f32, c),
                );
            }
            let r = Rect::from_min_max(pos2(x(b), y - h), pos2(x(d), y + h));
            p.rect_filled(r, 0, charts::alpha(c, 92));
            p.rect_stroke(r, 0, Stroke::new(1.0_f32, c), egui::StrokeKind::Inside);
            p.line_segment(
                [pos2(x(m), y - h), pos2(x(m), y + h)],
                Stroke::new(2.0_f32, t.text),
            );
        } else {
            p.text(
                pos2(area.center().x, y),
                Align2::CENTER_CENTER,
                "—",
                FontId::proportional(13.0),
                t.muted,
            );
        }
    }
    if let Some(pos) = res.hover_pos() {
        if let Some(i) = (0..6).find(|&i| (pos.y - cy(i)).abs() < pitch * 0.5) {
            if let Some([a, b, m, d, e]) = qs[i] {
                res.on_hover_text(format!("{} · {} hits\nP05: {a:+.2} ms\nQ1: {b:+.2} ms\nMedian: {m:+.2} ms\nQ3: {d:+.2} ms\nP95: {e:+.2} ms",Lane::ALL[i+1].label(),ds[i+1].moments.heads.hits()));
            }
        }
    }
}
fn metric_controls(
    ui: &mut Ui,
    t: &Theme,
    selected: Metric,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
) {
    menu.row(TIMING_PHASE);
    ui.horizontal_wrapped(|ui| {
        for v in Metric::ALL {
            let r = ui.add(
                egui::Button::new(v.label())
                    .selected(v == selected)
                    .corner_radius(0),
            );
            track(
                menu,
                frame,
                ui,
                t,
                TIMING_PHASE,
                Action::TimingMetric(v),
                &r,
            );
        }
    });
    ui.add_space(CONTROL_GAP);
}
fn axis(metric: Metric, values: impl Iterator<Item = f64>) -> (f64, f64, f64) {
    charts::padded_axis(
        match metric {
            Metric::Accuracy | Metric::Marvelous => (90., 100.),
            Metric::Mean => (-1., 1.),
            _ => (0., 1.),
        },
        values,
    )
}
fn phase_values(phases: &[Moments; 10], metric: Metric) -> [Option<f64>; 10] {
    phases.each_ref().map(|m| metric.value(m))
}
fn phase_plot(ui: &mut Ui, t: &Theme, phases: &[Moments; 10], metric: Metric) {
    let width = ui.available_width().max(1.0);
    let (rect, res) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    let vals = phase_values(phases, metric);
    if vals.iter().all(Option::is_none) || width < 160.0 {
        no_samples(ui, t, rect);
        return;
    }
    let p = ui.painter_at(rect);
    let area = Rect::from_min_max(
        rect.min + egui::vec2(66.0, 8.0),
        rect.max - egui::vec2(30.0, 48.0),
    );
    let (lo, hi, step) = axis(metric, vals.iter().flatten().copied());
    let x = |i: usize| charts::x_at(area, (0., 10.), i as f64 + 0.5);
    let y = |v: f64| charts::y_at(area, (lo, hi), v);
    charts::grid_y(
        &p,
        t,
        area,
        (lo, hi),
        step,
        5.,
        11.,
        metric == Metric::Mean,
        |v| {
            format!(
                "{v:.prec$}{}",
                metric.unit(),
                prec = if step.fract().abs() > 1e-6 { 2 } else { 0 }
            )
        },
    );
    let stride = if area.width() >= 300.0 {
        20
    } else if area.width() >= 140.0 {
        50
    } else {
        100
    };
    for i in (0..=100).step_by(stride) {
        p.text(
            pos2(
                area.left() + area.width() * i as f32 / 100.0,
                area.bottom() + 8.0,
            ),
            Align2::CENTER_TOP,
            format!("{i}%"),
            FontId::proportional(12.0),
            t.muted,
        );
    }
    p.text(
        pos2(area.center().x, rect.bottom() - 2.0),
        Align2::CENTER_BOTTOM,
        "Play Progress",
        FontId::proportional(12.0),
        t.text,
    );
    for i in 0..9 {
        if let (Some(a), Some(b)) = (vals[i], vals[i + 1]) {
            charts::connect(
                &p,
                pos2(x(i), y(a)),
                pos2(x(i + 1), y(b)),
                Stroke::new(2.0_f32, t.accent),
                charts::Connection::Straight,
            );
        }
    }
    for (i, v) in vals.iter().enumerate() {
        if let Some(v) = v {
            let at = pos2(x(i), y(*v));
            let sparse = metric.samples(&phases[i]) < LOW_SAMPLE;
            charts::marker(
                &p,
                at,
                if sparse { 4.0 } else { 3.5 },
                t.accent,
                sparse.then_some((t.background, 1.5)),
            );
        }
    }
    if let Some(pos) = res.hover_pos() {
        if let Some((i, v)) = charts::nearest(
            vals.iter()
                .enumerate()
                .filter_map(|(i, v)| v.map(|v| (i, v))),
            pos,
            12.,
            |(i, v)| pos2(x(*i), y(*v)),
        ) {
            let m = &phases[i];
            p.circle_stroke(pos2(x(i), y(v)), 6.0, Stroke::new(1.0_f32, t.focus));
            res.on_hover_text(format!("{}–{}% · {} notes · {} hits\n{}: {}\nAccuracy: {}\nMean offset: {}\nDeviation: {}\nMarvelous: {} · Miss: {}{}",i*10,(i+1)*10,m.heads.notes(),m.heads.hits(),metric.label(),fmt(Some(v),metric.unit()),fmt(m.heads.accuracy(),"%"),signed(m.heads.mean_offset_ms()),fmt(m.heads.deviation_ms()," ms"),fmt(m.heads.marvelous_pct(),"%"),fmt(m.heads.miss_pct(),"%"),if metric.samples(m)<LOW_SAMPLE{"\nLow sample"}else{""}));
        }
    }
}
const EDGES: [f32; 8] = [0.0, 0.17, 0.31, 0.46, 0.60, 0.75, 0.88, 1.0];
fn table(ui: &mut Ui, t: &Theme, ds: &[Distribution; 7]) {
    let width = ui.available_width().max(1.0);
    let spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    let (r, _) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::hover());
    crate::ui::qds::table::cells(
        ui,
        t,
        r,
        &EDGES,
        &[
            "LANE",
            "ACCURACY",
            "MEAN OFFSET",
            "DEVIATION",
            "MARVELOUS %",
            "MISS %",
            "NOTES",
        ],
        true,
    );
    for (i, d) in ds[1..].iter().enumerate() {
        let m = &d.moments;
        let (r, res) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::hover());
        if i > 0 {
            crate::ui::qds::table::separator(ui, t, r);
        }
        if i == 4 {
            ui.painter_at(r).line_segment(
                [r.left_top(), r.right_top()],
                Stroke::new(2.0_f32, t.border),
            );
        }
        crate::ui::qds::table::cells(
            ui,
            t,
            r,
            &EDGES,
            &[
                Lane::ALL[i + 1].label(),
                &fmt(m.heads.accuracy(), "%"),
                &signed(m.heads.mean_offset_ms()),
                &fmt(m.heads.deviation_ms(), " ms"),
                &fmt(m.heads.marvelous_pct(), "%"),
                &fmt(m.heads.miss_pct(), "%"),
                &m.heads.notes().to_string(),
            ],
            false,
        );
        res.on_hover_text(format!(
            "{} hits · {} misses\nEarly: {} · Centered: {} · Late: {}",
            m.heads.hits(),
            m.heads.counts[5],
            m.early,
            m.centered,
            m.late
        ));
    }
    ui.spacing_mut().item_spacing.y = spacing;
}
pub(super) fn draw(
    ui: &mut Ui,
    t: &Theme,
    summary: Option<&Result<View, String>>,
    state: &State,
    running: bool,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
) {
    let Some(Ok(view)) = summary else {
        ui.label("—");
        return;
    };
    let s = &view.summary;
    let ds = &view.groups;
    if s.pending > 0 && running {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Analyzing timing…").on_hover_text(coverage(s));
        });
    }
    tiles(ui, t, s);
    ui.add_space(SECTION_GAP);
    heading(ui, t, "Timing Offset Distribution");
    lane_controls(ui, t, state.lane, ds, menu, frame);
    histogram(ui, t, &ds[state.lane.index()]);
    ui.add_space(SECTION_GAP);
    if let Some(w) = pair_width(ui.available_width()) {
        pair_row(
            ui,
            w,
            |ui| heading(ui, t, "Offset by Lane"),
            |ui| heading(ui, t, "Stability During Play"),
        );
        // Controls are in the right column; the following chart row shares a common top and bottom.
        pair_row(
            ui,
            w,
            |_| {},
            |ui| metric_controls(ui, t, state.metric, menu, frame),
        );
        pair_row(
            ui,
            w,
            |ui| lane_plot(ui, t, ds),
            |ui| phase_plot(ui, t, &s.stats.phases, state.metric),
        );
    } else {
        heading(ui, t, "Offset by Lane");
        lane_plot(ui, t, ds);
        ui.add_space(SECTION_GAP);
        heading(ui, t, "Stability During Play");
        metric_controls(ui, t, state.metric, menu, frame);
        phase_plot(ui, t, &s.stats.phases, state.metric);
    }
    ui.add_space(SECTION_GAP);
    heading(ui, t, "Lane Statistics");
    if ui.available_width() < TABLE_MIN {
        egui::ScrollArea::horizontal()
            .id_salt("timing-table-x")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(TABLE_MIN);
                table(ui, t, ds);
            });
    } else {
        table(ui, t, ds);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wide_layout_fits() {
        assert!(pair_width(1019.0).is_none());
        for w in 1020..=4000 {
            let p = pair_width(w as f32).unwrap();
            assert!(p >= 480.0);
            assert_eq!(2.0 * p + GAP, w as f32);
        }
    }
    #[test]
    fn axis_negative_constant_and_signed() {
        for (m, vals) in [
            (Metric::Accuracy, vec![-275.0, 100.0]),
            (Metric::Marvelous, vec![0.0, 40.0]),
            (Metric::Mean, vec![-180.0, 180.0]),
            (Metric::Deviation, vec![0.0]),
            (Metric::Miss, vec![100.0]),
        ] {
            let (l, h, s) = axis(m, vals.iter().copied());
            assert!(h > l && s > 0.0 && vals.iter().all(|v| *v >= l && *v <= h));
        }
    }
    #[test]
    fn missing_phases_and_metric_samples() {
        let mut phases = std::array::from_fn(|_| Moments::default());
        phases[2].heads.counts[5] = 3;
        phases[2].heads.points = -16.5;
        assert_eq!(phase_values(&phases, Metric::Mean), [None; 10]);
        let v = phase_values(&phases, Metric::Accuracy);
        assert_eq!(v[2], Some(-275.0));
        assert_eq!(v.iter().flatten().count(), 1);
        assert_eq!(Metric::Accuracy.samples(&phases[2]), 3);
        assert_eq!(Metric::Mean.samples(&phases[2]), 0);
    }
    #[test]
    fn empty_distributions_and_counts() {
        let ds = groups(&Stats::default());
        assert_eq!(ds.len(), Lane::ALL.len());
        for lane in Lane::ALL {
            assert!(quantiles(&ds[lane.index()]).is_none());
            assert_eq!(ds[lane.index()].histogram_5ms(), [0; 72]);
        }
        for n in [1, 2, 7, 790, 10000, 1000000] {
            let step = count_step(n);
            let top = (n as f64 / step).ceil() * step;
            assert!(top >= n as f64 && top / step <= 4.0);
        }
    }
}
