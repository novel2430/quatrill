//! Theme-aware Skills UI. Only cached numbers reach this renderer.
use super::*;
use crate::analytics::rating::Rated;
use crate::ui::qds::table::{MetricColumns, metric_clip};

// Use the same fixed Painter anchors for header and rows, as on Scores.
#[derive(Clone, Copy, Debug)]
struct PerformanceColumns {
    title_right: f32,
    cell_width: f32,
    rate: Option<f32>,
    msd: Option<f32>,
    accuracy: Option<f32>,
    ssr: f32,
}
fn performance_columns(rect: Rect) -> PerformanceColumns {
    let w = rect.width().max(0.0);
    let wide = w >= 520.0;
    let compact = w < 300.0;
    let count = if wide {
        4
    } else if compact {
        1
    } else {
        2
    };
    let cell_width = (w * 0.65 / count as f32).min(104.0);
    let mut metrics = MetricColumns::new(rect.right() - (w * 0.04).min(12.0), cell_width);
    let mut take = || metrics.take();
    let ssr = take();
    let accuracy = (!compact).then(&mut take);
    let msd = wide.then(&mut take);
    let rate = wide.then(&mut take);
    PerformanceColumns {
        title_right: (metrics.remaining_right() - 8.0).max(rect.left()),
        cell_width,
        rate,
        msd,
        accuracy,
        ssr,
    }
}

