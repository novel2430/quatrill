//! Bounded, selection-driven media caches. No disk I/O in the render loop.
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

pub(super) const ART_BUDGET: usize = 32 * 1024 * 1024;
pub(super) const PCM_BUDGET: usize = 32 * 1024 * 1024;
const DISCOVERY_LIMIT: i64 = 20_000;
const MAX_ENTRIES: usize = 256;
pub(super) type CacheKey = [u8; 32];

pub(super) fn debug(message: impl std::fmt::Display) {
    if std::env::var_os("QUATRILL_MEDIA_CACHE_DEBUG").is_some() {
        eprintln!("Media cache: {message}");
    }
}

/// Small byte-weighted LRU. The oldest entry is at the front. The budget
/// counts cached payload, not active handles or renderer/allocator overhead.
pub(super) struct ByteLru<V> {
    entries: VecDeque<(CacheKey, V, usize)>,
    bytes: usize,
    budget: usize,
}
impl<V: Clone> ByteLru<V> {
    pub fn new(budget: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
            budget,
        }
    }
    pub fn keys(&self) -> Vec<CacheKey> {
        self.entries.iter().map(|e| e.0).collect()
    }
    pub fn get(&mut self, key: &CacheKey) -> Option<V> {
        let i = self.entries.iter().position(|e| &e.0 == key)?;
        let entry = self.entries.remove(i)?;
        let value = entry.1.clone();
        self.entries.push_back(entry);
        Some(value)
    }
    pub fn insert(&mut self, key: CacheKey, value: V, bytes: usize) {
        if let Some(i) = self.entries.iter().position(|e| e.0 == key) {
            if let Some(e) = self.entries.remove(i) {
                self.bytes -= e.2;
            }
        }
        if bytes == 0 || bytes > self.budget {
            return;
        }
        while self.bytes > self.budget - bytes || self.entries.len() >= MAX_ENTRIES {
            if let Some(e) = self.entries.pop_front() {
                self.bytes -= e.2;
                debug(format!("LRU evict {} bytes", e.2));
            } else {
                break;
            }
        }
        self.bytes += bytes;
        self.entries.push_back((key, value, bytes));
    }
    pub fn bytes(&self) -> usize {
        self.bytes
    }
}

