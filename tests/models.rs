use micup::{
    model::{
        Command, CommandChoice, CommandOption, Message, Role, User, UserProfile, VoiceState,
        image_data,
    },
    rest::{CrosspostSource, Invite},
};
use serde_json::json;

#[test]
fn crosspost_source_exposes_the_sdk_guild_summary_fields() {
    let source: CrosspostSource = serde_json::from_value(json!({
        "guild": {
            "id": "10",
            "name": "Sample",
            "icon": null,
            "banner": null,
            "description": "A public community",
            "features": ["DISCOVERABLE"],
            "badge_ids": ["featured"],
            "approximate_member_count": 120,
            "approximate_presence_count": 40,
            "discoverable": true,
            "future_field": 1
        }
    }))
    .unwrap();

    assert_eq!(source.guild.id, "10");
    assert_eq!(
        source.guild.description.as_deref(),
        Some("A public community")
    );
    assert_eq!(source.guild.badge_ids, ["featured"]);
    assert_eq!(source.guild.approximate_member_count, Some(120));
    assert_eq!(source.guild.extra["future_field"], 1);
}

#[test]
fn image_data_encodes_nonempty_bytes_as_a_data_url() {
    assert_eq!(
        image_data("image/png", &[1, 2]).unwrap(),
        "data:image/png;base64,AQI="
    );
    assert!(image_data("image/png", &[]).is_err());
    assert!(image_data("", &[1]).is_err());
}

#[test]
fn received_messages_expose_typed_embed_fields() {
    let message: Message = serde_json::from_value(json!({
        "id":"1","channel_id":"2","author":{"id":"3","username":"sample"},
        "embeds":[{"title":"Notice","future_embed":true,
            "image":{"url":"https://media.example/image.png","future_media":7},
            "author":{"name":"Reporter","proxy_icon_url":"https://media.example/icon.png","future_author":8},
            "fields":[{"name":"State","value":"Ready"}],"children":[{"type":"rich"}]}]
    }))
    .unwrap();
    assert_eq!(message.embeds[0].title.as_deref(), Some("Notice"));
    assert_eq!(message.embeds[0].extra["future_embed"], true);
    assert_eq!(
        message.embeds[0].image.as_ref().unwrap().extra["future_media"],
        7
    );
    assert_eq!(
        message.embeds[0].author.as_ref().unwrap().extra["future_author"],
        8
    );
    assert_eq!(message.embeds[0].fields[0].name, "State");
    assert_eq!(
        message
            .typed_embeds()
            .next()
            .unwrap()
            .unwrap()
            .children
            .len(),
        1
    );
}

#[test]
fn account_models_preserve_unrecognized_wire_fields() {
    let user: User = serde_json::from_value(json!({
        "id":"1","username":"sample","future_user_field":{"enabled":true}
    }))
    .unwrap();
    assert_eq!(user.extra["future_user_field"]["enabled"], true);

    let profile: UserProfile = serde_json::from_value(json!({
        "user":{"id":"1","username":"sample"},
        "user_profile":{"bio":"hello","future_profile_field":2},
        "profile_badges":[{"key":"early","kind":"badge","label":"Early","future_badge_field":3}],
        "future_profile_response":4
    }))
    .unwrap();
    assert_eq!(profile.extra["future_profile_response"], 4);
    assert_eq!(profile.profile.unwrap().extra["future_profile_field"], 2);
    assert_eq!(profile.badges[0].extra["future_badge_field"], 3);
}

#[test]
fn nested_guild_models_preserve_unrecognized_wire_fields() {
    let role: Role = serde_json::from_value(json!({
        "id":"10","colors":{"primary_color":42,"future_color":7},
        "future_role_field":true
    }))
    .unwrap();
    assert_eq!(role.extra["future_role_field"], true);
    assert_eq!(role.colors.unwrap().extra["future_color"], 7);

    let channel: micup::model::Channel = serde_json::from_value(json!({
        "id":"20","type":11,
        "thread_metadata":{"archived":false,"auto_archive_duration":60,"future_metadata":8},
        "member":{"user_id":"30","join_timestamp":"now","future_member":9}
    }))
    .unwrap();
    assert_eq!(channel.thread_metadata.unwrap().extra["future_metadata"], 8);
    assert_eq!(channel.member.unwrap().extra["future_member"], 9);

    let voice: VoiceState = serde_json::from_value(json!({
        "user_id":"30","channel_id":"40","future_voice_field":"kept"
    }))
    .unwrap();
    assert_eq!(voice.extra["future_voice_field"], "kept");
}

#[test]
fn command_models_expose_server_localized_labels() {
    let command: Command = serde_json::from_value(json!({
        "id":"1","application_id":"2","name":"greet","type":1,
        "name_localized":"selam","description_localized":"Karşıla",
        "future_command_field":true,
        "options":[{"name":"target","type":3,"description":"Who?",
            "name_localized":"hedef","description_localized":"Kime?",
            "choices":[{"name":"Friend","name_localized":"Arkadaş","value":"friend"}]}]
    }))
    .unwrap();
    assert_eq!(command.name_localized.as_deref(), Some("selam"));
    assert_eq!(command.description_localized.as_deref(), Some("Karşıla"));
    assert_eq!(command.extra["future_command_field"], true);
    assert_eq!(command.options[0].name_localized.as_deref(), Some("hedef"));
    assert_eq!(
        command.options[0].choices[0].name_localized.as_deref(),
        Some("Arkadaş")
    );

    let choice = CommandChoice::text("Friend", "friend");
    assert!(
        serde_json::to_value(choice)
            .unwrap()
            .get("name_localized")
            .is_none()
    );
    let option = CommandOption::new(3, "target", "Who?");
    let encoded = serde_json::to_value(option).unwrap();
    assert!(encoded.get("name_localized").is_none());
    assert!(encoded.get("description_localized").is_none());
}

#[test]
fn invite_models_preserve_unrecognized_wire_fields() {
    let invite: Invite = serde_json::from_value(json!({
        "code":"invite","channel_id":"20","guild_id":"10",
        "expires_at":null,"future_invite_field":{"source":"new-api"}
    }))
    .unwrap();
    assert_eq!(invite.extra["future_invite_field"]["source"], "new-api");
}
