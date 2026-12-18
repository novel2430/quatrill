use super::*;
use crate::feedback::Mode;
use quatrill_core::{
    chart::{Note, NoteKind},
    judgment::Edge,
};
#[test]
fn analytics_v2_migration_link_and_late_checkpoint() {
    use crate::analytics::{Attempt, Counts, Metadata, Outcome};
    let chart = CompiledChart::new(vec![Note {
        row: 0,
        lane: 0,
        kind: NoteKind::Tap,
        hit_us: 0,
        tail_row: None,
        end_us: None,
        judgable: true,
        keysound_index: None,
    }]);
    let mut db = Store::init(Connection::open_in_memory().unwrap()).unwrap();
    let mut game = Game::new(&chart, 1.0, false, 0.0, Mode::H0, false);
    game.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    game.engine.advance(500_000);
    game.complete = true;
    let SaveStatus::Saved { id: old, .. } = db
        .save(
            "a",
            "Song",
            "Artist",
            "Hard",
            &chart,
            &game,
            1.0,
            None,
            &Options::default(),
        )
        .unwrap()
    else {
        panic!("not saved")
    };
    db.conn.execute_batch("DROP INDEX scores_attempt_key; ALTER TABLE scores DROP COLUMN attempt_key; DROP TABLE play_sessions; DROP TABLE score_ratings; DROP TABLE score_patterns; DROP TABLE chart_patterns; DROP TABLE score_timing; PRAGMA user_version=2;").unwrap();
    let mut db = Store::init(db.conn).unwrap();
    assert_eq!(db.recorded(old).unwrap().record.accuracy, 100.0);
    assert!(db.replay(old, "a").unwrap().journal.is_some());
    let mut a = Attempt {
        key: "unique".into(),
        owner: "test".into(),
        meta: Metadata {
            chart_id: "a".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            difficulty: "Hard".into(),
            pack: "Pack".into(),
            rate: 1.0,
            msd: None,
            chart_duration_ms: 1000,
        },
        started_at_ms: 1000,
        updated_at_ms: 2000,
        active_ns: 1_000_000_000,
        paused_ns: 0,
        elapsed_ns: 1_000_000_000,
        counts: Counts::from(&game.engine.score),
        outcome: Outcome::InProgress,
    };
    crate::analytics::write(&db.conn, &a, None).unwrap();
    let checkpoint = a.clone();
    a.outcome = Outcome::Completed;
    a.active_ns = 2_000_000_000;
    a.elapsed_ns = a.active_ns;
    a.updated_at_ms = 3000;
    let SaveStatus::Saved { id, .. } = db
        .save_with_attempt(
            "a",
            "Song",
            "Artist",
            "Hard",
            &chart,
            &game,
            1.0,
            None,
            &Options::default(),
            Some(&a),
        )
        .unwrap()
    else {
        panic!("not saved")
    };
    crate::analytics::write(&db.conn, &checkpoint, None).unwrap();
    let row: (i64, String, i64) = db
        .conn
        .query_row(
            "SELECT score_id,outcome,active_play_ms FROM play_sessions",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap();
    assert_eq!(row, (id, "completed".into(), 2000));
    let activity = db.activity(&[], i64::MIN, i64::MAX).unwrap();
    assert_eq!(
        (
            activity.attempts,
            activity.recorded_ms,
            activity.legacy_completed,
            activity.legacy_time_unknown
        ),
        (2, 2000, 1, 1)
    );
    // Analytics failure must not discard the score or double-count the stale checkpoint.
    a.key = "failure".into();
    a.outcome = Outcome::InProgress;
    crate::analytics::write(&db.conn, &a, None).unwrap();
    a.outcome = Outcome::Completed;
    db.conn.execute_batch("CREATE TRIGGER block_session_update BEFORE UPDATE ON play_sessions WHEN NEW.outcome='completed' BEGIN SELECT RAISE(ABORT,'test'); END;").unwrap();
    assert!(matches!(
        db.save_with_attempt(
            "a",
            "Song",
            "Artist",
            "Hard",
            &chart,
            &game,
            1.0,
            None,
            &Options::default(),
            Some(&a)
        )
        .unwrap(),
        SaveStatus::Saved { .. }
    ));
    let activity = db.activity(&[], i64::MIN, i64::MAX).unwrap();
    assert_eq!(
        (
            activity.attempts,
            activity.completed,
            activity.legacy_completed,
            activity.in_progress
        ),
        (3, 3, 2, 0)
    );
}
#[test]
fn pattern_v4_migration_preserves_scores_and_ratings() {
    let chart = CompiledChart::new(vec![Note {
        row: 0,
        lane: 0,
        kind: NoteKind::Tap,
        hit_us: 0,
        tail_row: None,
        end_us: None,
        judgable: true,
        keysound_index: None,
    }]);
    let mut db = Store::init(Connection::open_in_memory().unwrap()).unwrap();
    let mut game = Game::new(&chart, 1.0, false, 0.0, Mode::H0, false);
    game.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    game.engine.advance(500_000);
    game.complete = true;
    let SaveStatus::Saved { id, .. } = db
        .save(
            "a",
            "Song",
            "Artist",
            "Hard",
            &chart,
            &game,
            1.0,
            None,
            &Options::default(),
        )
        .unwrap()
    else {
        panic!("not saved")
    };
    db.conn
        .execute(
            "INSERT INTO score_ratings VALUES(?1,'a',1.0,100.0,?2,527,1,1,0,8,8,8,8,8,8,8,8)",
            params![id, ENGINE_VERSION],
        )
        .unwrap();
    let before = db.replay(id, "a").unwrap().judgments;
    db.conn.execute_batch("DROP TABLE score_patterns; DROP TABLE chart_patterns; DROP TABLE score_timing; PRAGMA user_version=4;").unwrap();
    let db = Store::init(db.conn).unwrap();
    assert_eq!(db.replay(id, "a").unwrap().judgments, before);
    assert_eq!(
        db.conn
            .query_row(
                "SELECT overall FROM score_ratings WHERE score_id=?1",
                [id],
                |r| r.get::<_, f64>(0)
            )
            .unwrap(),
        8.0
    );
    let summary = db
        .pattern_summary(crate::analytics::profile::Range::All)
        .unwrap();
    assert_eq!(
        (summary.eligible, summary.analyzed, summary.pending),
        (1, 0, 1)
    );
    assert_eq!(
        db.conn
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        6
    );
}
#[test]
fn timing_v5_migration_preserves_existing_caches() {
    let db = Store::init(Connection::open_in_memory().unwrap()).unwrap();
    db.conn
        .execute(
            "INSERT INTO chart_patterns VALUES('chart',1,1,'geometry')",
            [],
        )
        .unwrap();
    db.conn
        .execute(
            "INSERT INTO score_patterns VALUES(42,'chart',1.0,0,?1,95.0,10,1,1,'payload',NULL)",
            [ENGINE_VERSION],
        )
        .unwrap();
    db.conn
        .execute_batch("DROP TABLE score_timing; PRAGMA user_version=5;")
        .unwrap();
    let db = Store::init(db.conn).unwrap();
    assert_eq!(
        db.conn
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        6
    );
    assert_eq!(
        db.conn
            .query_row(
                "SELECT payload FROM score_patterns WHERE score_id=42",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        "payload"
    );
    assert_eq!(
        db.conn
            .query_row(
                "SELECT geometry FROM chart_patterns WHERE chart_id='chart'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        "geometry"
    );
    assert_eq!(
        db.timing_summary(crate::analytics::profile::Range::All)
            .unwrap()
            .eligible,
        0
    );
}
#[test]
fn historical_timing_bins_match_live_and_ignore_non_hits() {
    let raw = "note\trow\tlane\tjudgment\treal_us\toffset_real_us\n0\t0\t0\tW1\t0\t0\n1\t1\t1\tW2\t0\t-20000\n2\t2\t2\tMiss\t0\t\n3\t3\t3\tW3\t0\t200000\n";
    let bins = recorded_bins(raw).unwrap();
    assert_eq!((bins[8], bins[9], bins[18]), (1, 1, 1));
    assert_eq!(bins.iter().sum::<usize>(), 3);
    assert!(recorded_bins("bad header").is_none());
}
#[test]
fn combined_offset_roundtrip_preserves_original_replay() {
    use crate::timing::TimingContext;
    let chart = CompiledChart::new(vec![Note {
        row: 0,
        lane: 0,
        kind: NoteKind::Tap,
        hit_us: 0,
        tail_row: None,
        end_us: None,
        judgable: true,
        keysound_index: None,
    }]);
    let mut db = Store::init(Connection::open_in_memory().unwrap()).unwrap();
    let rate = 0.5;
    let timing = TimingContext::live(300.0, 450.0, -20.0, rate);
    let mut game = Game::with_timing(&chart, rate, false, timing, Mode::H0, false);
    game.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    game.engine.advance(500_000);
    game.complete = true;
    let SaveStatus::Saved { id, .. } = db
        .save(
            "a",
            "Song",
            "Artist",
            "Hard",
            &chart,
            &game,
            rate,
            None,
            &Options::default(),
        )
        .unwrap()
    else {
        panic!("not saved")
    };
    let record = db.replay(id, "a").unwrap();
    assert_eq!(record.offset_ms, 1200.0);
    let raw: String = db
        .conn
        .query_row("SELECT settings_toml FROM scores WHERE id=?1", [id], |r| {
            r.get(0)
        })
        .unwrap();
    let snapshot: toml::Value = toml::from_str(&raw).unwrap();
    for (key, value) in [
        ("offset_ms", 300.0),
        ("song_offset_ms", 450.0),
        ("visual_offset_ms", -20.0),
        ("effective_offset_ms", 1200.0),
    ] {
        assert_eq!(
            snapshot.get(key).and_then(toml::Value::as_float),
            Some(value)
        );
    }
    let current = TimingContext::live(-100.0, -50.0, 35.0, rate);
    let recovered = TimingContext::recorded(record.offset_ms, current.visual_ms);
    let mut playback = Game::with_timing(&chart, rate, false, recovered, Mode::H0, false);
    assert_eq!(
        game.chart_seconds(0.0).to_bits(),
        playback.chart_seconds(0.0).to_bits()
    );
    playback
        .set_replay(record.prepare(&chart).unwrap())
        .unwrap();
    assert_eq!(playback.timing.visual_ms, 35.0);
}
#[test]
fn migration_and_replay_roundtrip() {
    let chart = CompiledChart::new(vec![Note {
        row: 0,
        lane: 0,
        kind: NoteKind::Tap,
        hit_us: 0,
        tail_row: None,
        end_us: None,
        judgable: true,
        keysound_index: None,
    }]);
    let mut db = Store::init(Connection::open_in_memory().unwrap()).unwrap();
    let mut game = Game::new(&chart, 1.0, false, 0.0, Mode::H0, false);
    game.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    game.engine.advance(500_000);
    game.complete = true;
    let saved = db
        .save(
            "a",
            "Song",
            "Artist",
            "Hard",
            &chart,
            &game,
            1.0,
            None,
            &Options::default(),
        )
        .unwrap();
    let SaveStatus::Saved { id, .. } = saved else {
        panic!("not saved")
    };
    let recorded = db.recorded(id).unwrap();
    assert_eq!(recorded.record.id, id);
    assert_eq!(recorded.record.accuracy, 100.0);
    assert_eq!(recorded.counts, [1, 0, 0, 0, 0, 0]);
    assert_eq!(recorded.bins.unwrap()[9], 1);
    assert_eq!(db.chart_count("a").unwrap(), 1);
    assert_eq!(db.chart_history("a").unwrap()[0].id, id);
    assert!(db.chart_history("unknown").unwrap().is_empty());
    assert!(db.recorded(-1).is_err());
    assert!(db.replay(id, "other").is_err());
    let replay = db.replay(id, "a").unwrap().prepare(&chart).unwrap();
    assert!(!replay.legacy);
    game.set_replay(replay).unwrap();
    assert!(matches!(
        db.save(
            "a",
            "Song",
            "Artist",
            "Hard",
            &chart,
            &game,
            1.0,
            None,
            &Options::default()
        )
        .unwrap(),
        SaveStatus::Replay { .. }
    ));
    assert_eq!(db.top_five("a", 1.0).unwrap().len(), 1);
    // Recreate the P2 schema by dropping only the additive column.
    db.conn.execute_batch("DROP INDEX scores_attempt_key; ALTER TABLE scores DROP COLUMN attempt_key; ALTER TABLE scores DROP COLUMN replay_tsv; DROP TABLE play_sessions; DROP TABLE score_ratings; DROP TABLE score_patterns; DROP TABLE chart_patterns; DROP TABLE score_timing; PRAGMA user_version=1;").unwrap();
    let db = Store::init(db.conn).unwrap();
    let r = db.replay(id, "a").unwrap();
    assert!(r.journal.is_none());
    assert!(r.prepare(&chart).unwrap().legacy);
    let db = Store::init(db.conn).unwrap();
    assert_eq!(db.top_five("a", 1.0).unwrap().len(), 1);
    assert_eq!(
        db.conn
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        6
    );
}
#[test]
fn history_order_groups_and_best_scope() {
    let chart = CompiledChart::new(vec![Note {
        row: 0,
        lane: 0,
        kind: NoteKind::Tap,
        hit_us: 0,
        tail_row: None,
        end_us: None,
        judgable: true,
        keysound_index: None,
    }]);
    let mut db = Store::init(Connection::open_in_memory().unwrap()).unwrap();
    assert!(db.history().unwrap().records.is_empty());
    let mut game = Game::new(&chart, 1.0, false, 0.0, Mode::H0, false);
    game.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    game.engine.advance(500_000);
    game.complete = true;
    // Same title, distinct chart IDs; multiple rates and scoring versions.
    for (chart_id, rate, time, accuracy, combo, version) in [
        ("a", 1.0, 100, 97.0, 70, ENGINE_VERSION),
        ("a", 1.0, 200, 97.0, 80, ENGINE_VERSION),
        ("a", 1.1, 300, 99.0, 100, ENGINE_VERSION),
        ("a", 1.0, 400, 100.0, 110, "older"),
        ("b", 1.0, 500, 92.0, 60, ENGINE_VERSION),
        ("a", 1.0, 500, 90.0, 50, ENGINE_VERSION),
        ("a", 1.0, 250, 97.0, 80, ENGINE_VERSION),
    ] {
        let SaveStatus::Saved { id, .. } = db
            .save(
                chart_id,
                "Same title",
                "Artist",
                "Hard",
                &chart,
                &game,
                rate,
                None,
                &Options::default(),
            )
            .unwrap()
        else {
            panic!("not saved")
        };
        db.conn.execute("UPDATE scores SET played_at=?1,accuracy=?2,max_combo=?3,engine_version=?4 WHERE id=?5",params![time,accuracy,combo,version,id]).unwrap();
    }
    let h = db.history().unwrap();
    assert_eq!(
        h.records.iter().map(|r| r.id).collect::<Vec<_>>(),
        vec![6, 5, 4, 3, 7, 2, 1]
    );
    assert_eq!(h.songs.len(), 2);
    let a = &h.songs[0];
    let b = &h.songs[1];
    assert_eq!(
        (h.records[a.latest].id, h.records[a.best].id, a.attempts),
        (6, 2, 6)
    );
    assert_eq!(
        (h.records[b.latest].id, h.records[b.best].id, b.attempts),
        (5, 5, 1)
    );
    // The latest record determines the best's rate AND engine scope, while
    // attempts continue to count every record for the chart.
    for id in [3_i64, 4] {
        db.conn
            .execute(
                "UPDATE scores SET played_at=?1 WHERE id=?2",
                params![600 + id, id],
            )
            .unwrap();
        let h = db.history().unwrap();
        let a = &h.songs[0];
        assert_eq!(
            (h.records[a.latest].id, h.records[a.best].id, a.attempts),
            (id, id, 6)
        );
    }
}
#[test]
fn score_roundtrip_pb_rate_and_assisted() {
    let chart = CompiledChart::new(vec![Note {
        row: 0,
        lane: 0,
        kind: NoteKind::Tap,
        hit_us: 0,
        tail_row: None,
        end_us: None,
        judgable: true,
        keysound_index: None,
    }]);
    let mut db = Store::init(Connection::open_in_memory().unwrap()).unwrap();
    let options = Options::default();
    let mut game = Game::new(&chart, 1.0, false, 0.0, Mode::H0, false);
    let save = |db: &mut Store, j: &Game, id: &str, rate: f64| {
        db.save(
            id, "Song", "Artist", "Hard", &chart, j, rate, None, &options,
        )
        .unwrap()
    };
    assert!(matches!(
        save(&mut db, &game, "a", 1.0),
        SaveStatus::Unranked
    ));
    game.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    game.engine.advance(500_000);
    game.complete = true;
    assert!(matches!(
        save(&mut db, &game, "a", 1.0),
        SaveStatus::Saved { new_best: true, .. }
    ));
    assert!(matches!(
        save(&mut db, &game, "a", 1.0),
        SaveStatus::Saved {
            new_best: false,
            ..
        }
    ));
    assert!(db.best("a", 1.1).unwrap().is_none());
    assert_eq!(db.best("a", 1.0).unwrap().unwrap().accuracy, 100.0);
    assert!(matches!(
        save(&mut db, &game, "b", 1.0),
        SaveStatus::Saved { new_best: true, .. }
    ));
    let mut auto = Game::new(&chart, 1.0, true, 0.0, Mode::H0, false);
    auto.complete = true;
    assert!(matches!(
        save(&mut db, &auto, "c", 1.0),
        SaveStatus::Autoplay
    ));
    assert_eq!(db.recent().unwrap(), vec!["b".to_string(), "a".to_string()]);
    let top = db.top_five("a", 1.0).unwrap();
    assert_eq!(top.len(), 2);
    assert!(top[0].id < top[1].id);
    assert!(db.top_five("a", 1.1).unwrap().is_empty());
    // More attempts than display slots; the limit and PB ordering agree.
    for _ in 0..5 {
        save(&mut db, &game, "a", 1.0);
    }
    let top = db.top_five("a", 1.0).unwrap();
    assert_eq!(top.len(), 5);
    assert!(top.windows(2).all(|w| w[0].id < w[1].id));
    assert_eq!(
        top[0].score.accuracy,
        db.best("a", 1.0).unwrap().unwrap().accuracy
    );
    let raw: String = db
        .conn
        .query_row(
            "SELECT inputs_tsv FROM scores WHERE chart_id='a' LIMIT 1",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(raw.contains("0\t0\t1"));
    assert_eq!(rate_key(f64::from(1.1_f32)), rate_key(1.1));
}

#[test]
fn failed_score_insert_does_not_report_saved_or_discard_existing_score() {
    let chart = CompiledChart::new(vec![crate::test_support::note(0, 0, NoteKind::Tap, None)]);
    let mut db = Store::init(Connection::open_in_memory().unwrap()).unwrap();
    let mut game = Game::new(&chart, 1.0, false, 0.0, Mode::H0, false);
    game.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    game.engine.advance(500_000);
    game.complete = true;
    let SaveStatus::Saved { id, .. } = db
        .save(
            "a",
            "Song",
            "Artist",
            "Hard",
            &chart,
            &game,
            1.0,
            None,
            &Options::default(),
        )
        .unwrap()
    else {
        panic!("not saved")
    };
    db.conn.execute_batch("CREATE TRIGGER r4_fail_insert BEFORE INSERT ON scores BEGIN SELECT RAISE(ABORT, 'fixture write failure'); END;").unwrap();
    assert!(
        db.save(
            "b",
            "Song",
            "Artist",
            "Hard",
            &chart,
            &game,
            1.0,
            None,
            &Options::default()
        )
        .is_err()
    );
    assert_eq!(db.chart_count("a").unwrap(), 1);
    assert_eq!(db.chart_count("b").unwrap(), 0);
    assert!(db.replay(id, "a").unwrap().prepare(&chart).is_ok());
    db.conn
        .execute_batch("DROP TRIGGER r4_fail_insert;")
        .unwrap();
    assert!(matches!(
        db.save(
            "b",
            "Song",
            "Artist",
            "Hard",
            &chart,
            &game,
            1.0,
            None,
            &Options::default()
        )
        .unwrap(),
        SaveStatus::Saved { .. }
    ));
}

#[test]
fn corrupt_score_database_is_rejected_without_replacement() {
    let temp = crate::test_support::TempDir::new("bad-scores-r4");
    let path = temp.path().join("scores.db");
    let invalid = b"not a SQLite database";
    std::fs::write(&path, invalid).unwrap();
    assert!(Store::open(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap().as_slice(), invalid);
}
