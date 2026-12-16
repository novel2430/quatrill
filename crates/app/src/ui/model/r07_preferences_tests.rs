use super::*;
#[test]fn songs_paths_roundtrip(){
    let old:Preferences=toml::from_str("theme = 'fog'").unwrap();assert!(old.songs_dirs.is_none());
    let mut p=old;p.songs_dirs=Some(vec![PathBuf::from("/tmp/Songs with spaces")]);
    let restored:Preferences=toml::from_str(&toml::to_string(&p).unwrap()).unwrap();assert_eq!(restored.songs_dirs,p.songs_dirs);
}

#[test]
fn preferences_disk_roundtrip_and_failed_replace_preserve_saved_data() {
    let temp = crate::test_support::TempDir::new("preferences-r4");
    let path = temp.path().join("nested/preferences.toml");
    let mut prefs = Preferences::load(&path).unwrap();
    assert_eq!(prefs.theme, "fog");
    assert!(prefs.preview);
    prefs.favorites.insert("fixture-chart".into());
    prefs.songs_dirs = Some(vec![PathBuf::from("/tmp/Songs with spaces")]);
    prefs.set_song_correction("fixture-chart".into(), 12.5);
    prefs.save(&path).unwrap();
    let saved = std::fs::read(&path).unwrap();
    let restored = Preferences::load(&path).unwrap();
    assert_eq!(restored.favorites, prefs.favorites);
    assert_eq!(restored.songs_dirs, prefs.songs_dirs);
    assert_eq!(restored.song_correction("fixture-chart"), 12.5);
    // A directory at the temporary-file location forces an I/O error even as root.
    std::fs::create_dir(path.with_extension("tmp")).unwrap();
    prefs.favorites.clear();
    assert!(prefs.save(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), saved);
}

#[test]
fn malformed_preferences_are_not_silently_replaced() {
    let temp = crate::test_support::TempDir::new("bad-preferences-r4");
    let path = temp.path().join("preferences.toml");
    let invalid = b"theme = [unterminated";
    std::fs::write(&path, invalid).unwrap();
    assert!(Preferences::load(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap().as_slice(), invalid);
}
