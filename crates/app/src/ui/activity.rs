//! R06-R1-D: owning activity stack shared by browse and direct-session roots.
//! A kind is derived from the owned variant, never stored alongside it.
use super::{calibration,chart_history,history_nav::HistoryMenu,library::LibraryActivity,profile,scores,settings_nav::SettingsNav,preview::ResultArt,navigation::controller::NavFrame};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind { Library, Scores, Profile, Settings, Calibration, ChartHistory, RecordedResults, Gameplay }

/// Requests carry identity, not resources. The browse runtime prepares fallible
/// destinations before committing a transition.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Destination { Scores, Profile, Settings, Calibration, ChartHistory(String,f64), RecordedResults(i64) }
impl Destination {
    pub(super) fn kind(&self)->Kind { match self {
        Self::Scores=>Kind::Scores, Self::Profile=>Kind::Profile, Self::Settings=>Kind::Settings,
        Self::Calibration=>Kind::Calibration, Self::ChartHistory(..)=>Kind::ChartHistory, Self::RecordedResults(..)=>Kind::RecordedResults,
    } }
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Transition { Push(Destination), Pop, ResetToRoot }

pub(super) struct Recorded {
    pub score:crate::scores::RecordedScore,
    pub history:Result<Vec<crate::scores::Ranked>,String>,
    pub art:Option<ResultArt>,
}

/// The three history views use the same menu machinery, but own distinct
/// instances. A suspended view never receives the next view's commands.
pub(super) struct History<T> { pub model:T, pub menu:HistoryMenu }
impl<T> History<T> {
    pub(super) fn new(model:T)->Self {Self{model,menu:HistoryMenu::default()}}
}
pub(super) enum Activity {
    Scores(History<scores::Screen>), Profile(Box<profile::Screen>), Settings(SettingsNav),
    Calibration(Box<calibration::Screen>), ChartHistory(History<chart_history::Screen>), RecordedResults(History<Box<Recorded>>), Gameplay(Box<crate::session::Session>),
}
impl Activity {
    fn kind(&self)->Kind { match self {
        Self::Scores(_)=>Kind::Scores, Self::Profile(_)=>Kind::Profile, Self::Settings(_)=>Kind::Settings,
        Self::Calibration(_)=>Kind::Calibration, Self::ChartHistory(_)=>Kind::ChartHistory, Self::RecordedResults(_)=>Kind::RecordedResults, Self::Gameplay(_)=>Kind::Gameplay,
    } }
    // Used both before fallible session initialization and on a committed
    // browse push. Repeated suspension is harmless; a failed launch can resume.
    pub(super) fn suspend_media(&mut self){match self{
        Self::ChartHistory(p)=>p.model.suspend(),
        Self::RecordedResults(p)=>if let Some(art)=p.model.art.as_mut(){art.suspend();},
        _=>{},
    }}
    fn history_menu(&mut self)->Option<&mut HistoryMenu>{match self{
        Self::Scores(p)=>Some(&mut p.menu),Self::ChartHistory(p)=>Some(&mut p.menu),Self::RecordedResults(p)=>Some(&mut p.menu),_=>None,
    }}
}
// Session owns its local SessionNav; no unused second navigation frame.
struct Entry { activity:Activity, nav:Option<NavFrame> }

/// Scores and Profile retain data (including last successful query snapshots)
/// after exit. The cache slot is empty while its model lives in an Activity.
/// No navigation frame, input editor or full page lives in the cache.
pub(super) struct ActivityStack<R = LibraryActivity> {
    pub library:R,
    children:Vec<Entry>,
    scores_memory:Option<scores::Memory>,
    profile_memory:Option<profile::Memory>,
}
impl Default for ActivityStack {
    fn default()->Self { Self {
        library:LibraryActivity::new(),children:Vec::new(),
        scores_memory:Some(Default::default()),profile_memory:Some(Default::default()),
    } }
}
impl ActivityStack {
    pub(super) fn current(&self)->Kind {self.children.last().map_or(Kind::Library,|e|e.activity.kind())}
    pub(super) fn nav(&mut self)->&mut NavFrame {match self.children.last_mut(){Some(e)=>e.nav.as_mut().expect("browse activity navigation"),None=>&mut self.library.nav}}
    pub(super) fn contains(&self,kind:Kind)->bool {kind==Kind::Library||self.children.iter().any(|e|e.activity.kind()==kind)}
    pub(super) fn can_push(&self,kind:Kind)->bool {
        kind!=Kind::Library&&self.current()!=Kind::Gameplay&&self.current()!=kind&&!(matches!(kind,Kind::Scores|Kind::Profile)&&self.contains(kind))
    }
    pub(super) fn push(&mut self,mut activity:Activity)->bool {
        if !self.can_push(activity.kind()){return false;}
        // The retained models move at commit, not at preflight. Rejected
        // requests cannot empty a cache slot or disturb the source.
        match &mut activity {
            Activity::Scores(p)=>{p.model.memory=self.scores_memory.take().expect("Scores has no live entry");p.model.invalidate();},
            Activity::Profile(p)=>{p.memory=self.profile_memory.take().expect("Profile has no live entry");p.enter();},
            _=>{},
        }
        self.clear_score_input();
        if let Some((current,_))=self.active_parts(){
            if let Activity::Settings(p)=current{p.suspend();}
            if let Activity::Profile(p)=current{p.cancel();}
            current.suspend_media();
            if let Some(menu)=current.history_menu(){menu.reset();}
        }
        self.nav().reset_input();
        let nav=(activity.kind()!=Kind::Gameplay).then(NavFrame::default);
        self.children.push(Entry{activity,nav});
        true
    }
    fn dispose(&mut self,entry:Entry) {
        match entry.activity {
            Activity::Scores(p)=>{debug_assert!(self.scores_memory.is_none());self.scores_memory=Some(p.model.memory);},
            Activity::Profile(mut p)=>{p.memory.leave();debug_assert!(self.profile_memory.is_none());self.profile_memory=Some(p.memory);},
            _=>{}, // drops history artwork and calibration stream with the entry
        }
    }
    pub(super) fn pop(&mut self)->bool {
        // A live session must be consumed by Runtime::finish, never by a page pop.
        if self.current()==Kind::Gameplay{return false;}
        let Some(entry)=self.children.pop()else{return false;};
        let source=entry.activity.kind();
        self.dispose(entry);self.nav().reset_input();self.clear_score_input();
        if let Some((current,_))=self.active_parts(){
            if source==Kind::Calibration{if let Activity::Settings(p)=current{p.suspend();}}
            if let Activity::Profile(p)=current{p.cancel();}
            if let Some(menu)=current.history_menu(){menu.reset();menu.reveal=true;}
        }
        true
    }
    pub(super) fn reset(&mut self){assert!(!self.contains(Kind::Gameplay),"finish session before reset");self.clear_score_input();while let Some(entry)=self.children.pop(){self.dispose(entry);}self.library.nav.reset_input();}
    pub(super) fn activities_mut(&mut self)->impl Iterator<Item=&mut Activity>{self.children.iter_mut().map(|e|&mut e.activity)}
    pub(super) fn active_parts(&mut self)->Option<(&mut Activity,&mut NavFrame)> {
        let Entry { activity, nav } = self.children.last_mut()?;
        Some((activity, nav.as_mut()?))
    }
    pub(super) fn settings(&mut self)->(&mut SettingsNav,&mut NavFrame){match self.active_parts(){Some((Activity::Settings(p),n))=>(p,n),_=>unreachable!("Settings is not active")}}
    pub(super) fn profile(&mut self)->(&mut profile::Screen,&mut NavFrame){match self.active_parts(){Some((Activity::Profile(p),n))=>(p.as_mut(),n),_=>unreachable!("Profile is not active")}}
    pub(super) fn calibration(&mut self)->(&mut calibration::Screen,&mut NavFrame){match self.active_parts(){Some((Activity::Calibration(p),n))=>(p.as_mut(),n),_=>unreachable!("Calibration is not active")}}
    pub(super) fn active_calibration(&mut self)->Option<&mut calibration::Screen>{match self.active_parts(){Some((Activity::Calibration(p),_))=>Some(p.as_mut()),_=>None}}
    pub(super) fn active_scores(&mut self)->Option<&mut scores::Screen>{match self.active_parts(){Some((Activity::Scores(p),_))=>Some(&mut p.model),_=>None}}
    fn clear_score_input(&mut self){for a in self.activities_mut(){if let Activity::Scores(p)=a{p.model.reset_input();}}}
    pub(super) fn scores_memory(&mut self)->&mut scores::Memory {
        if let Some(p)=self.children.iter_mut().find_map(|e|match &mut e.activity{Activity::Scores(p)=>Some(&mut p.model),_=>None}){&mut p.memory}else{self.scores_memory.as_mut().expect("Scores memory")}
    }
    pub(super) fn profile_memory(&mut self)->&mut profile::Memory {
        if let Some(p)=self.children.iter_mut().find_map(|e|match &mut e.activity{Activity::Profile(p)=>Some(p),_=>None}){&mut p.memory}else{self.profile_memory.as_mut().expect("Profile memory")}
    }
    pub(super) fn active_history_menu(&mut self)->Option<&mut HistoryMenu>{self.active_parts().and_then(|(a,_)|a.history_menu())}
    pub(super) fn history_nav(&mut self)->(&mut HistoryMenu,&mut NavFrame){let (a,n)=self.active_parts().expect("History active");(a.history_menu().expect("History menu"),n)}
    pub(super) fn calibration_running(&mut self)->bool{self.active_calibration().is_some_and(|p|p.running())}
    pub(super) fn visual_running(&mut self)->bool{self.active_calibration().is_some_and(|p|p.visual_running())}
}

// Both root forms use the same owning entry representation and session access.
// The direct root has no Library model or browse-memory allocation.
impl<R> ActivityStack<R> {
    pub(super) fn session_mut(&mut self) -> Option<&mut crate::session::Session> {
        match self.children.last_mut().map(|e| &mut e.activity) {
            Some(Activity::Gameplay(s)) => Some(s.as_mut()), _ => None,
        }
    }
    pub(super) fn take_session(&mut self) -> Option<Box<crate::session::Session>> {
        if !matches!(self.children.last().map(|e| &e.activity), Some(Activity::Gameplay(_))) { return None; }
        match self.children.pop().expect("session entry").activity {
            Activity::Gameplay(s) => Some(s), _ => unreachable!(),
        }
    }
}
impl ActivityStack<()> {
    pub(super) fn direct(session: crate::session::Session) -> Self {
        Self { library: (), children: vec![Entry { activity: Activity::Gameplay(Box::new(session)), nav: None }],
            scores_memory: None, profile_memory: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recorded(id:i64)->Activity {
        use crate::scores::{HistoryRecord,RecordedScore};
        let record=HistoryRecord{id,chart_id:format!("chart-{id}"),rate_key:1000,rate:1.0,played_at:id,date:"fixture".into(),engine_version:crate::scores::ENGINE_VERSION.into(),title:"Fixture".into(),artist:String::new(),difficulty:"Easy".into(),accuracy:99.0,grade:"AA".into(),combo:10,msd:None};
        let score=RecordedScore{record,mean_offset:None,counts:[0;6],heads:10,total:10,bins:None,held:0,dropped:0,mines_hit:0,mines_avoided:0};
        Activity::RecordedResults(History::new(Box::new(Recorded{score,history:Ok(vec![]),art:None})))
    }
    fn fixture(kind:Kind)->Activity {
        match kind {
            Kind::Library|Kind::Gameplay=>panic!("requires real runtime resources"),
            Kind::Scores=>Activity::Scores(History::new(Default::default())),
            Kind::Profile=>Activity::Profile(Box::default()),
            Kind::Settings=>Activity::Settings(Default::default()),
            Kind::Calibration=>Activity::Calibration(Box::default()),
            // Stack tests intentionally bypass the database preflight. No real I/O.
            Kind::ChartHistory=>Activity::ChartHistory(History::new(chart_history::Screen::new("fixture".into(),1.0,None,None))),
            Kind::RecordedResults=>recorded(1),
        }
    }

    #[test]
    fn parent_nav_frame_is_preserved(){
        use super::super::navigation::controller::*;
        let mut stack=ActivityStack::default();let mut r=Registry::new(Some(GroupId("songs")));
        r.register(Group{id:GroupId("songs"),default:None,items:GroupItems::Rows(NavRows{rows:vec![NavRow{items:vec![NavTarget{id:NavId::fixed("song"),enabled:true,rect:None,kind:TargetKind::RowBody,action:()}]}],vertical:VerticalPolicy::FirstEnabled})});
        stack.nav().command(&r,NavCommand::First);stack.nav().begin_edit(EditKind::Search);
        stack.push(fixture(Kind::Scores));assert!(stack.nav().active().is_none());assert_eq!(stack.nav().mode(),InputMode::Normal);
        stack.pop();assert_eq!(stack.nav().active().unwrap().item,NavId::fixed("song"));assert_eq!(stack.nav().mode(),InputMode::Normal);assert!(stack.nav().visible());
    }
    #[test]
    fn history_path_is_restored(){
        let mut stack=ActivityStack::default();
        stack.push(fixture(Kind::Scores));stack.push(fixture(Kind::ChartHistory));stack.push(fixture(Kind::RecordedResults));
        // Nested browse activities preserve their top and parents.
        assert_eq!(stack.current(),Kind::RecordedResults);
        assert!(stack.pop());assert_eq!(stack.current(),Kind::ChartHistory);
        assert!(stack.pop());assert_eq!(stack.current(),Kind::Scores);
        stack.reset();assert_eq!(stack.current(),Kind::Library);assert!(!stack.pop());
    }
    #[test]
    fn calibration_returns_to_settings_and_origin(){
        let mut stack=ActivityStack::default();
        stack.push(fixture(Kind::Scores));stack.push(fixture(Kind::Settings));stack.push(fixture(Kind::Calibration));
        assert_eq!(stack.current(),Kind::Calibration);
        assert!(stack.pop());assert_eq!(stack.current(),Kind::Settings);
        assert!(stack.pop());assert_eq!(stack.current(),Kind::Scores);
    }
    // R06-R1-A characterization, now exercised against real Activity payloads.
    #[test]
    fn r06_repeated_nested_navigation_preserves_root_and_clears_edit() {
        use super::super::navigation::controller::*;
        let mut stack = ActivityStack::default();
        let path = [Kind::Scores, Kind::ChartHistory, Kind::RecordedResults,
                    Kind::Settings, Kind::Calibration];
        for _ in 0..100 {
            stack.nav().begin_edit(EditKind::Search);
            for page in path {
                stack.push(fixture(page));
                assert_eq!(stack.current(), page);
                assert_eq!(stack.nav().mode(), InputMode::Normal);
            }
            for page in [Kind::Settings, Kind::RecordedResults, Kind::ChartHistory,
                         Kind::Scores, Kind::Library] {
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
    fn nested_recorded_results_keep_distinct_payloads_and_drop_top_only(){
        let mut stack=ActivityStack::default();
        assert!(stack.push(recorded(11)));
        assert!(stack.push(fixture(Kind::ChartHistory)));
        assert!(stack.push(recorded(22)));
        let id=|stack:&mut ActivityStack|match stack.active_parts(){Some((Activity::RecordedResults(p),_))=>p.model.score.record.id,_=>panic!("Recorded Results expected")};
        assert_eq!(id(&mut stack),22);assert!(!stack.push(recorded(33)));assert_eq!(id(&mut stack),22);
        assert!(stack.pop());assert!(stack.pop());assert_eq!(id(&mut stack),11);
        stack.reset();assert_eq!(stack.current(),Kind::Library);assert!(!stack.pop());
    }
    #[test]
    fn retained_models_have_one_owner_and_reset_reclaims_them(){
        let mut stack=ActivityStack::default();
        assert!(stack.scores_memory.is_some()&&stack.profile_memory.is_some());
        assert!(stack.push(fixture(Kind::Scores)));assert!(stack.scores_memory.is_none());
        stack.active_scores().unwrap().search_focus=true;
        assert!(stack.push(fixture(Kind::Settings)));
        assert!(!stack.push(fixture(Kind::Scores)));assert!(stack.scores_memory.is_none());
        assert!(stack.pop());assert!(!stack.active_scores().unwrap().search_focus);
        assert!(stack.pop());assert!(stack.scores_memory.is_some());
        assert!(stack.push(fixture(Kind::Profile)));assert!(stack.profile_memory.is_none());
        assert!(stack.push(recorded(7)));stack.reset();
        assert!(stack.scores_memory.is_some()&&stack.profile_memory.is_some());assert_eq!(stack.current(),Kind::Library);
    }
    #[test]
    fn history_commands_do_not_leak_between_activities(){
        use super::super::navigation::controller::NavCommand;
        let mut stack=ActivityStack::default();assert!(stack.push(fixture(Kind::Scores)));
        stack.history_nav().0.commands.push_back(NavCommand::Help);
        assert!(stack.push(recorded(7)));assert!(stack.history_nav().0.commands.is_empty());
        stack.history_nav().0.commands.push_back(NavCommand::Help);
        assert!(stack.pop());let menu=stack.history_nav().0;assert!(menu.commands.is_empty()&&menu.reveal);
    }
}
