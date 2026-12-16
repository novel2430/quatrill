use super::*;
#[test]
fn r07_defaults_and_roundtrip() {
    let old: Options = toml::from_str("width = 0.30\nopacity = 0.65").unwrap();
    assert_eq!(old.music_volume, 0.75);
    assert_eq!(old.offset_ms, 0.0);
    assert_eq!(old.visual_offset_ms, 0.0);
    assert!(!old.vsync);
    assert_eq!(old.fps_limit, 120);
    let mut o = old;
    o.music_volume = 0.4;
    o.offset_ms = -17.0;
    o.visual_offset_ms = 12.3;
    o.vsync = false;
    o.fps_limit = 240;
    assert_eq!(
        toml::from_str::<Options>(&toml::to_string(&o).unwrap()).unwrap(),
        o
    );
    o.offset_ms = f64::NAN;
    o.music_volume = 2.0;
    o.fps_limit = 2000;
    o.normalize();
    assert_eq!(o.offset_ms, 0.0);
    assert_eq!(o.music_volume, 1.0);
    assert_eq!(o.fps_limit, 1000);
}
