//! Read-only Etterna pack scanner, persistent cache and UI-facing query API.
//! The refresh worker owns its SQLite connection and native MinaCalc instance.
use crate::{
    LoadedChart, Simfile,
    difficulty::{self, Calculator, MsdTable},
    is_4k, tag,
};
use quatrill_core::chart::NoteKind;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvError, RecvTimeoutError, TryRecvError},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const SCHEMA: i64 = 1;
// Invalidate file-level entries after parser/adapter changes, independently of schema.
const PARSER_REVISION: &str = "rssp-0.4.292/quatrill-compile-1/library-1";
pub type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn path_text(p: &Path) -> Result<&str> {
    p.to_str()
        .ok_or_else(|| format!("non-UTF-8 path: {}", p.display()))
}
fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn finish(h: Sha256) -> String {
    format!("{:x}", h.finalize())
}
fn revision() -> String {
    format!(
        "{PARSER_REVISION}/calc-{}/rows-{}",
        difficulty::CALC_VERSION,
        difficulty::SERIALIZATION_VERSION
    )
}

pub fn default_db_path() -> Result<PathBuf> {
    if let Some(base) = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Ok(base.join("quatrill/library.db"));
    }
    #[cfg(windows)]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join("AppData").join("Local"))
            })
            .ok_or("LOCALAPPDATA, USERPROFILE, or absolute XDG_CACHE_HOME required")?;
        return Ok(base.join("quatrill").join("cache").join("library.db"));
    }
    #[cfg(not(windows))]
    {
        let base = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join(".cache"))
            .ok_or("HOME or absolute XDG_CACHE_HOME required")?;
        Ok(base.join("quatrill/library.db"))
    }
}

