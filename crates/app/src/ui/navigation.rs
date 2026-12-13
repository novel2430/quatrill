//! Navigation only: page models live in Screen, sessions own their resources.
// R1 introduces the reusable API before R2-R4 register production targets.
#[allow(dead_code)]
pub mod controller;
#[allow(dead_code)]
pub mod keymap;
pub mod sdl;
pub mod menu;
pub mod preferences;
#[allow(dead_code)]
pub mod widgets;
use controller::NavFrame;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Library,
    Scores,
    Profile,
    Settings,
    Calibration,
    ChartHistory,
    RecordedResults,
}

pub struct PageStack {
    pages: Vec<(Page, NavFrame)>,
}

impl Default for PageStack {
    fn default() -> Self { Self { pages: vec![(Page::Library,NavFrame::default())] } }
}

impl PageStack {
    pub fn current(&self) -> Page { self.pages.last().expect("root page").0 }
    pub fn push(&mut self, page: Page) {
        if self.current() != page { self.nav().reset_input();self.pages.push((page,NavFrame::default())); }
    }
    #[allow(dead_code)] // consumed by the R2 page adapter
    pub fn nav(&mut self)->&mut NavFrame{&mut self.pages.last_mut().expect("root page").1}
    pub fn reset(&mut self) {self.pages.truncate(1);self.nav().reset_input();}
    pub fn pop(&mut self) -> bool {
        if self.pages.len() == 1 { return false; }
        self.pages.pop();
        self.nav().reset_input();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parent_nav_frame_is_preserved(){
        use controller::*;
        let mut stack=PageStack::default();let mut r=Registry::new(Some(GroupId("songs")));
        r.register(Group{id:GroupId("songs"),default:None,items:GroupItems::Rows(NavRows{rows:vec![NavRow{items:vec![NavTarget{id:NavId::fixed("song"),enabled:true,rect:None,kind:TargetKind::RowBody,action:()}]}],vertical:VerticalPolicy::FirstEnabled})});
        stack.nav().command(&r,NavCommand::First);stack.nav().begin_edit(EditKind::Search);
        stack.push(Page::Scores);assert!(stack.nav().active().is_none());assert_eq!(stack.nav().mode(),InputMode::Normal);
        stack.pop();assert_eq!(stack.nav().active().unwrap().item,NavId::fixed("song"));assert_eq!(stack.nav().mode(),InputMode::Normal);assert!(stack.nav().visible());
    }
    #[test]
    fn history_path_is_restored(){
        let mut stack=PageStack::default();
        stack.push(Page::Scores);stack.push(Page::ChartHistory);stack.push(Page::RecordedResults);
        // Session runs outside the stack, preserving its top and parents.
        assert_eq!(stack.current(),Page::RecordedResults);
        assert!(stack.pop());assert_eq!(stack.current(),Page::ChartHistory);
        assert!(stack.pop());assert_eq!(stack.current(),Page::Scores);
        stack.reset();assert_eq!(stack.current(),Page::Library);assert!(!stack.pop());
    }
    #[test]
    fn calibration_returns_to_settings_and_origin(){
        let mut stack=PageStack::default();
        stack.push(Page::Scores);stack.push(Page::Settings);stack.push(Page::Calibration);
        assert_eq!(stack.current(),Page::Calibration);
        assert!(stack.pop());assert_eq!(stack.current(),Page::Settings);
        assert!(stack.pop());assert_eq!(stack.current(),Page::Scores);
    }
    #[test]
    fn root_is_never_removed_and_duplicate_push_is_ignored() {
        let mut stack = PageStack::default();
        assert!(!stack.pop());
        stack.push(Page::Scores);
        stack.push(Page::Scores);
        stack.push(Page::Settings);
        assert_eq!(stack.current(), Page::Settings);
        assert!(stack.pop());
        assert_eq!(stack.current(), Page::Scores);
        assert!(stack.pop());
        assert_eq!(stack.current(), Page::Library);
        assert!(!stack.pop());
    }
}
