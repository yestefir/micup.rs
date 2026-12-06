use micup::model::{
    ChoiceValue, CommandChoice, CommandDefinition, CommandOption, Interaction,
    locale::{LocaleError, LocalizeOptions, LocalizedMessages, MessageCatalog},
};
use serde_json::json;

fn messages(value: serde_json::Value) -> LocalizedMessages {
    serde_json::from_value(value).unwrap()
}

#[test]
fn resolves_language_fallback_and_formats_interaction_messages() {
    let catalog = MessageCatalog::new(
        "en_US",
        messages(json!({
            "en-US":{"reply":"Hello %s (%i%%)","fallback":"Fallback"},
            "tr-TR":{"reply":"Merhaba %s (%%%i)"},
            "pt-BR":{"reply":"Olá %s"}
        })),
    )
    .unwrap();
    assert_eq!(catalog.resolve(" PT_pt "), Some("pt-BR"));
    let interaction: Interaction = serde_json::from_value(json!({
        "id":"1","application_id":"2","type":2,"token":"test","guild_locale":"TR_tr"
    }))
    .unwrap();
    assert_eq!(
        catalog.format(&interaction, "reply", &[json!("Ada"), json!(42.9)]),
        "Merhaba Ada (%42)"
    );
    assert_eq!(catalog.text(&interaction, "fallback"), "Fallback");
    assert_eq!(catalog.text_in(None, "missing"), "missing");
    assert!(matches!(
        MessageCatalog::new(
            "en",
            messages(json!({
                "en":{}, "EN":{}
            }))
        ),
        Err(LocaleError::DuplicateLocale(_))
    ));
    assert!(matches!(
        MessageCatalog::new(
            "en",
            messages(json!({
                "en":{}, "tr":{"extra":"fazla"}
            }))
        ),
        Err(LocaleError::MissingFallbackKey { .. })
    ));
}

#[test]
fn localizes_nested_command_options_and_choices_without_replacing_explicit_values() {
    let catalog = MessageCatalog::new("en", messages(json!({
        "en":{
            "bot.name":"admin","bot.description":"Manage roles",
            "bot.role.name":"role","bot.role.add.name":"add","bot.role.add.level.choice.1":"Read"
        },
        "tr":{
            "bot.name":"yönetim","bot.description":"Rolleri yönet",
            "bot.role.name":"rol","bot.role.add.name":"ekle","bot.role.add.level.choice.1":"Oku"
        }
    }))).unwrap();
    let mut command = CommandDefinition::slash("admin", "Manage roles");
    command
        .name_localizations
        .insert("TR".into(), "yönet".into());
    let mut group = CommandOption::new(2, "role", "Role actions");
    let mut subcommand = CommandOption::new(1, "add", "Add a role");
    let mut field = CommandOption::new(4, "level", "Access level");
    field.choices.push(CommandChoice {
        name: "Read".into(),
        value: ChoiceValue::Number(1.into()),
        name_localizations: Default::default(),
        name_localized: None,
    });
    subcommand.options.push(field);
    group.options.push(subcommand);
    command.options.push(group);

    let options = LocalizeOptions {
        prefix: Some("bot"),
        strict: true,
    };
    let localized = catalog.localize_command(&command, options).unwrap();
    assert_eq!(localized.name_localizations.len(), 1);
    assert_eq!(localized.name_localizations["TR"], "yönet");
    assert_eq!(localized.description_localizations["tr"], "Rolleri yönet");
    assert_eq!(
        localized.options[0].options[0].name_localizations["tr"],
        "ekle"
    );
    assert_eq!(
        localized.options[0].options[0].options[0].choices[0].name_localizations["tr"],
        "Oku"
    );
    assert!(command.description_localizations.is_empty());
    command.description = Some("Different".into());
    assert!(
        matches!(catalog.localize_command(&command, options), Err(LocaleError::CommandTextMismatch(key)) if key == "bot.description")
    );
}
