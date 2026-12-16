use super::*;
#[test]
fn songs_paths_roundtrip() {
    let old: Preferences = toml::from_str("theme = 'fog'").unwrap();
    assert!(old.songs_dirs.is_none());
    let mut p = old;
    p.songs_dirs = Some(vec![PathBuf::from("/tmp/Songs with spaces")]);
    let restored: Preferences = toml::from_str(&toml::to_string(&p).unwrap()).unwrap();
    assert_eq!(restored.songs_dirs, p.songs_dirs);
}

// Disk roundtrip, failed replacement and malformed configuration coverage now
// lives in persistence/tests.rs and exercises the actual split-file boundary.