// Resolve existing ancestors before creating any directory; lexical normalization for
// not-yet-existing descendants. A root may be offline and must still be remembered.
fn absolute(p: &Path) -> Result<PathBuf> {
    let p = if p.is_absolute() {
        p.to_owned()
    } else {
        std::env::current_dir().map_err(err)?.join(p)
    };
    if let Ok(resolved) = fs::canonicalize(&p) {
        return Ok(resolved);
    }
    let mut normalized = PathBuf::new();
    for c in p.components() {
        use std::path::Component::*;
        match c {
            CurDir => {}
            ParentDir => return Err("use a normalized path for a missing root or cache".into()),
            _ => normalized.push(c.as_os_str()),
        }
    }
    let mut ancestor = normalized.as_path();
    let mut suffix = Vec::new();
    loop {
        match fs::canonicalize(ancestor) {
            Ok(mut a) => {
                for x in suffix.iter().rev() {
                    a.push(x);
                }
                return Ok(a);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                suffix.push(ancestor.file_name().ok_or_else(|| err(e))?.to_owned());
                ancestor = ancestor.parent().ok_or("invalid path")?;
            }
            Err(e) => return Err(format!("{}: {e}", ancestor.display())),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ScanReport {
    pub roots_ok: u64,
    pub roots_failed: u64,
    pub files_seen: u64,
    pub files_reused: u64,
    pub files_parsed: u64,
    pub files_removed: u64,
    pub charts_compiled: u64,
    pub msd_hits: u64,
    pub msd_calculated: u64,
    pub diagnostics_new: u64,
}
#[derive(Debug, Clone)]
pub enum ScanEvent {
    RootStarted(PathBuf),
    File {
        path: PathBuf,
        done: usize,
        total: usize,
    },
    RootFailed {
        path: PathBuf,
        message: String,
    },
    Finished(Result<ScanReport>),
}
#[derive(Debug, Clone)]
pub struct ChartEntry {
    pub root: PathBuf,
    pub pack: String,
    pub song: String,
    pub simfile: PathBuf,
    pub chart_index: usize,
    pub chart_id: String,
    pub title: String,
    pub subtitle: String,
    pub artist: String,
    pub description: String,
    pub credit: String,
    pub difficulty: String,
    pub meter: String,
    pub music: Option<PathBuf>,
    pub banner: Option<PathBuf>,
    pub background: Option<PathBuf>,
    pub preview_start: Option<f64>,
    pub preview_length: Option<f64>,
    pub bpm_min: Option<f64>,
    pub bpm_max: Option<f64>,
    pub note_count: i64,
    pub duration_us: i64,
    pub msd: Option<MsdTable>,
    pub root_available: bool,
}
#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub root: PathBuf,
    pub simfile: Option<PathBuf>,
    pub chart_index: Option<i64>,
    pub stage: String,
    pub message: String,
}

impl ChartEntry {
    /// Load on selection, not while rendering. Detect a stale locator after a file edit.
    pub fn load(&self) -> Result<LoadedChart> {
        if !self.root_available {
            return Err("Songs root is unavailable; refresh the library".into());
        }
        let loaded = Simfile::open(&self.simfile)?.compile(self.chart_index)?;
        if chart_id(&loaded) != self.chart_id {
            return Err("chart changed; refresh the library".into());
        }
        Ok(loaded)
    }
}

pub struct Library {
    conn: Connection,
    path: PathBuf,
}
impl Library {
    /// `roots` must include all protected song directories for this open. Never place
    /// a database or WAL inside a Songs root. Use the XDG cache path by default.
    pub fn open(path: &Path, roots: &[PathBuf]) -> Result<Self> {
        let path = absolute(path)?;
        for r in roots {
            if path.starts_with(absolute(r)?) {
                return Err("library database must be outside Songs roots".into());
            }
        }
        fs::create_dir_all(path.parent().ok_or("database has no parent")?).map_err(err)?;
        let conn = Connection::open(&path).map_err(err)?;
        conn.busy_timeout(Duration::from_secs(5)).map_err(err)?;
        conn.execute_batch(
            "PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;",
        )
        .map_err(err)?;
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(err)?;
        if version == 0 {
            // Recheck under the writer lock: two first-time opens must not race.
            conn.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
            let version: i64 = conn
                .query_row("PRAGMA user_version", [], |r| r.get(0))
                .map_err(err)?;
            if version == 0 {
                conn.execute_batch(&format!(
                    "{} PRAGMA user_version={SCHEMA};",
                    include_str!("schema.sql")
                ))
                .map_err(err)?;
            } else if version != SCHEMA {
                return Err(format!("unsupported library schema {version}"));
            }
            conn.execute_batch("COMMIT").map_err(err)?;
        } else if version != SCHEMA {
            return Err(format!(
                "unsupported library schema {version}; expected {SCHEMA} (use a new cache file)"
            ));
        }
        Ok(Self { conn, path })
    }
    /// Existing cache only; does not create or migrate a database. Suitable for UI reads.
    pub fn open_reader(path: &Path) -> Result<Self> {
        let path = absolute(path)?;
        let conn = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(err)?;
        conn.busy_timeout(Duration::from_millis(250)).map_err(err)?;
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(err)?;
        if version != SCHEMA {
            return Err(format!("unsupported library schema {version}"));
        }
        Ok(Self { conn, path })
    }
    pub fn roots(&self) -> Result<Vec<PathBuf>> {
        let mut q = self
            .conn
            .prepare("SELECT path FROM roots ORDER BY path")
            .map_err(err)?;
        let rows = q
            .query_map([], |r| Ok(PathBuf::from(r.get::<_, String>(0)?)))
            .map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
    }
    /// Configured roots are authoritative. A failed root keeps its last good snapshot;
    /// deliberately unconfigured roots are removed. Readers see only committed snapshots.
    pub fn refresh(
        &mut self,
        roots: &[PathBuf],
        progress: impl FnMut(ScanEvent),
    ) -> Result<ScanReport> {
        self.refresh_cancellable(roots, progress, &AtomicBool::new(false))
    }
    /// Cancel the entire uncommitted scan, not just the current root savepoint.
    pub fn refresh_cancellable(
        &mut self,
        roots: &[PathBuf],
        mut progress: impl FnMut(ScanEvent),
        stop: &AtomicBool,
    ) -> Result<ScanReport> {
        check_scan(stop)?;
        let mut configured = BTreeSet::new();
        for root in roots {
            let root = absolute(root)?;
            if self.path.starts_with(&root) {
                return Err("library database must be outside Songs roots".into());
            }
            path_text(&root)?;
            configured.insert(root);
        }
        if configured.is_empty() {
            return Err("at least one Songs root is required".into());
        }
        // Reject overlapping roots to avoid duplicate scans and ambiguous configuration.
        for a in &configured {
            for b in &configured {
                if a != b && a.starts_with(b) {
                    return Err("overlapping Songs roots".into());
                }
            }
        }
        let calc = Calculator::new()?;
        let mut report = ScanReport::default();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let old = {
            let mut q = tx.prepare("SELECT path FROM roots").map_err(err)?;
            let rows = q.query_map([], |r| r.get::<_, String>(0)).map_err(err)?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?
        };
        for r in old {
            if !configured.contains(Path::new(&r)) {
                report.files_removed += tx
                    .execute("DELETE FROM files WHERE root=?1", [&r])
                    .map_err(err)? as u64;
                tx.execute("DELETE FROM roots WHERE path=?1", [&r])
                    .map_err(err)?;
            }
        }
        for root in configured {
            check_scan(stop)?;
            let r = path_text(&root)?;
            tx.execute("INSERT OR IGNORE INTO roots(path) VALUES(?1)", [r])
                .map_err(err)?;
            progress(ScanEvent::RootStarted(root.clone()));
            check_scan(stop)?;
            // Savepoint rolls back an incomplete root scan, but other roots can succeed.
            tx.execute_batch("SAVEPOINT root_scan").map_err(err)?;
            let mut local = ScanReport::default();
            let scanned = scan_root(&tx, &root, &calc, &mut local, &mut progress, stop);
            check_scan(stop)?; // cancellation must roll back the outer transaction
            match scanned {
                Ok(()) => {
                    tx.execute("UPDATE roots SET error=NULL WHERE path=?1", [r])
                        .map_err(err)?;
                    tx.execute_batch("RELEASE root_scan").map_err(err)?;
                    report.roots_ok += 1;
                    report.files_seen += local.files_seen;
                    report.files_reused += local.files_reused;
                    report.files_parsed += local.files_parsed;
                    report.files_removed += local.files_removed;
                    report.charts_compiled += local.charts_compiled;
                    report.msd_hits += local.msd_hits;
                    report.msd_calculated += local.msd_calculated;
                    report.diagnostics_new += local.diagnostics_new;
                }
                Err(message) => {
                    tx.execute_batch("ROLLBACK TO root_scan; RELEASE root_scan;")
                        .map_err(err)?;
                    tx.execute(
                        "UPDATE roots SET error=?2 WHERE path=?1",
                        params![r, message],
                    )
                    .map_err(err)?;
                    report.roots_failed += 1;
                    progress(ScanEvent::RootFailed {
                        path: root,
                        message,
                    });
                }
            }
        }
        check_scan(stop)?;
        tx.commit().map_err(err)?;
        Ok(report)
    }
    /// Read the UI catalog; duplicate chart IDs have independent source locators.
    pub fn charts(&self) -> Result<Vec<ChartEntry>> {
        let mut q=self.conn.prepare("SELECT f.root,f.pack,f.song,f.path,c.chart_index,c.chart_id,f.title,f.subtitle,f.artist,c.description,c.credit,c.difficulty,c.meter,c.music,f.banner,f.background,f.preview_start,f.preview_length,c.bpm_min,c.bpm_max,c.note_count,c.duration_us,m.ratings,r.error IS NULL FROM charts c JOIN files f ON f.id=c.file_id JOIN roots r ON r.path=f.root LEFT JOIN msd_cache m ON m.key=c.msd_key ORDER BY f.pack,f.title,f.path,c.chart_index").map_err(err)?;
        let rows = q
            .query_map([], |r| {
                let root = PathBuf::from(r.get::<_, String>(0)?);
                let simfile = root.join(r.get::<_, String>(3)?);
                let asset = |i| -> rusqlite::Result<Option<PathBuf>> {
                    Ok(r.get::<_, Option<String>>(i)?
                        .map(|p| simfile.parent().unwrap_or(&root).join(p)))
                };
                let blob: Option<Vec<u8>> = r.get(22)?;
                let msd = blob.as_deref().map(decode_msd).transpose().map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(
                        22,
                        rusqlite::types::Type::Blob,
                        Box::new(std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
                    )
                })?;
                Ok(ChartEntry {
                    root: root.clone(),
                    pack: r.get(1)?,
                    song: r.get(2)?,
                    simfile: simfile.clone(),
                    chart_index: r.get(4)?,
                    chart_id: r.get(5)?,
                    title: r.get(6)?,
                    subtitle: r.get(7)?,
                    artist: r.get(8)?,
                    description: r.get(9)?,
                    credit: r.get(10)?,
                    difficulty: r.get(11)?,
                    meter: r.get(12)?,
                    music: crate::assets::resolve_music(&simfile, asset(13)?),
                    banner: asset(14)?,
                    background: asset(15)?,
                    preview_start: r.get(16)?,
                    preview_length: r.get(17)?,
                    bpm_min: r.get(18)?,
                    bpm_max: r.get(19)?,
                    note_count: r.get(20)?,
                    duration_us: r.get(21)?,
                    msd,
                    root_available: r.get(23)?,
                })
            })
            .map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
    }
    pub fn diagnostics(&self) -> Result<Vec<Diagnostic>> {
        let mut q=self.conn.prepare("SELECT path,NULL,NULL,'root',error FROM roots WHERE error IS NOT NULL UNION ALL SELECT f.root,f.path,d.chart_index,d.stage,d.message FROM diagnostics d JOIN files f ON f.id=d.file_id ORDER BY 1,2,3").map_err(err)?;
        let rows = q
            .query_map([], |r| {
                let root = PathBuf::from(r.get::<_, String>(0)?);
                let file: Option<String> = r.get(1)?;
                Ok(Diagnostic {
                    simfile: file.map(|f| root.join(f)),
                    root,
                    chart_index: r.get(2)?,
                    stage: r.get(3)?,
                    message: r.get(4)?,
                })
            })
            .map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)
    }
}

