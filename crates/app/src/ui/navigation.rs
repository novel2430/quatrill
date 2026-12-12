//! Navigation only: page models live in Screen, sessions own their resources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Library,
    Scores,
    Settings,
    Calibration,
    ChartHistory,
    RecordedResults,
}

pub struct PageStack {
    pages: Vec<Page>,
}

impl Default for PageStack {
    fn default() -> Self { Self { pages: vec![Page::Library] } }
}

impl PageStack {
    pub fn current(&self) -> Page { *self.pages.last().expect("root page") }
    pub fn push(&mut self, page: Page) {
        if self.current() != page { self.pages.push(page); }
    }
    pub fn reset(&mut self) {self.pages.truncate(1);}
    pub fn pop(&mut self) -> bool {
        if self.pages.len() == 1 { return false; }
        self.pages.pop();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
