use super::super::navigation::keymap::Modifiers;
use super::*;
fn press(key: Key) -> Stroke {
    Stroke {
        key,
        mods: Modifiers::default(),
        repeat: false,
    }
}
#[test]
fn adjustment_does_not_cycle_groups_or_commit_on_escape() {
    let mut n = SettingsNav::default();
    let mut frame = NavFrame::default();
    let mut router = InputRouter::default();
    n.draft = Some(Draft::new(
        id("test"),
        Spec {
            label: "test".into(),
            editor: Editor::Adjust {
                min: 0.,
                max: 1.,
                step: 0.1,
            },
            value: Value::Number(0.5),
        },
    ));
    frame.begin_edit(EditKind::Adjustment);
    assert!(n.route(
        &mut frame,
        &mut router,
        Keymap { vim: true },
        press(Key::Char('l')),
        false
    ));
    assert!(
        matches!(n.draft.as_ref().unwrap().value(),Some(Value::Number(x)) if (x-0.6).abs()<1e-9)
    );
    assert!(n.route(
        &mut frame,
        &mut router,
        Keymap { vim: true },
        press(Key::Tab),
        false
    ));
    assert!(n.menu.commands.is_empty());
    assert!(n.route(
        &mut frame,
        &mut router,
        Keymap { vim: true },
        press(Key::Escape),
        false
    ));
    assert_eq!(n.draft_finish, Some(false));
    assert!(n.commit.is_none());
}
#[test]
fn numeric_draft_accepts_typing_and_keeps_step_motion() {
    let mut n = SettingsNav::default();
    let mut frame = NavFrame::default();
    let mut router = InputRouter::default();
    n.draft = Some(Draft::new(
        id("test"),
        Spec {
            label: "test".into(),
            editor: Editor::Adjust {
                min: 0.,
                max: 1.,
                step: 0.01,
            },
            value: Value::Number(0.65),
        },
    ));
    assert!(n.wants_text());
    assert!(!n.route(
        &mut frame,
        &mut router,
        Keymap { vim: true },
        press(Key::Char('7')),
        false
    ));
    n.draft.as_mut().unwrap().text = "0.72".into();
    assert!(n.route(
        &mut frame,
        &mut router,
        Keymap { vim: true },
        press(Key::Right),
        false
    ));
    assert!(
        matches!(n.draft.as_ref().unwrap().value(),Some(Value::Number(v)) if (v-0.73).abs()<1e-9)
    );
    n.draft.as_mut().unwrap().text = "NaN".into();
    assert!(n.draft.as_ref().unwrap().value().is_none());
    n.draft.as_mut().unwrap().text = "2".into();
    assert!(matches!(n.draft.as_ref().unwrap().value(),Some(Value::Number(v)) if v==1.0));
    assert!(n.route(
        &mut frame,
        &mut router,
        Keymap { vim: true },
        press(Key::Enter),
        false
    ));
    assert_eq!(n.draft_finish, Some(true));
}
#[test]
fn text_draft_owns_vim_letters_and_ime() {
    let mut n = SettingsNav::default();
    let mut frame = NavFrame::default();
    let mut router = InputRouter::default();
    n.draft = Some(Draft::new(
        id("test"),
        Spec {
            label: "test".into(),
            editor: Editor::Text,
            value: Value::Text(String::new()),
        },
    ));
    assert!(!n.route(
        &mut frame,
        &mut router,
        Keymap { vim: true },
        press(Key::Char('j')),
        false
    ));
    assert!(!n.route(
        &mut frame,
        &mut router,
        Keymap { vim: true },
        press(Key::Enter),
        true
    ));
    assert!(n.menu.commands.is_empty());
}
#[test]
fn reset_confirmation_cancels_without_back_or_activation() {
    let mut n = SettingsNav::default();
    let mut frame = NavFrame::default();
    let mut router = InputRouter::default();
    n.confirm_gameplay_reset = true;
    n.activation = Some(id("confirm-gameplay-reset"));
    assert!(n.route(
        &mut frame,
        &mut router,
        Keymap { vim: true },
        press(Key::Escape),
        false
    ));
    assert!(!n.confirm_gameplay_reset);
    assert!(!n.back);
    assert!(n.activation.is_none());
    assert!(n.menu.commands.is_empty());
    n.confirm_gameplay_reset = true;
    n.select_category(Category::Library, &mut frame);
    assert!(!n.confirm_gameplay_reset);
}
#[test]
fn repeated_focus_loss_preserves_native_rollback_and_release() {
    let mut n = SettingsNav::default();
    let mut frame = NavFrame::default();
    let key = id("test");
    let native = egui::Id::new("native-test");
    n.native = Some(native);
    n.native_origin = Some((key.clone(), Value::Text("original".into())));
    frame.begin_edit(EditKind::Text);
    n.cancel_input(&mut frame);
    n.cancel_input(&mut frame);
    assert_eq!(frame.mode(), InputMode::Normal);
    assert!(!n.wants_text());
    assert_eq!(n.release, Some(native));
    assert!(n.native_finish);
    assert!(matches!(n.take_value(&key),Some(Value::Text(s)) if s=="original"));
}
