use super::session::{Attempt, Outcome};
use rusqlite::{Connection, params};
use std::{fs, io::ErrorKind};
pub(crate) const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS play_sessions (
 id INTEGER PRIMARY KEY, attempt_key TEXT NOT NULL UNIQUE, owner TEXT NOT NULL,
 chart_id TEXT NOT NULL, score_id INTEGER UNIQUE, started_at_ms INTEGER NOT NULL,
 updated_at_ms INTEGER NOT NULL, ended_at_ms INTEGER,
 active_play_ms INTEGER NOT NULL CHECK(active_play_ms>=0), paused_ms INTEGER NOT NULL CHECK(paused_ms>=0),
 elapsed_ms INTEGER NOT NULL CHECK(elapsed_ms>=active_play_ms+paused_ms),
 rate REAL NOT NULL, outcome TEXT NOT NULL CHECK(outcome IN ('in_progress','completed','retried','abandoned','interrupted')),
 title TEXT NOT NULL, artist TEXT NOT NULL, difficulty TEXT NOT NULL, pack TEXT NOT NULL,
 engine_version TEXT NOT NULL, msd REAL, chart_duration_ms INTEGER NOT NULL,
 judged_heads INTEGER NOT NULL, total_heads INTEGER NOT NULL, max_combo INTEGER NOT NULL,
 w1 INTEGER NOT NULL,w2 INTEGER NOT NULL,w3 INTEGER NOT NULL,w4 INTEGER NOT NULL,w5 INTEGER NOT NULL,miss INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS play_sessions_time ON play_sessions(started_at_ms);
CREATE INDEX IF NOT EXISTS play_sessions_chart ON play_sessions(chart_id,started_at_ms);
CREATE INDEX IF NOT EXISTS play_sessions_open ON play_sessions(outcome,owner);
"#;
fn ms(ns: u64) -> i64 {
    (ns / 1_000_000) as i64
}
/// Upsert whole snapshots. The terminal state wins even if a queued checkpoint
/// reaches SQLite after the score transaction or the retry/exit write.
pub(crate) fn write(conn: &Connection, a: &Attempt, score_id: Option<i64>) -> rusqlite::Result<()> {
    let m = &a.meta;
    let c = &a.counts;
    conn.execute("INSERT INTO play_sessions(attempt_key,owner,chart_id,score_id,started_at_ms,updated_at_ms,ended_at_ms,active_play_ms,paused_ms,elapsed_ms,rate,outcome,title,artist,difficulty,pack,engine_version,msd,chart_duration_ms,judged_heads,total_heads,max_combo,w1,w2,w3,w4,w5,miss) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28) ON CONFLICT(attempt_key) DO UPDATE SET score_id=excluded.score_id,updated_at_ms=excluded.updated_at_ms,ended_at_ms=excluded.ended_at_ms,active_play_ms=excluded.active_play_ms,paused_ms=excluded.paused_ms,elapsed_ms=excluded.elapsed_ms,outcome=excluded.outcome,judged_heads=excluded.judged_heads,total_heads=excluded.total_heads,max_combo=excluded.max_combo,w1=excluded.w1,w2=excluded.w2,w3=excluded.w3,w4=excluded.w4,w5=excluded.w5,miss=excluded.miss WHERE play_sessions.outcome='in_progress' AND (excluded.outcome<>'in_progress' OR excluded.elapsed_ms>=play_sessions.elapsed_ms)",params![a.key,a.owner,m.chart_id,score_id,a.started_at_ms,a.updated_at_ms,(a.outcome!=Outcome::InProgress).then_some(a.updated_at_ms),ms(a.active_ns),ms(a.paused_ns),ms(a.elapsed_ns),m.rate,a.outcome.text(),m.title,m.artist,m.difficulty,m.pack,crate::scores::ENGINE_VERSION,m.msd,m.chart_duration_ms,c.heads as i64,c.total as i64,c.combo as i64,c.judgments[0] as i64,c.judgments[1] as i64,c.judgments[2] as i64,c.judgments[3] as i64,c.judgments[4] as i64,c.judgments[5] as i64])?;
    Ok(())
}
// Linux process identity, including boot ID and start ticks, prevents a second
// live Quatrill process or a reused PID from being mistaken for a crashed run.
fn boot() -> Option<String> {
    fs::read_to_string("/proc/sys/kernel/random/boot_id")
        .ok()
        .map(|s| s.trim().to_owned())
}
fn start_ticks(raw: &str) -> Option<&str> {
    raw.rsplit_once(')')?.1.split_whitespace().nth(19)
}
pub(super) fn owner() -> String {
    let pid = std::process::id();
    if let (Some(boot), Ok(stat)) = (boot(), fs::read_to_string("/proc/self/stat")) {
        if let Some(start) = start_ticks(&stat) {
            return format!("{boot}:{pid}:{start}");
        }
    }
    // Unknown owner is deliberately not declared dead on recovery.
    format!("unknown-{pid}-{}", super::session::unix_ms())
}
fn dead(identity: &str) -> bool {
    let mut p = identity.split(':');
    let (Some(old_boot), Some(pid), Some(start), None) = (p.next(), p.next(), p.next(), p.next())
    else {
        return false;
    };
    let Ok(pid) = pid.parse::<u32>() else {
        return false;
    };
    let Some(current) = boot() else {
        return false;
    };
    if current != old_boot {
        return true;
    }
    match fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => start_ticks(&stat).is_some_and(|s| s != start),
        Err(e) => e.kind() == ErrorKind::NotFound,
    }
}
pub(crate) fn recover(conn: &Connection) -> rusqlite::Result<usize> {
    let mut stmt =
        conn.prepare("SELECT DISTINCT owner FROM play_sessions WHERE outcome='in_progress'")?;
    let owners = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);
    let mut n = 0;
    for identity in owners {
        if dead(&identity) {
            n+=conn.execute("UPDATE play_sessions SET outcome='interrupted',ended_at_ms=updated_at_ms WHERE outcome='in_progress' AND owner=?1",[identity])?;
        }
    }
    Ok(n)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn process_identity_is_conservative() {
        assert!(!dead(&owner()));
        assert!(!dead("unknown"));
        if boot().is_some() {
            assert!(dead("other-boot:1:1"));
        }
    }
    #[test]
    fn recovery_preserves_live_and_unknown_owners() {
        if boot().is_none() {
            return;
        }
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        for (key, identity) in [
            ("live", owner()),
            ("dead", "other-boot:1:1".into()),
            ("unknown", "unknown".into()),
        ] {
            let a = Attempt {
                key: key.into(),
                owner: identity,
                meta: super::super::session::Metadata {
                    chart_id: "a".into(),
                    title: "".into(),
                    artist: "".into(),
                    difficulty: "".into(),
                    pack: "".into(),
                    rate: 1.0,
                    msd: None,
                    chart_duration_ms: 1000,
                },
                started_at_ms: 100,
                updated_at_ms: 120,
                active_ns: 20_000_000,
                paused_ns: 0,
                elapsed_ns: 20_000_000,
                counts: Default::default(),
                outcome: Outcome::InProgress,
            };
            write(&conn, &a, None).unwrap();
        }
        assert_eq!(recover(&conn).unwrap(), 1);
        assert_eq!(recover(&conn).unwrap(), 0);
        let row:(String,Option<i64>,i64)=conn.query_row("SELECT outcome,ended_at_ms,active_play_ms FROM play_sessions WHERE attempt_key='dead'",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
        assert_eq!(row, ("interrupted".into(), Some(120), 20));
        assert_eq!(
            conn.query_row(
                "SELECT count(*) FROM play_sessions WHERE outcome='in_progress'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            2
        );
    }
}
