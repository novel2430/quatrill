//! UI-independent navigation: declared rows define motion; stable IDs define identity.
//! A registry is a short-lived view of the current page, not persisted state.
use std::{collections::HashMap, ffi::OsString};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GroupId(pub &'static str);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NavId {
    namespace: &'static str,
    key: Vec<OsString>,
}
impl NavId {
    pub fn fixed(namespace: &'static str) -> Self {
        Self {
            namespace,
            key: Vec::new(),
        }
    }
    pub fn matches(&self, namespace: &str, parts: &[&std::ffi::OsStr]) -> bool {
        self.namespace == namespace
            && self.key.len() == parts.len()
            && self.key.iter().zip(parts).all(|(a, b)| a.as_os_str() == *b)
    }
    /// Borrow a scalar identity without allocating a temporary NavId per row.
    pub fn single_key(&self, namespace: &str) -> Option<&std::ffi::OsStr> {
        if self.namespace == namespace && self.key.len() == 1 {
            Some(self.key[0].as_os_str())
        } else {
            None
        }
    }
    /// Structured identity preserves path boundaries and non-UTF8 filenames.
    pub fn dynamic(namespace: &'static str, key: impl IntoIterator<Item = OsString>) -> Self {
        Self {
            namespace,
            key: key.into_iter().collect(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKind {
    Search,
    Text,
    Number,
    Adjustment,
    Popup,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExclusiveKind {
    Gameplay,
    Calibration,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    #[default]
    Normal,
    Edit(EditKind),
    Exclusive(ExclusiveKind),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavCommand {
    Move(Direction),
    First,
    Last,
    HalfPage(i8),
    CycleGroup(i8),
    Activate,
    Back,
    Search,
    Help,
    Favorite,
    Random,
    RateStep(i8),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    Button,
    Toggle,
    Select,
    Text,
    Search,
    Number,
    Slider,
    Popup,
    RowBody,
    RowAction,
}
impl TargetKind {
    pub fn edit(self) -> Option<EditKind> {
        match self {
            Self::Text => Some(EditKind::Text),
            Self::Search => Some(EditKind::Search),
            Self::Number => Some(EditKind::Number),
            Self::Slider => Some(EditKind::Adjustment),
            Self::Popup => Some(EditKind::Popup),
            _ => None,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavRect {
    pub min: [f32; 2],
    pub max: [f32; 2],
}
#[derive(Clone, Debug)]
pub struct NavTarget<A> {
    pub id: NavId,
    pub enabled: bool,
    pub rect: Option<NavRect>,
    pub kind: TargetKind,
    pub action: A,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub row: usize,
    pub col: usize,
}

/// A provider may borrow a screen's already-filtered rows. No widget or target
/// allocation for the whole list is required. `locate` should use the screen's
/// existing identity/index mapping when possible. `target` returns None for holes.
pub trait LogicalProvider<A> {
    fn rows(&self) -> usize;
    fn columns(&self) -> usize;
    fn target(&self, slot: Slot) -> Option<NavTarget<A>>;
    fn locate(&self, id: &NavId) -> Option<Slot>;
    fn viewport_rows(&self) -> usize;
}

/// Vertical motion either starts at the next row's first enabled item or
/// stays in the same column (skipping rows without a legal item in that column).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VerticalPolicy {
    #[default]
    FirstEnabled,
    PreserveColumn,
}

#[derive(Clone, Debug)]
pub struct NavRow<A> {
    pub items: Vec<NavTarget<A>>,
}
#[derive(Clone, Debug)]
pub struct NavRows<A> {
    pub rows: Vec<NavRow<A>>,
    pub vertical: VerticalPolicy,
}
impl<A> Default for NavRows<A> {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            vertical: VerticalPolicy::FirstEnabled,
        }
    }
}
impl<A> NavRows<A> {
    pub fn new(vertical: VerticalPolicy) -> Self {
        Self {
            vertical,
            ..Self::default()
        }
    }
    /// Start a declared logical row, even if all its controls are absent.
    pub fn start_row(&mut self) {
        self.rows.push(NavRow { items: Vec::new() });
    }
    pub fn push(&mut self, target: NavTarget<A>) {
        if self.rows.is_empty() {
            self.start_row();
        }
        self.rows.last_mut().unwrap().items.push(target);
    }
    /// For right-to-left widget registration, preserve visual left-to-right order.
    pub fn push_front(&mut self, target: NavTarget<A>) {
        if self.rows.is_empty() {
            self.start_row();
        }
        self.rows.last_mut().unwrap().items.insert(0, target);
    }
}

pub enum GroupItems<'a, A> {
    Rows(NavRows<A>),
    Logical(&'a dyn LogicalProvider<A>),
}
pub struct Group<'a, A> {
    pub id: GroupId,
    pub default: Option<NavId>,
    pub items: GroupItems<'a, A>,
}
impl<A: Clone> Group<'_, A> {
    fn shape(&self) -> (usize, usize) {
        match &self.items {
            GroupItems::Rows(v) => (
                v.rows.len(),
                v.rows.iter().map(|r| r.items.len()).max().unwrap_or(0),
            ),
            GroupItems::Logical(p) => (p.rows(), p.columns()),
        }
    }
    fn target(&self, s: Slot) -> Option<NavTarget<A>> {
        match &self.items {
            GroupItems::Rows(v) => v.rows.get(s.row)?.items.get(s.col).cloned(),
            GroupItems::Logical(p) => {
                if s.row < p.rows() && s.col < p.columns() {
                    p.target(s)
                } else {
                    None
                }
            }
        }
    }
    fn legal(&self, s: Slot) -> Option<NavTarget<A>> {
        self.target(s).filter(|t| t.enabled)
    }
    fn locate(&self, id: &NavId) -> Option<Slot> {
        let s = match &self.items {
            GroupItems::Rows(v) => v.rows.iter().enumerate().find_map(|(row, r)| {
                r.items
                    .iter()
                    .position(|t| &t.id == id)
                    .map(|col| Slot { row, col })
            })?,
            GroupItems::Logical(p) => p.locate(id)?,
        };
        self.legal(s).filter(|t| &t.id == id).map(|_| s)
    }
    fn edge(&self, last: bool) -> Option<Slot> {
        let (rows, cols) = self.shape();
        for n in 0..rows {
            let row = if last { rows - 1 - n } else { n };
            for c in 0..cols {
                let s = Slot {
                    row,
                    col: if last { cols - 1 - c } else { c },
                };
                if self.legal(s).is_some() {
                    return Some(s);
                }
            }
        }
        None
    }
    fn nearest(&self, old: Slot) -> Option<Slot> {
        let (rows, cols) = self.shape();
        if rows == 0 || cols == 0 {
            return None;
        }
        let row = old.row.min(rows - 1);
        let col = old.col.min(cols - 1);
        for d in 0..rows {
            for r in [
                row.checked_add(d).filter(|r| *r < rows),
                if d == 0 { None } else { row.checked_sub(d) },
            ]
            .into_iter()
            .flatten()
            {
                let s = Slot { row: r, col };
                if self.legal(s).is_some() {
                    return Some(s);
                }
                for c in 0..cols {
                    let s = Slot { row: r, col: c };
                    if self.legal(s).is_some() {
                        return Some(s);
                    }
                }
            }
        }
        None
    }
    fn default_slot(&self) -> Option<Slot> {
        self.default
            .as_ref()
            .and_then(|id| self.locate(id))
            .or_else(|| self.edge(false))
    }
    fn step(&self, s: Slot, dir: Direction) -> Option<Slot> {
        let (rows, cols) = self.shape();
        let vertical = match &self.items {
            GroupItems::Rows(v) => v.vertical,
            GroupItems::Logical(_) => VerticalPolicy::PreserveColumn,
        };
        match dir {
            Direction::Left | Direction::Right => {
                let delta = if dir == Direction::Left { -1 } else { 1 };
                let mut col = s.col;
                while let Some(n) = col.checked_add_signed(delta).filter(|n| *n < cols) {
                    col = n;
                    let candidate = Slot { col, ..s };
                    if self.legal(candidate).is_some() {
                        return Some(candidate);
                    }
                }
            }
            Direction::Up | Direction::Down => {
                let delta = if dir == Direction::Up { -1 } else { 1 };
                let mut row = s.row;
                while let Some(n) = row.checked_add_signed(delta).filter(|n| *n < rows) {
                    row = n;
                    let candidate = match vertical {
                        VerticalPolicy::FirstEnabled => (0..cols)
                            .map(|col| Slot { row, col })
                            .find(|s| self.legal(*s).is_some()),
                        VerticalPolicy::PreserveColumn => {
                            let candidate = Slot { row, ..s };
                            self.legal(candidate).map(|_| candidate)
                        }
                    };
                    if candidate.is_some() {
                        return candidate;
                    }
                }
            }
        }
        None
    }
    fn half_page(&self, s: Slot, delta: i8) -> Option<Slot> {
        if delta == 0 {
            return None;
        }
        match &self.items {
            GroupItems::Logical(p) => {
                let (rows, _) = self.shape();
                if rows == 0 {
                    return None;
                }
                let step = (p.viewport_rows() / 2).max(1);
                let row = if delta > 0 {
                    s.row.saturating_add(step).min(rows - 1)
                } else {
                    s.row.saturating_sub(step)
                };
                // Skip holes in requested direction, then clamp to last reachable item.
                let legal = |row| {
                    let slot = Slot { row, ..s };
                    self.legal(slot).map(|_| slot)
                };
                if delta > 0 {
                    (row..rows)
                        .find_map(legal)
                        .or_else(|| (s.row..row).rev().find_map(legal))
                } else {
                    (0..=row)
                        .rev()
                        .find_map(legal)
                        .or_else(|| (row + 1..=s.row).find_map(legal))
                }
            }
            GroupItems::Rows(_) => None,
        }
    }
}

pub struct Registry<'a, A> {
    groups: Vec<Group<'a, A>>,
    default: Option<GroupId>,
}
impl<'a, A: Clone> Registry<'a, A> {
    pub fn new(default: Option<GroupId>) -> Self {
        Self {
            groups: Vec::new(),
            default,
        }
    }
    /// Registration order is Tab order. A group must be registered exactly once.
    pub fn register(&mut self, group: Group<'a, A>) {
        assert!(
            !self.groups.iter().any(|g| g.id == group.id),
            "duplicate navigation group"
        );
        self.groups.push(group);
    }
    fn group(&self, id: GroupId) -> Option<&Group<'a, A>> {
        self.groups.iter().find(|g| g.id == id)
    }
    pub fn has_item(&self, id: &NavId) -> bool {
        self.find(id).is_some()
    }
    fn find(&self, id: &NavId) -> Option<(GroupId, Slot)> {
        self.groups
            .iter()
            .find_map(|g| g.locate(id).map(|s| (g.id, s)))
    }
    fn first(&self) -> Option<(GroupId, Slot)> {
        self.default
            .and_then(|id| self.group(id))
            .and_then(|g| g.default_slot().map(|s| (g.id, s)))
            .or_else(|| {
                self.groups
                    .iter()
                    .find_map(|g| g.default_slot().map(|s| (g.id, s)))
            })
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Focus {
    pub group: GroupId,
    pub item: NavId,
    pub slot: Slot,
    group_index: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FocusTransition {
    Stay,
    Group(GroupId),
    Item(NavId),
    Restore,
    PageDefault,
    None,
}
/// `P` is owned by the caller (e.g. an Activity destination or session launch).
/// Failed business actions should return Stay or no outcome; resolve after mutation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionOutcome<P> {
    pub page: P,
    pub focus: FocusTransition,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent<A> {
    None,
    FocusChanged(Focus),
    Activate(A),
    BeginEdit(EditKind, A),
    Back,
    Search,
    Help,
    Favorite,
    Random,
    RateStep(i8),
}

#[derive(Default)]
pub struct NavFrame {
    active: Option<Focus>,
    memory: HashMap<GroupId, Focus>,
    origin: Option<Focus>,
    mode: InputMode,
    visible: bool,
}
impl NavFrame {
    pub fn active(&self) -> Option<&Focus> {
        self.active.as_ref()
    }
    pub fn mode(&self) -> InputMode {
        self.mode
    }
    pub fn edit_origin(&self) -> Option<&Focus> {
        self.origin.as_ref()
    }
    pub fn visible(&self) -> bool {
        self.visible && !matches!(self.mode, InputMode::Exclusive(_))
    }
    pub fn hide(&mut self) {
        self.visible = false;
    }
    pub fn show(&mut self) {
        self.visible = true;
    }
    pub fn is_active(&self, id: &NavId) -> bool {
        self.visible() && self.active.as_ref().is_some_and(|f| &f.item == id)
    }
    /// Call before transferring to a search field or popup to remember its opener.
    pub fn begin_edit(&mut self, kind: EditKind) {
        if self.mode == InputMode::Normal {
            self.origin = self.active.clone();
            self.mode = InputMode::Edit(kind);
        }
    }
    pub fn finish_edit<A: Clone>(
        &mut self,
        r: &Registry<'_, A>,
        transition: FocusTransition,
    ) -> Option<Focus> {
        if !matches!(self.mode, InputMode::Edit(_)) {
            return None;
        }
        self.mode = InputMode::Normal;
        let f = self.apply(r, transition);
        self.origin = None;
        f
    }
    /// Page switches cannot leave a stale native editor or pending edit origin.
    pub fn reset_input(&mut self) {
        self.mode = InputMode::Normal;
        self.origin = None;
    }
    pub fn enter_exclusive(&mut self, kind: ExclusiveKind) {
        self.active = None;
        self.origin = None;
        self.mode = InputMode::Exclusive(kind);
        self.hide();
    }
    pub fn leave_exclusive(&mut self) {
        if matches!(self.mode, InputMode::Exclusive(_)) {
            self.reset_input();
        }
    }
    fn set<A: Clone>(&mut self, r: &Registry<'_, A>, id: GroupId, s: Slot) -> Option<Focus> {
        let group_index = r.groups.iter().position(|g| g.id == id)?;
        let item = r.groups[group_index].legal(s)?.id;
        let f = Focus {
            group: id,
            item,
            slot: s,
            group_index,
        };
        self.memory.insert(id, f.clone());
        self.active = Some(f.clone());
        Some(f)
    }
    fn remembered<A: Clone>(&self, g: &Group<'_, A>) -> Option<Slot> {
        self.memory
            .get(&g.id)
            .and_then(|f| g.locate(&f.item).or_else(|| g.nearest(f.slot)))
            .or_else(|| g.default_slot())
    }
    fn cycle<A: Clone>(&mut self, r: &Registry<'_, A>, from: GroupId, delta: i8) -> Option<Focus> {
        let n = r.groups.len();
        if n == 0 || delta == 0 {
            return None;
        }
        let start = r.groups.iter().position(|g| g.id == from)?;
        for step in 1..=n {
            let i = if delta > 0 {
                (start + step) % n
            } else {
                (start + n - step) % n
            };
            let g = &r.groups[i];
            if let Some(s) = self.remembered(g) {
                return self.set(r, g.id, s);
            }
        }
        None
    }
    fn reconcile_from<A: Clone>(&mut self, r: &Registry<'_, A>, old: Focus) -> Option<Focus> {
        if let Some(g) = r.group(old.group) {
            if let Some(s) = g
                .legal(old.slot)
                .filter(|t| t.id == old.item)
                .map(|_| old.slot)
                .or_else(|| g.locate(&old.item))
                .or_else(|| g.nearest(old.slot))
            {
                return self.set(r, g.id, s);
            }
            if let Some(f) = self.cycle(r, old.group, 1) {
                return Some(f);
            }
        } else if !r.groups.is_empty() {
            // Group vanished, e.g. a conditional notice. Its old successor
            // now occupies the old index; wrap if it was the last group.
            let n = r.groups.len();
            let start = old.group_index % n;
            for step in 0..n {
                let g = &r.groups[(start + step) % n];
                if let Some(s) = self.remembered(g) {
                    return self.set(r, g.id, s);
                }
            }
        }
        self.active = None;
        let (g, s) = r.first()?;
        self.set(r, g, s)
    }
    pub fn reconcile<A: Clone>(&mut self, r: &Registry<'_, A>) -> Option<Focus> {
        if matches!(self.mode, InputMode::Exclusive(_)) {
            return None;
        }
        if let Some(old) = self.active.clone() {
            return self.reconcile_from(r, old);
        }
        let (g, s) = r.first()?;
        self.set(r, g, s)
    }
    /// Explicit action target wins over previous focus. Missing targets use the
    /// same legal fallback as a refresh. Call with the post-action registry.
    pub fn apply<A: Clone>(
        &mut self,
        r: &Registry<'_, A>,
        transition: FocusTransition,
    ) -> Option<Focus> {
        if matches!(self.mode, InputMode::Exclusive(_)) {
            return None;
        }
        let resolved = match transition {
            FocusTransition::None => {
                self.active = None;
                return None;
            }
            FocusTransition::Stay => return self.reconcile(r),
            FocusTransition::PageDefault => {
                self.active = None;
                r.first()
            }
            FocusTransition::Group(id) => r
                .group(id)
                .and_then(|g| self.remembered(g).map(|s| (id, s))),
            FocusTransition::Item(id) => r.find(&id),
            FocusTransition::Restore => {
                if let Some(origin) = self.origin.take() {
                    return self.reconcile_from(r, origin);
                }
                return self.reconcile(r);
            }
        };
        if let Some((g, s)) = resolved {
            self.set(r, g, s)
        } else {
            self.reconcile(r)
        }
    }
    pub fn mouse_focus<A: Clone>(&mut self, r: &Registry<'_, A>, id: &NavId) -> Option<Focus> {
        if matches!(self.mode, InputMode::Exclusive(_)) {
            return None;
        }
        let (g, s) = r.find(id)?;
        self.hide();
        self.set(r, g, s)
    }
    pub fn command<A: Clone>(&mut self, r: &Registry<'_, A>, cmd: NavCommand) -> Intent<A> {
        if self.mode != InputMode::Normal {
            return Intent::None;
        }
        self.show();
        match cmd {
            NavCommand::Back => return Intent::Back,
            NavCommand::Search => return Intent::Search,
            NavCommand::Help => return Intent::Help,
            NavCommand::Favorite => return Intent::Favorite,
            NavCommand::Random => return Intent::Random,
            NavCommand::RateStep(d) => return Intent::RateStep(d),
            _ => {}
        }
        let Some(old) = self.reconcile(r) else {
            return Intent::None;
        };
        let Some(g) = r.group(old.group) else {
            return Intent::None;
        };
        let next = match cmd {
            NavCommand::CycleGroup(d) => {
                return self
                    .cycle(r, old.group, d)
                    .filter(|f| *f != old)
                    .map(Intent::FocusChanged)
                    .unwrap_or(Intent::None);
            }
            NavCommand::Move(d) => g.step(old.slot, d),
            NavCommand::First => g.edge(false),
            NavCommand::Last => g.edge(true),
            NavCommand::HalfPage(d) => g.half_page(old.slot, d),
            NavCommand::Activate => {
                let Some(t) = g.legal(old.slot) else {
                    return Intent::None;
                };
                return match t.kind.edit() {
                    Some(kind) => Intent::BeginEdit(kind, t.action),
                    None => Intent::Activate(t.action),
                };
            }
            _ => None,
        };
        next.filter(|s| *s != old.slot)
            .and_then(|s| self.set(r, old.group, s))
            .map(Intent::FocusChanged)
            .unwrap_or(Intent::None)
    }
}

#[cfg(test)]
mod tests;
