
use super::*;
#[test]
fn hud_snap_pixels() {
    for scale in [0.75_f32, 1.0, 1.25, 1.5, 2.0, 3.0] {
        for v in [11.0, 21.6, 35.75, 100.3, -2.4] {
            let px = snap_pixel(v, scale) * scale;
            assert!((px - px.round()).abs() < 0.001);
            assert!((snap_pixel(v, scale) - v).abs() <= 0.5 / scale + 0.001);
        }
    }
}
#[test]
fn feedback_rows_do_not_overlap() {
    for h in [
        [27.0, 42.0, 11.0, 11.0],
        [32.5, 52.25, 14.0, 13.5],
        [19.0, 25.0, 12.0, 12.0],
    ] {
        let y = feedback_row_offsets(h);
        for i in 0..3 {
            assert!(y[i + 1] - y[i] - h[i] >= 4.99);
        }
        for scale in [0.75_f32, 1.0, 1.25, 1.5, 2.0, 3.0] {
            for i in 0..3 {
                assert!(
                    snap_pixel(123.4 + y[i + 1], scale) >= snap_pixel(123.4 + y[i], scale) + h[i]
                );
            }
        }
    }
}
#[test]
fn feedback_stack_respects_direction() {
    let height = 130.0;
    let gap = 67.0;
    let normal = feedback_stack_top(167.2, gap, height, false, 76.0, 700.0);
    let reverse = feedback_stack_top(592.8, gap, height, true, 76.0, 700.0);
    assert!((normal - 167.2 - gap).abs() < 0.001);
    assert!((592.8 - reverse - height - gap).abs() < 0.001);
    assert_eq!(
        feedback_stack_top(20.0, gap, height, true, 12.0, 100.0),
        12.0
    );
}
#[test]
fn subdivisions() {
    for (row, i) in [
        (0, 0),
        (48, 0),
        (24, 1),
        (16, 2),
        (32, 2),
        (12, 3),
        (36, 3),
        (6, 4),
        (-12, 3),
    ] {
        assert_eq!(beat_color_index(row), i);
    }
}
#[test]
fn countdown_waits_for_audio() {
    let mut t = Transport::Pausing;
    assert!(t.observe(Some((1.0, 0, true)), 0).is_none());
    assert_eq!(t, Transport::Pausing);
    t.observe(Some((1.1, 0, false)), 0);
    assert_eq!(t, Transport::Paused);
    t = Transport::Countdown {
        until: 3_000_000_000,
    };
    assert!(t.observe(None, 2_999_999_999).is_none());
    assert!(matches!(
        t.observe(None, 3_000_000_000),
        Some(Command::Playing(true))
    ));
    assert!(!t.accepts_input());
    t.observe(Some((1.1, 0, false)), 3_000_000_001);
    assert_eq!(t, Transport::Resuming);
    t.observe(Some((1.2, 0, true)), 3_000_000_002);
    assert!(t.accepts_input());
}
#[test]
fn retry_waits_for_new_epoch() {
    let mut t = Transport::Restarting { epoch: 3 };
    t.observe(Some((3.0, 3, true)), 0);
    assert!(!t.accepts_input());
    t.observe(Some((-2.0, 4, true)), 0);
    assert!(t.accepts_input());
}
#[test]
fn seek_ack_requires_new_paused_epoch() {
    let mut t = Transport::Seeking { epoch: 4 };
    for p in [None, Some((2.0, 4, false)), Some((3.0, 5, true))] {
        t.observe(p, 0);
        assert_eq!(t, Transport::Seeking { epoch: 4 });
        assert!(!t.can_seek());
    }
    t.observe(Some((3.0, 5, false)), 0);
    assert_eq!(t, Transport::Paused);
    assert!(t.can_seek());
    assert!(!t.accepts_input());
}
#[test]
fn viewing_speed_keeps_original_rate_and_mixer_limits() {
    assert_eq!(viewing_rate(1.0, 0.5), Some(0.5));
    assert_eq!(viewing_rate(1.2, 1.5), Some(1.2 * 1.5));
    assert_eq!(viewing_rate(0.5, 0.5), None);
    assert_eq!(viewing_rate(2.0, 1.25), None);
    assert_eq!(viewing_rate(1.0, f64::NAN), None);
    assert_eq!(viewing_rate(1.0, 0.0), None);
    assert_eq!(clock_text(-2.0), "-0:02");
    assert_eq!(clock_text(125.3), "2:05");
}
#[test]
fn progress_bounds() {
    assert_eq!(progress(-2.0, 0.0, 10.0), 0.0);
    assert_eq!(progress(5.0, 0.0, 10.0), 0.5);
    assert_eq!(progress(20.0, 0.0, 10.0), 1.0);
    assert_eq!(progress(1.0, 1.0, 1.0), 0.0);
}
#[test]
fn key_validation() {
    let mut o = Options::default();
    assert_eq!(
        o.bindings().unwrap(),
        [Scancode::D, Scancode::F, Scancode::J, Scancode::K]
    );
    o.keys[0] = "F".into();
    assert!(o.bindings().is_err());
    o.keys[0] = "Escape".into();
    assert!(o.bindings().is_err());
    o.keys[0] = "not a key".into();
    assert!(o.bindings().is_err());
    o.normalize();
    assert_eq!(o.keys, Options::default().keys);
}
#[test]
fn old_preferences_default_gameplay() {
    let p: super::super::model::Preferences = toml::from_str(
        "theme = \"fog\"
preview = true",
    )
    .unwrap();
    assert_eq!(p.gameplay, Options::default());
}
#[test]
fn fixed_fps_defaults_preserve_explicit_settings() {
    let mut o: Options = toml::from_str("").unwrap();
    assert_eq!((o.vsync, o.fps_limit), (false, 120));
    let r = Settings::default();
    assert_eq!((r.vsync, r.fps_limit), (false, 120));
    for (vsync, cap) in [(true, 0), (false, 0), (false, 60), (true, 144)] {
        let mut saved: Options =
            toml::from_str(&format!("vsync = {vsync}\nfps_limit = {cap}\n")).unwrap();
        saved.normalize();
        assert_eq!((saved.vsync, saved.fps_limit), (vsync, cap));
    }
    o.vsync = true;
    o.fps_limit = 0;
    o.offset_ms = 12.0;
    o.visual_offset_ms = -7.0;
    o.reset_gameplay();
    assert_eq!((o.vsync, o.fps_limit), (false, 120));
    assert_eq!((o.offset_ms, o.visual_offset_ms), (12.0, -7.0));
}
#[test]
fn narrower_field_default_preserves_explicit_widths() {
    assert_eq!(Options::default().width, 0.30);
    let default: Options = toml::from_str("").unwrap();
    assert_eq!(default.width, 0.30);
    let mut saved: Options = toml::from_str("width = 0.43").unwrap();
    saved.normalize();
    assert_eq!(saved.width, 0.43);
    let mut custom: Options = toml::from_str("width = 0.31").unwrap();
    custom.normalize();
    assert_eq!(custom.width, 0.31);
}
#[test]
fn legacy_sound_preferences() {
    for name in ["click", "digital", "percussive", "off"] {
        let input = format!(
            "hit_sound = \"{name}\"\nvisual_intensity = 0.42\nhit_volume = 0.25\ndynamic_feedback = false"
        );
        let o: Options = toml::from_str(&input).unwrap();
        assert_eq!(
            o.hit_sound,
            if name == "off" {
                Sound::Off
            } else {
                Sound::Percussive
            }
        );
        assert_eq!(o.visual_intensity, 0.42);
        assert_eq!(o.hit_volume, 0.25);
        assert!(!o.dynamic_feedback);
        let saved = toml::to_string(&o).unwrap();
        assert!(!saved.contains("click") && !saved.contains("digital"));
    }
}
#[test]
fn feedback_option_combinations_roundtrip_independently() {
    for (style, _) in Style::CHOICES {
        for reverse in [false, true] {
            for intensity in [0.0, 0.65, 1.0] {
                for dynamic in [false, true] {
                    for hud in [false, true] {
                        let o = Options {
                            style,
                            reverse,
                            visual_intensity: intensity,
                            dynamic_feedback: dynamic,
                            hud_animation: hud,
                            ..Options::default()
                        };
                        let restored: Options =
                            toml::from_str(&toml::to_string(&o).unwrap()).unwrap();
                        assert_eq!(o, restored);
                        assert_eq!(restored.feedback_mode().dynamic(), dynamic);
                        let mut settings = Settings::default();
                        restored.apply(&mut settings);
                        assert_eq!(settings.style, style);
                        assert_eq!(settings.reverse, reverse);
                        assert_eq!(settings.intensity, intensity);
                        assert_eq!(visual_gain(settings.intensity) == 0.0, intensity == 0.0);
                    }
                }
            }
        }
    }
}
#[test]
fn feedback_settings_defaults_and_bounds() {
    let mut o = Options::default();
    assert_eq!(o.feedback_mode(), Mode::H3);
    assert_eq!(o.hit_sound, Sound::Percussive);
    assert_eq!(o.hit_volume, 0.65);
    assert_eq!(o.visual_intensity, 0.65);
    o.dynamic_feedback = false;
    assert_eq!(o.feedback_mode(), Mode::H2);
    o.hit_volume = 5.0;
    o.visual_intensity = -1.0;
    o.normalize();
    assert_eq!(o.hit_volume, 1.0);
    assert_eq!(o.visual_intensity, 0.0);
}
#[test]
fn multimedia_defaults_preserve_saved_values() {
    let defaults = Options::default();
    assert_eq!(defaults.opacity, 0.65);
    assert_eq!(defaults.background_brightness, 0.20);
    assert!(defaults.background_video);
    assert_eq!(Settings::default().opacity, 0.65);
    let missing: Options = toml::from_str("").unwrap();
    assert_eq!(missing.opacity, 0.65);
    assert_eq!(missing.background_brightness, 0.20);
    let mut saved: Options =
        toml::from_str("opacity = 0.55\nbackground_brightness = 0.35\nbackground_video = false")
            .unwrap();
    saved.normalize();
    assert_eq!(saved.opacity, 0.55);
    assert_eq!(saved.background_brightness, 0.35);
    assert!(!saved.background_video);
}
#[test]
fn hud_animation_defaults_and_persistence() {
    assert!(
        toml::from_str::<Options>("dynamic_feedback = false")
            .unwrap()
            .hud_animation
    );
    let mut o: Options = toml::from_str("hud_animation = false").unwrap();
    assert!(!o.hud_animation);
    assert!(
        !toml::from_str::<Options>(&toml::to_string(&o).unwrap())
            .unwrap()
            .hud_animation
    );
    o.reset_gameplay();
    assert!(o.hud_animation);
}
#[test]
fn settings_roundtrip() {
    let o = Options::default();
    let s = toml::to_string(&o).unwrap();
    assert_eq!(toml::from_str::<Options>(&s).unwrap(), o);
}
