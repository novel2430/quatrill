use quatrill_content::library::{Library, ScanEvent, refresh_background};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
    time::Duration,
};
#[path = "../../../tests/support/temp_dir.rs"]
mod temp_dir;
use temp_dir::TempDir;
fn sm(title: &str, bpm: u32) -> String {
    format!(
        "#TITLE:{title};#ARTIST:Artist;#BANNER:banner.png;#BACKGROUND:bg.jpg;#MUSIC:song.ogg;#SAMPLESTART:3.5;#SAMPLELENGTH:12;#BPMS:0={bpm};#OFFSET:0;#NOTES:dance-single:Mapper:Hard:5:0,0,0,0,0:\n1000\n0100\n0010\n0001\n;\n"
    )
}
fn make(root: &Path, pack: &str, song: &str, text: &str) -> PathBuf {
    let dir = root.join(pack).join(song);
    fs::create_dir_all(&dir).unwrap();
    let f = dir.join("chart.sm");
    fs::write(&f, text).unwrap();
    f
}
#[test]
fn incremental_move_edit_delete_and_offline() {
    let t = TempDir::new("library");
    let a = t.path().join("SongsA");
    let b = t.path().join("SongsB");
    let db = t.path().join("cache/library.db");
    let original = sm("Original", 120);
    let f = make(&a, "Pack A", "Song A", &original);
    let g = make(&b, "Pack B", "Song B", &original);
    let roots = vec![a.clone(), b.clone()];
    let mut lib = Library::open(&db, &roots).unwrap();
    let r = lib.refresh(&roots, |_| {}).unwrap();
    assert_eq!(r.files_parsed, 2);
    assert_eq!(r.msd_calculated, 1);
    assert_eq!(r.msd_hits, 1);
    let list = lib.charts().unwrap();
    assert_eq!(list.len(), 2);
    let id = list[0].chart_id.clone();
    assert_eq!(list[1].chart_id, id);
    assert_eq!(list[0].credit, "Mapper");
    assert_eq!(list[0].preview_start, Some(3.5));
    assert_eq!(list[0].bpm_min, Some(120.0));
    assert!(list[0].msd.is_some());
    assert_eq!(
        list[0].music.as_deref(),
        Some(f.parent().unwrap().join("song.ogg").as_path())
    );
    assert_eq!(fs::read_to_string(&f).unwrap(), original);
    assert_eq!(fs::read_to_string(&g).unwrap(), original);
    drop(lib);
    let mut lib = Library::open(&db, &roots).unwrap();
    let r = lib.refresh(&roots, |_| {}).unwrap();
    assert_eq!(r.files_reused, 2);
    assert_eq!(r.charts_compiled, 0);
    assert_eq!(r.msd_calculated, 0);
    fs::rename(a.join("Pack A"), a.join("Moved Pack")).unwrap();
    let f = a.join("Moved Pack/Song A/chart.sm");
    let r = lib.refresh(&roots, |_| {}).unwrap();
    assert_eq!(r.files_removed, 1);
    assert_eq!(r.files_parsed, 1);
    assert_eq!(r.msd_hits, 1);
    assert!(lib.charts().unwrap().iter().all(|c| c.chart_id == id));
    fs::write(&f, sm("Renamed!", 120)).unwrap();
    let r = lib.refresh(&roots, |_| {}).unwrap();
    assert_eq!(r.msd_hits, 1);
    assert!(lib.charts().unwrap().iter().all(|c| c.chart_id == id));
    fs::write(&f, sm("Renamed!", 180)).unwrap();
    let r = lib.refresh(&roots, |_| {}).unwrap();
    assert_eq!(r.msd_calculated, 1);
    assert_ne!(
        lib.charts()
            .unwrap()
            .into_iter()
            .find(|c| c.root == a)
            .unwrap()
            .chart_id,
        id
    );
    fs::rename(&b, t.path().join("Offline")).unwrap();
    let r = lib.refresh(&roots, |_| {}).unwrap();
    assert_eq!(r.roots_failed, 1);
    assert_eq!(lib.charts().unwrap().len(), 2);
    assert!(
        !lib.charts()
            .unwrap()
            .into_iter()
            .find(|c| c.root == b)
            .unwrap()
            .root_available
    );
    fs::rename(t.path().join("Offline"), &b).unwrap();
    fs::remove_file(&g).unwrap();
    let r = lib.refresh(&roots, |_| {}).unwrap();
    assert_eq!(r.files_removed, 1);
    assert_eq!(lib.charts().unwrap().len(), 1);
    assert!(lib.diagnostics().unwrap().is_empty());
    lib.refresh(&[b], |_| {}).unwrap();
    assert!(lib.charts().unwrap().is_empty());
    assert_eq!(lib.roots().unwrap().len(), 1);
}
#[test]
fn malformed_and_unsupported_are_isolated() {
    let t = TempDir::new("library");
    let root = t.path().join("Songs");
    let db = t.path().join("library.db");
    make(&root, "P", "Good", &sm("Good", 120));
    make(
        &root,
        "P",
        "Bad",
        "#TITLE:bad;#NOTES:dance-single::Hard:1:0,0,0,0,0:\n0000\n0000\n0000\n0000\n;",
    );
    make(
        &root,
        "P",
        "Other",
        "#TITLE:other;#NOTES:dance-double::Hard:1:0,0,0,0,0:\n10000000\n00000000\n00000000\n00000000\n;",
    );
    let mut lib = Library::open(&db, std::slice::from_ref(&root)).unwrap();
    let r = lib.refresh(std::slice::from_ref(&root), |_| {}).unwrap();
    assert_eq!(r.files_parsed, 3);
    assert_eq!(lib.charts().unwrap().len(), 1);
    assert_eq!(lib.diagnostics().unwrap().len(), 2);
    let r = lib.refresh(&[root], |_| {}).unwrap();
    assert_eq!(r.files_reused, 3);
    assert_eq!(r.diagnostics_new, 0);
    assert_eq!(lib.diagnostics().unwrap().len(), 2);
}
#[test]
fn ssc_and_worker() {
    let t = TempDir::new("library");
    let root = t.path().join("Songs");
    let dir = root.join("Pack/Song");
    fs::create_dir_all(&dir).unwrap();
    let db = t.path().join("library.db");
    fs::write(dir.join("chart.ssc"),"#VERSION:0.83;#TITLE:Split;#ARTIST:Artist;#MUSIC:global.ogg;#BPMS:0=60;#NOTEDATA:;#STEPSTYPE:dance-single;#CREDIT:Author;#DIFFICULTY:Hard;#METER:5;#MUSIC:local.ogg;#BPMS:0=120;#NOTES:\n1000\n0100\n0010\n0001\n;").unwrap();
    let rx = refresh_background(db.clone(), vec![root.clone()]).unwrap();
    loop {
        if let ScanEvent::Finished(r) = rx.recv_timeout(Duration::from_secs(60)).unwrap() {
            assert_eq!(r.unwrap().charts_compiled, 1);
            break;
        }
    }
    let lib = Library::open(&db, &[root]).unwrap();
    let list = lib.charts().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].credit, "Author");
    assert_eq!(list[0].bpm_max, Some(120.0));
    assert_eq!(list[0].music, Some(dir.join("local.ogg")));
}
#[test]
fn database_inside_root_rejected_before_creation() {
    let t = TempDir::new("library");
    let root = t.path().join("Songs");
    fs::create_dir(&root).unwrap();
    let db = root.join("nested/library.db");
    assert!(Library::open(&db, std::slice::from_ref(&root)).is_err());
    assert!(!root.join("nested").exists());
}
#[test]
fn legacy_music_resolution_uses_same_file_for_catalog_and_gameplay() {
    let t = TempDir::new("library");
    let root = t.path().join("Songs");
    let db = t.path().join("library.db");
    let f = make(
        &root,
        "P",
        "Black ｢ﾓ White",
        &sm("Legacy", 120).replace("song.ogg", "Black \u{201c} White.mp3"),
    );
    let dir = f.parent().unwrap();
    let actual = dir.join("Black ｢ﾓ White.mp3");
    fs::write(&actual, b"fixture").unwrap();
    let mut lib = Library::open(&db, std::slice::from_ref(&root)).unwrap();
    lib.refresh(std::slice::from_ref(&root), |_| {}).unwrap();
    let c = lib.charts().unwrap().remove(0);
    assert_eq!(c.music, Some(actual.clone()));
    assert_eq!(c.load().unwrap().music, Some(actual.clone()));
    fs::write(dir.join("second.ogg"), b"fixture").unwrap();
    assert!(!lib.charts().unwrap()[0].music.as_ref().unwrap().is_file());
    fs::remove_file(dir.join("second.ogg")).unwrap();
    assert_eq!(lib.refresh(&[root], |_| {}).unwrap().files_reused, 1);
    assert_eq!(lib.charts().unwrap()[0].music, Some(actual));
}

#[test]
fn cancelled_refresh_rolls_back_root_replacement() {
    use std::sync::atomic::AtomicBool;
    let t = TempDir::new("library");
    let a = t.path().join("SongsA");
    let b = t.path().join("SongsB");
    let db = t.path().join("cache/library.db");
    make(&a, "Pack", "Song", &sm("Old", 120));
    make(&b, "Pack", "Song", &sm("New", 150));
    let mut lib = Library::open(&db, &[a.clone(), b.clone()]).unwrap();
    lib.refresh(std::slice::from_ref(&a), |_| {}).unwrap();
    let stop = AtomicBool::new(false);
    let result = lib.refresh_cancellable(
        &[b],
        |event| {
            if matches!(event, ScanEvent::File { .. }) {
                stop.store(true, Ordering::Relaxed);
            }
        },
        &stop,
    );
    assert!(result.unwrap_err().contains("cancelled"));
    assert_eq!(lib.roots().unwrap(), vec![a]);
    let charts = lib.charts().unwrap();
    assert_eq!(charts.len(), 1);
    assert_eq!(charts[0].title, "Old");
}