pub(super) fn hash_bytes(h: &mut Sha256, b: &[u8]) {
    h.update((b.len() as u64).to_le_bytes());
    h.update(b);
}
pub(super) fn hash_path(h: &mut Sha256, p: &Path) {
    hash_bytes(h, p.as_os_str().as_encoded_bytes());
}
pub(super) fn finish(h: Sha256) -> CacheKey {
    h.finalize().into()
}
/// Stat-based fingerprint: on Linux also includes ctime, device and inode.
/// Unlike the simfile scanner this deliberately does not read entire media files.
pub(super) fn file_stamp(h: &mut Sha256, p: &Path) -> Option<()> {
    let m = fs::metadata(p).ok()?;
    if !m.is_file() {
        return None;
    }
    hash_path(h, p);
    h.update(m.len().to_le_bytes());
    let modified = m.modified().ok()?;
    match modified.duration_since(UNIX_EPOCH) {
        Ok(d) => {
            h.update([0u8]);
            h.update(d.as_nanos().to_le_bytes());
        }
        Err(e) => {
            h.update([1u8]);
            h.update(e.duration().as_nanos().to_le_bytes());
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        h.update(m.dev().to_le_bytes());
        h.update(m.ino().to_le_bytes());
        h.update(m.ctime().to_le_bytes());
        h.update(m.ctime_nsec().to_le_bytes());
    }
    Some(())
}
pub(super) fn pcm_key(p: &Path, start: f64, length: f64) -> Option<CacheKey> {
    let mut h = Sha256::new();
    hash_bytes(&mut h, b"preview-pcm-v1/48000/stereo/f32le");
    file_stamp(&mut h, p)?;
    h.update(start.to_bits().to_le_bytes());
    h.update(length.to_bits().to_le_bytes());
    Some(finish(h))
}

/// Separate, disposable SQLite file. Errors are non-fatal: decode as before.
/// One positive result per request; inventory changes invalidate the result.
pub(super) struct Discovery(Connection);
impl Discovery {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let db = Connection::open(path).map_err(|e| e.to_string())?;
        db.busy_timeout(Duration::from_millis(100))
            .map_err(|e| e.to_string())?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS artwork_v1(\
            request BLOB NOT NULL PRIMARY KEY, fingerprint BLOB NOT NULL,\
            path TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL);\
            ",
        )
        .map_err(|e| e.to_string())?;
        Ok(Self(db))
    }
    pub fn get(
        &self,
        request: &CacheKey,
        fingerprint: &CacheKey,
    ) -> Result<Option<(PathBuf, [usize; 2])>, String> {
        self.0
            .query_row(
                "SELECT path,width,height FROM artwork_v1 WHERE request=?1 AND fingerprint=?2",
                params![&request[..], &fingerprint[..]],
                |r| {
                    let p: String = r.get(0)?;
                    let w: u32 = r.get(1)?;
                    let h: u32 = r.get(2)?;
                    Ok((PathBuf::from(p), [w as usize, h as usize]))
                },
            )
            .optional()
            .map_err(|e| e.to_string())
    }
    pub fn put(
        &self,
        request: &CacheKey,
        fingerprint: &CacheKey,
        path: &Path,
        size: [usize; 2],
    ) -> Result<(), String> {
        let path = path.to_str().ok_or("non-UTF-8 artwork path")?;
        self.0.execute("INSERT OR REPLACE INTO artwork_v1(request,fingerprint,path,width,height) VALUES(?1,?2,?3,?4,?5)",params![&request[..],&fingerprint[..],path,size[0] as i64,size[1] as i64]).map_err(|e|e.to_string())?;
        // Insertion-order cap, not an unbounded history of visited folders.
        self.0.execute("DELETE FROM artwork_v1 WHERE rowid IN (SELECT rowid FROM artwork_v1 ORDER BY rowid LIMIT MAX(0,(SELECT COUNT(*) FROM artwork_v1)-?1))",params![DISCOVERY_LIMIT]).map_err(|e|e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;
    #[test]
    fn lru_hits_replace_and_evict_by_bytes() {
        let mut c = ByteLru::new(10);
        let a = [1; 32];
        let b = [2; 32];
        let d = [3; 32];
        c.insert(a, 1, 4);
        c.insert(b, 2, 4);
        assert_eq!(c.get(&a), Some(1));
        c.insert(d, 3, 5);
        assert_eq!(c.get(&b), None);
        assert_eq!(c.bytes(), 9);
        c.insert(a, 4, 2);
        assert_eq!(c.get(&a), Some(4));
        assert_eq!(c.bytes(), 7);
        c.insert(a, 5, 11);
        assert_eq!(c.get(&a), None);
        assert_eq!(c.bytes(), 5);
    }
    #[test]
    fn discovery_survives_reopen_and_rejects_changed_fingerprint() {
        let dir = TempDir::new("media-db");
        let p = dir.path().join("media.db");
        {
            let d = Discovery::open(&p).unwrap();
            d.put(&[1; 32], &[2; 32], Path::new("banner.png"), [256, 80])
                .unwrap();
        }
        {
            let d = Discovery::open(&p).unwrap();
            assert_eq!(
                d.get(&[1; 32], &[2; 32]).unwrap(),
                Some((PathBuf::from("banner.png"), [256, 80]))
            );
            assert_eq!(d.get(&[1; 32], &[3; 32]).unwrap(), None);
        }
    }
    #[test]
    fn pcm_range_and_file_revision_are_part_of_key() {
        let dir = TempDir::new("pcm-key");
        let p = dir.path().join("source");
        fs::write(&p, b"a").unwrap();
        let k = pcm_key(&p, 0.0, 12.0).unwrap();
        assert_eq!(pcm_key(&p, 0.0, 12.0), Some(k));
        assert_ne!(pcm_key(&p, 1.0, 12.0), Some(k));
        assert_ne!(pcm_key(&p, 0.0, 10.0), Some(k));
        fs::write(&p, b"changed").unwrap();
        assert_ne!(pcm_key(&p, 0.0, 12.0), Some(k));
        fs::remove_file(&p).unwrap();
        assert_eq!(pcm_key(&p, 0.0, 12.0), None);
    }
}
