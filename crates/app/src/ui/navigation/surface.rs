//! Single frame registration surface, shared by Library and every Menu.
//! Providers are borrowed only while building a registry; offscreen rows remain logical.
use super::{controller::*, widgets};
use egui_sdl3::egui;

pub struct GroupSpec<'a, A> {
    pub id: GroupId,
    pub default: Option<NavId>,
    pub logical: Option<&'a dyn LogicalProvider<A>>,
    pub include_empty: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseGesture {
    None,
    Click,
    Drag,
}
pub struct Surface<A> {
    groups: Vec<(GroupId, NavRows<A>)>,
    mouse: Option<NavId>,
}
impl<A> Default for Surface<A> {
    fn default() -> Self {
        Self {
            groups: vec![],
            mouse: None,
        }
    }
}
impl<A> Surface<A> {
    pub fn begin(&mut self) {
        self.groups.clear();
        self.mouse = None;
    }
    pub(crate) fn rows(&mut self, g: GroupId) -> &mut NavRows<A> {
        if let Some(i) = self.groups.iter().position(|(id, _)| *id == g) {
            return &mut self.groups[i].1;
        }
        self.groups.push((g, NavRows::default()));
        &mut self.groups.last_mut().unwrap().1
    }
    pub fn row(&mut self, g: GroupId) {
        self.rows(g).start_row();
    }
    pub fn focus_mouse(&mut self, id: NavId) {
        self.mouse = Some(id);
    }
    pub fn take_mouse(&mut self) -> Option<NavId> {
        self.mouse.take()
    }
    /// Virtual rows have a response only when visible, but identity comes from their provider.
    pub fn observe(&mut self, id: &NavId, response: &egui::Response) -> MouseGesture {
        let gesture = if !response.enabled() {
            MouseGesture::None
        } else if response.clicked() {
            MouseGesture::Click
        } else if response.drag_started() {
            MouseGesture::Drag
        } else {
            MouseGesture::None
        };
        if gesture != MouseGesture::None {
            self.focus_mouse(id.clone());
        }
        gesture
    }
    pub fn track(
        &mut self,
        g: GroupId,
        id: NavId,
        kind: TargetKind,
        action: A,
        response: &egui::Response,
        rtl: bool,
    ) -> MouseGesture {
        let gesture = self.observe(&id, response);
        let target = widgets::response_target(id, kind, action, response, response.enabled());
        if rtl {
            self.rows(g).push_front(target);
        } else {
            self.rows(g).push(target);
        }
        gesture
    }
}
impl<A: Clone> Surface<A> {
    pub fn registry<'a>(
        &self,
        default: GroupId,
        groups: impl IntoIterator<Item = GroupSpec<'a, A>>,
    ) -> Registry<'a, A> {
        let mut registry = Registry::new(Some(default));
        for g in groups {
            let items = if let Some(p) = g.logical {
                GroupItems::Logical(p)
            } else if let Some((_, rows)) = self.groups.iter().find(|(id, _)| *id == g.id) {
                GroupItems::Rows(rows.clone())
            } else if g.include_empty {
                GroupItems::Rows(NavRows::default())
            } else {
                continue;
            };
            registry.register(Group {
                id: g.id,
                default: g.default,
                items,
            });
        }
        registry
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: GroupId = GroupId("surface.a");
    const B: GroupId = GroupId("surface.b");
    const C: GroupId = GroupId("surface.c");
    struct List(&'static [&'static str]);
    impl LogicalProvider<&'static str> for List {
        fn rows(&self) -> usize {
            self.0.len()
        }
        fn columns(&self) -> usize {
            1
        }
        fn target(&self, s: Slot) -> Option<NavTarget<&'static str>> {
            if s.col != 0 {
                return None;
            }
            let id = *self.0.get(s.row)?;
            Some(NavTarget {
                id: NavId::fixed(id),
                enabled: true,
                rect: None,
                kind: TargetKind::RowBody,
                action: id,
            })
        }
        fn locate(&self, id: &NavId) -> Option<Slot> {
            self.0
                .iter()
                .position(|name| NavId::fixed(*name) == *id)
                .map(|row| Slot { row, col: 0 })
        }
        fn viewport_rows(&self) -> usize {
            1
        }
    }
    #[test]
    fn multiple_logical_groups_keep_offscreen_identity_and_order() {
        let mut surface = Surface::default();
        let packs = List(&["pack0", "pack1"]);
        let songs = List(&["song0", "song1", "song2"]);
        surface.rows(C).push(NavTarget {
            id: NavId::fixed("play"),
            enabled: true,
            rect: None,
            kind: TargetKind::Button,
            action: "play",
        });
        let r = surface.registry(
            B,
            [
                GroupSpec {
                    id: A,
                    default: None,
                    logical: Some(&packs),
                    include_empty: true,
                },
                GroupSpec {
                    id: B,
                    default: Some(NavId::fixed("song2")),
                    logical: Some(&songs),
                    include_empty: true,
                },
                GroupSpec {
                    id: C,
                    default: None,
                    logical: None,
                    include_empty: true,
                },
            ],
        );
        let mut f = NavFrame::default();
        f.reconcile(&r);
        assert_eq!(f.active().unwrap().item, NavId::fixed("song2"));
        f.command(&r, NavCommand::CycleGroup(1));
        assert_eq!(f.active().unwrap().group, C);
        f.command(&r, NavCommand::CycleGroup(1));
        assert_eq!(f.active().unwrap().group, A);
        f.command(&r, NavCommand::Move(Direction::Down));
        assert_eq!(f.active().unwrap().item, NavId::fixed("pack1"));
    }
    #[test]
    fn begin_drops_previous_frame_targets_and_mouse() {
        let mut surface = Surface::default();
        surface.rows(A).push(NavTarget {
            id: NavId::fixed("old"),
            enabled: true,
            rect: None,
            kind: TargetKind::Button,
            action: "old",
        });
        surface.focus_mouse(NavId::fixed("old"));
        surface.begin();
        assert!(surface.take_mouse().is_none());
        let r = surface.registry(
            A,
            [GroupSpec {
                id: A,
                default: None,
                logical: None,
                include_empty: true,
            }],
        );
        assert!(!r.has_item(&NavId::fixed("old")));
    }
}
