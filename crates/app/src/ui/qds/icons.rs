//! Original, font-independent QDS pictograms in a normalized 24-point space.
use egui_sdl3::egui::{self, Color32, Painter, Rect, Stroke};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Back,
    Settings,
    Scores,
    Profile,
    Refresh,
    Play,
    Pause,
    Retry,
    History,
    Star,
    StarFilled,
    Random,
    Volume,
    Muted,
    Search,
    Close,
    Add,
    Remove,
    Check,
    ChevronDown,
    Help,
    SkipBack,
    SkipForward,
    Exit,
    Target,
    Palette,
    Folder,
    Layers,
    Keyboard,
    Activity,
    Monitor,
    Timer,
    Compass,
}

/// Draw at the requested size, preserving aspect ratio. All colors are supplied
/// by the caller; no font, texture, asset decoding or renderer state is needed.
pub fn paint(p: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let size = rect.width().min(rect.height());
    if !size.is_finite() || size <= 0.0 {
        return;
    }
    let unit = size / 24.0;
    let origin = rect.center() - egui::Vec2::splat(size * 0.5);
    let point = |x: f32, y: f32| origin + egui::vec2(x * unit, y * unit);
    let stroke = Stroke::new(1.8_f32 * unit, color);
    let path = |xy: &[(f32, f32)]| {
        p.add(egui::Shape::line(
            xy.iter().map(|&(x, y)| point(x, y)).collect(),
            stroke,
        ));
    };
    let polygon = |xy: &[(f32, f32)]| {
        p.add(egui::Shape::convex_polygon(
            xy.iter().map(|&(x, y)| point(x, y)).collect(),
            color,
            Stroke::NONE,
        ));
    };
    let circle = |x, y, r: f32| {
        p.circle_stroke(point(x, y), r * unit, stroke);
    };
    let square = |x, y, w, h| {
        p.rect_filled(
            Rect::from_min_max(point(x, y), point(x + w, y + h)),
            0,
            color,
        );
    };
    match icon {
        Icon::Back => {
            path(&[(20., 12.), (4., 12.), (11., 5.)]);
            path(&[(4., 12.), (11., 19.)]);
        }
        Icon::Settings => {
            let mut teeth = Vec::with_capacity(33);
            for i in 0..8 {
                for (offset, r) in [(-0.45, 7.8_f32), (-0.24, 10.), (0.24, 10.), (0.45, 7.8)] {
                    let a = (i as f32 + offset) * std::f32::consts::FRAC_PI_4;
                    teeth.push((12. + r * a.cos(), 12. + r * a.sin()));
                }
            }
            teeth.push(teeth[0]);
            path(&teeth);
            circle(12., 12., 3.4);
        }
        Icon::Scores => {
            path(&[(3., 3.), (3., 21.), (21., 21.)]);
            square(6., 12., 3., 7.);
            square(11., 7., 3., 12.);
            square(16., 3., 3., 16.);
        }
        Icon::Profile => {
            circle(12., 7., 4.);
            path(&[
                (4., 21.),
                (4., 17.),
                (7., 13.),
                (17., 13.),
                (20., 17.),
                (20., 21.),
            ]);
        }
        Icon::Refresh => {
            path(&[
                (20., 10.),
                (19., 6.),
                (15., 3.),
                (9., 3.),
                (5., 6.),
                (4., 10.),
            ]);
            path(&[(15., 10.), (20., 10.), (20., 4.)]);
            path(&[
                (4., 14.),
                (5., 18.),
                (9., 21.),
                (15., 21.),
                (19., 18.),
                (20., 14.),
            ]);
            path(&[(9., 14.), (4., 14.), (4., 20.)]);
        }
        Icon::Play => polygon(&[(7., 4.), (20., 12.), (7., 20.)]),
        Icon::Pause => {
            square(6., 4., 4., 16.);
            square(14., 4., 4., 16.);
        }
        Icon::Retry | Icon::History => {
            path(&[
                (4., 10.),
                (5., 6.),
                (9., 3.),
                (15., 3.),
                (19., 6.),
                (21., 12.),
                (19., 18.),
                (15., 21.),
                (9., 21.),
                (5., 18.),
            ]);
            path(&[(4., 4.), (4., 10.), (10., 10.)]);
            if icon == Icon::History {
                path(&[(12., 7.), (12., 12.), (16., 14.)]);
            }
        }
        Icon::Star | Icon::StarFilled => {
            let mut pts = Vec::with_capacity(11);
            for i in 0..10 {
                let a = (i as f32) * std::f32::consts::PI / 5. - std::f32::consts::FRAC_PI_2;
                let r = if i % 2 == 0 { 10. } else { 4.5 };
                pts.push((12. + r * a.cos(), 12. + r * a.sin()));
            }
            if icon == Icon::StarFilled {
                for i in 0..10 {
                    polygon(&[(12., 12.), pts[i], pts[(i + 1) % 10]]);
                }
            }
            pts.push(pts[0]);
            path(&pts);
        }
        Icon::Random => {
            path(&[(3., 5.), (7., 5.), (17., 19.), (21., 19.)]);
            path(&[(3., 19.), (7., 19.), (10., 15.)]);
            path(&[(14., 9.), (17., 5.), (21., 5.)]);
            path(&[(17., 1.8), (21., 5.), (17., 8.2)]);
            path(&[(17., 15.8), (21., 19.), (17., 22.2)]);
        }
        Icon::Volume | Icon::Muted => {
            path(&[
                (3., 9.),
                (7., 9.),
                (12., 4.),
                (12., 20.),
                (7., 15.),
                (3., 15.),
                (3., 9.),
            ]);
            if icon == Icon::Muted {
                path(&[(16., 9.), (21., 15.)]);
                path(&[(21., 9.), (16., 15.)]);
            } else {
                path(&[(15., 8.), (17., 10.), (17., 14.), (15., 16.)]);
                path(&[(18., 5.), (21., 9.), (21., 15.), (18., 19.)]);
            }
        }
        Icon::Search => {
            circle(10., 10., 6.5);
            path(&[(15., 15.), (21., 21.)]);
        }
        Icon::Close => {
            path(&[(5., 5.), (19., 19.)]);
            path(&[(5., 19.), (19., 5.)]);
        }
        Icon::Add | Icon::Remove => {
            path(&[(4., 12.), (20., 12.)]);
            if icon == Icon::Add {
                path(&[(12., 4.), (12., 20.)]);
            }
        }
        Icon::Check => path(&[(4., 12.), (9., 17.), (20., 6.)]),
        Icon::ChevronDown => path(&[(5., 9.), (12., 16.), (19., 9.)]),
        Icon::Help => {
            circle(12., 12., 9.);
            path(&[
                (9., 8.),
                (10., 6.5),
                (14., 6.5),
                (15., 8.),
                (15., 10.),
                (12., 12.),
                (12., 14.),
            ]);
            p.circle_filled(point(12., 17.5), unit, color);
        }
        Icon::SkipBack => {
            polygon(&[(18., 5.), (7., 12.), (18., 19.)]);
            square(3., 5., 2., 14.);
        }
        Icon::SkipForward => {
            polygon(&[(6., 5.), (17., 12.), (6., 19.)]);
            square(19., 5., 2., 14.);
        }
        Icon::Exit => {
            path(&[(11., 4.), (4., 4.), (4., 20.), (11., 20.)]);
            path(&[(9., 12.), (21., 12.), (16., 7.)]);
            path(&[(21., 12.), (16., 17.)]);
        }
        Icon::Palette => {
            path(&[
                (12., 3.),
                (6., 4.),
                (3., 8.),
                (3., 15.),
                (7., 20.),
                (13., 21.),
                (15., 18.),
                (14., 15.),
                (17., 13.),
                (21., 13.),
                (21., 8.),
                (17., 4.),
                (12., 3.),
            ]);
            for (x, y) in [(8., 8.), (13., 7.), (17., 9.), (7., 13.)] {
                p.circle_filled(point(x, y), 1.15 * unit, color);
            }
        }
        Icon::Folder => path(&[
            (3., 6.),
            (10., 6.),
            (12., 9.),
            (21., 9.),
            (21., 20.),
            (3., 20.),
            (3., 6.),
        ]),
        Icon::Layers => {
            path(&[(3., 8.), (12., 3.), (21., 8.), (12., 13.), (3., 8.)]);
            path(&[(3., 12.), (12., 17.), (21., 12.)]);
            path(&[(3., 16.), (12., 21.), (21., 16.)]);
        }
        Icon::Keyboard => {
            path(&[(2., 5.), (22., 5.), (22., 19.), (2., 19.), (2., 5.)]);
            for y in [8., 11.] {
                for x in [5., 9., 13., 17.] {
                    square(x, y, 2., 1.5);
                }
            }
            square(7., 15., 10., 1.5);
        }
        Icon::Activity => path(&[
            (2., 12.),
            (6., 12.),
            (9., 5.),
            (13., 19.),
            (16., 12.),
            (22., 12.),
        ]),
        Icon::Monitor => {
            path(&[(3., 3.), (21., 3.), (21., 16.), (3., 16.), (3., 3.)]);
            path(&[(12., 16.), (12., 21.)]);
            path(&[(7., 21.), (17., 21.)]);
        }
        Icon::Timer => {
            circle(12., 13., 8.);
            path(&[(12., 13.), (12., 8.)]);
            path(&[(9., 2.), (15., 2.)]);
            path(&[(12., 2.), (12., 5.)]);
        }
        Icon::Compass => {
            circle(12., 12., 9.);
            path(&[(8., 16.), (10., 10.), (16., 8.), (14., 14.), (8., 16.)]);
        }
        Icon::Target => {
            circle(12., 12., 9.);
            circle(12., 12., 4.);
            p.circle_filled(point(12., 12.), unit, color);
        }
    }
}
