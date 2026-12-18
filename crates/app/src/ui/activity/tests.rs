use super::*;

fn recorded(id: i64) -> Activity {
    use crate::scores::{HistoryRecord, RecordedScore};
    let record = HistoryRecord {
        id,
        chart_id: format!("chart-{id}"),
        rate_key: 1000,
        rate: 1.0,
        played_at: id,
        date: "fixture".into(),
        engine_version: crate::scores::ENGINE_VERSION.into(),
        title: "Fixture".into(),
        artist: String::new(),
        difficulty: "Easy".into(),
        accuracy: 99.0,
        grade: "AA".into(),
        combo: 10,
        msd: None,
    };
    let score = RecordedScore {
        record,
        mean_offset: None,
        counts: [0; 6],
        heads: 10,
        total: 10,
        bins: None,
        held: 0,
        dropped: 0,
        mines_hit: 0,
        mines_avoided: 0,
    };
    Activity::RecordedResults(History::new(Box::new(Recorded {
        score,
        history: Ok(vec![]),
        art: None,
    })))
}
fn fixture(kind: Kind) -> Activity {
    match kind {
        Kind::Library | Kind::Gameplay => panic!("requires real runtime resources"),
        Kind::Scores => Activity::Scores(History::new(Default::default())),
        Kind::Profile => Activity::Profile(Box::default()),
        Kind::Settings => Activity::Settings(Default::default()),
        Kind::Calibration => Activity::Calibration(Box::default()),
        // Stack tests intentionally bypass the database preflight. No real I/O.
        Kind::ChartHistory => Activity::ChartHistory(History::new(chart_history::Screen::new(
            "fixture".into(),
            1.0,
            None,
            None,
        ))),
        Kind::RecordedResults => recorded(1),
    }
}

#[test]
fn parent_nav_frame_is_preserved() {
    use super::super::navigation::controller::*;
    let mut stack = ActivityStack::default();
    let mut r = Registry::new(Some(GroupId("songs")));
    r.register(Group {
        id: GroupId("songs"),
        default: None,
        items: GroupItems::Rows(NavRows {
            rows: vec![NavRow {
                items: vec![NavTarget {
                    id: NavId::fixed("song"),
                    enabled: true,
                    rect: None,
                    kind: TargetKind::RowBody,
                    action: (),
                }],
            }],
            vertical: VerticalPolicy::FirstEnabled,
        }),
    });
    stack.nav().command(&r, NavCommand::First);
    stack.nav().begin_edit(EditKind::Search);
    stack.push(fixture(Kind::Scores));
    assert!(stack.nav().active().is_none());
    assert_eq!(stack.nav().mode(), InputMode::Normal);
    stack.pop();
    assert_eq!(stack.nav().active().unwrap().item, NavId::fixed("song"));
    assert_eq!(stack.nav().mode(), InputMode::Normal);
    assert!(stack.nav().visible());
}
#[test]
fn history_path_is_restored() {
    let mut stack = ActivityStack::default();
    stack.push(fixture(Kind::Scores));
    stack.push(fixture(Kind::ChartHistory));
    stack.push(fixture(Kind::RecordedResults));
    // Nested browse activities preserve their top and parents.
    assert_eq!(stack.current(), Kind::RecordedResults);
    assert!(stack.pop());
    assert_eq!(stack.current(), Kind::ChartHistory);
    assert!(stack.pop());
    assert_eq!(stack.current(), Kind::Scores);
    stack.reset();
    assert_eq!(stack.current(), Kind::Library);
    assert!(!stack.pop());
}
#[test]
fn calibration_returns_to_settings_and_origin() {
    let mut stack = ActivityStack::default();
    stack.push(fixture(Kind::Scores));
    stack.push(fixture(Kind::Settings));
    stack.push(fixture(Kind::Calibration));
    assert_eq!(stack.current(), Kind::Calibration);
    assert!(stack.pop());
    assert_eq!(stack.current(), Kind::Settings);
    assert!(stack.pop());
    assert_eq!(stack.current(), Kind::Scores);
}
// R06-R1-A characterization, now exercised against real Activity payloads.
#[test]
fn r06_repeated_nested_navigation_preserves_root_and_clears_edit() {
    use super::super::navigation::controller::*;
    let mut stack = ActivityStack::default();
    let path = [
        Kind::Scores,
        Kind::ChartHistory,
        Kind::RecordedResults,
        Kind::Settings,
        Kind::Calibration,
    ];
    for _ in 0..100 {
        stack.nav().begin_edit(EditKind::Search);
        for page in path {
            stack.push(fixture(page));
            assert_eq!(stack.current(), page);
            assert_eq!(stack.nav().mode(), InputMode::Normal);
        }
        for page in [
            Kind::Settings,
            Kind::RecordedResults,
            Kind::ChartHistory,
            Kind::Scores,
            Kind::Library,
        ] {
            stack.nav().begin_edit(EditKind::Search);
            assert!(stack.pop());
            assert_eq!(stack.current(), page);
            assert_eq!(stack.nav().mode(), InputMode::Normal);
        }
        assert!(!stack.pop());
    }
}

