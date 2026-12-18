//! Library adapter for the shared navigation core. Only ordinary controls are
//! registered by drawing; virtual rows are queried by index/identity on demand.
use super::{
    model::{Preferences, SongRow, Sort},
    navigation::{
        controller::*,
        surface::{GroupSpec, MouseGesture, Surface},
        widgets,
    },
    qds::theme::Theme,
};
use egui_sdl3::egui;
use std::{ffi::OsStr, path::PathBuf};

pub const TOOLBAR: GroupId = GroupId("library.toolbar");
pub const FILTERS: GroupId = GroupId("library.filters");
pub const PACKS: GroupId = GroupId("library.packs");
pub const SONGS: GroupId = GroupId("library.songs");
pub const DETAILS: GroupId = GroupId("library.details");
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Settings,
    Scores,
    Profile,
    Refresh,
    Search,
    Clear,
    Sort,
    Limit,
    Min,
    Max,
    Rate,
    Random,
    Pack(usize),
    Song(usize),
    Play,
    History,
    Replay,
    Chart(String),
    Cmod,
    Xmod,
    Speed,
    Offset,
    ResetOffset,
    Autoplay,
    Favorite,
    Preview,
}
impl Action {
    pub fn fixed(&self) -> NavId {
        NavId::fixed(match self {
            Self::Settings => "lib.settings",
            Self::Scores => "lib.scores",
            Self::Profile => "lib.profile",
            Self::Refresh => "lib.refresh",
            Self::Search => "lib.search",
            Self::Clear => "lib.clear",
            Self::Sort => "lib.sort",
            Self::Limit => "lib.limit",
            Self::Min => "lib.min",
            Self::Max => "lib.max",
            Self::Rate => "lib.rate",
            Self::Random => "lib.random",
            Self::Play => "lib.play",
            Self::History => "lib.history",
            Self::Replay => "lib.replay",
            Self::Cmod => "lib.cmod",
            Self::Xmod => "lib.xmod",
            Self::Speed => "lib.speed",
            Self::Offset => "lib.offset",
            Self::ResetOffset => "lib.reset-offset",
            Self::Autoplay => "lib.autoplay",
            Self::Favorite => "lib.favorite",
            Self::Preview => "lib.preview",
            Self::Pack(_) | Self::Song(_) | Self::Chart(_) => {
                unreachable!("dynamic target requires stable identity")
            }
        })
    }
}
pub const SCOPES: [(&str, &str); 3] = [
    ("", "All songs"),
    ("favorites", "Favorites"),
    ("recent", "Recently played"),
];
pub fn pack_id(packs: &[(PathBuf, String)], row: usize) -> Option<NavId> {
    if row < SCOPES.len() {
        return Some(NavId::dynamic("lib.scope", [SCOPES[row].0.into()]));
    }
    let (root, pack) = packs.get(row - SCOPES.len())?;
    Some(NavId::dynamic(
        "lib.pack",
        [root.as_os_str().to_owned(), pack.as_str().into()],
    ))
}
pub fn song_id(row: &SongRow) -> NavId {
    NavId::dynamic(
        "lib.song",
        [
            row.key.0.as_os_str().to_owned(),
            row.key.1.as_str().into(),
            row.key.2.as_str().into(),
        ],
    )
}
pub fn chart_id(id: &str) -> NavId {
    NavId::dynamic("lib.chart", [id.into()])
}
pub fn selected_pack(packs: &[(PathBuf, String)], p: &Preferences) -> usize {
    if p.pack.is_empty() {
        return SCOPES.iter().position(|(s, _)| *s == p.scope).unwrap_or(0);
    }
    packs
        .iter()
        .position(|(r, s)| s == &p.pack && p.root.as_ref() == Some(r))
        .map(|i| i + SCOPES.len())
        .unwrap_or(0)
}
pub struct Packs<'a> {
    pub rows: &'a [(PathBuf, String)],
    pub viewport: usize,
}
impl LogicalProvider<Action> for Packs<'_> {
    fn rows(&self) -> usize {
        self.rows.len() + SCOPES.len()
    }
    fn columns(&self) -> usize {
        1
    }
    fn target(&self, s: Slot) -> Option<NavTarget<Action>> {
        if s.col != 0 {
            return None;
        }
        Some(NavTarget {
            id: pack_id(self.rows, s.row)?,
            enabled: true,
            rect: None,
            kind: TargetKind::Select,
            action: Action::Pack(s.row),
        })
    }
    fn locate(&self, id: &NavId) -> Option<Slot> {
        SCOPES
            .iter()
            .position(|(s, _)| id.matches("lib.scope", &[OsStr::new(s)]))
            .or_else(|| {
                self.rows
                    .iter()
                    .position(|(r, p)| id.matches("lib.pack", &[r.as_os_str(), OsStr::new(p)]))
                    .map(|i| i + SCOPES.len())
            })
            .map(|row| Slot { row, col: 0 })
    }
    fn viewport_rows(&self) -> usize {
        self.viewport
    }
}
pub struct Songs<'a> {
    pub rows: &'a [SongRow],
    pub viewport: usize,
}
impl LogicalProvider<Action> for Songs<'_> {
    fn rows(&self) -> usize {
        self.rows.len()
    }
    fn columns(&self) -> usize {
        1
    }
    fn target(&self, s: Slot) -> Option<NavTarget<Action>> {
        if s.col != 0 {
            return None;
        }
        Some(NavTarget {
            id: song_id(self.rows.get(s.row)?),
            enabled: true,
            rect: None,
            kind: TargetKind::RowBody,
            action: Action::Song(s.row),
        })
    }
    fn locate(&self, id: &NavId) -> Option<Slot> {
        self.rows
            .iter()
            .position(|r| {
                id.matches(
                    "lib.song",
                    &[
                        r.key.0.as_os_str(),
                        OsStr::new(&r.key.1),
                        OsStr::new(&r.key.2),
                    ],
                )
            })
            .map(|row| Slot { row, col: 0 })
    }
    fn viewport_rows(&self) -> usize {
        self.viewport
    }
}
#[derive(Clone, Debug)]
pub enum Edit {
    Search,
    Slider {
        action: Action,
        old: f32,
        other: f32,
    },
    Sort {
        old: Sort,
        draft: Sort,
    },
    Number {
        key: String,
        old: f64,
        draft: String,
        request: bool,
    },
}
#[derive(Default)]
pub struct UiState {
    surface: Surface<Action>,
    pub reveal: bool,
    pub edit: Option<Edit>,
    pub native_focus: Option<egui::Id>,
    pub release_focus: Option<egui::Id>,
    pub pack_scroll: Option<f32>,
    pub pack_viewport: usize,
    pub song_viewport: usize,
}
impl UiState {
    pub fn begin_draw(&mut self) {
        self.surface.begin();
    }
    pub fn take_mouse(&mut self) -> Option<NavId> {
        self.surface.take_mouse()
    }
    pub fn registry<'a>(
        &self,
        packs: &'a Packs<'a>,
        songs: &'a Songs<'a>,
        p: &Preferences,
        cursor: usize,
    ) -> Registry<'a, Action> {
        self.surface.registry(
            SONGS,
            [
                GroupSpec {
                    id: TOOLBAR,
                    default: None,
                    logical: None,
                    include_empty: true,
                },
                GroupSpec {
                    id: FILTERS,
                    default: None,
                    logical: None,
                    include_empty: true,
                },
                GroupSpec {
                    id: PACKS,
                    default: pack_id(packs.rows, selected_pack(packs.rows, p)),
                    logical: Some(packs),
                    include_empty: true,
                },
                GroupSpec {
                    id: SONGS,
                    default: songs.rows.get(cursor).map(song_id),
                    logical: Some(songs),
                    include_empty: true,
                },
                GroupSpec {
                    id: DETAILS,
                    default: Some(Action::Play.fixed()),
                    logical: None,
                    include_empty: true,
                },
            ],
        )
    }
    pub fn start_row(&mut self, group: GroupId) {
        self.surface.row(group);
    }
    /// Library dispatches edits/clicks itself, but shares registration and mouse observation.
    pub fn track(
        &mut self,
        frame: &mut NavFrame,
        ui: &egui::Ui,
        t: &Theme,
        group: GroupId,
        id: NavId,
        action: Action,
        kind: TargetKind,
        response: &egui::Response,
    ) {
        let gesture =
            self.surface
                .track(group, id.clone(), kind, action, response, group == TOOLBAR);
        if gesture != MouseGesture::None {
            frame.hide();
        }
        widgets::paint_cursor(ui, frame, &id, response.rect, t);
        if group == DETAILS && self.reveal && frame.is_active(&id) {
            response.scroll_to_me(None);
        }
    }
    pub fn row(
        &mut self,
        frame: &mut NavFrame,
        ui: &egui::Ui,
        t: &Theme,
        id: &NavId,
        response: &egui::Response,
    ) {
        if self.surface.observe(id, response) != MouseGesture::None {
            frame.hide();
        }
        widgets::paint_cursor(ui, frame, id, response.rect, t);
    }
}
pub fn next_sort(sort: Sort, d: i8) -> Sort {
    let all = [Sort::Relevance, Sort::Title, Sort::Msd, Sort::Recent];
    let i = all.iter().position(|s| *s == sort).unwrap_or(0);
    all[i.saturating_add_signed(d as isize).min(all.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::super::model::SongKey;
    use super::*;
    #[test]
    fn logical_identity_and_collections() {
        let packs = vec![("/a".into(), "P".into()), ("/b".into(), "P".into())];
        let p = Packs {
            rows: &packs,
            viewport: 8,
        };
        assert_eq!(p.rows(), 5);
        assert_ne!(pack_id(&packs, 3), pack_id(&packs, 4));
        assert_eq!(
            p.locate(&pack_id(&packs, 4).unwrap()),
            Some(Slot { row: 4, col: 0 })
        );
        assert_eq!(
            p.locate(&pack_id(&packs, 1).unwrap()),
            Some(Slot { row: 1, col: 0 })
        );
    }
    #[test]
    fn song_identity_survives_order_change() {
        let make = |s: &str| SongRow {
            key: SongKey("/a".into(), "p".into(), s.into()),
            charts: vec![0],
            score: 0,
        };
        let a = make("a");
        let id = song_id(&a);
        let rows = [make("b"), a];
        let p = Songs {
            rows: &rows,
            viewport: 10,
        };
        assert_eq!(p.locate(&id), Some(Slot { row: 1, col: 0 }));
        assert_eq!(p.viewport_rows(), 10);
    }
    #[test]
    fn library_group_cycle_and_search_transition() {
        let rows = (0..30)
            .map(|i| SongRow {
                key: SongKey("/a".into(), "p".into(), format!("song{i}")),
                charts: vec![i],
                score: 0,
            })
            .collect::<Vec<_>>();
        let songs = Songs {
            rows: &rows,
            viewport: 10,
        };
        let packs = Packs {
            rows: &[],
            viewport: 5,
        };
        let p = Preferences::default();
        let target = |action: Action, kind| NavTarget {
            id: action.fixed(),
            enabled: true,
            rect: None,
            kind,
            action,
        };
        let mut ui = UiState::default();
        ui.surface
            .rows(TOOLBAR)
            .push(target(Action::Settings, TargetKind::Button));
        ui.surface
            .rows(FILTERS)
            .push(target(Action::Search, TargetKind::Search));
        ui.surface
            .rows(DETAILS)
            .push(target(Action::Play, TargetKind::Button));
        let r = ui.registry(&packs, &songs, &p, 12);
        let mut frame = NavFrame::default();
        frame.reconcile(&r);
        assert_eq!(frame.active().unwrap().group, SONGS);
        assert_eq!(frame.active().unwrap().slot.row, 12);
        frame.command(&r, NavCommand::HalfPage(1));
        assert_eq!(frame.active().unwrap().slot.row, 17);
        frame.command(&r, NavCommand::CycleGroup(1));
        assert_eq!(frame.active().unwrap().group, DETAILS);
        frame.command(&r, NavCommand::CycleGroup(1));
        assert_eq!(frame.active().unwrap().group, TOOLBAR);
        frame.command(&r, NavCommand::CycleGroup(-1));
        frame.command(&r, NavCommand::CycleGroup(-1));
        assert_eq!(frame.active().unwrap().slot.row, 17);
        frame.command(&r, NavCommand::Last);
        frame.command(&r, NavCommand::Move(Direction::Down));
        assert_eq!(frame.active().unwrap().group, SONGS);
        assert_eq!(frame.active().unwrap().slot.row, 29);
        frame.begin_edit(EditKind::Search);
        frame.apply(&r, FocusTransition::Item(Action::Search.fixed()));
        assert_eq!(frame.active().unwrap().group, FILTERS);
        assert_eq!(frame.command(&r, NavCommand::CycleGroup(1)), Intent::None);
        frame.finish_edit(&r, FocusTransition::Restore);
        assert_eq!(frame.active().unwrap().slot.row, 29);
        frame.begin_edit(EditKind::Search);
        frame.apply(&r, FocusTransition::Item(Action::Search.fixed()));
        frame.finish_edit(&r, FocusTransition::Item(song_id(&rows[0])));
        assert_eq!(frame.active().unwrap().group, SONGS);
        assert_eq!(frame.active().unwrap().slot.row, 0);
    }
    #[test]
    fn library_declared_rows_skip_disabled_and_reset_column() {
        let prefs = Preferences::default();
        let packs = Packs {
            rows: &[],
            viewport: 5,
        };
        let songs = Songs {
            rows: &[],
            viewport: 5,
        };
        let target = |action: Action, enabled| NavTarget {
            id: action.fixed(),
            enabled,
            rect: None,
            kind: TargetKind::Button,
            action,
        };
        let mut ui = UiState::default();
        ui.start_row(TOOLBAR);
        for a in [
            Action::Settings,
            Action::Profile,
            Action::Scores,
            Action::Refresh,
        ] {
            ui.surface.rows(TOOLBAR).push_front(target(a, true));
        }
        ui.start_row(FILTERS);
        for a in [Action::Search, Action::Clear, Action::Sort] {
            ui.surface.rows(FILTERS).push(target(a, true));
        }
        ui.start_row(FILTERS);
        for (a, e) in [
            (Action::Limit, true),
            (Action::Min, false),
            (Action::Max, false),
            (Action::Rate, true),
            (Action::Random, true),
        ] {
            ui.surface.rows(FILTERS).push(target(a, e));
        }
        ui.start_row(DETAILS);
        ui.surface.rows(DETAILS).push(target(Action::Play, true));
        ui.start_row(DETAILS);
        ui.surface
            .rows(DETAILS)
            .push(target(Action::History, false));
        ui.surface.rows(DETAILS).push(target(Action::Replay, false));
        ui.start_row(DETAILS);
        ui.surface.rows(DETAILS).push(target(Action::Cmod, true));
        ui.surface.rows(DETAILS).push(target(Action::Xmod, true));
        let r = ui.registry(&packs, &songs, &prefs, 0);
        let mut f = NavFrame::default();
        f.apply(&r, FocusTransition::Group(TOOLBAR));
        assert_eq!(f.active().unwrap().item, Action::Refresh.fixed());
        f.command(&r, NavCommand::Move(Direction::Right));
        assert_eq!(f.active().unwrap().item, Action::Scores.fixed());
        f.command(&r, NavCommand::Move(Direction::Right));
        assert_eq!(f.active().unwrap().item, Action::Profile.fixed());
        f.apply(&r, FocusTransition::Item(Action::Sort.fixed()));
        f.command(&r, NavCommand::Move(Direction::Down));
        assert_eq!(f.active().unwrap().item, Action::Limit.fixed());
        f.command(&r, NavCommand::Move(Direction::Right));
        assert_eq!(f.active().unwrap().item, Action::Rate.fixed());
        f.command(&r, NavCommand::Move(Direction::Up));
        assert_eq!(f.active().unwrap().item, Action::Search.fixed());
        f.apply(&r, FocusTransition::Group(DETAILS));
        f.command(&r, NavCommand::Move(Direction::Down));
        assert_eq!(f.active().unwrap().item, Action::Cmod.fixed());
        f.command(&r, NavCommand::Move(Direction::Right));
        assert_eq!(f.active().unwrap().item, Action::Xmod.fixed());
        f.command(&r, NavCommand::CycleGroup(1));
        f.command(&r, NavCommand::CycleGroup(-1));
        assert_eq!(f.active().unwrap().item, Action::Xmod.fixed());
    }
    #[test]
    fn empty_library_skips_songs_and_details() {
        let p = Preferences::default();
        let packs = Packs {
            rows: &[],
            viewport: 2,
        };
        let songs = Songs {
            rows: &[],
            viewport: 2,
        };
        let ui = UiState::default();
        let r = ui.registry(&packs, &songs, &p, 0);
        let mut f = NavFrame::default();
        f.reconcile(&r);
        assert_eq!(f.active().unwrap().group, PACKS);
        f.command(&r, NavCommand::CycleGroup(1));
        assert_eq!(f.active().unwrap().group, PACKS);
    }
    #[test]
    fn sort_adjustment_clamps() {
        assert_eq!(next_sort(Sort::Relevance, -1), Sort::Relevance);
        assert_eq!(next_sort(Sort::Recent, 1), Sort::Recent);
        assert_eq!(next_sort(Sort::Title, 1), Sort::Msd);
    }
}
