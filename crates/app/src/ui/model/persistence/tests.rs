use super::*;
use crate::test_support::TempDir;

fn read_file(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name)).unwrap()
}
fn open_ok(dir: &Path) -> (Store, Preferences) {
    let (store, p, errors) = Store::open(dir);
    assert!(errors.is_empty(), "{errors:?}");
    (store, p)
}

#[test]
fn fresh_defaults_and_canonical_hex() {
    let temp = TempDir::new("config-fresh");
    let (_, p) = open_ok(temp.path());
    assert_eq!(p.theme, "fog");
    assert!(p.preview);
    assert!(p.songs_dirs.is_none());
    assert_eq!(p.gameplay, Options::default());
    assert_eq!(p.navigation, Navigation::default());
    let raw = read_file(temp.path(), CONFIG);
    let tree: toml::Table = toml::from_str(&raw).unwrap();
    assert_eq!(
        tree["notefield"]["lane_colors"].as_array().unwrap()[0].as_str(),
        Some("#70BEEB")
    );
    assert!(
        !tree["library"]
            .as_table()
            .unwrap()
            .contains_key("songs_dirs")
    );
    assert!(!tree.contains_key("favorites"));
    assert!(temp.path().join(STATE).is_file());
    assert!(!temp.path().join(LEGACY).exists());
}

#[test]
fn complete_mapping_roundtrips_every_option_and_state_field() {
    let temp = TempDir::new("config-roundtrip");
    let (mut store, mut p) = open_ok(temp.path());
    let songs = temp.path().join("Songs with spaces");
    p.theme = "user:custom".into();
    p.avatar = Some("Pictures/face.png".into());
    p.songs_dirs = Some(vec![songs.clone()]);
    p.preview = false;
    p.navigation = Navigation {
        vim: false,
        indicator: false,
    };
    p.gameplay = Options {
        style: Style::CircleOrbit,
        coloring: Coloring::Beat,
        hud: Hud::Minimal,
        reverse: true,
        speed: 620.0,
        xmod: true,
        x_multiplier: 3.0,
        width: 0.5,
        opacity: 0.4,
        keys: ["A", "S", "K", "L"].map(str::to_owned),
        visual_intensity: 0.3,
        hit_sound: Sound::Off,
        hit_volume: 0.2,
        dynamic_feedback: false,
        hud_animation: false,
        background_brightness: 0.4,
        background_video: false,
        music_volume: 0.5,
        offset_ms: -15.0,
        visual_offset_ms: 12.5,
        vsync: true,
        fps_limit: 144,
        lane_colors: [[1, 2, 3]; 4],
        beat_colors: [[4, 5, 6]; 5],
    };
    p.pack = "Pack".into();
    p.root = Some(songs);
    p.scope = "favorites".into();
    p.favorites.insert("chart-id".into());
    p.recent = vec!["chart-id".into()];
    p.selected = Some("chart-id".into());
    p.pack_panel_width = Some(210.0);
    p.detail_panel_width = Some(420.0);
    p.set_song_correction("chart-id".into(), 42.5);
    store.save_config(&p).unwrap();
    store.save_state(&p).unwrap();
    let (_, restored) = open_ok(temp.path());
    assert_eq!(restored.gameplay, p.gameplay);
    assert_eq!(config_text(&restored).unwrap(), config_text(&p).unwrap());
    assert_eq!(state_text(&restored).unwrap(), state_text(&p).unwrap());
    assert_eq!(restored.song_correction("chart-id"), 42.5);
}

#[test]
fn migration_preserves_legacy_and_both_halves() {
    let temp = TempDir::new("config-migrate");
    let songs = if cfg!(windows) { r"C:\songs" } else { "/songs" };
    let legacy = format!(
        "# Old user data\ntheme = 'matcha'\npreview = false\npack = 'Pack'\nroot = '{songs}'\nscope = 'favorites'\nfavorites = ['a']\nrecent = ['b']\nselected = 'a'\nsongs_dirs = ['{songs}']\npack_panel_width = 250.0\ndetail_panel_width = 410.0\n[gameplay]\nstyle = 'circle'\nlane_colors = [[1,2,3],[4,5,6],[7,8,9],[10,11,12]]\n[navigation]\nvim = false\n[song_offsets]\na = -22.5\n"
    );
    fs::write(temp.path().join(LEGACY), &legacy).unwrap();
    let old: Preferences = toml::from_str(&legacy).unwrap();
    let (mut store, mut p) = open_ok(temp.path());
    assert_eq!(p.gameplay, old.gameplay);
    assert_eq!(config_text(&p).unwrap(), config_text(&old).unwrap());
    assert_eq!(state_text(&p).unwrap(), state_text(&old).unwrap());
    assert!(read_file(temp.path(), CONFIG).contains("#0A0B0C"));
    p.theme = "forest".into();
    p.favorites.insert("new".into());
    store.save_config(&p).unwrap();
    store.save_state(&p).unwrap();
    let (_, restored) = open_ok(temp.path());
    assert_eq!(restored.theme, "forest");
    assert!(restored.favorites.contains("new"));
    assert_eq!(read_file(temp.path(), LEGACY), legacy);
}

