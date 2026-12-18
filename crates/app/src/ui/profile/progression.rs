//! Read-only historical charts. A single History survives date/filter changes;
//! plot reductions and pattern aggregates are rebuilt only on control changes.
use super::*;
use crate::analytics::{
    patterns::{MAX_BUCKET, Metrics},
    progression::{AttemptPoint, History, WINDOWS},
};
use egui::{Color32, Painter, Pos2};
use quatrill_core::patterns::Pattern;

const MAIN_HEIGHT: f32 = 320.0;
const PERFORMANCE_HEIGHT: f32 = 240.0;
const CONTROL_GAP: f32 = 27.0;
const SECTION_GAP: f32 = 32.0;
const REDUCTION_BINS: usize = 1200;
const LOW_SAMPLE: u64 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Comparison {
    First,
    Days7,
    Days30,
    Days90,
}
impl Comparison {
    const ALL: [Self; 4] = [Self::First, Self::Days7, Self::Days30, Self::Days90];
    fn label(self) -> &'static str {
        match self {
            Self::First => "First Recorded",
            Self::Days7 => "7D",
            Self::Days30 => "30D",
            Self::Days90 => "90D",
        }
    }
    fn previous(self, h: &History) -> Option<crate::analytics::progression::RatingPoint> {
        match self {
            Self::First => h.rating.iter().find(|p| p.values.is_some()).copied(),
            Self::Days7 => h.as_of(h.today - 7),
            Self::Days30 => h.as_of(h.today - 30),
            Self::Days90 => h.as_of(h.today - 90),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Control {
    Window(usize),
    Skill(usize),
    Compare(Comparison),
    PatternStep(bool),
    SpeedStep(bool),
    Period(Period),
    Metric(patterns::Metric),
}
pub(super) struct State {
    window: usize,
    skills: [bool; 7],
    comparison: Comparison,
    pattern: usize,
    bucket: Option<u32>,
    period: Period,
    metric: patterns::Metric,
}
impl Default for State {
    fn default() -> Self {
        Self {
            window: 1,
            skills: [true; 7],
            comparison: Comparison::First,
            pattern: 0,
            bucket: None,
            period: Period::Daily,
            metric: patterns::Metric::Accuracy,
        }
    }
}
impl State {
    pub(super) fn apply(&mut self, c: Control) {
        match c {
            Control::Window(i) => self.window = i,
            Control::Skill(i) => self.skills[i] = !self.skills[i],
            Control::Compare(v) => self.comparison = v,
            Control::PatternStep(next) => {
                self.pattern = (self.pattern + if next { 1 } else { 9 }) % 10
            }
            Control::SpeedStep(next) => {
                let i = self.bucket.map_or(0, |b| b + 1);
                let count = MAX_BUCKET + 2;
                let i = (i + if next { 1 } else { count - 1 }) % count;
                self.bucket = i.checked_sub(1);
            }
            Control::Period(v) => self.period = v,
            Control::Metric(v) => self.metric = v,
        }
    }
}
#[derive(Clone, Copy, Debug)]
struct Point {
    x: i64,
    y: f64,
    notes: u64,
    join: bool,
}
#[derive(Clone, Copy)]
enum Style {
    Line,
    Step,
    Peak,
    Dots,
}
#[derive(Default)]
struct Series {
    points: Vec<Point>,
}
impl Series {
    // Keep endpoints and extrema in every contiguous run and x bucket. Missing
    // samples break lines; a reduction must never manufacture a bridge.
    fn new(raw: impl IntoIterator<Item = Option<Point>>, span: (i64, i64)) -> Self {
        let mut out = Vec::new();
        let mut group: Vec<Point> = Vec::new();
        let mut bucket = None;
        fn flush(group: &mut Vec<Point>, out: &mut Vec<Point>) {
            if group.is_empty() {
                return;
            }
            let min = group
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.y.total_cmp(&b.1.y))
                .unwrap()
                .0;
            let max = group
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.y.total_cmp(&b.1.y))
                .unwrap()
                .0;
            let mut indices = [0, min, max, group.len() - 1];
            indices.sort_unstable();
            let mut last = None;
            for i in indices {
                if last != Some(i) {
                    let mut p = group[i];
                    if i > 0 {
                        p.join = true;
                    }
                    out.push(p);
                    last = Some(i);
                }
            }
            group.clear();
        }
        for p in raw {
            let Some(mut p) = p.filter(|p| p.y.is_finite()) else {
                flush(&mut group, &mut out);
                bucket = None;
                continue;
            };
            let b = (((p.x as f64 - span.0 as f64) / (span.1 as f64 - span.0 as f64).max(1.0))
                * REDUCTION_BINS as f64)
                .floor() as usize;
            if bucket != Some(b) || !p.join {
                flush(&mut group, &mut out);
            }
            if bucket.is_none() {
                p.join = false;
            }
            bucket = Some(b);
            group.push(p);
        }
        flush(&mut group, &mut out);
        Self { points: out }
    }
}
fn point(x: i64, y: Option<f64>, notes: u64, join: bool) -> Option<Point> {
    y.map(|y| Point { x, y, notes, join })
}
struct RangeView {
    key: (Range, usize),
    days: (i64, i64),
    attempts: (i64, i64),
    ratings: [Series; 8],
    performance: [[Series; 2]; 3],
    peak: Series,
}
fn attempt_values(a: &AttemptPoint, k: usize, w: usize) -> (Option<f64>, Option<f64>, usize) {
    let r = a.rolling[w];
    match k {
        0 => (a.ssr.map(f64::from), r.ssr.value, r.ssr.samples),
        1 => (a.msd, r.msd.value, r.msd.samples),
        _ => (Some(a.accuracy), r.accuracy.value, r.accuracy.samples),
    }
}
impl RangeView {
    fn new(h: &History, range: Range, w: usize) -> Self {
        let days = (h.first_day(range), h.today);
        let r = h.rating_in(range);
        let a = h.attempts_in(range);
        let attempts = (
            a.first().map_or(0, |v| v.ordinal as i64),
            a.last().map_or(0, |v| v.ordinal as i64),
        );
        let ratings = std::array::from_fn(|k| {
            Series::new(
                r.iter()
                    .map(|p| point(p.day, p.values.map(|v| f64::from(v[k])), u64::MAX, true)),
                days,
            )
        });
        let performance = std::array::from_fn(|k| {
            std::array::from_fn(|j| {
                Series::new(
                    a.iter().map(|a| {
                        let (v, avg, _) = attempt_values(a, k, w);
                        point(
                            a.ordinal as i64,
                            if j == 0 { v } else { avg },
                            u64::MAX,
                            true,
                        )
                    }),
                    attempts,
                )
            })
        });
        let peak = Series::new(
            a.iter()
                .map(|a| point(a.ordinal as i64, a.peak_ssr.map(f64::from), u64::MAX, true)),
            attempts,
        );
        Self {
            key: (range, w),
            days,
            attempts,
            ratings,
            performance,
            peak,
        }
    }
}
struct PatternView {
    key: (Range, usize, Option<u32>, Period),
    span: (i64, i64),
    series: [Series; 3],
    points: Vec<crate::analytics::progression::PatternPoint>,
}
fn pattern_value(m: &Metrics, k: usize) -> Option<f64> {
    match k {
        0 => m.heads.accuracy(),
        1 => m.heads.miss_pct(),
        _ => m.heads.deviation_ms(),
    }
}
fn metric_index(m: patterns::Metric) -> usize {
    match m {
        patterns::Metric::Accuracy => 0,
        patterns::Metric::Miss => 1,
        patterns::Metric::Deviation => 2,
    }
}
fn adjacent(period: Period, previous: i64, next: i64) -> bool {
    period.start(next - 1) == previous
}
impl PatternView {
    fn new(h: &History, range: Range, s: &State) -> Self {
        let span = (s.period.start(h.first_day(range)), s.period.start(h.today));
        let points = h.pattern_series(range, s.period, Pattern::ALL[s.pattern], s.bucket);
        let series = std::array::from_fn(|k| {
            Series::new(
                points.iter().enumerate().map(|(i, p)| {
                    point(
                        p.day,
                        pattern_value(&p.metrics, k),
                        p.metrics.heads.notes(),
                        i > 0 && adjacent(s.period, points[i - 1].day, p.day),
                    )
                }),
                span,
            )
        });
        Self {
            key: (range, s.pattern, s.bucket, s.period),
            span,
            series,
            points,
        }
    }
}
pub(super) struct View {
    history: History,
    range: Option<RangeView>,
    pattern: Option<PatternView>,
    peak_rating: Option<f32>,
    first_rating: Option<[f32; 8]>,
}
impl View {
    pub(super) fn new(history: History) -> Self {
        let peak_rating = history.peak_rating();
        let first_rating = history.rating.iter().find_map(|p| p.values);
        Self {
            history,
            range: None,
            pattern: None,
            peak_rating,
            first_rating,
        }
    }
    fn ensure(&mut self, r: Range, s: &State) {
        if self.range.as_ref().is_none_or(|v| v.key != (r, s.window)) {
            self.range = Some(RangeView::new(&self.history, r, s.window));
        }
        if self
            .pattern
            .as_ref()
            .is_none_or(|v| v.key != (r, s.pattern, s.bucket, s.period))
        {
            self.pattern = Some(PatternView::new(&self.history, r, s));
        }
    }
}
fn colors(t: &Theme) -> [Color32; 7] {
    let rgb = if t.dark {
        [
            [137, 183, 221],
            [152, 179, 154],
            [200, 172, 219],
            [222, 189, 136],
            [213, 143, 137],
            [129, 200, 200],
            [167, 169, 197],
        ]
    } else {
        [
            [47, 93, 143],
            [57, 112, 68],
            [117, 77, 148],
            [142, 96, 28],
            [160, 64, 63],
            [28, 116, 120],
            [88, 85, 136],
        ]
    };
    rgb.map(|c| Color32::from_rgb(c[0], c[1], c[2]))
}
fn fmt(v: Option<f64>, unit: &str) -> String {
    v.map_or("—".into(), |v| format!("{v:.2}{unit}"))
}
fn change(v: Option<f32>) -> String {
    v.map_or("—".into(), |v| format!("{v:+.2}"))
}
fn bounds(series: &[(&Series, Color32, Style)]) -> Option<(f64, f64)> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for (s, _, _) in series {
        for p in &s.points {
            lo = lo.min(p.y);
            hi = hi.max(p.y);
        }
    }
    if !lo.is_finite() || !hi.is_finite() {
        return None;
    }
    let pad = ((hi - lo) * 0.08).max(0.05);
    lo -= pad;
    hi += pad;
    let step = charts::nice_step((hi - lo) / 4.0, &[1., 2., 5., 10.]);
    Some(((lo / step).floor() * step, (hi / step).ceil() * step))
}
fn area(rect: Rect) -> Rect {
    Rect::from_min_max(
        rect.min + egui::vec2(62.0, 8.0),
        rect.max - egui::vec2(32.0, 34.0),
    )
}
fn x_at(a: Rect, span: (i64, i64), x: i64) -> f32 {
    charts::x_at(a, (span.0 as f64, span.1 as f64), x as f64)
}
fn x_from(a: Rect, span: (i64, i64), x: f32) -> i64 {
    charts::x_from(a, (span.0 as f64, span.1 as f64), x).round() as i64
}
use crate::ui::qds::charts::y_at;
fn tick_days(d: i64) -> String {
    data::date_label(d)
}
fn plot(
    ui: &Ui,
    t: &Theme,
    rect: Rect,
    span: (i64, i64),
    series: &[(&Series, Color32, Style)],
    unit: &str,
    dates: bool,
    hover: Option<i64>,
) -> Option<(Rect, (f64, f64))> {
    if rect.width() < 130.0 || !ui.clip_rect().intersects(rect) {
        return None;
    }
    let p = ui.painter_at(rect);
    let Some(b) = bounds(series) else {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "No samples",
            FontId::proportional(15.0),
            t.muted,
        );
        return None;
    };
    let a = area(rect);
    charts::grid_y(&p, t, a, b, (b.1 - b.0) / 4.0, 6., 11., false, |v| {
        format!("{v:.2}{unit}")
    });
    let n = ((a.width() / (if dates { 104.0 } else { 65.0 })).floor() as i64)
        .clamp(1, 7)
        .min((span.1 - span.0).max(1));
    for i in 0..=n {
        if span.0 == span.1 && i > 0 {
            break;
        }
        let v = span.0 + ((span.1 - span.0) as f64 * i as f64 / n as f64).round() as i64;
        let label = if dates { tick_days(v) } else { v.to_string() };
        p.text(
            pos2(x_at(a, span, v), a.bottom() + 9.0),
            Align2::CENTER_TOP,
            label,
            FontId::proportional(11.0),
            t.muted,
        );
    }
    let plot = p.with_clip_rect(a.expand(3.0));
    for (s, c, style) in series {
        draw_series(&plot, a, b, span, s, *c, *style, t);
    }
    if let Some(v) = hover {
        let x = x_at(a, span, v);
        p.line_segment(
            [pos2(x, a.top()), pos2(x, a.bottom())],
            Stroke::new(1.0_f32, t.focus),
        );
    }
    Some((a, b))
}
fn draw_series(
    p: &Painter,
    a: Rect,
    b: (f64, f64),
    span: (i64, i64),
    s: &Series,
    c: Color32,
    style: Style,
    t: &Theme,
) {
    let mut previous: Option<Pos2> = None;
    for v in &s.points {
        let pt = pos2(x_at(a, span, v.x), y_at(a, b, v.y));
        if v.join {
            if let Some(old) = previous {
                match style {
                    Style::Line => charts::connect(
                        p,
                        old,
                        pt,
                        Stroke::new(1.8_f32, c),
                        charts::Connection::Straight,
                    ),
                    Style::Step => charts::connect(
                        p,
                        old,
                        pt,
                        Stroke::new(1.6_f32, c),
                        charts::Connection::Step,
                    ),
                    Style::Peak => charts::connect(
                        p,
                        old,
                        pt,
                        Stroke::new(1.5_f32, c),
                        charts::Connection::DashedStep,
                    ),
                    Style::Dots => {}
                }
            }
        }
        match style {
            Style::Dots => {
                p.circle_filled(pt, 2.6, charts::alpha(c, 155));
            }
            Style::Peak => {}
            Style::Line | Style::Step => {
                let radius = if s.points.len() > 150 { 1.5 } else { 3.0 };
                charts::marker(
                    p,
                    pt,
                    radius,
                    c,
                    (v.notes < LOW_SAMPLE).then_some((t.background, 1.4)),
                );
            }
        }
        previous = Some(pt);
    }
}
fn alloc(ui: &mut Ui, height: f32, click: bool) -> (Rect, egui::Response) {
    ui.allocate_exact_size(
        Vec2::new(ui.available_width().max(1.0), height),
        if click {
            Sense::click()
        } else {
            Sense::hover()
        },
    )
}
fn hover_x(r: &egui::Response, rect: Rect, span: (i64, i64)) -> Option<i64> {
    let a = area(rect);
    r.hover_pos()
        .filter(|p| rect.width() >= 130.0 && a.contains(*p))
        .map(|p| x_from(a, span, p.x))
}
fn control(
    ui: &mut Ui,
    t: &Theme,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
    g: GroupId,
    c: Control,
    label: impl Into<egui::WidgetText>,
    selected: bool,
) {
    let r = ui.add(egui::Button::new(label).selected(selected).corner_radius(0));
    track(menu, frame, ui, t, g, Action::Progression(c), &r);
}
fn tiles(ui: &mut Ui, t: &Theme, v: &View, range: Range) {
    let h = &v.history;
    let now = h.as_of(h.today);
    let first = v.first_rating;
    let current = now.and_then(|p| p.values);
    let delta = match range {
        Range::Days7 => h.change(7),
        Range::Days30 => h.change(30),
        Range::Days90 => h.change(90),
        Range::All => current
            .zip(first)
            .map(|(a, b)| std::array::from_fn(|i| a[i] - b[i])),
    };
    let c = &h.coverage;
    let coverage = format!("{} / {} eligible scores rated", c.rated, c.eligible);
    let rows = [
        (
            "Player Rating",
            rating_value(current.map(|v| v[0])),
            coverage.clone(),
        ),
        (
            "Peak Rating",
            rating_value(v.peak_rating),
            "All-time peak end-of-day rating".into(),
        ),
        (
            "Rating Change",
            change(delta.map(|v| v[0])),
            format!("{} · change from preceding snapshot", range.label()),
        ),
        (
            "Peak SSR",
            rating_value(now.and_then(|p| p.peak_ssr)),
            "All-time peak SSR".into(),
        ),
    ];
    let n = if ui.available_width() >= 900.0 {
        4
    } else if ui.available_width() >= 420.0 {
        2
    } else {
        1
    };
    for chunk in rows.chunks(n) {
        ui.columns(n, |cols| {
            for (col, (label, v, tip)) in cols.iter_mut().zip(chunk) {
                crate::ui::qds::metric::card(
                    col,
                    t,
                    label,
                    v,
                    tip.as_str(),
                    crate::ui::qds::metric::CardDensity::Regular,
                );
            }
        });
    }
}
fn rating_plot(ui: &mut Ui, t: &Theme, h: &History, v: &RangeView) {
    heading(ui, t, "Player Rating Progression");
    let (rect, r) = alloc(ui, MAIN_HEIGHT, false);
    let hover = hover_x(&r, rect, v.days);
    plot(
        ui,
        t,
        rect,
        v.days,
        &[(&v.ratings[0], t.accent, Style::Step)],
        "",
        true,
        hover,
    );
    if let Some(d) = hover {
        if let Some(p) = h.as_of(d) {
            if let Some(v) = p.values {
                r.on_hover_text(format!(
                    "{}\nPlayer Rating {:.3}",
                    data::date_label(d),
                    v[0]
                ));
            }
        }
    }
}
fn performance(
    ui: &mut Ui,
    t: &Theme,
    h: &History,
    v: &RangeView,
    s: &State,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
) -> Option<i64> {
    heading(ui, t, "Performance History");
    menu.row(PROGRESSION_PERFORMANCE);
    ui.horizontal_wrapped(|ui| {
        ui.label("Rolling Window");
        for (i, w) in WINDOWS.iter().enumerate() {
            control(
                ui,
                t,
                menu,
                frame,
                PROGRESSION_PERFORMANCE,
                Control::Window(i),
                w.to_string(),
                s.window == i,
            );
        }
    });
    ui.add_space(CONTROL_GAP);
    let a = h.attempts_in(v.key.0);
    let names = ["SSR", "Played MSD", "Accuracy"];
    let cols = [t.accent, colors(t)[0], colors(t)[2]];
    let units = ["", "", "%"];
    let mut plots = Vec::with_capacity(3);
    for k in 0..3 {
        ui.horizontal(|ui| {
            ui.label(RichText::new(names[k]).strong().size(18.0).color(t.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(fmt(
                        a.last().and_then(|a| attempt_values(a, k, s.window).1),
                        units[k],
                    ))
                    .size(18.0)
                    .color(cols[k]),
                );
            });
        });
        plots.push(alloc(ui, PERFORMANCE_HEIGHT, true));
        ui.add_space(8.0);
    }
    let hover = plots
        .iter()
        .enumerate()
        .find_map(|(k, (rect, r))| hover_x(r, *rect, v.attempts).map(|x| (k, x)));
    let selected = hover.and_then(|(_, x)| a.get((x - v.attempts.0) as usize));
    let mut opened = None;
    for (k, (rect, r)) in plots.into_iter().enumerate() {
        let mut series = vec![
            (&v.performance[k][0], cols[k], Style::Dots),
            (&v.performance[k][1], cols[k], Style::Line),
        ];
        if k == 0 {
            series.push((&v.peak, t.warning, Style::Peak));
        }
        let geom = plot(
            ui,
            t,
            rect,
            v.attempts,
            &series,
            units[k],
            false,
            selected.map(|a| a.ordinal as i64),
        );
        if let (Some(a), Some((area, b))) = (selected, geom) {
            let (raw, rolling, n) = attempt_values(a, k, s.window);
            let x = x_at(area, v.attempts, a.ordinal as i64);
            if let Some(raw) = raw {
                let pt = pos2(x, y_at(area, b, raw));
                ui.painter_at(rect).circle_filled(pt, 4.5, t.focus);
                if hover.is_some_and(|(i, _)| i == k)
                    && r.clicked()
                    && r.interact_pointer_pos()
                        .is_some_and(|p| p.distance(pt) <= 12.0)
                {
                    opened = Some(a.id);
                }
            }
            if hover.is_some_and(|(i, _)| i == k) {
                r.on_hover_text(format!("{}\n{} · {:.2}× · Score #{}\nMSD {} · SSR {} · Accuracy {}\nRolling {} ({n} samples)\nClick a score point to open recorded results",a.title,data::date_label(a.day),a.rate,a.ordinal,fmt(a.msd,""),fmt(a.ssr.map(f64::from),""),fmt(Some(a.accuracy),"%"),fmt(rolling,units[k])));
            }
        }
    }
    ui.horizontal_wrapped(|ui| {
        for (label, style, c) in [
            ("Score", Style::Dots, t.text),
            ("Rolling Average", Style::Line, t.text),
            ("Peak SSR", Style::Peak, t.warning),
        ] {
            let (r, _) = ui.allocate_exact_size(Vec2::new(26.0, 14.0), Sense::hover());
            let p = ui.painter_at(r);
            let a = pos2(r.left() + 2.0, r.center().y);
            let b = pos2(r.right() - 2.0, r.center().y);
            match style {
                Style::Dots => {
                    p.circle_filled(r.center(), 3.0, c);
                }
                Style::Peak => charts::dashed(&p, a, b, Stroke::new(1.5_f32, c), 5., 4.),
                _ => {
                    p.line_segment([a, b], Stroke::new(2.0_f32, c));
                }
            };
            ui.label(RichText::new(label).color(t.muted));
            ui.add_space(12.0);
        }
    });
    opened
}
fn skill_plot(
    ui: &mut Ui,
    t: &Theme,
    h: &History,
    v: &RangeView,
    s: &State,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
) {
    heading(ui, t, "Skillset Progression");
    let c = colors(t);
    menu.row(PROGRESSION_SKILLS);
    ui.horizontal_wrapped(|ui| {
        for k in 0..7 {
            control(
                ui,
                t,
                menu,
                frame,
                PROGRESSION_SKILLS,
                Control::Skill(k),
                RichText::new(SKILLSETS[k + 1]).color(if s.skills[k] { c[k] } else { t.muted }),
                s.skills[k],
            );
        }
    });
    ui.add_space(CONTROL_GAP);
    let series = (0..7)
        .filter(|&k| s.skills[k])
        .map(|k| (&v.ratings[k + 1], c[k], Style::Step))
        .collect::<Vec<_>>();
    let (rect, r) = alloc(ui, MAIN_HEIGHT, false);
    let hover = hover_x(&r, rect, v.days);
    plot(ui, t, rect, v.days, &series, "", true, hover);
    if let Some(d) = hover {
        if let Some(values) = h.as_of(d).and_then(|p| p.values) {
            let mut lines = vec![data::date_label(d)];
            lines.extend(
                (0..7)
                    .filter(|&k| s.skills[k])
                    .map(|k| format!("{}: {:.3}", SKILLSETS[k + 1], values[k + 1])),
            );
            r.on_hover_text(lines.join("\n"));
        }
    }
}
fn evolution_table(
    ui: &mut Ui,
    t: &Theme,
    cur: Option<[f32; 8]>,
    prev: Option<[f32; 8]>,
    height: f32,
) {
    let width = ui.available_width().max(1.0);
    let spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    let row = (height / 8.0).max(26.0);
    for i in 0..8 {
        let (rect, _) = alloc(ui, row, false);
        let p = ui.painter_at(rect);
        if i > 1 {
            p.line_segment(
                [rect.left_top(), rect.right_top()],
                Stroke::new(1.0_f32, t.border),
            );
        }
        let labels = if i == 0 {
            ["SKILLSET".to_owned(), "CURRENT".into(), "CHANGE".into()]
        } else {
            [
                SKILLSETS[i].into(),
                rating_value(cur.map(|v| v[i])),
                change(cur.zip(prev).map(|(a, b)| a[i] - b[i])),
            ]
        };
        let font = FontId::proportional(if i == 0 { 12.0 } else { 16.0 });
        for (k, (l, (a, b))) in labels
            .iter()
            .zip([(0., 0.48), (0.48, 0.74), (0.74, 1.)])
            .enumerate()
        {
            let cell = Rect::from_min_max(
                pos2(rect.left() + width * a, rect.top()),
                pos2(rect.left() + width * b, rect.bottom()),
            );
            let color = if i == 0 {
                t.muted
            } else if k == 2 {
                match cur.zip(prev).map(|(a, b)| a[i] - b[i]) {
                    Some(v) if v > 0.0 => t.success,
                    Some(v) if v < 0.0 => t.danger,
                    _ => t.text,
                }
            } else {
                t.text
            };
            p.with_clip_rect(cell).text(
                if k == 0 {
                    pos2(cell.left() + 3.0, cell.center().y)
                } else {
                    cell.center()
                },
                if k == 0 {
                    Align2::LEFT_CENTER
                } else {
                    Align2::CENTER_CENTER
                },
                l,
                font.clone(),
                color,
            );
        }
    }
    ui.spacing_mut().item_spacing.y = spacing;
}
fn evolution(
    ui: &mut Ui,
    t: &Theme,
    h: &History,
    s: &State,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
) {
    heading(ui, t, "Skill Profile Evolution");
    menu.row(PROGRESSION_EVOLUTION);
    ui.horizontal_wrapped(|ui| {
        for v in Comparison::ALL {
            control(
                ui,
                t,
                menu,
                frame,
                PROGRESSION_EVOLUTION,
                Control::Compare(v),
                v.label(),
                s.comparison == v,
            );
        }
    });
    ui.add_space(CONTROL_GAP);
    let cur = h.as_of(h.today).and_then(|p| p.values);
    let prev = s.comparison.previous(h).and_then(|p| p.values);
    let width = ui.available_width().max(1.0);
    if let Some(f) = charts::radar::pair_scale(width) {
        let left = charts::radar::RADAR_WIDTH * f;
        let right = charts::radar::BARS_WIDTH * f;
        let height = charts::radar::CHART_HEIGHT * f;
        crate::ui::qds::layout::centered(ui, left + right + charts::radar::CHART_GAP, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = charts::radar::CHART_GAP;
                ui.allocate_ui_with_layout(
                    Vec2::new(left, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(left);
                        charts::radar::radar_body(ui, t, cur, prev, f);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(right, height),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(right);
                        evolution_table(ui, t, cur, prev, height);
                    },
                );
            });
        });
    } else {
        let f = (width / charts::radar::RADAR_WIDTH).min(charts::radar::CHART_SCALE);
        crate::ui::qds::layout::centered(ui, charts::radar::RADAR_WIDTH * f, |ui| {
            charts::radar::radar_body(ui, t, cur, prev, f)
        });
        evolution_table(ui, t, cur, prev, 320.0);
    }
    legend(ui, t, &[("Current", t.accent), ("Previous", t.muted)]);
}
fn bucket_label(b: Option<u32>) -> String {
    match b {
        None => "All".into(),
        Some(v) if v == MAX_BUCKET => format!("{v}+"),
        Some(v) => format!("{v}–{}", v + 1),
    }
}
fn pattern_controls(
    ui: &mut Ui,
    t: &Theme,
    s: &mut State,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
) {
    menu.row(PROGRESSION_PATTERN);
    ui.horizontal_wrapped(|ui| {
        ui.label("Pattern");
        control(
            ui,
            t,
            menu,
            frame,
            PROGRESSION_PATTERN,
            Control::PatternStep(false),
            "‹",
            false,
        );
        egui::ComboBox::from_id_salt("progression-pattern")
            .width(132.0)
            .selected_text(Pattern::ALL[s.pattern].name())
            .show_ui(ui, |ui| {
                for (i, p) in Pattern::ALL.iter().enumerate() {
                    ui.selectable_value(&mut s.pattern, i, p.name());
                }
            });
        control(
            ui,
            t,
            menu,
            frame,
            PROGRESSION_PATTERN,
            Control::PatternStep(true),
            "›",
            false,
        );
        ui.add_space(12.0);
        ui.label("Speed (RPS)");
        control(
            ui,
            t,
            menu,
            frame,
            PROGRESSION_PATTERN,
            Control::SpeedStep(false),
            "‹",
            false,
        );
        egui::ComboBox::from_id_salt("progression-speed")
            .width(84.0)
            .selected_text(bucket_label(s.bucket))
            .show_ui(ui, |ui| {
                for b in std::iter::once(None).chain((0..=MAX_BUCKET).map(Some)) {
                    ui.selectable_value(&mut s.bucket, b, bucket_label(b));
                }
            });
        control(
            ui,
            t,
            menu,
            frame,
            PROGRESSION_PATTERN,
            Control::SpeedStep(true),
            "›",
            false,
        );
    });
    menu.row(PROGRESSION_PATTERN);
    ui.horizontal_wrapped(|ui| {
        for v in Period::ALL {
            control(
                ui,
                t,
                menu,
                frame,
                PROGRESSION_PATTERN,
                Control::Period(v),
                v.label(),
                s.period == v,
            );
        }
        ui.add_space(12.0);
        for v in [
            patterns::Metric::Accuracy,
            patterns::Metric::Miss,
            patterns::Metric::Deviation,
        ] {
            control(
                ui,
                t,
                menu,
                frame,
                PROGRESSION_PATTERN,
                Control::Metric(v),
                v.label(),
                s.metric == v,
            );
        }
    });
    ui.add_space(CONTROL_GAP);
}
fn pattern_plot(ui: &mut Ui, t: &Theme, v: &PatternView, s: &State) {
    let k = metric_index(s.metric);
    let unit = if k == 2 { " ms" } else { "%" };
    let (rect, r) = alloc(ui, MAIN_HEIGHT, false);
    let hover = hover_x(&r, rect, v.span).and_then(|d| {
        let day = s.period.start(d);
        v.points
            .binary_search_by_key(&day, |p| p.day)
            .ok()
            .map(|i| &v.points[i])
    });
    plot(
        ui,
        t,
        rect,
        v.span,
        &[(&v.series[k], t.accent, Style::Line)],
        unit,
        true,
        hover.map(|p| p.day),
    );
    if let Some(p) = hover {
        r.on_hover_text(format!(
            "{} · {}\n{}: {}\n{} notes",
            data::date_label(p.day),
            s.period.label(),
            s.metric.label(),
            fmt(pattern_value(&p.metrics, k), unit),
            p.metrics.heads.notes()
        ));
    }
}
pub(super) fn draw(
    ui: &mut Ui,
    t: &Theme,
    view: Option<&mut Result<View, String>>,
    range: Range,
    s: &mut State,
    running: bool,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
) -> Option<i64> {
    let v = match view {
        Some(Ok(v)) => v,
        _ => {
            ui.label("—");
            return None;
        }
    };
    v.ensure(range, s);
    tiles(ui, t, v, range);
    if running {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Calculating analytics…");
        });
    }
    rating_plot(ui, t, &v.history, v.range.as_ref().unwrap());
    ui.add_space(SECTION_GAP);
    let opened = performance(ui, t, &v.history, v.range.as_ref().unwrap(), s, menu, frame);
    ui.add_space(SECTION_GAP);
    skill_plot(ui, t, &v.history, v.range.as_ref().unwrap(), s, menu, frame);
    ui.add_space(SECTION_GAP);
    evolution(ui, t, &v.history, s, menu, frame);
    ui.add_space(SECTION_GAP);
    heading(ui, t, "Pattern Progression");
    pattern_controls(ui, t, s, menu, frame);
    v.ensure(range, s);
    pattern_plot(ui, t, v.pattern.as_ref().unwrap(), s);
    opened
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reduction_preserves_extrema_and_gaps() {
        let raw = (0..10000).map(|i| {
            if i == 5000 {
                None
            } else {
                point(
                    i,
                    Some(if i == 2222 {
                        100.0
                    } else if i == 7777 {
                        -50.0
                    } else {
                        3.0
                    }),
                    40,
                    true,
                )
            }
        });
        let s = Series::new(raw, (0, 9999));
        assert_eq!(s.points.first().unwrap().x, 0);
        assert_eq!(s.points.last().unwrap().x, 9999);
        assert!(s.points.iter().any(|p| p.y == 100.0));
        assert!(s.points.iter().any(|p| p.y == -50.0));
        assert!(!s.points.iter().find(|p| p.x == 5001).unwrap().join);
        assert!(s.points.len() <= 4 * (REDUCTION_BINS + 3));
    }
    #[test]
    fn missing_periods_and_single_point() {
        assert!(adjacent(Period::Daily, 5, 6));
        assert!(!adjacent(Period::Daily, 5, 7));
        assert!(adjacent(Period::Weekly, 4, 11));
        assert!(!adjacent(Period::Weekly, 4, 18));
        let r = Rect::from_min_size(pos2(10., 10.), Vec2::new(100., 100.));
        assert_eq!(x_at(r, (3, 3), 3), 60.0);
        assert_eq!(x_from(r, (3, 3), 100.), 3);
    }
    #[test]
    fn axes_cover_negative_and_constant_values() {
        let s = Series::new(
            [
                point(0, Some(-20.), 4, false),
                point(1, Some(100.), 4, true),
            ],
            (0, 1),
        );
        let b = bounds(&[(&s, Color32::WHITE, Style::Line)]).unwrap();
        assert!(b.0 < -20. && b.1 > 100.);
        let s = Series::new([point(0, Some(0.), 4, false)], (0, 0));
        let b = bounds(&[(&s, Color32::WHITE, Style::Line)]).unwrap();
        assert!(b.0 < 0. && b.1 > 0.);
    }
    #[test]
    fn controls_wrap_and_default() {
        let mut s = State::default();
        assert_eq!(s.window, 1);
        s.apply(Control::SpeedStep(false));
        assert_eq!(s.bucket, Some(MAX_BUCKET));
        s.apply(Control::SpeedStep(true));
        assert_eq!(s.bucket, None);
        s.apply(Control::PatternStep(false));
        assert_eq!(s.pattern, 9);
        s.apply(Control::PatternStep(true));
        assert_eq!(s.pattern, 0);
    }
}
