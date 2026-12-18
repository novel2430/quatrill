//! Test-only fixtures shared by App modules; no production dependencies.
use quatrill_core::chart::{Note, NoteKind};
#[path = "../../../tests/support/temp_dir.rs"]
mod temp_dir;
pub(crate) use temp_dir::TempDir;

/// The simple row-zero fixture used by Attempt and Replay tests.
pub(crate) fn note(t: i64, lane: u8, kind: NoteKind, end: Option<i64>) -> Note {
    Note {
        row: 0,
        lane,
        kind,
        hit_us: t,
        tail_row: end.map(|_| 48),
        end_us: end,
        judgable: true,
        keysound_index: None,
    }
}

#[test]
fn temp_dirs_are_distinct_and_cleaned_up() {
    let first = TempDir::new("fixture");
    let second = TempDir::new("fixture");
    let path = first.path().to_owned();
    assert_ne!(path.as_path(), second.path());
    std::fs::write(path.join("data"), b"fixture").unwrap();
    drop(first);
    assert!(!path.exists());
    assert!(second.path().is_dir());
}
