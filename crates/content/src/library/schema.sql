CREATE TABLE roots (
    path TEXT PRIMARY KEY, error TEXT
);
CREATE TABLE files (
    id INTEGER PRIMARY KEY,
    root TEXT NOT NULL REFERENCES roots(path) ON DELETE CASCADE,
    path TEXT NOT NULL, pack TEXT NOT NULL, song TEXT NOT NULL,
    fingerprint TEXT NOT NULL, revision TEXT NOT NULL,
    title TEXT NOT NULL DEFAULT '', subtitle TEXT NOT NULL DEFAULT '',
    artist TEXT NOT NULL DEFAULT '', banner TEXT, background TEXT,
    preview_start REAL, preview_length REAL,
    UNIQUE(root,path)
);
CREATE TABLE msd_cache (
    key TEXT PRIMARY KEY, ratings BLOB NOT NULL CHECK(length(ratings)=448)
);
CREATE TABLE charts (
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    chart_index INTEGER NOT NULL, chart_id TEXT NOT NULL,
    description TEXT NOT NULL, credit TEXT NOT NULL,
    difficulty TEXT NOT NULL, meter TEXT NOT NULL,
    music TEXT, bpm_min REAL, bpm_max REAL, note_count INTEGER NOT NULL,
    duration_us INTEGER NOT NULL,
    msd_key TEXT REFERENCES msd_cache(key),
    PRIMARY KEY(file_id,chart_index)
);
CREATE INDEX charts_identity ON charts(chart_id);
CREATE TABLE diagnostics (
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    chart_index INTEGER, stage TEXT NOT NULL, message TEXT NOT NULL
);