/// An application-owned scan. Dropping requests cancellation; an explicit
/// shutdown joins after cancellation, outside interactive/real-time paths.
pub struct RefreshJob {
    receiver: Receiver<ScanEvent>,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}
impl RefreshJob {
    pub fn try_recv(&self) -> std::result::Result<ScanEvent, TryRecvError> {
        self.receiver.try_recv()
    }
    pub fn recv(&self) -> std::result::Result<ScanEvent, RecvError> {
        self.receiver.recv()
    }
    pub fn recv_timeout(&self, d: Duration) -> std::result::Result<ScanEvent, RecvTimeoutError> {
        self.receiver.recv_timeout(d)
    }
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
    pub fn shutdown(mut self) {
        self.cancel();
        if let Some(handle) = self.handle.take() {
            if handle.join().is_err() {
                eprintln!("Library refresh worker panicked");
            }
        }
    }
}
impl Drop for RefreshJob {
    fn drop(&mut self) {
        self.cancel();
    }
}
fn check_scan(stop: &AtomicBool) -> Result<()> {
    if stop.load(Ordering::Relaxed) {
        Err("library refresh cancelled".into())
    } else {
        Ok(())
    }
}

/// The connection and Calc are created inside the worker. Only one refresh per
/// database should be launched at a time. Finished is sent after commit/rollback.
pub fn refresh_background(db: PathBuf, roots: Vec<PathBuf>) -> Result<RefreshJob> {
    let (sender, receiver) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let handle = thread::Builder::new()
        .name("quatrill-library".into())
        .spawn(move || {
            let result = check_scan(&flag)
                .and_then(|_| Library::open(&db, &roots))
                .and_then(|mut lib| {
                    lib.refresh_cancellable(
                        &roots,
                        |e| {
                            let _ = sender.send(e);
                        },
                        &flag,
                    )
                });
            let _ = sender.send(ScanEvent::Finished(result));
        })
        .map_err(err)?;
    Ok(RefreshJob {
        receiver,
        stop,
        handle: Some(handle),
    })
}