#[test]
fn interrupted_migration_does_not_overwrite_existing_half() {
    let temp = TempDir::new("config-partial");
    fs::write(
        temp.path().join(LEGACY),
        "theme='linen'\nfavorites=['old']\n",
    )
    .unwrap();
    let config = "# User already edited this\n[appearance]\ntheme='forest'\n";
    fs::write(temp.path().join(CONFIG), config).unwrap();
    let (_, p) = open_ok(temp.path());
    assert_eq!(p.theme, "forest");
    assert!(p.favorites.contains("old"));
    assert_eq!(read_file(temp.path(), CONFIG), config);
    // The reverse direction: existing state wins; only absent config migrates.
    fs::remove_file(temp.path().join(CONFIG)).unwrap();
    fs::write(temp.path().join(STATE), "favorites=['new']\n").unwrap();
    let (_, p) = open_ok(temp.path());
    assert_eq!(p.theme, "linen");
    assert!(p.favorites.contains("new"));
    assert!(!p.favorites.contains("old"));
}

#[test]
fn invalid_config_preserved_while_state_remains_writable() {
    for invalid in [
        "[notefield",
        "[notefield]\nlane_colors=['#112233FF','#112233','#112233','#112233']",
        "[library]\nsongs_dirs=['relative']",
        "[display]\nfps_limt=120",
    ] {
        let temp = TempDir::new("config-invalid");
        fs::write(temp.path().join(CONFIG), invalid).unwrap();
        let (mut store, mut p, errors) = Store::open(temp.path());
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains(CONFIG));
        assert_eq!(p.gameplay, Options::default());
        p.theme = "forest".into();
        p.favorites.insert("saved".into());
        assert!(store.save_config(&p).is_err());
        store.save_state(&p).unwrap();
        assert_eq!(read_file(temp.path(), CONFIG), invalid);
        assert!(read_file(temp.path(), STATE).contains("saved"));
    }
}

#[test]
fn invalid_state_preserved_while_config_remains_writable() {
    let temp = TempDir::new("state-invalid");
    fs::write(temp.path().join(STATE), "favorites = [broken").unwrap();
    let (mut store, mut p, errors) = Store::open(temp.path());
    assert_eq!(errors.len(), 1);
    assert!(errors[0].contains(STATE));
    p.theme = "forest".into();
    store.save_config(&p).unwrap();
    p.favorites.insert("new".into());
    assert!(store.save_state(&p).is_err());
    assert_eq!(read_file(temp.path(), STATE), "favorites = [broken");
    assert!(read_file(temp.path(), CONFIG).contains("forest"));
}

#[test]
fn invalid_legacy_never_creates_misleading_migration() {
    let temp = TempDir::new("legacy-invalid");
    fs::write(temp.path().join(LEGACY), "favorites = [broken").unwrap();
    let (mut store, p, errors) = Store::open(temp.path());
    assert_eq!(errors.len(), 2);
    assert!(store.save_config(&p).is_err());
    assert!(store.save_state(&p).is_err());
    assert!(!temp.path().join(CONFIG).exists());
    assert!(!temp.path().join(STATE).exists());
    assert_eq!(read_file(temp.path(), LEGACY), "favorites = [broken");
}

#[test]
fn state_saves_and_unchanged_config_preserve_user_text() {
    let temp = TempDir::new("config-comments");
    let raw = "# managed by dotfiles\n[notefield]\n# mixed case is valid\nlane_colors=['#aBcDeF','#112233','#223344','#000000']\n";
    fs::write(temp.path().join(CONFIG), raw).unwrap();
    let (mut store, mut p) = open_ok(temp.path());
    assert_eq!(p.gameplay.lane_colors[0], [0xab, 0xcd, 0xef]);
    p.favorites.insert("fav".into());
    store.save_state(&p).unwrap();
    store.save_config(&p).unwrap();
    assert_eq!(read_file(temp.path(), CONFIG), raw);
    p.preview = false;
    store.save_config(&p).unwrap();
    assert!(read_file(temp.path(), CONFIG).contains("#ABCDEF"));
}

#[test]
fn external_edit_and_file_removal_are_protected_until_restart() {
    let temp = TempDir::new("config-external");
    let (mut store, mut p) = open_ok(temp.path());
    let new = "[appearance]\ntheme='matcha'\n";
    fs::write(temp.path().join(CONFIG), new).unwrap();
    p.theme = "forest".into();
    assert!(store.save_config(&p).is_err());
    assert_eq!(read_file(temp.path(), CONFIG), new);
    fs::remove_file(temp.path().join(STATE)).unwrap();
    p.favorites.insert("x".into());
    assert!(store.save_state(&p).is_err());
    assert!(!temp.path().join(STATE).exists());
    let (_, p) = open_ok(temp.path());
    assert_eq!(p.theme, "matcha");
}

