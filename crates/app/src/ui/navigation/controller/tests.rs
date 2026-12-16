use super::*;
use std::cell::Cell;
const TOP: GroupId = GroupId("toolbar");
const LIST: GroupId = GroupId("songs");
const DETAIL: GroupId = GroupId("detail");
const EMPTY: GroupId = GroupId("empty");
fn id(s: &'static str) -> NavId {
    NavId::fixed(s)
}
fn item(
    s: &'static str,
    x: f32,
    y: f32,
    enabled: bool,
    kind: TargetKind,
) -> NavTarget<&'static str> {
    NavTarget {
        id: id(s),
        enabled,
        rect: Some(NavRect {
            min: [x, y],
            max: [x + 10., y + 10.],
        }),
        kind,
        action: s,
    }
}
fn group(g: GroupId, items: Vec<NavTarget<&'static str>>) -> Group<'static, &'static str> {
    Group {
        id: g,
        default: None,
        items: GroupItems::Rows(NavRows {
            rows: items
                .into_iter()
                .map(|item| NavRow { items: vec![item] })
                .collect(),
            vertical: VerticalPolicy::FirstEnabled,
        }),
    }
}
fn ordinary() -> Registry<'static, &'static str> {
    let mut r = Registry::new(Some(LIST));
    r.register(group(
        TOP,
        vec![item("settings", 0., 0., true, TargetKind::Button)],
    ));
    r.register(group(
        EMPTY,
        vec![item("disabled", 0., 15., false, TargetKind::Button)],
    ));
    r.register(group(
        LIST,
        vec![
            item("one", 0., 0., true, TargetKind::RowBody),
            item("two", 0., 20., true, TargetKind::RowBody),
        ],
    ));
    r.register(group(
        DETAIL,
        vec![
            item("play", 15., 0., true, TargetKind::Button),
            item("search", 15., 20., true, TargetKind::Search),
        ],
    ));
    r
}
fn assert_id(f: &NavFrame, s: &'static str) {
    assert_eq!(f.active().unwrap().item, id(s));
}
#[test]
fn default_motion_boundary_and_cycle_memory() {
    let r = ordinary();
    let mut f = NavFrame::default();
    f.reconcile(&r);
    assert_id(&f, "one");
    f.command(&r, NavCommand::Move(Direction::Down));
    assert_id(&f, "two");
    assert_eq!(
        f.command(&r, NavCommand::Move(Direction::Down)),
        Intent::None
    );
    assert_id(&f, "two");
    f.command(&r, NavCommand::CycleGroup(1));
    assert_id(&f, "play");
    f.command(&r, NavCommand::CycleGroup(1));
    assert_id(&f, "settings");
    f.command(&r, NavCommand::CycleGroup(1));
    assert_id(&f, "two");
    f.command(&r, NavCommand::CycleGroup(-1));
    assert_id(&f, "settings");
    f.command(&r, NavCommand::CycleGroup(-1));
    assert_id(&f, "play");
}
#[test]
fn explicit_transfer_and_edit_restore() {
    let r = ordinary();
    let mut f = NavFrame::default();
    f.reconcile(&r);
    f.begin_edit(EditKind::Search);
    f.apply(&r, FocusTransition::Item(id("search")));
    assert_id(&f, "search");
    assert_eq!(f.command(&r, NavCommand::CycleGroup(1)), Intent::None);
    f.finish_edit(&r, FocusTransition::Restore);
    assert_id(&f, "one");
    f.apply(&r, FocusTransition::Item(id("play")));
    assert_eq!(
        f.command(&r, NavCommand::Activate),
        Intent::Activate("play")
    );
    f.apply(&r, FocusTransition::Item(id("search")));
    assert_eq!(
        f.command(&r, NavCommand::Activate),
        Intent::BeginEdit(EditKind::Search, "search")
    );
    f.begin_edit(EditKind::Search);
    f.finish_edit(&r, FocusTransition::Group(LIST));
    assert_id(&f, "one");
    f.apply(&r, FocusTransition::Item(id("play")));
    f.apply(&r, FocusTransition::Restore);
    assert_id(&f, "play");
}
#[test]
fn dynamic_reorder_disable_and_empty() {
    let r = ordinary();
    let mut f = NavFrame::default();
    f.apply(&r, FocusTransition::Item(id("two")));
    let mut r = Registry::new(Some(LIST));
    r.register(group(
        LIST,
        vec![
            item("two", 0., 0., true, TargetKind::RowBody),
            item("one", 0., 20., true, TargetKind::RowBody),
        ],
    ));
    f.reconcile(&r);
    assert_id(&f, "two");
    assert_eq!(f.active().unwrap().slot.row, 0);
    let mut r = Registry::new(Some(LIST));
    r.register(group(
        LIST,
        vec![
            item("two", 0., 0., false, TargetKind::RowBody),
            item("one", 0., 20., true, TargetKind::RowBody),
        ],
    ));
    f.reconcile(&r);
    assert_id(&f, "one");
    let r = Registry::<&str>::new(None);
    assert!(f.reconcile(&r).is_none());
    assert!(f.active().is_none());
}
#[test]
fn mouse_and_exclusive() {
    let r = ordinary();
    let mut f = NavFrame::default();
    f.command(&r, NavCommand::First);
    assert!(f.visible());
    f.mouse_focus(&r, &id("play"));
    assert_id(&f, "play");
    assert!(!f.visible());
    f.command(&r, NavCommand::First);
    assert!(f.is_active(&id("play")));
    f.enter_exclusive(ExclusiveKind::Gameplay);
    assert!(f.active().is_none());
    assert_eq!(f.command(&r, NavCommand::Search), Intent::None);
    assert!(f.reconcile(&r).is_none());
    f.leave_exclusive();
    f.reconcile(&r);
    assert_id(&f, "one");
}
struct Rows {
    calls: Cell<usize>,
}
impl LogicalProvider<usize> for Rows {
    fn rows(&self) -> usize {
        5_438
    }
    fn columns(&self) -> usize {
        2
    }
    fn viewport_rows(&self) -> usize {
        12
    }
    fn target(&self, s: Slot) -> Option<NavTarget<usize>> {
        self.calls.set(self.calls.get() + 1);
        Some(NavTarget {
            id: NavId::dynamic(
                "record",
                [s.row.to_string().into(), s.col.to_string().into()],
            ),
            enabled: s.col == 0 || s.row.is_multiple_of(2),
            rect: None,
            kind: TargetKind::RowBody,
            action: s.row,
        })
    }
    fn locate(&self, id: &NavId) -> Option<Slot> {
        if id.namespace != "record" || id.key.len() != 2 {
            return None;
        }
        Some(Slot {
            row: id.key[0].to_str()?.parse().ok()?,
            col: id.key[1].to_str()?.parse().ok()?,
        })
    }
}
#[test]
fn virtual_table_no_widget_allocation() {
    let rows = Rows {
        calls: Cell::new(0),
    };
    let mut r = Registry::new(Some(LIST));
    r.register(Group {
        id: LIST,
        default: None,
        items: GroupItems::Logical(&rows),
    });
    let mut f = NavFrame::default();
    f.reconcile(&r);
    f.command(&r, NavCommand::Move(Direction::Right));
    f.command(&r, NavCommand::Move(Direction::Down));
    assert_eq!(f.active().unwrap().slot, Slot { row: 2, col: 1 });
    f.command(&r, NavCommand::HalfPage(1));
    assert_eq!(f.active().unwrap().slot, Slot { row: 8, col: 1 });
    f.command(&r, NavCommand::Last);
    assert_eq!(f.active().unwrap().slot, Slot { row: 5437, col: 0 });
    f.command(&r, NavCommand::First);
    assert_eq!(f.active().unwrap().slot, Slot { row: 0, col: 0 });
    assert!(rows.calls.get() < 40);
}
fn row_group(
    rows: Vec<Vec<NavTarget<&'static str>>>,
    vertical: VerticalPolicy,
) -> Registry<'static, &'static str> {
    let mut r = Registry::new(Some(TOP));
    r.register(Group {
        id: TOP,
        default: None,
        items: GroupItems::Rows(NavRows {
            rows: rows.into_iter().map(|items| NavRow { items }).collect(),
            vertical,
        }),
    });
    r
}
fn button(s: &'static str, enabled: bool) -> NavTarget<&'static str> {
    let mut t = item(s, 0., 0., enabled, TargetKind::Button);
    t.rect = None;
    t
}
#[test]
fn structured_motion_first_enabled_and_boundaries() {
    let r = row_group(
        vec![
            vec![button("a1", true), button("a2", true), button("a3", true)],
            vec![],
            vec![button("b0", false), button("b1", true), button("b2", true)],
            vec![button("c0", false)],
            vec![button("d1", true)],
        ],
        VerticalPolicy::FirstEnabled,
    );
    let mut f = NavFrame::default();
    f.apply(&r, FocusTransition::Item(id("a2")));
    f.command(&r, NavCommand::Move(Direction::Right));
    assert_id(&f, "a3");
    assert_eq!(
        f.command(&r, NavCommand::Move(Direction::Right)),
        Intent::None
    );
    f.command(&r, NavCommand::Move(Direction::Left));
    assert_id(&f, "a2");
    assert_eq!(f.command(&r, NavCommand::Move(Direction::Up)), Intent::None);
    assert_id(&f, "a2");
    f.command(&r, NavCommand::Move(Direction::Down));
    assert_id(&f, "b1");
    assert_eq!(
        f.command(&r, NavCommand::Move(Direction::Left)),
        Intent::None
    );
    f.command(&r, NavCommand::Move(Direction::Right));
    assert_id(&f, "b2");
    f.command(&r, NavCommand::Move(Direction::Up));
    assert_id(&f, "a1");
    f.command(&r, NavCommand::Move(Direction::Down));
    f.command(&r, NavCommand::Move(Direction::Down));
    assert_id(&f, "d1");
    assert_eq!(
        f.command(&r, NavCommand::Move(Direction::Down)),
        Intent::None
    );
    f.command(&r, NavCommand::First);
    assert_id(&f, "a1");
    f.command(&r, NavCommand::Last);
    assert_id(&f, "d1");
}
#[test]
fn structured_preserve_column_and_identity() {
    let r = row_group(
        vec![
            vec![button("a1", true), button("a2", true)],
            vec![button("b1", true)],
            vec![button("c1", true), button("c2", true)],
        ],
        VerticalPolicy::PreserveColumn,
    );
    let mut f = NavFrame::default();
    f.apply(&r, FocusTransition::Item(id("a2")));
    f.command(&r, NavCommand::Move(Direction::Down));
    assert_id(&f, "c2");
    let r = row_group(
        vec![
            vec![button("c2", true), button("a1", true)],
            vec![button("a2", true)],
        ],
        VerticalPolicy::FirstEnabled,
    );
    f.reconcile(&r);
    assert_id(&f, "c2");
    assert_eq!(f.active().unwrap().slot, Slot { row: 0, col: 0 });
    let r = row_group(
        vec![
            vec![button("c2", false), button("a1", true)],
            vec![button("a2", true)],
        ],
        VerticalPolicy::FirstEnabled,
    );
    f.reconcile(&r);
    assert_id(&f, "a1");
}
#[test]
fn row_registration_rtl_and_ragged_edges() {
    let mut rows = NavRows::default();
    rows.push_front(button("right", true));
    rows.push_front(button("left", true));
    rows.start_row();
    rows.push(button("end", true));
    let mut r = Registry::new(Some(TOP));
    r.register(Group {
        id: TOP,
        default: None,
        items: GroupItems::Rows(rows),
    });
    let mut f = NavFrame::default();
    f.command(&r, NavCommand::First);
    assert_id(&f, "left");
    f.command(&r, NavCommand::Move(Direction::Right));
    assert_id(&f, "right");
    f.command(&r, NavCommand::Last);
    assert_id(&f, "end");
}
#[test]
fn removed_group_uses_successor() {
    let r = ordinary();
    let mut f = NavFrame::default();
    f.reconcile(&r);
    let mut r = Registry::new(Some(TOP));
    r.register(group(
        TOP,
        vec![item("settings", 0., 0., true, TargetKind::Button)],
    ));
    r.register(group(EMPTY, vec![]));
    r.register(group(
        DETAIL,
        vec![item("play", 0., 0., true, TargetKind::Button)],
    ));
    f.reconcile(&r);
    assert_id(&f, "play");
}
#[test]
fn a_single_group_never_wraps_motion_or_activates_on_tab() {
    let r = row_group(
        vec![vec![button("a", true), button("b", true)]],
        VerticalPolicy::FirstEnabled,
    );
    let mut f = NavFrame::default();
    f.command(&r, NavCommand::Last);
    assert_id(&f, "b");
    for cmd in [
        NavCommand::CycleGroup(1),
        NavCommand::CycleGroup(-1),
        NavCommand::Move(Direction::Right),
        NavCommand::Move(Direction::Down),
    ] {
        assert_eq!(f.command(&r, cmd), Intent::None);
        assert_id(&f, "b");
    }
}
