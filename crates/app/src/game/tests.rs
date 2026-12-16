use super::*;
use crate::test_support::note;
use quatrill_core::chart::NoteKind;
#[test]
fn attempt_outlives_its_chart_source_and_resets_independently() {
    let mut attempt = {
        let chart = CompiledChart::new(vec![note(0, 0, NoteKind::Tap, None)]);
        Game::new(&chart, 1.0, false, 0.0, Mode::H0, false)
    };
    assert!(attempt.sync(1));
    attempt.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    assert_eq!(attempt.engine.score.combo, 1);
    attempt.restart_from(1);
    assert!(!attempt.sync(1));
    assert!(attempt.sync(2));
    assert_eq!(attempt.engine.score.combo, 0);
    assert!(attempt.engine.operations().unwrap().is_empty());
    attempt.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    assert_eq!(attempt.engine.score.combo, 1);
}
#[test]
fn visual_offset_never_changes_engine_operations() {
    use crate::timing::TimingContext;
    let chart = CompiledChart::new(vec![
        note(1_000_000, 0, NoteKind::Tap, None),
        note(1_500_000, 1, NoteKind::Hold, Some(2_000_000)),
    ]);
    let simulate = |visual| {
        let rate = 1.4;
        let timing = TimingContext::live(-12.0, 33.0, visual, rate);
        let mut g = Game::with_timing(&chart, rate, false, timing, Mode::H0, false);
        g.update_position(0.0, 1, true, 1, |_| {});
        for (chart_time, lane, down) in [
            (1.0, 0, true),
            (1.1, 0, false),
            (1.5, 1, true),
            (2.1, 1, false),
        ] {
            let audio_time = chart_time - timing.judgment_seconds(rate);
            let source_us = us(g.chart_seconds(audio_time));
            g.engine.input(Edge {
                source_us,
                lane,
                down,
            });
        }
        g.update_position(g.end, 1, true, 2, |_| {});
        assert!(g.complete);
        let render = g.timing.render_seconds(g.chart_seconds(1.0), rate);
        (g.engine.score, g.engine.events, g.engine.edges, render)
    };
    let zero = simulate(0.0);
    for visual in [-50.0, 50.0] {
        let other = simulate(visual);
        assert_eq!(zero.0, other.0);
        assert_eq!(zero.1, other.1);
        assert_eq!(zero.2, other.2);
        assert!((other.3 - zero.3 - visual * 1.4 / 1000.0).abs() < 1e-12);
    }
}
#[test]
fn timing_survives_pause_resume_and_restart_at_multiple_rates() {
    use crate::timing::TimingContext;
    let chart = CompiledChart::new(vec![note(1_000_000, 0, NoteKind::Tap, None)]);
    for rate in [0.5, 0.7, 1.0, 1.4, 2.0] {
        let timing = TimingContext::live(-23.0, 41.0, 17.0, rate);
        let mut g = Game::with_timing(&chart, rate, false, timing, Mode::H0, false);
        let initial = g.chart_seconds(0.0);
        let start = 0.5 - timing.judgment_seconds(rate);
        g.update_position(start, 1, true, 1, |_| {});
        g.update_position(start, 1, false, 2, |_| panic!("paused feedback"));
        g.update_position(start, 1, true, 3, |_| {});
        assert_eq!(g.chart_seconds(0.0).to_bits(), initial.to_bits());
        let audio_hit = 1.0 - timing.judgment_seconds(rate);
        g.engine.input(Edge {
            source_us: us(g.chart_seconds(audio_hit)),
            lane: 0,
            down: true,
        });
        g.update_position(g.end, 1, true, 4, |_| {});
        assert!(g.complete);
        assert_eq!(g.engine.score.counts, [1, 0, 0, 0, 0, 0]);
        g.restart_from(1);
        g.update_position(start, 1, true, 5, |_| panic!("stale epoch feedback"));
        assert!(g.restart_pending);
        g.update_position(start, 2, true, 6, |_| {});
        assert!(!g.restart_pending && !g.complete);
        assert!(g.engine.events.is_empty());
        assert_eq!(g.chart_seconds(0.0).to_bits(), initial.to_bits());
        assert_eq!(g.timing.visual_ms, 17.0);
    }
}
// R06-R1-A: a retry is acknowledged by the audio epoch, not by a frame.
#[test]
fn r06_repeated_attempt_epochs_reject_stale_audio_and_reset_journal() {
    let chart = CompiledChart::new(vec![note(1_000_000, 0, NoteKind::Tap, None)]);
    let mut g = Game::new(&chart, 1.0, false, 0.0, Mode::H0, false);
    for epoch in 1..=100_u64 {
        g.update_position(0.0, epoch, true, 1, |_| {});
        assert_eq!(g.attempt_epoch(), Some(epoch));
        assert!(!g.complete && !g.restart_pending);
        assert!(g.engine.events.is_empty());
        g.engine.input(Edge {
            source_us: 1_000_000,
            lane: 0,
            down: true,
        });
        g.update_position(g.end, epoch, true, 2, |_| {});
        assert!(g.complete);
        assert_eq!(g.engine.score.counts, [1, 0, 0, 0, 0, 0]);
        let journal = g.engine.operations().unwrap().to_vec();
        g.restart_from(epoch);
        g.update_position(g.end, epoch, true, 3, |_| panic!("stale feedback"));
        assert!(g.restart_pending);
        assert_eq!(g.engine.operations().unwrap(), journal.as_slice());
        g.update_position(0.0, epoch + 1, true, 4, |_| {});
        assert!(g.engine.events.is_empty());
        assert!(g.engine.edges.is_empty());
        assert_eq!(g.engine.score.counts, [0; 6]);
        let fresh = g.engine.operations().unwrap().to_vec();
        g.update_position(g.end, epoch, true, 5, |_| panic!("old epoch feedback"));
        assert_eq!(g.attempt_epoch(), Some(epoch + 1));
        assert_eq!(g.engine.operations().unwrap(), fresh.as_slice());
        assert!(!g.complete);
    }
}

