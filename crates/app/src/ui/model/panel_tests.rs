use super::*;
#[test]
fn default_panels_are_wider() {
    let p = panel_widths(1200.0, None, None);
    assert!((p.pack - 276.0).abs() < 0.01);
    assert!((p.detail - 420.0).abs() < 0.01);
    assert!(1200.0 - p.pack - p.detail >= p.center_min);
}
#[test]
fn panel_limits_keep_room_for_songs() {
    for w in [0.0, 320.0, 640.0, 800.0, 1200.0, 1920.0, 3840.0] {
        for saved in [None, Some(10000.0), Some(-10.0), Some(f32::NAN)] {
            let p = panel_widths(w, saved, saved);
            assert!(p.pack >= p.pack_min && p.pack <= p.pack_max);
            assert!(p.detail >= p.detail_min);
            assert!(w - p.pack_max - p.detail + 0.01 >= p.center_min);
        }
    }
}
#[test]
fn old_preferences_and_saved_widths() {
    let mut p: Preferences = toml::from_str("theme = \"fog\"\n").unwrap();
    assert!(p.pack_panel_width.is_none() && p.detail_panel_width.is_none());
    p.pack_panel_width = Some(300.0);
    p.detail_panel_width = Some(450.0);
    let restored: Preferences = toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
    assert_eq!(restored.pack_panel_width, p.pack_panel_width);
    assert_eq!(restored.detail_panel_width, p.detail_panel_width);
}
