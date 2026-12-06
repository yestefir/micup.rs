use micup::model::{
    MessageBody, Modal,
    components::{
        ActionRow, Button, ButtonStyle, SelectDefault, SelectDefaultKind, SelectKind, SelectMenu,
        SelectOption, TextInput, TextInputStyle,
    },
};
use serde_json::json;

#[test]
fn encodes_buttons_and_selects_and_disables_interactive_controls() {
    let buttons = ActionRow::buttons(&[
        Button::new(ButtonStyle::Primary, "next", "Next"),
        Button::link("https://micup.gg", "Micup"),
    ])
    .unwrap();
    let mut menu = SelectMenu::new("assign", SelectKind::Mentionable);
    menu.defaults.push(SelectDefault {
        id: "12".into(),
        kind: SelectDefaultKind::Role,
    });
    let select = ActionRow::select(&menu).unwrap();
    let body = MessageBody::text("Select a role")
        .with_components(vec![buttons.disabled(), select.disabled()])
        .unwrap();
    assert_eq!(
        serde_json::to_value(&body).unwrap()["components"],
        json!([
            {"type":1,"components":[{"type":2,"style":1,"custom_id":"next","label":"Next","disabled":true},{"type":2,"style":5,"url":"https://micup.gg","label":"Micup"}]},
            {"type":1,"components":[{"type":7,"custom_id":"assign","disabled":true,"default_values":[{"id":"12","type":"role"}]}]}
        ])
    );
    assert!(ActionRow::buttons(&[Button::link("data:text/plain,hello", "bad")]).is_err());
    assert!(
        ActionRow::buttons(&[Button::new(ButtonStyle::Danger, "ş".repeat(51), "Too long")])
            .is_err()
    );
    let duplicate = SelectMenu::new(
        "choose",
        SelectKind::String(vec![
            SelectOption::new("One", "same"),
            SelectOption::new("Two", "same"),
        ]),
    );
    assert!(ActionRow::select(&duplicate).is_err());
    assert_eq!(
        MessageBody::default()
            .with_components(vec![])
            .unwrap()
            .components,
        Some(vec![])
    );
}

#[test]
fn select_helpers_match_the_supported_component_types_and_default_values() {
    use micup::model::components::{SelectDefault, SelectDefaultKind, is_select_type};

    assert!(is_select_type(3));
    assert!((5..=8).all(is_select_type));
    assert!(!is_select_type(2));
    assert!(!is_select_type(4));
    assert_eq!(SelectDefault::user("123").kind, SelectDefaultKind::User);
    assert_eq!(SelectDefault::role("234").kind, SelectDefaultKind::Role);
    assert_eq!(
        SelectDefault::channel("345").kind,
        SelectDefaultKind::Channel
    );
}

#[test]
fn builds_modal_rows_and_rejects_duplicate_fields() {
    let mut notes = TextInput::new(TextInputStyle::Paragraph, "notes", "Notes");
    notes.required = Some(false);
    notes.max_length = Some(100);
    let modal = Modal::new("feedback", "Feedback", &[notes.clone()]).unwrap();
    assert_eq!(
        serde_json::to_value(modal).unwrap(),
        json!({
            "custom_id":"feedback","title":"Feedback","components":[{"type":1,"components":[{
                "type":4,"style":2,"custom_id":"notes","label":"Notes","max_length":100,"required":false
            }]}]
        })
    );
    assert!(Modal::new("feedback", "Feedback", &[notes.clone(), notes]).is_err());
}
