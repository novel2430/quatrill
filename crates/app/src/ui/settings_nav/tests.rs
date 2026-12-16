use super::*;
#[test]
fn rgb_validation() {
    assert_eq!(parse_rgb("#70BEEB"), Some([112, 190, 235]));
    for s in ["abc", "1234567", "gggggg", "é1234"] {
        assert_eq!(parse_rgb(s), None);
    }
}
#[test]
fn draft_validation_and_clamp() {
    let mut d = Draft::new(
        id("x"),
        Spec {
            label: "x".into(),
            editor: Editor::Number {
                min: -500.,
                max: 500.,
            },
            value: Value::Number(5.),
        },
    );
    d.text = "NaN".into();
    assert!(d.value().is_none());
    d.text = "900".into();
    assert!(matches!(d.value(),Some(Value::Number(n)) if n==500.));
}
#[test]
fn adjust_clamps() {
    let mut d = Draft::new(
        id("x"),
        Spec {
            label: "x".into(),
            editor: Editor::Adjust {
                min: 0.,
                max: 1.,
                step: 0.1,
            },
            value: Value::Number(0.95),
        },
    );
    d.adjust(1);
    assert!(matches!(d.value(),Some(Value::Number(n)) if n==1.));
}
