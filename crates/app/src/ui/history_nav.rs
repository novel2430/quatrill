//! Shared virtual history navigation; only visible widgets are painted.
use super::{
    navigation::{controller::*, menu::Menu, widgets},
    qds::theme::Theme,
    scores::{Action, playable},
};
use crate::scores::HistoryRecord;
use egui_sdl3::egui;
use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
};

pub type HistoryMenu = Menu<Action>;
pub fn body_id(r: &HistoryRecord, songs: bool) -> NavId {
    if songs {
        NavId::dynamic("history.song", [OsString::from(r.chart_id.as_str())])
    } else {
        NavId::dynamic("history.score", [OsString::from(r.id.to_string())])
    }
}
pub fn replay_id(r: &HistoryRecord) -> NavId {
    NavId::dynamic("history.replay", [OsString::from(r.id.to_string())])
}
pub fn rate_id(rate: Option<i64>) -> NavId {
    NavId::dynamic(
        "history.rate",
        [OsString::from(
            rate.map(|r| r.to_string()).unwrap_or_else(|| "all".into()),
        )],
    )
}
pub struct Rows<'a> {
    pub records: &'a [&'a HistoryRecord],
    pub songs: bool,
    pub available: &'a HashSet<String>,
    pub viewport: usize,
}
impl LogicalProvider<Action> for Rows<'_> {
    fn rows(&self) -> usize {
        self.records.len()
    }
    fn columns(&self) -> usize {
        if self.songs { 1 } else { 2 }
    }
    fn target(&self, s: Slot) -> Option<NavTarget<Action>> {
        let r = *self.records.get(s.row)?;
        let (id, kind, enabled, action) = match s.col {
            0 => (
                body_id(r, self.songs),
                TargetKind::RowBody,
                true,
                if self.songs {
                    Action::Chart(r.chart_id.clone(), r.rate)
                } else {
                    Action::Details(r.id)
                },
            ),
            1 if !self.songs => (
                replay_id(r),
                TargetKind::RowAction,
                playable(r, self.available),
                Action::Replay(r.id, r.chart_id.clone(), r.rate),
            ),
            _ => return None,
        };
        Some(NavTarget {
            id,
            kind,
            enabled,
            rect: None,
            action,
        })
    }
    fn locate(&self, id: &NavId) -> Option<Slot> {
        if self.songs {
            let key = id.single_key("history.song")?;
            return self
                .records
                .iter()
                .position(|r| OsStr::new(&r.chart_id) == key)
                .map(|row| Slot { row, col: 0 });
        }
        // Decode once instead of allocating a pair of IDs for every scanned record.
        let (key, col) = if let Some(k) = id.single_key("history.score") {
            (k, 0)
        } else {
            (id.single_key("history.replay")?, 1)
        };
        let key = key.to_str()?;
        let score = key.parse::<i64>().ok()?;
        if score.to_string() != key {
            return None;
        }
        self.records
            .iter()
            .position(|r| r.id == score)
            .map(|row| Slot { row, col })
    }
    fn viewport_rows(&self) -> usize {
        self.viewport
    }
}
pub fn paint_row(
    ui: &egui::Ui,
    t: &Theme,
    frame: &NavFrame,
    r: &HistoryRecord,
    songs: bool,
    body: egui::Rect,
    replay: Option<egui::Rect>,
) {
    widgets::paint_cursor(ui, frame, &body_id(r, songs), body, t);
    if let Some(rect) = replay {
        widgets::paint_cursor(ui, frame, &replay_id(r), rect.shrink(3.0), t);
    }
}
/// Resolve shared history actions, leaving business and page transitions to the caller.
pub fn action(intent: Intent<Action>) -> Option<Action> {
    match intent {
        Intent::Activate(a) | Intent::BeginEdit(_, a) => Some(a),
        Intent::Back => Some(Action::Back),
        Intent::Search => Some(Action::Search),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn record(id: i64, chart: &str, legal: bool) -> HistoryRecord {
        HistoryRecord {
            id,
            chart_id: chart.into(),
            rate_key: 1000,
            rate: 1.0,
            played_at: id,
            date: "test".into(),
            engine_version: if legal {
                crate::scores::ENGINE_VERSION.into()
            } else {
                "old".into()
            },
            title: "Song".into(),
            artist: "Artist".into(),
            difficulty: "Hard".into(),
            accuracy: 90.0,
            grade: "A".into(),
            combo: 20,
            msd: None,
        }
    }
    #[test]
    fn table_motion_skips_unavailable_replay_and_preserves_column() {
        let a = record(1, "a", true);
        let b = record(2, "b", false);
        let c = record(3, "c", true);
        let available = HashSet::from(["a".into(), "b".into(), "c".into()]);
        let records = [&a, &b, &c];
        let rows = Rows {
            records: &records,
            songs: false,
            available: &available,
            viewport: 2,
        };
        let mut registry = Registry::new(Some(super::super::navigation::menu::LIST));
        registry.register(Group {
            id: super::super::navigation::menu::LIST,
            default: None,
            items: GroupItems::Logical(&rows),
        });
        let mut frame = NavFrame::default();
        frame.command(&registry, NavCommand::Move(Direction::Right));
        assert_eq!(frame.active().unwrap().item, replay_id(&a));
        frame.command(&registry, NavCommand::Move(Direction::Down));
        assert_eq!(frame.active().unwrap().item, replay_id(&c));
        frame.command(&registry, NavCommand::Move(Direction::Left));
        assert_eq!(frame.active().unwrap().item, body_id(&c, false));
        frame.command(&registry, NavCommand::Move(Direction::Up));
        assert_eq!(frame.active().unwrap().item, body_id(&b, false));
    }
    #[test]
    fn songs_identity_survives_latest_record_change_and_has_no_replay_column() {
        let a = record(1, "a", true);
        let b = record(2, "a", true);
        let available = HashSet::from(["a".into()]);
        let records = [&b];
        let rows = Rows {
            records: &records,
            songs: true,
            available: &available,
            viewport: 1,
        };
        assert_eq!(
            rows.locate(&body_id(&a, true)),
            Some(Slot { row: 0, col: 0 })
        );
        assert_eq!(rows.columns(), 1);
        assert!(rows.target(Slot { row: 0, col: 1 }).is_none());
    }
    #[test]
    fn lookup_decodes_stable_ids_and_rejects_wrong_namespaces() {
        let a = record(17, "a", true);
        let b = record(99, "b", true);
        let available = HashSet::from(["a".into(), "b".into()]);
        let records = [&b, &a];
        let rows = Rows {
            records: &records,
            songs: false,
            available: &available,
            viewport: 2,
        };
        assert_eq!(
            rows.locate(&body_id(&a, false)),
            Some(Slot { row: 1, col: 0 })
        );
        assert_eq!(rows.locate(&replay_id(&b)), Some(Slot { row: 0, col: 1 }));
        for bad in [
            NavId::fixed("history.score"),
            NavId::dynamic("history.score", ["017".into()]),
            NavId::dynamic("history.score", ["99".into(), "x".into()]),
            body_id(&a, true),
        ] {
            assert_eq!(rows.locate(&bad), None);
        }
        let rows = Rows {
            songs: true,
            ..rows
        };
        assert_eq!(
            rows.locate(&body_id(&a, true)),
            Some(Slot { row: 1, col: 0 })
        );
        assert_eq!(rows.locate(&replay_id(&b)), None);
    }
}