fn performance_title_clip(rect: Rect, c: PerformanceColumns) -> Rect {
    let left = (rect.left() + 12.0).min(c.title_right);
    Rect::from_min_max(
        pos2(left, rect.top()),
        pos2((c.title_right - 10.0).max(left), rect.bottom()),
    )
}
fn performances(
    ui: &mut Ui,
    t: &Theme,
    rows: &[Rated],
    skill: usize,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
) {
    if rows.is_empty() {
        ui.label("No rated performances");
        return;
    }
    let width = ui.available_width().max(1.0);
    let spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    let (header, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
    let c = performance_columns(header);
    let p = ui.painter_at(header);
    let clip = performance_title_clip(header, c);
    p.with_clip_rect(clip).text(
        pos2(clip.left(), header.center().y),
        Align2::LEFT_CENTER,
        "SONG",
        FontId::proportional(12.0),
        t.muted,
    );
    for (x, label) in [
        (c.rate, "RATE"),
        (c.msd, "MSD"),
        (c.accuracy, "WIFE3"),
        (Some(c.ssr), "SSR"),
    ] {
        if let Some(x) = x {
            p.with_clip_rect(metric_clip(header, c.cell_width, x)).text(
                pos2(x, header.center().y),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(12.0),
                t.muted,
            );
        }
    }
    for (i, r) in rows.iter().enumerate() {
        menu.row(nm::LIST);
        let (rect, allocation) = ui.allocate_exact_size(Vec2::new(width, 58.0), Sense::hover());
        let res = ui.interact(rect, allocation.id.with("body"), Sense::click());
        let p = ui.painter_at(rect);
        let c = performance_columns(rect);
        p.rect_filled(
            rect,
            0,
            if ui.rect_contains_pointer(rect) {
                t.hover
            } else {
                t.background
            },
        );
        let clip = performance_title_clip(rect, c);
        let text = p.with_clip_rect(clip);
        text.text(
            pos2(clip.left(), rect.top() + 10.0),
            Align2::LEFT_TOP,
            if r.title.is_empty() {
                "Untitled"
            } else {
                &r.title
            },
            FontId::proportional(16.0),
            t.text,
        );
        text.text(
            pos2(clip.left(), rect.top() + 32.0),
            Align2::LEFT_TOP,
            &r.artist,
            FontId::proportional(12.0),
            t.muted,
        );
        let metric = |x: Option<f32>, value: &str, color| {
            if let Some(x) = x {
                p.with_clip_rect(metric_clip(rect, c.cell_width, x)).text(
                    pos2(x, rect.center().y),
                    Align2::CENTER_CENTER,
                    value,
                    FontId::proportional(14.0),
                    color,
                );
            }
        };
        metric(c.rate, &format!("{:.2}×", r.rate), t.muted);
        metric(
            c.msd,
            &r.msd.map_or("—".into(), |v| format!("{v:.2}")),
            t.muted,
        );
        metric(c.accuracy, &format!("{:.2}%", r.accuracy), t.text);
        metric(Some(c.ssr), &format!("{:.2}", r.values[skill]), t.accent);
        if i > 0 {
            let y = rect.top() + 0.5;
            p.line_segment(
                [pos2(rect.left(), y), pos2(rect.right(), y)],
                Stroke::new(1.0_f32, t.border),
            );
        }
        let res = res.on_hover_text(format!(
            "{}\n{}\n{:.2}× · MSD {} · {:.2}%\n{} SSR {:.2}\nOpen recorded results",
            r.title,
            r.artist,
            r.rate,
            r.msd.map_or("—".into(), |v| format!("{v:.2}")),
            r.accuracy,
            SKILLSETS[skill],
            r.values[skill]
        ));
        track(menu, frame, ui, t, nm::LIST, Action::Recorded(r.id), &res);
    }
    ui.spacing_mut().item_spacing.y = spacing;
}
pub(super) fn draw(
    ui: &mut Ui,
    t: &Theme,
    ratings: Option<&Result<Ratings, String>>,
    skill: usize,
    running: bool,
    menu: &mut Menu<Action>,
    frame: &NavFrame,
) {
    let Some(Ok(r)) = ratings else {
        ui.label("—");
        return;
    };
    let metrics = [
        (
            "Player Rating",
            rating_value(r.player.map(|v| v[0])),
            rating_coverage(Some(r), running, true),
        ),
        (
            "Peak SSR",
            rating_value(r.peak),
            rating_coverage(Some(r), running, false),
        ),
        (
            "Rated Charts",
            r.charts.to_string(),
            format!(
                "{} / {} eligible scores rated in selected range",
                r.rated, r.eligible
            ),
        ),
    ];
    let n = if ui.available_width() >= 560.0 {
        3
    } else if ui.available_width() >= 360.0 {
        2
    } else {
        1
    };
    for chunk in metrics.chunks(n) {
        ui.columns(n, |cols| {
            for (col, (label, val, tip)) in cols.iter_mut().zip(chunk) {
                crate::ui::qds::metric::card(
                    col,
                    t,
                    label,
                    val,
                    tip.as_str(),
                    crate::ui::qds::metric::CardDensity::Regular,
                );
            }
        });
    }
    if running {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Calculating ratings…");
        });
    }
    charts::radar::skill_charts(ui, t, r.player);
    heading(ui, t, "Top Performances");
    menu.row(nm::ACTIONS);
    ui.horizontal_wrapped(|ui| {
        for (k, name) in SKILLSETS.iter().enumerate() {
            let res = ui.add(
                egui::Button::new(*name)
                    .selected(skill == k)
                    .corner_radius(0),
            );
            track(menu, frame, ui, t, nm::ACTIONS, Action::Skill(k), &res);
        }
    });
    performances(ui, t, &r.top[skill], skill, menu, frame);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn performance_header_and_body_share_anchors() {
        for w in [1.0, 160.0, 299.0, 300.0, 519.0, 520.0, 740.0, 1920.0] {
            let header = Rect::from_min_size(pos2(21.0, 0.0), Vec2::new(w, 26.0));
            let body = Rect::from_min_size(pos2(21.0, 26.0), Vec2::new(w, 58.0));
            let h = performance_columns(header);
            let b = performance_columns(body);
            assert_eq!(
                (h.rate, h.msd, h.accuracy, h.ssr, h.title_right),
                (b.rate, b.msd, b.accuracy, b.ssr, b.title_right)
            );
            let mut last = h.title_right;
            for x in [h.rate, h.msd, h.accuracy, Some(h.ssr)]
                .into_iter()
                .flatten()
            {
                let clip = metric_clip(header, h.cell_width, x);
                assert!(clip.left() >= last - 0.001 && clip.right() <= header.right() + 0.001);
                last = clip.right();
            }
        }
    }
}