#[test]
fn empty_and_missing_songs_and_avatar_are_distinct() {
    let temp = TempDir::new("config-empty");
    let (mut store, mut p) = open_ok(temp.path());
    assert!(p.songs_dirs.is_none());
    assert!(p.avatar.is_none());
    p.songs_dirs = Some(vec![]);
    p.avatar = Some(PathBuf::new());
    store.save_config(&p).unwrap();
    let (_, restored) = open_ok(temp.path());
    assert_eq!(restored.songs_dirs, Some(vec![]));
    assert_eq!(restored.avatar, Some(PathBuf::new()));
}

#[test]
fn hex_parser_and_legacy_arrays() {
    assert_eq!(parse_rgb("#aB01fF").unwrap(), [171, 1, 255]);
    for invalid in [
        "123456",
        "#123",
        "#12345678",
        "#12345G",
        " #123456",
        "#１２３",
    ] {
        assert!(parse_rgb(invalid).is_err(), "{invalid}");
    }
    let c: Config =
        toml::from_str("[notefield]\nlane_colors=[[1,2,3],[4,5,6],[7,8,9],[10,11,12]]").unwrap();
    assert_eq!(c.notefield.lane_colors[3], [10, 11, 12]);
    assert!(toml::to_string_pretty(&c).unwrap().contains("#0A0B0C"));
    assert!(toml::from_str::<Config>("[notefield]\nlane_colors=['#FFFFFF']").is_err());
}

#[test]
fn options_normalize_without_rewriting_manual_file() {
    let temp = TempDir::new("config-normalize");
    let raw = "[notefield]\nspeed=9000.0\nopacity=-0.1\n[display]\nfps_limit=5000\n[timing]\noffset_ms=900.0\n";
    fs::write(temp.path().join(CONFIG), raw).unwrap();
    let (mut store, p) = open_ok(temp.path());
    assert_eq!(p.gameplay.speed, 1200.0);
    assert_eq!(p.gameplay.opacity, 0.0);
    assert_eq!(p.gameplay.fps_limit, 1000);
    assert_eq!(p.gameplay.offset_ms, 500.0);
    store.save_config(&p).unwrap();
    assert_eq!(read_file(temp.path(), CONFIG), raw);
}

#[test]
fn atomic_first_write_refuses_existing_destination() {
    let temp = TempDir::new("config-atomic");
    let path = temp.path().join(CONFIG);
    atomic_write(&path, "original", true).unwrap();
    assert!(atomic_write(&path, "replacement", true).is_err());
    assert_eq!(read_file(temp.path(), CONFIG), "original");
    atomic_write(&path, "replacement", false).unwrap();
    assert_eq!(read_file(temp.path(), CONFIG), "replacement");
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn config_symlink_keeps_link_and_dangling_link_is_protected() {
    use std::os::unix::fs::symlink;
    let temp = TempDir::new("config-symlink");
    let target = temp.path().join("dotfile.toml");
    fs::write(&target, "[appearance]\ntheme='fog'\n").unwrap();
    let link = temp.path().join(CONFIG);
    symlink(&target, &link).unwrap();
    let (mut store, mut p) = open_ok(temp.path());
    p.theme = "coast".into();
    store.save_config(&p).unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(fs::read_to_string(&target).unwrap().contains("coast"));
    fs::remove_file(&target).unwrap();
    let (mut store, p, errors) = Store::open(temp.path());
    assert_eq!(errors.len(), 1);
    assert!(store.save_config(&p).is_err());
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(!target.exists());
}

#[test]
fn documented_example_matches_defaults() {
    let c: Config =
        toml::from_str(include_str!("../../../../../../assets/config.example.toml")).unwrap();
    c.validate().unwrap();
    let mut p = Preferences::default();
    c.apply(&mut p);
    assert_eq!(p.gameplay, Options::default());
    assert_eq!(p.theme, "fog");
    assert!(p.preview);
    assert!(p.songs_dirs.is_none());
    assert!(p.avatar.is_none());
    assert_eq!(p.navigation, Navigation::default());
}

#[test]
fn nonregular_file_is_protected_and_other_half_still_works() {
    let temp = TempDir::new("config-directory");
    fs::create_dir(temp.path().join(CONFIG)).unwrap();
    let (mut store, mut p, errors) = Store::open(temp.path());
    assert_eq!(errors.len(), 1);
    p.theme = "forest".into();
    assert!(store.save_config(&p).is_err());
    p.favorites.insert("saved".into());
    store.save_state(&p).unwrap();
    assert!(temp.path().join(CONFIG).is_dir());
    assert!(read_file(temp.path(), STATE).contains("saved"));
}