fn entries(p: &Path) -> Result<Vec<fs::DirEntry>> {
    let mut out = fs::read_dir(p)
        .map_err(|e| format!("{}: {e}", p.display()))?
        .collect::<std::io::Result<Vec<_>>>()
        .map_err(err)?;
    out.sort_by_key(|e| e.file_name());
    Ok(out)
}
fn scan_root(
    tx: &Transaction<'_>,
    root: &Path,
    calc: &Calculator,
    report: &mut ScanReport,
    progress: &mut impl FnMut(ScanEvent),
    stop: &AtomicBool,
) -> Result<()> {
    let mut files = Vec::new();
    check_scan(stop)?;
    for pack in entries(root)? {
        check_scan(stop)?;
        if !pack.file_type().map_err(err)?.is_dir() {
            continue;
        }
        for song in entries(&pack.path())? {
            check_scan(stop)?;
            if !song.file_type().map_err(err)?.is_dir() {
                continue;
            }
            for file in entries(&song.path())? {
                let p = file.path();
                if file.file_type().map_err(err)?.is_file()
                    && p.extension().and_then(|x| x.to_str()).is_some_and(|e| {
                        e.eq_ignore_ascii_case("sm") || e.eq_ignore_ascii_case("ssc")
                    })
                {
                    files.push(p);
                }
            }
        }
    }
    let root_s = path_text(root)?;
    let mut seen = BTreeSet::new();
    let rev = revision();
    let total = files.len();
    for (i, path) in files.into_iter().enumerate() {
        check_scan(stop)?;
        let rel = path.strip_prefix(root).map_err(err)?;
        let rel_s = path_text(rel)?;
        seen.insert(rel_s.to_owned());
        report.files_seen += 1;
        // Content digest rather than mtime avoids missing equal-size edits or restored timestamps.
        let data = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let fingerprint = digest(&data);
        let old: Option<(i64, String, String)> = tx
            .query_row(
                "SELECT id,fingerprint,revision FROM files WHERE root=?1 AND path=?2",
                params![root_s, rel_s],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(err)?;
        if old
            .as_ref()
            .is_some_and(|(_, f, v)| f == &fingerprint && v == &rev)
        {
            report.files_reused += 1;
        } else {
            if let Some((id, _, _)) = old {
                tx.execute("DELETE FROM files WHERE id=?1", [id])
                    .map_err(err)?;
            }
            let mut parts = rel.iter();
            let pack = parts
                .next()
                .and_then(|x| x.to_str())
                .ok_or("invalid pack")?;
            let song = parts
                .next()
                .and_then(|x| x.to_str())
                .ok_or("invalid song")?;
            tx.execute("INSERT INTO files(root,path,pack,song,fingerprint,revision) VALUES(?1,?2,?3,?4,?5,?6)",params![root_s,rel_s,pack,song,fingerprint,rev]).map_err(err)?;
            let id = tx.last_insert_rowid();
            let sim = Simfile {
                path: path.clone(),
                data,
                ext: path
                    .extension()
                    .unwrap()
                    .to_string_lossy()
                    .to_ascii_lowercase(),
            };
            index_file(tx, id, &sim, calc, report, stop)?;
            report.files_parsed += 1;
        }
        if i == 0 || (i + 1) % 32 == 0 || i + 1 == total {
            progress(ScanEvent::File {
                path,
                done: i + 1,
                total,
            });
        }
    }
    let old = {
        let mut q = tx
            .prepare("SELECT path FROM files WHERE root=?1")
            .map_err(err)?;
        let rows = q
            .query_map([root_s], |r| r.get::<_, String>(0))
            .map_err(err)?;
        rows.collect::<rusqlite::Result<Vec<_>>>().map_err(err)?
    };
    for p in old {
        if !seen.contains(&p) {
            report.files_removed += tx
                .execute(
                    "DELETE FROM files WHERE root=?1 AND path=?2",
                    params![root_s, p],
                )
                .map_err(err)? as u64;
        }
    }
    Ok(())
}
fn diag(
    tx: &Transaction<'_>,
    id: i64,
    index: Option<usize>,
    stage: &str,
    message: &str,
    report: &mut ScanReport,
) -> Result<()> {
    tx.execute(
        "INSERT INTO diagnostics VALUES(?1,?2,?3,?4)",
        params![id, index, stage, message],
    )
    .map_err(err)?;
    report.diagnostics_new += 1;
    Ok(())
}
fn optional(s: String) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s.replace('\\', "/"))
    }
}
fn seconds(s: String) -> Option<f64> {
    s.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0)
}
fn index_file(
    tx: &Transaction<'_>,
    id: i64,
    sim: &Simfile,
    calc: &Calculator,
    report: &mut ScanReport,
    stop: &AtomicBool,
) -> Result<()> {
    let p = match sim.parsed() {
        Ok(p) => p,
        Err(e) => return diag(tx, id, None, "parse", &e, report),
    };
    tx.execute("UPDATE files SET title=?2,subtitle=?3,artist=?4,banner=?5,background=?6,preview_start=?7,preview_length=?8 WHERE id=?1",params![id,tag(p.title),tag(p.subtitle),tag(p.artist),optional(tag(p.banner)),optional(tag(p.background)),seconds(tag(p.sample_start)),seconds(tag(p.sample_length))]).map_err(err)?;
    let mut count = 0;
    for (i, e) in p.notes_list.iter().filter(|e| is_4k(e)).enumerate() {
        check_scan(stop)?;
        count += 1;
        let c = match sim.compile_parsed(&p, i) {
            Ok(c) => c,
            Err(e) => {
                diag(tx, id, Some(i), "compile", &e, report)?;
                continue;
            }
        };
        report.charts_compiled += 1;
        let key = match difficulty::serialize_chart(&c) {
            Ok(rows) => {
                let mut h = Sha256::new();
                h.update(format!(
                    "msd/{}/{}\0",
                    difficulty::CALC_VERSION,
                    difficulty::SERIALIZATION_VERSION
                ));
                for r in &rows {
                    h.update(r.row.to_le_bytes());
                    h.update(r.mask.to_le_bytes());
                    h.update(r.seconds.to_bits().to_le_bytes());
                }
                let key = finish(h);
                let cached: Option<Vec<u8>> = tx
                    .query_row("SELECT ratings FROM msd_cache WHERE key=?1", [&key], |r| {
                        r.get(0)
                    })
                    .optional()
                    .map_err(err)?;
                if cached.as_deref().is_some_and(|b| decode_msd(b).is_ok()) {
                    report.msd_hits += 1;
                    Some(key)
                } else {
                    match calc.calculate_rows(&rows) {
                        Ok(table) => {
                            tx.execute("INSERT INTO msd_cache(key,ratings) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET ratings=excluded.ratings",params![key,encode_msd(&table)]).map_err(err)?;
                            report.msd_calculated += 1;
                            Some(key)
                        }
                        Err(e) => {
                            diag(tx, id, Some(i), "msd", &e, report)?;
                            None
                        }
                    }
                }
            }
            Err(e) => {
                diag(tx, id, Some(i), "msd", &e, report)?;
                None
            }
        };
        let bpms = rssp_core::timing::bpm_segments(&c.timing);
        let min = bpms
            .iter()
            .map(|x| x.1)
            .filter(|x| x.is_finite() && *x > 0.0)
            .reduce(f64::min);
        let max = bpms
            .iter()
            .map(|x| x.1)
            .filter(|x| x.is_finite() && *x > 0.0)
            .reduce(f64::max);
        let notes = c.chart.notes();
        let duration = notes
            .iter()
            .map(|n| n.end_us.unwrap_or(n.hit_us))
            .max()
            .unwrap_or(0)
            .max(0);
        let music = optional(tag(e
            .chart_music
            .as_deref()
            .filter(|v| !v.trim_ascii().is_empty())
            .or(p.music)));
        // Asset existence can change independently of a simfile; callers check on use.
        let credit = if sim.ext == "ssc" {
            tag(Some(e.fields[4]))
        } else {
            tag(Some(e.fields[1]))
        };
        let credit = if credit.is_empty() {
            tag(p.credit)
        } else {
            credit
        };
        tx.execute("INSERT INTO charts(file_id,chart_index,chart_id,description,credit,difficulty,meter,music,bpm_min,bpm_max,note_count,duration_us,msd_key) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",params![id,i,chart_id(&c),c.info.description,credit,c.info.difficulty,c.info.meter,music,min,max,notes.len() as i64,duration,key]).map_err(err)?;
    }
    if count == 0 {
        diag(
            tx,
            id,
            None,
            "unsupported",
            "no dance-single charts",
            report,
        )?;
    }
    Ok(())
}
/// Versioned identity of compiled gameplay notes, independent of path, metadata and index.
/// Not an Etterna ChartKey; identical compiled note streams intentionally share this ID.
/// Replay will additionally need audio/rules/timing compatibility checks.
pub fn chart_id(c: &LoadedChart) -> String {
    let mut h = Sha256::new();
    h.update(b"quatrill-chart-v1\0");
    for n in c.chart.notes() {
        h.update(n.row.to_le_bytes());
        h.update([
            n.lane,
            match n.kind {
                NoteKind::Tap => 0,
                NoteKind::Hold => 1,
                NoteKind::Roll => 2,
                NoteKind::Mine => 3,
                NoteKind::Lift => 4,
                NoteKind::Fake => 5,
            },
            u8::from(n.judgable),
        ]);
        h.update(n.hit_us.to_le_bytes());
        h.update(n.tail_row.unwrap_or(i32::MIN).to_le_bytes());
        h.update(n.end_us.unwrap_or(i64::MIN).to_le_bytes());
        h.update([u8::from(n.keysound_index.is_some())]);
        h.update(n.keysound_index.unwrap_or(0).to_le_bytes());
    }
    format!("q1:{}", finish(h))
}
fn encode_msd(t: &MsdTable) -> Vec<u8> {
    t.rates
        .iter()
        .flatten()
        .flat_map(|x| x.to_le_bytes())
        .collect()
}
fn decode_msd(b: &[u8]) -> Result<MsdTable> {
    if b.len() != 448 {
        return Err("invalid MSD cache length".into());
    }
    let mut rates = [[0.0; 8]; 14];
    for (dst, bytes) in rates.iter_mut().flatten().zip(b.as_chunks::<4>().0) {
        *dst = f32::from_le_bytes(*bytes);
        if !dst.is_finite() || *dst < 0.0 {
            return Err("invalid cached MSD".into());
        }
    }
    Ok(MsdTable { rates })
}