#[test]
fn r06_reset_discards_nested_navigation_and_preserves_root_focus_mode() {
    use super::super::navigation::controller::*;
    let mut stack = ActivityStack::default();
    stack.nav().begin_edit(EditKind::Search);
    stack.push(fixture(Kind::Scores));
    stack.push(fixture(Kind::ChartHistory));
    stack.push(fixture(Kind::RecordedResults));
    stack.nav().begin_edit(EditKind::Search);
    stack.reset();
    assert_eq!(stack.current(), Kind::Library);
    assert_eq!(stack.nav().mode(), InputMode::Normal);
    assert!(!stack.pop());
}

#[test]
fn root_is_never_removed_and_duplicate_push_is_ignored() {
    let mut stack = ActivityStack::default();
    assert!(!stack.pop());
    stack.push(fixture(Kind::Scores));
    stack.push(fixture(Kind::Scores));
    stack.push(fixture(Kind::Settings));
    assert_eq!(stack.current(), Kind::Settings);
    assert!(stack.pop());
    assert_eq!(stack.current(), Kind::Scores);
    assert!(stack.pop());
    assert_eq!(stack.current(), Kind::Library);
    assert!(!stack.pop());
}

#[test]
fn nested_recorded_results_keep_distinct_payloads_and_drop_top_only() {
    let mut stack = ActivityStack::default();
    assert!(stack.push(recorded(11)));
    assert!(stack.push(fixture(Kind::ChartHistory)));
    assert!(stack.push(recorded(22)));
    let id = |stack: &mut ActivityStack| match stack.active_parts() {
        Some((Activity::RecordedResults(p), _)) => p.model.score.record.id,
        _ => panic!("Recorded Results expected"),
    };
    assert_eq!(id(&mut stack), 22);
    assert!(!stack.push(recorded(33)));
    assert_eq!(id(&mut stack), 22);
    assert!(stack.pop());
    assert!(stack.pop());
    assert_eq!(id(&mut stack), 11);
    stack.reset();
    assert_eq!(stack.current(), Kind::Library);
    assert!(!stack.pop());
}
#[test]
fn retained_models_have_one_owner_and_reset_reclaims_them() {
    let mut stack = ActivityStack::default();
    assert!(stack.scores_memory.is_some() && stack.profile_memory.is_some());
    assert!(stack.push(fixture(Kind::Scores)));
    assert!(stack.scores_memory.is_none());
    stack.active_scores().unwrap().search_focus = true;
    assert!(stack.push(fixture(Kind::Settings)));
    assert!(!stack.push(fixture(Kind::Scores)));
    assert!(stack.scores_memory.is_none());
    assert!(stack.pop());
    assert!(!stack.active_scores().unwrap().search_focus);
    assert!(stack.pop());
    assert!(stack.scores_memory.is_some());
    assert!(stack.push(fixture(Kind::Profile)));
    assert!(stack.profile_memory.is_none());
    assert!(stack.push(recorded(7)));
    stack.reset();
    assert!(stack.scores_memory.is_some() && stack.profile_memory.is_some());
    assert_eq!(stack.current(), Kind::Library);
}
#[test]
fn history_commands_do_not_leak_between_activities() {
    use super::super::navigation::controller::NavCommand;
    let mut stack = ActivityStack::default();
    assert!(stack.push(fixture(Kind::Scores)));
    stack.history_nav().0.commands.push_back(NavCommand::Help);
    assert!(stack.push(recorded(7)));
    assert!(stack.history_nav().0.commands.is_empty());
    stack.history_nav().0.commands.push_back(NavCommand::Help);
    assert!(stack.pop());
    let menu = stack.history_nav().0;
    assert!(menu.commands.is_empty() && menu.reveal);
}
