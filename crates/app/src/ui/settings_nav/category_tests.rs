use super::*;
// Register a small representative content page through the real Menu
// bridge. Distinct IDs per category model the production registration.
fn control(c: Category, index: usize) -> NavId {
    NavId::dynamic(
        "test-setting",
        [c.group().0.into(), index.to_string().into()],
    )
}
fn pass(
    n: &mut SettingsNav,
    frame: &mut NavFrame,
    ui: &mut egui::Ui,
    step: usize,
    cmd: Option<NavCommand>,
    mouse: Option<Category>,
) {
    n.begin();
    let t = super::super::qds::theme::builtins().remove(0);
    let c = n.category();
    ui.push_id(step, |ui| {
        let r = ui.button("Back");
        n.button(frame, ui, &t, TOOLBAR, id("test-back"), r);
        for category in Category::ALL {
            n.row(SIDEBAR);
            let r = ui.button(category.title());
            n.button(frame, ui, &t, SIDEBAR, category.sidebar_id(), r);
        }
        for i in 0..2 {
            n.row(c.group());
            let r = ui.button(format!("Setting {i}"));
            n.button(frame, ui, &t, c.group(), control(c, i), r);
        }
    });
    if let Some(cmd) = cmd {
        n.menu.commands.push_back(cmd);
    }
    if let Some(c) = mouse {
        n.menu.click(c.sidebar_id(), c.sidebar_id());
    }
    n.finish(
        ui.ctx(),
        frame,
        super::super::navigation::preferences::Preferences::default(),
    );
}
#[test]
fn category_motion_and_independent_content_memory() {
    egui::__run_test_ui(|ui| {
        let mut n = SettingsNav::default();
        let mut f = NavFrame::default();
        pass(&mut n, &mut f, ui, 0, None, None);
        assert_eq!(f.active().unwrap().item, control(Category::Appearance, 0));
        pass(
            &mut n,
            &mut f,
            ui,
            1,
            Some(NavCommand::Move(Direction::Down)),
            None,
        );
        assert_eq!(f.active().unwrap().item, control(Category::Appearance, 1));
        pass(
            &mut n,
            &mut f,
            ui,
            2,
            Some(NavCommand::CycleGroup(-1)),
            None,
        );
        assert_eq!(f.active().unwrap().group, SIDEBAR);
        pass(
            &mut n,
            &mut f,
            ui,
            3,
            Some(NavCommand::Move(Direction::Down)),
            None,
        );
        assert_eq!(n.category(), Category::Library);
        pass(&mut n, &mut f, ui, 4, Some(NavCommand::Activate), None);
        pass(&mut n, &mut f, ui, 5, None, None);
        assert_eq!(f.active().unwrap().item, control(Category::Library, 0));
        pass(
            &mut n,
            &mut f,
            ui,
            6,
            Some(NavCommand::Move(Direction::Down)),
            None,
        );
        pass(
            &mut n,
            &mut f,
            ui,
            7,
            Some(NavCommand::CycleGroup(-1)),
            None,
        );
        pass(
            &mut n,
            &mut f,
            ui,
            8,
            Some(NavCommand::Move(Direction::Up)),
            None,
        );
        assert_eq!(n.category(), Category::Appearance);
        pass(&mut n, &mut f, ui, 9, Some(NavCommand::CycleGroup(1)), None);
        assert_eq!(f.active().unwrap().item, control(Category::Appearance, 1));
        pass(&mut n, &mut f, ui, 10, None, Some(Category::Library));
        assert_eq!(n.category(), Category::Library);
        assert!(!f.visible());
        pass(&mut n, &mut f, ui, 11, Some(NavCommand::Activate), None);
        pass(&mut n, &mut f, ui, 12, None, None);
        assert_eq!(f.active().unwrap().item, control(Category::Library, 1));
    });
}
#[test]
fn gameplay_reset_requires_separate_confirmation_and_preserves_offsets() {
    use super::super::{gameplay::Options, settings::controls};
    egui::__run_test_ui(|ui| {
        let t = super::super::qds::theme::builtins().remove(0);
        let mut n = SettingsNav::default();
        let f = NavFrame::default();
        let mut o = Options {
            music_volume: 0.31,
            offset_ms: 17.,
            visual_offset_ms: -23.,
            ..Default::default()
        };
        let before = o.clone();
        let mut keys = o.keys.clone();
        let mut feedback = None;
        n.begin();
        n.activation = Some(id("reset-gameplay"));
        ui.push_id("open", |ui| {
            controls::draw(ui, &t, &mut o, &mut keys, &mut feedback, &mut n, &f)
        });
        assert!(n.confirm_gameplay_reset);
        assert_eq!(o, before);
        n.begin();
        n.activation = Some(id("cancel-gameplay-reset"));
        ui.push_id("cancel", |ui| {
            controls::draw(ui, &t, &mut o, &mut keys, &mut feedback, &mut n, &f)
        });
        assert!(!n.confirm_gameplay_reset);
        assert_eq!(o, before);
        n.begin();
        n.activation = Some(id("reset-gameplay"));
        ui.push_id("reopen", |ui| {
            controls::draw(ui, &t, &mut o, &mut keys, &mut feedback, &mut n, &f)
        });
        n.begin();
        n.activation = Some(id("confirm-gameplay-reset"));
        ui.push_id("confirm", |ui| {
            controls::draw(ui, &t, &mut o, &mut keys, &mut feedback, &mut n, &f)
        });
        assert!(!n.confirm_gameplay_reset);
        assert!(matches!(feedback, Some(controls::Feedback::Reset)));
        assert_eq!(o.music_volume, Options::default().music_volume);
        assert_eq!((o.offset_ms, o.visual_offset_ms), (17., -23.));
        assert_eq!(keys, o.keys);
    });
}
#[test]
fn calibration_round_trip_preserves_category_and_parent_focus() {
    use super::super::activity::{Activity, ActivityStack};
    egui::__run_test_ui(|ui| {
        let mut stack = ActivityStack::default();
        assert!(stack.push(Activity::Settings(SettingsNav::default())));
        let (n, nav) = stack.settings();
        pass(n, nav, ui, 0, None, Some(Category::Timing));
        pass(n, nav, ui, 1, Some(NavCommand::Activate), None);
        pass(n, nav, ui, 2, None, None);
        pass(n, nav, ui, 3, Some(NavCommand::Move(Direction::Down)), None);
        let before = nav.active().unwrap().item.clone();
        assert!(stack.push(Activity::Calibration(Box::default())));
        assert!(stack.pop());
        let (n, nav) = stack.settings();
        pass(n, nav, ui, 4, None, None);
        assert_eq!(n.category(), Category::Timing);
        assert_eq!(nav.active().unwrap().item, before);
        assert!(stack.pop());
        assert!(stack.push(Activity::Settings(SettingsNav::default())));
        assert_eq!(stack.settings().0.category(), Category::Appearance);
    });
}
#[test]
fn category_group_aliases_cover_existing_controls() {
    assert_eq!(
        [
            APPEARANCE,
            DIRECTORIES,
            FIELD,
            KEYS,
            FEEDBACK,
            AUDIO,
            TIMING,
            NAVIGATION
        ],
        Category::ALL.map(Category::group)
    );
    assert_eq!(PREVIEW, DIRECTORIES);
    assert_eq!(BACKGROUND, AUDIO);
}