#[test]
fn feedback_consumes_each_judgment_once_including_passive_mine() {
    let chart = CompiledChart::new(vec![
        note(0, 0, NoteKind::Tap, None),
        note(300_000, 1, NoteKind::Mine, None),
    ]);
    let mut g = Game::new(&chart, 1.0, false, 0.0, Mode::H2, true);
    let mut cmds = Vec::new();
    g.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    g.collect_feedback(1, true, |c| cmds.push(c));
    g.collect_feedback(2, true, |c| cmds.push(c));
    assert_eq!(cmds.len(), 1);
    assert!(matches!(
        cmds[0],
        Command::FeedbackHit {
            mine: false,
            lane: 0,
            ..
        }
    ));
    g.engine.input(Edge {
        source_us: 100_000,
        lane: 1,
        down: true,
    });
    g.collect_feedback(3, true, |c| cmds.push(c));
    assert_eq!(cmds.len(), 1);
    g.engine.advance(300_001);
    g.collect_feedback(4, true, |c| cmds.push(c));
    assert_eq!(cmds.len(), 2);
    assert!(matches!(
        cmds[1],
        Command::FeedbackHit {
            mine: true,
            lane: 1,
            ..
        }
    ));
    g.collect_feedback(5, true, |c| cmds.push(c));
    assert_eq!(cmds.len(), 2);
}
#[test]
fn combo_feedback_tracks_real_engine_across_batches_and_pause() {
    use crate::feedback::ComboVisual;
    let chart = CompiledChart::new(
        (0..103)
            .map(|i| note(i * 100_000, (i % 4) as u8, NoteKind::Tap, None))
            .collect(),
    );
    let mut g = Game::new(&chart, 1.0, false, 0.0, Mode::H0, false);
    for i in 0..98 {
        g.engine.input(Edge {
            source_us: i * 100_000,
            lane: (i % 4) as usize,
            down: true,
        });
        g.engine.input(Edge {
            source_us: i * 100_000 + 1_000,
            lane: (i % 4) as usize,
            down: false,
        });
    }
    g.collect_feedback(1, true, |_| {});
    assert_eq!(g.engine.score.combo, 98);
    for i in 98..101 {
        g.engine.input(Edge {
            source_us: i * 100_000,
            lane: (i % 4) as usize,
            down: true,
        });
        g.engine.input(Edge {
            source_us: i * 100_000 + 1_000,
            lane: (i % 4) as usize,
            down: false,
        });
    }
    g.collect_feedback(2, true, |_| {});
    assert_eq!(g.engine.score.combo, 101);
    assert_eq!(g.feedback.combo.sample(2).milestone_tint, 1.0);
    g.collect_feedback(3, false, |_| {});
    assert_eq!(g.feedback.combo.sample(3), ComboVisual::REST);
    g.engine.input(Edge {
        source_us: 10_100_000,
        lane: 1,
        down: true,
    });
    g.collect_feedback(4, true, |_| {});
    assert_eq!(g.engine.score.combo, 102);
    assert_eq!(g.feedback.combo.sample(4).milestone_tint, 0.0);
    assert!(g.feedback.combo.sample(4).scale > 1.0);
    g.engine.advance(10_400_000);
    g.collect_feedback(5, true, |_| {});
    assert_eq!(g.engine.score.combo, 0);
    assert_eq!(g.feedback.combo.sample(5), ComboVisual::REST);
}
#[test]
fn judgment_feedback_retriggers_only_for_live_judgments() {
    use crate::feedback::JudgmentVisual;
    let chart = CompiledChart::new(vec![
        note(0, 0, NoteKind::Tap, None),
        note(500_000, 1, NoteKind::Tap, None),
        note(1_000_000, 2, NoteKind::Mine, None),
        note(1_500_000, 3, NoteKind::Tap, None),
    ]);
    let mut g = Game::new(&chart, 1.0, false, 0.0, Mode::H0, false);
    g.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    g.collect_feedback(1, true, |_| {});
    assert_eq!(g.last, Some(Judgment::W1));
    assert_eq!(g.last_offset, Some(0));
    assert_eq!(g.feedback.judgment_at, Some(1));
    g.collect_feedback(2, true, |_| {});
    assert_eq!(g.feedback.judgment_at, Some(1));
    g.engine.input(Edge {
        source_us: 530_000,
        lane: 1,
        down: true,
    });
    g.collect_feedback(3, true, |_| {});
    assert_eq!(g.last, Some(Judgment::W2));
    assert_eq!(g.last_offset, Some(30_000));
    assert_eq!(g.feedback.judgment_at, Some(3));
    g.engine.advance(1_000_001);
    g.collect_feedback(4, true, |_| {});
    assert_eq!(g.last, Some(Judgment::W2));
    assert_eq!(g.feedback.judgment_at, Some(3));
    g.collect_feedback(5, false, |_| {});
    assert_eq!(g.feedback.judgment_at, None);
    assert_eq!(
        JudgmentVisual::sample(5, g.feedback.judgment_at, g.last),
        JudgmentVisual::HIDDEN
    );
    g.engine.advance(1_800_000);
    g.collect_feedback(6, true, |_| {});
    assert_eq!(g.last, Some(Judgment::Miss));
    assert_eq!(g.last_offset, None);
    assert_eq!(g.feedback.judgment_at, Some(6));
    g.restart();
    assert_eq!(g.feedback.judgment_at, None);
}
#[test]
fn paused_catchup_clears_all_transients_without_losing_score() {
    use crate::feedback::{ComboVisual, JudgmentVisual};
    let chart = CompiledChart::new(vec![
        note(0, 0, NoteKind::Roll, Some(900_000)),
        note(100_000, 1, NoteKind::Tap, None),
        note(200_000, 2, NoteKind::Tap, None),
    ]);
    let mut g = Game::new(&chart, 1.0, false, 0.0, Mode::H3, true);
    assert!(g.sync(1));
    g.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    g.collect_feedback(1, true, |_| {});
    g.feedback.auto_press[0] = Some(1);
    assert!(g.feedback.bursts[0].is_some());
    // A late judgment and roll refresh reach the engine during pause.
    g.engine.input(Edge {
        source_us: 100_000,
        lane: 1,
        down: true,
    });
    g.engine.input(Edge {
        source_us: 110_000,
        lane: 0,
        down: false,
    });
    g.engine.input(Edge {
        source_us: 150_000,
        lane: 0,
        down: true,
    });
    assert_eq!(g.engine.roll_refreshes[0], 1);
    let score = g.engine.score.clone();
    let events = g.engine.events.clone();
    g.collect_feedback(2, false, |_| panic!("paused feedback sound"));
    assert_eq!(g.engine.score, score);
    assert_eq!(g.engine.events, events);
    assert_eq!(g.last, Some(Judgment::W1));
    assert_eq!(g.last_offset, Some(0));
    assert_eq!(g.feedback_cursor, g.engine.events.len());
    assert_eq!(g.roll_seen, g.engine.roll_refreshes);
    assert!(g.feedback.bursts.iter().all(Option::is_none));
    assert!(g.feedback.auto_press.iter().all(Option::is_none));
    assert_eq!(g.feedback.combo.sample(2), ComboVisual::REST);
    assert_eq!(
        JudgmentVisual::sample(2, g.feedback.judgment_at, g.last),
        JudgmentVisual::HIDDEN
    );
    g.collect_feedback(3, true, |_| panic!("old event replayed"));
    assert!(g.feedback.bursts.iter().all(Option::is_none));
    g.engine.input(Edge {
        source_us: 200_000,
        lane: 2,
        down: true,
    });
    g.collect_feedback(4, true, |_| {});
    assert_eq!(g.engine.score.combo, 3);
    let b = g.feedback.bursts[2].unwrap();
    assert_eq!(b.duration_ms, 185.0);
    assert_eq!(b.weight, 1.0);
    assert_eq!(g.feedback.judgment_at, Some(4));
}
#[test]
fn paused_assisted_catchup_does_not_leave_press_pulses() {
    let chart = CompiledChart::new(vec![
        note(0, 0, NoteKind::Tap, None),
        note(500_000, 1, NoteKind::Tap, None),
    ]);
    let mut g = Game::new(&chart, 1.0, true, 0.0, Mode::H3, true);
    g.update_position(0.1, 1, false, 100, |_| panic!("paused autoplay sound"));
    assert_eq!(g.engine.score.combo, 1);
    assert!(g.feedback.auto_press.iter().all(Option::is_none));
    assert!(g.feedback.bursts.iter().all(Option::is_none));
    g.update_position(0.1, 1, true, 101, |_| panic!("historical autoplay sound"));
    assert!(g.feedback.auto_press.iter().all(Option::is_none));
    g.update_position(0.6, 1, true, 102, |_| {});
    assert_eq!(g.engine.score.combo, 2);
    assert_eq!(g.feedback.auto_press[1], Some(102));
    assert!(g.feedback.bursts[1].is_some());
    g.restart_from(1);
    assert!(g.feedback.auto_press.iter().all(Option::is_none));
    assert!(g.feedback.bursts.iter().all(Option::is_none));
}
#[test]
fn preview_is_complete_unranked_and_has_varied_timing() {
    let chart = CompiledChart::new(
        (0..4)
            .map(|lane| note(500_000, lane, NoteKind::Tap, None))
            .collect(),
    );
    let mut g = Game::new(&chart, 1.0, true, 0.0, Mode::H0, false);
    g.preview_results().unwrap();
    assert!(g.complete && g.autoplay() && g.engine.finished());
    assert_eq!(g.engine.score.counts, [2, 1, 1, 0, 0, 0]);
    assert_eq!(g.engine.score.judged_heads, 4);
    let mut manual = Game::new(&chart, 1.0, false, 0.0, Mode::H0, false);
    assert!(manual.preview_results().is_err());
    assert!(!manual.complete);
}
#[test]
fn feedback_modes_mute_without_changing_judgment() {
    let chart = CompiledChart::new(vec![note(0, 0, NoteKind::Tap, None)]);
    for (mode, enabled) in [
        (Mode::H0, true),
        (Mode::H1, true),
        (Mode::H2, false),
        (Mode::H2, true),
        (Mode::H3, true),
    ] {
        let mut g = Game::new(&chart, 1.0, false, 0.0, mode, enabled);
        let mut count = 0;
        g.engine.input(Edge {
            source_us: 0,
            lane: 0,
            down: true,
        });
        g.collect_feedback(1, true, |_| count += 1);
        assert_eq!(count, (mode.audio() && enabled) as usize);
        assert_eq!(g.engine.score.counts, [1, 0, 0, 0, 0, 0]);
    }
}
#[test]
fn seek_reconstructs_holds_silently_and_replays_final_score() {
    let chart = CompiledChart::new(vec![
        note(0, 0, NoteKind::Hold, Some(900_000)),
        note(400_000, 1, NoteKind::Tap, None),
        note(1_000_000, 2, NoteKind::Tap, None),
    ]);
    let mut g = Game::new(&chart, 1.0, false, 17.0, Mode::H2, true);
    let mut e = Engine::new(&chart, 1.0);
    e.record_operations();
    e.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    e.input(Edge {
        source_us: 400_000,
        lane: 1,
        down: true,
    });
    e.input(Edge {
        source_us: 450_000,
        lane: 1,
        down: false,
    });
    e.advance(900_000);
    e.input(Edge {
        source_us: 920_000,
        lane: 0,
        down: false,
    });
    e.input(Edge {
        source_us: 1_000_000,
        lane: 2,
        down: true,
    });
    e.advance(1_500_000);
    let r = crate::replay::Record {
        id: 1,
        rate: 1.0,
        offset_ms: 17.0,
        engine_version: crate::scores::ENGINE_VERSION.into(),
        journal: Some(crate::replay::encode(e.operations().unwrap())),
        inputs: crate::replay::inputs(&e),
        clears: crate::replay::clears(&e),
        judgments: crate::replay::judgments(&chart, &e),
        accuracy: e.score.final_accuracy(),
        points: e.score.points,
        combo: e.score.max_combo as i64,
        late_edges: e.late_edges as i64,
    };
    g.set_replay(r.prepare(&chart).unwrap()).unwrap();
    g.update_position(-2.0, 0, true, 1, |_| panic!("unexpected feedback"));
    g.seek_from(0);
    g.update_position(0.5, 0, true, 2, |_| panic!("stale epoch"));
    assert!(g.restart_pending);
    g.update_position(0.5, 1, false, 3, |_| panic!("seek hit sound"));
    assert!(!g.restart_pending);
    assert!(g.engine.key_down(0));
    assert_eq!(g.engine.score.combo, 2);
    assert!(g.feedback.bursts.iter().all(Option::is_none));
    assert_eq!(g.feedback_cursor, g.engine.events.len());
    assert!(g.last.is_none());
    assert_eq!(
        g.feedback.combo.sample(3),
        crate::feedback::ComboVisual::REST
    );
    assert_eq!(g.feedback.judgment_at, None);
    g.update_position(0.5, 1, false, 4, |_| panic!("repeated paused feedback"));
    g.seek_from(1);
    g.update_position(0.1, 2, false, 5, |_| panic!("backward seek feedback"));
    assert_eq!(g.engine.score.combo, 1);
    assert!(g.engine.key_down(0));
    g.update_position(0.45, 2, true, 6, |_| {});
    assert!(g.feedback.combo.sample(6).scale > 1.0);
    assert_eq!(g.feedback.judgment_at, Some(6));
    g.seek_from(2);
    g.update_position(1.1, 3, false, 7, |_| panic!("forward seek feedback"));
    assert!(!g.engine.key_down(0));
    assert_eq!(g.engine.score.held, 1);
    g.update_position(g.end, 3, true, 8, |_| {});
    assert!(g.complete);
    assert_eq!(g.engine.events, e.events);
    assert_eq!(g.engine.score, e.score);
    assert!(matches!(
        g.replay_status(),
        Some(crate::scores::SaveStatus::Replay { verified: true, .. })
    ));
    assert!(g.engine.operations().is_none());
}
#[test]
fn replay_epoch_reset_and_manual_journal_isolation() {
    let chart = CompiledChart::new(vec![note(0, 0, NoteKind::Tap, None)]);
    let mut g = Game::new(&chart, 1.0, false, 17.0, Mode::H0, false);
    assert!(g.sync(1));
    g.engine.input(Edge {
        source_us: 0,
        lane: 0,
        down: true,
    });
    g.engine.advance(500_000);
    let e = &g.engine;
    let r = crate::replay::Record {
        id: 1,
        rate: 1.0,
        offset_ms: 17.0,
        engine_version: crate::scores::ENGINE_VERSION.into(),
        journal: Some(crate::replay::encode(e.operations().unwrap())),
        inputs: crate::replay::inputs(e),
        clears: crate::replay::clears(e),
        judgments: crate::replay::judgments(&chart, e),
        accuracy: e.score.final_accuracy(),
        points: e.score.points,
        combo: e.score.max_combo as i64,
        late_edges: e.late_edges as i64,
    };
    g.set_replay(r.prepare(&chart).unwrap()).unwrap();
    g.restart_from(1);
    assert!(!g.sync(1));
    assert!(g.sync(2));
    assert!(!g.sync(1));
    assert!(g.engine.operations().is_none());
    assert!(g.engine.events.is_empty());
    g.replay.as_mut().unwrap().advance(&mut g.engine, 500_000);
    assert!(matches!(
        g.replay_status(),
        Some(crate::scores::SaveStatus::Replay { verified: true, .. })
    ));
    g.restart_from(2);
    assert!(g.sync(3));
    assert!(g.engine.events.is_empty());
    g.replay.as_mut().unwrap().advance(&mut g.engine, 500_000);
    assert!(matches!(
        g.replay_status(),
        Some(crate::scores::SaveStatus::Replay { verified: true, .. })
    ));
    let mut manual = Game::new(&chart, 1.0, false, 0.0, Mode::H0, false);
    assert!(manual.sync(1));
    manual.engine.advance(-100_000);
    manual.restart_from(1);
    assert!(manual.sync(2));
    assert!(manual.engine.operations().unwrap().is_empty());
}
