use super::*;
use crate::ui::gameplay::Options;
#[test]
fn block_style_preferences_roundtrip() {
    let old: Options = toml::from_str("style = 'block'\nwidth = 0.42").unwrap();
    assert_eq!(old.style, Style::BlockFlat);
    assert_eq!(old.width, 0.42);
    assert_eq!(
        toml::from_str::<Options>("style = 'circle'").unwrap().style,
        Style::CircleFlat
    );
    assert_eq!(
        toml::from_str::<Options>("style = 'arrow'").unwrap().style,
        Style::Arrow
    );
    assert_eq!(Options::default().style, Style::BlockFlat);
    assert_eq!(Settings::default().style, Style::BlockFlat);
    for (id, style) in [
        ("block-flat", Style::BlockFlat),
        ("block-layered", Style::BlockLayered),
        ("block-outline", Style::BlockOutline),
        ("arrow-flat", Style::Arrow),
        ("arrow-layered", Style::ArrowLayered),
        ("arrow-outline", Style::ArrowOutline),
        ("circle-flat", Style::CircleFlat),
        ("circle-layered", Style::CircleLayered),
        ("circle-outline", Style::CircleOutline),
        ("circle-orbit", Style::CircleOrbit),
        ("classic", Style::Classic),
    ] {
        let o: Options = toml::from_str(&format!("style = '{id}'")).unwrap();
        assert_eq!(o.style, style);
        let raw = toml::to_string(&o).unwrap();
        assert!(raw.contains(&format!("style = \"{id}\"")));
        assert_eq!(toml::from_str::<Options>(&raw).unwrap(), o);
    }
}
#[test]
fn only_new_block_skins_change_special_elements() {
    for (style, _) in Style::CHOICES {
        assert_eq!(
            style.custom_block(),
            matches!(style, Style::BlockLayered | Style::BlockOutline)
        );
    }
}
fn collect(
    f: impl FnOnce(&mut dyn FnMut(SkinPart) -> Result<(), ()>) -> Result<(), ()>,
) -> Vec<SkinPart> {
    let mut parts = Vec::new();
    f(&mut |p| {
        parts.push(p);
        Ok(())
    })
    .unwrap();
    parts
}
#[test]
fn outline_receptor_is_empty_at_idle() {
    let idle = collect(|emit| receptor_parts(Style::BlockOutline, 0.0, emit));
    let pressed = collect(|emit| receptor_parts(Style::BlockOutline, 0.65, emit));
    assert_eq!(idle.len(), 4);
    assert_eq!(pressed.len(), 5);
    assert_eq!(pressed[4].opacity, 0.65);
}
#[test]
fn special_shapes_remain_within_original_head_bounds() {
    for style in [Style::BlockLayered, Style::BlockOutline] {
        for (kind, w, h) in [(NoteKind::Mine, 0.23, 0.23), (NoteKind::Lift, 0.45, 0.16)] {
            let parts = collect(|emit| special_parts(style, kind, emit));
            assert!(!parts.is_empty());
            for p in parts {
                let [x, y, a, b] = p.rect;
                assert!(
                    a > 0.0
                        && b > 0.0
                        && x >= -w - 0.00001
                        && y >= -h - 0.00001
                        && x + a <= w + 0.00001
                        && y + b <= h + 0.00001
                );
            }
        }
    }
}
#[test]
fn hold_and_roll_parts_clip_and_distinguish() {
    for style in [Style::BlockLayered, Style::BlockOutline] {
        for tail in [-100000.0, 100000.0] {
            let hold =
                collect(|emit| sustain_parts(style, false, 100., 20., 180., tail, 40., emit));
            let roll = collect(|emit| sustain_parts(style, true, 100., 20., 180., tail, 40., emit));
            assert!(roll.len() > hold.len() && roll.len() < 50);
            for p in hold.iter().chain(&roll) {
                let [x, y, w, h] = p.rect;
                assert!(
                    x >= 92.79
                        && x + w <= 107.21
                        && y >= 20.0
                        && y + h <= 180.001
                        && w > 0.0
                        && h > 0.0
                );
            }
        }
    }
}
#[test]
fn roll_stripes_do_not_restart_at_clip_boundary() {
    let parts = |lo| {
        collect(|emit| sustain_parts(Style::BlockOutline, true, 100., lo, 180., 300., 40., emit))
    };
    let a = parts(20.);
    let b = parts(40.);
    let full = |p: &&SkinPart| p.rect[1] > 50.0 && p.rect[1] + p.rect[3] < 170.0;
    let a: Vec<_> = a.iter().filter(full).map(|p| p.rect).collect();
    let b: Vec<_> = b.iter().filter(full).map(|p| p.rect).collect();
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        for (x, y) in a.iter().zip(b) {
            assert!((x - y).abs() < 0.001);
        }
    }
}
#[test]
fn layered_has_broad_high_contrast_bands() {
    let parts = block_parts(Style::BlockLayered);
    let (top, light) = parts[0];
    let (face, base) = parts[2];
    let (bottom, dark) = parts[4];
    assert!(top[3] >= 0.09 && bottom[3] >= 0.09);
    assert!(face[2] <= 0.85 && base == 0.0);
    assert!(light >= 0.60 && dark <= -0.55);
    let rgb = [112, 190, 235];
    assert_eq!(block_tint(rgb, light), [205, 232, 248]);
    assert_eq!(block_tint(rgb, dark), [45, 76, 94]);
    let area: f32 = parts.iter().map(|(r, _)| r[2] * r[3]).sum();
    assert!((area - 0.32).abs() < 0.00001);
}
#[test]
fn block_parts_fit_original_tap_bounds() {
    let eps = 0.00001;
    for style in [Style::BlockLayered, Style::BlockOutline] {
        let parts = block_parts(style);
        assert_eq!(parts.len(), 5);
        for (i, &([x, y, w, h], t)) in parts.iter().enumerate() {
            assert!(
                w > 0.0
                    && h > 0.0
                    && x >= -0.5 - eps
                    && y >= -0.16 - eps
                    && x + w <= 0.5 + eps
                    && y + h <= 0.16 + eps
            );
            assert!((-1.0..=1.0).contains(&t));
            for &([a, b, c, d], _) in &parts[..i] {
                assert!(
                    x + w <= a + eps || a + c <= x + eps || y + h <= b + eps || b + d <= y + eps
                );
            }
        }
    }
    assert_eq!(block_tint([112, 190, 235], 0.0), [112, 190, 235]);
    assert_eq!(block_tint([112, 190, 235], 1.0), [255; 3]);
    assert_eq!(block_tint([112, 190, 235], -1.0), [0; 3]);
}
