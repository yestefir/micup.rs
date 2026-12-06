use micup::{
    easy::{SlashCommand, Subcommand, SubcommandGroup},
    model::{
        AllowedMentions, CommandChoice, CommandOption, CommandOptionKind, MentionKind, Patch,
        Permissions,
        embeds::EmbedBuilder,
        format::{
            TimestampStyle, compare_snowflakes, escape_markdown, format_timestamp, parse_snowflake,
            snowflake_at, snowflake_time,
        },
    },
};
use serde_json::json;
use std::cmp::Ordering;
use time::{Duration, OffsetDateTime};

#[test]
fn slash_builder_sorts_required_parameters_and_checks_nested_structure() {
    let optional = CommandOption::of_kind(CommandOptionKind::String, "label", "Optional label")
        .choice(CommandChoice::text("Room", "room"));
    let required = CommandOption::of_kind(CommandOptionKind::Integer, "limit", "Maximum count")
        .required(true)
        .choice(CommandChoice::number("One", 1));
    let command = SlashCommand::new("report", "Report actions")
        .group(
            SubcommandGroup::new("room", "Room reports").subcommand(
                Subcommand::new("create", "Create a report")
                    .option(optional.clone())
                    .option(required),
            ),
        )
        .default_permissions(Patch::Set(Permissions::CONNECT))
        .dm_permission(false)
        .build()
        .unwrap();
    let payload = serde_json::to_value(command).unwrap();
    assert_eq!(payload["default_member_permissions"], "1048576");
    assert_eq!(payload["dm_permission"], false);
    let options = &payload["options"][0]["options"][0]["options"];
    assert_eq!(options[0]["name"], "limit");
    assert_eq!(options[1]["name"], "label");
    assert_eq!(
        options[1]["choices"],
        json!([{"name":"Room","value":"room"}])
    );
    assert!(
        SlashCommand::new("test", "Test")
            .option(optional)
            .subcommand(Subcommand::new("other", "Another command"))
            .build()
            .is_err()
    );
    assert!(
        SlashCommand::new("test", "Test")
            .group(SubcommandGroup::new("empty", "Invalid group"))
            .build()
            .is_err()
    );
}

#[test]
fn validates_embed_limits_and_mention_policies() {
    assert!(EmbedBuilder::new().color(0x100_0000).build().is_err());
    assert!(
        EmbedBuilder::new()
            .url("attachment://file")
            .build()
            .is_err()
    );
    assert!(EmbedBuilder::new().image("attachment://").build().is_err());
    assert!(
        EmbedBuilder::new()
            .description("ş".repeat(4097))
            .build()
            .is_err()
    );
    assert!(
        EmbedBuilder::new()
            .timestamp("2025-02-30T00:00:00Z")
            .build()
            .is_err()
    );
    let duplicate = AllowedMentions {
        parse: vec![MentionKind::Users, MentionKind::Users],
        ..AllowedMentions::default()
    };
    assert!(duplicate.validate().is_err());
    assert_eq!(
        serde_json::to_value(AllowedMentions::default()).unwrap(),
        json!({"parse":[]})
    );
}

#[test]
fn formats_snowflakes_at_the_protocol_boundaries() {
    let epoch = snowflake_time("0").unwrap();
    assert_eq!(epoch.unix_timestamp(), 1_420_070_400);
    assert_eq!(
        snowflake_at(epoch - Duration::milliseconds(1)).unwrap(),
        "0"
    );
    assert_eq!(
        snowflake_at(epoch + Duration::milliseconds(1)).unwrap(),
        "4194304"
    );
    let last = snowflake_time(&i64::MAX.to_string()).unwrap();
    assert!(snowflake_at(last + Duration::milliseconds(1)).is_err());
    assert!(parse_snowflake("00").is_err());
    assert!(parse_snowflake("9223372036854775808").is_err());
    assert_eq!(compare_snowflakes("9", "10"), Ordering::Less);
    assert_eq!(
        format_timestamp(OffsetDateTime::UNIX_EPOCH, Some(TimestampStyle::Relative)),
        "<t:0:R>"
    );
    assert_eq!(escape_markdown("<@4> *merhaba*"), "\\<@4\\> \\*merhaba\\*");
}

#[test]
fn resolves_member_and_attachment_options_from_gateway_payloads() {
    let data: micup::model::InteractionData = serde_json::from_value(json!({
        "name":"assign", "values":["9","7"], "target_id":"7", "options":[
            {"name":"user","type":6,"value":"7"}, {"name":"file","type":11,"value":"8"}
        ],
        "resolved":{
            "members":{"7":{"roles":["10"]}},
            "users":{"7":{"id":"7","username":"ada"},"9":{"id":"9","username":"lin"}},
            "attachments":{"8":{"id":"8","filename":"notes.txt","url":"https://cdn.example/notes.txt"}}
        }
    })).unwrap();
    assert_eq!(
        data.option_member("user")
            .unwrap()
            .user
            .as_ref()
            .unwrap()
            .username,
        "ada"
    );
    assert_eq!(
        data.option_attachment("file").unwrap().unwrap().filename,
        "notes.txt"
    );
    assert_eq!(data.target_user().unwrap().id, "7");
    assert_eq!(
        data.selected_users()
            .map(|user| user.id.as_str())
            .collect::<Vec<_>>(),
        ["9", "7"]
    );
    assert_eq!(data.selected_members().count(), 1);
}
